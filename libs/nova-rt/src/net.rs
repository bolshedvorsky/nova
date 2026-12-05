//! Network devices: the firmware's Simple Network Protocol (one per NIC), wrapped so that programs see plain data and
//! whole Ethernet frames. The firmware calls stay in this file; the protocol logic is `libs/nova-net`.
use crate::{boot_services, image};
use alloc::vec::Vec;
use core::ffi::c_void;
use core::ptr::null_mut;
use nova_sys::net::*;
use nova_sys::*;

/// What a network device reports about itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NetInfo {
    pub mac: [u8; 6], pub state: u32, pub max_packet: u32, pub media_header: u32, pub if_type: u8,
    pub media_present_supported: bool, pub media_present: bool, pub filter_mask: u32, pub filter_setting: u32,
}

/// One network device. `take` makes it ours alone; dropping it gives it back to the firmware's drivers.
pub struct NetDevice { snp: *mut SimpleNetwork, handle: Handle, taken: bool }

/// Every network device the firmware exposes (drivers not yet started: see `devices::connect_all`).
pub fn net_devices() -> Vec<NetDevice> {
    let mut n = 0usize; let mut h: *mut Handle = null_mut();
    // SAFETY: LocateHandleBuffer returns a pool array of n handles; we copy it out.
    let st = unsafe { (boot_services().locate_handle_buffer)(BY_PROTOCOL, &SIMPLE_NETWORK_GUID, null_mut(), &mut n, &mut h) };
    if st != SUCCESS || h.is_null() { return Vec::new(); }
    let hs = unsafe { core::slice::from_raw_parts(h, n).to_vec() };
    unsafe { (boot_services().free_pool)(h as *mut c_void); }
    hs.into_iter().filter_map(|handle| {
        let mut p: *mut c_void = null_mut();
        // SAFETY: HandleProtocol on a handle LocateHandleBuffer just returned.
        let ok = unsafe { (boot_services().handle_protocol)(handle, &SIMPLE_NETWORK_GUID, &mut p) } == SUCCESS && !p.is_null();
        if ok { Some(NetDevice { snp: p as *mut SimpleNetwork, handle, taken: false }) } else { None }
    }).collect()
}

impl NetDevice {
    pub fn info(&self) -> Option<NetInfo> {
        // SAFETY: the firmware keeps Mode valid while the protocol is installed.
        unsafe {
            let m = (*self.snp).mode;
            if m.is_null() { return None; }
            let m = &*m;
            let mut mac = [0u8; 6]; mac.copy_from_slice(&m.current_address.addr[..6]);
            Some(NetInfo { mac, state: m.state, max_packet: m.max_packet_size, media_header: m.media_header_size, if_type: m.if_type,
                           media_present_supported: m.media_present_supported, media_present: m.media_present,
                           filter_mask: m.receive_filter_mask, filter_setting: m.receive_filter_setting })
        }
    }

    /// The device path as (type, subtype) nodes, e.g. PCI (1, 1) then MAC (3, 11); a protocol stack's child handle adds
    /// IPv4 (3, 12) or IPv6 (3, 13), a VLAN (3, 20). Empty when the handle has no device path.
    pub fn path(&self) -> Vec<(u8, u8)> {
        let mut v = Vec::new();
        let mut p: *mut c_void = null_mut();
        // SAFETY: HandleProtocol for the device path; we walk its nodes by their length fields up to the end node.
        unsafe {
            if (boot_services().handle_protocol)(self.handle, &DEVICE_PATH_GUID, &mut p) != SUCCESS || p.is_null() { return v; }
            let mut n = p as *const u8;
            for _ in 0..64 {
                let (t, st, len) = (*n, *n.add(1), u16::from_le_bytes([*n.add(2), *n.add(3)]) as usize);
                if t == 0x7f || len < 4 { break; }
                v.push((t, st));
                n = n.add(len);
            }
        }
        v
    }

