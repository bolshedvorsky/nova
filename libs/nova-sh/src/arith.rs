//! `$((...))`: integers with + - * / %, comparisons, && ||, unary - !, parentheses, and variable names.
use alloc::string::{String, ToString};

pub struct Arith<'a, 'f> { text: &'a [u8], at: usize, var: &'f mut dyn FnMut(&str) -> i64 }

const LEVELS: [&[&str]; 6] = [&["||"], &["&&"], &["==", "!="], &["<=", ">=", "<", ">"], &["+", "-"], &["*", "/", "%"]];

impl<'a, 'f> Arith<'a, 'f> {
    pub fn eval(text: &'a str, var: &'f mut dyn FnMut(&str) -> i64) -> Result<i64, String> {
        let mut a = Arith { text: text.as_bytes(), at: 0, var };
        let v = a.binary(0)?;
        a.space();
        if a.at < a.text.len() { return Err("bad arithmetic".to_string()); }
        Ok(v)
    }
    fn space(&mut self) { while self.text.get(self.at).is_some_and(|c| c.is_ascii_whitespace()) { self.at += 1; } }
    fn eat(&mut self, op: &str) -> bool { self.space(); if self.text[self.at..].starts_with(op.as_bytes()) { self.at += op.len(); true } else { false } }
    fn binary(&mut self, level: usize) -> Result<i64, String> {
        if level == LEVELS.len() { return self.unary(); }
        let mut v = self.binary(level + 1)?;
        'again: loop {
            for op in LEVELS[level] {
                if !self.eat(op) { continue; }
                let r = self.binary(level + 1)?;
                v = match *op {
                    "||" => (v != 0 || r != 0) as i64, "&&" => (v != 0 && r != 0) as i64,
                    "==" => (v == r) as i64, "!=" => (v != r) as i64,
                    "<=" => (v <= r) as i64, ">=" => (v >= r) as i64, "<" => (v < r) as i64, ">" => (v > r) as i64,
                    "+" => v.wrapping_add(r), "-" => v.wrapping_sub(r), "*" => v.wrapping_mul(r),
                    "/" => v.checked_div(r).ok_or("division by zero")?, _ => v.checked_rem(r).ok_or("division by zero")?,
                };
                continue 'again;
            }
            return Ok(v);
        }
    }
    fn unary(&mut self) -> Result<i64, String> {
        if self.eat("-") { return Ok(self.unary()?.wrapping_neg()); }
        if self.eat("!") { return Ok((self.unary()? == 0) as i64); }
        if self.eat("(") {
            let v = self.binary(0)?;
            if !self.eat(")") { return Err("missing )".to_string()); }
            return Ok(v);
        }
        self.eat("$");
        let start = self.at;
        while self.text.get(self.at).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') { self.at += 1; }
        let word = core::str::from_utf8(&self.text[start..self.at]).unwrap_or("");
        match word.chars().next() {
            None => Err("bad arithmetic".to_string()),
            Some(c) if c.is_ascii_digit() => word.parse().map_err(|_| "bad number".to_string()),
            Some(_) => Ok((self.var)(word)),
        }
    }
}
