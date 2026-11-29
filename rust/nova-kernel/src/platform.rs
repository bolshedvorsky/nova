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

/// The boot volume (firmware file protocol; nothing on the host).
#[cfg(target_os = "uefi")]
pub fn system_volume() -> &'static dyn Volume { &crate::disk::FirmwareVolume }
#[cfg(not(target_os = "uefi"))]
pub fn system_volume() -> &'static dyn Volume { &crate::logfile::NoVolume }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reset { Cold, Shutdown }

/// Restart or power off (flushes the log first). Never returns on the machine.
pub fn reset(kind: Reset) {
    crate::klog::global().flush();
    #[cfg(target_os = "uefi")]
    {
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
