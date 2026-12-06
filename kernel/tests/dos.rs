//! The shell against its golden file (tests/cases/dos.in -> dos.expected; Unix tools run for real from coreutils-core) plus the
//! behaviour the Rust kernel adds: pipes into native programs, stdin for `run_command`, batch flow control, `%ERRORLEVEL%`,
//! `startup=`, PATH resolution, `help`/`mods`.
//!
//! The volume is a `MemFs` laid out like host_dos.c's store. The fake firmware runs programs by printing the line the C harness printed. The tests share the
//! shell session (a global), so they take `LOCK`.
use nova_kernel::cmd::Cx;
use nova_kernel::global::Global;
use nova_kernel::store::{Store, StoreFs};
use nova_kernel::dos::{self, RunRequest};
use nova_kernel::io::Io;
use nova_kernel::keys::Key;
use nova_kernel::memfs::MemFs;
use nova_kernel::{builtins, shell};
use std::cell::RefCell;
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());

/// Plain text console: no colour markers, `y` for every key, an 8 row screen like host_dos.c.
#[derive(Default)]
struct Plain { out: String, keys: Vec<Key>, capture: bool }
impl Io for Plain {
    fn write_str(&mut self, s: &str) { self.out.push_str(s); }
    fn set_color(&mut self, _: u8) {}
    fn reset_color(&mut self) {}
    fn key_poll(&mut self) -> Option<Key> { None }
    fn read_key(&mut self) -> Key { if self.keys.is_empty() { Key::ch('y') } else { self.keys.remove(0) } }
    fn sleep_ms(&mut self, _: u32) {}
    fn capturing(&self) -> bool { self.capture }
    fn size(&self) -> (usize, usize) { (80, 8) }
}

// ---- the fake firmware
/// What the programs received (command line, stdin), for the tests that look at it.
#[derive(Default)]
struct Seen { runs: Vec<(String, Option<Vec<u8>>)> }
thread_local! {
    static VOL: RefCell<Option<MemFs>> = const { RefCell::new(None) };
    static SEEN: RefCell<Seen> = RefCell::new(Seen::default());
    static STORE: RefCell<Option<&'static Global<Store>>> = const { RefCell::new(None) };
}

/// A utility of /bin run for real, on the volume (or on the RAM store when a test set one).
fn utility(io: &mut dyn Io, name: &str, req: &RunRequest) -> u64 {
    let args = nova_fs::args::parse_args(req.cmdline);
    let (mut mem, mut ram);
    let fs: &mut dyn nova_fs::Fs = match STORE.with(|s| *s.borrow()) {
        Some(store) => { ram = StoreFs::on(store, &dos::cwd()); &mut ram }
        None => { mem = VOL.with(|v| v.borrow().clone()).unwrap(); mem.set_cwd(&dos::cwd()); &mut mem }
    };
    let mut env = coreutils_core::Env { fs, stdin: req.input, out: Vec::new(), piped_out: io.capturing() };
    let status = coreutils_core::run(name, &args[1..], &mut env);
    io.write_str(&String::from_utf8_lossy(&env.out));
    if let Some(mem) = VOL.with(|v| v.borrow().clone()) { mem.set_cwd("/"); }
    status as u64
}

fn fake_runner(io: &mut dyn Io, req: &RunRequest) -> Result<u64, String> {
    SEEN.with(|s| s.borrow_mut().runs.push((req.cmdline.to_string(), req.input.map(|i| i.to_vec()))));
    if req.abs.ends_with("fail.efi") { return Err("not a valid ARM64 UEFI application (firmware status 0x8000000000000003)".into()); }
    if req.abs.ends_with("exit5.efi") { return Ok(5); }
    if req.abs.ends_with("echoin.efi") {                                 // echoes its stdin: a native program on the right of a pipe
        io.write_str(&String::from_utf8_lossy(req.input.unwrap_or(b"(no stdin)\n")));
        return Ok(0);
    }
    let base = req.abs.rsplit('/').next().unwrap();
    let tool = base.trim_end_matches(".efi");
    if req.abs.starts_with("/bin/") && coreutils_core::NAMES.contains(&tool) { return Ok(utility(io, tool, req)); }
    if req.size > nova_kernel::dos::vol::FILE_MAX {
        io.write_str(&format!("[native program from disk: {}, {} bytes, command line \"{}\"]\n", base, req.size, req.cmdline));
    } else {
        io.write_str(&format!("[native program: {} bytes, command line \"{}\"]\n", req.image.len(), req.cmdline));
    }
    Ok(0)
}

