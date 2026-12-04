//! Computing on the other processor cores (services version 8; kernel side: `kernel/src/smp.rs`).
//!
//! `parallel(parts, f)` calls `f(0..parts)` once each, spread over all cores, the caller's included. `f` only computes:
//! on another core it must not allocate, free, print, touch files or call a service (those trap, and the job fails).
//! With one core, an older kernel, or the cores busy with another program, everything runs on the caller.
use crate::services;
use core::mem::offset_of;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use nova_sys::Services;

/// A part crashed or was cancelled on another core: the results are incomplete.
#[derive(Debug, PartialEq, Eq)]
pub struct Failed;

fn service() -> Option<&'static Services> {
    services().filter(|s| offset_of!(Services, core_busy_us) < s.size as usize)
}

/// The affinity number of the core the program started on; it need not be 0. All ones until `note_boot_core`.
static BOOT_CORE: AtomicU64 = AtomicU64::new(u64::MAX);

fn affinity() -> u64 {
    #[cfg(target_arch = "aarch64")]
    {
        let id: u64;
        // SAFETY: reading the affinity register; programs run at EL1 or EL2.
        unsafe { core::arch::asm!("mrs {0}, mpidr_el1", out(reg) id, options(nomem, nostack)) }
        id & 0xff_00ff_ffff
    }
    #[cfg(not(target_arch = "aarch64"))]
    0
}

/// Called at program start, which is always on the boot core.
pub(crate) fn note_boot_core() { BOOT_CORE.store(affinity(), Ordering::Relaxed); }

/// Is this code running on the core that may call the firmware and the kernel?
pub fn on_boot_core() -> bool {
    let boot = BOOT_CORE.load(Ordering::Relaxed);
    boot == u64::MAX || boot == affinity()
}

/// Cores that can compute, this one included (1 without the service).
pub fn cores() -> u32 { service().map_or(1, |s| unsafe { (s.cores)() }.max(1)) }

/// Microseconds `core` has spent on parts since the boot; None for a core that does not exist.
pub fn core_busy_us(core: u32) -> Option<u64> {
    let s = service()?;
    (core < cores()).then(|| unsafe { (s.core_busy_us)(core) })
}

struct Shared<F> { next: AtomicU32, parts: u32, f: F }

impl<F: Fn(u32)> Shared<F> {
    /// Take parts until none is left.
    fn run(&self) {
        loop {
            let i = self.next.fetch_add(1, Ordering::Relaxed);
            if i >= self.parts { return; }
            (self.f)(i);
        }
    }
}

unsafe extern "efiapi" fn runner<F: Fn(u32)>(arg: *mut u8, _: u32, _: u32) {
    // SAFETY: `arg` is the `Shared<F>` that `parallel` keeps alive until the job is finished.
    unsafe { (*(arg as *const Shared<F>)).run() }
}

/// Call `f(i)` for every `i < parts`, on as many cores as there are.
pub fn parallel<F: Fn(u32) + Sync>(parts: u32, f: F) -> Result<(), Failed> {
    // each core may overshoot the counter by one
    let shared = Shared { next: AtomicU32::new(0), parts: parts.min(u32::MAX - 64), f };
    let others = cores().saturating_sub(1).min(parts.saturating_sub(1));
    let posted = match service() {
        // SAFETY: the runner and its argument stay valid until `job_poll` says the job is over.
        Some(s) if others > 0 => unsafe { (s.job_start)(runner::<F>, &shared as *const Shared<F> as *mut u8, others) == 0 },
        _ => false,
    };
    shared.run();
    if !posted { return Ok(()); }
    let Some(s) = service() else { return Err(Failed) };
    loop {
        match unsafe { (s.job_poll)() } {
            // wait in our own code, where the desktop can preempt us
            0 => for _ in 0..2000 { core::hint::spin_loop() },
            1 => return Ok(()),
            _ => return Err(Failed),
        }
    }
}
