//! Expansion and execution.
use crate::arith::Arith;
use crate::lex::{Error, Part, Word};
use crate::parse::{parse, valid_name, Body, Command, List, Pipeline, RedirKind};
use crate::{test_cmd, Host};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::rc::Rc;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// Why execution is unwinding.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flow { Normal, Break(u32), Continue(u32), Return, /** `exit`: leave the script, or at the top level the shell */ Exit, /** Ctrl-C: stop everything */ Interrupted }

const DEPTH_MAX: usize = 32;

/// The state of one shell: it outlives the lines typed into it.
#[derive(Default)]
pub struct Shell {
    pub status: i32,
    /// `$0`, `$1`...
    pub args: Vec<String>,
    functions: BTreeMap<String, Rc<Command>>,
    depth: usize,
    /// Output being collected (a pipe, a redirection, `$(...)`), innermost last.
    captures: Vec<Vec<u8>>,
    stdin: Option<Rc<Vec<u8>>>,
    flow: Flow,
}

impl Default for Flow { fn default() -> Self { Flow::Normal } }

/// `*`, `?` and `[a-z]`, letter case ignored like the volume.
pub fn wild(pattern: &str, name: &str) -> bool {
    fn go(p: &[char], n: &[char]) -> bool {
        let Some((&c, rest)) = p.split_first() else { return n.is_empty() };
        if c == '*' { return (0..=n.len()).any(|i| go(rest, &n[i..])); }
        let Some((&x, tail)) = n.split_first() else { return false };
        if c == '[' {
            if let Some(end) = rest.iter().skip(1).position(|&c| c == ']').map(|i| i + 1) {
                let (mut set, not) = (&rest[..end], matches!(rest[0], '!' | '^'));
                if not { set = &set[1..]; }
                let mut hit = false;
                let mut i = 0;
                while i < set.len() {
                    if i + 2 < set.len() && set[i + 1] == '-' { hit |= set[i] <= x && x <= set[i + 2]; i += 3; } else { hit |= set[i] == x; i += 1; }
                }
                return hit != not && go(&rest[end + 1..], tail);
            }
        }
        (c == '?' || c == x) && go(rest, tail)
    }
    let low = |s: &str| s.chars().map(|c| c.to_ascii_lowercase()).collect::<Vec<_>>();
    go(&low(pattern), &low(name))
}

/// A field being built: its text, and the pattern it would be if it has unquoted wildcards.
#[derive(Default)]
struct Field { text: String, pattern: String, wild: bool, present: bool }

impl Field {
    fn push(&mut self, s: &str, quoted: bool) {
        self.present = true;
        self.text.push_str(s);
        for c in s.chars() {
            if matches!(c, '*' | '?' | '[') { if quoted { self.pattern.push('['); self.pattern.push(c); self.pattern.push(']'); continue; } self.wild = true; }
            self.pattern.push(c);
        }
    }
}

impl Shell {
    pub fn new() -> Shell { Shell { args: Vec::from([String::from("sh")]), ..Shell::default() } }

    fn say<H: Host>(&mut self, h: &mut H, text: &[u8]) {
        match self.captures.last_mut() { Some(c) => c.extend_from_slice(text), None => h.print(text) }
    }
    fn complain<H: Host>(&mut self, h: &mut H, what: &str) { let line = format!("sh: {}\n", what); self.say(h, line.as_bytes()); }

    /// Run source text (a typed line or a whole script). `Err(Incomplete)`: more lines are needed and nothing ran.
    pub fn run<H: Host>(&mut self, h: &mut H, src: &str) -> Result<i32, Error> {
        let list = match parse(src) {
            Ok(l) => l,
            Err(Error::Incomplete) => return Err(Error::Incomplete),
            Err(Error::Syntax(why)) => { self.complain(h, &format!("syntax error: {}", why)); self.status = 2; return Ok(2); }
        };
        self.list(h, &list);
        // `exit` and Ctrl-C keep unwinding the scripts and substitutions around this one
        if !matches!(self.flow, Flow::Exit | Flow::Interrupted) { self.flow = Flow::Normal; }
        Ok(self.status)
    }

