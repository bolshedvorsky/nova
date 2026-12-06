# Networking

Nova's network support (prompts 288-289). The stack is a **resident service**, `/bin/netd`, like the desktop: loaded
once, it keeps the network device, the address and the ARP cache, and answers ARP and pings in the background. The
`net` program is its user interface, and the Unix tools below use it too. There is no BSD socket API.

## Using it
```
net                     the interface: address, router, DNS, lease, counters (the devices when it is down)
net up                  load the service if needed and get an address by DHCP (`net dhcp` is the same)
net ping [a.b.c.d] [n]  ping (default: the router, 4 times, one a second); brings the interface up first
net down                give the address up and the device back to the firmware
net devices             the network devices the firmware offers
svc                     lists `net` once the service is loaded
```
`netd` can also be started by hand (or from `/etc/nova.ini`, `startup=netd`); a second start says "already loaded".
The service logs to the `app` facility (`log -n 20`).

## The Unix tools
Separate programs in `/bin` (one crate, `apps/netutils`); each loads the service and asks for an address if needed.
```
ping [-c n] host          echo requests, with loss and round-trip times
ifconfig [up | down]      the interface and its addresses
arp                       the ARP cache
netstat                   TCP connections and counters
host name                 DNS lookup (A records)
traceroute host           the routers on the way
ntpdate [server]          the time from an NTP server (shown, the clock is not set)
wget [-O file] http://... fetch over HTTP, no HTTPS (`-O -` prints); up to 32 MB
netcat [-w s] host port   send what is piped in, print the reply (under its long name); no listening
```
They use net service version 2: `udp` (request and reply), `probe` (TTL), `arp`, `tcp_connect/send/recv/close/info`.
The TCP client (`libs/nova-net/src/tcp.rs`) is deliberately small: one unacknowledged segment when sending, in-order
data only when receiving, no listening, no TIME-WAIT. A program ended by Ctrl-C cannot close its connection (of eight):
netd resets and frees one that no call has asked about for 30 s.

## How it is built
```
 net (/bin/net)                       the user's side: prints, parses, loads netd on first use
   | service_lookup("net") -> NetService { up, down, status, ping }      (nova_sys::net)
 netd (/bin/netd, resident)           owns the device, the lease, the ARP cache, the counters
   | idle hook  <- the kernel, at safe points while it waits (services v9 idle_add)
 libs/nova-net                        pure Rust, no_std, host-tested: Ethernet II, ARP, IPv4, ICMP echo, UDP, DHCP client
 libs/nova-rt::net                    the firmware seam (unsafe): NetDevice = one Simple Network Protocol
 libs/nova-sys::net                   the raw tables (SNP and its Mode, NetService, NetStatus), layout-tested
   |
 UEFI firmware: VirtioNetDxe (virtio-net-pci) -> Simple Network Protocol
```
- **Resident like the desktop.** `netd` is linked as a boot service driver (`apps/netd/build.rs`): the firmware keeps the
  image after its entry point returns. The entry registers the `NetService` table with the kernel's registry (services
  v9 `service_register`) and an idle hook, then returns 0. A table is reached by name (`service_lookup`); the kernel
  only keeps the registry and calls the hooks, it knows nothing about networking.
- **Background work at safe points.** The kernel calls idle hooks while it waits: the key wait at the prompt (a 10 ms
  timer wakes it while hooks exist), the desktop's input loop and `sleep`, at most every 10 ms, never nested and never
  from a firmware callback (the kernel and the firmware calls the hook makes are not reentrant). `netd`'s hook handles
  what arrived (up to 32 frames) and returns; it never waits. So Nova answers ARP and pings at the prompt and while the
  desktop runs.
- **Inside a computing program too.** A program that never calls the kernel (Doom, `crash spin 30`) would starve the
  hooks. The timer interrupt that finds the processor in the program's own code at the application priority level is a
  safe point as well (the kernel and the firmware are not in the middle of anything): the preemption code that Ctrl-C
  uses diverts the program into a trampoline, which runs the hooks on the system stack (64 KiB of their own) and resumes
  the program where it was. The program and the services share the processor like two tasks, in one address space.
  Measured: about 60 rounds a second during `crash spin`, which lost 1.4% of its speed.
