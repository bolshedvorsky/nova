//! Cooperative kernel threads (Pintos appendix A, adapted): a thread is a control block plus its own stack; the CPU
//! changes hands only inside `yield_now`, `block` and `exit`, never behind the running code's back. A new thread starts
//! through a faked first frame (link register = `thread_entry`) and ends in `exit`. The thread that was running when the
//! first call came in (the shell, the GUI service loop) becomes thread 0 and keeps its own stack.
//!
//! Every thread stack carries a canary word at its lowest address, checked at each switch (a stack overflow panics with
//! the thread's name instead of corrupting the heap). On top of block/unblock sit `Semaphore`, `Lock` and `Condvar`
//! (Mesa semantics: a woken waiter re-checks its condition). Cooperative scheduling means there is no interrupt masking
//! anywhere: these types are plain `Cell`/`RefCell` state.
//!
//! Single threaded by design, like the rest of the kernel: the scheduler is a plain static. AArch64 only (the switch is
//! `ctx::co_switch`); on other architectures the pure parts still build.
use crate::ctx::{co_switch, Ctx};
use alloc::alloc::{alloc, dealloc, Layout};
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell, UnsafeCell};

/// Stack size of a spawned thread.
pub const STACK_SIZE: usize = 256 * 1024;
/// Written at the lowest address of every thread stack.
const CANARY: u64 = 0x4E4F_5641_5354_4B21; // "NOVASTK!"

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State { Running, Ready, Blocked, Dead }

/// Thread control block.
pub struct Thread {
    ctx: Ctx,
    id: u32,
    name: String,
    state: State,
    stack: *mut u8,                       // null for thread 0 (it runs on the original stack)
    stack_size: usize,
    /// Whoever spawned the thread can label it (the GUI service stores the client task slot); -1 = none.
    tag: i32,
    /// An abandoned thread's stack is leaked on purpose (the firmware may still refer to it).
    keep_stack: bool,
    /// Set by `resume`: the thread that gets the CPU back on `yield_to_parent` and when this one ends.
    parent: Tp,
    entry: Option<Box<dyn FnOnce()>>,
}

impl Drop for Thread {
    fn drop(&mut self) {
        // SAFETY: allocated in `spawn` with this layout; a dead thread never runs again.
        if !self.stack.is_null() && !self.keep_stack { unsafe { dealloc(self.stack, Layout::from_size_align_unchecked(self.stack_size, 16)); } }
    }
}

type Tp = *mut Thread;

struct Sched { cur: Tp, ready: VecDeque<Tp>, all: Vec<Box<Thread>>, next_id: u32 }
struct Global(UnsafeCell<Option<Sched>>);
// SAFETY: single-threaded kernel (see module comment).
unsafe impl Sync for Global {}
static SCHED: Global = Global(UnsafeCell::new(None));

/// The scheduler, created on first use with the caller as thread 0.
fn sched() -> &'static mut Sched {
    // SAFETY: single-threaded; callers never keep the reference across a switch.
    let s = unsafe { &mut *SCHED.0.get() };
    s.get_or_insert_with(|| {
        let mut main = Box::new(Thread { ctx: Ctx::default(), id: 0, name: String::from("main"), state: State::Running,
                                         stack: core::ptr::null_mut(), stack_size: 0, tag: -1, keep_stack: false, parent: core::ptr::null_mut(), entry: None });
        let cur: Tp = &mut *main;
        Sched { cur, ready: VecDeque::new(), all: alloc::vec![main], next_id: 1 }
    })
}

fn canary_ok(t: Tp) -> bool {
    // SAFETY: a live thread; spawned stacks are at least 8 bytes.
    unsafe { (*t).stack.is_null() || (*((*t).stack as *const u64)) == CANARY }
}

fn check_canary(t: Tp) {
    if !canary_ok(t) { panic!("stack overflow in thread {} '{}'", unsafe { (*t).id }, unsafe { &(*t).name }); }
}