    /// Did `exit` run at the top level? (Asked once.)
    pub fn take_exit(&mut self) -> bool { let e = self.flow == Flow::Exit; self.flow = Flow::Normal; e }

    /// Run with stdin text and the output collected.
    pub fn run_captured<H: Host>(&mut self, h: &mut H, src: &str, stdin: Option<&[u8]>) -> (i32, Vec<u8>) {
        let old = core::mem::replace(&mut self.stdin, stdin.map(|d| Rc::new(d.to_vec())));
        self.captures.push(Vec::new());
        if self.run(h, src).is_err() { self.complain(h, "syntax error: unexpected end"); self.status = 2; }
        self.take_exit();
        let out = self.captures.pop().unwrap_or_default();
        self.stdin = old;
        (self.status, out)
    }

    /// Run a script file with its arguments (`args[0]` = its name): `exit` and the positional parameters stay inside it.
    pub fn script<H: Host>(&mut self, h: &mut H, src: &str, args: Vec<String>) -> i32 {
        if self.depth >= DEPTH_MAX { self.complain(h, "scripts nested too deeply"); self.status = 1; return 1; }
        let old = core::mem::replace(&mut self.args, args);
        self.depth += 1;
        if self.run(h, src).is_err() { self.complain(h, "syntax error: unexpected end of script"); self.status = 2; }
        if self.flow != Flow::Interrupted { self.flow = Flow::Normal; }
        self.depth -= 1;
        self.args = old;
        self.status
    }

    fn list<H: Host>(&mut self, h: &mut H, list: &List) {
        for chain in list {
            for (i, (and, pipeline)) in chain.iter().enumerate() {
                if i > 0 && (self.status == 0) != *and { continue; }
                self.pipeline(h, pipeline);
                if self.flow != Flow::Normal { return; }
            }
            if h.interrupted() { self.status = 130; self.flow = Flow::Interrupted; return; }
        }
    }

    fn pipeline<H: Host>(&mut self, h: &mut H, p: &Pipeline) {
        let n = p.commands.len();
        let outer = self.stdin.clone();
        for (i, c) in p.commands.iter().enumerate() {
            let last = i + 1 == n;
            if !last { self.captures.push(Vec::new()); }
            self.command(h, c);
            if !last {
                let out = self.captures.pop().unwrap_or_default();
                self.stdin = Some(Rc::new(out));
                if h.interrupted() { self.status = 130; self.flow = Flow::Interrupted; break; }
            }
        }
        self.stdin = outer;
        if p.negate { self.status = (self.status == 0) as i32; }
    }

    fn command<H: Host>(&mut self, h: &mut H, c: &Command) {
        let (outer, mut target) = (self.stdin.clone(), None);
        for r in &c.redirs {
            if r.kind == RedirKind::Ignored { continue; }
            let name = self.single(h, &r.target);
            if r.kind == RedirKind::In {
                let data = if name == "/dev/null" { Some(Vec::new()) } else { h.read_file(&name) };
                match data { Some(d) => self.stdin = Some(Rc::new(d)), None => { self.complain(h, &format!("{}: cannot read", name)); self.status = 1; self.stdin = outer; return; } }
            } else {
                target = Some((name, r.kind == RedirKind::Append));
            }
        }
        if target.is_some() { self.captures.push(Vec::new()); }
        self.body(h, &c.body);
        if let Some((name, append)) = target {
            let data = self.captures.pop().unwrap_or_default();
            if name != "/dev/null" && !h.write_file(&name, &data, append) { self.complain(h, &format!("{}: cannot write", name)); self.status = 1; }
        }
        self.stdin = outer;
    }

    /// One turn of a loop is over: should the loop end?
    fn leaves_loop(&mut self) -> bool {
        match self.flow {
            Flow::Break(n) => { self.flow = if n > 1 { Flow::Break(n - 1) } else { Flow::Normal }; true }
            Flow::Continue(n) if n > 1 => { self.flow = Flow::Continue(n - 1); true }
            Flow::Continue(_) => { self.flow = Flow::Normal; false }
            f => f != Flow::Normal,
        }
    }

