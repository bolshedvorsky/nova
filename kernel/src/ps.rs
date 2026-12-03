//! `ps`: the programs that are running. At the console prompt that is only the kernel; in the desktop's Command Prompt it
//! shows every window's program too.
use crate::cmd::{self, Command, Cx};
use crate::global::Global;
use crate::{interrupt, out, platform, reclaim, registry};
use alloc::string::String;
use alloc::vec::Vec;

/// `task`: the desktop client slot it runs in (-1: none).
struct Running { image: usize, pid: u32, name: String, start: u64, task: i32 }
struct Table { list: Vec<Running>, next: u32 }
static TABLE: Global<Table> = Global::new(Table { list: Vec::new(), next: 1 });

/// A program image is about to start.
pub fn started(image: usize, command_line: &str, task: i32) {
    let (name, start) = (String::from(command_line), platform::ms64());
    TABLE.with(|t| { let pid = t.next; t.next += 1; t.list.push(Running { image, pid, name, start, task }); });
}
/// It returned (or was ended).
pub fn ended(image: usize) { TABLE.with(|t| if let Some(i) = t.list.iter().rposition(|r| r.image == image) { t.list.remove(i); }); }

/// Seconds as m:ss.
fn clock(ms: u64) -> String { alloc::format!("{}:{:02}", ms / 60_000, ms / 1000 % 60) }

fn c_ps(cx: &mut Cx, _: &str) {
    let now = platform::ms64();
    // copied first: nothing may be borrowed while printing
    let rows: Vec<(usize, u32, String, u64)> = TABLE.with(|t| t.list.iter().map(|r| (r.image, r.pid, r.name.clone(), now.saturating_sub(r.start))).collect());
    out!(cx.io, "{:>4}  {:>6}  {:>8}  {:<7} {}\n", "PID", "TIME", "MEMORY", "KIND", "COMMAND");
    out!(cx.io, "{:>4}  {:>6}  {:>8}  {:<7} {}\n", 0, clock(now), "-", "kernel", "nova");
    for (image, pid, name, ms) in rows {
        let kind = if interrupt::is_protected(image) { "desktop" } else { "program" };
        out!(cx.io, "{:>4}  {:>6}  {:>6}KB  {:<7} {}\n", pid, clock(ms), reclaim::held_bytes(image).div_ceil(1024), kind, name);
    }
    if registry::lookup("desktop").is_some() { out!(cx.io, "resident: /bin/desktop (the window system)\n"); }
}

/// End the records of one image and give back what it held (it will never run again).
#[cfg(target_os = "uefi")]
pub fn abandon(image: usize) {
    crate::reclaim::release(image, true);
    crate::fault::leave(image);
    interrupt::leave(image);
    ended(image);
}

/// (image, task) of a process id.
fn find(pid: u32) -> Option<(usize, i32)> { TABLE.with(|t| t.list.iter().find(|r| r.pid == pid).map(|r| (r.image, r.task))) }

fn c_kill(cx: &mut Cx, args: &str) {
    let mut status = 0;
    let mut any = false;
    for a in args.split_whitespace() {
        any = true;
        let why = match a.parse::<u32>().ok().map(|p| (p, find(p))) {
            None => "not a process id",
            Some((0, _)) => "the kernel cannot be killed",
            Some((_, None)) => "no such process",
            Some((_, Some((image, task)))) => if end(image, task) { continue } else { "cannot be killed (only another desktop program can)" },
        };
        out!(cx.io, "kill: {}: {}\n", a, why);
        status = 1;
    }
    if !any { out!(cx.io, "usage: kill pid...\n"); status = 2; }
    cx.status = status;
}

/// End a desktop client, with whatever it is running. Images and stacks stay: the firmware only lets the newest exit.
#[cfg(target_os = "uefi")]
fn end(_: usize, task: i32) -> bool {
    if task < 0 || !crate::gui::host::kill_task(task) { return false; }
    let all: Vec<usize> = TABLE.with(|t| t.list.iter().filter(|r| r.task == task).map(|r| r.image).collect());
    for image in all { abandon(image); }
    crate::turn::forget(task);
    crate::klog_info!(crate::klog::Fac::Exec, "process killed");
    true
}
#[cfg(not(target_os = "uefi"))]
fn end(image: usize, task: i32) -> bool { if task < 0 { return false; } ended(image); true }

pub fn register_command() {
    cmd::register_all("core", &[
        Command { name: "ps", group: Some("System"), usage: "ps", help: "list the running programs", run: c_ps },
        Command { name: "kill", group: Some("System"), usage: "kill pid...", help: "end a desktop program (see ps)", run: c_kill },
    ]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::testing::TestIo;
    use crate::memfs::MemFs;
    #[test]
    fn lists_what_runs_until_it_ends() {
        assert_eq!(clock(61_500), "1:01");
        started(7, "calc", 0);
        started(8, "ls -l", -1);
        let (mut io, mut fs) = (TestIo::new(), MemFs::new());
        c_ps(&mut Cx { io: &mut io, fs: &mut fs, status: 0 }, "");
        assert!(io.out.contains("calc") && io.out.contains("ls -l") && io.out.contains("nova"), "{}", io.out);
        let pid = |image| TABLE.with(|t| t.list.iter().find(|r| r.image == image).unwrap().pid);
        let (client, other) = (pid(7), pid(8));
        io.out.clear();
        c_kill(&mut Cx { io: &mut io, fs: &mut fs, status: 0 }, &alloc::format!("0 x 999 {other} {client}"));
        assert_eq!(io.out.lines().count(), 4, "{}", io.out);
        assert!(find(client).is_none() && find(other).is_some());
        ended(8);
        io.out.clear();
        c_ps(&mut Cx { io: &mut io, fs: &mut fs, status: 0 }, "");
        assert!(!io.out.contains("calc"), "{}", io.out);
    }
}
