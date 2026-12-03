//! Batch and system commands of the DOS layer: set echo echo. rem pause if goto call exit cls ver date, and `exec`.
use super::engine;
use crate::cmd::{self, Command, Cx};
use crate::dos::{self, vol::{lookup, token}};
use crate::{klog_warn, out, version};
use nova_fs::path;

pub fn register() {
    cmd::register_all("dos", &[
        Command { name: "set", group: Some("Batch"), usage: "set [NAME[=value]]", help: "show / set environment variables", run: c_set },
        Command { name: "echo", group: Some("Batch"), usage: "echo <text>", help: "print text (%NAME% is expanded)", run: c_echo },
        Command { name: "echo.", group: None, usage: "", help: "", run: c_echodot },
        Command { name: "rem", group: Some("Batch"), usage: "rem <comment>", help: "comment line in batch files", run: c_rem },
        Command { name: "pause", group: Some("Batch"), usage: "pause", help: "wait for a key", run: c_pause },
        Command { name: "if", group: Some("Batch"), usage: "if [not] exist F cmd | if [not] A==B cmd", help: "conditional command", run: c_if },
        Command { name: "goto", group: Some("Batch"), usage: "goto :label", help: "jump to a label in a batch file", run: c_goto },
        Command { name: "call", group: Some("Batch"), usage: "call <batch> [args]", help: "run another batch file / command", run: c_call },
        Command { name: "exit", group: Some("Batch"), usage: "exit", help: "stop the current batch file (at the prompt: leave the kernel)", run: c_exit },
        Command { name: "cls", group: Some("System"), usage: "cls", help: "clear the screen", run: c_cls },
        Command { name: "ver", group: Some("System"), usage: "ver", help: "show the Nova version", run: c_ver },
        Command { name: "date", group: Some("System"), usage: "date", help: "show the current date", run: c_date },
    ]);
    cmd::register_all("exec", &[
        Command { name: "exec", group: Some("Programs"), usage: "exec <program.efi> [args]", help: "run a native ARM64 UEFI program (or just type its name)", run: c_exec },
    ]);
}

fn c_set(cx: &mut Cx, args: &str) {
    let a = args.trim_start();
    if a.is_empty() { for (k, v) in dos::environ() { out!(cx.io, "{}={}\n", k, v); } return; }
    let Some((k, v)) = a.split_once('=') else {
        match dos::getenv(a) { Some(v) => out!(cx.io, "{}={}\n", a, v), None => { out!(cx.io, "Environment variable not defined: {}\n", a); cx.status = 1; } }
        return;
    };
    if !dos::setenv(k, v) { cx.io.write_str("Out of environment space\n"); cx.status = 1; }
}

fn c_echo(cx: &mut Cx, a: &str) {
    if !(engine::in_batch() && (a.eq_ignore_ascii_case("off") || a.eq_ignore_ascii_case("on"))) { out!(cx.io, "{}\n", a); }
}
fn c_echodot(cx: &mut Cx, a: &str) { out!(cx.io, "{}\n", a); }
fn c_rem(_: &mut Cx, _: &str) {}

fn c_pause(cx: &mut Cx, _: &str) { cx.io.write_str("Press any key to continue . . ."); cx.io.read_key(); cx.io.write_str("\n"); }

fn c_call(cx: &mut Cx, a: &str) { engine::exec_cmd(cx, a); }

fn c_exit(_: &mut Cx, _: &str) {
    if engine::in_batch() { engine::abort_batch(); } else { crate::shell::request_exit(); }
}

fn c_goto(cx: &mut Cx, a: &str) {
    if !engine::in_batch() { cx.io.write_str("goto only works inside a batch file\n"); cx.status = 1; return; }
    let l = a.trim_start();
    let l = l.strip_prefix(':').unwrap_or(l);
    engine::request_goto(l.split([' ', '\t']).next().unwrap_or(""));
}

/// `if [not] exist FILE cmd` and `if [not] A==B cmd`.
fn c_if(cx: &mut Cx, args: &str) {
    let mut a = args.trim_start();
    let mut neg = false;
    if a.len() > 3 && a[..3].eq_ignore_ascii_case("not") && a.as_bytes()[3] == b' ' { neg = true; a = a[3..].trim_start(); }
    let (cond, rest) = if a.len() > 5 && a[..5].eq_ignore_ascii_case("exist") && a.as_bytes()[5] == b' ' {
        let (name, rest) = token(&a[5..]);
        (lookup(cx.fs, name).is_some(), rest)
    } else {
        let Some(eq) = a.find("==") else { cx.io.write_str("Syntax: if [not] exist FILE cmd | if [not] A==B cmd\n"); cx.status = 1; return };
        let (l, (r, rest)) = (a[..eq].trim_end_matches(' '), token(&a[eq + 2..]));
        (l == r, rest)
    };
    if cond != neg && !rest.is_empty() { engine::exec_cmd(cx, rest); }
}

fn c_cls(cx: &mut Cx, _: &str) { if !cx.io.capturing() { cx.io.clear(); } }

fn c_ver(cx: &mut Cx, _: &str) {
    out!(cx.io, "Nova [Version {}, arm64]  ({} prompts, git {})\n", version::string(), version::PROMPTS, version::GIT);
}

/// Day of week for a date (Zeller), 0 = Saturday.
pub fn weekday(y: u32, mo: u32, d: u32) -> usize {
    let (yy, m2) = if mo < 3 { (y - 1, mo + 12) } else { (y, mo) };
    ((d + 13 * (m2 + 1) / 5 + yy % 100 + yy % 100 / 4 + yy / 100 / 4 + 5 * (yy / 100)) % 7) as usize
}

fn c_date(cx: &mut Cx, _: &str) {
    let Some((y, mo, d, ..)) = crate::platform::now() else { cx.io.write_str("Date unavailable\n"); cx.status = 1; return };
    let dn = ["Sat", "Sun", "Mon", "Tue", "Wed", "Thu", "Fri"];
    out!(cx.io, "Current date is {} {}-{:02}-{:02}\n", dn[weekday(y, mo, d)], y, mo, d);
}

/// `exec <program[.efi]> [args]`: the file in the cwd (`.efi` optional), no PATH search.
fn c_exec(cx: &mut Cx, args: &str) {
    let (name, rest) = token(args);
    if name.is_empty() { cx.io.write_str("usage: exec <program[.efi]> [arguments]\n"); cx.status = 1; return; }
    let mut found = lookup(cx.fs, name).filter(|f| !f.is_dir);
    if found.is_none() && !path::ends_with_ci(name, ".efi") { found = lookup(cx.fs, &alloc::format!("{}.efi", name)).filter(|f| !f.is_dir); }
    let Some(f) = found else {
        cx.status = 127;
        klog_warn!(crate::klog::Fac::Exec, "no such program: {}", name);
        cx.io.write_str("no such program\n");
        return;
    };
    engine::run_native(cx, &f.abs, rest);
}

#[cfg(test)]
mod tests {
    #[test]
    fn zeller() {
        assert_eq!(super::weekday(2026, 11, 28), 0);          // Saturday
        assert_eq!(super::weekday(2024, 2, 29), 5);           // Thursday
        assert_eq!(super::weekday(2000, 1, 1), 0);
    }
}
