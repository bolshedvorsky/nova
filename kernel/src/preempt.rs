//! Preemption: taking the processor back from a program that does not give it up.
//!
//! UEFI has no call for this, so Nova puts its own vector table in front of the firmware's: every entry branches to the
//! firmware's, and the interrupt entry first runs a stub that looks at where the processor was. If it was inside a
//! program's own code and there is a reason to act, the stub changes the return address to a trampoline. The firmware
//! then handles its interrupt as usual and returns into the trampoline, which runs as ordinary code on the program's
//! stack with every register preserved. Two reasons:
//! * Ctrl-C is pending: the program is ended (a program that only computes could not be stopped before);
//! * the desktop gave a task a time slice and it ran out: the task yields, whether the code is a window's program or a
//!   command it runs (`turn` keeps their shell state apart);
//! * the system services' background work is due (`idle.rs`: the network service answers ARP and pings): it runs on the
//!   system stack, then the program continues. So a program that never calls the kernel (a game) no longer stops it.
//!
//! Only a program's own code is ever interrupted this way: never the kernel, the firmware or the desktop, which are not
//! reentrant. A program that spends its time inside firmware calls is stopped at its next console output instead.

/// A time slice: when it ends, and what to call. Kept apart from the hardware so that it can be tested.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action { None, Kill, Yield, Service }

/// What to do with the program whose code was interrupted. `kill`: Ctrl-C wants this very image. `deadline`: end of the
/// running slice (0 = none; one only runs while a desktop task does), `now` in the same clock. `service`: the system's
/// background work is due.
pub fn decide(kill: bool, deadline: u64, now: u64, service: bool) -> Action {
    if kill { Action::Kill } else if deadline != 0 && now >= deadline { Action::Yield } else if service { Action::Service } else { Action::None }
}

#[cfg(target_os = "uefi")]
pub use imp::{give_way, in_task, install, slice, uninstall};

#[cfg(target_os = "uefi")]
mod imp {
    use super::*;
    use crate::klog::Fac;
    use crate::{console, cpu, fault, interrupt, klog_info, klog_warn, platform};
    use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

    static DEADLINE: AtomicU64 = AtomicU64::new(0);
    static YIELD: AtomicUsize = AtomicUsize::new(0);
    // handed from the stub to the trampoline with interrupts masked
    static RESUME_PC: AtomicU64 = AtomicU64::new(0);
    static RESUME_SPSR: AtomicU64 = AtomicU64::new(0);
    /// Where the stub returns into the vector table.
    static BACK: AtomicU64 = AtomicU64::new(0);
    static FIRMWARE_VBAR: AtomicU64 = AtomicU64::new(0);

    static IN_TASK: AtomicUsize = AtomicUsize::new(0);
    /// Is a desktop task running (as opposed to the shell or the desktop itself)?
    pub fn in_task() -> bool { IN_TASK.load(Relaxed) != 0 }
    /// Hand the processor back to the desktop now. Call it only in a task and with nothing borrowed.
    pub fn give_way() {
        let f = YIELD.load(Relaxed);
        if !in_task() || f == 0 { return; }
        DEADLINE.store(0, Relaxed);
        // SAFETY: the function the desktop passed to `slice`; it returns when the desktop resumes this task.
        unsafe { core::mem::transmute::<usize, unsafe extern "efiapi" fn()>(f)() }
    }

    /// Give the running thread `ms` milliseconds, then call `yield_now` from its own code; `None` ends the slice.
    pub fn slice(yield_now: Option<unsafe extern "efiapi" fn()>, ms: u32) {
        DEADLINE.store(0, Relaxed);
        IN_TASK.store(yield_now.is_some() as usize, Relaxed);
        if let Some(f) = yield_now { YIELD.store(f as usize, Relaxed); DEADLINE.store(platform::ms64() + ms as u64, Relaxed); }
    }

    /// The action for code interrupted at `pc`. Reading the shell's state is safe here only because `pc` is inside a
    /// program: the kernel is then not in the middle of anything.
    fn wanted(pc: u64) -> Action {
        let Some(image) = fault::owner(pc) else { return Action::None };
        let now = platform::ms64();
        decide(interrupt::victim() == Some(image) && fault::newest(image), DEADLINE.load(Relaxed), now, crate::idle::due(now))
    }