    /// Open the device exclusively: the firmware's own network stack (MNP and the drivers above it) is disconnected, so
    /// it no longer polls the device and takes our packets. Returns the firmware status.
    pub fn take(&mut self) -> Status {
        let mut p: *mut c_void = null_mut();
        // SAFETY: OpenProtocol with our image as the agent; the table entry has this signature (UEFI 7.3).
        let st = unsafe {
            let f: OpenProtocolFn = core::mem::transmute(boot_services().open_protocol);
            f(self.handle, &SIMPLE_NETWORK_GUID, &mut p, image(), null_mut(), OPEN_EXCLUSIVE)
        };
        if st == SUCCESS && !p.is_null() { self.snp = p as *mut SimpleNetwork; self.taken = true; }
        st
    }

    /// Start and initialize the device and receive frames for our address and broadcasts. Returns the first failure.
    pub fn up(&mut self) -> Status {
        // SAFETY: calls on a live protocol interface, in the order the specification gives (Start, Initialize, filters).
        unsafe {
            let s = self.snp;
            let state = self.info().map(|i| i.state).unwrap_or(SNP_STOPPED);
            if state == SNP_STOPPED { let r = ((*s).start)(s); if r != SUCCESS { return r; } }
            if self.info().map(|i| i.state) != Some(SNP_INITIALIZED) { let r = ((*s).initialize)(s, 0, 0); if r != SUCCESS { return r; } }
            let mask = self.info().map(|i| i.filter_mask).unwrap_or(0);
            let want = (RECEIVE_UNICAST | RECEIVE_BROADCAST) & mask;
            ((*s).receive_filters)(s, want, 0, false, 0, core::ptr::null())
        }
    }

    /// Send one whole Ethernet frame. The firmware may keep reading the buffer after Transmit returns, until GetStatus hands
    /// it back: we wait for that (up to 50 ms) and leak the buffer when it does not come back, rather than free it early.
    pub fn send(&mut self, frame: &[u8]) -> Status {
        let buf: Vec<u8> = frame.to_vec();
        let s = self.snp;
        // SAFETY: the buffer lives until the firmware recycles it (or for ever, see above).
        let st = unsafe { ((*s).transmit)(s, 0, buf.len(), buf.as_ptr(), core::ptr::null(), core::ptr::null(), core::ptr::null()) };
        if st != SUCCESS { return st; }
        for _ in 0..5000 {
            let mut irq = 0u32; let mut tx: *mut c_void = null_mut();
            // SAFETY: GetStatus on a live interface; `tx` is a buffer we transmitted earlier, or null.
            if unsafe { ((*s).get_status)(s, &mut irq, &mut tx) } != SUCCESS { break; }
            if tx as *const u8 == buf.as_ptr() { return SUCCESS; }
            crate::devices::stall(10);
        }
        core::mem::forget(buf);
        SUCCESS
    }

    /// One received frame, `Err(NOT_READY)` when nothing is waiting.
    pub fn recv(&mut self, buf: &mut [u8]) -> Result<usize, Status> {
        let mut n = buf.len();
        let s = self.snp;
        // SAFETY: the buffer is valid for `n` bytes; the optional outputs are null.
        let st = unsafe { ((*s).receive)(s, null_mut(), &mut n, buf.as_mut_ptr(), null_mut(), null_mut(), null_mut()) };
        if st == SUCCESS { Ok(n.min(buf.len())) } else { Err(st) }
    }
}

impl Drop for NetDevice {
    /// Give the device back: close our exclusive open and let the firmware reconnect its drivers.
    fn drop(&mut self) {
        if !self.taken { return; }
        // SAFETY: closes the open made in `take` with the same agent; reconnecting is what the firmware does at boot.
        unsafe {
            let f: CloseProtocolFn = core::mem::transmute(boot_services().close_protocol);
            f(self.handle, &SIMPLE_NETWORK_GUID, image(), null_mut());
            (boot_services().connect_controller)(self.handle, null_mut(), null_mut(), true);
        }
    }
}
