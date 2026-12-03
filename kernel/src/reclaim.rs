//! Giving back what a program held when it ends abnormally (crash, Ctrl-C, panic): memory, events (timers) and open files.
//!
//! The firmware's boot services table and the file protocol are hooked once at boot. A resource is recorded only when the
//! call comes from code inside a running program's image (the return address says so), so what the firmware or the kernel
//! allocates on a program's behalf is never touched. It is given back when an application ends, however it ends (UEFI
//! itself frees nothing). A resident driver (the desktop) keeps what it has. Not tracked: protocols a program installs
//! and its key notifications.
use crate::global::Global;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Kind { Event, File, Pool, Pages }

/// (kind, address or handle) -> (owning image, size in bytes).
#[derive(Default)]
pub struct Ledger(BTreeMap<(Kind, usize), (usize, usize)>);

impl Ledger {
    pub const fn new() -> Ledger { Ledger(BTreeMap::new()) }
    pub fn record(&mut self, image: usize, kind: Kind, at: usize, bytes: usize) { self.0.insert((kind, at), (image, bytes)); }
    pub fn forget(&mut self, kind: Kind, at: usize) { self.0.remove(&(kind, at)); }
    /// Remove and return what `image` holds, in the order it should be released (events first: they stop callbacks).
    pub fn take(&mut self, image: usize) -> Vec<(Kind, usize, usize)> {
        let v: Vec<(Kind, usize, usize)> = self.0.iter().filter(|(_, o)| o.0 == image).map(|(k, o)| (k.0, k.1, o.1)).collect();
        for e in &v { self.0.remove(&(e.0, e.1)); }
        v
    }
    /// Bytes of memory `image` holds.
    pub fn bytes(&self, image: usize) -> usize { self.0.values().filter(|o| o.0 == image).map(|o| o.1).sum() }
    pub fn len(&self) -> usize { self.0.len() }
    pub fn is_empty(&self) -> bool { self.0.is_empty() }
}

static LEDGER: Global<Ledger> = Global::new(Ledger::new());

#[cfg(target_os = "uefi")]
pub use imp::{held_bytes, install, release};
#[cfg(not(target_os = "uefi"))]
pub fn held_bytes(image: usize) -> usize { LEDGER.with(|l| l.bytes(image)) }

#[cfg(target_os = "uefi")]
mod imp {
    use super::*;
    use crate::klog::Fac;
    use crate::{fault, klog_info, klog_warn};
    use core::ffi::c_void;
    use core::ptr::null_mut;
    use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
    use nova_sys::*;

    // word positions in EFI_BOOT_SERVICES: the 24 byte header, then the services in specification order
    const ALLOCATE_PAGES: usize = 3 + 2;
    const FREE_PAGES: usize = 3 + 3;
    const ALLOCATE_POOL: usize = 3 + 5;
    const FREE_POOL: usize = 3 + 6;
    const CREATE_EVENT: usize = 3 + 7;
    const CLOSE_EVENT: usize = 3 + 11;

    /// The functions we replaced.
    static ORIG: [AtomicUsize; 10] = [const { AtomicUsize::new(0) }; 10];
    const O_APAGES: usize = 0;
    const O_FPAGES: usize = 1;
    const O_APOOL: usize = 2;
    const O_FPOOL: usize = 3;
    const O_CEVENT: usize = 4;
    const O_XEVENT: usize = 5;
    const O_VOLUME: usize = 6;
    const O_OPEN: usize = 7;
    const O_CLOSE: usize = 8;
    const O_DELETE: usize = 9;

    /// Set while the ledger is being changed: its own allocations pass straight through.
    static BUSY: AtomicBool = AtomicBool::new(false);
    /// Number of records, so that frees cost nothing while no program holds anything.
    static COUNT: AtomicUsize = AtomicUsize::new(0);

    fn with(f: impl FnOnce(&mut Ledger)) {
        if BUSY.swap(true, Relaxed) { return; }
        LEDGER.with(|l| { f(l); COUNT.store(l.len(), Relaxed); });
        BUSY.store(false, Relaxed);
    }
    /// A new resource at `at`, asked for from `caller`.
    fn took(kind: Kind, at: usize, bytes: usize, caller: usize) {
        let owner = fault::owner(caller as u64);
        if owner.is_none() && COUNT.load(Relaxed) == 0 { return; }
        with(|l| match owner { Some(i) => l.record(i, kind, at, bytes), None => l.forget(kind, at) });
    }
    fn gave(kind: Kind, at: usize) { if COUNT.load(Relaxed) != 0 { with(|l| l.forget(kind, at)); } }

