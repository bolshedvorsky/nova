//! The DOS layer against the C shell's golden file (tests/cases/dos.in -> dos.expected, port of tests/host_dos.c) plus the
//! behaviour the Rust kernel adds: pipes into native programs, stdin for `run_command`, batch flow control, `%ERRORLEVEL%`,
//! `startup=`, PATH resolution, `help`/`mods`.
//!
//! The volume is a `MemFs` laid out like host_dos.c's store. The fake firmware starts `run.efi` (the MiniC runner) with the
//! real compiler core (`rcc-core`), and any other program by printing the line the C harness printed. The tests share the
//! shell session (a global), so they take `LOCK`.
use nova_kernel::cmd::Cx;
use nova_kernel::dos::{self, RunRequest};
use nova_kernel::io::Io;
use nova_kernel::keys::Key;
use nova_kernel::memfs::MemFs;
use nova_kernel::{builtins, shell};
use rcc_core::host::Host;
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
    static RUN_ON_STORE: std::cell::Cell<Option<&'static nova_kernel::global::Global<nova_kernel::store::Store>>> = const { std::cell::Cell::new(None) };
}

struct CcHost<'a> { out: &'a mut String }
impl Host for CcHost<'_> {
    fn putc(&mut self, c: u8) { self.out.push(c as char); }
    fn color(&mut self, _: i32) {}
    fn interrupted(&mut self) -> bool { false }
    fn getchar(&mut self) -> i64 { b'x' as i64 }
}

fn fake_runner(io: &mut dyn Io, req: &RunRequest) -> Result<u64, String> {
    SEEN.with(|s| s.borrow_mut().runs.push((req.cmdline.to_string(), req.input.map(|i| i.to_vec()))));
    if let Some(src) = req.cmdline.strip_prefix("run.efi ") {
        let args = ["run".to_string(), src.to_string()];
        let mut text = String::new();
        let on_store = RUN_ON_STORE.with(|s| s.get());          // the sources live in the RAM store in one test
        let st = match on_store {
            Some(store) => rcc_core::driver::cc_main(&mut CcHost { out: &mut text }, &mut nova_kernel::store::StoreFs::on(store, "/"), &args, true),
            None => rcc_core::driver::cc_main(&mut CcHost { out: &mut text }, &mut VOL.with(|v| v.borrow().clone().unwrap()), &args, true),
        };
        io.write_str(&text);
        return Ok(st as u64);
    }
    if req.abs.ends_with("fail.efi") { return Err("not a valid ARM64 UEFI application (firmware status 0x8000000000000003)".into()); }
    if req.abs.ends_with("exit5.efi") { return Ok(5); }
    if req.abs.ends_with("echoin.efi") {                                 // echoes its stdin: a native program on the right of a pipe
        io.write_str(&String::from_utf8_lossy(req.input.unwrap_or(b"(no stdin)\n")));
        return Ok(0);
    }
    let base = req.abs.rsplit('/').next().unwrap();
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
    fs.put_virtual("/huge.efi", 5_000_000);
    fs.mkdir("/apps");
    fs.put("/apps/run.efi", b"MZ-run");
    fs.put("/tool.efi", b"MZ-pretend-binary");
    fs.put("/notes.txt", b"pear\nApple\nfig\nbanana\n");
    fs.put("/loop.bat", b"@echo off\nset N=a\n:again\nif %N%==aaa goto done\necho N is %N%\nset N=%N%a\ngoto again\n:done\necho finished %1\n");
    let big: String = (0..12000).rev().map(|i| format!("row {:05}\n", i)).collect();
    fs.put("/big.txt", big.as_bytes());
    fs
}

