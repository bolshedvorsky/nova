//! `MemFs`: a small in-memory `nova_fs::Fs` (case-insensitive, case-preserving, directories, renames, files with a
//! *virtual* size). It exists for the host tests of the shell (`tests/dos.rs` runs the C kernel's golden script on it) and
//! as a scratch volume; the kernel itself never uses it. It is a cheap handle (`Clone` shares the volume), so a test can
//! keep one copy for the fake program runner and give another to the shell.
use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;
use nova_fs::{path, DirEntry, Fd, Fs, FsError, OpenMode, Result, Stat, Time, ATTR_ARCHIVE, ATTR_DIRECTORY};

struct Node { name: String, dir: bool, data: Vec<u8>, /// size reported instead of `data.len()` (reads give zeros): a "big" file without the memory
              vsize: Option<u64> }
struct Open { key: String, pos: usize }
#[derive(Default)]
struct Inner { nodes: BTreeMap<String, Node>, fds: Vec<Option<Open>>, cwd: String, rescans: usize }

#[derive(Clone, Default)]
pub struct MemFs(Rc<RefCell<Inner>>);

fn key(abs: &str) -> String { path::resolve("/", abs).to_ascii_lowercase() }

impl MemFs {
    pub fn new() -> MemFs { let m = MemFs::default(); m.0.borrow_mut().cwd = String::from("/"); m }
    /// Create or replace a file (the parent directory must exist; panics otherwise: this is test setup).
    pub fn put(&self, abs: &str, data: &[u8]) {
        let abs = path::resolve("/", abs);
        let mut i = self.0.borrow_mut();
        assert!(abs == "/" || path::parent_of(&abs) == "/" || i.nodes.get(&key(&path::parent_of(&abs))).is_some_and(|n| n.dir), "no parent for {abs}");
        i.nodes.insert(key(&abs), Node { name: abs, dir: false, data: data.to_vec(), vsize: None });
    }
    /// A file that reports `size` bytes without holding them.
    pub fn put_virtual(&self, abs: &str, size: u64) {
        self.put(abs, b"");
        if let Some(n) = self.0.borrow_mut().nodes.get_mut(&key(abs)) { n.vsize = Some(size); }
    }
    pub fn mkdir(&self, abs: &str) { let abs = path::resolve("/", abs); self.0.borrow_mut().nodes.insert(key(&abs), Node { name: abs, dir: true, data: Vec::new(), vsize: None }); }
    pub fn get(&self, abs: &str) -> Option<Vec<u8>> { self.0.borrow().nodes.get(&key(abs)).filter(|n| !n.dir).map(|n| n.data.clone()) }
    pub fn text(&self, abs: &str) -> Option<String> { self.get(abs).map(|d| String::from_utf8_lossy(&d).into_owned()) }
    pub fn exists(&self, abs: &str) -> bool { abs == "/" || self.0.borrow().nodes.contains_key(&key(abs)) }
    /// Stored (case-preserved) paths of everything, sorted.
    pub fn all_paths(&self) -> Vec<String> { self.0.borrow().nodes.values().map(|n| n.name.clone()).collect() }
    /// What relative paths resolve against (a program's current directory).
    pub fn set_cwd(&self, abs: &str) { self.0.borrow_mut().cwd = path::resolve("/", abs); }
    pub fn rescans(&self) -> usize { self.0.borrow().rescans }
}

impl Inner {
    fn dir_ok(&self, abs: &str) -> bool { abs == "/" || self.nodes.get(&key(abs)).is_some_and(|n| n.dir) }
    fn size_of(n: &Node) -> u64 { n.vsize.unwrap_or(n.data.len() as u64) }
}