/// Free the stacks of threads that exited (never the running one: it cannot free the stack it stands on).
fn reap() {
    let s = sched();
    let cur = s.cur;
    s.all.retain(|t| t.state != State::Dead || (&**t as *const Thread as Tp) == cur);
}

/// Switch away from the running thread, which the caller has already put in the state it wants (Ready+queued, Blocked
/// or Dead). Returns when this thread is scheduled again.
fn schedule() {
    let s = sched();
    let prev = s.cur;
    check_canary(prev);
    let next = match s.ready.pop_front() {
        Some(n) => n,
        // SAFETY: `prev` is the live running thread.
        None if unsafe { (*prev).state } == State::Running => return,
        None => panic!("deadlock: thread '{}' cannot continue and nothing is runnable", unsafe { &(*prev).name }),
    };
    if next == prev { unsafe { (*prev).state = State::Running; } return; }
    check_canary(next);
    // SAFETY: both are live control blocks owned by `all`; `next` is not running.
    unsafe {
        (*next).state = State::Running;
        s.cur = next;
        co_switch(&mut (*prev).ctx, &(*next).ctx);
    }
    reap();                               // back on `prev`'s stack
}

/// Hand the CPU directly to `next` (no run queue involved); returns when `prev` is given the CPU again.
fn switch_to(prev: Tp, next: Tp) {
    check_canary(prev);
    check_canary(next);
    // SAFETY: both are live control blocks owned by `all`; `next` is not running.
    unsafe {
        (*next).state = State::Running;
        sched().cur = next;
        co_switch(&mut (*prev).ctx, &(*next).ctx);
    }
    reap();
}

/// First code of a new thread: run the closure, then leave for good.
extern "C" fn thread_entry() -> ! {
    reap();
    let cur = sched().cur;
    // SAFETY: `schedule` made this thread current before switching to it.
    let f = unsafe { (*cur).entry.take() };
    if let Some(f) = f { f(); }
    exit()
}

/// End the running thread where it stands, keeping its stack (something may still refer to it): for a client that crashed.
pub fn abort() -> ! {
    // SAFETY: the running thread.
    unsafe { (*sched().cur).keep_stack = true; }
    exit()
}

/// End the running thread. The last runnable thread must not be the one exiting (thread 0 is the owner of the system).
pub fn exit() -> ! {
    let cur = sched().cur;
    // SAFETY: the running thread.
    if unsafe { (*cur).id } == 0 { panic!("thread 0 cannot exit"); }
    unsafe { (*cur).state = State::Dead; }
    // SAFETY: the running thread; a resumed thread goes back to whoever resumed it.
    let parent = unsafe { (*cur).parent };
    if parent.is_null() { schedule(); } else { switch_to(cur, parent); }
    unreachable!("a dead thread was scheduled")
}

/// Let the other ready threads run; returns when this one is next in line (at once when it is alone).
pub fn yield_now() {
    let s = sched();
    let cur = s.cur;
    // SAFETY: the running thread.
    unsafe { (*cur).state = State::Ready; }
    s.ready.push_back(cur);
    schedule();
}

/// Run `h` until it calls `yield_to_parent` or ends, then return (the coroutine style used by the GUI service: the caller
/// decides the order in which threads get the CPU, the run queue is not involved). No-op for a finished thread.
pub fn resume(h: &JoinHandle) {
    if h.finished() { return; }
    let prev = sched().cur;
    assert!(prev != h.t, "a thread cannot resume itself");
    // SAFETY: `h` is unfinished, so its control block is alive; `prev` is the running thread.
    unsafe { (*h.t).parent = prev; (*prev).state = State::Blocked; }
    switch_to(prev, h.t);
}

/// Give the CPU back to the thread that resumed this one; a no-op in a thread nobody resumed.
pub fn yield_to_parent() {
    let cur = sched().cur;
    // SAFETY: the running thread.
    let parent = unsafe { (*cur).parent };
    if parent.is_null() { return; }
    unsafe { (*cur).state = State::Ready; }
    switch_to(cur, parent);
}

