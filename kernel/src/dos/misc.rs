//! System commands: cls ver date, and `exec`.
use super::engine;
use crate::cmd::{self, Command, Cx};
use crate::dos::vol::{lookup, token};
use crate::{klog_warn, out, version};
use nova_fs::path;

pub fn register() {
    cmd::register_all("dos", &[
        Command { name: "cls", group: Some("System"), usage: "cls", help: "clear the screen", run: c_cls },
        Command { name: "ver", group: Some("System"), usage: "ver", help: "show the Nova version", run: c_ver },
        Command { name: "date", group: Some("System"), usage: "date", help: "show the current date", run: c_date },
    ]);
    cmd::register_all("exec", &[
        Command { name: "exec", group: Some("Programs"), usage: "exec <program.efi> [args]", help: "run a native ARM64 UEFI program (or just type its name)", run: c_exec },
    ]);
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
