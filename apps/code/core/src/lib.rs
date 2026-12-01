//! code: Nova's code editor, a small VS Code for the Rust subset that `nrc` compiles.
//!
//! A desktop client (`nova_clients::Client`) that draws pixels with `nova_gui::ui`'s standard widgets: toolbar (Run, Build,
//! Save, Find, Output), a tab, line numbers, syntax colours, a scroll bar, an output panel and a status bar. Mouse: click
//! to place the cursor, click a toolbar button, drag the scroll bar, click an error line in the panel. Keys:
//!
//!   F5 / Ctrl-R  save, build with `nrc`, run, show the output     F6 / Ctrl-B  build only     F7 panel size    F8 last error
//!   F2 / Ctrl-S  save   F4 / Ctrl-F  find   F3 / Ctrl-N  next   Ctrl-G  go to line   Ctrl-K cut line   Ctrl-U paste
//!   Ctrl-D duplicate line   Ctrl-T toggle // comment   Ctrl-Z / Ctrl-Y undo / redo   F1 help   Ctrl-Q quit
//!   Selection: drag, double-click a word, Ctrl-A all, Ctrl-L line; Ctrl-C / Ctrl-X / Ctrl-V copy, cut, paste; the wheel scrolls
//!
//! Generic over the GUI service, the file system (`nova_fs::Fs`) and the command runner ([`Runner`], which the program
//! backs with the shell's `run_command`), so the host tests drive it all with the fake GUI, a temp directory and a canned
//! compiler. The text buffer and its undo history are `edit-core`'s.
#![cfg_attr(not(test), no_std)]
extern crate alloc;

pub mod app;
pub mod syntax;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

pub use app::CodeApp;

/// Runs a shell command line to the end and returns its exit status and console output.
pub trait Runner {
    fn exec(&mut self, line: &str) -> (i32, Vec<u8>);
}

/// What a new untitled buffer starts with: a program nrc accepts (it wants `main(argc, argv)` and has only `putchar`).
pub const TEMPLATE: &str = "#![no_main]\n\nextern \"C\" {\n    fn putchar(c: i32) -> i32;\n}\n\n#[no_mangle]\npub unsafe extern \"C\" fn main(argc: i32, argv: *mut *mut u8) -> i32 {\n    let s = b\"Hello from Nova!\\n\\0\";\n    let mut i = 0;\n    while s[i] != 0 {\n        putchar(s[i] as i32);\n        i += 1;\n    }\n    0\n}\n";

/// `foo.rs` builds to `foo.efi` next to it; any other name gets `.efi` appended.
pub fn exe_name(src: &str) -> String {
    let b = src.as_bytes();
    if b.len() > 3 && src[b.len() - 3..].eq_ignore_ascii_case(".rs") { format!("{}.efi", &src[..b.len() - 3]) } else { format!("{}.efi", src) }
}

/// "(line 12, foo.rs)" in nrc's error text: the line number, when the file is `name` (or no file is named).
/// An error that names no file (nrc's own runtime) only counts when the line exists in this file (`max_line`).
pub fn error_line(text: &str, name: &str, max_line: usize) -> Option<usize> {
    let i = text.find("(line ")? + 6;
    let rest = &text[i..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    let n: usize = digits.parse().ok()?;
    let after = rest[digits.len()..].trim_start_matches([',', ' ']);
    let file = after.split(')').next().unwrap_or("");
    let base = |p: &str| p.rsplit(['/', '\\']).next().unwrap_or(p).to_ascii_lowercase();
    if (file.is_empty() && n <= max_line) || (!file.is_empty() && base(file) == base(name)) { Some(n) } else { None }
}