/// Stop the running thread until someone calls `unblock` on it. Callers record the thread (`current`) first.
pub fn block() {
    let cur = sched().cur;
    // SAFETY: the running thread.
    unsafe { (*cur).state = State::Blocked; }
    schedule();
}

/// Make a blocked thread ready (it runs when the scheduler reaches it; the caller keeps running).
pub fn unblock(t: ThreadRef) {
    // SAFETY: references are only handed out for live threads, and a blocked thread cannot have been freed.
    unsafe {
        if (*t.0).state != State::Blocked { return; }
        (*t.0).state = State::Ready;
    }
    sched().ready.push_back(t.0);
}

/// Identity of a thread, valid while it has not exited (waiters in the sync types are always alive: they are blocked).
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ThreadRef(Tp);

pub fn current() -> ThreadRef { ThreadRef(sched().cur) }
pub fn current_id() -> u32 { unsafe { (*sched().cur).id } }
/// The tag the running thread was spawned with; None for threads without one (and for thread 0).
pub fn current_tag() -> Option<i32> { let t = unsafe { (*sched().cur).tag }; if t >= 0 { Some(t) } else { None } }
pub fn current_name() -> String { unsafe { (*sched().cur).name.clone() } }
/// Number of threads that exist (not yet reaped), thread 0 included.
pub fn count() -> usize { sched().all.len() }

/// A spawned thread: wait for it with `join`.
#[derive(Clone)]
pub struct JoinHandle { t: Tp, id: u32, done: Rc<Semaphore> }

impl JoinHandle {
    pub fn id(&self) -> u32 { self.id }
    /// Block until the thread's closure has returned.
    pub fn join(self) { self.done.down(); }
    /// Has the closure returned?
    pub fn finished(&self) -> bool { self.done.value.get() > 0 }
    /// Give up on a thread that will not finish: it is never scheduled again and its stack is leaked on purpose. Must not
    /// be called for the running thread. A thread blocked on a semaphore stays in that semaphore's wait list.
    pub fn abandon(self) {
        if self.finished() { return; }
        let s = sched();
        assert!(s.cur != self.t, "a thread cannot abandon itself");
        s.ready.retain(|&p| p != self.t);
        // SAFETY: the thread has not finished, so it is still in `all` (reaping only removes dead threads).
        unsafe { (*self.t).keep_stack = true; (*self.t).state = State::Dead; }
    }
    /// Is the stack canary of the thread intact (false once it has overflowed; always true after it ended)?
    pub fn stack_ok(&self) -> bool { self.done.value.get() > 0 || canary_ok(self.t) }
}

/// Create a ready thread that runs `f` on its own stack. None when out of memory. It first runs when the creator
/// yields or blocks.
pub fn spawn(name: &str, f: Box<dyn FnOnce()>) -> Option<JoinHandle> { spawn_ex(name, -1, STACK_SIZE, f) }

/// `spawn` with a tag (see `current_tag`) and a chosen stack size (the GUI clients get 2 MiB: programs run on it).
pub fn spawn_ex(name: &str, tag: i32, stack_size: usize, f: Box<dyn FnOnce()>) -> Option<JoinHandle> { spawn_inner(name, tag, stack_size, true, f) }

/// Like `spawn_ex`, but the thread is not put on the run queue: it only runs when someone `resume`s it.
pub fn spawn_parked(name: &str, tag: i32, stack_size: usize, f: Box<dyn FnOnce()>) -> Option<JoinHandle> { spawn_inner(name, tag, stack_size, false, f) }