- **Ctrl-C never unwinds the service.** The kernel ends a program from inside certain calls (`acct` is one), which throws
  the stack away. netd therefore counts traffic only after it has left the stack, and the kernel holds Ctrl-C back
  while an idle hook runs.
- **One caller at a time.** A call into the service runs on the caller's stack; a flag keeps the idle hook out while a
  call is inside the stack (a nested call gets "busy").
- **The driver is the firmware's.** UEFI's Simple Network Protocol (SNP) moves whole Ethernet frames. Our own virtio-net
  driver could replace it later behind the same `Link` trait.
- **We take the device exclusively.** EDK2 runs its own network stack (MNP, ARP, IP4, DHCP4, PXE) on the NIC and polls
  it from a timer, which would take our packets. `NetDevice::take` opens SNP with `EXCLUSIVE`, which disconnects those
  drivers; `net down` drops the device, which closes it and reconnects them.
- **One NIC, several handles.** EDK2 installs SNP on the NIC's handle (device path `pci/mac`) and copies on the child
  handles of its own stack (`.../ipv4`, `.../ipv6`). `nova_net::device::is_nic` keeps only the first kind.
- **Transmit buffers.** SNP may read a transmit buffer after `Transmit` returns, until `GetStatus` hands it back; `send`
  waits for that (up to 50 ms) and leaks the buffer if it never comes back rather than free it early.
- **The lease.** `up` runs DISCOVER/OFFER/REQUEST/ACK (repeated once a second until the timeout); with an address
  already, it asks for the same one again (REQUEST alone, RFC 2131 4.3.2). A `ping` that finds half the lease gone
  renews it first. There is no renewal in the background yet.
- **Traffic accounting.** Frames moved during a call are counted for the calling program (services `acct`, kinds 2/3),
  so the Activity Monitor shows network traffic per task. A connection's frames that the idle hook handles are held and
  counted at the program's next call; other background traffic (ARP, pings to Nova) is the system's.

## Tested where
| What | Host (`make test`) | QEMU (EDK2 ArmVirt) | UTM VM |
|---|---|---|---|
| SNP, NetService and services v9 layouts | yes (offsets from the UEFI spec; services.h parsed) | - | - |
| Wire formats | yes (bytes laid out by hand from the RFCs, checksum example, damaged packets) | - | - |
| DHCP (loss, NAK, silence, other transactions, renewal), ARP, ping, answering ARP and ping | yes (simulated network) | yes, QEMU user network: `net up` 10.0.2.15/24, `net ping` the router, the lease kept between programs, `down` and `up` again | yes (2026-12-05), with the Unix tools below |
| Idle hooks | yes (period, no nesting, the preemption decision) | yes: a test peer on QEMU's socket network got 5/5 ARP replies and 5/5 ping replies from Nova idle at the prompt, with the desktop running, and during `crash spin 30` (0/5 before the change; also at EL2); Ctrl-C still ends an endless spin (exit 130) | yes (2026-12-05): 5/5 pings from the Mac at the prompt and during `crash spin 30`; Ctrl-C in `net ping` leaves the service usable |

The QEMU runs used a scratch FAT disk with the kernel and `/bin`, `startup=` in `/etc/nova.ini`, and the guest's output
sent back with `sertx`. `scripts/qemu.sh` now gives the machine a NIC on QEMU's user network.

The Unix tools and the TCP client: host tests against a simulated server (`libs/nova-net/tests/tools.rs`), and run on
the UTM VM (2026-12-05) against real hosts; a 300 KB `wget` matched the original byte for byte. `netcat` printed a
server's reply (2026-12-06), 30 `wget`s in a row succeeded, an abandoned connection was reset after 30 s, a 1 MB download
was counted for the terminal, and Nova answered the Mac's pings during Doom (20/20) and with the desktop up (5/5).

## Next
In order: listening sockets; HTTPS; a TCP that sends more than one segment at a time; lease renewal from the idle hook (needs a DHCP state machine that does not wait). See [IDEAS.md](IDEAS.md).
