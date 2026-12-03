//! The regular expressions of `grep`: `.` `*` `^` `$` `[a-z]` `[^...]` and `\` to take a character literally.
use alloc::vec::Vec;

enum Atom { Any, One(u8), Set(Vec<(u8, u8)>, bool) }
pub struct Pattern { atoms: Vec<(Atom, bool)>, start: bool, end: bool, fold: bool }

impl Pattern {
    /// `literal`: no character is special. `fold`: ignore case.
    pub fn new(text: &str, literal: bool, fold: bool) -> Pattern {
        let mut b: &[u8] = text.as_bytes();
        let mut p = Pattern { atoms: Vec::new(), start: false, end: false, fold };
        let low = |c: u8| if fold { c.to_ascii_lowercase() } else { c };
        if literal { p.atoms = b.iter().map(|&c| (Atom::One(low(c)), false)).collect(); return p; }
        if let Some(r) = b.strip_prefix(b"^") { p.start = true; b = r; }
        let mut i = 0;
        while i < b.len() {
            let c = b[i];
            let atom = match c {
                b'$' if i + 1 == b.len() => { p.end = true; break; }
                b'.' => Atom::Any,
                b'\\' if i + 1 < b.len() => { i += 1; Atom::One(low(b[i])) }
                b'[' if b[i + 1..].iter().skip(1).any(|&c| c == b']') => {
                    let mut j = i + 1;
                    let not = b[j] == b'^';
                    if not { j += 1; }
                    let mut set = Vec::new();
                    let first = j;
                    while j < b.len() && (b[j] != b']' || j == first) {
                        if j + 2 < b.len() && b[j + 1] == b'-' && b[j + 2] != b']' { set.push((low(b[j]), low(b[j + 2]))); j += 3; }
                        else { set.push((low(b[j]), low(b[j]))); j += 1; }
                    }
                    i = j;
                    Atom::Set(set, not)
                }
                _ => Atom::One(low(c)),
            };
            i += 1;
            let star = b.get(i) == Some(&b'*');
            if star { i += 1; }
            p.atoms.push((atom, star));
        }
        p
    }

    fn one(&self, a: &Atom, c: u8) -> bool {
        let c = if self.fold { c.to_ascii_lowercase() } else { c };
        match a { Atom::Any => true, Atom::One(x) => *x == c, Atom::Set(s, not) => s.iter().any(|&(l, h)| l <= c && c <= h) != *not }
    }

    pub fn matches(&self, line: &[u8]) -> bool {
        // the set of pattern positions reachable after each character: linear, no backtracking blow-up
        let n = self.atoms.len();
        let mut now = alloc::vec![false; n + 1];
        let close = |s: &mut Vec<bool>| for i in 0..n { if s[i] && self.atoms[i].1 { s[i + 1] = true; } };
        now[0] = true;
        close(&mut now);
        for &c in line {
            if now[n] && !self.end { return true; }
            let mut next = alloc::vec![false; n + 1];
            for i in 0..n {
                if now[i] && self.one(&self.atoms[i].0, c) { next[if self.atoms[i].1 { i } else { i + 1 }] = true; }
            }
            if !self.start { next[0] = true; }
            close(&mut next);
            now = next;
        }
        now[n]
    }
}
