//! The "core" module: the kernel built-ins of the C kernel (src/kernel/kernel.c): help mods about time mem color clear
//! command reboot shutdown calc ed cat; `log` registers itself (`logcmd`). The DOS commands live in `dos`.
//! Add a command: see docs/KERNEL.md.
use crate::cmd::{self, Command, Cx};
use crate::dos::vol::{self, lookup, token};
use crate::{out, platform, version};
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::path;

const MODULE: &str = "core";
const CYAN: u8 = 0x0B;
const YELLOW: u8 = 0x0E;

pub const COMMANDS: &[Command] = &[
    Command { name: "help", group: Some("System"), usage: "help [command]", help: "list commands, or explain one", run: c_help },
    Command { name: "mods", group: Some("System"), usage: "mods", help: "list loaded modules", run: c_mods },
    Command { name: "about", group: Some("System"), usage: "about", help: "about Nova", run: c_about },
    Command { name: "time", group: Some("System"), usage: "time", help: "show the current date and time", run: c_time },
    Command { name: "mem", group: Some("System"), usage: "mem", help: "free / total memory", run: c_mem },
    Command { name: "color", group: Some("System"), usage: "color <bg><fg>", help: "set text colours, e.g. color 1f; none resets", run: c_color },
    Command { name: "clear", group: None, usage: "", help: "", run: c_clear },
    Command { name: "command", group: Some("System"), usage: "command", help: "start a nested command prompt (EXIT returns)", run: c_command },
    Command { name: "reboot", group: Some("System"), usage: "reboot", help: "restart the machine", run: c_reboot },
    Command { name: "shutdown", group: Some("System"), usage: "shutdown", help: "power off", run: c_shutdown },
    Command { name: "calc", group: Some("Tools"), usage: "calc a op b", help: "integer math: + - * / %", run: c_calc },
    Command { name: "ed", group: Some("Files"), usage: "ed [-a] <file>", help: "simple line editor; a single '.' line saves", run: c_ed },
    Command { name: "cat", group: Some("Files"), usage: "cat <file>", help: "show a file with line numbers", run: c_cat },
];

/// Register the core commands (`log` registers through `logcmd::register`, called by boot last, as in the C kernel).
pub fn register() { cmd::register_all(MODULE, COMMANDS); }

fn c_about(cx: &mut Cx, _: &str) {
    out!(cx.io, "Nova {}: a tiny hobby OS. Kernel in Rust, boots via UEFI on ARM64.\nBuilt from git {} after {} prompts (see docs/PROMPTS.md).\n",
         version::string(), version::GIT, version::PROMPTS);
}
fn c_clear(cx: &mut Cx, _: &str) { cx.io.clear(); }
fn c_reboot(cx: &mut Cx, _: &str) { let _ = cx; crate::store::sync(); crate::klog_info!(crate::klog::Fac::Kernel, "reboot"); platform::reset(platform::Reset::Cold); }
fn c_shutdown(cx: &mut Cx, _: &str) { let _ = cx; crate::store::sync(); crate::klog_info!(crate::klog::Fac::Kernel, "shutdown"); platform::reset(platform::Reset::Shutdown); }
fn c_command(cx: &mut Cx, _: &str) {
    cx.io.set_color(CYAN); cx.io.write_str("Nova command prompt - type EXIT to return.\n"); cx.io.reset_color();
    crate::shell::run_nested(cx);
}

// ---------------------------------------------------------------- help / mods
fn c_help(cx: &mut Cx, args: &str) {
    let all = cmd::REGISTRY.with(|r| r.all());
    let w: String = args.split_whitespace().next().unwrap_or("").chars().take(23).collect::<String>().to_ascii_lowercase();
    if !w.is_empty() {
        match all.iter().find(|(c, _)| c.name == w) {
            None => { out!(cx.io, "No such command: {}\n", w); cx.status = 1; }
            Some((c, module)) => out!(cx.io, "usage:  {}\n        {}\nmodule: {}\n", if c.usage.is_empty() { c.name } else { c.usage }, if c.help.is_empty() { "(alias)" } else { c.help }, module),
        }
        return;
    }
    out!(cx.io, "Nova commands (case-insensitive; Up/Down recall history; 'help <cmd>' for details)\n");
    let mut groups: Vec<&str> = Vec::new();
    for (c, _) in &all { if let Some(g) = c.group { if !groups.contains(&g) { groups.push(g); } } }
    for g in groups {
        cx.io.set_color(CYAN); out!(cx.io, "\n{}\n", g); cx.io.reset_color();
        for (c, _) in all.iter().filter(|(c, _)| c.group == Some(g)) { out!(cx.io, "  {:<38}{}\n", c.usage, c.help); }
    }
    cx.io.write_str("\nPipes and redirection: type big.txt | find /i main | sort     dir > list.txt\n\
                     Typing the name of a .bat or .c file runs it. autoexec.bat runs at boot.\n\
                     Programs in /bin run by name: edit, nano (editors), nc (file manager), hello, ...\n");
}

fn c_mods(cx: &mut Cx, _: &str) {
    for (name, desc, n) in cmd::REGISTRY.with(|r| r.module_counts()) { out!(cx.io, "  {:<8}{} cmds   {}\n", name, n, desc); }
}