/// The store of tests/host_dos.c.
fn volume() -> MemFs {
    let fs = MemFs::new();
    fs.put("/hello.c", b"int main() {\n    prints(\"Hello!\\n\");\n    return 7;\n}\n");
    fs.put("/fib.c", b"int fib(int n) { if (n<2) return n; return fib(n-1)+fib(n-2); }\nint main() { print(fib(10)); return 0; }\n");
    fs.put_virtual("/huge.efi", 70_000_000);
    fs.mkdir("/apps");
    fs.put("/apps/run.efi", b"MZ-run");
    fs.put("/tool.efi", b"MZ-pretend-binary");
    fs.put("/notes.txt", b"pear\nApple\nfig\nbanana\n");
    fs.put("/loop.bat", b"@echo off\nset N=a\n:again\nif %N%==aaa goto done\necho N is %N%\nset N=%N%a\ngoto again\n:done\necho finished %1\n");
    let big: String = (0..12000).rev().map(|i| format!("row {:05}\n", i)).collect();
    fs.put("/big.txt", big.as_bytes());
    fs.mkdir("/bin");
    for n in coreutils_core::NAMES { fs.put(&format!("/bin/{n}.efi"), b"MZ"); }
    fs
}

/// A fresh machine: session reset, commands registered, runner installed. Returns the volume handle.
fn boot(fs: MemFs) -> MemFs {
    builtins::register();
    dos::register();
    dos::set_runner(fake_runner);
    dos::set_cwd("/");
    dos::import_environ(b"PATH=/apps;/bin\0\0");          // the scripts' own programs live in /apps, the tools in /bin
    dos::set_status(0);
    VOL.with(|v| *v.borrow_mut() = Some(fs.clone()));
    SEEN.with(|s| s.borrow_mut().runs.clear());
    fs
}

/// Run lines like the C harness: echo "> line", run it, collect the screen.
fn script(fs: &mut MemFs, io: &mut Plain, lines: &[&str]) {
    for l in lines {
        io.out.push_str(&format!("> {}\n", l));
        let mut cx = Cx { io, fs, status: 0 };
        shell::run_line(&mut cx, l);
    }
}
/// One line, returning (status, screen text of that line).
fn run(fs: &mut MemFs, line: &str) -> (i32, String) {
    let mut io = Plain::default();
    let st = { let mut cx = Cx { io: &mut io, fs, status: 0 }; shell::run_line(&mut cx, line) };
    (st, io.out)
}

#[test]
fn golden_shell_script() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut fs = boot(volume());
    let input = include_str!("../../tests/cases/dos.in");
    let mut io = Plain::default();
    let lines: Vec<&str> = input.lines().collect();
    script(&mut fs, &mut io, &lines);
    // the golden file was made by a build stamped "git test" with 0 prompts
    let expected = include_str!("../../tests/cases/dos.expected")
        .replace("Nova [Version 0.5.0, arm64]  (0 prompts, git test)",
                 &format!("Nova [Version {}, arm64]  ({} prompts, git {})", nova_kernel::version::string(), nova_kernel::version::PROMPTS, nova_kernel::version::GIT));
    if io.out != expected {
        let (a, b): (Vec<&str>, Vec<&str>) = (io.out.lines().collect(), expected.lines().collect());
        for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() { if x != y { panic!("first difference at line {}:\n  got:      {:?}\n  expected: {:?}", i + 1, x, y); } }
        panic!("length differs: got {} lines, expected {}", a.len(), b.len());
    }
}

