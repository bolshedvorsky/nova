//! Host tests of the store and the disk mirror. The fake volume is the oracle of tests/host_disk.c: it behaves like UEFI
//! where it matters. A directory handle keeps its read position (only a new `open`, or `set_position(0)`, starts at the
//! first entry), subdirectories list "." and ".." (the root does not), and nothing is ever deleted unless asked.
use super::*;
use crate::disk::{OpenKind, RawEntry, RawHandle, RawVolume, VolBackend};
use alloc::rc::Rc;
use core::cell::RefCell;
use nova_fs::{Fs, OpenMode};

// ------------------------------------------------------------------ the fake volume
struct Node { used: bool, is_dir: bool, parent: usize, name: String, data: Vec<u8>, sec: u32 }
struct Disk { nodes: Vec<Node>, clock: u32, deletes: usize, fail_reads: bool, fail_writes: bool, full: bool }
type Shared = Rc<RefCell<Disk>>;

impl Disk {
    fn new() -> Disk { Disk { nodes: alloc::vec![Node { used: true, is_dir: true, parent: 0, name: String::new(), data: Vec::new(), sec: 0 }], clock: 10, deletes: 0, fail_reads: false, fail_writes: false, full: false } }
    fn find_in(&self, parent: usize, name: &str) -> Option<usize> {
        (1..self.nodes.len()).find(|&i| self.nodes[i].used && self.nodes[i].parent == parent && self.nodes[i].name.eq_ignore_ascii_case(name))
    }
    fn path(&self, p: &str) -> Option<usize> {
        let mut cur = 0;
        for c in p.split('/').filter(|c| !c.is_empty()) { cur = self.find_in(cur, c)?; }
        Some(cur)
    }
    fn add(&mut self, parent: usize, name: &str, is_dir: bool, data: &[u8]) -> usize {
        self.clock += 1;
        self.nodes.push(Node { used: true, is_dir, parent, name: name.to_string(), data: data.to_vec(), sec: self.clock });
        self.nodes.len() - 1
    }
    /// Create or replace a file (or create a directory when `text` is None) behind the kernel's back.
    fn put(&mut self, p: &str, text: Option<&str>) {
        let (dir, name) = match p.rfind('/') { Some(i) => (&p[..i], &p[i + 1..]), None => ("", p) };
        let par = self.path(dir).expect("parent");
        match (self.find_in(par, name), text) {
            (None, t) => { self.add(par, name, t.is_none(), t.unwrap_or("").as_bytes()); }
            (Some(n), Some(t)) => { self.clock += 1; self.nodes[n].data = t.as_bytes().to_vec(); self.nodes[n].sec = self.clock; }
            (Some(_), None) => {}
        }
    }
    fn remove(&mut self, p: &str) { let n = self.path(p).unwrap(); self.nodes[n].used = false; }
    /// Other modification time, same size and content length.
    fn touch(&mut self, p: &str) { let n = self.path(p).unwrap(); self.clock += 1; self.nodes[n].sec = self.clock; }
    fn text(&self, p: &str) -> Option<String> { self.path(p).filter(|&n| !self.nodes[n].is_dir).map(|n| String::from_utf8_lossy(&self.nodes[n].data).into_owned()) }
    fn exists(&self, p: &str) -> bool { self.path(p).is_some_and(|n| n != 0 || p.is_empty()) }
}

struct Fake(Shared);
struct H { d: Shared, node: usize, pos: u64 }

impl RawVolume for Fake {
    fn open(&mut self, p: &str, kind: OpenKind) -> Option<Box<dyn RawHandle>> {
        let mut d = self.0.borrow_mut();
        if matches!(kind, OpenKind::CreateFile | OpenKind::CreateDir) && d.fail_writes { return None; }
        let node = match d.path(p) {
            Some(n) => n,
            None if matches!(kind, OpenKind::CreateFile | OpenKind::CreateDir) => {
                let (dir, name) = match p.rfind('/') { Some(i) => (&p[..i], &p[i + 1..]), None => ("", p) };
                let par = d.path(dir)?;
                d.add(par, name, kind == OpenKind::CreateDir, b"")
            }
            None => return None,
        };
        Some(Box::new(H { d: self.0.clone(), node, pos: 0 }))
    }
}

impl RawHandle for H {
    fn next_entry(&mut self) -> Option<RawEntry> {
        let d = self.d.borrow();
        if d.fail_reads { return None; }
        let mut list: Vec<(String, bool, usize, u32)> = Vec::new();
        if self.node != 0 { list.push((".".into(), true, 0, 0)); list.push(("..".into(), true, 0, 0)); }
        for i in 1..d.nodes.len() { let n = &d.nodes[i]; if n.used && n.parent == self.node { list.push((n.name.clone(), n.is_dir, n.data.len(), n.sec)); } }
        let (name, is_dir, size, sec) = list.get(self.pos as usize)?.clone();
        self.pos += 1;                                           // the handle keeps its position
        Some(RawEntry { name, is_dir, size: size as u64, modified: Time { year: 2026, month: 1, day: 1, hour: 0, min: (sec / 60) as u8, sec: (sec % 60) as u8 }, attr: if is_dir { ATTR_DIRECTORY } else { ATTR_ARCHIVE } })
    }
    fn set_position(&mut self, pos: u64) { self.pos = pos; }
    fn read_all(&mut self, size: usize) -> Option<Vec<u8>> {
        let d = self.d.borrow();
        let n = &d.nodes[self.node];
        let from = (self.pos as usize).min(n.data.len());
        let to = (from + size).min(n.data.len());
        Some(n.data[from..to].to_vec())
    }
    fn write_all(&mut self, data: &[u8]) -> bool {
        let mut d = self.d.borrow_mut();
        if d.fail_writes || (d.full && !data.is_empty()) { return false; }      // full: the file is created, the data refused
        d.clock += 1; let c = d.clock;
        let n = &mut d.nodes[self.node];
        n.data = data.to_vec(); n.sec = c;
        true
    }
    fn delete(self: Box<Self>) -> bool { let mut d = self.d.borrow_mut(); d.deletes += 1; d.nodes[self.node].used = false; true }
    fn rename(self: Box<Self>, to: &str) -> bool {
        let mut d = self.d.borrow_mut();
        if d.path(to).is_some() { return false; }                        // as FAT: nothing may be there
        d.nodes[self.node].name = nova_fs::path::base_of(to).to_string();
        true
    }
}