fn spawn_inner(name: &str, tag: i32, stack_size: usize, queued: bool, f: Box<dyn FnOnce()>) -> Option<JoinHandle> {
    let layout = Layout::from_size_align(stack_size, 16).ok()?;
    // SAFETY: non-zero size, valid layout; freed in `Thread::drop` with the same layout.
    let stack = unsafe { alloc(layout) };
    if stack.is_null() { return None; }
    // SAFETY: the stack is at least 8 bytes and 16-aligned.
    unsafe { (stack as *mut u64).write(CANARY); }
    let done = Rc::new(Semaphore::new(0));
    let d = done.clone();
    let s = sched();
    let id = s.next_id;
    s.next_id += 1;
    let mut t = Box::new(Thread {
        ctx: Ctx::default(), id, name: String::from(name), state: State::Ready, stack, stack_size, tag, keep_stack: false, parent: core::ptr::null_mut(),
        entry: Some(Box::new(move || { f(); d.up(); })),
    });
    t.ctx.r[11] = thread_entry as *const () as usize as u64;          // x30: where the first switch "returns" to
    t.ctx.sp = (stack as u64 + stack_size as u64) & !15;
    let p: Tp = &mut *t;
    s.all.push(t);
    if queued { s.ready.push_back(p); }
    Some(JoinHandle { t: p, id, done })
}

/// Counting semaphore.
pub struct Semaphore { value: Cell<u32>, waiters: RefCell<VecDeque<ThreadRef>> }

impl Semaphore {
    pub fn new(value: u32) -> Semaphore { Semaphore { value: Cell::new(value), waiters: RefCell::new(VecDeque::new()) } }
    pub fn value(&self) -> u32 { self.value.get() }
    /// P: wait until the value is positive, then take one.
    pub fn down(&self) {
        while self.value.get() == 0 {
            self.waiters.borrow_mut().push_back(current());
            block();
        }
        self.value.set(self.value.get() - 1);
    }
    /// Take one if available, without waiting.
    pub fn try_down(&self) -> bool {
        if self.value.get() == 0 { return false; }
        self.value.set(self.value.get() - 1);
        true
    }
    /// V: add one and wake the longest waiter.
    pub fn up(&self) {
        self.value.set(self.value.get() + 1);
        let w = self.waiters.borrow_mut().pop_front();
        if let Some(t) = w { unblock(t); }
    }
}

/// Mutual exclusion; not recursive, only the holder may release (violations panic: they are kernel bugs).
pub struct Lock { sem: Semaphore, holder: Cell<Option<ThreadRef>> }

impl Lock {
    pub fn new() -> Lock { Lock { sem: Semaphore::new(1), holder: Cell::new(None) } }
    pub fn held_by_current(&self) -> bool { self.holder.get() == Some(current()) }
    pub fn acquire(&self) {
        assert!(!self.held_by_current(), "lock acquired twice by the same thread");
        self.sem.down();
        self.holder.set(Some(current()));
    }
    pub fn try_acquire(&self) -> bool {
        assert!(!self.held_by_current(), "lock acquired twice by the same thread");
        if !self.sem.try_down() { return false; }
        self.holder.set(Some(current()));
        true
    }
    pub fn release(&self) {
        assert!(self.held_by_current(), "lock released by a thread that does not hold it");
        self.holder.set(None);
        self.sem.up();
    }
}

impl Default for Lock { fn default() -> Self { Self::new() } }

/// Condition variable (Mesa): `wait` releases the lock, sleeps, and takes the lock again; re-check the condition in a loop.
pub struct Condvar { waiters: RefCell<VecDeque<Rc<Semaphore>>> }

impl Condvar {
    pub fn new() -> Condvar { Condvar { waiters: RefCell::new(VecDeque::new()) } }
    pub fn wait(&self, lock: &Lock) {
        assert!(lock.held_by_current(), "Condvar::wait without holding the lock");
        let s = Rc::new(Semaphore::new(0));
        self.waiters.borrow_mut().push_back(s.clone());
        lock.release();
        s.down();
        lock.acquire();
    }
    /// Wake one waiter (the caller holds the lock).
    pub fn signal(&self, lock: &Lock) {
        assert!(lock.held_by_current(), "Condvar::signal without holding the lock");
        let w = self.waiters.borrow_mut().pop_front();
        if let Some(s) = w { s.up(); }
    }
    pub fn broadcast(&self, lock: &Lock) {
        while !self.waiters.borrow().is_empty() { self.signal(lock); }
    }
}

