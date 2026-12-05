//! The Simple Network Protocol tables must match the UEFI specification byte for byte.
use core::mem::{offset_of, size_of};
use nova_sys::net::*;

#[test]
fn mode_layout() {
    assert_eq!(size_of::<MacAddress>(), 32);
    assert_eq!(offset_of!(SimpleNetworkMode, mcast_filter), 40);
    assert_eq!(offset_of!(SimpleNetworkMode, current_address), 552);
    assert_eq!(offset_of!(SimpleNetworkMode, permanent_address), 616);
    assert_eq!(offset_of!(SimpleNetworkMode, if_type), 648);
    assert_eq!(offset_of!(SimpleNetworkMode, media_present), 652);
}

#[test]
fn protocol_layout() {
    // revision, then 13 functions, then WaitForPacket and Mode
    assert_eq!(offset_of!(SimpleNetwork, get_status), 8 + 10 * 8);
    assert_eq!(offset_of!(SimpleNetwork, transmit), 8 + 11 * 8);
    assert_eq!(offset_of!(SimpleNetwork, receive), 8 + 12 * 8);
    assert_eq!(offset_of!(SimpleNetwork, mode), 8 + 14 * 8);
    assert_eq!(size_of::<SimpleNetwork>(), 8 + 15 * 8);
}
