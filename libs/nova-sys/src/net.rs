//! EFI_SIMPLE_NETWORK_PROTOCOL (UEFI 2.10, section 24.1): the firmware's raw Ethernet driver (on the VM, VirtioNetDxe).
//! Nova's network stack (`libs/nova-net`) sends and receives whole Ethernet frames through it.
use core::ffi::c_void;
use crate::{Guid, Status};

type Fp = *mut c_void; // a function we do not use yet: keeps the table layout exact

/// A19832B9-AC25-11D3-9A2D-0090273FC14D
pub const SIMPLE_NETWORK_GUID: Guid = Guid { a: 0xA19832B9, b: 0xAC25, c: 0x11D3, d: [0x9A, 0x2D, 0x00, 0x90, 0x27, 0x3F, 0xC1, 0x4D] };

/// EFI_DEVICE_PATH_PROTOCOL: 09576E91-6D3F-11D2-8E39-00A0C969723B
pub const DEVICE_PATH_GUID: Guid = Guid { a: 0x09576E91, b: 0x6D3F, c: 0x11D2, d: [0x8E, 0x39, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B] };

/// EFI_MAC_ADDRESS: 32 bytes, the first `hw_address_size` used.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MacAddress { pub addr: [u8; 32] }

/// EFI_SIMPLE_NETWORK_MODE.
#[repr(C)]
pub struct SimpleNetworkMode {
    pub state: u32, pub hw_address_size: u32, pub media_header_size: u32, pub max_packet_size: u32,
    pub nv_ram_size: u32, pub nv_ram_access_size: u32,
    pub receive_filter_mask: u32, pub receive_filter_setting: u32,
    pub max_mcast_filter_count: u32, pub mcast_filter_count: u32,
    pub mcast_filter: [MacAddress; 16],
    pub current_address: MacAddress, pub broadcast_address: MacAddress, pub permanent_address: MacAddress,
    pub if_type: u8, pub mac_address_changeable: bool, pub multiple_tx_supported: bool,
    pub media_present_supported: bool, pub media_present: bool,
}

/// `SimpleNetworkMode::state`.
pub const SNP_STOPPED: u32 = 0;
pub const SNP_STARTED: u32 = 1;
pub const SNP_INITIALIZED: u32 = 2;
/// Receive filter bits.
pub const RECEIVE_UNICAST: u32 = 0x01;
pub const RECEIVE_MULTICAST: u32 = 0x02;
pub const RECEIVE_BROADCAST: u32 = 0x04;
pub const RECEIVE_PROMISCUOUS: u32 = 0x08;

#[repr(C)]
pub struct SimpleNetwork {
    pub revision: u64,
    pub start: unsafe extern "efiapi" fn(*mut SimpleNetwork) -> Status,
    pub stop: unsafe extern "efiapi" fn(*mut SimpleNetwork) -> Status,
    pub initialize: unsafe extern "efiapi" fn(*mut SimpleNetwork, usize, usize) -> Status,
    pub reset: Fp,
    pub shutdown: unsafe extern "efiapi" fn(*mut SimpleNetwork) -> Status,
    pub receive_filters: unsafe extern "efiapi" fn(*mut SimpleNetwork, u32, u32, bool, usize, *const MacAddress) -> Status,
    pub station_address: Fp, pub statistics: Fp, pub mcast_ip_to_mac: Fp, pub nv_data: Fp,
    /// (this, interrupt status out, recycled transmit buffer out)
    pub get_status: unsafe extern "efiapi" fn(*mut SimpleNetwork, *mut u32, *mut *mut c_void) -> Status,
    /// (this, header size (0: the buffer holds the whole frame), buffer size, buffer, source, destination, protocol)
    pub transmit: unsafe extern "efiapi" fn(*mut SimpleNetwork, usize, usize, *const u8, *const MacAddress, *const MacAddress, *const u16) -> Status,
    /// (this, header size out, buffer size in/out, buffer, source out, destination out, protocol out); NOT_READY = nothing waiting
    pub receive: unsafe extern "efiapi" fn(*mut SimpleNetwork, *mut usize, *mut usize, *mut u8, *mut MacAddress, *mut MacAddress, *mut u16) -> Status,
    pub wait_for_packet: *mut c_void,
    pub mode: *const SimpleNetworkMode,
}

/// OpenProtocol attributes.
pub const OPEN_GET_PROTOCOL: u32 = 0x02;
pub const OPEN_EXCLUSIVE: u32 = 0x20;
/// OpenProtocol(handle, protocol, interface out, agent, controller, attributes)
pub type OpenProtocolFn = unsafe extern "efiapi" fn(crate::Handle, *const Guid, *mut *mut c_void, crate::Handle, crate::Handle, u32) -> Status;
/// CloseProtocol(handle, protocol, agent, controller)
pub type CloseProtocolFn = unsafe extern "efiapi" fn(crate::Handle, *const Guid, crate::Handle, crate::Handle) -> Status;
