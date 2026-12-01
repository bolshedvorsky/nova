//! The token script language of tests/host_gui.c (tests/cases/gui_*.in), so the Rust clients replay the C scenarios.
#![allow(dead_code)]

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    /// pointer position and the button mask now
    Mouse(i32, i32, i32),
    Key(u16, u16),
    Wait(i32),
    Time(i32, i32, i32),
    Png(String),
    State,
    Text,
}

const KEYS: [(&str, u16, u16); 23] = [
    ("<up>", 1, 0), ("<down>", 2, 0), ("<right>", 3, 0), ("<left>", 4, 0), ("<home>", 5, 0), ("<end>", 6, 0), ("<del>", 8, 0),
    ("<pgup>", 9, 0), ("<pgdn>", 10, 0), ("<f1>", 11, 0), ("<f2>", 12, 0), ("<f3>", 13, 0), ("<f4>", 14, 0), ("<f5>", 15, 0),
    ("<f6>", 16, 0), ("<f7>", 17, 0), ("<f8>", 18, 0), ("<f9>", 19, 0), ("<f10>", 20, 0), ("<esc>", 0x17, 0),
    ("<enter>", 0, 13), ("<bs>", 0, 8), ("<tab>", 0, 9),
];

fn nums(s: &str) -> Vec<i32> { s.split(|c: char| !(c.is_ascii_digit() || c == '-')).filter(|p| !p.is_empty()).map(|p| p.parse().unwrap()).collect() }

pub fn parse(src: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let (mut cx, mut cy, mut cb) = (320, 200, 0);
    fn mouse(out: &mut Vec<Tok>, x: i32, y: i32, b: i32, cx: &mut i32, cy: &mut i32, cb: &mut i32) { *cx = x; *cy = y; *cb = b; out.push(Tok::Mouse(x, y, b)); }
    let b = src.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'#' && (i == 0 || b[i - 1] == b'\n') { while i < b.len() && b[i] != b'\n' { i += 1; } continue; }
        if b[i] == b'\n' || b[i] == b'\r' { i += 1; continue; }
        let rest = &src[i..];
        if rest.starts_with('<') {
            if let Some(end) = rest.find('>') {
                let tag = &rest[..=end];
                let inner = &tag[1..tag.len() - 1];
                let (name, arg) = inner.split_once(' ').unwrap_or((inner, ""));
                let n = nums(arg);
                let handled = match name {
                    "mv" => { mouse(&mut out, n[0], n[1], cb, &mut cx, &mut cy, &mut cb); true }
                    "lb" => { let (px, py) = (cx, cy); mouse(&mut out, px, py, 1, &mut cx, &mut cy, &mut cb); true }
                    "lu" => { let (px, py) = (cx, cy); mouse(&mut out, px, py, 0, &mut cx, &mut cy, &mut cb); true }
                    "click" => { for bt in [0, 1, 0] { mouse(&mut out, n[0], n[1], bt, &mut cx, &mut cy, &mut cb); } true }
                    "rclick" => { for bt in [0, 2, 0] { mouse(&mut out, n[0], n[1], bt, &mut cx, &mut cy, &mut cb); } true }
                    "dbl" => {
                        for bt in [0, 1, 0] { mouse(&mut out, n[0], n[1], bt, &mut cx, &mut cy, &mut cb); }
                        out.push(Tok::Wait(100));
                        for bt in [0, 1, 0] { mouse(&mut out, n[0], n[1], bt, &mut cx, &mut cy, &mut cb); }
                        true
                    }
                    "drag" => {
                        let (x1, y1, x2, y2) = (n[0], n[1], n[2], n[3]);
                        mouse(&mut out, x1, y1, 0, &mut cx, &mut cy, &mut cb); mouse(&mut out, x1, y1, 1, &mut cx, &mut cy, &mut cb);
                        for k in 1..=4 { mouse(&mut out, x1 + (x2 - x1) * k / 4, y1 + (y2 - y1) * k / 4, 1, &mut cx, &mut cy, &mut cb); }
                        mouse(&mut out, x2, y2, 0, &mut cx, &mut cy, &mut cb);
                        true
                    }
                    "wait" => { out.push(Tok::Wait(n[0])); true }
                    "time" => { let t: Vec<i32> = arg.split(':').map(|p| p.parse().unwrap()).collect(); out.push(Tok::Time(t[0], t[1], t[2])); true }
                    "png" => { out.push(Tok::Png(arg.to_string())); true }
                    "state" => { out.push(Tok::State); true }
                    "text" => { out.push(Tok::Text); true }
                    _ => false,
                };
                if handled { i += tag.len(); continue; }
                if let Some((t, sc, ch)) = KEYS.iter().find(|(t, _, _)| rest.starts_with(t)) { out.push(Tok::Key(*sc, *ch)); i += t.len(); continue; }
            }
        }
        let c = rest.chars().next().unwrap();
        out.push(Tok::Key(0, c as u16));
        i += c.len_utf8();
    }
    out
}

/// The "state" blocks of a golden file with the time stamp removed: each block = the `state:` line and its indented lines.
pub fn state_blocks(expected: &str) -> Vec<Vec<String>> {
    let mut blocks: Vec<Vec<String>> = Vec::new();
    for l in expected.lines() {
        if let Some(rest) = l.strip_prefix("state: t=") {
            let after = rest.split_once(' ').map(|p| p.1).unwrap_or("");
            blocks.push(vec![format!("state: {}", after)]);
        } else if l.starts_with("  ") {
            if let Some(b) = blocks.last_mut() { b.push(l.to_string()); }
        } else if !l.starts_with('|') { /* other markers end nothing: indented lines only follow a state line */ }
    }
    blocks
}

/// The `|text` grid lines of a golden file, in order.
pub fn text_lines(expected: &str) -> Vec<String> { expected.lines().filter(|l| l.starts_with('|')).map(|l| l.to_string()).collect() }
