//! The other processor cores. Core 0 runs Nova as before; the others only compute.
//!
//! Nothing in Nova or in the firmware is safe to call from a second core (one heap, one console, `Global` assumes one
//! thread), so another core runs exactly one thing: a **job**, a function of the program that posted it, called as
//! `f(arg, part, parts)` for every part. It may read and write memory the program set up; it may not allocate, print,
//! touch files or call any service (`nova-rt` traps such a call).
//!
//! A core is started with PSCI `CPU_ON` when there is work and switches itself off (`CPU_OFF`) after a few idle
//! milliseconds, so an idle Nova costs the host nothing. QEMU's hvf accelerator (seen with 11.1) lets `CPU_OFF` return and
//! a later `CPU_ON` resumes the core there instead of at the entry point, so the code after `CPU_OFF` waits to be asked
//! for again (`off`). It shares core 0's page tables. Interrupts stay masked on it:
//! there is no way to take it back, so a part that never returns loses that core until the restart. A fault on it fails
//! the job and switches the core off; the system goes on.
//!
//! Nova numbers the cores itself: 0 is the one it booted on, the others follow in the order of the firmware's list
//! (`cpu::acpi_cores`). PSCI is given their affinity numbers.
//!
//! One job at a time. Core 0 posts it (`job_start` service) and asks until it is finished (`job_poll`), from the
//! program's own code, so the desktop can still preempt the program while it waits.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst};

/// Cores Nova will use, core 0 included.
pub const MAX_CORES: usize = 8;

/// Which parts of the current job are taken and how many are running. Lock free: shared between cores.
pub struct Job {
    /// number of parts (high half) and the next one to take (low half), changed together
    claim: AtomicU64,
    active: AtomicU32,
    failed: AtomicBool,
}

impl Job {
    pub const fn new() -> Job { Job { claim: AtomicU64::new(0), active: AtomicU32::new(0), failed: AtomicBool::new(false) } }
    /// Offer `parts` parts. Only when the job before is `finished`.
    pub fn post(&self, parts: u32) {
        self.failed.store(false, SeqCst);
        self.claim.store((parts as u64) << 32, SeqCst);
    }
    /// Take the next part: (part, parts). A taken part must end in `done` or `fail`.
    pub fn take(&self) -> Option<(u32, u32)> {
        self.active.fetch_add(1, SeqCst);                     // before looking, so `finished` cannot miss us
        let taken = self.claim.try_update(SeqCst, SeqCst, |c| ((c as u32) < (c >> 32) as u32).then(|| c + 1));
        match taken {
            Ok(c) => Some((c as u32, (c >> 32) as u32)),
            Err(_) => { self.active.fetch_sub(1, SeqCst); None }
        }
    }
    pub fn done(&self) { self.active.fetch_sub(1, SeqCst); }
    /// A taken part crashed: the job is lost.
    pub fn fail(&self) { self.cancel(); self.done(); }
    /// Hand out no more parts and report failure (running parts still finish).
    pub fn cancel(&self) { self.failed.store(true, SeqCst); self.claim.store(0, SeqCst); }
    /// Are there parts nobody has taken?
    pub fn waiting(&self) -> bool { let c = self.claim.load(SeqCst); (c as u32) < (c >> 32) as u32 }
    pub fn finished(&self) -> bool { !self.waiting() && self.active.load(SeqCst) == 0 }
    pub fn failed(&self) -> bool { self.failed.load(SeqCst) }
}

impl Default for Job { fn default() -> Job { Job::new() } }

#[cfg(target_os = "uefi")]
pub use imp::*;

#[cfg(target_os = "uefi")]
mod imp {
    use super::*;
    use crate::klog::Fac;
    use crate::{cpu, klog_err, klog_info, klog_warn, platform};
    use core::cell::UnsafeCell;
    use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    pub type JobFn = unsafe extern "efiapi" fn(arg: *mut u8, part: u32, parts: u32);

    pub const E_FAULT: i32 = 14;
    pub const E_BUSY: i32 = 16;
    pub const E_INVAL: i32 = 22;
    pub const E_NOSYS: i32 = 38;

    const CPU_OFF: u64 = 0x8400_0002;
    const CPU_ON: u64 = 0xC400_0003;
    const AFFINITY_INFO: u64 = 0xC400_0004;
    const OFF: i64 = 1;
    const STACK: usize = 256 * 1024;
    /// How long a core without work waits for more before it switches itself off.
    const LINGER_MS: u64 = 5;