    /// Called by the stub inside the interrupt: send the return to the trampoline when there is something to do.
    extern "C" fn on_interrupt() {
        let (pc, spsr) = cpu::exception_return();
        crate::trace::interrupted_at(pc);
        if spsr & 0x80 != 0 || wanted(pc) == Action::None { return; }
        RESUME_PC.store(pc, Relaxed);
        RESUME_SPSR.store(spsr, Relaxed);
        // SAFETY: inside the interrupt; the trampoline preserves everything and returns to `pc`, interrupts masked until then.
        unsafe { cpu::set_exception_return(trampoline as *const () as u64, spsr | 0x80) }
    }

    /// Runs after the interrupt, in the program's context.
    extern "C" fn act(pc: u64) {
        // SAFETY: RaiseTPL/RestoreTPL (the first two boot services) in a pair; they tell the current task priority.
        let level = unsafe {
            let bs = nova_rt::boot_services() as *const _ as *const usize;
            let raise: unsafe extern "efiapi" fn(usize) -> usize = core::mem::transmute(*bs.add(3));
            let restore: unsafe extern "efiapi" fn(usize) = core::mem::transmute(*bs.add(4));
            let old = raise(31);
            restore(old);
            old
        };
        if level != 4 { return; }                              // a notification function of the program: leave it be
        match wanted(pc) {
            Action::Kill => console::stop_if_interrupted(),    // does not return
            Action::Yield => crate::turn::pass(),
            Action::Service => crate::idle::run_on_system_stack(),
            Action::None => {}
        }
    }

    /// Entered from the vector table (x16, x17 already pushed), inside the interrupt. Preserves everything.
    #[unsafe(naked)]
    unsafe extern "C" fn stub() {
        core::arch::naked_asm!(
            "sub sp, sp, #688",
            "stp x0, x1, [sp, #0]", "stp x2, x3, [sp, #16]", "stp x4, x5, [sp, #32]", "stp x6, x7, [sp, #48]",
            "stp x8, x9, [sp, #64]", "stp x10, x11, [sp, #80]", "stp x12, x13, [sp, #96]", "stp x14, x15, [sp, #112]",
            "stp x18, x30, [sp, #128]",
            "mrs x0, nzcv", "mrs x1, fpcr", "stp x0, x1, [sp, #144]", "mrs x0, fpsr", "str x0, [sp, #160]",
            "stp q0, q1, [sp, #176]", "stp q2, q3, [sp, #208]", "stp q4, q5, [sp, #240]", "stp q6, q7, [sp, #272]",
            "stp q16, q17, [sp, #304]", "stp q18, q19, [sp, #336]", "stp q20, q21, [sp, #368]", "stp q22, q23, [sp, #400]",
            "stp q24, q25, [sp, #432]", "stp q26, q27, [sp, #464]", "stp q28, q29, [sp, #496]", "stp q30, q31, [sp, #528]",
            "stp q8, q9, [sp, #560]", "stp q10, q11, [sp, #592]", "stp q12, q13, [sp, #624]", "stp q14, q15, [sp, #656]",
            "bl {decide}",
            "ldp q0, q1, [sp, #176]", "ldp q2, q3, [sp, #208]", "ldp q4, q5, [sp, #240]", "ldp q6, q7, [sp, #272]",
            "ldp q16, q17, [sp, #304]", "ldp q18, q19, [sp, #336]", "ldp q20, q21, [sp, #368]", "ldp q22, q23, [sp, #400]",
            "ldp q24, q25, [sp, #432]", "ldp q26, q27, [sp, #464]", "ldp q28, q29, [sp, #496]", "ldp q30, q31, [sp, #528]",
            "ldp q8, q9, [sp, #560]", "ldp q10, q11, [sp, #592]", "ldp q12, q13, [sp, #624]", "ldp q14, q15, [sp, #656]",
            "ldr x0, [sp, #160]", "msr fpsr, x0", "ldp x0, x1, [sp, #144]", "msr nzcv, x0", "msr fpcr, x1",
            "ldp x18, x30, [sp, #128]",
            "ldp x14, x15, [sp, #112]", "ldp x12, x13, [sp, #96]", "ldp x10, x11, [sp, #80]", "ldp x8, x9, [sp, #64]",
            "ldp x6, x7, [sp, #48]", "ldp x4, x5, [sp, #32]", "ldp x2, x3, [sp, #16]", "ldp x0, x1, [sp, #0]",
            "add sp, sp, #688",
            "adrp x16, {back}", "ldr x16, [x16, :lo12:{back}]", "br x16",
            decide = sym on_interrupt, back = sym BACK,
        )
    }

