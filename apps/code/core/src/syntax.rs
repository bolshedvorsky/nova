//! Rust syntax colouring, one line at a time. The only state carried from line to line is "inside a block comment" (they
//! nest) or "inside a string"; everything else is decided within the line, so a screenful can be coloured by scanning
//! from the top of the file once for the state and then colouring just the visible lines.

pub const TEXT: u8 = 0;
pub const KEYWORD: u8 = 1;
pub const TYPE: u8 = 2;
pub const STRING: u8 = 3;
pub const NUMBER: u8 = 4;
pub const COMMENT: u8 = 5;
pub const FUNC: u8 = 6;
pub const MACRO: u8 = 7;
pub const ATTR: u8 = 8;

/// What a line starts inside of.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum State { #[default] Normal, Block(u8), Str }

const KEYWORDS: [&str; 38] = [
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop",
    "match", "mod", "move", "mut", "pub", "ref", "return", "self", "static", "struct", "super", "trait", "true", "type", "unsafe",
    "use", "where", "while", "dyn", "async", "await", "union",
];
const PRIMS: [&str; 17] = ["i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize", "bool", "char", "str", "f32", "f64"];

fn is_ident(c: u8) -> bool { c.is_ascii_alphanumeric() || c == b'_' }

/// Colour class of every byte of `line` into `out` (same length); `st` is the state at the start and is updated for the next line.
pub fn scan(line: &[u8], st: &mut State, out: &mut [u8]) {
    let n = line.len();
    let mut i = 0;
    for o in out.iter_mut() { *o = TEXT; }
    while i < n {
        match *st {
            State::Block(d) => {
                let mut d = d;
                while i < n {
                    if line[i] == b'/' && line.get(i + 1) == Some(&b'*') { d = d.saturating_add(1); out[i] = COMMENT; out[i + 1] = COMMENT; i += 2; }
                    else if line[i] == b'*' && line.get(i + 1) == Some(&b'/') {
                        out[i] = COMMENT; out[i + 1] = COMMENT; i += 2; d -= 1;
                        if d == 0 { break; }
                    } else { out[i] = COMMENT; i += 1; }
                }
                *st = if d == 0 { State::Normal } else { State::Block(d) };
            }
            State::Str => {
                while i < n {
                    out[i] = STRING;
                    if line[i] == b'\\' && i + 1 < n { out[i + 1] = STRING; i += 2; continue; }
                    i += 1;
                    if line[i - 1] == b'"' { *st = State::Normal; break; }
                }
            }
            State::Normal => {
                let c = line[i];
                if c == b'/' && line.get(i + 1) == Some(&b'/') { for o in &mut out[i..] { *o = COMMENT; } return; }
                if c == b'/' && line.get(i + 1) == Some(&b'*') { *st = State::Block(1); out[i] = COMMENT; out[i + 1] = COMMENT; i += 2; continue; }
                if c == b'"' { *st = State::Str; out[i] = STRING; i += 1; continue; }
                if c == b'\'' {                                         // a character literal, or a lifetime
                    let end = if line.get(i + 1) == Some(&b'\\') { line[i + 2..].iter().position(|&x| x == b'\'').map(|p| i + 2 + p) }
                              else if line.get(i + 2) == Some(&b'\'') { Some(i + 2) } else { None };
                    if let Some(e) = end { for o in &mut out[i..=e] { *o = STRING; } i = e + 1; } else { i += 1; }
                    continue;
                }
                if c == b'#' && matches!(line.get(i + 1), Some(b'[') | Some(b'!')) {
                    let e = line[i..].iter().position(|&x| x == b']').map_or(n, |p| i + p + 1);
                    for o in &mut out[i..e] { *o = ATTR; }
                    i = e;
                    continue;
                }
                if c.is_ascii_digit() {
                    let s = i;
                    while i < n && (is_ident(line[i]) || (line[i] == b'.' && line.get(i + 1).is_some_and(|d| d.is_ascii_digit()))) { i += 1; }
                    for o in &mut out[s..i] { *o = NUMBER; }
                    continue;
                }
                if is_ident(c) {
                    let s = i;
                    while i < n && is_ident(line[i]) { i += 1; }
                    let w = &line[s..i];
                    if w == b"b" && matches!(line.get(i), Some(b'"') | Some(b'\'')) { out[s] = STRING; continue; }   // b"..." / b'x'
                    let word = core::str::from_utf8(w).unwrap_or("");
                    let mut j = i;
                    while j < n && line[j] == b' ' { j += 1; }
                    let class = if KEYWORDS.contains(&word) { KEYWORD }
                        else if PRIMS.contains(&word) || w[0].is_ascii_uppercase() { TYPE }
                        else if line.get(i) == Some(&b'!') && line.get(i + 1) != Some(&b'=') { MACRO }
                        else if line.get(j) == Some(&b'(') { FUNC }
                        else { TEXT };
                    for o in &mut out[s..i] { *o = class; }
                    continue;
                }
                i += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn classes(s: &str, st: &mut State) -> Vec<u8> { let mut o = vec![0; s.len()]; scan(s.as_bytes(), st, &mut o); o }

    #[test]
    fn keywords_types_numbers_strings() {
        let mut st = State::Normal;
        let c = classes("let x: u32 = 42; // hi", &mut st);
        assert_eq!(&c[0..3], &[KEYWORD; 3]);
        assert_eq!(c[4], TEXT);
        assert_eq!(&c[7..10], &[TYPE; 3]);
        assert_eq!(&c[13..15], &[NUMBER; 2]);
        assert!(c[17..].iter().all(|&x| x == COMMENT));
    }

    #[test]
    fn calls_macros_attributes_chars() {
        let mut st = State::Normal;
        let c = classes("#[test] foo(1); println!(\"a\\\"b\"); 'x' 'a", &mut st);
        assert_eq!(c[0], ATTR);
        assert_eq!(c[6], ATTR);
        assert_eq!(c[8], FUNC);
        assert_eq!(c[16], MACRO);
        assert_eq!(c[25], STRING);
        let t = "#[test] foo(1); println!(\"a\\\"b\"); ";
        assert_eq!(c[t.len()], STRING);                       // 'x'
        assert_eq!(c[t.len() + 4], TEXT);                     // a lifetime stays plain
    }

    #[test]
    fn block_comments_and_strings_span_lines() {
        let mut st = State::Normal;
        classes("a /* one /* two", &mut st);
        assert_eq!(st, State::Block(2));
        let c = classes("*/ still */ fn", &mut st);
        assert_eq!(st, State::Normal);
        assert_eq!(c[0], COMMENT);
        assert_eq!(c[12], KEYWORD);
        classes("let s = \"open", &mut st);
        assert_eq!(st, State::Str);
        let c = classes("close\" x", &mut st);
        assert_eq!(c[0], STRING);
        assert_eq!(st, State::Normal);
        assert_eq!(c[7], TEXT);
    }
}