impl Default for Condvar { fn default() -> Self { Self::new() } }

#[cfg(all(test, target_arch = "aarch64"))]
mod tests {
    use super::*;
    use core::cell::RefCell;

    /// The scheduler is process global: tests that switch must not overlap.
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn log() -> Rc<RefCell<Vec<String>>> { Rc::new(RefCell::new(Vec::new())) }

    #[test]
    fn threads_interleave_on_yield_and_exit() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let l = log();
        let mk = |name: &'static str, n: u32| {
            let l = l.clone();
            spawn(name, Box::new(move || { for i in 0..n { l.borrow_mut().push(format!("{name}{i}")); yield_now(); } })).unwrap()
        };
        let (a, b) = (mk("a", 3), mk("b", 2));
        assert_eq!(count(), 3);
        a.join(); b.join();
        assert_eq!(*l.borrow(), ["a0", "b0", "a1", "b1", "a2"]);
        yield_now();                                            // lets the reaper run on the next switch
        assert_eq!(count(), 1);
        assert_eq!(current_id(), 0);
    }

    #[test]
    fn yield_alone_returns_at_once() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        yield_now();
        assert_eq!(current_name(), "main");
    }

    #[test]
    fn semaphore_hands_over_in_fifo_order() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let sem = Rc::new(Semaphore::new(0));
        let l = log();
        let hs: Vec<_> = (0..3).map(|i| {
            let (s, l) = (sem.clone(), l.clone());
            spawn("w", Box::new(move || { s.down(); l.borrow_mut().push(format!("woke{i}")); })).unwrap()
        }).collect();
        yield_now();                                            // all three block on the semaphore
        assert!(l.borrow().is_empty());
        sem.up(); sem.up(); sem.up();
        for h in hs { h.join(); }
        assert_eq!(*l.borrow(), ["woke0", "woke1", "woke2"]);
        assert_eq!(sem.value(), 0);
    }

    #[test]
    fn lock_gives_mutual_exclusion_across_yields() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let lock = Rc::new(Lock::new());
        let counter = Rc::new(Cell::new(0u32));
        let inside = Rc::new(Cell::new(0u32));
        let hs: Vec<_> = (0..4).map(|_| {
            let (lk, c, ins) = (lock.clone(), counter.clone(), inside.clone());
            spawn("inc", Box::new(move || {
                for _ in 0..5 {
                    lk.acquire();
                    ins.set(ins.get() + 1);
                    assert_eq!(ins.get(), 1, "two threads in the critical section");
                    let v = c.get(); yield_now(); c.set(v + 1);   // a lost update without the lock
                    ins.set(ins.get() - 1);
                    lk.release();
                    yield_now();
                }
            })).unwrap()
        }).collect();
        for h in hs { h.join(); }
        assert_eq!(counter.get(), 20);
        assert!(lock.try_acquire());
        assert!(lock.held_by_current());
        lock.release();
    }

    #[test]
    fn condvar_producer_consumer() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        struct Q { lock: Lock, cv: Condvar, items: RefCell<VecDeque<u32>> }
        let q = Rc::new(Q { lock: Lock::new(), cv: Condvar::new(), items: RefCell::new(VecDeque::new()) });
        let got = Rc::new(RefCell::new(Vec::new()));
        let consumer = {
            let (q, got) = (q.clone(), got.clone());
            spawn("consumer", Box::new(move || {
                while got.borrow().len() < 5 {
                    q.lock.acquire();
                    while q.items.borrow().is_empty() { q.cv.wait(&q.lock); }
                    let v = q.items.borrow_mut().pop_front().unwrap();
                    got.borrow_mut().push(v);
                    q.lock.release();
                }
            })).unwrap()
        };
        for v in 10..15 {
            q.lock.acquire();
            q.items.borrow_mut().push_back(v);
            q.cv.signal(&q.lock);
            q.lock.release();
            yield_now();
        }
        consumer.join();
        assert_eq!(*got.borrow(), [10, 11, 12, 13, 14]);
    }

    #[test]
    fn broadcast_wakes_everyone() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let (lock, cv, go) = (Rc::new(Lock::new()), Rc::new(Condvar::new()), Rc::new(Cell::new(false)));
        let woke = Rc::new(Cell::new(0u32));
        let hs: Vec<_> = (0..3).map(|_| {
            let (lock, cv, go, woke) = (lock.clone(), cv.clone(), go.clone(), woke.clone());
            spawn("w", Box::new(move || {
                lock.acquire();
                while !go.get() { cv.wait(&lock); }
                woke.set(woke.get() + 1);
                lock.release();
            })).unwrap()
        }).collect();
        yield_now();
        lock.acquire(); go.set(true); cv.broadcast(&lock); lock.release();
        for h in hs { h.join(); }
        assert_eq!(woke.get(), 3);
    }

    #[test]
    fn canary_detects_a_smashed_stack() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let gate = Rc::new(Semaphore::new(0));
        let g = gate.clone();
        let h = spawn("victim", Box::new(move || g.down())).unwrap();
        yield_now();
        assert!(h.stack_ok());
        // SAFETY: the stack of a live blocked thread; restored right away.
        unsafe { (*h.t).stack.cast::<u64>().write(0); }
        assert!(!h.stack_ok());
        unsafe { (*h.t).stack.cast::<u64>().write(CANARY); }
        assert!(h.stack_ok());
        gate.up();
        h.join();
    }

    #[test]
    fn tags_and_stack_size_belong_to_the_spawned_thread() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(current_tag(), None);
        let seen = Rc::new(Cell::new(-5));
        let s = seen.clone();
        let h = spawn_ex("tagged", 7, 64 * 1024, Box::new(move || { s.set(current_tag().unwrap_or(-9)); })).unwrap();
        assert!(!h.finished());
        h.join();
        assert_eq!(seen.get(), 7);
        assert_eq!(current_tag(), None);
    }

    #[test]
    fn an_abandoned_thread_never_runs_again_and_finished_ones_are_noticed() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let ran = Rc::new(Cell::new(0u32));
        let r = ran.clone();
        let stuck = spawn("loop", Box::new(move || loop { r.set(r.get() + 1); yield_now(); })).unwrap();
        let quick = spawn("quick", Box::new(|| {})).unwrap();
        yield_now();
        assert_eq!(ran.get(), 1);
        assert!(quick.finished() && !stuck.finished());
        stuck.abandon();
        for _ in 0..3 { yield_now(); }
        assert_eq!(ran.get(), 1, "an abandoned thread is not scheduled any more");
        quick.abandon();                                       // already finished: a no-op
    }

    #[test]
    fn resume_runs_exactly_one_thread_until_it_yields_to_its_parent() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let l = log();
        let mk = |name: &'static str, n: u32| {
            let l = l.clone();
            spawn_parked(name, 1, 64 * 1024, Box::new(move || { for i in 0..n { l.borrow_mut().push(format!("{name}{i}")); yield_to_parent(); } })).unwrap()
        };
        let (a, b) = (mk("a", 2), mk("b", 1));
        yield_now();                                            // parked threads are not on the run queue
        assert!(l.borrow().is_empty());
        resume(&a); resume(&b); resume(&a);
        assert_eq!(*l.borrow(), ["a0", "b0", "a1"]);
        assert!(!a.finished() && !b.finished());
        resume(&b); resume(&a);
        assert!(a.finished() && b.finished());
        resume(&a);                                             // finished: a no-op
        assert_eq!(l.borrow().len(), 3);
        assert_eq!(current_id(), 0);
    }
}
