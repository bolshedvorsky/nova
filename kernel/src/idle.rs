//! Idle hooks (services v9 `idle_add`): background work of resident images, such as the network service answering ARP
//! and pings. The kernel calls them at safe points while it waits (for a key at the prompt, in the desktop's input loop,
//! in `sleep`), at most every `PERIOD_MS`, never from a firmware callback and never inside another hook.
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
    true
}

/// A safe point: run the hooks when they are due.
pub fn run() { if count() != 0 { run_at(crate::platform::ms64()); } }

#[cfg(test)]
mod tests {
    use super::*;
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "efiapi" fn hook() { CALLS.fetch_add(1, Relaxed); assert!(!run_at(u64::MAX / 2), "no hook runs inside another"); }

    #[test]
    fn hooks_run_when_due_and_not_nested() {
        assert!(!add(0));
        assert!(add(hook as usize));
        assert!(add(hook as usize), "adding twice keeps one");
        assert_eq!(count(), 1);
        let t = LAST.load(Relaxed) + 1000;
        assert!(run_at(t));
        assert_eq!(CALLS.load(Relaxed), 1);
        assert!(!run_at(t + PERIOD_MS - 1), "not again before the period is over");
        assert!(run_at(t + PERIOD_MS));
        assert_eq!(CALLS.load(Relaxed), 2);
    }
}
