//! CPU faults in programs: catch them, end the program, report, keep the system running.
//!
//! The firmware's `EFI_CPU_ARCH_PROTOCOL` lets us hook synchronous exceptions. The handler runs in exception context, so it
//! only records the registers and points the return address at a trampoline; that runs as ordinary code on the program's
//! stack and ends the image with BootServices `Exit` (the same way Ctrl-C does). `exec::run_image` then prints the report.
//! A fault whose PC or link register lies in a program is recovered. The firmware lets only the most recently started
//! program `Exit`; an older desktop client is abandoned with its task instead. A fault elsewhere (the kernel, the firmware
//! on its behalf) cannot be unwound safely: the report is printed and the machine restarts. There is no memory protection: a program that overwrote kernel memory before faulting is not repaired.
use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Exit status of a program ended by a fault (128 + SIGSEGV).
pub const STATUS: usize = 139;
const DEPTH: usize = 16;

/// One running image: handle (0 = free), load address range, start order.
struct Slot { image: AtomicUsize, base: AtomicUsize, end: AtomicUsize, seq: AtomicUsize }
#[allow(clippy::declare_interior_mutable_const)]
const FREE: Slot = Slot { image: AtomicUsize::new(0), base: AtomicUsize::new(0), end: AtomicUsize::new(0), seq: AtomicUsize::new(0) };
// atomics, not a Global: the handler may interrupt code that holds a borrow
static IMAGES: [Slot; DEPTH] = [FREE; DEPTH];
static SEQ: AtomicUsize = AtomicUsize::new(1);

/// A program image is about to start.
pub fn enter(image: usize, base: usize, size: usize) {
    if let Some(s) = IMAGES.iter().find(|s| s.image.load(Relaxed) == 0) {
        s.base.store(base, Relaxed); s.end.store(base.saturating_add(size), Relaxed);
        s.seq.store(SEQ.fetch_add(1, Relaxed), Relaxed); s.image.store(image, Relaxed);
    }
}
/// The image returned (or was ended).
pub fn leave(image: usize) { for s in &IMAGES { if s.image.load(Relaxed) == image { s.image.store(0, Relaxed); } } }

/// The running image whose code contains `address`.
pub fn owner(address: u64) -> Option<usize> {
    IMAGES.iter().filter(|s| (s.base.load(Relaxed) as u64..s.end.load(Relaxed) as u64).contains(&address)).map(|s| s.image.load(Relaxed)).find(|&i| i != 0)
}

/// The image to end for a fault at `pc` called from `lr`: the program whose code either lies in.
pub fn culprit(pc: u64, lr: u64) -> Option<usize> { owner(pc).or_else(|| owner(lr)) }
/// Is `image` the most recently started one (the only one Ctrl-C can `Exit`)?
pub fn newest(image: usize) -> bool {
    IMAGES.iter().filter(|s| s.image.load(Relaxed) != 0).max_by_key(|s| s.seq.load(Relaxed)).is_some_and(|s| s.image.load(Relaxed) == image)
}

/// What the processor said about a fault.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fault { pub esr: u64, pub far: u64, pub pc: u64, pub lr: u64, pub sp: u64, pub base: u64 }

/// The exception class (ESR bits 31..26) in words.
pub fn cause(esr: u64) -> &'static str {
    match esr >> 26 & 0x3f {
        0x00 => "undefined instruction",
        0x07 => "floating point disabled",
        0x20 | 0x21 => "jump to bad address",
        0x22 => "misaligned program counter",
        0x24 | 0x25 => if esr & 0x40 != 0 { "bad memory write" } else { "bad memory read" },
        0x26 => "misaligned stack pointer",
        0x2c => "floating point exception",
        0x2f => "system error",
        0x3c => "breakpoint (abort)",
        _ => "processor exception",
    }
}

fn has_address(esr: u64) -> bool { matches!(esr >> 26 & 0x3f, 0x20..=0x22 | 0x24 | 0x25) }

/// The report shown to the user and logged. `pc` is also given as an offset into the program, for finding the code.
pub fn report(f: &Fault) -> String {
    let mut s = String::from(cause(f.esr));
    if has_address(f.esr) { s.push_str(&format!(" at 0x{:x}", f.far)); }
    s.push_str(&format!(" (pc 0x{:x}", f.pc));
    if f.base != 0 && f.pc >= f.base && f.pc - f.base < 1 << 28 {
        s.push_str(&format!(" = image+0x{:x}", f.pc - f.base));   // (not for a wild jump)
    }
    s.push_str(&format!(", lr 0x{:x}, sp 0x{:x}, esr 0x{:x})", f.lr, f.sp, f.esr));
    s
}

#[cfg(target_os = "uefi")]
pub use imp::{install, take};

#[cfg(target_os = "uefi")]
mod imp {
    use super::*;
    use crate::klog::Fac;
    use crate::{klog_info, klog_warn, platform};
    use core::ffi::c_void;
    use core::ptr::null_mut;
    use core::sync::atomic::AtomicU64;
    use nova_sys::*;

    const CPU_ARCH_GUID: Guid = Guid { a: 0x26baccb1, b: 0x6f42, c: 0x11d4, d: [0xbc, 0xe7, 0x00, 0x80, 0xc7, 0x3c, 0x88, 0x81] };
    const SYNCHRONOUS: isize = 0;
    // EFI_SYSTEM_CONTEXT_AARCH64 as 64-bit words: x0..x28, fp, lr, sp, v0..v31 (two words each), elr, spsr, fpsr, esr, far
    const LR: usize = 30;
    const SP: usize = 31;
    const ELR: usize = 96;
    const ESR: usize = 99;
    const FAR: usize = 100;