fn leak(s: Store) -> &'static Global<Store> { Box::leak(Box::new(Global::new(s))) }

/// A store mirrored onto a fake volume with the C test's tree: apps/{hello,probe}.efi, a.txt, sub/x.txt, EFI/boot.efi.
fn boot() -> (Store, Shared) {
    let disk: Shared = Rc::new(RefCell::new(Disk::new()));
    {
        let mut d = disk.borrow_mut();
        d.put("apps", None); d.put("apps/hello.efi", Some("MZhello")); d.put("apps/probe.efi", Some("MZprobe"));
        d.put("a.txt", Some("alpha")); d.put("sub", None); d.put("sub/x.txt", Some("xx")); d.put("EFI", None); d.put("EFI/boot.efi", Some("boot"));
    }
    let mut s = Store::new();
    s.set_backend(Box::new(VolBackend(Fake(disk.clone()))));
    s.load();
    (s, disk)
}
fn has(s: &Store, p: &str) -> bool { s.find(p).is_some() }
fn text(s: &Store, p: &str) -> String { String::from_utf8_lossy(&s.get(s.find(p).unwrap()).data).into_owned() }

// ------------------------------------------------------------------ disk mirror: port of tests/host_disk.c
#[test]
fn boot_load_reads_the_volume_but_not_efi() {
    let (s, _) = boot();
    assert!(has(&s, "apps") && has(&s, "apps/hello.efi") && has(&s, "a.txt") && has(&s, "sub/x.txt") && !has(&s, "EFI") && !has(&s, "EFI/boot.efi"));
    assert_eq!(s.entries().len(), 6);
    let c = s.chkdsk();
    assert_eq!((c.files, c.dirs, c.bytes), (4, 2, 7 + 7 + 5 + 2));
    assert_eq!(text(&s, "A.TXT"), "alpha");
}

#[test]
fn rescan_twice_in_a_row_changes_nothing() {
    let (mut s, d) = boot();
    assert_eq!(s.rescan(), (0, 0));
    assert_eq!(s.rescan(), (0, 0));
    assert_eq!(s.entries().len(), 6);
    assert!(has(&s, "apps/hello.efi") && has(&s, "a.txt") && has(&s, "sub/x.txt"));
    assert_eq!(d.borrow().deletes, 0);
    assert_eq!(text(&s, "a.txt"), "alpha");
}

#[test]
fn changes_behind_the_back_are_picked_up() {
    let (mut s, d) = boot();
    // a program creates a directory with a file, rewrites a file and deletes another
    { let mut k = d.borrow_mut(); k.put("ptest_d", None); k.put("ptest_d/new.txt", Some("fresh")); k.put("a.txt", Some("alpha-beta")); k.remove("sub/x.txt"); }
    assert_eq!(s.rescan(), (2, 1));
    assert!(has(&s, "ptest_d") && s.get(s.find("ptest_d").unwrap()).is_dir && has(&s, "ptest_d/new.txt"));
    assert_eq!(text(&s, "a.txt"), "alpha-beta");
    assert!(!has(&s, "sub/x.txt") && has(&s, "sub") && has(&s, "apps/hello.efi") && has(&s, "apps/probe.efi"));
    assert!(s.create("ptest_d/sys.txt", false).is_ok());            // the redirect target `echo x > ptest_d/sys.txt` can now be created
    assert_eq!(d.borrow().deletes, 0);

    // same size, other modification time: reloaded too
    d.borrow_mut().put("a.txt", Some("ALPHA-BETA"));
    d.borrow_mut().touch("a.txt");
    s.rescan();
    assert_eq!(text(&s, "a.txt"), "ALPHA-BETA");
    // same size, same text, only the time: still noticed
    d.borrow_mut().touch("a.txt");
    assert_eq!(s.rescan().0, 1);
}

#[test]
fn ram_only_entries_survive_and_a_vanished_directory_takes_its_content() {
    let (mut s, d) = boot();
    { let mut k = d.borrow_mut(); k.put("ptest_d", None); k.put("ptest_d/new.txt", Some("fresh")); }
    s.rescan();
    let ram = s.create("ram.txt", false).unwrap();
    assert_eq!(s.get(ram).mtime, 0);
    { let mut k = d.borrow_mut(); k.remove("ptest_d/new.txt"); k.remove("ptest_d"); }
    s.rescan();
    assert!(has(&s, "ram.txt") && !has(&s, "ptest_d") && !has(&s, "ptest_d/new.txt"));
    assert_eq!(d.borrow().deletes, 0);
}