/// A fresh machine: session reset, commands registered, runner installed. Returns the volume handle.
fn boot(fs: MemFs) -> MemFs {
    builtins::register();
    dos::register();
    dos::set_runner(fake_runner);
    dos::set_cwd("/");
    dos::import_environ(b"\0\0");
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
fn golden_dos_script_matches_the_c_shell_byte_for_byte() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut fs = boot(volume());
    let input = include_str!("../../../tests/cases/dos.in");
    let mut io = Plain::default();
    let lines: Vec<&str> = input.lines().collect();
    script(&mut fs, &mut io, &lines);
    // the golden file was made by a build stamped "git test" with 0 prompts
    let expected = include_str!("../../../tests/cases/dos.expected")
        .replace("Nova [Version 0.5.0, arm64]  (0 prompts, git test)",
                 &format!("Nova [Version {}, arm64]  ({} prompts, git {})", nova_kernel::version::string(), nova_kernel::version::PROMPTS, nova_kernel::version::GIT));
    if io.out != expected {
        let (a, b): (Vec<&str>, Vec<&str>) = (io.out.lines().collect(), expected.lines().collect());
        for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() { if x != y { panic!("first difference at line {}:\n  got:      {:?}\n  expected: {:?}", i + 1, x, y); } }
        panic!("length differs: got {} lines, expected {}", a.len(), b.len());
    }
}

#[test]
fn services_checks_of_host_dos_c() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut fs = boot(volume());
    let mut io = Plain::default();
    let mut cx = Cx { io: &mut io, fs: &mut fs, status: 0 };
    shell::run_line(&mut cx, "set FOO=bar");
    assert_eq!(dos::environ_block(), b"FOO=bar\0\0");
    dos::import_environ(b"A=1\0b=two words\0\0");
    assert_eq!((dos::getenv("a").as_deref(), dos::getenv("B").as_deref(), dos::getenv("FOO")), (Some("1"), Some("two words"), None));
    dos::setenv("C", "3"); dos::setenv("A", "");
    assert_eq!(dos::environ_block(), b"B=two words\0C=3\0\0");
    let (st, out) = dos::run_ex(&mut cx, "echo %B%", None, true);
    assert_eq!((st, out.as_slice()), (0, &b"two words\n"[..]));
    let (_, out) = dos::run_ex(&mut cx, "sort", Some(b"pear\napple\nfig\n"), true);       // input acts like the left side of a pipe
    assert_eq!(out, b"apple\nfig\npear\n");
    let (_, out) = dos::run_ex(&mut cx, "type notes.txt | find /i \"an\"", None, true);
    assert!(String::from_utf8_lossy(&out).contains("banana") && !String::from_utf8_lossy(&out).contains("pear"));
    let (st, out) = dos::run_ex(&mut cx, "no_such_command", None, true);
    assert_eq!(st, 127);
    assert!(String::from_utf8_lossy(&out).contains("Bad command"));
    let (st, _) = dos::run_ex(&mut cx, "tool", None, true);                              // a native program: status from the program
    assert_eq!(st, 0);
    dos::run_ex(&mut cx, "echo to-file> svc.txt", None, false);
    let (_, out) = dos::run_ex(&mut cx, "type svc.txt", None, true);
    assert_eq!(out, b"to-file\n");
    // not captured: goes to the console
    let (_, none) = dos::run_ex(&mut cx, "echo visible", None, false);
    assert!(none.is_empty());
    assert!(io.out.ends_with("visible\n"));
}

