//! The one pattern for kernel global state: `static X: Global<T>`, accessed with `X.with(|t| ...)`.
//!
//! Nova's kernel is single threaded: the only code that interrupts it is a firmware callback (the USB tablet transfer),
//! and that code never touches a `Global` (it uses atomics and `klog`, which is lock free by design). So a `RefCell`
//! behind an `unsafe impl Sync` is sound, and a nested `with` on the same global panics instead of aliasing (a bug, not
//! a data race). Rule: never keep a `with` open across a call that may use the same global (firmware `StartImage`,
//! command dispatch, anything that prints through the console).
use core::cell::RefCell;

pub struct Global<T>(RefCell<T>);

// SAFETY: single-threaded kernel; see the module comment (callbacks do not use Global).
unsafe impl<T> Sync for Global<T> {}

impl<T> Global<T> {
    pub const fn new(v: T) -> Global<T> { Global(RefCell::new(v)) }
    /// Run `f` with exclusive access to the value.
    pub fn with<R>(&self, f: impl FnOnce(&mut T) -> R) -> R { f(&mut self.0.borrow_mut()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn with_gives_access() {
        static G: Global<u32> = Global::new(1);
        G.with(|v| *v += 4);
        assert_eq!(G.with(|v| *v), 5);
    }
    #[test]
    #[should_panic]
    fn nested_with_is_caught() {
        static G: Global<u32> = Global::new(0);
        G.with(|_| G.with(|_| ()));
    }
}
