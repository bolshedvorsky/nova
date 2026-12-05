//! Choosing among the firmware's network handles. EDK2 installs a Simple Network Protocol on the NIC's own handle
//! (device path ... PCI / MAC) and copies of it on the child handles of its own protocol stack (... MAC / IPv4,
//! ... MAC / IPv6, VLANs): those are the same device and must not be used as separate interfaces.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

const MESSAGING: u8 = 3;
const MAC: u8 = 11;

/// The NIC itself: its device path ends with the MAC node (or it has no path at all).
pub fn is_nic(path: &[(u8, u8)]) -> bool { path.last().map_or(true, |&n| n == (MESSAGING, MAC)) }

/// The path in words: "pci/mac", "pci/mac/ipv4".
pub fn describe(path: &[(u8, u8)]) -> String {
    let names: Vec<String> = path.iter().map(|&(t, s)| match (t, s) {
        (1, 1) => String::from("pci"), (2, 1) => String::from("acpi"), (3, 5) => String::from("usb"), (3, 11) => String::from("mac"),
        (3, 12) => String::from("ipv4"), (3, 13) => String::from("ipv6"), (3, 20) => String::from("vlan"), (3, 24) => String::from("uri"),
        (t, s) => format!("{}.{}", t, s),
    }).collect();
    if names.is_empty() { String::from("no device path") } else { names.join("/") }
}