    type Handler = unsafe extern "efiapi" fn(kind: isize, context: *mut u64);
    #[repr(C)]
    struct CpuArch {
        flush_data_cache: *mut c_void, enable_interrupt: *mut c_void, disable_interrupt: *mut c_void,
        get_interrupt_state: *mut c_void, init: *mut c_void,
        register_interrupt_handler: unsafe extern "efiapi" fn(*mut CpuArch, isize, Option<Handler>) -> Status,
    }

    /// Image being ended (0 = none), and the registers of its fault.
    static VICTIM: AtomicUsize = AtomicUsize::new(0);
    static LAST: [AtomicU64; 6] = [AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0)];

    fn recorded() -> Fault {
        let v = |i: usize| LAST[i].load(Relaxed);
        Fault { esr: v(0), far: v(1), pc: v(2), lr: v(3), sp: v(4), base: v(5) }
    }

    unsafe extern "efiapi" fn handler(_: isize, c: *mut u64) {
        // SAFETY: the firmware passes the saved context of the interrupted code; it restores from it on return.
        unsafe {
            let (pc, lr) = (*c.add(ELR), *c.add(LR));
            let image = culprit(pc, lr);
            let base = image.and_then(|i| IMAGES.iter().find(|s| s.image.load(Relaxed) == i)).map(|s| s.base.load(Relaxed) as u64).unwrap_or(0);
            let nested = VICTIM.load(Relaxed) != 0;              // a fault while ending a program: give up
            for (a, v) in LAST.iter().zip([*c.add(ESR), *c.add(FAR), pc, lr, *c.add(SP), base]) { a.store(v, Relaxed); }
            match image {
                Some(i) if !nested => { VICTIM.store(i, Relaxed); *c.add(ELR) = recover as *const () as u64; }
                _ => *c.add(ELR) = halt as *const () as u64,
            }
        }
    }

    /// Runs in place of the faulting instruction, on the program's stack.
    extern "C" fn recover() -> ! {
        let image = VICTIM.load(Relaxed);
        crate::interrupt::leave(image);
        crate::smp::drain_image(image);
        // SAFETY: `image` is the most recently started image and we are on its stack: Exit returns from its StartImage.
        unsafe { (nova_rt::boot_services().exit)(image as Handle, STATUS, 0, null_mut()); }
        // Exit refused: not the newest program. A desktop client is dropped together with its task.
        if crate::gui::host::current_task() >= 0 {
            VICTIM.store(0, Relaxed);
            klog_warn!(Fac::Exec, "program crashed: {}", report(&recorded()));
            crate::ps::abandon(image);
            crate::gui::host::abort_current();                    // does not return
        }
        halt()
    }

    /// A fault we cannot recover from: say so and restart.
    extern "C" fn halt() -> ! {
        let text = report(&recorded());
        crate::console::puts("\n*** Nova stopped: ");
        crate::console::puts(&text);
        crate::console::puts("\nRestarting in 10 seconds.\n");
        // SAFETY: Stall only busy-waits.
        unsafe { (nova_rt::boot_services().stall)(10_000_000); }
        platform::reset(platform::Reset::Cold);
        loop {}
    }

    /// The fault that ended `image`, if one did (clears it).
    pub fn take(image: usize) -> Option<Fault> {
        VICTIM.compare_exchange(image, 0, Relaxed, Relaxed).ok().map(|_| recorded())
    }

    /// Hook synchronous exceptions (boot step). Without the hook a fault ends in the firmware's register dump, as before.
    pub fn install() {
        let mut p: *mut c_void = null_mut();
        // SAFETY: LocateProtocol and the protocol layout are those of the PI specification.
        let status = unsafe {
            let r = (nova_rt::boot_services().locate_protocol)(&CPU_ARCH_GUID, null_mut(), &mut p);
            if r != SUCCESS || p.is_null() { r } else {
                let cpu = p as *mut CpuArch;
                ((*cpu).register_interrupt_handler)(cpu, SYNCHRONOUS, Some(handler))
            }
        };
        if status == SUCCESS && !p.is_null() { klog_info!(Fac::Kernel, "fault handler installed"); }
        else { klog_warn!(Fac::Kernel, "no fault handler: firmware status 0x{:x}", status); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_program_whose_code_it_is_gets_the_blame() {
        assert_eq!(culprit(0x1000, 0), None);
        enter(1, 0x1000, 0x100);
        enter(2, 0x2000, 0x100);
        assert_eq!(culprit(0x2010, 0), Some(2));
        assert_eq!(culprit(0x9000, 0x20ff), Some(2));   // a firmware routine called by the program
        assert_eq!(culprit(0x1010, 0x1020), Some(1));   // an older one too
        assert!(newest(2) && !newest(1));
        assert_eq!((owner(0x1010), owner(0x20ff), owner(0x9000)), (Some(1), Some(2), None));
        leave(2);
        assert_eq!(culprit(0x1010, 0), Some(1));
        leave(1);
        assert_eq!(culprit(0x1010, 0), None);
    }
    #[test]
    fn reports() {
        let f = Fault { esr: 0x25 << 26 | 0x40, far: 0x10, pc: 0x2010, lr: 0x2020, sp: 0x3000, base: 0x2000 };
        assert_eq!(report(&f), "bad memory write at 0x10 (pc 0x2010 = image+0x10, lr 0x2020, sp 0x3000, esr 0x94000040)");
        assert_eq!(cause(0x25 << 26), "bad memory read");
        assert_eq!(report(&Fault { pc: 4, ..Default::default() }), "undefined instruction (pc 0x4, lr 0x0, sp 0x0, esr 0x0)");
    }
}