    // SAFETY (all `orig` uses): the slot holds the firmware function of exactly this signature, saved by `install`.
    unsafe fn orig<F: Copy>(i: usize) -> F { let p = ORIG[i].load(Relaxed); core::mem::transmute_copy::<usize, F>(&p) }

    /// An entry that passes its caller's address to the hook as one more argument.
    macro_rules! with_caller {
        ($name:ident, $reg:literal, $hook:ident) => {
            #[unsafe(naked)]
            unsafe extern "efiapi" fn $name() { core::arch::naked_asm!(concat!("mov ", $reg, ", x30"), "b {}", sym $hook) }
        };
    }
    with_caller!(allocate_pool_entry, "x3", allocate_pool);
    with_caller!(allocate_pages_entry, "x4", allocate_pages);
    with_caller!(create_event_entry, "x5", create_event);
    with_caller!(open_volume_entry, "x2", open_volume);
    with_caller!(open_entry, "x5", open);

    unsafe extern "efiapi" fn allocate_pool(kind: u32, size: usize, out: *mut *mut c_void, caller: usize) -> Status {
        let f: unsafe extern "efiapi" fn(u32, usize, *mut *mut c_void) -> Status = orig(O_APOOL);
        let r = f(kind, size, out);
        if r == SUCCESS { took(Kind::Pool, *out as usize, size, caller); }
        r
    }
    unsafe extern "efiapi" fn free_pool(p: *mut c_void) -> Status {
        gave(Kind::Pool, p as usize);
        let f: unsafe extern "efiapi" fn(*mut c_void) -> Status = orig(O_FPOOL);
        f(p)
    }
    unsafe extern "efiapi" fn allocate_pages(how: u32, kind: u32, pages: usize, at: *mut u64, caller: usize) -> Status {
        let f: unsafe extern "efiapi" fn(u32, u32, usize, *mut u64) -> Status = orig(O_APAGES);
        let r = f(how, kind, pages, at);
        if r == SUCCESS { took(Kind::Pages, *at as usize, pages * 4096, caller); }
        r
    }
    unsafe extern "efiapi" fn free_pages(at: u64, pages: usize) -> Status {
        gave(Kind::Pages, at as usize);                      // (freeing part of a block forgets the rest: it then leaks)
        let f: unsafe extern "efiapi" fn(u64, usize) -> Status = orig(O_FPAGES);
        f(at, pages)
    }
    unsafe extern "efiapi" fn create_event(kind: u32, tpl: usize, notify: *mut c_void, ctx: *mut c_void, out: *mut *mut c_void, caller: usize) -> Status {
        let f: unsafe extern "efiapi" fn(u32, usize, *mut c_void, *mut c_void, *mut *mut c_void) -> Status = orig(O_CEVENT);
        let r = f(kind, tpl, notify, ctx, out);
        if r == SUCCESS { took(Kind::Event, *out as usize, 0, caller); }
        r
    }
    unsafe extern "efiapi" fn close_event(e: *mut c_void) -> Status {
        gave(Kind::Event, e as usize);
        let f: unsafe extern "efiapi" fn(*mut c_void) -> Status = orig(O_XEVENT);
        f(e)
    }

    // ---- files: each handle carries its own copy of the protocol table, so hooking is per handle
    unsafe fn hook_file(h: *mut FileProtocol) {
        let (o, c, d) = ((*h).open as usize, (*h).close as usize, (*h).delete as usize);
        if o == open_entry as *const () as usize { return; }
        let _ = ORIG[O_OPEN].compare_exchange(0, o, Relaxed, Relaxed);
        let _ = ORIG[O_CLOSE].compare_exchange(0, c, Relaxed, Relaxed);
        let _ = ORIG[O_DELETE].compare_exchange(0, d, Relaxed, Relaxed);
        if ORIG[O_OPEN].load(Relaxed) != o { return; }       // another driver's handle: leave it alone
        let slot = core::ptr::addr_of_mut!((*h).open) as *mut usize;
        *slot = open_entry as *const () as usize;            // open, close, delete are consecutive
        *slot.add(1) = close as *const () as usize;
        *slot.add(2) = delete as *const () as usize;
    }
    unsafe fn opened(h: *mut FileProtocol, caller: usize) {
        if fault::owner(caller as u64).is_some() { hook_file(h); took(Kind::File, h as usize, 0, caller); }
    }
    unsafe extern "efiapi" fn open_volume(fs: *mut SimpleFileSystem, root: *mut *mut FileProtocol, caller: usize) -> Status {
        let f: unsafe extern "efiapi" fn(*mut SimpleFileSystem, *mut *mut FileProtocol) -> Status = orig(O_VOLUME);
        let r = f(fs, root);
        if r == SUCCESS { opened(*root, caller); }
        r
    }
    unsafe extern "efiapi" fn open(dir: *mut FileProtocol, out: *mut *mut FileProtocol, name: *const u16, mode: u64, attrs: u64, caller: usize) -> Status {
        let f: unsafe extern "efiapi" fn(*mut FileProtocol, *mut *mut FileProtocol, *const u16, u64, u64) -> Status = orig(O_OPEN);
        let r = f(dir, out, name, mode, attrs);
        if r == SUCCESS { opened(*out, caller); }
        r
    }
    unsafe extern "efiapi" fn close(h: *mut FileProtocol) -> Status {
        gave(Kind::File, h as usize);
        let f: unsafe extern "efiapi" fn(*mut FileProtocol) -> Status = orig(O_CLOSE);
        f(h)
    }
    unsafe extern "efiapi" fn delete(h: *mut FileProtocol) -> Status {
        gave(Kind::File, h as usize);
        let f: unsafe extern "efiapi" fn(*mut FileProtocol) -> Status = orig(O_DELETE);
        f(h)
    }

