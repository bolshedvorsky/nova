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

// ---------------------------------------------------------------- the resident network service (/bin/netd)
/// The name `/bin/netd` registers its `NetService` table under (services v9 `service_lookup`).
pub const NET_SERVICE: &str = "net";
/// Add fields at the end only and raise this when you do.
pub const NET_SERVICE_VERSION: u32 = 3;

/// Results of the service's calls.
pub const NET_OK: i32 = 0;
pub const NET_NO_DEVICE: i32 = -1;
/// The device would not start.
pub const NET_DEVICE: i32 = -2;
pub const NET_TIMEOUT: i32 = -3;
/// The DHCP server said no.
pub const NET_REFUSED: i32 = -4;
/// The interface is not up (`up` first).
pub const NET_DOWN: i32 = -5;
/// The device refused to send.
pub const NET_LINK: i32 = -6;
/// Another call is inside the service.
pub const NET_BUSY: i32 = -7;
/// The connection was reset or is gone.
pub const NET_RESET: i32 = -8;
/// Every connection is in use.
pub const NET_NO_SOCKET: i32 = -9;
/// The port is already being listened on.
pub const NET_IN_USE: i32 = -10;

/// What `probe` found (not an error).
pub const PROBE_REPLY: i32 = 0;
pub const PROBE_TIME_EXCEEDED: i32 = 1;
pub const PROBE_UNREACHABLE: i32 = 2;

/// A connection, as `netstat` shows it.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct NetConn { pub peer: [u8; 4], pub peer_port: u16, pub port: u16, /** 1 connecting, 2 established, 3 closed by the peer, 4 reset, 5 arriving (SYN received), 6 listening (peer is 0) */ pub state: u32, pub queued: u32 }

/// What `status` reports. Addresses are in network order.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct NetStatus {
    /// 0 down, 1 up (configured)
    pub up: u32,
    /// seconds the lease lasts, and how many of them have passed
    pub lease_secs: u32,
    pub lease_age_secs: u32,
    pub mac: [u8; 6],
    pub _pad: [u8; 2],
    pub ip: [u8; 4], pub mask: [u8; 4], pub router: [u8; 4], pub dns: [u8; 4], pub server: [u8; 4],
    pub rx: u64, pub tx: u64, pub rx_bad: u64, pub arp_answered: u64, pub echo_answered: u64,
    /// rounds of background work (idle hooks) so far
    pub idle_rounds: u64,
}

/// The network service. Every call may be made from any program; they run on the caller's stack.
#[repr(C)]
pub struct NetService {
    pub version: u32,
    pub size: u32,
    /// Take the first network device and get an address (again, if it has one): NET_OK or an error.
    pub up: unsafe extern "efiapi" fn(timeout_ms: u32) -> i32,
    /// Give the address up and the device back to the firmware.
    pub down: unsafe extern "efiapi" fn(),
    pub status: unsafe extern "efiapi" fn(out: *mut NetStatus) -> i32,
    /// One echo request to `ip` (network order as a big-endian u32): NET_OK and the round trip in *rtt_ms, or an error.
    pub ping: unsafe extern "efiapi" fn(ip: u32, seq: u16, timeout_ms: u32, rtt_ms: *mut u32) -> i32,
    // ---- version 2: what the Unix network tools need
    /// Send a UDP datagram to `ip:port` and wait for the reply: its length (cut at `max`), or an error.
    pub udp: unsafe extern "efiapi" fn(ip: u32, port: u16, data: *const u8, len: usize, out: *mut u8, max: usize, timeout_ms: u32) -> i32,
    /// An echo request living `ttl` hops: a PROBE_ value with the answering address in *from, or an error.
    pub probe: unsafe extern "efiapi" fn(ip: u32, ttl: u32, seq: u16, timeout_ms: u32, from: *mut u32, rtt_ms: *mut u32) -> i32,
    /// Row `index` of the ARP cache: 1, or 0 past the end.
    pub arp: unsafe extern "efiapi" fn(index: u32, ip: *mut [u8; 4], mac: *mut [u8; 6]) -> i32,
    /// A connection handle (0 or more), or an error.
    pub tcp_connect: unsafe extern "efiapi" fn(ip: u32, port: u16, timeout_ms: u32) -> i32,
    /// Send, with several segments on the way at once: the bytes acknowledged (up to 64 KiB a call), or an error.
    pub tcp_send: unsafe extern "efiapi" fn(handle: i32, data: *const u8, len: usize, timeout_ms: u32) -> i32,
    /// Received bytes: their number, 0 at the end of the stream, or an error (NET_TIMEOUT: nothing yet).
    pub tcp_recv: unsafe extern "efiapi" fn(handle: i32, out: *mut u8, max: usize, timeout_ms: u32) -> i32,
    pub tcp_close: unsafe extern "efiapi" fn(handle: i32),
    /// Slot `index` of the connection table: 1 filled, 0 free, -1 past the end.
    pub tcp_info: unsafe extern "efiapi" fn(index: u32, out: *mut NetConn) -> i32,
    // ---- version 3: listening
    /// Start listening on `port`: a listener handle (0 or more), or an error (NET_IN_USE, NET_NO_SOCKET).
    pub tcp_listen: unsafe extern "efiapi" fn(port: u16) -> i32,
    /// Wait for a connection to a listener: its connection handle (use tcp_send/recv/close), or NET_TIMEOUT.
    pub tcp_accept: unsafe extern "efiapi" fn(listener: i32, timeout_ms: u32) -> i32,
    /// Stop listening (connections already accepted go on).
    pub tcp_unlisten: unsafe extern "efiapi" fn(listener: i32),
}
