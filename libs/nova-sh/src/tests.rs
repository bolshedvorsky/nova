use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct Fake { vars: BTreeMap<String, String>, files: BTreeMap<String, Vec<u8>>, screen: Vec<u8>, ran: Vec<(Vec<String>, Option<Vec<u8>>)> }

impl Host for Fake {
    fn var(&mut self, n: &str) -> Option<String> { self.vars.get(n).cloned() }
    fn set_var(&mut self, n: &str, v: Option<&str>) -> bool { match v { Some(v) => { self.vars.insert(n.into(), v.into()); } None => { self.vars.remove(n); } } true }
    fn vars(&mut self) -> Vec<(String, String)> { self.vars.clone().into_iter().collect() }
    fn list(&mut self, dir: &str) -> Vec<(String, bool)> { self.files.keys().filter_map(|f| f.strip_prefix(dir)).filter(|f| !f.contains('/')).map(|f| (f.to_string(), false)).collect() }
    fn stat(&mut self, p: &str) -> Option<(bool, u64)> {
        if let Some(d) = self.files.get(p) { return Some((false, d.len() as u64)); }
        self.files.keys().any(|f| f.starts_with(&format!("{}/", p))).then_some((true, 0))
    }
    fn read_file(&mut self, p: &str) -> Option<Vec<u8>> { self.files.get(p).cloned() }
    fn write_file(&mut self, p: &str, d: &[u8], append: bool) -> bool {
        let e = self.files.entry(p.into()).or_default();
        if !append { e.clear(); }
        e.extend_from_slice(d);
        true
    }
    fn command(&mut self, argv: &[String], stdin: Option<&[u8]>, capture: bool) -> (i32, Vec<u8>) {
        self.ran.push((argv.to_vec(), stdin.map(|s| s.to_vec())));
        let out = match argv[0].as_str() {
            "upper" => stdin.unwrap_or(b"").to_ascii_uppercase(),
            "args" => argv[1..].iter().map(|a| format!("<{}>", a)).collect::<String>().into_bytes(),
            "fail" => return (3, Vec::new()),
            _ => return (127, Vec::new()),
        };
        if capture { (0, out) } else { self.screen.extend(out); (0, Vec::new()) }
    }
    fn print(&mut self, t: &[u8]) { self.screen.extend_from_slice(t); }
}

fn run(src: &str) -> (i32, String) {
    let mut h = Fake::default();
    h.vars.insert("HOME".into(), "/root".into());
    for f in ["a.txt", "b.txt", "c.rs", ".hidden", "src/x.rs"] { h.files.insert(f.into(), b"data\n".to_vec()); }
    let mut sh = Shell::new();
    let st = sh.run(&mut h, src).expect("complete");
    (st, String::from_utf8(h.screen).unwrap())
}
fn out(src: &str) -> String { run(src).1 }