    fn body<H: Host>(&mut self, h: &mut H, body: &Body) {
        match body {
            Body::Simple { assigns, words } => self.simple(h, assigns, words),
            Body::If { arms, otherwise } => {
                for (test, then) in arms {
                    self.list(h, test);
                    if self.flow != Flow::Normal { return; }
                    if self.status == 0 { self.list(h, then); return; }
                }
                self.status = 0;
                self.list(h, otherwise);
            }
            Body::While { until, test, body } => {
                let mut last = 0;
                loop {
                    self.list(h, test);
                    if self.flow != Flow::Normal { last = self.status; break; }
                    if (self.status == 0) == *until { break; }
                    self.list(h, body);
                    last = self.status;
                    if self.leaves_loop() { break; }
                    if h.interrupted() { self.flow = Flow::Interrupted; last = 130; break; }
                }
                self.status = last;
            }
            Body::For { name, words, body } => {
                let items = match words { Some(w) => self.fields(h, w), None => self.args.iter().skip(1).cloned().collect() };
                self.status = 0;
                for item in items {
                    h.set_var(name, Some(&item));
                    self.list(h, body);
                    if self.leaves_loop() { break; }
                    if h.interrupted() { self.flow = Flow::Interrupted; self.status = 130; break; }
                }
            }
            Body::Case { word, arms } => {
                let subject = self.single(h, word);
                self.status = 0;
                for (patterns, list) in arms {
                    if patterns.iter().any(|p| { let p = self.single(h, p); wild(&p, &subject) }) { self.list(h, list); break; }
                }
            }
            Body::Group(l) => self.list(h, l),
            Body::Function { name, body } => { self.functions.insert(name.clone(), body.clone()); self.status = 0; }
        }
    }

    fn lookup<H: Host>(&mut self, h: &mut H, name: &str) -> Option<String> {
        match name {
            "?" => Some(self.status.to_string()),
            "#" => Some(self.args.len().saturating_sub(1).to_string()),
            "@" | "*" => Some(self.args.iter().skip(1).cloned().collect::<Vec<_>>().join(" ")),
            n if n.len() == 1 && n.as_bytes()[0].is_ascii_digit() => self.args.get((n.as_bytes()[0] - b'0') as usize).cloned(),
            n => h.var(n),
        }
    }

    /// Expand words into fields: variables, substitutions, splitting at blanks, then globs.
    fn fields<H: Host>(&mut self, h: &mut H, words: &[Word]) -> Vec<String> {
        let mut out = Vec::new();
        for w in words {
            let mut f = Field::default();
            let mut done = Vec::new();
            // a leading ~ is the home directory
            let tilde = matches!(w.first(), Some(Part::Lit(s, false)) if s == "~" || s.starts_with("~/"));
            for (i, part) in w.iter().enumerate() {
                match part {
                    Part::Lit(s, q) => {
                        if i == 0 && tilde { let home = h.var("HOME").unwrap_or_default(); f.push(&home, true); f.push(&s[1..], *q); } else { f.push(s, *q); }
                    }
                    Part::Var { name, quoted: true, .. } if name == "@" => {
                        // "$@": one field per argument
                        for (k, a) in self.args.clone().iter().skip(1).enumerate() {
                            if k > 0 { done.push(core::mem::take(&mut f)); }
                            f.push(a, true);
                        }
                        if self.args.len() <= 1 && w.iter().all(|p| matches!(p, Part::Var { .. }) || matches!(p, Part::Lit(s, _) if s.is_empty())) { f.present = false; }
                    }
                    _ => {
                        let (value, quoted) = self.part(h, part);
                        if quoted { f.push(&value, true); continue; }
                        let starts_blank = value.starts_with([' ', '\t', '\n']);
                        for (k, piece) in value.split([' ', '\t', '\n']).filter(|p| !p.is_empty()).enumerate() {
                            if (k > 0 || starts_blank) && f.present { done.push(core::mem::take(&mut f)); }
                            f.push(piece, false);
                        }
                        if value.ends_with([' ', '\t', '\n']) && f.present { done.push(core::mem::take(&mut f)); }
                    }
                }
            }
            done.push(f);
            for f in done.into_iter().filter(|f| f.present) {
                if f.wild { out.extend(self.glob(h, &f)); } else { out.push(f.text); }
            }
        }
        out
    }

