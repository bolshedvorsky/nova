//! Check counting and PASS/FAIL output (the posixtest style).
use alloc::format;
use alloc::string::String;

pub struct Tester<'a> {
    pub checks: usize,
    pub failed: usize,
    group: &'static str,
    group_failed: usize,
    say: &'a mut dyn FnMut(&str),
}

impl<'a> Tester<'a> {
    pub fn new(say: &'a mut dyn FnMut(&str)) -> Tester<'a> { Tester { checks: 0, failed: 0, group: "", group_failed: 0, say } }
    pub fn begin(&mut self, name: &'static str) { self.group = name; self.group_failed = 0; }
    pub fn end(&mut self) { let l = format!("{} {}\n", if self.group_failed > 0 { "FAIL" } else { "PASS" }, self.group); (self.say)(&l); }
    pub fn line(&mut self, s: &str) { (self.say)(s); }

    /// One check; `what` is the source text, `line` where it is.
    pub fn check(&mut self, ok: bool, what: &str, line: u32) {
        self.checks += 1;
        if !ok { self.fail(&format!("    FAIL line {}: {}\n", line, what)); }
    }
    /// Compare two values with Debug output on failure.
    pub fn check_eq<A: core::fmt::Debug + PartialEq<B>, B: core::fmt::Debug>(&mut self, got: A, want: B, what: &str, line: u32) {
        self.checks += 1;
        if got != want { self.fail(&format!("    FAIL line {}: {}: got {:?} want {:?}\n", line, what, got, want)); }
    }
    fn fail(&mut self, msg: &str) { self.failed += 1; self.group_failed += 1; (self.say)(msg); }

    /// Print the summary; returns the exit status.
    pub fn finish(&mut self) -> usize {
        let s: String = format!("\n{} checks, {} failed: {}\n", self.checks, self.failed, if self.failed > 0 { "FAILED" } else { "ALL PASSED" });
        (self.say)(&s);
        (self.failed > 0) as usize
    }
}

#[macro_export]
macro_rules! check { ($t:expr, $c:expr) => { $t.check($c, stringify!($c), line!()) }; }
#[macro_export]
macro_rules! check_eq { ($t:expr, $got:expr, $want:expr) => { $t.check_eq($got, $want, stringify!($got), line!()) }; }