#[test]
fn services_run_commands_in_a_shell_of_their_own() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut fs = boot(volume());
    let mut io = Plain::default();
    let mut cx = Cx { io: &mut io, fs: &mut fs, status: 0 };
    shell::run_line(&mut cx, "export FOO=bar");
    assert_eq!(dos::environ_block(), b"PATH=/apps;/bin\0FOO=bar\0\0");
    let (st, out) = dos::run_ex(&mut cx, "echo $FOO", None, true);
    assert_eq!((st, out.as_slice()), (0, &b"bar\n"[..]));
    let (_, out) = dos::run_ex(&mut cx, "sort", Some(b"pear\napple\nfig\n"), true);
    assert_eq!(out, b"apple\nfig\npear\n");
    let (st, out) = dos::run_ex(&mut cx, "no_such_command", None, true);
    assert_eq!((st, out.as_slice()), (127, &b"sh: no_such_command: not found\n"[..]));
    assert_eq!(dos::run_ex(&mut cx, "tool", None, true).0, 0);
    dos::run_ex(&mut cx, "echo to-file> svc.txt", None, false);
    assert_eq!(dos::run_ex(&mut cx, "cat svc.txt", None, true).1, b"to-file\n");
    let (st, none) = dos::run_ex(&mut cx, "echo visible; exit 3", None, false);
    assert!(st == 3 && none.is_empty() && !shell::exit_requested());          // exit ends that command, not the system
    assert!(io.out.ends_with("visible\n"));
}

#[test]
fn pipes_and_statuses_with_programs() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut fs = boot(volume());
    fs.put("/apps/echoin.efi", b"MZ"); fs.put("/apps/exit5.efi", b"MZ"); fs.put("/apps/fail.efi", b"MZ");
    assert_eq!(run(&mut fs, "cat notes.txt | grep -i an | echoin"), (0, "banana\n".to_string()));
    SEEN.with(|s| assert_eq!(s.borrow().runs.last().unwrap().1.as_deref(), Some(&b"banana\n"[..])));
    run(&mut fs, "tool y > out.txt");
    assert_eq!(fs.text("/out.txt").unwrap(), "[native program: 17 bytes, command line \"tool.efi y\"]\n");
    assert_eq!(run(&mut fs, "tool 'two words' $HOME_UNSET \"\"").1, "[native program: 17 bytes, command line \"tool.efi \"two words\" \"\"\"]\n");
    assert_eq!(run(&mut fs, "exit5").0, 5);
    assert_eq!(run(&mut fs, "echo level $?").1, "level 5\n");
    assert_eq!(run(&mut fs, "echo level $?").1, "level 0\n");
    let (st, out) = run(&mut fs, "fail");
    assert!(st == 126 && out.starts_with("cannot start program: not a valid ARM64 UEFI application"), "{out}");
    assert_eq!(run(&mut fs, "cat missing.txt").0, 1);
    assert_eq!(run(&mut fs, "exit5 || echo no").1, "no\n");
    assert_eq!(run(&mut fs, "exec nothere").0, 127);
}

#[test]
fn path_resolution_order() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut fs = boot(volume());
    fs.mkdir("/bin"); fs.mkdir("/work"); dos::import_environ(b"\0\0");      // the default PATH
    fs.put("/apps/hi.efi", b"B"); fs.put("/bin/hi.efi", b"AAA"); fs.put("/work/hi.efi", b"WW");
    assert!(run(&mut fs, "hi").1.contains("3 bytes"), "default PATH is /bin");
    run(&mut fs, "PATH='/apps;/bin'");
    assert!(run(&mut fs, "HI").1.contains("1 bytes"), "PATH order, case-insensitive like the volume");
    run(&mut fs, "cd work");
    assert!(run(&mut fs, "hi").1.contains("2 bytes"), "the cwd comes before PATH");
    assert!(run(&mut fs, "../apps/hi").1.contains("1 bytes"), "a name with a path is not searched");
    assert!(run(&mut fs, "apps/hi").1.contains("not found"));
}

