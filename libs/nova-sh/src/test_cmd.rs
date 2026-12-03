//! `test` and `[`.
use crate::Host;
use alloc::string::{String, ToString};

/// 0 true, 1 false; Err for a bad expression.
pub fn test<H: Host>(h: &mut H, a: &[String]) -> Result<i32, String> { Ok(if eval(h, a)? { 0 } else { 1 }) }

fn eval<H: Host>(h: &mut H, a: &[String]) -> Result<bool, String> {
    // -o binds loosest, then -a
    for (op, any) in [("-o", true), ("-a", false)] {
        if let Some(i) = a.iter().position(|x| x == op).filter(|&i| i > 0 && i + 1 < a.len()) {
            let (l, r) = (eval(h, &a[..i])?, eval(h, &a[i + 1..])?);
            return Ok(if any { l || r } else { l && r });
        }
    }
    let number = |s: &String| s.trim().parse::<i64>().map_err(|_| "integer expected".to_string());
    Ok(match a {
        [] => false,
        [s] => !s.is_empty(),
        [not, rest @ ..] if not == "!" => !eval(h, rest)?,
        [op, p] => match op.as_str() {
            "-n" => !p.is_empty(), "-z" => p.is_empty(),
            "-e" => h.stat(p).is_some(), "-f" => h.stat(p).is_some_and(|s| !s.0), "-d" => h.stat(p).is_some_and(|s| s.0),
            "-s" => h.stat(p).is_some_and(|s| s.1 > 0),
            _ => return Err("unknown test".to_string()),
        },
        [l, op, r] => match op.as_str() {
            "=" | "==" => l == r, "!=" => l != r,
            "-eq" => number(l)? == number(r)?, "-ne" => number(l)? != number(r)?, "-lt" => number(l)? < number(r)?,
            "-le" => number(l)? <= number(r)?, "-gt" => number(l)? > number(r)?, "-ge" => number(l)? >= number(r)?,
            _ => return Err("unknown test".to_string()),
        },
        _ => return Err("too many arguments".to_string()),
    })
}