    fn glob<H: Host>(&mut self, h: &mut H, f: &Field) -> Vec<String> {
        let (dir, pattern) = match f.pattern.rfind('/') { Some(i) => (&f.pattern[..=i], &f.pattern[i + 1..]), None => ("", &f.pattern[..]) };
        if dir.contains(['*', '?']) { return Vec::from([f.text.clone()]); }       // only the last part may have wildcards
        let mut found: Vec<String> = h.list(dir).into_iter().filter(|(n, _)| wild(pattern, n) && (!n.starts_with('.') || pattern.starts_with('.')))
            .map(|(n, _)| format!("{}{}", dir, n)).collect();
        found.sort_by_key(|s| s.to_ascii_lowercase());
        if found.is_empty() { found.push(f.text.clone()); }
        found
    }

    fn part<H: Host>(&mut self, h: &mut H, part: &Part) -> (String, bool) {
        match part {
            Part::Lit(s, q) => (s.clone(), *q),
            Part::Var { name, fallback, quoted } => {
                let v = self.lookup(h, name).filter(|v| !v.is_empty() || fallback.is_none());
                let v = match (v, fallback) { (Some(v), _) => v, (None, Some(w)) => self.single(h, w), (None, None) => String::new() };
                (v, *quoted)
            }
            Part::Subst(src, quoted) => {
                if self.depth >= DEPTH_MAX { self.complain(h, "substitution nested too deeply"); return (String::new(), *quoted); }
                self.depth += 1;
                let flow = self.flow;
                self.captures.push(Vec::new());
                if self.run(h, src).is_err() { self.complain(h, "syntax error in $()"); }
                if self.flow != Flow::Interrupted { self.flow = flow; }
                let out = self.captures.pop().unwrap_or_default();
                self.depth -= 1;
                (String::from_utf8_lossy(&out).trim_end_matches(['\n', '\r']).to_string(), *quoted)
            }
            Part::Arith(expr, quoted) => {
                let v = Arith::eval(expr, &mut |n| h.var(n).and_then(|v| v.trim().parse().ok()).unwrap_or(0));
                match v { Ok(v) => (v.to_string(), *quoted), Err(why) => { self.complain(h, &why); self.status = 1; (String::new(), *quoted) } }
            }
        }
    }

    /// A word as one string: no splitting, no globbing (assignments, redirection targets, patterns).
    fn single<H: Host>(&mut self, h: &mut H, w: &Word) -> String {
        let mut s = String::new();
        for (i, p) in w.iter().enumerate() {
            match p {
                Part::Lit(t, false) if i == 0 && (t == "~" || t.starts_with("~/")) => { s.push_str(&h.var("HOME").unwrap_or_default()); s.push_str(&t[1..]); }
                _ => s.push_str(&self.part(h, p).0),
            }
        }
        s
    }

    fn simple<H: Host>(&mut self, h: &mut H, assigns: &[(String, Word)], words: &[Word]) {
        let had_status = self.status;
        let argv = self.fields(h, words);
        let substituted = words.iter().chain(assigns.iter().map(|a| &a.1)).any(|w| w.iter().any(|p| matches!(p, Part::Subst(..))));
        let mut saved = Vec::new();
        for (name, value) in assigns {
            let value = self.single(h, value);
            if !argv.is_empty() { saved.push((name.clone(), h.var(name))); }
            if !h.set_var(name, Some(&value).map(|s| s.as_str()).filter(|s| !s.is_empty())) { self.complain(h, "out of environment space"); }
        }
        if argv.is_empty() {
            // `x=$(false)` keeps the status of the substitution
            if !substituted { self.status = 0; } else if words.is_empty() && assigns.is_empty() { self.status = had_status; }
            return;
        }
        self.dispatch(h, argv);
        for (name, value) in saved { h.set_var(&name, value.as_deref()); }
    }

