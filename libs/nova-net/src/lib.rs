//! Nova's network stack (docs/NETWORK.md). Pure logic over a [`Link`] that sends and receives whole Ethernet frames:
//! on Nova the link is the firmware's Simple Network Protocol (`apps/net`), in the host tests a simulated network.
//! Today: Ethernet II, ARP (cache, answers for our address), IPv4, ICMP echo (ping, and answers), UDP, a DHCP client, a TCP
//! client, DNS, SNTP and the little of HTTP that `wget` needs.
#![no_std]
extern crate alloc;

pub mod wire;
pub mod dhcp;
pub mod stack;
pub mod device;
pub mod tcp;
pub mod dns;
pub mod sntp;
pub mod http;

pub use stack::{Link, NetError, Stack, Stats};
pub use dhcp::Lease;
pub use wire::{Ip, Mac};