    /// Hook the services (boot step, after the kernel's own allocations need no tracking).
    pub fn install() {
        let bs = nova_rt::boot_services() as *const BootServices as *mut usize;
        // SAFETY: the boot services table and the protocol instance are writable firmware memory; each replacement has
        // the signature of what it replaces (the naked entries only add an argument in a free register).
        unsafe {
            let swap = |slot: *mut usize, keep: usize, new: usize| { ORIG[keep].store(*slot, Relaxed); *slot = new; };
            swap(bs.add(ALLOCATE_POOL), O_APOOL, allocate_pool_entry as *const () as usize);
            swap(bs.add(FREE_POOL), O_FPOOL, free_pool as *const () as usize);
            swap(bs.add(ALLOCATE_PAGES), O_APAGES, allocate_pages_entry as *const () as usize);
            swap(bs.add(FREE_PAGES), O_FPAGES, free_pages as *const () as usize);
            swap(bs.add(CREATE_EVENT), O_CEVENT, create_event_entry as *const () as usize);
            swap(bs.add(CLOSE_EVENT), O_XEVENT, close_event as *const () as usize);
            let mut sfs: *mut c_void = null_mut();
            if (nova_rt::boot_services().locate_protocol)(&SIMPLE_FS_GUID, null_mut(), &mut sfs) == SUCCESS && !sfs.is_null() {
                swap(core::ptr::addr_of_mut!((*(sfs as *mut SimpleFileSystem)).open_volume) as *mut usize, O_VOLUME, open_volume_entry as *const () as usize);
            }
        }
        klog_info!(Fac::Kernel, "resource tracking installed");
    }

    /// Memory `image` holds right now.
    pub fn held_bytes(image: usize) -> usize { let mut n = 0; with(|l| n = l.bytes(image)); n }

    /// `image` has ended: give back what it held (`free`), or only forget the records.
    pub fn release(image: usize, free: bool) {
        let mut held = Vec::new();
        with(|l| held = l.take(image));
        if !free || held.is_empty() { return; }
        let (mut blocks, mut bytes, mut files, mut events, mut failed) = (0, 0, 0, 0, 0);
        for (kind, at, size) in held {
            // SAFETY: the program that owned the resource is gone and never released it.
            let r = unsafe {
                match kind {
                    Kind::Event => { events += 1; close_event(at as *mut c_void) }
                    Kind::File => { files += 1; close(at as *mut FileProtocol) }
                    Kind::Pool => { blocks += 1; bytes += size; free_pool(at as *mut c_void) }
                    Kind::Pages => { blocks += 1; bytes += size; free_pages(at as u64, size / 4096) }
                }
            };
            if r != SUCCESS { failed += 1; }
        }
        klog_info!(Fac::Exec, "released {} blocks ({} KB), {} files, {} events", blocks, bytes / 1024, files, events);
        if failed > 0 { klog_warn!(Fac::Exec, "{} of them could not be released", failed); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_image_gets_its_own_back_events_first() {
        let mut l = Ledger::new();
        l.record(1, Kind::Pool, 0x10, 5);
        l.record(1, Kind::Event, 0x99, 0);
        l.record(2, Kind::Pool, 0x20, 7);
        l.record(1, Kind::Pool, 0x30, 1);
        assert_eq!((l.bytes(1), l.bytes(2)), (6, 7));
        l.forget(Kind::Pool, 0x30);
        assert_eq!(l.take(1), [(Kind::Event, 0x99, 0), (Kind::Pool, 0x10, 5)]);
        assert_eq!((l.len(), l.take(1).len()), (1, 0));
        l.record(3, Kind::Pool, 0x20, 8);                   // the address was given out again: the newer owner counts
        assert!(l.take(2).is_empty() && !l.is_empty());
    }
}