    /// What a starting core needs before it can run Rust: core 0's translation and control registers, a stack, its number.
    #[repr(C, align(64))]
    struct Boot { mair: u64, tcr: u64, ttbr0: u64, sctlr: u64, fp: u64, vbar: u64, sp: u64, core: u64, hcr: u64, plain: u64 }
    struct BootCell(UnsafeCell<Boot>);
    // SAFETY: written by core 0 only while the core it belongs to is off.
    unsafe impl Sync for BootCell {}
    static BOOT: [BootCell; MAX_CORES] = [const { BootCell(UnsafeCell::new(Boot { mair: 0, tcr: 0, ttbr0: 0, sctlr: 0, fp: 0, vbar: 0, sp: 0, core: 0, hcr: 0, plain: 0 })) }; MAX_CORES];

    static JOB: Job = Job::new();
    static FUNCTION: AtomicUsize = AtomicUsize::new(0);
    static ARGUMENT: AtomicUsize = AtomicUsize::new(0);
    /// The image whose function the posted job runs (0 = unknown).
    static OWNER: AtomicUsize = AtomicUsize::new(0);
    /// A job was posted and its result not yet collected.
    static OPEN: AtomicBool = AtomicBool::new(false);
    static CORES: AtomicU32 = AtomicU32::new(1);
    static STACKS: [AtomicU64; MAX_CORES] = [const { AtomicU64::new(0) }; MAX_CORES];
    /// Core 0 is switching this core on (set before `CPU_ON`).
    static WANTED: [AtomicBool; MAX_CORES] = [const { AtomicBool::new(false) }; MAX_CORES];
    /// A core came back after `CPU_OFF` instead of at `entry` (for core 0 to log, once).
    static RESUMED: AtomicBool = AtomicBool::new(false);
    /// The affinity number of each core by its index; unused slots match no core.
    static AFFINITY: [AtomicU64; MAX_CORES] = [const { AtomicU64::new(u64::MAX) }; MAX_CORES];
    // per core, in counter ticks: time spent in parts, and when the running one started (0 = none)
    static BUSY: [AtomicU64; MAX_CORES] = [const { AtomicU64::new(0) }; MAX_CORES];
    static SINCE: [AtomicU64; MAX_CORES] = [const { AtomicU64::new(0) }; MAX_CORES];
    static PARTS_RUN: [AtomicU64; MAX_CORES] = [const { AtomicU64::new(0) }; MAX_CORES];
    // the last fault of a job, for core 0 to log
    static FAULT_ESR: AtomicU64 = AtomicU64::new(0);
    static FAULT_PC: AtomicU64 = AtomicU64::new(0);

    use crate::cpu::psci;

    fn counter() -> (u64, u64) {
        let (v, f): (u64, u64);
        // SAFETY: the virtual counter and its frequency are always readable.
        unsafe { core::arch::asm!("mrs {0}, cntvct_el0", "mrs {1}, cntfrq_el0", out(reg) v, out(reg) f, options(nomem, nostack)) }
        (v, f.max(1))
    }

    /// The first code of a started core: translation off, x0 = its `Boot` block.
    #[unsafe(naked)]
    unsafe extern "C" fn entry() -> ! {
        core::arch::naked_asm!(
            "msr daifset, #0xf",
            "ldp x1, x2, [x0, #0]",                                  // x1 = MAIR, x2 = TCR
            "ldp x3, x4, [x0, #32]",                                 // x3 = FP access, x4 = vectors
            "ldp x5, x6, [x0, #48]", "mov sp, x5",
            "ldp x8, x9, [x0, #64]",                                 // x8 = HCR_EL2, x9 = use the _el2 names
            "mrs x7, CurrentEL", "cmp x7, #8", "b.ne 2f",
            "msr hcr_el2, x8", "isb",
            "cbz x9, 2f",
            "msr mair_el2, x1", "msr tcr_el2, x2", "ldp x1, x2, [x0, #16]", "msr ttbr0_el2, x1",   // x2 = SCTLR, last
            "msr cptr_el2, x3", "msr vbar_el2, x4",
            "isb", "tlbi alle2", "ic iallu", "dsb nsh", "isb",
            "msr sctlr_el2, x2", "isb",
            "b 3f",
            "2:",
            "msr mair_el1, x1", "msr tcr_el1, x2", "ldp x1, x2, [x0, #16]", "msr ttbr0_el1, x1",
            "msr cpacr_el1, x3", "msr vbar_el1, x4",
            "isb", "tlbi vmalle1", "ic iallu", "dsb nsh", "isb",
            "msr sctlr_el1, x2", "isb",
            "3:",
            "msr fpcr, xzr", "msr fpsr, xzr",
            "mov x29, xzr", "mov x30, xzr",
            "mov x0, x6", "bl {worker}", "b .",
            worker = sym worker,
        )
    }