#[test]
fn pipes_feed_native_programs_and_status_is_the_errorlevel() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut fs = boot(volume());
    fs.put("/apps/echoin.efi", b"MZ"); fs.put("/apps/exit5.efi", b"MZ"); fs.put("/apps/fail.efi", b"MZ");
    let (st, out) = run(&mut fs, "type notes.txt | find /i an | echoin");
    assert_eq!((st, out.as_str()), (0, "banana\n[exit 0x0]\n"));
    SEEN.with(|s| { let s = s.borrow(); assert_eq!(s.runs.last().unwrap().1.as_deref(), Some(&b"banana\n"[..])); });
    // the left side of a pipe may be a native program too (its output is captured)
    let (_, out) = run(&mut fs, "tool x | wc");
    assert!(out.contains("2 lines"), "{out}");
    // redirection of a native program's output (the marker is part of it, as in the C shell)
    run(&mut fs, "tool y > out.txt");
    assert_eq!(fs.text("/out.txt").unwrap(), "[native program: 17 bytes, command line \"tool.efi y\"]\n[exit 0x0]\n");
    // %ERRORLEVEL%: statuses of the last command
    assert_eq!(run(&mut fs, "exit5").0, 5);
    assert_eq!(run(&mut fs, "echo level %ERRORLEVEL%").1, "level 5\n");
    assert_eq!(run(&mut fs, "echo level %ERRORLEVEL%").1, "level 0\n");                // echo itself succeeded
    assert_eq!(run(&mut fs, "nosuch").0, 127);
    assert_eq!(run(&mut fs, "echo %errorlevel%").1, "127\n");
    let (st, out) = run(&mut fs, "fail");
    assert_eq!(st, 126);
    assert!(out.starts_with("cannot start program: not a valid ARM64 UEFI application"), "{out}");
    assert_eq!(run(&mut fs, "type missing.txt").0, 1);
    assert_eq!(run(&mut fs, "dir").0, 0);
    dos::setenv("ERRORLEVEL", "mine");                                                   // a real variable wins
    assert_eq!(run(&mut fs, "echo %ERRORLEVEL%").1, "mine\n");
    dos::setenv("ERRORLEVEL", "");
    // the marker is printed with the exit code in hex
    assert_eq!(run(&mut fs, "exec apps/exit5").1, "[exit 0x5]\n");
    assert_eq!(run(&mut fs, "exec nothere").0, 127);
}

#[test]
fn path_resolution_order() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut fs = boot(volume());
    fs.mkdir("/bin"); fs.mkdir("/work");
    fs.put("/bin/hi.efi", b"B"); fs.put("/apps/hi.efi", b"AAA"); fs.put("/work/hi.efi", b"WW");
    fs.put("/apps/say.bat", b"echo from apps bat\n"); fs.put("/work/say.bat", b"echo from work bat\n");
    assert!(run(&mut fs, "hi").1.contains("1 bytes") == false);
    assert!(run(&mut fs, "hi").1.contains("3 bytes"), "default PATH is /apps");
    run(&mut fs, "set PATH=/bin;/apps");
    assert!(run(&mut fs, "HI").1.contains("1 bytes"), "PATH order, case-insensitive");
    run(&mut fs, "cd work");
    assert!(run(&mut fs, "hi").1.contains("2 bytes"), "the cwd comes before PATH");
    assert!(run(&mut fs, "hi.efi").1.contains("2 bytes"), "explicit extension");
    assert!(run(&mut fs, "../bin/hi").1.contains("1 bytes"), "a name with a path is not searched");
    assert!(run(&mut fs, "bin\\hi").1.contains("Bad command"), "relative to the cwd only");
    // .bat before a program of the same name; a batch file only in the cwd (like the C shell)
    assert_eq!(run(&mut fs, "say").1, "from work bat\n");
    run(&mut fs, "cd /");
    assert!(run(&mut fs, "say").1.contains("Bad command"));
    assert_eq!(run(&mut fs, "apps\\say.bat").1, "from apps bat\n");
    run(&mut fs, "set PATH=");
    assert!(run(&mut fs, "tool").1.contains("native program"), "empty PATH: cwd only");
    assert!(run(&mut fs, "cd apps").1.is_empty());
    assert!(run(&mut fs, "tool").1.contains("Bad command"), "tool.efi is in /");
}

