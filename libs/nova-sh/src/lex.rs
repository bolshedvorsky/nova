//! Words and operators. A word keeps its parts, so that expansion knows what was quoted.
use alloc::string::{String, ToString};
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    /// Literal text; quoted text is never split or globbed.
    Lit(String, bool),
    /// `$name`, `${name}`, `${name:-fallback}`
    Var { name: String, fallback: Option<Word>, quoted: bool },
    /// `$(script)` or backquotes
    Subst(String, bool),
    /// `$((expression))`
    Arith(String, bool),
}

pub type Word = Vec<Part>;

#[derive(Clone, Debug, PartialEq)]
pub enum Tok { Word(Word), Op(&'static str), Newline }

#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// More input is needed (an open quote or block): the prompt asks for another line.
    Incomplete,
    Syntax(String),
}

const OPS: [&str; 14] = ["&&", "||", ";;", ">>", ">&", "|", ";", ">", "<", "(", ")", "&", "{", "}"];

fn is_name(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' }

/// The text up to the parenthesis that closes one already open, honouring quotes and nesting.
fn balanced(c: &[char], i: &mut usize) -> Result<String, Error> {
    let (start, mut depth, mut quote) = (*i, 1, None);
    while *i < c.len() {
        match (c[*i], quote) {
            ('\\', _) if quote != Some('\'') => *i += 1,
            (q, Some(open)) if q == open => quote = None,
            (_, Some(_)) => {}
            ('\'', None) | ('"', None) => quote = Some(c[*i]),
            ('(', None) => depth += 1,
            (')', None) => {
                depth -= 1;
                if depth == 0 { let s = c[start..*i].iter().collect(); *i += 1; return Ok(s); }
            }
            _ => {}
        }
        *i += 1;
    }
    Err(Error::Incomplete)
}

/// After a `$` at `c[*i - 1]`.
fn dollar(c: &[char], i: &mut usize, quoted: bool) -> Result<Part, Error> {
    let lit = || Part::Lit("$".to_string(), quoted);
    let Some(&n) = c.get(*i) else { return Ok(lit()) };
    if n == '(' {
        if c.get(*i + 1) == Some(&'(') {
            *i += 2;
            let inner = balanced(c, i)?;
            if c.get(*i) != Some(&')') { return Err(Error::Syntax("expected ))".to_string())); }
            *i += 1;
            return Ok(Part::Arith(inner, quoted));
        }
        *i += 1;
        return Ok(Part::Subst(balanced(c, i)?, quoted));
    }
    if n == '{' {
        *i += 1;
        let mut name = String::new();
        while *i < c.len() && (is_name(c[*i]) || (name.is_empty() && "?#@*".contains(c[*i]))) { name.push(c[*i]); *i += 1; }
        let fallback = if c.get(*i) == Some(&':') && c.get(*i + 1) == Some(&'-') {
            *i += 2;
            let start = *i;
            while *i < c.len() && c[*i] != '}' { *i += 1; }
            let text: String = c[start..*i].iter().collect();
            Some(words(&text)?)
        } else { None };
        match c.get(*i) { Some('}') => *i += 1, None => return Err(Error::Incomplete), _ => return Err(Error::Syntax("bad ${...}".to_string())) }
        return Ok(Part::Var { name, fallback, quoted });
    }
    if n.is_ascii_digit() || "?#@*".contains(n) { *i += 1; return Ok(Part::Var { name: n.to_string(), fallback: None, quoted }); }
    let mut name = String::new();
    while *i < c.len() && is_name(c[*i]) { name.push(c[*i]); *i += 1; }
    Ok(if name.is_empty() { lit() } else { Part::Var { name, fallback: None, quoted } })
}

/// One word out of a whole text (the fallback of `${x:-...}`), spaces included.
fn words(text: &str) -> Result<Word, Error> {
    let mut out = Word::new();
    for t in lex(text)? { if let Tok::Word(w) = t { if !out.is_empty() { out.push(Part::Lit(" ".to_string(), false)); } out.extend(w); } }
    Ok(out)
}

fn push_lit(w: &mut Word, ch: char, quoted: bool) {
    match w.last_mut() { Some(Part::Lit(s, q)) if *q == quoted => s.push(ch), _ => w.push(Part::Lit(ch.to_string(), quoted)) }
}

pub fn lex(src: &str) -> Result<Vec<Tok>, Error> {
    let c: Vec<char> = src.chars().filter(|&x| x != '\r').collect();
    let (mut i, mut out) = (0, Vec::new());
    let mut word: Option<Word> = None;
    macro_rules! end_word { () => { if let Some(w) = word.take() { out.push(Tok::Word(w)); } } }
    while i < c.len() {
        let ch = c[i];
        match ch {
            ' ' | '\t' => { end_word!(); i += 1; }
            '\n' => { end_word!(); out.push(Tok::Newline); i += 1; }
            '#' if word.is_none() => while i < c.len() && c[i] != '\n' { i += 1; },
            '\\' => {
                i += 1;
                match c.get(i) {
                    None => return Err(Error::Incomplete),
                    Some('\n') => i += 1,                       // a line continuation
                    Some(&x) => { push_lit(word.get_or_insert_with(Word::new), x, true); i += 1; }
                }
            }
            '\'' => {
                let w = word.get_or_insert_with(Word::new);
                i += 1;
                let start = i;
                while i < c.len() && c[i] != '\'' { i += 1; }
                if i == c.len() { return Err(Error::Incomplete); }
                w.push(Part::Lit(c[start..i].iter().collect(), true));
                i += 1;
            }
            '"' => {
                let w = word.get_or_insert_with(Word::new);
                w.push(Part::Lit(String::new(), true));        // "" is a word too
                i += 1;
                loop {
                    match c.get(i) {
                        None => return Err(Error::Incomplete),
                        Some('"') => { i += 1; break; }
                        Some('\\') if matches!(c.get(i + 1), Some('"' | '\\' | '$' | '`' | '\n')) => {
                            if c[i + 1] != '\n' { push_lit(w, c[i + 1], true); }
                            i += 2;
                        }
                        Some('$') => { i += 1; let p = dollar(&c, &mut i, true)?; w.push(p); }
                        Some(&x) => { push_lit(w, x, true); i += 1; }
                    }
                }
            }
            '$' => { i += 1; let p = dollar(&c, &mut i, false)?; word.get_or_insert_with(Word::new).push(p); }
            '`' => {
                i += 1;
                let start = i;
                while i < c.len() && c[i] != '`' { i += 1; }
                if i == c.len() { return Err(Error::Incomplete); }
                word.get_or_insert_with(Word::new).push(Part::Subst(c[start..i].iter().collect(), false));
                i += 1;
            }
            _ => {
                // braces are only operators as words of their own
                let brace = matches!(ch, '{' | '}') && (word.is_some() || c.get(i + 1).is_some_and(|n| !" \t\n;".contains(*n)));
                let op = if brace { None } else { OPS.iter().find(|o| o.chars().enumerate().all(|(k, x)| c.get(i + k) == Some(&x))) };
                match op {
                    Some(op) => {
                        // `2>` and `2>&1`: the digit belongs to the redirection
                        let fd2 = op.starts_with('>') && word.as_deref() == Some(&[Part::Lit("2".to_string(), false)]);
                        if fd2 { word = None; out.push(Tok::Op("2")); }
                        end_word!();
                        out.push(Tok::Op(op));
                        i += op.len();
                    }
                    None => { push_lit(word.get_or_insert_with(Word::new), ch, false); i += 1; }
                }
            }
        }
    }
    end_word!();
    Ok(out)
}