#[test]
fn quoting_and_variables() {
    assert_eq!(out(r#"x='a  b'; args $x "$x" '$x' \$x"#), "<a><b><a  b><$x><$x>");
    assert_eq!(out(r#"args "" ''  $unset "$unset""#), "<><><>");
    assert_eq!(out(r#"x=1; echo ${x}2 "${y:-no y}" ${x:-z} pre$x.post"#), "12 no y 1 pre1.post\n");
    assert_eq!(out("echo a   b # a comment"), "a b\n");
    assert_eq!(out("echo ~ ~/f '~'"), "/root /root/f ~\n");
    assert_eq!(out("echo x\\\ny \"say \\\"hi\\\"\""), "xy say \"hi\"\n");
    assert_eq!(out("x=1 args; echo [$x]"), "[]\n");
    assert_eq!(out("fail; echo $? $?"), "3 3\n");
}

#[test]
fn substitution_and_arithmetic() {
    assert_eq!(out("x=$(echo one two); args $x \"$x\""), "<one><two><one two>");
    assert_eq!(out("echo `echo back` $(echo $(echo deep))"), "back deep\n");
    assert_eq!(out("echo $((2 + 3 * (4 - 1))) $((7 % 3 == 1)) $((-5 / 2))"), "11 1 -2\n");
    assert_eq!(out("i=1; i=$((i + $i + 1)); echo $i"), "3\n");
    assert_eq!(out("x=$(fail); echo $?"), "3\n");
    assert!(out("echo $((1/0))").contains("division by zero"));
}

#[test]
fn globs() {
    assert_eq!(out("args *.txt src/*.rs '*.txt' *.none [bc].*"), "<a.txt><b.txt><src/x.rs><*.txt><*.none><b.txt><c.rs>");
    assert_eq!(out("args *"), "<a.txt><b.txt><c.rs>");
    assert!(wild("a[0-9]?", "A5z") && !wild("[!a]", "a") && wild("*", ""));
}

#[test]
fn lists_pipes_and_redirections() {
    assert_eq!(out("true && echo yes || echo no; false && echo yes || echo no"), "yes\nno\n");
    assert_eq!(out("! false && echo negated"), "negated\n");
    assert_eq!(out("echo hi | upper"), "HI\n");
    assert_eq!(out("echo one > f; echo two >> f; upper < f"), "ONE\nTWO\n");
    assert_eq!(out("{ echo a; echo b; } | upper"), "A\nB\n");
    assert_eq!(out("for i in 1 2; do echo $i; done > f; upper < f"), "1\n2\n");
    assert_eq!(out("echo quiet > /dev/null 2>&1; echo loud 2>/dev/null"), "loud\n");
    assert_eq!(run("fail | upper").0, 0);
    assert_eq!(run("nosuch").0, 127);
}

#[test]
fn control_flow() {
    assert_eq!(out("if false; then echo 1; elif true; then echo 2; else echo 3; fi"), "2\n");
    assert_eq!(out("i=0\nwhile [ $i -lt 3 ]\ndo\n  echo $i\n  i=$((i+1))\ndone"), "0\n1\n2\n");
    assert_eq!(out("until true; do echo never; done; echo ok"), "ok\n");
    assert_eq!(out("for f in *.txt; do echo got $f; done"), "got a.txt\ngot b.txt\n");
    assert_eq!(out("for i in 1 2 3 4; do [ $i = 2 ] && continue; [ $i = 4 ] && break; echo $i; done"), "1\n3\n");
    assert_eq!(out("for i in 1 2; do for j in a b; do continue 2; done; echo no; done; echo end"), "end\n");
    assert_eq!(out("case hello.rs in *.c) echo c;; *.rs|*.toml) echo rust;; *) echo other;; esac"), "rust\n");
    assert_eq!(out("if [ -f a.txt -a -d src ] && ! test -e nope; then echo files; fi"), "files\n");
    assert_eq!(run("exit 4; echo no"), (4, String::new()));
}

#[test]
fn functions_arguments_and_scripts() {
    assert_eq!(out("greet() { echo hello $1; return 2; echo no; }; greet you; echo $? [$1]"), "hello you\n2 []\n");
    assert_eq!(out("f() { args \"$@\"; echo \" $#\"; shift; echo $*; }; f 'a b' c"), "<a b><c> 2\nc\n");
    assert_eq!(out("set -- x y; echo $2$1"), "yx\n");
    assert_eq!(out("echo 'echo in $0 with $1; exit 5; echo no' > s.sh; s.sh arg; echo after $?"), "in s.sh with arg\nafter 5\n");
    assert_eq!(out("echo 'v=sourced' > lib; . lib; echo $v"), "sourced\n");
    assert_eq!(out("sh -c 'echo $((6*7))'"), "42\n");
}

#[test]
fn unfinished_input_asks_for_more_and_errors_are_reported() {
    let mut sh = Shell::new();
    let mut h = Fake::default();
    for src in ["echo 'open", "echo \"open", "if true; then", "for x in a", "a &&", "a |", "echo $(", "{ echo", "case x in"] {
        assert_eq!(sh.run(&mut h, src), Err(Error::Incomplete), "{}", src);
    }
    assert!(h.screen.is_empty());
    for src in ["fi", "echo )", "sleep 1 &", "; ;"] { assert_eq!(sh.run(&mut h, src), Ok(2), "{}", src); }
    assert_eq!(sh.run_captured(&mut h, "upper; echo done", Some(b"in\n")), (0, b"IN\ndone\n".to_vec()));
}