impl Fs for MemFs {
    fn cwd(&self) -> String { self.0.borrow().cwd.clone() }
    fn stat(&mut self, p: &str) -> Result<Stat> {
        let i = self.0.borrow();
        let abs = path::resolve(&i.cwd, p);
        if abs == "/" { return Ok(Stat { is_dir: true, size: 0, modified: Time::default() }); }
        let n = i.nodes.get(&key(&abs)).ok_or(FsError::NotFound)?;
        Ok(Stat { is_dir: n.dir, size: Inner::size_of(n), modified: Time::default() })
    }
    fn list(&mut self, p: &str, max: usize) -> Result<Vec<DirEntry>> {
        let i = self.0.borrow();
        let abs = path::resolve(&i.cwd, p);
        if !i.dir_ok(&abs) { return Err(if i.nodes.contains_key(&key(&abs)) { FsError::NotDir } else { FsError::NotFound }); }
        let mut out = Vec::new();
        for n in i.nodes.values() {
            if n.name != "/" && key(&path::parent_of(&n.name)) == key(&abs) && out.len() < max {
                out.push(DirEntry { name: path::base_of(&n.name).into(), is_dir: n.dir, size: Inner::size_of(n), attr: if n.dir { ATTR_DIRECTORY } else { ATTR_ARCHIVE }, modified: Time::default() });
            }
        }
        Ok(out)
    }
    fn open(&mut self, p: &str, mode: OpenMode) -> Result<Fd> {
        let mut i = self.0.borrow_mut();
        let abs = path::resolve(&i.cwd, p);
        let k = key(&abs);
        let exists = i.nodes.get(&k).map(|n| n.dir);
        match (exists, mode) {
            (Some(true), _) => return Err(FsError::IsDir),
            (Some(false), OpenMode::CreateNew) => return Err(FsError::Exists),
            (Some(false), OpenMode::Truncate) => { let n = i.nodes.get_mut(&k).unwrap(); n.data.clear(); n.vsize = None; }
            (Some(false), _) => {}
            (None, OpenMode::Read | OpenMode::Write) => return Err(FsError::NotFound),
            (None, _) => {
                if !i.dir_ok(&path::parent_of(&abs)) { return Err(FsError::NotFound); }
                i.nodes.insert(k.clone(), Node { name: abs, dir: false, data: Vec::new(), vsize: None });
            }
        }
        i.fds.push(Some(Open { key: k, pos: 0 }));
        Ok(i.fds.len() - 1)
    }
    fn read(&mut self, fd: Fd, buf: &mut [u8]) -> Result<usize> {
        let mut i = self.0.borrow_mut();
        let (k, pos) = { let o = i.fds.get(fd).and_then(|o| o.as_ref()).ok_or(FsError::Invalid)?; (o.key.clone(), o.pos) };
        let n = i.nodes.get(&k).ok_or(FsError::NotFound)?;
        let total = Inner::size_of(n) as usize;
        let take = total.saturating_sub(pos).min(buf.len());
        for (j, b) in buf[..take].iter_mut().enumerate() { *b = n.data.get(pos + j).copied().unwrap_or(0); }
        i.fds[fd].as_mut().unwrap().pos += take;
        Ok(take)
    }
    fn write(&mut self, fd: Fd, data: &[u8]) -> Result<usize> {
        let mut i = self.0.borrow_mut();
        let (k, pos) = { let o = i.fds.get(fd).and_then(|o| o.as_ref()).ok_or(FsError::Invalid)?; (o.key.clone(), o.pos) };
        let n = i.nodes.get_mut(&k).ok_or(FsError::NotFound)?;
        if n.data.len() < pos + data.len() { n.data.resize(pos + data.len(), 0); }
        n.data[pos..pos + data.len()].copy_from_slice(data);
        i.fds[fd].as_mut().unwrap().pos += data.len();
        Ok(data.len())
    }
    fn set_len(&mut self, fd: Fd, len: u64) -> Result<()> {
        let mut i = self.0.borrow_mut();
        let k = i.fds.get(fd).and_then(|o| o.as_ref()).ok_or(FsError::Invalid)?.key.clone();
        i.nodes.get_mut(&k).ok_or(FsError::NotFound)?.data.resize(len as usize, 0);
        Ok(())
    }
    fn close(&mut self, fd: Fd) -> Result<()> {
        let mut i = self.0.borrow_mut();
        match i.fds.get_mut(fd) { Some(o @ Some(_)) => { *o = None; Ok(()) } _ => Err(FsError::Invalid) }
    }
    fn remove_file(&mut self, p: &str) -> Result<()> {
        let mut i = self.0.borrow_mut();
        let k = key(&path::resolve(&i.cwd, p));
        match i.nodes.get(&k) { None => Err(FsError::NotFound), Some(n) if n.dir => Err(FsError::IsDir), Some(_) => { i.nodes.remove(&k); Ok(()) } }
    }
    fn remove_dir(&mut self, p: &str) -> Result<()> {
        let mut i = self.0.borrow_mut();
        let abs = path::resolve(&i.cwd, p);
        let k = key(&abs);
        match i.nodes.get(&k) { None => return Err(FsError::NotFound), Some(n) if !n.dir => return Err(FsError::NotDir), _ => {} }
        if i.nodes.values().any(|n| key(&path::parent_of(&n.name)) == k && n.name != abs) { return Err(FsError::NotEmpty); }
        i.nodes.remove(&k);
        Ok(())
    }
    fn create_dir(&mut self, p: &str) -> Result<()> {
        let mut i = self.0.borrow_mut();
        let abs = path::resolve(&i.cwd, p);
        if abs == "/" || i.nodes.contains_key(&key(&abs)) { return Err(FsError::Exists); }
        if !i.dir_ok(&path::parent_of(&abs)) { return Err(FsError::NotFound); }
        i.nodes.insert(key(&abs), Node { name: abs, dir: true, data: Vec::new(), vsize: None });
        Ok(())
    }
    fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        let mut i = self.0.borrow_mut();
        let (a, b) = (path::resolve(&i.cwd, from), path::resolve(&i.cwd, to));
        let (ka, kb) = (key(&a), key(&b));
        if !i.nodes.contains_key(&ka) { return Err(FsError::NotFound); }
        if ka != kb && i.nodes.contains_key(&kb) { return Err(FsError::Exists); }
        if !i.dir_ok(&path::parent_of(&b)) { return Err(FsError::NotFound); }
        if path::is_inside(&b, &a) && ka != kb { return Err(FsError::Invalid); }
        // move the node and everything below it, re-keying the stored names
        let moved: Vec<String> = i.nodes.keys().filter(|k| **k == ka || k.starts_with(&alloc::format!("{}/", ka))).cloned().collect();
        for k in moved {
            let mut n = i.nodes.remove(&k).unwrap();
            let rest = String::from(&n.name[a.len()..]);
            n.name = alloc::format!("{}{}", b, rest);
            i.nodes.insert(key(&n.name), n);
        }
        Ok(())
    }
    fn rescan(&mut self) { self.0.borrow_mut().rescans += 1; }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nova_fs::{read_file, write_file};

    #[test]
    fn files_dirs_case_and_rename() {
        let mut fs = MemFs::new();
        fs.create_dir("/Src").unwrap();
        write_file(&mut fs, "/src/A.txt", b"hello").unwrap();
        assert_eq!(read_file(&mut fs, "/SRC/a.TXT", 100).unwrap(), b"hello");
        assert_eq!(fs.list("/", 10).unwrap()[0].name, "Src");
        assert_eq!(fs.create_dir("/SRC"), Err(FsError::Exists));
        assert_eq!(fs.remove_dir("/src"), Err(FsError::NotEmpty));
        fs.rename("/src", "/dst").unwrap();                       // children follow
        assert_eq!(fs.text("/dst/a.txt").as_deref(), Some("hello"));
        fs.rename("/dst/a.txt", "/dst/A.TXT").unwrap();           // case-only change
        assert_eq!(fs.all_paths(), ["/dst", "/dst/A.TXT"]);
        fs.put_virtual("/big", 5_000_000);
        assert_eq!(fs.stat("/big").unwrap().size, 5_000_000);
        assert_eq!(read_file(&mut fs, "/big", 10).unwrap(), [0u8; 10]);
        fs.remove_file("/dst/A.TXT").unwrap();
        fs.remove_dir("/dst").unwrap();
        assert_eq!(fs.stat("/dst"), Err(FsError::NotFound));
    }
}
