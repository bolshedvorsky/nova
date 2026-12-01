//! Cooperative tasks (coroutines) for the GUI service: every client program runs on its own stack and hands the CPU back to
//! the service loop when it waits for an event (port of src/gui/task.c). No preemption, no timer: a task runs until it
//! calls `yield_now()` or its closure returns. AArch64 only (the context switch is a few instructions of assembly; other
//! architectures compile a stub that panics, so the pure parts of the crate still build everywhere).
//!
//! Single threaded by design (like the whole kernel): the scheduler context and the "current" pointer are plain statics.
use alloc::alloc::{alloc, dealloc, Layout};
use alloc::boxed::Box;
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicPtr, Ordering};

/// Size of every task stack (2 MiB, as in the C service: a StartImage'd program runs on it).
pub const STACK_SIZE: usize = 2 * 1024 * 1024;

/// Saved callee-saved state of the AArch64 procedure call standard: x19-x30, sp, d8-d15. Offsets are used by the assembly.
#[repr(C)]
#[derive(Default)]
pub(crate) struct Ctx { pub(crate) r: [u64; 12], pub(crate) sp: u64, d: [u64; 8] }

/// Where `yield_now` returns to: the scheduler's own context.
struct Sched(UnsafeCell<Ctx>);
// SAFETY: single-threaded kernel (see module comment).
unsafe impl Sync for Sched {}
static SCHED: Sched = Sched(UnsafeCell::new(Ctx { r: [0; 12], sp: 0, d: [0; 8] }));
static CURRENT: AtomicPtr<Co> = AtomicPtr::new(core::ptr::null_mut());

/// Save the callee-saved state into `*from`, load it from `*to` and "return" into whatever `to` saved (or, for a fresh
/// coroutine, into `co_entry` through the prepared link register). x18 is the platform register and is never touched.
#[cfg(target_arch = "aarch64")]
#[unsafe(naked)]
pub(crate) unsafe extern "C" fn co_switch(from: *mut Ctx, to: *const Ctx) {
    core::arch::naked_asm!(
        "stp x19, x20, [x0, #0]", "stp x21, x22, [x0, #16]", "stp x23, x24, [x0, #32]",
        "stp x25, x26, [x0, #48]", "stp x27, x28, [x0, #64]", "stp x29, x30, [x0, #80]",
        "mov x9, sp", "str x9, [x0, #96]",
        "stp d8, d9, [x0, #104]", "stp d10, d11, [x0, #120]", "stp d12, d13, [x0, #136]", "stp d14, d15, [x0, #152]",
        "ldp x19, x20, [x1, #0]", "ldp x21, x22, [x1, #16]", "ldp x23, x24, [x1, #32]",
        "ldp x25, x26, [x1, #48]", "ldp x27, x28, [x1, #64]", "ldp x29, x30, [x1, #80]",
        "ldr x9, [x1, #96]", "mov sp, x9",
        "ldp d8, d9, [x1, #104]", "ldp d10, d11, [x1, #120]", "ldp d12, d13, [x1, #136]", "ldp d14, d15, [x1, #152]",
        "ret",
    )
}

#[cfg(not(target_arch = "aarch64"))]
pub(crate) unsafe extern "C" fn co_switch(_from: *mut Ctx, _to: *const Ctx) { panic!("cooperative tasks need AArch64"); }

/// True where `co_switch` is real (the host tests of the service run clients only there).
pub const SUPPORTED: bool = cfg!(target_arch = "aarch64");

/// One coroutine: its saved registers, its closure and its stack.
pub struct Co {
    ctx: Ctx,
    entry: Option<Box<dyn FnOnce()>>,
    stack: *mut u8,
    done: bool,
    /// Whatever the creator wants to know about the running task (the GUI service stores the task index).
    pub tag: i32,
}

impl Co {
    /// Prepare a coroutine that will run `f` on a fresh `STACK_SIZE` stack when first resumed. None when out of memory.
    pub fn new(tag: i32, f: Box<dyn FnOnce()>) -> Option<Box<Co>> {
        let layout = Layout::from_size_align(STACK_SIZE, 16).ok()?;
        // SAFETY: non-zero size, valid layout; freed in Drop with the same layout.
        let stack = unsafe { alloc(layout) };
        if stack.is_null() { return None; }
        let top = (stack as u64 + STACK_SIZE as u64) & !15;
        let mut c = Box::new(Co { ctx: Ctx::default(), entry: Some(f), stack, done: false, tag });
        c.ctx.r[11] = co_entry as *const () as usize as u64;      // x30 (link register): where the first switch "returns" to
        c.ctx.sp = top;
        Some(c)
    }
    pub fn done(&self) -> bool { self.done }