    fn dispatch<H: Host>(&mut self, h: &mut H, argv: Vec<String>) {
        if let Some(body) = self.functions.get(&argv[0]).cloned() {
            if self.depth >= DEPTH_MAX { self.complain(h, "functions nested too deeply"); self.status = 1; return; }
            let mut args = argv.clone();
            args[0] = self.args.first().cloned().unwrap_or_default();
            let old = core::mem::replace(&mut self.args, args);
            self.depth += 1;
            self.command(h, &body);
            if self.flow == Flow::Return { self.flow = Flow::Normal; }
            self.depth -= 1;
            self.args = old;
            return;
        }
        let rest = &argv[1..];
        let number = |d: i32| rest.first().and_then(|a| a.parse::<i32>().ok()).unwrap_or(d);
        self.status = match argv[0].as_str() {
            ":" | "true" => 0,
            "false" => 1,
            "echo" => {
                let (newline, words) = match rest.first() { Some(f) if f == "-n" => (false, &rest[1..]), _ => (true, rest) };
                let mut line = words.join(" ");
                if newline { line.push('\n'); }
                self.say(h, line.as_bytes());
                0
            }
            "exit" => { let s = number(self.status); self.flow = Flow::Exit; s }
            "return" => { let s = number(self.status); self.flow = Flow::Return; s }
            "break" => { self.flow = Flow::Break(number(1).max(1) as u32); 0 }
            "continue" => { self.flow = Flow::Continue(number(1).max(1) as u32); 0 }
            "shift" => {
                let n = number(1).max(0) as usize;
                if n + 1 > self.args.len() { 1 } else { self.args.drain(1..1 + n); 0 }
            }
            "export" => {
                for a in rest {
                    match a.split_once('=') { Some((k, v)) if valid_name(k) => { h.set_var(k, Some(v)); } Some(_) => self.complain(h, "export: bad name"), None => {} }
                }
                0
            }
            "unset" => { for a in rest { h.set_var(a, None); self.functions.remove(a); } 0 }
            "set" => {
                if rest.is_empty() { for (k, v) in h.vars() { let l = format!("{}={}\n", k, v); self.say(h, l.as_bytes()); } }
                else { let skip = usize::from(rest[0] == "--"); self.args.truncate(1); self.args.extend_from_slice(&rest[skip..]); }
                0
            }
            "test" => self.test(h, rest),
            "[" => match rest.split_last() {
                Some((end, inner)) if end == "]" => self.test(h, inner),
                _ => { self.complain(h, "[: missing ]"); 2 }
            },
            "eval" => { let src = rest.join(" "); if self.run(h, &src).is_err() { self.complain(h, "eval: unexpected end"); 2 } else { self.status } }
            "." | "source" => match rest.first().and_then(|f| h.read_file(f)) {
                Some(src) => {
                    let src = String::from_utf8_lossy(&src).into_owned();
                    if self.run(h, &src).is_err() { self.complain(h, "syntax error: unexpected end of file"); 2 } else { self.status }
                }
                None => { self.complain(h, "cannot read the file to source"); 1 }
            },
            "sh" => match rest.first() {
                Some(f) if f == "-c" => { let src = rest.get(1).cloned().unwrap_or_default(); let args = Vec::from([String::from("sh")]); self.script(h, &src, args) }
                Some(f) => match h.read_file(f) {
                    Some(src) => { let src = String::from_utf8_lossy(&src).into_owned(); self.script(h, &src, rest.to_vec()) }
                    None => { self.complain(h, &format!("{}: cannot read", f)); 127 }
                },
                None => { self.complain(h, "usage: sh script [args] | sh -c command"); 2 }
            },
            name if name.ends_with(".sh") && h.stat(name).is_some_and(|s| !s.0) => match h.read_file(name) {
                Some(src) => { let src = String::from_utf8_lossy(&src).into_owned(); self.script(h, &src, argv.clone()) }
                None => 126,
            },
            _ => {
                let capture = !self.captures.is_empty();
                let stdin = self.stdin.clone();
                let (status, out) = h.command(&argv, stdin.as_deref().map(|v| &v[..]), capture);
                if capture { self.say(h, &out); }
                status
            }
        };
    }

    fn test<H: Host>(&mut self, h: &mut H, args: &[String]) -> i32 {
        match test_cmd::test(h, args) { Ok(s) => s, Err(why) => { self.complain(h, &format!("test: {}", why)); 2 } }
    }
}
