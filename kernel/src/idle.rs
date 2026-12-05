//! Idle hooks (services v9 `idle_add`): background work of resident images, such as the network service answering ARP
//! and pings. They run at most every `PERIOD_MS`, never from a firmware callback and never inside another hook, at two
//! kinds of safe points:
//! * while the kernel waits (for a key at the prompt, in the desktop's input loop, in `sleep`): `run`;
//! * while a program computes without calling the kernel (a game): the timer interrupt that finds the processor in the
//!   program's own code diverts it (`preempt.rs`, as for Ctrl-C), and the hooks run on the system stack, a stack of their
//!   own, before the program continues: `run_on_system_stack`. So the program and the system services share the
//!   processor like two tasks, although they share one address space.
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};

pub const MAX: usize = 8;
pub const PERIOD_MS: u64 = 10;
static HOOKS: [AtomicUsize; MAX] = [const { AtomicUsize::new(0) }; MAX];
static LAST: AtomicU64 = AtomicU64::new(0);
static BUSY: AtomicBool = AtomicBool::new(false);

/// Add a hook (the address of an `extern "efiapi" fn()`). False when the table is full or `f` is null.
pub fn add(f: usize) -> bool {
    if f == 0 { return false; }
    if HOOKS.iter().any(|h| h.load(Relaxed) == f) { return true; }
    HOOKS.iter().any(|h| h.compare_exchange(0, f, Relaxed, Relaxed).is_ok())
}
pub fn count() -> usize { HOOKS.iter().filter(|h| h.load(Relaxed) != 0).count() }

/// Call every hook if `PERIOD_MS` have passed since the last round (`now` in milliseconds). True when they ran.
pub fn run_at(now: u64) -> bool {
    if count() == 0 || now.wrapping_sub(LAST.load(Relaxed)) < PERIOD_MS { return false; }
    if BUSY.swap(true, Relaxed) { return false; }
    LAST.store(now, Relaxed);
    for h in &HOOKS {
        let f = h.load(Relaxed);
        // SAFETY: only `add` stores here, with the address of a hook of a resident image (which is never unloaded).
        if f != 0 { unsafe { core::mem::transmute::<usize, nova_sys::IdleFn>(f)() } }
    }
    BUSY.store(false, Relaxed);
    ROUNDS.fetch_add(1, Relaxed);
    true
}

/// A safe point: run the hooks when they are due.
pub fn run() { if count() != 0 { run_at(crate::platform::ms64()); } }

/// Are hooks due at `now`? Only atomics: the interrupt handler asks.
pub fn due(now: u64) -> bool { count() != 0 && !BUSY.load(Relaxed) && now.wrapping_sub(LAST.load(Relaxed)) >= PERIOD_MS }

/// Is a round of hooks running? Ctrl-C must then wait (`console::stop_if_interrupted`): ending the program from inside a
/// hook would leave this module and the service marked busy for ever.
pub fn running() -> bool { BUSY.load(Relaxed) }

/// Rounds run from inside a program (by preemption), and all rounds.
static PREEMPTED_ROUNDS: AtomicU64 = AtomicU64::new(0);
pub fn preempted_rounds() -> u64 { PREEMPTED_ROUNDS.load(Relaxed) }
static ROUNDS: AtomicU64 = AtomicU64::new(0);
pub fn rounds() -> u64 { ROUNDS.load(Relaxed) }

#[cfg(target_arch = "aarch64")]
mod system_stack {
    /// 64 KiB for the hooks, apart from the program's stack (which may be nearly full: a game's deep recursion).
    pub const SIZE: usize = 64 * 1024;
    #[repr(C, align(16))]
    pub struct Stack(pub [u8; SIZE]);
    pub static mut STACK: Stack = Stack([0; SIZE]);
    pub const CANARY: u64 = 0x4e6f_7661_5374_6b21;   // "NovaStk!"

    /// Call `f` with `sp` = `top`, then come back to the caller's stack.
    #[unsafe(naked)]
    pub unsafe extern "C" fn call_on(f: extern "C" fn(), top: usize) {
        core::arch::naked_asm!(
            "stp x29, x30, [sp, #-16]!", "mov x29, sp",
            "mov x9, sp", "mov sp, x1", "str x9, [sp, #-16]!",   // the old sp, on the new stack
            "blr x0",
            "ldr x9, [sp], #16", "mov sp, x9",
            "ldp x29, x30, [sp], #16", "ret",
        )
    }
}

extern "C" fn hooks_now() { if run_at(crate::platform::ms64()) { PREEMPTED_ROUNDS.fetch_add(1, Relaxed); } }

/// Run the hooks on the system stack (called from a preempted program, `preempt::act`).
#[cfg(target_arch = "aarch64")]
pub fn run_on_system_stack() {
    use system_stack::*;
    // SAFETY: the stack is used only here, and `run_at` refuses to nest, so one round at a time is on it. The lowest
    // word holds a canary: a round that overflowed is reported rather than left to corrupt what lies below.
    unsafe {
        let base = core::ptr::addr_of_mut!(STACK) as *mut u8;
        let canary = base as *mut u64;
        if canary.read() != CANARY { if canary.read() != 0 { crate::klog_crit!(crate::klog::Fac::Kernel, "the system stack overflowed"); return; } canary.write(CANARY); }
        if BUSY.load(Relaxed) { return; }
        call_on(hooks_now, base as usize + SIZE);
    }
}
#[cfg(not(target_arch = "aarch64"))]
pub fn run_on_system_stack() { hooks_now(); }

#[cfg(test)]
mod tests {
    use super::*;
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "efiapi" fn hook() { CALLS.fetch_add(1, Relaxed); assert!(running()); assert!(!run_at(u64::MAX / 2), "no hook runs inside another"); }

    #[test]
    fn hooks_run_when_due_and_not_nested() {
        assert!(!add(0));
        assert!(add(hook as usize));
        assert!(add(hook as usize), "adding twice keeps one");
        assert_eq!(count(), 1);
        let t = LAST.load(Relaxed) + 1000;
        assert!(run_at(t));
        assert!(!running());
        assert_eq!(CALLS.load(Relaxed), 1);
        assert!(!run_at(t + PERIOD_MS - 1), "not again before the period is over");
        assert!(run_at(t + PERIOD_MS));
        assert_eq!(CALLS.load(Relaxed), 2);
    }
}