#[test]
fn a_failed_enumeration_leaves_the_store_intact() {
    let (mut s, d) = boot();
    let before = s.entries().len();
    d.borrow_mut().fail_reads = true;
    assert_eq!(s.rescan(), (0, 0));
    d.borrow_mut().fail_reads = false;
    assert_eq!(s.entries().len(), before);
    assert!(has(&s, "apps/hello.efi") && has(&s, "sub/x.txt"));
    assert_eq!(d.borrow().deletes, 0);
}

#[test]
fn a_subdirectory_that_cannot_be_listed_keeps_its_content() {
    // an empty listing of a subdirectory (not even "." / "..") is a failed read for that directory only
    struct Flaky(Fake, &'static str);
    impl RawVolume for Flaky {
        fn open(&mut self, p: &str, k: OpenKind) -> Option<Box<dyn RawHandle>> { if p == self.1 && k == OpenKind::Read { None } else { self.0.open(p, k) } }
    }
    let (mut s, d) = boot();
    s.set_backend(Box::new(VolBackend(Flaky(Fake(d.clone()), "apps"))));
    d.borrow_mut().put("b.txt", Some("beta"));
    s.rescan();
    assert!(has(&s, "b.txt") && has(&s, "apps/hello.efi") && has(&s, "apps/probe.efi"));
}

/// The bug the rule exists for: a scan that reuses an exhausted directory handle sees nothing new. The fake models the
/// position, so this stale backend misses a file that the real one (a fresh handle per scan) finds.
#[test]
fn reusing_an_exhausted_handle_misses_new_files() {
    struct Stale { vol: Fake, root: Option<Box<dyn RawHandle>> }
    impl Backend for Stale {
        fn save(&mut self, _: &str, _: &[u8]) -> bool { false }
        fn mkdir(&mut self, _: &str) -> bool { false }
        fn delete(&mut self, _: &str) -> bool { false }
        fn scan_dir(&mut self, p: &str) -> Option<Vec<DirItem>> {
            let mut h = if p.is_empty() { self.root.take().or_else(|| self.vol.open("", OpenKind::Read))? } else { self.vol.open(p, OpenKind::Read)? };
            let mut out = Vec::new();
            while let Some(e) = h.next_entry() { if e.name != "." && e.name != ".." { out.push(DirItem { name: e.name, is_dir: e.is_dir, size: e.size, modified: e.modified, attr: e.attr }); } }
            if p.is_empty() { self.root = Some(h); }              // BUG: kept for the next scan, already at the end
            Some(out)
        }
        fn read(&mut self, p: &str, size: usize) -> Option<Vec<u8>> { self.vol.open(p, OpenKind::Read)?.read_all(size) }
    }
    let disk: Shared = Rc::new(RefCell::new(Disk::new()));
    disk.borrow_mut().put("a.txt", Some("alpha"));
    let mut stale = Store::new();
    stale.set_backend(Box::new(Stale { vol: Fake(disk.clone()), root: None }));
    stale.load();
    assert!(has(&stale, "a.txt"));
    disk.borrow_mut().put("new.txt", Some("fresh"));
    stale.rescan();
    // the stale handle only returns what lies behind its position: the store would forget a.txt (data loss)
    assert!(!has(&stale, "a.txt"), "the fake must model the handle position, otherwise this oracle proves nothing");
    // the real backend
    let mut good = Store::new();
    good.set_backend(Box::new(VolBackend(Fake(disk.clone()))));
    good.load();
    disk.borrow_mut().put("newer.txt", Some("fresh"));
    good.rescan(); good.rescan();
    assert!(has(&good, "a.txt") && has(&good, "new.txt") && has(&good, "newer.txt"));
}

#[test]
fn the_fake_handle_keeps_its_position() {
    let disk: Shared = Rc::new(RefCell::new(Disk::new()));
    disk.borrow_mut().put("a", Some("1")); disk.borrow_mut().put("d", None);
    let mut v = Fake(disk);
    let mut h = v.open("", OpenKind::Read).unwrap();
    assert!(h.next_entry().is_some() && h.next_entry().is_some() && h.next_entry().is_none() && h.next_entry().is_none());
    h.set_position(0);
    assert!(h.next_entry().is_some());
    assert_eq!(v.open("d", OpenKind::Read).unwrap().next_entry().unwrap().name, ".");
}

#[test]
fn large_files_stay_on_the_disk_until_needed() {
    let disk: Shared = Rc::new(RefCell::new(Disk::new()));
    let big = "x".repeat(LOAD_MAX + 1);
    disk.borrow_mut().put("large.bin", Some(&big)); disk.borrow_mut().put("ok.txt", Some("ok"));
    let mut s = Store::new();
    s.set_backend(Box::new(VolBackend(Fake(disk.clone()))));
    s.load();
    let i = s.find("large.bin").unwrap();
    assert!(s.get(i).big && s.get(i).size() == LOAD_MAX as u64 + 1 && s.get(i).data.is_empty());
    assert!(!s.save(i));                                          // the empty stub is never written over the file
    s.copy("large.bin", "copy.bin", false).unwrap();              // loaded to be copied
    assert_eq!(disk.borrow().text("copy.bin").unwrap(), big);
    let i = s.find("large.bin").unwrap();
    assert_eq!(s.write_at(i, LOAD_MAX + 1, b"y"), Ok(1));         // and can be written past the old limit
    assert!(s.save(i));
    assert_eq!(disk.borrow().text("large.bin").unwrap().len(), LOAD_MAX + 2);
    s.rescan();                                                   // the next rescan drops the contents again
    let i = s.find("large.bin").unwrap();
    assert!(s.get(i).big && s.get(i).data.is_empty() && s.get(i).size() == LOAD_MAX as u64 + 2);
    s.load_big(i).unwrap();
    assert!(!s.get(i).big && s.get(i).data.len() == LOAD_MAX + 2);
    // a file that grows behind our back becomes a stub; one that shrinks is loaded again
    disk.borrow_mut().put("ok.txt", Some(&big));
    s.rescan();
    assert!(s.get(s.find("ok.txt").unwrap()).big);
    disk.borrow_mut().put("ok.txt", Some("small"));
    s.rescan();
    assert!(!s.get(s.find("ok.txt").unwrap()).big && text(&s, "ok.txt") == "small");
    // above FILESZ: listed and deletable, never loaded or overwritten
    let h = s.create_big("huge.bin", FILESZ as u64 + 1).unwrap();
    assert_eq!(s.load_big(h), Err(FsError::NoSpace));
    assert_eq!(s.write_at(h, 0, b"x"), Err(FsError::NoSpace));
    assert_eq!(s.copy("huge.bin", "h2.bin", false), Err(FsError::NoSpace));
    s.remove(h);
}

#[test]
fn a_file_replaced_by_a_directory_and_back() {
    let (mut s, d) = boot();
    { let mut k = d.borrow_mut(); k.remove("a.txt"); k.put("a.txt", None); k.put("a.txt/in.txt", Some("in")); }
    s.rescan();
    assert!(s.get(s.find("a.txt").unwrap()).is_dir && has(&s, "a.txt/in.txt"));
}

// ------------------------------------------------------------------ write-through
#[test]
fn changes_go_through_to_the_disk() {
    let (mut s, d) = boot();
    let i = s.create("new.txt", false).unwrap();
    s.put(i, "hello\n").unwrap();
    assert!(s.save(i));
    assert_eq!(d.borrow().text("new.txt").as_deref(), Some("hello\n"));
    assert_eq!(s.get(i).mtime, 1);
    s.mkdir("dir").unwrap();
    assert!(d.borrow().exists("dir"));
    s.copy("new.txt", "dir/copy.txt", false).unwrap();
    assert_eq!(d.borrow().text("dir/copy.txt").as_deref(), Some("hello\n"));
    s.remove(s.find("new.txt").unwrap());
    assert!(!d.borrow().exists("new.txt"));
    // our own writes are not "news": the rescan reads them back once (time unknown) and then settles
    s.rescan();
    assert_eq!(s.rescan(), (0, 0));
    // a failing disk keeps the data in RAM
    d.borrow_mut().fail_writes = true;
    let j = s.create("ram2.txt", false).unwrap();
    s.put(j, "x").unwrap();
    assert!(!s.save(j));
    assert!(has(&s, "ram2.txt"));
}

// ------------------------------------------------------------------ the store itself (fs.c behaviour)
#[test]
fn names_are_case_insensitive_and_keep_their_case() {
    let mut s = Store::new();
    s.create("Docs", true).unwrap();
    let f = s.create("Docs/Readme.TXT", false).unwrap();
    assert_eq!(s.find("docs/readme.txt"), Some(f));
    assert_eq!(s.create("DOCS/README.txt", false), Ok(f));        // the existing one
    assert_eq!(s.entries().len(), 2);
    assert_eq!(s.resolve("/", "docs\\README.TXT").as_deref(), Some("Docs/Readme.TXT"));
    assert_eq!(s.resolve_raw("/", "docs\\README.TXT").as_deref(), Some("docs/README.TXT"));
    assert_eq!(s.resolve("/docs", "../DOCS/x/..").as_deref(), Some("Docs"));
    assert_eq!(s.resolve("/", "/").as_deref(), Some(""));
    assert_eq!(s.create("Docs", false), Err(FsError::IsDir));
    assert_eq!(s.create("Docs/Readme.TXT", true), Err(FsError::Exists));
    assert_eq!(s.create("nodir/x", false), Err(FsError::NotFound));
    assert_eq!(s.create("Docs/Readme.TXT/x", false), Err(FsError::NotDir));
}

#[test]
fn limits_are_those_of_the_c_store() {
    let mut s = Store::new();
    for i in 0..MAXFILES { s.create(&alloc::format!("f{}", i), false).unwrap(); }
    assert_eq!(s.create("one-too-many", false), Err(FsError::NoSpace));
    assert_eq!(s.chkdsk().free, 0);
    let mut s = Store::new();
    let f = s.create("big.txt", false).unwrap();
    assert_eq!(s.write_at(f, 0, &alloc::vec![b'a'; FILESZ]), Ok(FILESZ));
    assert_eq!(s.write_at(f, FILESZ, b"b"), Err(FsError::NoSpace));
    assert_eq!(s.write_at(f, FILESZ - 2, b"xyz"), Ok(2));         // partial write up to the limit
    assert!(s.put(f, "more").is_err());
    assert!(s.resolve("/", &"a".repeat(PATHMAX)).is_none());
    assert!(s.resolve("/", &"a".repeat(PATHMAX - 1)).is_some());
    assert_eq!(s.create(&"a".repeat(PATHMAX), false), Err(FsError::TooLong));
}

#[test]
fn copy_and_move_trees() {
    let (mut s, d) = boot();
    s.mkdir("w").unwrap();
    s.copy("apps", "w/apps2", false).unwrap();
    assert!(has(&s, "w/apps2/hello.efi") && has(&s, "apps/hello.efi"));
    assert_eq!(d.borrow().text("w/apps2/probe.efi").as_deref(), Some("MZprobe"));
    assert_eq!(s.copy("apps", "apps/inner", false), Err(FsError::Invalid));        // never a directory into itself
    assert_eq!(s.copy("apps", "APPS/inner/deeper", true), Err(FsError::Invalid));
    assert!(!has(&s, "apps/inner"));
    assert_eq!(s.move_("apps", "apps", true), Err(FsError::Invalid));
    // never overwrite without being asked
    assert_eq!(s.copy("a.txt", "sub/x.txt", false), Err(FsError::Exists));
    assert_eq!(text(&s, "sub/x.txt"), "xx");
    s.copy("a.txt", "sub/x.txt", true).unwrap();
    assert_eq!(text(&s, "sub/x.txt"), "alpha");
    assert_eq!(s.copy("a.txt", "sub", true), Err(FsError::IsDir));
    assert_eq!(s.copy("a.txt", "nodir/a.txt", false), Err(FsError::NotFound));
    assert_eq!(s.copy("sub", "a.txt", true), Err(FsError::Exists));               // a directory over a file
    // move a tree: the source is gone in RAM and on the disk
    s.move_("w/apps2", "moved", false).unwrap();
    assert!(!has(&s, "w/apps2") && !has(&s, "w/apps2/hello.efi") && has(&s, "moved/probe.efi"));
    assert!(!d.borrow().exists("w/apps2") && d.borrow().text("moved/hello.efi").as_deref() == Some("MZhello"));
    // a failing child keeps the source directory (a file over the limit cannot move)
    s.create_big("moved/huge.bin", FILESZ as u64 + 1).unwrap();
    assert_eq!(s.move_("moved", "m2", false), Err(FsError::NoSpace));
    assert!(has(&s, "moved") && has(&s, "moved/huge.bin") && !has(&s, "moved/hello.efi") && has(&s, "m2/hello.efi"));
    // letter case only: rename in place, disk follows
    s.move_("a.txt", "A.TXT", false).unwrap();
    assert_eq!(s.get(s.find("a.txt").unwrap()).name, "A.TXT");
    assert_eq!(s.entries().iter().filter(|e| e.name.eq_ignore_ascii_case("a.txt")).count(), 1);
    assert_eq!(s.move_("sub", "SUB", false), Err(FsError::Unsupported));          // directories cannot change case only
}

#[test]
fn rmdir_and_remove() {
    let (mut s, d) = boot();
    assert_eq!(s.rmdir(s.find("apps").unwrap()), Err(FsError::NotEmpty));
    s.remove(s.find("sub/x.txt").unwrap());
    s.rmdir(s.find("sub").unwrap()).unwrap();
    assert!(!d.borrow().exists("sub"));
    assert_eq!(s.rmdir(s.find("a.txt").unwrap()), Err(FsError::NotDir));
}

#[test]
fn seed_files_and_user_versions_win() {
    let mut s = Store::new();
    s.ensure_layout();
    for d in LAYOUT_DIRS { assert!(s.is_dir_path(d), "{}", d); }
    let h = s.create("root/demo.sh", false).unwrap();
    s.put(h, "mine").unwrap();
    s.seed();
    assert_eq!(text(&s, "root/demo.sh"), "mine");
    assert_eq!(s.entries().len(), LAYOUT_DIRS.len() + 1, "no sample programs are seeded");
    let (mut s, d) = boot();
    s.seed();
    assert!(d.borrow().text("root/demo.sh").unwrap().starts_with("# Nova demo shell script.  Try:  ./demo.sh World\n"));   // saved on the disk
}

#[test]
fn chkdsk_counts_big_files_by_their_real_size() {
    let mut s = Store::new();
    s.mkdir("d").unwrap();
    let f = s.create("d/a", false).unwrap(); s.put(f, "12345").unwrap();
    s.create_big("huge.efi", 5_000_000).unwrap();
    assert_eq!(s.chkdsk(), Chkdsk { bytes: 5_000_005, files: 2, dirs: 1, free: MAXFILES - 3, max_entries: MAXFILES, max_file: FILESZ });
}

#[test]
fn children_and_listing_order() {
    let mut s = Store::new();
    s.create("b", true).unwrap(); s.create("a.txt", false).unwrap(); s.create("b/c", false).unwrap();
    let names = |s: &Store, d: &str| s.children(d).into_iter().map(|i| s.get(i).name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&s, ""), ["b", "a.txt"]);
    assert_eq!(names(&s, "b"), ["b/c"]);
    assert!(s.dir_empty("nothing"));
}