// ---------------------------------------------------------------- time / mem / color
fn c_time(cx: &mut Cx, _: &str) {
    match platform::now() {
        Some((y, mo, d, h, mi, s)) => out!(cx.io, "{}-{:02}-{:02} {:02}:{:02}:{:02}\n", y, mo, d, h, mi, s),
        None => { cx.io.write_str("time unavailable\n"); cx.status = 1; }
    }
}

fn c_mem(cx: &mut Cx, _: &str) {
    match platform::memory() {
        Some((free, total)) => out!(cx.io, "free:  {} MiB\ntotal: {} MiB\n", free >> 20, total >> 20),
        None => { crate::klog_warn!(crate::klog::Fac::Kernel, "memory map unavailable"); cx.io.write_str("memory map unavailable\n"); cx.status = 1; }
    }
}

/// `color <bg><fg>`: two hex digits, background 0-7, different from the foreground; no argument resets to white on black.
fn c_color(cx: &mut Cx, args: &str) {
    let a = args.trim_start();
    let mut attr = 0x0F;
    if !a.is_empty() {
        let d: Vec<u32> = a.chars().take(2).map_while(|c| c.to_digit(16)).collect();
        if d.len() != 2 || d[0] > 7 || d[0] == d[1] {
            cx.io.write_str("usage: color <bg><fg>  e.g. color 1f (white on blue), color 0a (green on black)\n");
            cx.status = 1; return;
        }
        attr = (d[0] * 16 + d[1]) as u8;
    }
    cx.io.set_base_color(attr);
}

// ---------------------------------------------------------------- calc
fn parse_int(s: &str) -> Option<(i64, &str)> {
    let s = s.trim_start();
    let (neg, body) = match s.strip_prefix('-') { Some(r) => (true, r), None => (false, s) };
    let n = body.bytes().take_while(u8::is_ascii_digit).count();
    if n == 0 { return None; }
    let v = body[..n].bytes().fold(0i64, |v, c| v.wrapping_mul(10).wrapping_add((c - b'0') as i64));
    Some((if neg { v.wrapping_neg() } else { v }, &body[n..]))
}

fn c_calc(cx: &mut Cx, args: &str) {
    let usage = |cx: &mut Cx| { cx.io.write_str("usage: calc <int> <+|-|*|/|%> <int>\n"); cx.status = 1; };
    let Some((a, rest)) = parse_int(args) else { return usage(cx) };
    let rest = rest.trim_start();
    let Some(op) = rest.chars().next() else { return usage(cx) };
    let Some((b, _)) = parse_int(&rest[op.len_utf8()..]) else { return usage(cx) };
    let r = match op {
        '+' => a.wrapping_add(b), '-' => a.wrapping_sub(b), '*' => a.wrapping_mul(b),
        '/' | '%' if b == 0 => { cx.io.write_str("divide by zero\n"); cx.status = 1; return; }
        '/' => a.wrapping_div(b), '%' => a.wrapping_rem(b),
        _ => return usage(cx),
    };
    out!(cx.io, "{}\n", r);
}

// ---------------------------------------------------------------- ed / cat
fn c_ed(cx: &mut Cx, args: &str) {
    let (first, rest) = token(args);
    let append = first == "-a";
    let name = if append { token(rest).0 } else { first };
    if name.is_empty() { cx.io.write_str("usage: ed [-a] <file>\n"); cx.status = 1; return; }
    let Some(abs) = vol::abs(name) else { cx.io.write_str("cannot create file (bad name, missing directory, or disk full)\n"); cx.status = 1; return };
    let mut text = if append { vol::read_small(cx.fs, &abs).unwrap_or_default() } else { Vec::new() };
    if nova_fs::write_file(cx.fs, &abs, &text).is_err() { cx.io.write_str("cannot create file (bad name, missing directory, or disk full)\n"); cx.status = 1; return; }
    cx.io.set_color(YELLOW);
    out!(cx.io, "{} {}. Type lines; a single '.' on its own line saves and exits.\n", if append { "Appending" } else { "Writing" }, name);
    cx.io.reset_color();
    loop {
        let line = crate::lineedit::read_line(&mut *cx.io, None, 256);
        if line == "." { break; }
        text.extend_from_slice(line.as_bytes()); text.push(b'\n');
    }
    if nova_fs::write_file(cx.fs, &abs, &text).is_ok() { cx.io.write_str("saved to disk.\n"); }
    else { cx.io.set_color(YELLOW); cx.io.write_str("warning: could not save to disk (kept in RAM only)\n"); cx.io.reset_color(); cx.status = 1; }
}

fn c_cat(cx: &mut Cx, args: &str) {
    let (name, _) = token(args);
    let Some(f) = lookup(cx.fs, name) else { cx.io.write_str("no such file\n"); cx.status = 1; return };
    if f.is_dir { cx.io.write_str("is a directory\n"); cx.status = 1; return; }
    if f.big() { out!(cx.io, "File too large to display - {}\n", path::base_of(&f.abs)); cx.status = 1; return; }
    let data = vol::read_small(cx.fs, &f.abs).unwrap_or_default();
    let mut ln = 1;
    for chunk in data.split_inclusive(|&c| c == b'\n') {
        cx.io.set_color(CYAN); out!(cx.io, "{:>2}  ", ln); cx.io.reset_color();
        cx.io.write_str(&vol::text(chunk));
        ln += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn integer_parsing() {
        assert_eq!(parse_int("  -12 + 3"), Some((-12, " + 3")));
        assert_eq!(parse_int("x"), None);
        assert_eq!(parse_int("-"), None);
    }
}