    /// Run the coroutine until it yields or finishes. Called from the scheduler (the original stack).
    ///
    /// # Safety
    /// `c` must point to a live `Co` that is not running and is not borrowed elsewhere; the caller must not hold any lock
    /// (`Global::with`) that the coroutine's code may take.
    pub unsafe fn resume(c: *mut Co) {
        if (*c).done { return; }
        let prev = CURRENT.swap(c, Ordering::Relaxed);
        co_switch(SCHED.0.get(), &(*c).ctx);
        CURRENT.store(prev, Ordering::Relaxed);
    }
}

impl Drop for Co {
    fn drop(&mut self) {
        // SAFETY: allocated in `new` with this layout; a finished or abandoned coroutine never runs again.
        unsafe { dealloc(self.stack, Layout::from_size_align_unchecked(STACK_SIZE, 16)); }
    }
}

/// First code a coroutine runs: call its closure, then hand the CPU back for good.
extern "C" fn co_entry() -> ! {
    let c = CURRENT.load(Ordering::Relaxed);
    // SAFETY: `resume` set CURRENT to the live coroutine that is being started.
    unsafe {
        if let Some(f) = (*c).entry.take() { f(); }
        (*c).done = true;
        co_switch(&mut (*c).ctx, SCHED.0.get());
    }
    loop {}                                           // a finished coroutine is never resumed
}

/// Give the CPU back to whoever resumed the running coroutine; a no-op outside a coroutine.
pub fn yield_now() {
    let c = CURRENT.load(Ordering::Relaxed);
    // SAFETY: CURRENT is the running coroutine (set by `resume`).
    if !c.is_null() { unsafe { co_switch(&mut (*c).ctx, SCHED.0.get()); } }
}

/// The tag of the running coroutine, None when the scheduler itself runs.
pub fn current_tag() -> Option<i32> {
    let c = CURRENT.load(Ordering::Relaxed);
    if c.is_null() { None } else { Some(unsafe { (*c).tag }) }
}

#[cfg(all(test, target_arch = "aarch64"))]
mod tests {
    use super::*;
    use alloc::rc::Rc;
    use alloc::vec::Vec;
    use core::cell::RefCell;

    /// The coroutine state is process global: tests that switch must not overlap.
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn two_tasks_interleave_and_finish() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let log = Rc::new(RefCell::new(Vec::<(i32, u32)>::new()));
        let mk = |tag: i32, n: u32| {
            let l = log.clone();
            Co::new(tag, Box::new(move || {
                for i in 0..n { l.borrow_mut().push((current_tag().unwrap(), i)); yield_now(); }
            })).unwrap()
        };
        let (mut a, mut b) = (mk(1, 3), mk(2, 2));
        let (pa, pb): (*mut Co, *mut Co) = (&mut *a, &mut *b);
        assert!(current_tag().is_none());
        for _ in 0..4 { unsafe { Co::resume(pa); Co::resume(pb); } }
        assert!(a.done() && b.done());
        assert_eq!(*log.borrow(), [(1, 0), (2, 0), (1, 1), (2, 1), (1, 2)]);
        assert!(current_tag().is_none());
    }

    #[test]
    fn callee_saved_registers_survive_a_switch() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let out = Rc::new(RefCell::new(0.0f64));
        let o = out.clone();
        let mut c = Co::new(0, Box::new(move || {
            let (mut x, mut f) = (1u64, 1.5f64);                // live across the yield: callee-saved registers / stack
            for _ in 0..5 { x = x * 3 + 1; f *= 1.25; yield_now(); }
            *o.borrow_mut() = x as f64 + f;
        })).unwrap();
        let p: *mut Co = &mut *c;
        let mut spare = 7.25f64;                                 // the scheduler's own state must survive too
        while !c.done() { unsafe { Co::resume(p); } spare += 1.0; }
        assert_eq!(spare, 13.25);
        assert_eq!(*out.borrow(), 364.0 + 1.5 * 1.25f64.powi(5));
    }
}
