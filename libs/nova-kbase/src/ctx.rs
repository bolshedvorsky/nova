//! Cooperative tasks (coroutines) for the GUI service: every client program runs on its own stack and hands the CPU back to
//! the service loop when it waits for an event . A task runs until it
//! calls `yield_now()` or its closure returns (the kernel may call it for a client that does not: `preempt.rs`). AArch64 only (the context switch is a few instructions of assembly; other
//! architectures compile a stub that panics, so the pure parts of the crate still build everywhere).
//!
//! Single threaded by design (like the whole kernel): the scheduler context and the "current" pointer are plain statics.
/// Saved callee-saved state of the AArch64 procedure call standard: x19-x30, sp, d8-d15. Offsets are used by the assembly.
#[repr(C)]
#[derive(Default)]
pub(crate) struct Ctx { pub(crate) r: [u64; 12], pub(crate) sp: u64, d: [u64; 8] }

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
