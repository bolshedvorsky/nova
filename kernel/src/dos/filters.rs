//! The one filter built into the shell: `more` (it needs the keyboard). The others are programs (apps/coreutils).
use super::files::{get_input, put_data};
use crate::cmd::{self, Command, Cx};

pub fn register() {
    cmd::register_all("dos", &[
        Command { name: "more", group: Some("Filters"), usage: "more [file]", help: "show text a page at a time", run: c_more },
    ]);
}

// ---------------------------------------------------------------- more
fn c_more(cx: &mut Cx, args: &str) {
    let Some(d) = get_input(cx, args) else { return };
    if cx.io.capturing() { put_data(cx, &d); return; }
    let page = cx.io.size().1.saturating_sub(2).max(1);
    let (mut n, mut start) = (0usize, 0usize);
    for (i, &c) in d.iter().enumerate() {
        if c != b'\n' { continue; }
        n += 1;
        if n < page || i + 1 >= d.len() { continue; }
        put_data(cx, &d[start..=i]); start = i + 1;
        cx.io.write_str("-- More -- (space/enter: continue, q: quit)");
        let k = cx.io.read_key();
        cx.io.write_str("\r                                          \r");
        if k.ch == b'q' as u16 || k.ch == b'Q' as u16 || k.scan == 0x17 { return; }
        n = if k.ch == 13 { page - 1 } else { 0 };
    }
    put_data(cx, &d[start..]);
    if d.last().is_some_and(|&c| c != b'\n') { cx.io.write_str("\n"); }
}
