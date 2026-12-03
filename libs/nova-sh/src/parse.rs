//! The grammar: lists of and-or chains of pipelines of commands.
use crate::lex::{lex, Error, Part, Tok, Word};
use alloc::boxed::Box;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub type List = Vec<AndOr>;
/// Pipelines joined by `&&` (true) or `||` (false); the first one's flag is unused.
pub type AndOr = Vec<(bool, Pipeline)>;

#[derive(Debug, Clone)]
pub struct Pipeline { pub negate: bool, pub commands: Vec<Command> }

#[derive(Debug, Clone, PartialEq)]
pub enum RedirKind { Out, Append, In, /** `2>x`, `2>&1`: accepted and ignored (one output stream) */ Ignored }

#[derive(Debug, Clone)]
pub struct Redir { pub kind: RedirKind, pub target: Word }

#[derive(Debug, Clone)]
pub enum Body {
    Simple { assigns: Vec<(String, Word)>, words: Vec<Word> },
    If { arms: Vec<(List, List)>, otherwise: List },
    While { until: bool, test: List, body: List },
    For { name: String, words: Option<Vec<Word>>, body: List },
    Case { word: Word, arms: Vec<(Vec<Word>, List)> },
    Group(List),
    Function { name: String, body: Rc<Command> },
}

#[derive(Debug, Clone)]
pub struct Command { pub body: Box<Body>, pub redirs: Vec<Redir> }

struct Parser { toks: Vec<Tok>, at: usize }

/// The unquoted text of a word made of one literal: how keywords are recognised.
fn plain(w: &Word) -> Option<&str> { match &w[..] { [Part::Lit(s, false)] => Some(s), _ => None } }

