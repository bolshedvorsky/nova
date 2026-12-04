//! Taking turns: while a desktop task runs a command (the Command Prompt's `run_command`), the others keep running.
//!
//! The command gives way when its time slice runs out in program code (`preempt`), when a program sleeps (the firmware's
//! `Stall` is hooked), between the commands of a shell loop, and when a kernel command sleeps. The kernel has one shell
//! session and one capture stack, so what belongs to the command is put aside while it is away: directory, environment,
//! status, captured output, piped input and the program context. Others meanwhile see the session as it was before any
//! command started. Never while the kernel has something borrowed: every one of these points is between operations.
#[cfg(target_os = "uefi")]
use crate::global::Global;
use alloc::vec::Vec;

/// Which tasks have a command running, and the session as it was before the first of them started.
pub struct Book { tasks: Vec<i32>, base: Option<((alloc::string::String, Vec<u8>), i32)> }

impl Book {
    pub const fn new() -> Book { Book { tasks: Vec::new(), base: None } }
    /// `task` starts a command; `session` is what to show the others while it is away.
    pub fn begin(&mut self, task: i32, session: ((alloc::string::String, Vec<u8>), i32)) {
        if self.tasks.is_empty() { self.base = Some(session); }
        self.tasks.push(task);
    }
    /// `task` finished (its latest command).
    pub fn end(&mut self, task: i32) { if let Some(i) = self.tasks.iter().rposition(|&t| t == task) { self.tasks.remove(i); } }
    /// `task` is gone with everything it ran.
    pub fn forget(&mut self, task: i32) { self.tasks.retain(|&t| t != task); }
    pub fn busy(&self, task: i32) -> bool { self.tasks.contains(&task) }
    pub fn base(&self) -> Option<&((alloc::string::String, Vec<u8>), i32)> { self.base.as_ref().filter(|_| !self.tasks.is_empty()) }
}

#[cfg(target_os = "uefi")]
static BOOK: Global<Book> = Global::new(Book::new());

#[cfg(target_os = "uefi")]
pub use imp::*;
#[cfg(not(target_os = "uefi"))]
pub fn begin() {}
#[cfg(not(target_os = "uefi"))]
pub fn end() {}
#[cfg(not(target_os = "uefi"))]
pub fn pass_if_due() {}

#[cfg(target_os = "uefi")]
mod imp {
    use super::*;
    use crate::{console, dos, fault, gui, platform, preempt, services};
    use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
    use nova_sys::Status;

    /// A task gives way at most this often at the voluntary points.
    const EVERY_MS: u64 = 20;
    static LAST: AtomicU64 = AtomicU64::new(0);
    static STALL: AtomicUsize = AtomicUsize::new(0);

    fn session() -> ((alloc::string::String, Vec<u8>), i32) { (dos::snapshot(), dos::status()) }
    fn restore(s: &((alloc::string::String, Vec<u8>), i32)) { dos::restore(&s.0); dos::set_status(s.1); }

    pub fn begin() {
        if !preempt::in_task() { return; }
        let (t, s) = (gui::host::current_task(), session());
        BOOK.with(|b| b.begin(t, s));
    }
    pub fn end() {
        if !preempt::in_task() { return; }
        let t = gui::host::current_task();
        BOOK.with(|b| b.end(t));
    }
    pub fn forget(task: i32) { BOOK.with(|b| b.forget(task)); }
    /// The desktop session is over: nothing is running any more.
    pub fn reset() {
        let base = BOOK.with(|b| { let s = b.base().cloned(); *b = Book::new(); s });
        if let Some(s) = base { restore(&s); console::take_captures(); }
    }

    /// Let the other tasks run, with this one's command state put aside.
    pub fn pass() {
        if !preempt::in_task() { return; }
        let task = gui::host::current_task();
        let aside = BOOK.with(|b| if b.busy(task) { b.base().cloned() } else { None });
        match aside {
            None => preempt::give_way(),                       // a window's own program: nothing of the shell's is in use
            Some(base) => {
                let mine = (session(), console::take_captures(), services::swap_stdin(None), services::take_context());
                restore(&base);
                preempt::give_way();
                restore(&mine.0);
                console::put_captures(mine.1);
                services::swap_stdin(mine.2);
                services::put_context(mine.3);
            }
        }
        LAST.store(platform::ms64(), Relaxed);
    }
    pub fn pass_if_due() { if preempt::in_task() && platform::ms64().wrapping_sub(LAST.load(Relaxed)) >= EVERY_MS { pass(); } }

    #[unsafe(naked)]
    unsafe extern "efiapi" fn stall_entry() { core::arch::naked_asm!("mov x1, x30", "b {}", sym stall) }

    /// A program that sleeps in a desktop task sleeps in short steps and gives way between them.
    unsafe extern "efiapi" fn stall(us: usize, caller: usize) -> Status {
        // SAFETY: the firmware's Stall, saved by `install`.
        let real: unsafe extern "efiapi" fn(usize) -> Status = core::mem::transmute(STALL.load(Relaxed));
        if us < 1000 || !preempt::in_task() || fault::owner(caller as u64).is_none() { return real(us); }
        let end = platform::ms64() + (us as u64).div_ceil(1000);
        loop {
            let now = platform::ms64();
            if now >= end { return 0; }
            real(((end - now) as usize * 1000).min(5000));
            pass_if_due();
        }
    }

    /// Hook `Stall` (boot step).
    pub fn install() {
        let bs = nova_rt::boot_services() as *const _ as *mut usize;
        // SAFETY: slot 3 + 28 of the boot services table is Stall; the replacement has its signature (the naked entry
        // only adds the caller's address in a free register).
        unsafe {
            let slot = bs.add(3 + 28);
            STALL.store(*slot, Relaxed);
            *slot = stall_entry as *const () as usize;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::String;
    fn s(cwd: &str) -> ((String, Vec<u8>), i32) { ((String::from(cwd), Vec::new()), 0) }
    #[test]
    fn the_others_see_the_session_from_before_the_first_command() {
        let mut b = Book::new();
        assert!(b.base().is_none());
        b.begin(1, s("/root"));
        b.begin(2, s("/tmp"));                       // started while 1 was running: not a new base
        assert!(b.busy(1) && b.busy(2) && !b.busy(3));
        assert_eq!(b.base().unwrap().0 .0, "/root");
        b.end(1);
        assert!(!b.busy(1) && b.base().is_some());
        b.forget(2);
        assert!(b.base().is_none());
    }
}
