# Networking

Nova's network support, started with prompt 288. Today it is one program, `net`, on top of a small, host-tested
protocol library; there are no sockets yet.

## What works
```
net                     list the network devices the firmware offers
net dhcp                get an address (prints address/prefix, router, DNS, lease)
net ping [a.b.c.d] [n]  get an address, then ping (default: the router, 4 times, one a second)
```
While it waits, `net` also answers ARP requests and pings for its own address. It logs its result to the `app` facility.

## How it is built
```
 apps/net (/bin/net)           the program: picks the device, prints, logs
   |  nova_net::Link (send frame, receive frame, clock)
 libs/nova-net                 pure Rust, no_std, host-tested: Ethernet II, ARP, IPv4, ICMP echo, UDP, DHCP client
 libs/nova-rt::net             the firmware seam (unsafe): NetDevice = one Simple Network Protocol
 libs/nova-sys::net            the raw tables (EFI_SIMPLE_NETWORK_PROTOCOL, its Mode), layout-tested
   |
 UEFI firmware: VirtioNetDxe (virtio-net-pci) -> Simple Network Protocol
```
- **The driver is the firmware's.** We use UEFI's Simple Network Protocol (SNP): whole Ethernet frames in and out.
  Writing our own virtio-net driver is possible later (the same `Link` trait would sit on it).
- **We take the device exclusively.** EDK2 runs its own network stack (MNP, ARP, IP4, DHCP4, PXE) on the NIC and polls
  it from a timer, which would take our packets. `NetDevice::take` opens SNP with `EXCLUSIVE`, which disconnects those
  drivers; dropping the device closes it and reconnects them.
- **One NIC, several handles.** EDK2 installs SNP on the NIC's handle (device path `pci/mac`) and copies on the child
  handles of its own stack (`.../ipv4`, `.../ipv6`). `nova_net::device::is_nic` keeps only the first kind.
- **Transmit buffers.** SNP may read a transmit buffer after `Transmit` returns, until `GetStatus` hands it back; `send`
  waits for that (up to 50 ms) and leaks the buffer if it never comes back rather than free it early.
- **Polled, not interrupt driven.** Every blocking operation (DHCP, ARP, ping) loops on `Stack::poll` with a deadline
  from the kernel's millisecond clock. DHCP and ARP requests are repeated once a second.

## Tested where
| What | Host (`make test`) | QEMU (EDK2 ArmVirt, `-netdev user`) | UTM VM |
|---|---|---|---|
| SNP table layout | yes (offsets from the UEFI spec) | - | - |
| Wire formats | yes (bytes laid out by hand from the RFCs, checksum example, damaged packets) | - | - |
| DHCP, ARP, ping, answering ARP and ping | yes (simulated network: loss, NAK, silence, other transactions) | yes: `net`, `net dhcp` (10.0.2.15/24), `net ping` the router | **not yet** |

To check on the VM: `net`, `net dhcp`, `net ping`, `net ping <the Mac's address on the shared network>`, then the same
again (the device is given back and taken again), then `log -n 10`. UTM's default "Shared Network" puts the VM behind
the Mac (vmnet, usually 192.168.64.0/24, the Mac at .1, which answers pings).

## Next
In order: an interface that stays configured (the stack as a kernel service, so the lease outlives one program), UDP
sockets in the services protocol and DNS, then TCP. See [IDEAS.md](IDEAS.md).
