//! Resource accounting per client task (the Activity Monitor's numbers). Slot 0 is the kernel itself (the desktop, the
//! shell, work done outside any client task); slot `tag + 1` is the client task spawned with `tag`. Counters only ever grow;
//! the monitor takes differences. Single-threaded kernel, so plain `Global` state is enough.
use crate::{thread, Global};

pub const SLOTS: usize = 17;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Counters {
    /// milliseconds the task ran (from being resumed until it waited again)
    pub cpu_ms: u64,
    pub disk_read: u64,
    pub disk_write: u64,
    pub disk_ops: u64,
    pub net_rx: u64,
    pub net_tx: u64,
}

/// What kind of traffic a call reports (the numbers of the services `acct` call).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { DiskRead = 0, DiskWrite = 1, NetRx = 2, NetTx = 3,
    /// network traffic of background work: counted for the system (slot 0), whatever task happens to run
    SysRx = 4, SysTx = 5 }

impl Kind {
    pub fn from_u32(k: u32) -> Option<Kind> {
        Some(match k { 0 => Kind::DiskRead, 1 => Kind::DiskWrite, 2 => Kind::NetRx, 3 => Kind::NetTx, 4 => Kind::SysRx, 5 => Kind::SysTx, _ => return None })
    }
}

static C: Global<[Counters; SLOTS]> = Global::new([Counters { cpu_ms: 0, disk_read: 0, disk_write: 0, disk_ops: 0, net_rx: 0, net_tx: 0 }; SLOTS]);

fn slot_of(tag: Option<i32>) -> usize { match tag { Some(t) if (t as usize) < SLOTS - 1 && t >= 0 => t as usize + 1, _ => 0 } }

/// Count `bytes` of traffic for the running task (the kernel slot when no client task is running).
/// When another image keeps the per-task numbers (the desktop program), this one only passes traffic on.
pub fn add(kind: Kind, bytes: u64) {
    match FORWARD.with(|f| *f) { Some(f) => f(kind, bytes), None => {
        let tag = if matches!(kind, Kind::SysRx | Kind::SysTx) { None } else { thread::current_tag() };
        add_for(tag, kind, bytes)
    } }
}
static FORWARD: Global<Option<fn(Kind, u64)>> = Global::new(None);
pub fn set_forward(f: Option<fn(Kind, u64)>) { FORWARD.with(|s| *s = f); }

pub fn add_for(tag: Option<i32>, kind: Kind, bytes: u64) {
    C.with(|c| {
        let s = &mut c[slot_of(tag)];
        match kind {
            Kind::DiskRead => { s.disk_read += bytes; s.disk_ops += 1; }
            Kind::DiskWrite => { s.disk_write += bytes; s.disk_ops += 1; }
            Kind::NetRx | Kind::SysRx => s.net_rx += bytes,
            Kind::NetTx | Kind::SysTx => s.net_tx += bytes,
        }
    });
}

pub fn add_cpu(tag: i32, ms: u64) { C.with(|c| c[slot_of(Some(tag))].cpu_ms += ms); }
pub fn counters(tag: Option<i32>) -> Counters { C.with(|c| c[slot_of(tag)]) }
/// A task slot is reused: its counters start from zero again.
pub fn reset(tag: i32) { C.with(|c| c[slot_of(Some(tag))] = Counters::default()); }
/// Sum over every slot.
pub fn total() -> Counters {
    C.with(|c| c.iter().fold(Counters::default(), |mut a, s| {
        a.cpu_ms += s.cpu_ms; a.disk_read += s.disk_read; a.disk_write += s.disk_write; a.disk_ops += s.disk_ops;
        a.net_rx += s.net_rx; a.net_tx += s.net_tx; a
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn traffic_lands_in_the_right_slot_and_resets() {
        reset(2);
        add_for(Some(2), Kind::DiskWrite, 100);
        add_for(Some(2), Kind::DiskRead, 40);
        add_for(None, Kind::DiskRead, 7);
        add_cpu(2, 15);
        let c = counters(Some(2));
        assert_eq!((c.disk_write, c.disk_read, c.disk_ops, c.cpu_ms), (100, 40, 2, 15));
        assert!(counters(None).disk_read >= 7);
        reset(2);
        assert_eq!(counters(Some(2)), Counters::default());
        assert_eq!(Kind::from_u32(3), Some(Kind::NetTx));
        assert_eq!(Kind::from_u32(9), None);
        let before = counters(None).net_rx;
        add(Kind::from_u32(4).unwrap(), 60);
        assert_eq!(counters(None).net_rx, before + 60, "background traffic is the system's");
    }
}