#[test]
fn batch_flow_control() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut fs = boot(volume());
    fs.put("/a.bat", b"@echo off\r\nrem a comment\r\necho args: %1 %2 [%3] zero=%0\r\nif not exist notes.txt echo no notes\r\nif exist notes.txt echo have notes\r\n\
                       if %1==x goto :hit\r\necho missed\r\ngoto end\r\n:hit\r\necho hit\r\n:end\r\ncall b.bat inner\r\necho back %1\r\nexit\r\necho never\r\n");
    fs.put("/b.bat", b"echo in b %1 %2.\n");
    assert_eq!(run(&mut fs, "a x y").1, "args: x y [] zero=a.bat\nhave notes\nhit\nin b inner .\nback x\n");
    assert_eq!(run(&mut fs, "a q").1, "args: q  [] zero=a.bat\nhave notes\nmissed\nin b inner .\nback q\n");
    // echo on/off inside a batch file is silent, at the prompt it prints
    fs.put("/c.bat", b"echo on\necho OFF\necho text\n");
    assert_eq!(run(&mut fs, "c").1, "text\n");
    assert_eq!(run(&mut fs, "echo off").1, "off\n");
    // goto errors, goto outside a batch file, runaway recursion
    fs.put("/d.bat", b"goto nowhere\n");
    assert_eq!(run(&mut fs, "d").1, "Label not found: nowhere\n");
    assert_eq!(run(&mut fs, "goto x").1, "goto only works inside a batch file\n");
    fs.put("/r.bat", b"call r\n");
    assert!(run(&mut fs, "r").1.contains("Batch files nested too deeply"));
    // if syntax, == compares case-sensitively, whole words
    assert_eq!(run(&mut fs, "if a==a echo same").1, "same\n");
    assert_eq!(run(&mut fs, "if a==A echo same").1, "");
    assert_eq!(run(&mut fs, "if not a==A echo differs").1, "differs\n");
    assert!(run(&mut fs, "if foo").1.starts_with("Syntax: if"));
    // pause waits for a key; %VAR% from set; %% is a percent sign
    assert_eq!(run(&mut fs, "pause").1, "Press any key to continue . . .\n");
    run(&mut fs, "set WHO=Nova");
    assert_eq!(run(&mut fs, "echo %who% 100%%").1, "Nova 100%\n");
    assert_eq!(run(&mut fs, "echo %UNSET%").1, "%UNSET%\n");                     // at the prompt an unknown name stays
    fs.put("/e.bat", b"echo [%UNSET%]\n");
    assert_eq!(run(&mut fs, "e").1, "[]\n");                                    // in a batch file it vanishes
    // a .c file runs through `run` with its arguments
    assert!(run(&mut fs, "hello").1.ends_with("Hello!\n[exit 0x7]\n"));
}

#[test]
fn autoexec_and_startup_commands() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut fs = boot(volume());
    let mut io = Plain::default();
    {
        let mut cx = Cx { io: &mut io, fs: &mut fs, status: 0 };
        dos::autoexec(&mut cx);                                                  // no autoexec.bat: nothing happens
    }
    assert_eq!(io.out, "");
    fs.put("/autoexec.bat", b"set BOOTED=yes\necho autoexec ran\n");
    {
        let mut cx = Cx { io: &mut io, fs: &mut fs, status: 0 };
        dos::autoexec(&mut cx);
        dos::run_startup(&mut cx, "theme=blue\nstartup=echo startup %BOOTED%\n");
        dos::run_startup(&mut cx, "startup=none\n");
        dos::run_startup(&mut cx, "startup=\n");
        dos::run_startup(&mut cx, "loglevel=info\n");
    }
    assert_eq!(io.out, "autoexec ran\nstartup yes\n");
    assert_eq!(dos::startup_command("startup=gui"), Some("gui".to_string()));
}

