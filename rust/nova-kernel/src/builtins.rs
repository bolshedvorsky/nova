//! The built-in commands of the skeleton: just enough to use the machine. `ver`, `about`, `help`, `cls`, `log`,
//! `exit`/`reboot`/`shutdown`, and the TEMPORARY `cd`/`dir`/`type` written against the `nova_fs::Fs` trait (the firmware
//! file protocol today; phase 5 replaces them by the DOS layer on the RAM store: `dos.rs`, `store.rs`).
//! Add a command: see docs/KERNEL.md.
use crate::cmd::{self, Command, Cx};
use crate::{dos, out, platform, version};
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::path;

const MODULE: &str = "core";

pub const COMMANDS: &[Command] = &[
    Command { name: "help", group: Some("System"), usage: "help [command]", help: "list commands, or explain one", run: c_help },
    Command { name: "ver", group: Some("System"), usage: "ver", help: "show the Nova version", run: c_ver },
    Command { name: "about", group: Some("System"), usage: "about", help: "about Nova", run: c_about },
    Command { name: "cls", group: Some("System"), usage: "cls", help: "clear the screen", run: c_cls },
    Command { name: "clear", group: None, usage: "", help: "", run: c_cls },
    Command { name: "reboot", group: Some("System"), usage: "reboot", help: "restart the machine", run: c_reboot },
    Command { name: "shutdown", group: Some("System"), usage: "shutdown", help: "power off", run: c_shutdown },
    Command { name: "exit", group: Some("System"), usage: "exit", help: "leave the kernel (back to the firmware)", run: c_exit },
    // TEMPORARY (phase 5 replaces them): directory commands straight on the firmware file protocol
    Command { name: "cd", group: Some("Files"), usage: "cd [directory]", help: "show or change the current directory", run: c_cd },
    Command { name: "dir", group: Some("Files"), usage: "dir [directory]", help: "list a directory", run: c_dir },
    Command { name: "type", group: Some("Files"), usage: "type <file>", help: "show a text file", run: c_type },
];

/// Register the core commands and `log`.
pub fn register() {
    cmd::register_all(MODULE, COMMANDS);
    crate::logcmd::register();
}

fn c_ver(cx: &mut Cx, _: &str) { out!(cx.io, "Nova {} (git {})\n", version::string(), version::GIT); }
fn c_about(cx: &mut Cx, _: &str) {
    out!(cx.io, "Nova {}: a tiny hobby OS. Kernel in Rust (skeleton), boots via UEFI on ARM64.\nBuilt from git {} after {} prompts (see docs/PROMPTS.md).\n",
         version::string(), version::GIT, version::PROMPTS);
}
fn c_cls(_cx: &mut Cx, _: &str) {
    #[cfg(target_os = "uefi")]
    crate::console::clear();
    #[cfg(not(target_os = "uefi"))]
    _cx.io.write_str("\u{c}");
}
fn c_reboot(cx: &mut Cx, _: &str) { let _ = cx; crate::klog_info!(crate::klog::Fac::Kernel, "reboot"); platform::reset(platform::Reset::Cold); }
fn c_shutdown(cx: &mut Cx, _: &str) { let _ = cx; crate::klog_info!(crate::klog::Fac::Kernel, "shutdown"); platform::reset(platform::Reset::Shutdown); }
fn c_exit(_: &mut Cx, _: &str) { crate::klog_info!(crate::klog::Fac::Kernel, "exit requested"); crate::shell::request_exit(); }

fn c_help(cx: &mut Cx, args: &str) {
    let all = cmd::REGISTRY.with(|r| r.all());
    let w = args.split_whitespace().next().unwrap_or("");
    if !w.is_empty() {
        match all.iter().find(|(c, _)| c.name.eq_ignore_ascii_case(w)) {
            None => out!(cx.io, "No such command: {}\n", w),
            Some((c, module)) => out!(cx.io, "usage:  {}\n        {}\nmodule: {}\n", if c.usage.is_empty() { c.name } else { c.usage }, if c.help.is_empty() { "(alias)" } else { c.help }, module),
        }
        return;
    }
    out!(cx.io, "Nova commands (case-insensitive; Up/Down recall history; 'help <cmd>' for details)\n");
    let mut groups: Vec<&str> = Vec::new();
    for (c, _) in &all { if let Some(g) = c.group { if !groups.contains(&g) { groups.push(g); } } }
    for g in groups {
        cx.io.set_color(0x0B); out!(cx.io, "\n{}\n", g); cx.io.reset_color();
        for (c, _) in all.iter().filter(|(c, _)| c.group == Some(g)) { out!(cx.io, "  {:<38} {}\n", c.usage, c.help); }
    }
    out!(cx.io, "\nPrograms in /apps run by name (the .efi extension is optional), e.g. nc, edit, hello.\n");
}

fn resolve(arg: &str) -> Option<String> { path::normalize(&dos::cwd(), arg.trim_matches('"'), 260) }

fn c_cd(cx: &mut Cx, args: &str) {
    let a = args.trim();
    if a.is_empty() { out!(cx.io, "{}\n", dos::cwd()); return; }
    match resolve(a) {
        Some(p) if cx.fs.stat(&p).is_ok_and(|s| s.is_dir) => dos::set_cwd(&p),
        _ => { out!(cx.io, "Directory not found - {}\n", a); cx.status = 1; }
    }
}