// ------------------------------------------------------------------ StoreFs: the nova_fs::Fs seen by the DOS layer
fn fs_on(s: Store) -> StoreFs { StoreFs::on(leak(s), "/") }

#[test]
fn storefs_files_dirs_and_write_through() {
    let (s, d) = boot();
    let mut fs = fs_on(s);
    assert_eq!(fs.cwd(), "/");
    assert!(fs.stat("/").unwrap().is_dir);
    assert_eq!(fs.stat("/APPS/hello.EFI").unwrap().size, 7);
    assert_eq!(fs.stat("nope"), Err(FsError::NotFound));
    let names: Vec<String> = fs.list("/apps", 100).unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["hello.efi", "probe.efi"]);
    assert_eq!(fs.list("/", 2).unwrap().len(), 2);
    assert_eq!(fs.list("/a.txt", 9), Err(FsError::NotDir));
    nova_fs::write_file(&mut fs, "/new.txt", b"data").unwrap();
    assert_eq!(d.borrow().text("new.txt").as_deref(), Some("data"));
    assert_eq!(nova_fs::read_file(&mut fs, "NEW.TXT", 100).unwrap(), b"data");
    // append through Create keeps the content; Truncate empties; CreateNew refuses
    let fd = fs.open("new.txt", OpenMode::Create).unwrap();
    let mut buf = [0u8; 2];
    assert_eq!(fs.read(fd, &mut buf).unwrap(), 2);
    fs.write(fd, b"XY").unwrap();
    fs.close(fd).unwrap();
    assert_eq!(d.borrow().text("new.txt").as_deref(), Some("daXY"));
    assert_eq!(fs.open("new.txt", OpenMode::CreateNew), Err(FsError::Exists));
    assert_eq!(fs.open("apps", OpenMode::Read), Err(FsError::IsDir));
    assert_eq!(fs.open("missing", OpenMode::Read), Err(FsError::NotFound));
    let fd = fs.open("new.txt", OpenMode::Read).unwrap();
    assert_eq!(fs.write(fd, b"no"), Err(FsError::Denied));
    fs.close(fd).unwrap();
    assert_eq!(fs.close(fd), Err(FsError::Invalid));
    let fd = fs.open("new.txt", OpenMode::Truncate).unwrap();
    fs.close(fd).unwrap();
    assert_eq!(d.borrow().text("new.txt").as_deref(), Some(""));
    // created and closed without writing: still on the disk
    let fd = fs.open("empty.txt", OpenMode::Create).unwrap();
    fs.close(fd).unwrap();
    assert!(d.borrow().exists("empty.txt"));
    fs.create_dir("sub/deep").unwrap();
    assert_eq!(fs.create_dir("sub/deep"), Err(FsError::Exists));
    assert_eq!(fs.create_dir("none/deep"), Err(FsError::NotFound));
    assert!(d.borrow().exists("sub/deep"));
    assert_eq!(fs.remove_dir("sub"), Err(FsError::NotEmpty));
    assert_eq!(fs.remove_file("sub"), Err(FsError::IsDir));
    fs.remove_dir("sub/deep").unwrap();
    fs.remove_file("empty.txt").unwrap();
    assert!(!d.borrow().exists("sub/deep") && !d.borrow().exists("empty.txt"));
}