    // The vector table of the other cores: they take no interrupts, so any entry is a crashed job. The stack may be the
    // problem, so it is reset first.
    core::arch::global_asm!(
        ".section .text", ".balign 2048", ".globl nova_smp_vectors", "nova_smp_vectors:",
        ".rept 16", ".balign 128", "b nova_smp_fault_entry", ".endr",
        "nova_smp_fault_entry:",
        "mrs x0, mpidr_el1", "and x0, x0, #0xffffffffff", "bic x0, x0, #0xff000000",    // cpu::AFFINITY
        "adrp x1, {affinity}", "add x1, x1, :lo12:{affinity}", "mov x2, #1",
        "1:", "ldr x3, [x1, x2, lsl #3]", "cmp x3, x0", "b.eq 2f", "add x2, x2, #1", "cmp x2, #{max}", "b.lo 1b",
        "b .",                                                    // not a core we started
        "2:", "adrp x1, {stacks}", "add x1, x1, :lo12:{stacks}", "ldr x1, [x1, x2, lsl #3]", "mov sp, x1",
        "mov x0, x2", "bl {fault}", "b .",
        affinity = sym AFFINITY, stacks = sym STACKS, max = const MAX_CORES, fault = sym fault,
    );
    extern "C" { static nova_smp_vectors: u8; }

    /// A core faulted (`core` = its index).
    extern "C" fn fault(core: u64) -> ! {
        let (esr, (pc, _)) = (cpu::esr(), cpu::exception_return());
        FAULT_ESR.store(esr, SeqCst);
        FAULT_PC.store(pc, SeqCst);
        if SINCE[core as usize].swap(0, SeqCst) != 0 { JOB.fail(); }
        off(core)
    }

    fn off(core: u64) -> ! {
        let n = core as usize;
        // SAFETY: publish everything this core wrote before it goes.
        unsafe { core::arch::asm!("dsb ish") }
        psci(CPU_OFF, 0, 0, 0);
        // Still here: refused, or the hypervisor will resume the core at this point when core 0 asks for it again.
        loop {
            if WANTED[n].swap(false, SeqCst) {
                RESUMED.store(true, SeqCst);
                // SAFETY: the core's own stack from the top (nothing on it is needed any more) and the worker, which
                // does not return; translation and the vectors are as `entry` left them.
                unsafe { core::arch::asm!("mov sp, {sp}", "mov x0, {core}", "b {worker}", sp = in(reg) STACKS[n].load(SeqCst), core = in(reg) core, worker = sym worker, options(noreturn)) }
            }
            // SAFETY: waiting for an interrupt that stays masked.
            unsafe { core::arch::asm!("wfi") }
        }
    }

    /// Everything a started core ever does.
    extern "C" fn worker(core: u64) -> ! {
        let n = core as usize;
        WANTED[n].store(false, SeqCst);                      // arrived, by whichever way
        let mut idle = counter().0;
        loop {
            if let Some((part, parts)) = JOB.take() {
                // SAFETY: the program may have been loaded, and pages remapped, since this core last looked.
                unsafe {
                    if cpu::el2_plain() { core::arch::asm!("dsb ish", "tlbi alle2", "ic iallu", "dsb nsh", "isb") }
                    else { core::arch::asm!("dsb ish", "tlbi vmalle1", "ic iallu", "dsb nsh", "isb") }
                }
                let (start, _) = counter();
                SINCE[n].store(start.max(1), SeqCst);
                let (f, arg) = (FUNCTION.load(SeqCst), ARGUMENT.load(SeqCst));
                // SAFETY: the function and argument of the job this part was taken from; the poster keeps them alive
                // until the job is finished.
                unsafe { core::mem::transmute::<usize, JobFn>(f)(arg as *mut u8, part, parts) }
                BUSY[n].fetch_add(counter().0 - start, SeqCst);
                PARTS_RUN[n].fetch_add(1, Relaxed);
                SINCE[n].store(0, SeqCst);
                JOB.done();
                idle = counter().0;
            } else {
                let (now, hz) = counter();
                if now - idle > hz / 1000 * LINGER_MS { off(core); }
                core::hint::spin_loop();
            }
        }
    }