pub fn valid_name(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `NAME=value` at the start of a command.
fn assignment(w: &Word) -> Option<(String, Word)> {
    let Some(Part::Lit(s, false)) = w.first() else { return None };
    let (name, rest) = s.split_once('=')?;
    if !valid_name(name) { return None; }
    let mut value = Word::new();
    if !rest.is_empty() { value.push(Part::Lit(rest.to_string(), false)); }
    value.extend_from_slice(&w[1..]);
    Some((name.to_string(), value))
}

impl Parser {
    fn peek(&self) -> Option<&Tok> { self.toks.get(self.at) }
    fn peek_op(&self) -> Option<&'static str> { match self.peek() { Some(Tok::Op(o)) => Some(o), _ => None } }
    /// The keyword (or brace) standing next, if any.
    fn peek_key(&self) -> Option<&str> { match self.peek() { Some(Tok::Word(w)) => plain(w), Some(Tok::Op(o @ ("{" | "}"))) => Some(o), _ => None } }
    fn eat_op(&mut self, op: &str) -> bool { if self.peek_op() == Some(op) { self.at += 1; true } else { false } }
    fn newlines(&mut self) { while matches!(self.peek(), Some(Tok::Newline)) { self.at += 1; } }
    fn expect(&mut self, key: &str) -> Result<(), Error> {
        self.newlines();
        if self.peek_key() == Some(key) || self.peek_op() == Some(key) { self.at += 1; return Ok(()); }
        Err(if self.peek().is_none() { Error::Incomplete } else { Error::Syntax(format!("expected '{}'", key)) })
    }
    fn word(&mut self) -> Result<Word, Error> {
        match self.toks.get(self.at) {
            Some(Tok::Word(w)) => { self.at += 1; Ok(w.clone()) }
            None => Err(Error::Incomplete),
            _ => Err(Error::Syntax("expected a word".to_string())),
        }
    }

    /// Commands until one of `ends` stands where a command would.
    fn list(&mut self, ends: &[&str]) -> Result<List, Error> {
        let mut out = List::new();
        loop {
            self.newlines();
            let end = self.peek_key().is_some_and(|k| ends.contains(&k)) || self.peek_op().is_some_and(|o| ends.contains(&o));
            if end { return Ok(out); }
            if self.peek().is_none() { return if ends.is_empty() { Ok(out) } else { Err(Error::Incomplete) }; }
            out.push(self.and_or()?);
            match self.peek() {
                Some(Tok::Newline) => {}
                Some(Tok::Op(";")) => self.at += 1,
                Some(Tok::Op("&")) => return Err(Error::Syntax("background jobs ('&') are not supported".to_string())),
                Some(Tok::Op(";;")) | Some(Tok::Op(")")) | None => {}
                _ if self.peek_key().is_some_and(|k| ends.contains(&k)) => {}
                _ => return Err(Error::Syntax("expected ';' or a new line".to_string())),
            }
        }
    }

    fn and_or(&mut self) -> Result<AndOr, Error> {
        let mut out = Vec::new();
        let mut and = true;
        loop {
            out.push((and, self.pipeline()?));
            and = match self.peek_op() { Some("&&") => true, Some("||") => false, _ => return Ok(out) };
            self.at += 1;
            self.newlines();
        }
    }

    fn pipeline(&mut self) -> Result<Pipeline, Error> {
        let negate = if self.peek_key() == Some("!") { self.at += 1; true } else { false };
        let mut commands = Vec::from([self.command()?]);
        while self.eat_op("|") { self.newlines(); commands.push(self.command()?); }
        Ok(Pipeline { negate, commands })
    }

    fn redir(&mut self, out: &mut Vec<Redir>) -> Result<bool, Error> {
        let fd2 = self.eat_op("2");
        let kind = match self.peek_op() { Some(">") => RedirKind::Out, Some(">>") => RedirKind::Append, Some("<") => RedirKind::In, Some(">&") => RedirKind::Ignored, _ => return Ok(false) };
        self.at += 1;
        let target = self.word()?;
        out.push(Redir { kind: if fd2 { RedirKind::Ignored } else { kind }, target });
        Ok(true)
    }

    fn command(&mut self) -> Result<Command, Error> {
        let key = self.peek_key().map(String::from);
        let body = match key.as_deref() {
            Some("if") => {
                self.at += 1;
                let mut arms = Vec::new();
                let mut otherwise = List::new();
                loop {
                    let test = self.list(&["then"])?;
                    self.expect("then")?;
                    let body = self.list(&["elif", "else", "fi"])?;
                    arms.push((test, body));
                    match self.peek_key() {
                        Some("elif") => self.at += 1,
                        Some("else") => { self.at += 1; otherwise = self.list(&["fi"])?; self.expect("fi")?; break; }
                        _ => { self.expect("fi")?; break; }
                    }
                }
                Body::If { arms, otherwise }
            }
            Some(k @ ("while" | "until")) => {
                let until = k == "until";
                self.at += 1;
                let test = self.list(&["do"])?;
                self.expect("do")?;
                let body = self.list(&["done"])?;
                self.expect("done")?;
                Body::While { until, test, body }
            }
            Some("for") => {
                self.at += 1;
                let w = self.word()?;
                let name = plain(&w).filter(|n| valid_name(n)).ok_or_else(|| Error::Syntax("bad loop variable".to_string()))?.to_string();
                self.newlines();
                let words = if self.peek_key() == Some("in") {
                    self.at += 1;
                    let mut v = Vec::new();
                    while let Some(Tok::Word(w)) = self.peek() { v.push(w.clone()); self.at += 1; }
                    Some(v)
                } else { None };
                self.eat_op(";");
                self.expect("do")?;
                let body = self.list(&["done"])?;
                self.expect("done")?;
                Body::For { name, words, body }
            }
            Some("case") => {
                self.at += 1;
                let word = self.word()?;
                self.expect("in")?;
                let mut arms = Vec::new();
                loop {
                    self.newlines();
                    if self.peek_key() == Some("esac") { self.at += 1; break; }
                    self.eat_op("(");
                    let mut patterns = Vec::from([self.word()?]);
                    while self.eat_op("|") { patterns.push(self.word()?); }
                    self.expect(")")?;
                    let body = self.list(&[";;", "esac"])?;
                    arms.push((patterns, body));
                    if !self.eat_op(";;") { self.expect("esac")?; break; }
                }
                Body::Case { word, arms }
            }
            Some("{") => {
                self.at += 1;
                let l = self.list(&["}"])?;
                self.expect("}")?;
                Body::Group(l)
            }
            Some(k @ ("then" | "fi" | "do" | "done" | "elif" | "else" | "esac" | "}")) => return Err(Error::Syntax(format!("unexpected '{}'", k))),
            _ => return self.simple(),
        };
        let mut redirs = Vec::new();
        while self.redir(&mut redirs)? {}
        Ok(Command { body: Box::new(body), redirs })
    }

    fn simple(&mut self) -> Result<Command, Error> {
        let (mut assigns, mut words, mut redirs) = (Vec::new(), Vec::<Word>::new(), Vec::new());
        loop {
            if self.redir(&mut redirs)? { continue; }
            match self.peek() {
                Some(Tok::Word(w)) => {
                    match assignment(w) { Some(a) if words.is_empty() => assigns.push(a), _ => words.push(w.clone()) }
                    self.at += 1;
                }
                // a brace that is not at the start of a command is an ordinary word (find -exec {} and friends)
                Some(Tok::Op(o @ ("{" | "}"))) if !words.is_empty() => { words.push(Vec::from([Part::Lit(o.to_string(), false)])); self.at += 1; }
                Some(Tok::Op("(")) if words.len() == 1 && assigns.is_empty() => {
                    self.at += 1;
                    self.expect(")")?;
                    let name = plain(&words[0]).filter(|n| valid_name(n)).ok_or_else(|| Error::Syntax("bad function name".to_string()))?.to_string();
                    self.newlines();
                    let body = Rc::new(self.command()?);
                    return Ok(Command { body: Box::new(Body::Function { name, body }), redirs });
                }
                _ => break,
            }
        }
        if assigns.is_empty() && words.is_empty() && redirs.is_empty() {
            return Err(if self.peek().is_none() { Error::Incomplete } else { Error::Syntax("expected a command".to_string()) });
        }
        Ok(Command { body: Box::new(Body::Simple { assigns, words }), redirs })
    }
}

pub fn parse(src: &str) -> Result<List, Error> {
    let mut p = Parser { toks: lex(src)?, at: 0 };
    let l = p.list(&[])?;
    if p.peek().is_some() { return Err(Error::Syntax("unexpected ')' or ';;'".to_string())); }
    Ok(l)
}