#[test]
fn storefs_rename_never_overwrites_and_moves_trees() {
    let (s, d) = boot();
    let mut fs = fs_on(s);
    assert_eq!(fs.rename("a.txt", "sub/x.txt"), Err(FsError::Exists));
    fs.rename("a.txt", "b.txt").unwrap();
    assert!(d.borrow().exists("b.txt") && !d.borrow().exists("a.txt"));
    fs.rename("apps", "bin").unwrap();
    assert!(d.borrow().exists("bin/hello.efi") && !d.borrow().exists("apps"));
    assert_eq!(fs.rename("bin", "bin/inside"), Err(FsError::Invalid));
    assert_eq!(fs.rename("zzz", "y"), Err(FsError::NotFound));
    fs.rename("b.txt", "B.TXT").unwrap();                         // letter case only
    assert_eq!(fs.list("/", 99).unwrap().iter().filter(|e| e.name.eq_ignore_ascii_case("b.txt")).count(), 1);
}

#[test]
fn storefs_set_len_limits_and_big_files() {
    let (s, _) = boot();
    let mut fs = fs_on(s);
    let fd = fs.open("a.txt", OpenMode::Write).unwrap();
    fs.set_len(fd, 3).unwrap();
    assert_eq!(fs.set_len(fd, FILESZ as u64 + 1), Err(FsError::NoSpace));
    fs.close(fd).unwrap();
    assert_eq!(nova_fs::read_file(&mut fs, "a.txt", 10).unwrap(), b"alp");
    let big = alloc::vec![b'q'; FILESZ + 10];
    assert!(nova_fs::write_file(&mut fs, "toobig", &big).is_err());     // fills up to the limit, then NoSpace
    // a file over the limit reads empty, cannot be opened for writing, can be deleted
    let st = fs.store;
    st.with(|s| { s.create_big("huge.efi", FILESZ as u64 + 1).unwrap(); });
    assert_eq!(fs.stat("huge.efi").unwrap().size, FILESZ as u64 + 1);
    assert_eq!(nova_fs::read_file(&mut fs, "huge.efi", 10).unwrap(), b"");
    assert_eq!(fs.open("huge.efi", OpenMode::Write), Err(FsError::NoSpace));
    fs.remove_file("huge.efi").unwrap();
}

