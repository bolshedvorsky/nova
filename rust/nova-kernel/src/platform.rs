//! The few machine-level services the portable modules need, with a firmware implementation (UEFI target) and a
//! harmless host stand-in (so the pure modules compile and test on the Mac).
use crate::logfile::Volume;

/// Milliseconds from the ARM generic timer (monotonic since power-on); 0 on the host.
#[cfg(target_os = "uefi")]
pub fn ms64() -> u64 {
    let (v, f): (u64, u64);
    // SAFETY: reading the virtual counter and its frequency is always allowed at this exception level.
    unsafe { core::arch::asm!("mrs {0}, cntvct_el0", "mrs {1}, cntfrq_el0", out(reg) v, out(reg) f, options(nomem, nostack)); }
    let f = if f == 0 { 1 } else { f };
    (v / f) * 1000 + (v % f) * 1000 / f
}
#[cfg(not(target_os = "uefi"))]
pub fn ms64() -> u64 { 0 }

/// Calendar time from the firmware clock: (year, month, day, hour, minute, second). The host stand-in is fixed
/// (2026-11-28 12:00:00) so `date`/`time` have a golden.
#[cfg(target_os = "uefi")]
pub fn now() -> Option<(u32, u32, u32, u32, u32, u32)> {
    crate::console::time().map(|t| (t.year as u32, t.month as u32, t.day as u32, t.hour as u32, t.minute as u32, t.second as u32))
}
#[cfg(not(target_os = "uefi"))]
pub fn now() -> Option<(u32, u32, u32, u32, u32, u32)> { Some((2026, 11, 28, 12, 0, 0)) }

/// (free, total) RAM in bytes from the firmware memory map (conventional memory / everything but reserved and MMIO).
#[cfg(target_os = "uefi")]
pub fn memory() -> Option<(u64, u64)> {
    type GetMap = unsafe extern "efiapi" fn(*mut usize, *mut u8, *mut usize, *mut usize, *mut u32) -> nova_sys::Status;
    let mut buf = alloc::vec![0u8; 64 * 1024];
    let (mut size, mut key, mut dsz, mut ver) = (buf.len(), 0usize, 0usize, 0u32);
    // SAFETY: GetMemoryMap(size, buffer, key, descriptor size, version) with a buffer of `size` bytes.
    let rc = unsafe { let f: GetMap = core::mem::transmute(nova_rt::boot_services().get_memory_map); f(&mut size, buf.as_mut_ptr(), &mut key, &mut dsz, &mut ver) };
    if rc != nova_sys::SUCCESS || dsz < 32 { return None; }
    let (mut total, mut free) = (0u64, 0u64);
    let mut off = 0;
    while off + dsz <= size {
        // descriptor: type u32 @0, physical @8, virtual @16, pages u64 @24 (UEFI spec)
        let ty = u32::from_le_bytes(buf[off..off + 4].try_into().ok()?);
        let pages = u64::from_le_bytes(buf[off + 24..off + 32].try_into().ok()?);
        let bytes = pages * 4096;
        if ty != 0 && ty != 11 && ty != 12 { total += bytes; }
        if ty == 7 { free += bytes; }
        off += dsz;
    }
    Some((free, total))
}
#[cfg(not(target_os = "uefi"))]
pub fn memory() -> Option<(u64, u64)> { Some((900 << 20, 1024 << 20)) }

/// The boot volume (firmware file protocol; nothing on the host).
#[cfg(target_os = "uefi")]
pub fn system_volume() -> &'static dyn Volume { &crate::disk::FirmwareVolume }
#[cfg(not(target_os = "uefi"))]
pub fn system_volume() -> &'static dyn Volume { &crate::logfile::NoVolume }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reset { Cold, Shutdown }

/// PSCI 0.2 function ids (SMCCC fast calls): SYSTEM_OFF and SYSTEM_RESET.
#[cfg(target_os = "uefi")]
const PSCI_SYSTEM_OFF: u64 = 0x8400_0008;
#[cfg(target_os = "uefi")]
const PSCI_SYSTEM_RESET: u64 = 0x8400_0009;

/// Issue a PSCI call through the HVC conduit; the call does not return when it succeeds.
#[cfg(target_os = "uefi")]
fn psci(function: u64) {
    // SAFETY: a PSCI system call takes only x0 = function id; on failure it returns an error code in x0 and execution continues.
    unsafe { core::arch::asm!("hvc #0", inout("x0") function => _, out("x1") _, out("x2") _, out("x3") _, options(nostack)) }
}

/// Restart or power off (flushes the log first). Never returns on the machine.
pub fn reset(kind: Reset) {
    crate::klog::global().flush();
    #[cfg(target_os = "uefi")]
    {
        // The VirtualBox ARM firmware's ResetSystem is broken (shutdown ends in a synchronous exception, reboot does nothing:
        // found on the VM), so ask the hypervisor directly with PSCI first (HVC conduit), then fall back to the firmware call.
        psci(match kind { Reset::Cold => PSCI_SYSTEM_RESET, Reset::Shutdown => PSCI_SYSTEM_OFF });
        // SAFETY: RuntimeServices layout per the UEFI spec (see console::runtime); ResetSystem does not return.
        unsafe { crate::console::reset_system(kind) }
    }
    #[cfg(not(target_os = "uefi"))]
    let _ = kind;
}

#[cfg(test)]
mod tests {
    #[test]
    fn host_stand_ins() {
        assert_eq!(super::ms64(), 0);
        assert!(!super::system_volume().available());
    }
}
