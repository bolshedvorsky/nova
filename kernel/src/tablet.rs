//! The USB tablet (port of tablet_start / tab_callback / os_tablet in kernel.c).
//!
//! The VM's USB tablet is a HID device WITHOUT the boot protocol (class 3, subclass 0, protocol 0). The firmware's
//! pointer drivers only bind boot-protocol mice, so nothing drives the tablet. The firmware's USB bus driver still
//! enumerates it, so we start an asynchronous interrupt transfer through EFI_USB_IO ourselves and keep the latest report.
//! Report layout (6 bytes, QEMU's tablet, measured on the VM): [0] buttons (bit0 left, bit1 right, bit2 middle),
//! [1..2] X and [3..4] Y, little endian, 0..0x7FFF over the whole screen, [5] wheel (HID: signed notches since the last
//! report, positive = up; `Report::wheel` flips it so positive = down).
//!
//! The transfer callback runs at a raised TPL: it only stores into atomics and logs through `klog` (inside
//! `enter_callback`/`leave_callback`, so an error entry never tries to flush to disk).
use core::sync::atomic::{AtomicI32, AtomicU32, Ordering::Relaxed};

/// One decoded report.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Report { pub buttons: u32, pub x: u32, pub y: u32, pub wheel: i32 }

/// Decode an input report (needs at least 6 bytes).
pub fn parse_report(d: &[u8]) -> Option<Report> {
    if d.len() < 6 { return None; }
    let word = |at: usize| u16::from_le_bytes([d[at], d[at + 1]]) as u32;
    Some(Report { buttons: (d[0] & 7) as u32, x: word(1), y: word(3), wheel: -(d[5] as i8 as i32) })
}

/// Map a tablet coordinate (0..0x7FFF) onto `size` screen pixels.
pub fn to_pixels(v: u32, size: u32) -> u32 { ((v as u64 * size as u64) / 0x8000) as u32 }

static X: AtomicU32 = AtomicU32::new(0);
static Y: AtomicU32 = AtomicU32::new(0);
static B: AtomicU32 = AtomicU32::new(0);
static SEQ: AtomicU32 = AtomicU32::new(0);
/// Wheel notches reported and not yet taken (a report carries a delta, not a state, so they are summed).
static WHEEL: AtomicI32 = AtomicI32::new(0);

/// Store a report as the latest state; returns the new report number (1 for the first).
pub fn store(r: Report) -> u32 {
    B.store(r.buttons, Relaxed); X.store(r.x, Relaxed); Y.store(r.y, Relaxed);
    if r.wheel != 0 { WHEEL.fetch_add(r.wheel, Relaxed); }
    SEQ.fetch_add(1, Relaxed) + 1
}

/// The latest tablet state for the `pointer` service: (x, y, buttons); `None` until the tablet has reported.
pub fn latest() -> Option<(u32, u32, u32)> {
    if SEQ.load(Relaxed) == 0 { return None; }
    Some((X.load(Relaxed), Y.load(Relaxed), B.load(Relaxed)))
}
/// The wheel notches since the last call (positive = down); resets the count.
pub fn take_wheel() -> i32 { WHEEL.swap(0, Relaxed) }
/// Number of reports seen (a consumer compares it with its last value to detect news).
pub fn reports() -> u32 { SEQ.load(Relaxed) }

#[cfg(target_os = "uefi")]
pub use imp::start;

#[cfg(target_os = "uefi")]
mod imp {
    use super::*;
    use crate::klog::{self, Fac};
    use crate::{klog_debug, klog_info, klog_warn, platform};
    use core::ffi::c_void;
    use core::ptr::null_mut;
    use core::sync::atomic::{AtomicBool, AtomicU64};
    use nova_sys::*;

    /// AsyncInterruptTransfer(This, Endpoint, IsNewTransfer, PollingInterval ms, DataLength, Callback, Context)
    type AsyncCb = unsafe extern "efiapi" fn(data: *mut c_void, len: usize, ctx: *mut c_void, result: u32) -> Status;
    type Async = unsafe extern "efiapi" fn(*mut UsbIo, u8, u8, usize, usize, AsyncCb, *mut c_void) -> Status;

    static STARTED: AtomicBool = AtomicBool::new(false);
    static LAST_LOG: AtomicU64 = AtomicU64::new(0);

    unsafe extern "efiapi" fn callback(data: *mut c_void, len: usize, _ctx: *mut c_void, result: u32) -> Status {
        let log = klog::global();
        log.enter_callback();
        if result == 0 && !data.is_null() {
            // SAFETY: the firmware hands us `len` valid bytes for the duration of the callback.
            if let Some(r) = parse_report(unsafe { core::slice::from_raw_parts(data as *const u8, len) }) {
                let n = store(r);
                if n == 1 { klog_info!(Fac::Input, "USB tablet: first report x={} y={} buttons={}", r.x, r.y, r.buttons); }
                else if log.on(Fac::Input, klog::Level::Verbose) {          // rate limited: at most four reports a second
                    let t = platform::ms64();
                    if t - LAST_LOG.load(Relaxed) >= 250 { LAST_LOG.store(t, Relaxed); crate::klog_verb!(Fac::Input, "pointer report #{} x={} y={} buttons={}", n, r.x, r.y, r.buttons); }
                }
            }
        } else if result != 0 { klog_debug!(Fac::Input, "USB tablet: transfer result 0x{:x}", result); }
        log.leave_callback();
        0
    }