#[test]
fn storefs_relative_paths_follow_the_cwd_and_rescan_works() {
    let (s, d) = boot();
    let st = leak(s);
    let mut fs = StoreFs::on(st, "/apps");
    assert_eq!(fs.stat("HELLO.EFI").unwrap().size, 7);
    assert_eq!(fs.stat("../a.txt").unwrap().size, 5);
    assert_eq!(fs.stat("\\sub\\x.txt").unwrap().size, 2);
    d.borrow_mut().put("apps/late.efi", Some("MZ"));
    fs.rescan();
    assert_eq!(fs.stat("late.efi").unwrap().size, 2);
}

#[test]
fn dropping_the_fs_saves_files_left_open() {
    let (s, d) = boot();
    {
        let mut fs = fs_on(s);
        let fd = fs.open("left.txt", OpenMode::Create).unwrap();
        fs.write(fd, b"kept").unwrap();
    }
    assert_eq!(d.borrow().text("left.txt").as_deref(), Some("kept"));
}

#[test]
fn ini_helpers_on_the_global_store() {
    // the global store is shared by the whole test binary: only this test touches it
    assert_eq!(read_ini(), "");
    STORE.with(|s| { s.create("etc", true).unwrap(); let i = s.create("etc/nova.ini", false).unwrap(); s.put(i, "resolution=1280x800\n").unwrap(); });
    assert_eq!(crate::ini::get(&read_ini(), "resolution"), Some("1280x800"));
    write_ini("startup=gui\n");
    assert_eq!(read_ini(), "startup=gui\n");
    assert_eq!(chkdsk().files, 1);
}