    /// Where the interrupted program continues instead: save everything, `act`, restore, `eret` to where it was.
    #[unsafe(naked)]
    unsafe extern "C" fn trampoline() {
        core::arch::naked_asm!(
            "sub sp, sp, #848",                                // includes 16 bytes the ABI lets code use below sp
            "stp x0, x1, [sp, #0]", "stp x2, x3, [sp, #16]", "stp x4, x5, [sp, #32]", "stp x6, x7, [sp, #48]",
            "stp x8, x9, [sp, #64]", "stp x10, x11, [sp, #80]", "stp x12, x13, [sp, #96]", "stp x14, x15, [sp, #112]",
            "stp x16, x17, [sp, #128]", "stp x18, x19, [sp, #144]", "stp x20, x21, [sp, #160]", "stp x22, x23, [sp, #176]",
            "stp x24, x25, [sp, #192]", "stp x26, x27, [sp, #208]", "stp x28, x29, [sp, #224]", "str x30, [sp, #240]",
            "adrp x0, {pc}", "ldr x0, [x0, :lo12:{pc}]", "adrp x1, {spsr}", "ldr x1, [x1, :lo12:{spsr}]", "stp x0, x1, [sp, #256]",
            "mrs x0, nzcv", "mrs x1, fpcr", "stp x0, x1, [sp, #272]", "mrs x0, fpsr", "str x0, [sp, #288]",
            "stp q0, q1, [sp, #304]", "stp q2, q3, [sp, #336]", "stp q4, q5, [sp, #368]", "stp q6, q7, [sp, #400]",
            "stp q8, q9, [sp, #432]", "stp q10, q11, [sp, #464]", "stp q12, q13, [sp, #496]", "stp q14, q15, [sp, #528]",
            "stp q16, q17, [sp, #560]", "stp q18, q19, [sp, #592]", "stp q20, q21, [sp, #624]", "stp q22, q23, [sp, #656]",
            "stp q24, q25, [sp, #688]", "stp q26, q27, [sp, #720]", "stp q28, q29, [sp, #752]", "stp q30, q31, [sp, #784]",
            "ldr x0, [sp, #256]",
            "msr daifclr, #2",
            "bl {act}",
            "msr daifset, #2",
            "ldp q0, q1, [sp, #304]", "ldp q2, q3, [sp, #336]", "ldp q4, q5, [sp, #368]", "ldp q6, q7, [sp, #400]",
            "ldp q8, q9, [sp, #432]", "ldp q10, q11, [sp, #464]", "ldp q12, q13, [sp, #496]", "ldp q14, q15, [sp, #528]",
            "ldp q16, q17, [sp, #560]", "ldp q18, q19, [sp, #592]", "ldp q20, q21, [sp, #624]", "ldp q22, q23, [sp, #656]",
            "ldp q24, q25, [sp, #688]", "ldp q26, q27, [sp, #720]", "ldp q28, q29, [sp, #752]", "ldp q30, q31, [sp, #784]",
            "ldr x0, [sp, #288]", "msr fpsr, x0", "ldp x0, x1, [sp, #272]", "msr nzcv, x0", "msr fpcr, x1",
            "ldp x0, x1, [sp, #256]",
            "adrp x2, {plain}", "ldrb w2, [x2, :lo12:{plain}]", "cbnz w2, 2f",        // x2 is restored below
            "msr elr_el1, x0", "msr spsr_el1, x1", "b 3f",
            "2:", "msr elr_el2, x0", "msr spsr_el2, x1",
            "3:",
            "ldr x30, [sp, #240]", "ldp x28, x29, [sp, #224]", "ldp x26, x27, [sp, #208]", "ldp x24, x25, [sp, #192]",
            "ldp x22, x23, [sp, #176]", "ldp x20, x21, [sp, #160]", "ldp x18, x19, [sp, #144]", "ldp x16, x17, [sp, #128]",
            "ldp x14, x15, [sp, #112]", "ldp x12, x13, [sp, #96]", "ldp x10, x11, [sp, #80]", "ldp x8, x9, [sp, #64]",
            "ldp x6, x7, [sp, #48]", "ldp x4, x5, [sp, #32]", "ldp x2, x3, [sp, #16]", "ldp x0, x1, [sp, #0]",
            "add sp, sp, #848",
            "eret",
            pc = sym RESUME_PC, spsr = sym RESUME_SPSR, act = sym act, plain = sym cpu::EL2_PLAIN,
        )
    }