#[test]
fn scripts_run_from_files() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut fs = boot(volume());
    fs.put("/a.sh", b"#!/bin/sh\r\necho args: $1 $2 zero=$0\r\nif [ -f notes.txt ]; then\r\n  echo have notes\r\nfi\r\nsh b.sh inner\r\nexit 2\r\necho never\r\n");
    fs.put("/b.sh", b"echo in b $1.\n");
    assert_eq!(run(&mut fs, "a.sh x y"), (2, "args: x y zero=a.sh\nhave notes\nin b inner.\n".to_string()));
    assert!(!shell::exit_requested());
    assert_eq!(run(&mut fs, "greet() { echo hi $1; }").0, 0);
    assert_eq!(run(&mut fs, "greet there").1, "hi there\n");               // functions stay with the prompt's shell
    assert_eq!(run(&mut fs, "cd apps; cd; echo $?").1, "0\n");
}

#[test]
fn unfinished_commands_are_reported_as_such() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut fs = boot(volume());
    let mut io = Plain::default();
    let mut cx = Cx { io: &mut io, fs: &mut fs, status: 0 };
    assert_eq!(dos::try_execute(&mut cx, "for i in 1 2; do"), None);
    assert_eq!(dos::try_execute(&mut cx, "for i in 1 2; do\necho $i\ndone"), Some(0));
    assert_eq!(io.out, "1\n2\n");
}

#[test]
fn profile_and_startup_commands() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut fs = boot(volume());
    let mut io = Plain::default();
    dos::profile(&mut Cx { io: &mut io, fs: &mut fs, status: 0 });          // no profile: nothing happens
    assert_eq!(io.out, "");
    fs.mkdir("/etc"); fs.put("/etc/profile", b"BOOTED=yes\necho profile ran\n");
    {
        let mut cx = Cx { io: &mut io, fs: &mut fs, status: 0 };
        dos::profile(&mut cx);
        dos::run_startup(&mut cx, "theme=blue\nstartup=echo startup $BOOTED\n");
        dos::run_startup(&mut cx, "startup=none\n");
        dos::run_startup(&mut cx, "loglevel=info\n");
    }
    assert_eq!(io.out, "profile ran\nstartup yes\n");
}

#[test]
fn help_mods_and_core_commands() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut fs = boot(volume());
    let help = run(&mut fs, "help").1;
    assert!(help.starts_with("Nova commands (case-insensitive; Up/Down recall history; 'help <cmd>' for details)\n\nSystem\n"), "{help}");
    let row = |u: &str, h: &str| format!("  {:<38}{}\n", u, h);          // the C help: usage padded to 38, no gap after longer ones
    for line in [row("help [command]", "list commands, or explain one"), row("cd [directory]", "change the current directory (no argument: home)"),
                 row("more [file]", "show text a page at a time"),
                 row("exec <program.efi> [args]", "run a native ARM64 UEFI program (or just type its name)")] {
        assert!(help.contains(&line), "missing {line:?} in\n{help}");
    }
    assert!(help.ends_with("Programs in /bin run by name: edit, nano (editors), hello, ...\nman: every command and program with its options (man -k word searches; Nova menu > Manual)\n"));
    assert_eq!(run(&mut fs, "help CD").1, "usage:  cd [directory]\n        change the current directory (no argument: home)\nmodule: dos\n");
    assert_eq!(run(&mut fs, "help zzz").1, "No such command: zzz\n");
    let mods = run(&mut fs, "mods").1;
    assert!(mods.starts_with("  core    12 cmds   kernel built-ins: help, ed, color, calc, system control\n  dos     "), "{mods}");
    assert!(mods.contains("  exec    1 cmds   run native ARM64 programs (.efi)\n"), "{mods}");
    // calc, time, ed, cat, color, ver
    assert_eq!(run(&mut fs, "calc 6 '*' -7").1, "-42\n");
    assert_eq!(run(&mut fs, "calc 7 / 0").1, "divide by zero\n");
    assert_eq!(run(&mut fs, "calc 1 ? 2").1, "usage: calc <int> <+|-|*|/|%> <int>\n");
    assert_eq!(run(&mut fs, "time").1, "2026-11-28 12:00:00\n");
    let mut io = Plain::default();
    io.keys = "one\r.\r".chars().map(|c| if c == '\r' { Key::ch('\r') } else { Key::ch(c) }).collect();
    { let mut cx = Cx { io: &mut io, fs: &mut fs, status: 0 }; shell::run_line(&mut cx, "ed note.txt"); }
    assert!(io.out.starts_with("Writing note.txt. Type lines; a single '.' on its own line saves and exits.\none\n.\nsaved to disk.\n"), "{}", io.out);
    assert_eq!(fs.text("/note.txt").unwrap(), "one\n");
    assert_eq!(run(&mut fs, "cat note.txt").1, "one\n");
    assert_eq!(run(&mut fs, "cat nothing").1, "cat: nothing: no such file\n");
    assert!(run(&mut fs, "color 11").1.starts_with("usage: color"));
    assert_eq!(run(&mut fs, "ver").1.lines().count(), 1);
}