// ------------------------------------------------------------------ write-back
#[test]
fn write_back_queues_coalesces_and_keeps_the_order_for_moves() {
    let (mut s, d) = boot();
    s.set_backend(Box::new(cache::Cache::new(VolBackend(Fake(d.clone())))));
    s.set_write_back(true);
    let write = |s: &mut Store, p: &str, t: &str| { let i = s.create(p, false).unwrap(); s.get_mut(i).data = t.as_bytes().to_vec(); assert!(s.save(i)); };
    write(&mut s, "new.txt", "one");
    write(&mut s, "NEW.txt", "two");
    assert!(!d.borrow().exists("new.txt"));                       // queued
    s.sync();
    assert_eq!(d.borrow().text("new.txt").as_deref(), Some("two"));
    // a move writes the copy before it deletes the source
    s.move_("a.txt", "moved.txt", false).unwrap();
    assert_eq!((d.borrow().text("moved.txt").as_deref(), d.borrow().exists("a.txt")), (Some("alpha"), false));
    // a file deleted before it was ever written never appears
    write(&mut s, "tmp.txt", "x");
    let i = s.find("tmp.txt").unwrap();
    s.remove(i);
    s.sync();
    assert!(!d.borrow().exists("tmp.txt"));
    // a rescan writes first, so queued files are not forgotten
    write(&mut s, "late.txt", "kept");
    s.rescan();
    assert_eq!((d.borrow().text("late.txt").as_deref(), text(&s, "late.txt").as_str()), (Some("kept"), "kept"));
    // a write that fails at flush time leaves the data in RAM, through later rescans too
    d.borrow_mut().fail_writes = true;
    write(&mut s, "full.txt", "ram");
    s.sync();
    s.rescan();
    assert_eq!(text(&s, "full.txt"), "ram");
}

// ------------------------------------------------------------------ a disk that refuses writes
/// `boot()` with the write-back cache on, and a helper that writes a file the way the shell does.
fn boot_cached() -> (Store, Shared) {
    let (mut s, d) = boot();
    s.set_backend(Box::new(cache::Cache::new(VolBackend(Fake(d.clone())))));
    s.set_write_back(true);
    (s, d)
}
fn put_file(s: &mut Store, p: &str, t: &str) { let i = s.create(p, false).unwrap(); s.get_mut(i).data = t.as_bytes().to_vec(); s.save(i); }

#[test]
fn a_refused_write_is_remembered_reported_once_and_retried() {
    let (mut s, d) = boot_cached();
    d.borrow_mut().full = true;
    put_file(&mut s, "new.txt", "precious");
    s.sync();
    assert_eq!(s.unsaved(), ["new.txt"]);
    assert!(!d.borrow().exists("new.txt"));                          // no empty or truncated file is left
    assert_eq!(s.take_new_unsaved(), ["new.txt"]);
    s.sync();                                                        // still full: still unsaved, but not news
    assert_eq!((s.unsaved().len(), s.take_new_unsaved().len()), (1, 0));
    put_file(&mut s, "new.txt", "precious 2");                       // written again: worth saying again
    s.sync();
    assert_eq!(s.take_new_unsaved(), ["new.txt"]);
    d.borrow_mut().full = false;
    s.sync();
    assert!(s.unsaved().is_empty());
    assert_eq!(d.borrow().text("new.txt").as_deref(), Some("precious 2"));
}

#[test]
fn a_refused_overwrite_survives_a_rescan_and_a_programs_file_wins() {
    let (mut s, d) = boot_cached();
    d.borrow_mut().full = true;
    put_file(&mut s, "a.txt", "newer");
    s.sync();
    s.rescan();
    assert_eq!((text(&s, "a.txt").as_str(), s.unsaved().len()), ("newer", 1));
    // a program then writes the file itself: its version is the current one, and no retry may overwrite it
    d.borrow_mut().full = false;
    d.borrow_mut().put("a.txt", Some("from a program"));
    s.rescan();
    assert_eq!((text(&s, "a.txt").as_str(), s.unsaved().len()), ("from a program", 0));
    s.sync();
    assert_eq!(d.borrow().text("a.txt").as_deref(), Some("from a program"));
}

#[test]
fn a_move_keeps_its_source_when_the_copy_is_refused() {
    for write_back in [true, false] {
        let (mut s, d) = boot_cached();
        s.set_write_back(write_back);
        d.borrow_mut().full = true;
        assert_eq!(s.move_("a.txt", "moved.txt", false), Err(FsError::Io));
        assert_eq!(s.move_("sub", "sub2", false), Err(FsError::Io));
        assert!(has(&s, "a.txt") && has(&s, "sub/x.txt"));
        assert_eq!((d.borrow().text("a.txt").as_deref(), d.borrow().text("sub/x.txt").as_deref()), (Some("alpha"), Some("xx")));
    }
}