    /// Switch on every core that is off. How many are on (or coming) afterwards.
    fn wake() -> u32 {
        let mut up = 0;
        for core in 1..CORES.load(Relaxed) as usize {
            let target = AFFINITY[core].load(Relaxed);
            if psci(AFFINITY_INFO, target, 0, 0) != OFF { up += 1; continue; }
            WANTED[core].store(true, SeqCst);
            let block = BOOT[core].0.get();
            // SAFETY: the core is off, so nobody reads its block; it reads it with caches off, hence the clean to memory.
            let r = unsafe {
                core::arch::asm!("dc civac, {0}", "dc civac, {1}", "dsb sy", in(reg) block, in(reg) (block as *const u8).add(64));
                psci(CPU_ON, target, entry as *const () as u64, block as u64)
            };
            if r == 0 { up += 1; }
        }
        up
    }

    /// Cores that can be used, core 0 included.
    pub fn cores() -> u32 { CORES.load(Relaxed) }

    /// Milliseconds * 1000 that `core` has spent running parts since the boot.
    pub fn busy_us(core: u32) -> u64 {
        let n = core as usize;
        if n >= MAX_CORES { return 0; }
        let (now, hz) = counter();
        let since = SINCE[n].load(SeqCst);
        let ticks = BUSY[n].load(SeqCst) + if since != 0 { now.saturating_sub(since) } else { 0 };
        (ticks as u128 * 1_000_000 / hz as u128) as u64
    }

    /// Post a job of `parts` parts for the other cores. 0, or -ENOSYS (one core), -EINVAL, -EBUSY (a job is open).
    pub fn start(f: Option<JobFn>, arg: *mut u8, parts: u32) -> i32 {
        let Some(f) = f else { return -E_INVAL };
        if parts == 0 { return -E_INVAL; }
        if cores() < 2 { return -E_NOSYS; }
        if OPEN.load(SeqCst) || !JOB.finished() { return -E_BUSY; }
        FUNCTION.store(f as usize, SeqCst);
        ARGUMENT.store(arg as usize, SeqCst);
        OWNER.store(crate::fault::owner(f as usize as u64).unwrap_or(0), SeqCst);
        FAULT_ESR.store(0, SeqCst);
        OPEN.store(true, SeqCst);
        JOB.post(parts);
        if wake() == 0 {
            klog_err!(Fac::Kernel, "cores: none could be started");
            JOB.cancel();
            OPEN.store(false, SeqCst);
            return -E_NOSYS;
        }
        0
    }

    /// 1 the open job is finished, 0 it is running, -EFAULT it ended with a crashed or cancelled part.
    pub fn poll() -> i32 {
        if !JOB.finished() {
            // a core may have switched itself off just as the job was posted
            if JOB.waiting() && wake() == 0 { JOB.cancel(); }
            return 0;
        }
        OPEN.store(false, SeqCst);
        static TOLD: AtomicBool = AtomicBool::new(false);
        if RESUMED.load(SeqCst) && !TOLD.swap(true, SeqCst) { klog_info!(Fac::Kernel, "cores: the hypervisor resumes a core after CPU_OFF; handled"); }
        let esr = FAULT_ESR.swap(0, SeqCst);
        if esr != 0 {
            klog_warn!(Fac::Exec, "a job crashed on another core: {} at 0x{:x}", crate::fault::cause(esr), FAULT_PC.load(SeqCst));
        }
        if JOB.failed() { -E_FAULT } else { 1 }
    }

    /// Stop handing out parts and wait (at most 2 s) for the running ones: their code is about to be unloaded.
    fn drain() {
        if !OPEN.load(SeqCst) { return; }
        JOB.cancel();
        let until = platform::ms64() + 2000;
        while !JOB.finished() {
            if platform::ms64() >= until { klog_err!(Fac::Kernel, "cores: a part does not return; that core is lost until restart"); return; }
            core::hint::spin_loop();
        }
        poll();
    }

