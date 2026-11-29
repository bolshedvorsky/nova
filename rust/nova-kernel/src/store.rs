//! HOME OF THE PHASE-5 "RAM FILE STORE + DISK" AGENT.
//!
//! Intended content (port of src/fs/fs.c and src/kernel/disk.c): the RAM file store mirrored to the boot volume, loaded
//! at boot, `rescan` after programs changed the disk behind the kernel's back, the seeded sample files.
//!
//! Interfaces the rest of the kernel relies on (keep them):
//! * a `StoreFs` type implementing `nova_fs::Fs` (path rules of `nova_fs::path`, case-insensitive): the shell hands it to
//!   every command as `Cx::fs`, replacing the firmware-backed `nova_rt::fs::UefiFs` used today.
//! * `pub fn load()`: called by boot after the disk is opened; logs "volume loaded: N files, M directories in T ms"
//!   (disk facility). Today it only counts the tree on the firmware volume.
//! * `pub fn rescan()`: the `disk_rescan` service and the hook after every program start.
//! * `pub fn read_ini() -> String` / `write_ini(&str)`: nova.ini through the store (today `logfile`/`display` read the
//!   volume directly through `logfile::Volume`).
//! * `disk.rs` (firmware volume access: open/read/write/delete handles, `FirmwareVolume`) is owned by this agent too.
use alloc::string::String;

/// Boot step "load the volume". TODO(phase5): fill the RAM store; today only the census message.
pub fn load() {
    #[cfg(target_os = "uefi")]
    {
        let t0 = crate::platform::ms64();
        let (files, dirs) = crate::disk::census();
        crate::klog_info!(crate::klog::Fac::Disk, "volume loaded: {} files, {} directories in {} ms", files, dirs, crate::platform::ms64() - t0);
    }
}

/// `disk_rescan`: resync the RAM store with the disk. TODO(phase5): nothing to resync yet.
pub fn rescan() { crate::klog_debug!(crate::klog::Fac::Disk, "rescan requested (no RAM store yet)"); }

/// nova.ini as text ("" when missing). TODO(phase5): read through the store.
pub fn read_ini() -> String {
    #[allow(unused_imports)]
    use crate::logfile::Volume;
    crate::platform::system_volume().read_file("nova.ini").map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}
