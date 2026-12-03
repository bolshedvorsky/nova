//! Guarding the kernel against stray writes: its code and constants (and the vector table, and page zero) are made
//! read-only, so a program that writes there faults and is ended instead of silently breaking the system. This catches
//! bugs, not hostile code: everything still runs privileged and could change the page tables back. The kernel's writable
//! data cannot be guarded this way (it is changed on every service call).
use alloc::vec::Vec;

/// A range to protect: offset from the image base, length, and whether it holds code.
#[derive(Debug, PartialEq, Eq)]
pub struct Region { pub offset: u64, pub len: u64, pub code: bool }

const PAGE: u64 = 4096;
const EXECUTE: u32 = 0x2000_0000;
const WRITE: u32 = 0x8000_0000;

/// The read-only sections of a loaded PE image, from its headers. Sections that are not page aligned are left out.
pub fn read_only_sections(image: &[u8]) -> Vec<Region> {
    let u16at = |o: usize| image.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
    let u32at = |o: usize| image.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let mut out = Vec::new();
    let Some(pe) = u32at(0x3c).map(|v| v as usize) else { return out };
    if image.get(pe..pe + 4) != Some(b"PE\0\0") { return out; }
    let (Some(count), Some(optional)) = (u16at(pe + 6), u16at(pe + 20)) else { return out };
    for i in 0..count {
        let h = pe + 24 + optional + i * 40;
        let (Some(size), Some(at), Some(flags)) = (u32at(h + 8), u32at(h + 12), u32at(h + 36)) else { break };
        if flags & WRITE != 0 || size == 0 || at as u64 % PAGE != 0 { continue; }
        out.push(Region { offset: at as u64, len: (size as u64).div_ceil(PAGE) * PAGE, code: flags & EXECUTE != 0 });
    }
    out
}

#[cfg(target_os = "uefi")]
pub use imp::{install, read_only};

#[cfg(target_os = "uefi")]
mod imp {
    use super::*;
    use crate::klog::Fac;
    use crate::{klog_info, klog_warn};
    use core::ffi::c_void;
    use core::ptr::null_mut;
    use nova_sys::*;

    const CPU_ARCH_GUID: Guid = Guid { a: 0x26baccb1, b: 0x6f42, c: 0x11d4, d: [0xbc, 0xe7, 0x00, 0x80, 0xc7, 0x3c, 0x88, 0x81] };
    const WB: u64 = 0x8;
    const XP: u64 = 0x4000;
    const RO: u64 = 0x20000;

    #[repr(C)]
    struct CpuArch {
        other: [*mut c_void; 7],            // flush, enable, disable, get state, init, register handler, get timer
        set_memory_attributes: unsafe extern "efiapi" fn(*mut CpuArch, u64, u64, u64) -> Status,
    }

    fn set(at: u64, len: u64, attributes: u64) -> bool {
        let mut p: *mut c_void = null_mut();
        // SAFETY: LocateProtocol and SetMemoryAttributes as the PI specification lays them out; the range is page aligned.
        unsafe {
            if (nova_rt::boot_services().locate_protocol)(&CPU_ARCH_GUID, null_mut(), &mut p) != SUCCESS || p.is_null() { return false; }
            let cpu = p as *mut CpuArch;
            ((*cpu).set_memory_attributes)(cpu, at, len, attributes) == SUCCESS
        }
    }

    /// Make a page-aligned range read-only (`code`: still executable).
    pub fn read_only(at: u64, len: u64, code: bool) -> bool { set(at, len, WB | RO | if code { 0 } else { XP }) }

    /// Protect the kernel image and page zero (boot step).
    pub fn install() {
        let mut li: *mut c_void = null_mut();
        // SAFETY: our own loaded-image protocol; the image stays mapped for as long as the kernel runs.
        let (base, image) = unsafe {
            if (nova_rt::boot_services().handle_protocol)(nova_rt::image(), &LOADED_IMAGE_GUID, &mut li) != SUCCESS { return; }
            let li = &*(li as *const LoadedImage);
            (li.image_base as u64, core::slice::from_raw_parts(li.image_base as *const u8, li.image_size as usize))
        };
        let sections = read_only_sections(image);
        let (mut done, mut failed) = (0, 0);
        for s in &sections { if read_only(base + s.offset, s.len, s.code) { done += s.len; } else { failed += 1; } }
        let null = read_only(0, PAGE, false);
        if failed > 0 || done == 0 { klog_warn!(Fac::Kernel, "kernel guard: {} of {} ranges not protected", failed, sections.len()); }
        klog_info!(Fac::Kernel, "kernel guard: {} KB read-only, page zero {}", done / 1024, if null { "read-only" } else { "unprotected" });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    #[test]
    fn sections_of_a_pe_image() {
        let mut img = vec![0u8; 0x200];
        img[0x3c] = 0x40;
        img[0x40..0x44].copy_from_slice(b"PE\0\0");
        img[0x46] = 3;                                      // three sections, no optional header
        let mut section = |i: usize, size: u32, at: u32, flags: u32| {
            let h = 0x40 + 24 + i * 40;
            for (o, v) in [(8, size), (12, at), (36, flags)] { img[h + o..h + o + 4].copy_from_slice(&v.to_le_bytes()); }
        };
        section(0, 0x1801, 0x1000, EXECUTE);
        section(1, 0x10, 0x3000, 0);
        section(2, 0x10, 0x4000, WRITE);
        assert_eq!(read_only_sections(&img), [Region { offset: 0x1000, len: 0x2000, code: true }, Region { offset: 0x3000, len: 0x1000, code: false }]);
        assert!(read_only_sections(b"MZ").is_empty());
    }
}
