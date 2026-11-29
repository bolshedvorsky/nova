//! Command line splitting, the rule every Nova program shares: words are separated by spaces, double quotes group (and are
//! removed), `""` is an empty argument. No escapes. (Used by `nova-rt` for argv and by the conformance test.)
use alloc::string::String;
use alloc::vec::Vec;

pub fn parse_args(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let (mut cur, mut inq, mut any) = (String::new(), false, false);
    for c in text.chars() {
        match c {
            '"' => { inq = !inq; any = true; }
            ' ' if !inq => { if any { out.push(core::mem::take(&mut cur)); any = false; } }
            _ => { cur.push(c); any = true; }
        }
    }
    if any { out.push(cur); }
    out
}

/// The inverse for building a command line: quote a word when it needs it.
pub fn quote_arg(a: &str) -> String {
    if a.is_empty() || a.contains(' ') { let mut s = String::from("\""); s.push_str(a); s.push('"'); s } else { String::from(a) }
}