#[test]
fn a_directory_the_disk_refused_is_made_by_a_later_sync() {
    let (mut s, d) = boot_cached();
    d.borrow_mut().fail_writes = true;
    s.mkdir("made").unwrap();
    put_file(&mut s, "made/f.txt", "in");
    s.sync();
    assert_eq!(s.unsaved(), ["made", "made/f.txt"]);
    d.borrow_mut().fail_writes = false;
    s.sync();
    assert!(s.unsaved().is_empty());
    assert_eq!(d.borrow().text("made/f.txt").as_deref(), Some("in"));
}

#[test]
fn the_warning_names_the_files_but_not_too_many() {
    assert_eq!(warning(&[]), None);
    let many: Vec<String> = (0..7).map(|i| alloc::format!("f{}", i)).collect();
    let t = warning(&many).unwrap();
    assert!(t.contains("  /f4\n") && !t.contains("/f5") && t.contains("and 2 more"));
}

#[test]
fn a_refused_overwrite_leaves_the_old_version_on_the_disk() {
    let (mut s, d) = boot_cached();
    d.borrow_mut().full = true;
    put_file(&mut s, "a.txt", "newer and longer");
    s.sync();
    assert_eq!(d.borrow().text("a.txt").as_deref(), Some("alpha"));
    assert!(!d.borrow().exists("a.txt.nova~"));
    s.rescan();                                                      // the old version on the disk does not win
    assert_eq!((text(&s, "a.txt").as_str(), s.unsaved().len()), ("newer and longer", 1));
    d.borrow_mut().full = false;
    s.sync();
    assert_eq!(d.borrow().text("a.txt").as_deref(), Some("newer and longer"));
    assert!(!d.borrow().exists("a.txt.nova~"));
}

#[test]
fn boot_finishes_or_discards_an_interrupted_save() {
    let (_, d) = boot();
    {
        let mut d = d.borrow_mut();
        d.put("sub/x.txt.nova~", Some("half"));                       // the original is there: this one may be partial
        d.put("b.txt.nova~", Some("complete"));                       // the original is gone: this one is the file
    }
    let mut s = Store::new();
    s.set_backend(Box::new(cache::Cache::new(VolBackend(Fake(d.clone())))));
    s.load();
    assert_eq!((text(&s, "sub/x.txt").as_str(), text(&s, "b.txt").as_str()), ("xx", "complete"));
    assert!(!has(&s, "sub/x.txt.nova~") && !d.borrow().exists("sub/x.txt.nova~") && !d.borrow().exists("b.txt.nova~"));
}

// ------------------------------------------------------------------ `log save-config` writes past the store
/// The log's view of the same fake volume: straight to the disk, as the firmware file protocol does.
struct Direct(Shared);
struct DirectFile { d: Shared, node: usize }
impl crate::logfile::VolFile for DirectFile {
    fn read(&mut self, buf: &mut [u8]) -> Option<usize> {
        // each handle is read once from the start, then reports the end
        let d = self.d.borrow();
        let data = &d.nodes[self.node].data;
        let n = if buf.len() >= data.len() { data.len() } else { return None };
        buf[..n].copy_from_slice(data);
        self.node = 0;
        Some(n)
    }
    fn write(&mut self, data: &[u8]) -> bool { H { d: self.d.clone(), node: self.node, pos: 0 }.write_all(data) }
    fn seek_end(&mut self) {}
    fn delete(self: Box<Self>) { self.d.borrow_mut().nodes[self.node].used = false; }
}
impl crate::logfile::Volume for Direct {
    fn available(&self) -> bool { true }
    fn open(&self, name: &str, mode: crate::logfile::Mode) -> Option<Box<dyn crate::logfile::VolFile>> {
        let mut d = self.0.borrow_mut();
        let node = match d.path(name) {
            Some(n) => n,
            None if mode == crate::logfile::Mode::Create => { d.put(name, Some("")); d.path(name)? }
            None => return None,
        };
        Some(Box::new(DirectFile { d: self.0.clone(), node }))
    }
}

#[test]
fn log_save_config_is_visible_in_the_store_at_once() {
    let (mut s, d) = boot();
    d.borrow_mut().put("etc", None);
    d.borrow_mut().put("etc/nova.ini", Some("startup=gui\n"));
    s.rescan();
    let store = leak(s);
    let log = crate::klog::Klog::new();
    log.set_level(crate::klog::Target::Fac(crate::klog::Fac::Disk), Some(crate::klog::Level::Debug));
    let file = crate::logfile::Logfile::new();
    let env = crate::logcmd::LogEnv { log: &log, file: &file, vol: &Direct(d.clone()) };
    let mut io = crate::io::testing::TestIo::default();
    crate::logcmd::run_with_store(&env, &mut io, "save-config", store);
    assert!(d.borrow().text("etc/nova.ini").unwrap().contains("log.disk=debug"), "{}", io.out);
    store.with(|s| {
        let seen = text(s, "etc/nova.ini");
        assert!(seen.contains("log.disk=debug") && seen.contains("startup=gui"), "stale: {}", seen);
    });
}

#[test]
fn log_save_config_on_a_full_disk_keeps_the_old_settings() {
    let (_, d) = boot();
    d.borrow_mut().put("etc", None);
    d.borrow_mut().put("etc/nova.ini", Some("startup=gui\n"));
    d.borrow_mut().full = true;
    let log = Box::new(crate::klog::Klog::new());
    assert!(!crate::logfile::Logfile::new().save_config(&log, &Direct(d.clone())));
    assert_eq!(d.borrow().text("etc/nova.ini").as_deref(), Some("startup=gui\n"));
    assert!(!d.borrow().exists("etc/nova.ini.nova~"));
}
