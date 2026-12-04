//! Firmware devices for diagnostic programs (`probe`, `gopmodes`): graphics modes, USB interfaces and raw HID reports,
//! absolute / simple pointer protocols, "connect all". Plain data comes out; the firmware calls stay in this file.
use crate::boot_services;
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::null_mut;
use nova_sys::*;

// ---------------------------------------------------------------- graphics output
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GopSummary { pub current: u32, pub max: u32, pub hres: u32, pub vres: u32, pub format: u32, pub framebuffer_kb: u64 }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GopModeInfo { pub index: u32, pub hres: u32, pub vres: u32, pub format: u32 }

fn gop() -> Option<*mut Gop> {
    let mut p: *mut c_void = null_mut();
    let ok = unsafe { (boot_services().locate_protocol)(&GOP_GUID, null_mut(), &mut p) } == SUCCESS && !p.is_null();
    if ok { Some(p as *mut Gop) } else { None }
}

/// The current graphics mode, None without a graphics output.
pub fn gop_summary() -> Option<GopSummary> {
    let g = gop()?;
    // SAFETY: the firmware keeps Mode and Info valid while the program runs
    unsafe {
        let m = (*g).mode; if m.is_null() || (*m).info.is_null() { return None; }
        let i = &*(*m).info;
        Some(GopSummary { current: (*m).mode, max: (*m).max_mode, hres: i.hres, vres: i.vres, format: i.pixel_format, framebuffer_kb: (*m).frame_buffer_size / 1024 })
    }
}

/// Every mode the firmware reports (modes that fail to query are left out).
pub fn gop_modes() -> Vec<GopModeInfo> {
    let mut v = Vec::new();
    let (Some(g), Some(s)) = (gop(), gop_summary()) else { return v };
    for index in 0..s.max {
        let mut size = 0usize; let mut info: *mut GopInfo = null_mut();
        // SAFETY: QueryMode allocates `info` from the pool; we only read it
        let ok = unsafe { ((*g).query_mode)(g, index, &mut size, &mut info) } == SUCCESS && !info.is_null();
        if ok { let i = unsafe { &*info }; v.push(GopModeInfo { index, hres: i.hres, vres: i.vres, format: i.pixel_format }); }
    }
    v
}

/// Switch the graphics mode; returns the firmware status.
pub fn gop_set_mode(n: u32) -> Status { match gop() { Some(g) => unsafe { ((*g).set_mode)(g, n) }, None => UNSUPPORTED } }

// ---------------------------------------------------------------- handles
fn handles(search: u32, guid: Option<&Guid>) -> Vec<Handle> {
    let mut n = 0usize; let mut h: *mut Handle = null_mut();
    let g = guid.map(|g| g as *const Guid).unwrap_or(core::ptr::null());
    // SAFETY: LocateHandleBuffer returns a pool array of n handles (we copy it out)
    let st = unsafe { (boot_services().locate_handle_buffer)(search, g, null_mut(), &mut n, &mut h) };
    if st != SUCCESS || h.is_null() { return Vec::new(); }
    unsafe { core::slice::from_raw_parts(h, n).to_vec() }
}

fn protocol<T>(h: Handle, guid: &Guid) -> Option<*mut T> {
    let mut p: *mut c_void = null_mut();
    let ok = unsafe { (boot_services().handle_protocol)(h, guid, &mut p) } == SUCCESS && !p.is_null();
    if ok { Some(p as *mut T) } else { None }
}

/// Like the UEFI shell's `connect -r`: start drivers on every handle so unbound USB HID devices get pointer protocols.
/// Returns how many handles were visited.
pub fn connect_all() -> usize {
    let hs = handles(ALL_HANDLES, None);
    for &h in &hs { unsafe { (boot_services().connect_controller)(h, null_mut(), null_mut(), true); } }
    hs.len()
}