    /// `image` is ending: drop its job.
    pub fn drain_image(image: usize) { if OWNER.load(SeqCst) == image { drain(); } }

    /// Find the other cores (boot step). They stay off until there is a job.
    pub fn install() {
        let el = cpu::el();
        if !(el == 1 || el == 2) { klog_warn!(Fac::Kernel, "cores: one only (EL{})", el); return; }
        let (mair, tcr, ttbr0, sctlr, fp) = (cpu::mair(), cpu::tcr(), cpu::ttbr0(), cpu::sctlr(), cpu::fp_access());
        let (hcr, plain) = (cpu::hcr(), cpu::el2_plain() as u64);
        let me = cpu::affinity();
        let mut listed = cpu::acpi_cores();
        let source = if listed.is_empty() { "probed" } else { "ACPI" };
        // without a list, ask for the numbers a simple machine would use
        if listed.is_empty() { listed = (0..MAX_CORES as u64).collect(); }
        let mut count = 1;
        AFFINITY[0].store(me, SeqCst);
        for target in listed.into_iter().filter(|&c| c != me) {
            if count == MAX_CORES { break; }
            // a listed core that PSCI does not know, or that something else is running on, is left alone
            if psci(AFFINITY_INFO, target, 0, 0) != OFF { continue; }
            let stack = alloc::boxed::Box::leak(alloc::vec![0u128; STACK / 16].into_boxed_slice());
            let top = stack.as_ptr() as u64 + STACK as u64;
            STACKS[count].store(top, SeqCst);
            AFFINITY[count].store(target, SeqCst);
            // SAFETY: the core is off; `nova_smp_vectors` is the table above.
            unsafe {
                let vbar = core::ptr::addr_of!(nova_smp_vectors) as u64;
                *BOOT[count].0.get() = Boot { mair, tcr, ttbr0, sctlr, fp, vbar, sp: top, core: count as u64, hcr, plain };
            }
            count += 1;
        }
        // the started cores fetch their first instructions with caches off
        for line in (entry as *const () as u64 & !63..(entry as *const () as u64) + 512).step_by(64) {
            // SAFETY: cache maintenance on our own code.
            unsafe { core::arch::asm!("dc cvac, {0}", "dsb sy", in(reg) line) }
        }
        CORES.store(count as u32, SeqCst);
        klog_info!(Fac::Kernel, "cores: {} ({} for computing), list {}", count, count - 1, source);
        for core in 0..count { klog_info!(Fac::Kernel, "core {}: affinity 0x{:x}", core, AFFINITY[core].load(Relaxed)); }
    }

    /// The kernel is returning to the firmware: no core may still be in its code.
    pub fn uninstall() {
        drain();
        let until = platform::ms64() + 100;
        while (1..cores() as usize).any(|c| psci(AFFINITY_INFO, AFFINITY[c].load(Relaxed), 0, 0) != OFF) && platform::ms64() < until { core::hint::spin_loop(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    #[test]
    fn parts_are_handed_out_once() {
        let j = Job::new();
        assert!(j.finished() && j.take().is_none());
        j.post(2);
        assert!(j.waiting() && !j.finished());
        assert_eq!(j.take(), Some((0, 2)));
        assert_eq!(j.take(), Some((1, 2)));
        assert_eq!(j.take(), None);
        assert!(!j.finished());
        j.done();
        j.done();
        assert!(j.finished() && !j.failed());
    }

    #[test]
    fn a_crashed_part_fails_the_job() {
        let j = Job::new();
        j.post(3);
        j.take();
        j.fail();
        assert!(j.finished() && j.failed() && j.take().is_none());
        j.post(1);                                              // the next job starts clean
        assert!(!j.failed());
    }

    #[test]
    fn threads_share_a_job() {
        static J: Job = Job::new();
        J.post(10_000);
        let all: Vec<u32> = (0..4).map(|_| std::thread::spawn(|| {
            let mut got = Vec::new();
            while let Some((i, _)) = J.take() { got.push(i); J.done(); }
            got
        })).collect::<Vec<_>>().into_iter().flat_map(|t| t.join().unwrap()).collect();
        let mut sorted = all.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..10_000).collect::<Vec<_>>());
        assert!(J.finished());
    }
}
