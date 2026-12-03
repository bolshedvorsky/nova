//! Ctrl-C: the sticky "interrupt requested" flag and the stack of running program images.
//!
//! The flag is set by a firmware key notification (`console::install_ctrl_c`), so it is noticed while a program owns the
//! processor, without taking the keystroke away from it. It is acted on as follows:
//! * built-in commands and batch files see it through `Io::interrupted` and stop;
//! * a program is ended (BootServices `Exit`, status `STATUS`) at its next console output or file-traffic report;
//! * a program that reads the Ctrl-C itself (an editor) takes the request with it (`consumed`).
//! The desktop and its client programs are `protect`ed. A program that neither prints nor does file I/O is stopped from the
//! timer interrupt (`preempt`).
use crate::global::Global;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};

/// Exit status of a stopped program (128 + SIGINT).
pub const STATUS: usize = 130;

static PENDING: AtomicBool = AtomicBool::new(false);
static PROTECT_NEXT: AtomicBool = AtomicBool::new(false);
/// (image handle, may be stopped), innermost last: UEFI `Exit` works only for the most recently started image.
static STACK: Global<Vec<(usize, bool)>> = Global::new(Vec::new());

/// The image Ctrl-C ended last (0 = none), so that its resources are given back.
static STOPPED: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
pub fn stopped(image: usize) { STOPPED.store(image, Ordering::Relaxed); }
/// Was `image` ended by Ctrl-C? (Asked once.)
pub fn take_stopped(image: usize) -> bool { STOPPED.compare_exchange(image, 0, Ordering::Relaxed, Ordering::Relaxed).is_ok() }

/// Ctrl-C was typed. Only stores an atomic: callable from a firmware notification.
pub fn raise() { PENDING.store(true, Ordering::Relaxed); }
pub fn pending() -> bool { PENDING.load(Ordering::Relaxed) }
/// Forget the request (a new command line starts).
pub fn clear() { PENDING.store(false, Ordering::Relaxed); }
/// The running program read Ctrl-C as ordinary input.
pub fn consumed() { clear(); }

/// The next program started must never be stopped (the desktop, desktop clients).
pub fn protect_next() { PROTECT_NEXT.store(true, Ordering::Relaxed); }
/// A program image is about to start.
pub fn enter(image: usize) {
    let killable = !PROTECT_NEXT.swap(false, Ordering::Relaxed);
    STACK.with(|s| s.push((image, killable)));
}
/// The image returned (or was stopped).
pub fn leave(image: usize) { STACK.with(|s| if let Some(i) = s.iter().rposition(|e| e.0 == image) { s.remove(i); }); }
/// Is `image` a running program that may not be stopped (a desktop client)?
pub fn is_protected(image: usize) -> bool { STACK.with(|s| s.iter().any(|e| e.0 == image && !e.1)) }
/// Is the innermost running program one that may be stopped? (False when no program runs.)
pub fn in_killable_program() -> bool { STACK.with(|s| s.last().is_some_and(|e| e.1)) }
/// The image to stop now, if a request is pending and the innermost program may be stopped.
pub fn victim() -> Option<usize> {
    if !pending() { return None; }
    STACK.with(|s| s.last().filter(|e| e.1).map(|e| e.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_innermost_unprotected_program_is_stopped() {
        clear();
        assert!(victim().is_none() && !in_killable_program());
        raise();
        assert!(victim().is_none());                    // no program: the shell handles the flag itself
        protect_next(); enter(1);                       // the desktop
        assert!(victim().is_none());
        enter(2);                                       // a command it runs
        assert_eq!(victim(), Some(2));
        protect_next(); enter(3);                       // a client on top
        assert!(victim().is_none());
        leave(3);
        assert_eq!(victim(), Some(2));
        consumed();                                     // the program read the key
        assert!(victim().is_none() && in_killable_program());
        leave(2); leave(1);
        assert!(!in_killable_program());
    }
}