    /// Start reading every non-boot HID interface with an interrupt IN endpoint (once).
    pub fn start() {
        if STARTED.swap(true, Relaxed) { return; }
        let bs = nova_rt::boot_services();
        let (mut n, mut h): (usize, *mut Handle) = (0, null_mut());
        // SAFETY: LocateHandleBuffer ByProtocol (2); the buffer is pool memory freed below.
        if unsafe { (bs.locate_handle_buffer)(2, &USB_IO_GUID, null_mut(), &mut n, &mut h) } != SUCCESS || h.is_null() {
            klog_info!(Fac::Input, "no USB devices found (no tablet driver started)"); return;
        }
        klog_debug!(Fac::Input, "{} USB I/O handles to examine", n);
        for i in 0..n {
            if SEQ.load(Relaxed) != 0 { break; }
            let mut io: *mut c_void = null_mut();
            // SAFETY: nova_sys::UsbIo is the EFI_USB_IO table; AsyncInterruptTransfer is slot 2 (stored untyped there).
            unsafe {
                if (bs.handle_protocol)(*h.add(i), &USB_IO_GUID, &mut io) != SUCCESS || io.is_null() { continue; }
                let io = io as *mut UsbIo;
                let async_xfer: Async = core::mem::transmute((*io).async_interrupt_transfer);
                let mut id = UsbInterfaceDescriptor::default();
                if ((*io).get_interface_descriptor)(io, &mut id) != SUCCESS || id.interface_class != 3 || id.interface_protocol != 0 { continue; }   // HID, no boot protocol
                let mut ep = UsbEndpointDescriptor::default();
                let mut found = false;
                for e in 0..id.num_endpoints {
                    if !found && ((*io).get_endpoint_descriptor)(io, e, &mut ep) == SUCCESS && ep.endpoint_address & 0x80 != 0 && ep.attributes & 3 == 3 { found = true; }
                }
                let (addr, maxpkt) = (ep.endpoint_address, ep.max_packet_size);
                if !found || maxpkt < 6 { continue; }
                let rc = async_xfer(io, addr, 1, 8, maxpkt as usize, callback, null_mut());
                if rc != SUCCESS { klog_warn!(Fac::Input, "USB HID interface {}: cannot start the interrupt transfer (status 0x{:x})", i, rc); }
                else { klog_info!(Fac::Input, "USB tablet found: HID interface {}, endpoint 0x{:x}, packet {} bytes, polling started", i, addr, maxpkt); }
            }
        }
        unsafe { (bs.free_pool)(h as *mut c_void); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn report_layout() {
        let r = parse_report(&[0x0B, 0x34, 0x12, 0xFF, 0x7F, 0]).unwrap();
        assert_eq!(r, Report { buttons: 3, x: 0x1234, y: 0x7FFF, wheel: 0 });      // only the low three button bits
        let r = parse_report(&[0x01, 0x20, 0x4E, 0x40, 0x1F, 0x00]).unwrap();      // as `probe` showed it on the VM
        assert_eq!(r, Report { buttons: 1, x: 0x4E20, y: 0x1F40, wheel: 0 });
        assert_eq!(parse_report(&[0, 0, 0, 0, 0, 0xFF]).unwrap().wheel, 1, "the wheel byte is signed HID (negative = down); the report says positive = down");
        assert_eq!(parse_report(&[0, 0, 0, 0, 0, 3]).unwrap().wheel, -3);
        assert!(parse_report(&[0; 5]).is_none());
        assert_eq!(parse_report(&[4, 0, 0, 0, 0, 0, 9, 9]).unwrap().buttons, 4);    // longer packets are fine
    }
    #[test]
    fn pixel_mapping() {
        assert_eq!((to_pixels(0, 1920), to_pixels(0x7FFF, 1920), to_pixels(0x4000, 1200)), (0, 1919, 600));
    }
    #[test]
    fn latest_state() {
        // one test only: the state is a process-wide global
        assert_eq!(latest(), None);
        assert_eq!(store(Report { buttons: 1, x: 5, y: 6, wheel: 2 }), 1);
        assert_eq!(latest(), Some((5, 6, 1)));
        assert_eq!(store(Report { buttons: 0, x: 7, y: 8, wheel: 1 }), 2);
        assert_eq!((latest(), reports()), (Some((7, 8, 0)), 2));
        assert_eq!((take_wheel(), take_wheel()), (3, 0), "deltas add up until taken");
    }
}