/// The same golden script on the real RAM store (`StoreFs`), not only on `MemFs`: the commands must not care which `Fs`
/// sits behind `Cx`. The store has no disk backend here (host).
#[test]
fn golden_dos_script_on_the_ram_store() {
    use nova_fs::Fs;
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mem = boot(volume());                               // runner + session; the fake runner reads sources from `mem`
    let store: &'static Global<Store> = Box::leak(Box::new(Global::new(Store::new())));
    store.with(|s| {
        for p in mem.all_paths() {
            let rel = p.trim_start_matches('/');
            let st = mem.clone().stat(&p).unwrap();
            if st.is_dir { s.mkdir(rel).unwrap(); }
            else if st.size > nova_kernel::store::FILESZ as u64 { s.create_big(rel, st.size).unwrap(); }
            else { let i = s.create(rel, false).unwrap(); s.put(i, &String::from_utf8_lossy(&mem.get(&p).unwrap())).unwrap(); }
        }
    });
    STORE.with(|s| *s.borrow_mut() = Some(store));
    let mut fs = StoreFs::on(store, "/");
    let mut io = Plain::default();
    let input = include_str!("../../tests/cases/dos.in");
    for l in input.lines() {
        io.out.push_str(&format!("> {}\n", l));
        let mut cx = Cx { io: &mut io, fs: &mut fs, status: 0 };
        shell::run_line(&mut cx, l);
    }
    let expected = include_str!("../../tests/cases/dos.expected")
        .replace("Nova [Version 0.5.0, arm64]  (0 prompts, git test)",
                 &format!("Nova [Version {}, arm64]  ({} prompts, git {})", nova_kernel::version::string(), nova_kernel::version::PROMPTS, nova_kernel::version::GIT));
    let (a, b): (Vec<&str>, Vec<&str>) = (io.out.lines().collect(), expected.lines().collect());
    for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() { if x != y { panic!("first difference at line {}:\n  got:      {:?}\n  expected: {:?}", i + 1, x, y); } }
    STORE.with(|s| *s.borrow_mut() = None);
    assert_eq!(a.len(), b.len());
}

#[test]
fn ctrl_c_stops_listings_loops_and_pipes() {
    use nova_kernel::io::testing::TestIo;
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut fs = boot(volume());
    let mut go = |line: &str, after: u32| {
        let mut io = TestIo::new();
        io.interrupt_after = Some(after);
        let st = { let mut cx = Cx { io: &mut io, fs: &mut fs, status: 0 }; shell::run_line(&mut cx, line) };
        (st, io.out)
    };
    let (st, out) = go("tree /", 1);
    assert!(st == 130 && out.ends_with("^C\n"), "{out}");
    let (st, out) = go("while true; do echo again; done", 3);        // would never end
    assert!(st == 130 && out.contains("again") && out.ends_with("^C\n"), "{out}");
    let (_, out) = go("cat notes.txt | sort", 0);
    assert!(out.ends_with("^C\n") && !out.contains("Apple"), "{out}");  // the right side never runs
    assert!(!shell::exit_requested());
}
