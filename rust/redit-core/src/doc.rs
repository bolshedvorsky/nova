//! The text and its undo history. Every change is logged as an insertion or deletion with the text involved, so undo and
//! redo just replay the log backwards or forwards. Typed characters and runs of Delete/Backspace merge into one entry.
//! (Port of the history part of apps/edit/edit.c, same limits.)
use alloc::vec::Vec;

/// Largest text the editor handles (the same limit the old in-kernel store had).
pub const FILESZ: usize = 256 * 1024;
const MAXOPS: usize = 4096;
const POOLSZ: usize = 192 * 1024;
/// Longest run of typed characters or deletions that merges into one undo step.
const MERGE_MAX: usize = 64;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind { Inserted, Deleted }

/// One logged change: `len` bytes of text at `pos`, kept in the pool at `off`; `cb`/`ca` are the cursor before / after.
#[derive(Clone, Copy)]
struct Op { pos: usize, len: usize, kind: Kind, cb: usize, ca: usize, off: usize }

pub struct Doc {
    /// the text
    pub b: Vec<u8>,
    ops: Vec<Op>,
    /// the text of all logged operations, back to back
    pool: Vec<u8>,
    /// operations applied (`ops[opn..]` is the redo tail)
    opn: usize,
    /// `opn` when the file was last saved; -1 = can never be "unmodified" again (history was dropped)
    saved_opn: isize,
}

impl Doc {
    pub fn new(text: Vec<u8>) -> Doc { Doc { b: text, ops: Vec::new(), pool: Vec::new(), opn: 0, saved_opn: 0 } }

    pub fn len(&self) -> usize { self.b.len() }
    pub fn is_empty(&self) -> bool { self.b.is_empty() }
    pub fn modified(&self) -> bool { self.opn as isize != self.saved_opn }
    pub fn mark_saved(&mut self) { self.saved_opn = self.opn as isize; }

    fn forget_history(&mut self) { self.ops.clear(); self.pool.clear(); self.opn = 0; self.saved_opn = -1; }

    fn hist_add(&mut self, kind: Kind, pos: usize, t: &[u8], cb: usize, ca: usize, merge: bool) {
        let n = t.len();
        if self.opn < self.ops.len() {                                   // a new edit drops the redo tail
            self.ops.truncate(self.opn);
            let used = self.ops.last().map_or(0, |o| o.off + o.len);
            self.pool.truncate(used);
        }
        if merge && self.opn > 0 && self.try_merge(kind, pos, t, ca) { return; }
        if n > POOLSZ { self.forget_history(); return; }                 // too big to remember
        if self.ops.len() >= MAXOPS || self.pool.len() + n > POOLSZ { self.forget_history(); }   // history full: start over
        self.ops.push(Op { pos, len: n, kind, cb, ca, off: self.pool.len() });
        self.pool.extend_from_slice(t);
        self.opn = self.ops.len();
    }

    /// Append to the last entry when this change continues it (typing ahead, Delete, Backspace).
    fn try_merge(&mut self, kind: Kind, pos: usize, t: &[u8], ca: usize) -> bool {
        let n = t.len();
        let room = self.pool.len() + n <= POOLSZ;
        let Some(o) = self.ops.last_mut() else { return false };
        if kind == Kind::Inserted && o.kind == Kind::Inserted && o.pos + o.len == pos && o.len + n <= MERGE_MAX && room {
            self.pool.extend_from_slice(t);
            o.len += n; o.ca = ca;
            return true;
        }
        if kind == Kind::Deleted && o.kind == Kind::Deleted && o.len + n <= MERGE_MAX && room {
            if o.pos == pos {                                            // Delete key: the next char goes after
                self.pool.extend_from_slice(t);
                o.len += n; o.ca = ca;
                return true;
            }
            if pos + n == o.pos {                                        // Backspace: the previous char goes in front
                self.pool.splice(o.off..o.off, t.iter().copied());
                o.pos = pos; o.len += n; o.ca = ca;
                return true;
            }
        }
        false
    }

    fn raw_ins(&mut self, pos: usize, t: &[u8]) { self.b.splice(pos..pos, t.iter().copied()); }
    fn raw_del(&mut self, pos: usize, n: usize) { self.b.drain(pos..pos + n); }

    /// Insert `t` at `pos` (cursor before: `cb`). False when the text would exceed the file size limit.
    pub fn ins(&mut self, pos: usize, t: &[u8], cb: usize, merge: bool) -> bool {
        if self.b.len() + t.len() > FILESZ { return false; }
        self.raw_ins(pos, t);
        self.hist_add(Kind::Inserted, pos, t, cb, pos + t.len(), merge);
        true
    }

    /// Delete `n` bytes at `pos`; the deleted text is logged before it disappears.
    pub fn del(&mut self, pos: usize, n: usize, cb: usize, ca: usize, merge: bool) {
        let t = self.b[pos..pos + n].to_vec();
        self.hist_add(Kind::Deleted, pos, &t, cb, ca, merge);
        self.raw_del(pos, n);
    }

    /// Undo the last operation; returns the cursor position to go to, None when there is nothing to undo.
    pub fn undo(&mut self) -> Option<usize> {
        if self.opn == 0 { return None; }
        self.opn -= 1;
        let o = self.ops[self.opn];
        match o.kind {
            Kind::Inserted => self.raw_del(o.pos, o.len),
            Kind::Deleted => { let t = self.pool[o.off..o.off + o.len].to_vec(); self.raw_ins(o.pos, &t); }
        }
        Some(o.cb)
    }

    pub fn redo(&mut self) -> Option<usize> {
        if self.opn >= self.ops.len() { return None; }
        let o = self.ops[self.opn];
        self.opn += 1;
        match o.kind {
            Kind::Inserted => { let t = self.pool[o.off..o.off + o.len].to_vec(); self.raw_ins(o.pos, &t); }
            Kind::Deleted => self.raw_del(o.pos, o.len),
        }
        Some(o.ca)
    }
}