    /// `b to` placed at `from`, when it is in range (±128 MB).
    fn branch(from: u64, to: u64) -> Option<u32> {
        let d = to.wrapping_sub(from) as i64;
        (-(1 << 27)..1 << 27).contains(&d).then(|| 0x1400_0000 | ((d >> 2) as u32 & 0x03ff_ffff))
    }

    /// The entry for interrupts taken from our level using its own stack pointer (what UEFI runs with).
    const IRQ_ENTRY: u64 = 0x280;

    /// Put our table in front of the firmware's (boot step). Without it Ctrl-C and the desktop work as they did.
    pub fn install() {
        let spsel: u64;
        // SAFETY: reading SPSel is allowed at EL1 and above.
        unsafe { core::arch::asm!("mrs {0}, SPSel", out(reg) spsel); }
        let el = cpu::el();
        if !(el == 1 || el == 2) || spsel != 1 { klog_warn!(Fac::Kernel, "no preemption: running at EL{}", el); return; }
        let old = cpu::vbar();
        // one page of code below the firmware's table, so that plain branches reach it
        let mut page: u64 = old;
        // SAFETY: AllocatePages(AllocateMaxAddress, EfiLoaderCode, 1, &page).
        let ok = unsafe {
            let bs = nova_rt::boot_services() as *const _ as *const usize;
            let alloc: unsafe extern "efiapi" fn(u32, u32, usize, *mut u64) -> usize = core::mem::transmute(*bs.add(3 + 2));
            alloc(1, 1, 1, &mut page) == 0
        };
        if !ok { klog_warn!(Fac::Kernel, "no preemption: no memory for the vector table"); return; }
        for entry in 0..16u64 {
            let at = page + entry * 0x80;
            let w = at as *mut u32;
            let theirs = old + entry * 0x80;
            // SAFETY: `at` is inside our page; an entry is 32 words.
            unsafe {
                if entry * 0x80 == IRQ_ENTRY {
                    let Some(b) = branch(at + 16, theirs) else { klog_warn!(Fac::Kernel, "no preemption: firmware vectors out of reach"); return };
                    w.write(0xa9bf_47f0);                       // stp x16, x17, [sp, #-16]!
                    w.add(1).write(0x5800_00b0);                // ldr x16, <word 6>
                    w.add(2).write(0xd61f_0200);                // br x16
                    w.add(3).write(0xa8c1_47f0);                // back here: ldp x16, x17, [sp], #16
                    w.add(4).write(b);                          // b firmware entry
                    ((at + 24) as *mut u64).write(stub as *const () as u64);
                    BACK.store(at + 12, Relaxed);
                } else {
                    let Some(b) = branch(at, theirs) else { klog_warn!(Fac::Kernel, "no preemption: firmware vectors out of reach"); return };
                    w.write(b);
                }
            }
        }
        // SAFETY: make the new instructions visible, then switch tables with interrupts masked.
        unsafe {
            for line in (page..page + 0x800).step_by(64) {
                core::arch::asm!("dc cvau, {0}", "dsb ish", "ic ivau, {0}", "dsb ish", "isb", in(reg) line);
            }
            FIRMWARE_VBAR.store(old, Relaxed);
            cpu::set_vbar(page);
        }
        crate::guard::read_only(page, 4096, true);
        klog_info!(Fac::Kernel, "preemption: vector table at 0x{:x} (firmware's at 0x{:x})", page, old);
    }

    /// Give the firmware its own table back (the kernel is returning).
    pub fn uninstall() {
        let old = FIRMWARE_VBAR.swap(0, Relaxed);
        // SAFETY: the table that was active before `install`.
        if old != 0 { unsafe { cpu::set_vbar(old) } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn who_is_interrupted_and_why() {
        assert_eq!(decide(true, 0, 5, true), Action::Kill);
        assert_eq!(decide(false, 10, 9, false), Action::None);
        assert_eq!(decide(false, 10, 10, true), Action::Yield);      // the task's turn is over first; the services run in the loop
        assert_eq!(decide(false, 0, 99, false), Action::None);       // no slice running: nobody to give way to
        assert_eq!(decide(false, 0, 99, true), Action::Service);
        assert_eq!(decide(false, 10, 9, true), Action::Service);
    }
}