fn c_dir(cx: &mut Cx, args: &str) {
    let a = args.trim();
    let Some(p) = resolve(if a.is_empty() { "." } else { a }) else { out!(cx.io, "Path too long\n"); cx.status = 1; return };
    let st = match cx.fs.stat(&p) { Ok(s) => s, Err(_) => { out!(cx.io, "File not found - {}\n", if a.is_empty() { "." } else { a }); cx.status = 1; return } };
    if !st.is_dir { out!(cx.io, "{:<24}{:>10}\n", path::base_of(&p), st.size); return; }
    let Ok(mut list) = cx.fs.list(&p, 512) else { out!(cx.io, "cannot read {}\n", p); cx.status = 1; return };
    list.sort_by(|x, y| y.is_dir.cmp(&x.is_dir).then(path::cmp_ci(&x.name, &y.name)));
    out!(cx.io, " Directory of {}\n\n", p);
    let (mut files, mut dirs) = (0, 0);
    for e in &list {
        if e.is_dir { dirs += 1; out!(cx.io, "{:<24}{:>10}\n", e.name, "<DIR>"); } else { files += 1; out!(cx.io, "{:<24}{:>10}\n", e.name, e.size); }
    }
    out!(cx.io, "\n  {} file(s), {} dir(s)\n", files, dirs);
}

fn c_type(cx: &mut Cx, args: &str) {
    let a = args.trim();
    if a.is_empty() { out!(cx.io, "usage: type <file>\n"); cx.status = 1; return; }
    let Some(p) = resolve(a) else { out!(cx.io, "Path too long\n"); cx.status = 1; return };
    match nova_fs::read_file(&mut *cx.fs, &p, 1 << 20) {
        Ok(bytes) => { cx.io.write_str(&String::from_utf8_lossy(&bytes)); }
        Err(_) => { out!(cx.io, "File not found - {}\n", a); cx.status = 1; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::testing::TestIo;
    use crate::shell::run_line;
    use std::fs;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(alloc::format!("nova-kernel-test-{}-{}", name, std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("apps/sub")).unwrap();
        fs::write(d.join("hello.txt"), "line one\nline two\n").unwrap();
        fs::write(d.join("apps/run.efi"), [0u8; 10]).unwrap();
        d
    }

    #[test]
    fn cd_dir_type_on_a_host_directory() {
        let _g = crate::dos::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        register();
        let root = tmp("shell");
        let mut fsx = nova_fs::std_fs::StdFs::new(&root, "/");
        let mut io = TestIo::new();
        dos::set_cwd("/");
        let mut run = |line: &str| { let mut cx = Cx { io: &mut io, fs: &mut fsx, status: 0 }; run_line(&mut cx, line) };
        assert_eq!(run("dir"), 0);
        assert_eq!(run("CD apps"), 0);
        assert_eq!(dos::cwd(), "/apps");
        assert_eq!(run("dir"), 0);
        assert_eq!(run("cd .."), 0);
        assert_eq!(run("cd nothere"), 1);
        assert_eq!(dos::cwd(), "/");
        assert_eq!(run("type hello.txt"), 0);
        assert_eq!(run("type missing.txt"), 1);
        assert_eq!(run("cd hello.txt"), 1);                      // a file is not a directory
        let out = io.out.clone();
        assert!(out.contains(" Directory of /\n"), "{out}");
        assert!(out.contains(&alloc::format!("{:<24}{:>10}\n", "apps", "<DIR>")), "{out}");
        assert!(out.contains(&alloc::format!("{:<24}{:>10}\n", "hello.txt", 18)), "{out}");
        assert!(out.contains("  1 file(s), 1 dir(s)"), "{out}");
        assert!(out.contains(&alloc::format!("{:<24}{:>10}\n", "run.efi", 10)) && out.contains(&alloc::format!("{:<24}{:>10}\n", "sub", "<DIR>")), "{out}");
        assert!(out.contains("line one\nline two\n") && out.contains("File not found - missing.txt\n"), "{out}");
        assert!(out.contains("Directory not found - nothere\n"));
        dos::set_cwd("/");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn help_ver_about() {
        let _g = crate::dos::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        register();
        let root = tmp("help");
        let mut fsx = nova_fs::std_fs::StdFs::new(&root, "/");
        let mut io = TestIo::new();
        let mut run = |line: &str| { let mut cx = Cx { io: &mut io, fs: &mut fsx, status: 0 }; run_line(&mut cx, line) };
        run("ver"); run("help"); run("help DIR"); run("help zzz");
        let out = io.out.clone();
        assert!(out.contains(&alloc::format!("Nova {} (git ", version::string())));
        assert!(out.contains("  cd [directory]") && out.contains("log [-n N]"), "{out}");
        assert!(out.contains("usage:  dir [directory]\n        list a directory\nmodule: core\n"), "{out}");
        assert!(out.contains("No such command: zzz"));
        let _ = fs::remove_dir_all(&root);
    }
}