#[test]
fn help_mods_and_core_commands() {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut fs = boot(volume());
    let help = run(&mut fs, "help").1;
    assert!(help.starts_with("Nova commands (case-insensitive; Up/Down recall history; 'help <cmd>' for details)\n\nSystem\n"), "{help}");
    let row = |u: &str, h: &str| format!("  {:<38}{}\n", u, h);          // the C help: usage padded to 38, no gap after longer ones
    for line in [row("help [command]", "list commands, or explain one"), row("dir [/w] [pattern]", "list files (wildcards * and ?)"),
                 row("find [/i /n /v /c] \"text\" [files]", "search for text"),
                 row("exec <program.efi> [args]", "run a native ARM64 UEFI program (or just type its name)")] {
        assert!(help.contains(&line), "missing {line:?} in\n{help}");
    }
    assert!(help.ends_with("Programs in /apps run by name: edit, nano (editors), nc (file manager), hello, ...\n"));
    assert_eq!(run(&mut fs, "help DIR").1, "usage:  dir [/w] [pattern]\n        list files (wildcards * and ?)\nmodule: dos\n");
    assert_eq!(run(&mut fs, "help ls").1, "usage:  ls\n        (alias)\nmodule: dos\n");
    assert_eq!(run(&mut fs, "help zzz").1, "No such command: zzz\n");
    let mods = run(&mut fs, "mods").1;
    assert!(mods.starts_with("  core    13 cmds   kernel built-ins: help, ed, color, calc, system control\n  dos     "), "{mods}");
    assert!(mods.contains("  exec    1 cmds   run native ARM64 programs (.efi)\n"), "{mods}");
    // calc, time, ed, cat, color, ver
    assert_eq!(run(&mut fs, "calc 6 * -7").1, "-42\n");
    assert_eq!(run(&mut fs, "calc 7 / 0").1, "divide by zero\n");
    assert_eq!(run(&mut fs, "calc 1 ? 2").1, "usage: calc <int> <+|-|*|/|%> <int>\n");
    assert_eq!(run(&mut fs, "time").1, "2026-11-28 12:00:00\n");
    let mut io = Plain::default();
    io.keys = "one\r.\r".chars().map(|c| if c == '\r' { Key::ch('\r') } else { Key::ch(c) }).collect();
    { let mut cx = Cx { io: &mut io, fs: &mut fs, status: 0 }; shell::run_line(&mut cx, "ed note.txt"); }
    assert!(io.out.starts_with("Writing note.txt. Type lines; a single '.' on its own line saves and exits.\none\n.\nsaved to disk.\n"), "{}", io.out);
    assert_eq!(fs.text("/note.txt").unwrap(), "one\n");
    assert_eq!(run(&mut fs, "cat note.txt").1, " 1  one\n");
    assert_eq!(run(&mut fs, "cat nothing").1, "no such file\n");
    assert!(run(&mut fs, "color 11").1.starts_with("usage: color"));
    assert_eq!(run(&mut fs, "ver").1.lines().count(), 1);
}

/// The same golden script on the real RAM store (`StoreFs`), not only on `MemFs`: the commands must not care which `Fs`
/// sits behind `Cx`. The store has no disk backend here (host).
#[test]
fn golden_dos_script_on_the_ram_store() {
    use nova_fs::Fs;
    use nova_kernel::global::Global;
    use nova_kernel::store::{Store, StoreFs};
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mem = boot(volume());                               // runner + session; the fake runner reads sources from `mem`
    let store: &'static Global<Store> = Box::leak(Box::new(Global::new(Store::new())));
    store.with(|s| {
        for p in mem.all_paths() {
            let rel = p.trim_start_matches('/');
            let st = mem.clone().stat(&p).unwrap();
            if st.is_dir { s.mkdir(rel).unwrap(); }
            else if st.size > 262144 { s.create_big(rel, st.size).unwrap(); }
            else { let i = s.create(rel, false).unwrap(); s.put(i, &String::from_utf8_lossy(&mem.get(&p).unwrap())).unwrap(); }
        }
    });
    RUN_ON_STORE.with(|s| s.set(Some(store)));
    let mut fs = StoreFs::on(store, "/");
    let mut io = Plain::default();
    let input = include_str!("../../../tests/cases/dos.in");
    for l in input.lines() {
        io.out.push_str(&format!("> {}\n", l));
        let mut cx = Cx { io: &mut io, fs: &mut fs, status: 0 };
        shell::run_line(&mut cx, l);
    }
    let expected = include_str!("../../../tests/cases/dos.expected")
        .replace("Nova [Version 0.5.0, arm64]  (0 prompts, git test)",
                 &format!("Nova [Version {}, arm64]  ({} prompts, git {})", nova_kernel::version::string(), nova_kernel::version::PROMPTS, nova_kernel::version::GIT));
    let (a, b): (Vec<&str>, Vec<&str>) = (io.out.lines().collect(), expected.lines().collect());
    for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() { if x != y { panic!("first difference at line {}:\n  got:      {:?}\n  expected: {:?}", i + 1, x, y); } }
    assert_eq!(a.len(), b.len());
    RUN_ON_STORE.with(|s| s.set(None));
}
