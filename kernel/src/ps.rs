//! `ps`: the programs that are running. At the console prompt that is only the kernel; in the desktop's Command Prompt it
//! shows every window's program too.
use crate::cmd::{self, Command, Cx};
use crate::global::Global;
use crate::{interrupt, out, platform, reclaim, registry};
use alloc::string::String;
use alloc::vec::Vec;

struct Running { image: usize, pid: u32, name: String, start: u64 }
struct Table { list: Vec<Running>, next: u32 }
static TABLE: Global<Table> = Global::new(Table { list: Vec::new(), next: 1 });

/// A program image is about to start.
pub fn started(image: usize, command_line: &str) {
    let (name, start) = (String::from(command_line), platform::ms64());
    TABLE.with(|t| { let pid = t.next; t.next += 1; t.list.push(Running { image, pid, name, start }); });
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

pub fn register_command() {
    cmd::register_all("core", &[Command { name: "ps", group: Some("System"), usage: "ps", help: "list the running programs", run: c_ps }]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::testing::TestIo;
    use crate::memfs::MemFs;
    #[test]
    fn lists_what_runs_until_it_ends() {
        assert_eq!(clock(61_500), "1:01");
        started(7, "calc");
        started(8, "ls -l");
        let (mut io, mut fs) = (TestIo::new(), MemFs::new());
        c_ps(&mut Cx { io: &mut io, fs: &mut fs, status: 0 }, "");
        assert!(io.out.contains("calc") && io.out.contains("ls -l") && io.out.contains("nova"), "{}", io.out);
        ended(7); ended(8);
        io.out.clear();
        c_ps(&mut Cx { io: &mut io, fs: &mut fs, status: 0 }, "");
        assert!(!io.out.contains("calc"), "{}", io.out);
    }
}