// ---------------------------------------------------------------- USB
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsbInterfaceInfo { pub vid: u16, pub pid: u16, pub class: u8, pub subclass: u8, pub protocol: u8, pub endpoints: u8 }

/// One USB interface the firmware enumerated, with raw transfers.
pub struct UsbInterface { io: *mut UsbIo, pub info: UsbInterfaceInfo }

/// How many USB IO handles exist (None = the search failed).
pub fn usb_handle_count() -> usize { handles(BY_PROTOCOL, Some(&USB_IO_GUID)).len() }

/// Every USB interface (vendor:product and class triple).
pub fn usb_interfaces() -> Vec<UsbInterface> {
    let mut v = Vec::new();
    for h in handles(BY_PROTOCOL, Some(&USB_IO_GUID)) {
        let Some(io) = protocol::<UsbIo>(h, &USB_IO_GUID) else { continue };
        let (mut dd, mut id) = (UsbDeviceDescriptor::default(), UsbInterfaceDescriptor::default());
        // SAFETY: descriptors are plain data filled by the firmware
        let ok = unsafe { ((*io).get_device_descriptor)(io, &mut dd) == SUCCESS && ((*io).get_interface_descriptor)(io, &mut id) == SUCCESS };
        if !ok { continue; }
        v.push(UsbInterface { io, info: UsbInterfaceInfo { vid: dd.id_vendor, pid: dd.id_product, class: id.interface_class,
                                                           subclass: id.interface_subclass, protocol: id.interface_protocol, endpoints: id.num_endpoints } });
    }
    v
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InterruptEndpoint { pub address: u8, pub max_packet: u16, pub interval: u8 }

impl UsbInterface {
    /// The first interrupt IN endpoint.
    pub fn interrupt_in(&self) -> Option<InterruptEndpoint> {
        for e in 0..self.info.endpoints {
            let mut ep = UsbEndpointDescriptor::default();
            if unsafe { ((*self.io).get_endpoint_descriptor)(self.io, e, &mut ep) } != SUCCESS { continue; }
            let (addr, attr, mps, iv) = (ep.endpoint_address, ep.attributes, ep.max_packet_size, ep.interval);   // packed fields: copy
            if addr & 0x80 != 0 && attr & 3 == 3 { return Some(InterruptEndpoint { address: addr, max_packet: mps, interval: iv }); }
        }
        None
    }

    /// One synchronous interrupt transfer: the bytes read, `Err(status)` otherwise (`TIMEOUT` = nothing to report).
    pub fn read_report(&self, ep: &InterruptEndpoint, timeout_ms: usize, usb_status: &mut u32) -> Result<Vec<u8>, Status> {
        let mut buf = [0u8; 32];
        let mut len = (ep.max_packet as usize).min(buf.len());
        let r = unsafe { ((*self.io).sync_interrupt_transfer)(self.io, ep.address, buf.as_mut_ptr(), &mut len, timeout_ms, usb_status) };
        if r == SUCCESS { Ok(buf[..len.min(buf.len())].to_vec()) } else { Err(r) }
    }
}

// ---------------------------------------------------------------- pointer protocols
pub struct AbsDevice(*mut AbsolutePointer);
pub struct RelDevice(*mut SimplePointer);

pub fn absolute_pointers() -> Vec<AbsDevice> {
    handles(BY_PROTOCOL, Some(&ABSOLUTE_POINTER_GUID)).into_iter().filter_map(|h| protocol(h, &ABSOLUTE_POINTER_GUID)).map(AbsDevice).collect()
}
pub fn simple_pointers() -> Vec<RelDevice> {
    handles(BY_PROTOCOL, Some(&SIMPLE_POINTER_GUID)).into_iter().filter_map(|h| protocol(h, &SIMPLE_POINTER_GUID)).map(RelDevice).collect()
}

impl AbsDevice {
    /// (min x, max x, min y, max y, attributes), None when the device has no Mode.
    pub fn range(&self) -> Option<(u64, u64, u64, u64, u32)> {
        let m = unsafe { (*self.0).mode };
        if m.is_null() { return None; }
        let m = unsafe { *m };
        Some((m.abs_min_x, m.abs_max_x, m.abs_min_y, m.abs_max_y, m.attributes))
    }
    pub fn state(&self) -> Result<AbsoluteState, Status> {
        let mut s = AbsoluteState::default();
        let r = unsafe { ((*self.0).get_state)(self.0, &mut s) };
        if r == SUCCESS { Ok(s) } else { Err(r) }
    }
}
impl RelDevice {
    pub fn state(&self) -> Result<SimpleState, Status> {
        let mut s = SimpleState::default();
        let r = unsafe { ((*self.0).get_state)(self.0, &mut s) };
        if r == SUCCESS { Ok(s) } else { Err(r) }
    }
}

/// Wait `us` microseconds.
pub fn stall(us: usize) { unsafe { (boot_services().stall)(us); } }

// ---------------------------------------------------------------- serial
/// A firmware serial port (EFI_SERIAL_IO_PROTOCOL).
pub struct SerialPort(*mut SerialIo, Handle);
/// Every serial port the firmware exposes.
pub fn serial_ports() -> Vec<SerialPort> {
    handles(BY_PROTOCOL, Some(&SERIAL_IO_GUID)).into_iter().filter_map(|h| protocol::<SerialIo>(h, &SERIAL_IO_GUID).map(|p| SerialPort(p, h))).collect()
}
impl SerialPort {
    /// (baud rate, FIFO depth, timeout in microseconds), when the firmware reports a mode.
    pub fn mode(&self) -> Option<(u64, u32, u32)> {
        // SAFETY: a live protocol interface; `mode` points to firmware-owned data.
        unsafe { let m = (*self.0).mode; if m.is_null() { None } else { Some(((*m).baud_rate, (*m).receive_fifo_depth, (*m).timeout)) } }
    }
    /// Stop the firmware's terminal driver from reading this port as a console, so we are the only reader (otherwise it
    /// takes a share of the bytes and types them into the focused window). Returns the firmware status.
    pub fn take_over(&self) -> Status {
        // SAFETY: disconnects the drivers managing the port's handle; the SerialIo interface itself stays installed.
        unsafe { (boot_services().disconnect_controller)(self.1, null_mut(), null_mut()) }
    }
    /// Let the firmware's drivers (the terminal console) manage the port again.
    pub fn give_back(&self) {
        // SAFETY: reconnects the drivers to the port's handle.
        unsafe { (boot_services().connect_controller)(self.1, null_mut(), null_mut(), true); }
    }
    /// Is a received byte waiting? (A read with nothing there waits for the port's timeout.)
    pub fn readable(&self) -> bool {
        let mut bits = 0u32;
        // SAFETY: GetControl on a live protocol interface.
        let st = unsafe { ((*self.0).get_control_bits)(self.0, &mut bits) };
        st == SUCCESS && bits & 0x100 == 0                    // EFI_SERIAL_INPUT_BUFFER_EMPTY
    }
    /// Read what is waiting (up to `buf.len()` bytes) without blocking for long; the status is returned on failure.
    pub fn read(&self, buf: &mut [u8]) -> Result<usize, Status> {
        let mut n = buf.len();
        // SAFETY: the buffer is valid for `n` bytes.
        let st = unsafe { ((*self.0).read)(self.0, &mut n, buf.as_mut_ptr()) };
        if st == SUCCESS || n > 0 { Ok(n) } else { Err(st) }
    }
    pub fn write(&self, data: &[u8]) -> Result<usize, Status> {
        let mut n = data.len();
        // SAFETY: the buffer is valid for `n` bytes.
        let st = unsafe { ((*self.0).write)(self.0, &mut n, data.as_ptr()) };
        if st == SUCCESS { Ok(n) } else { Err(st) }
    }
}
