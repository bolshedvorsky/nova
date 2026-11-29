//! `rcc <file.c>` compiles, `rrun <file.c>` compiles and runs (port of apps/cc/ccmain.c). The ".c" is optional; more
//! arguments are accepted and ignored (main() takes none). The exit status is main()'s result & 0xFF.
use crate::compiler::{compile, CompileError};
use crate::host::{Host, ERROR_ATTR};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::{read_file, Fs};

const MAX_SOURCE: usize = 4 * 1024 * 1024;

/// `error: line N: message` in red.
pub fn report_error(h: &mut dyn Host, e: &CompileError) {
    h.color(ERROR_ATTR);
    h.puts(&format!("error: line {}: {}\n", e.line, e.msg));
    h.color(-1);
}

/// The whole file, or None (a file that is too large says so).
fn slurp<F: Fs>(h: &mut dyn Host, fs: &mut F, path: &str) -> Option<Vec<u8>> {
    let data = read_file(fs, path, MAX_SOURCE + 1).ok()?;
    if data.len() > MAX_SOURCE { h.puts("file too large\n"); return None; }
    Some(data)
}

/// "name" as given, else "name.c"
fn load_source<F: Fs>(h: &mut dyn Host, fs: &mut F, name: &str) -> Option<Vec<u8>> {
    slurp(h, fs, name).or_else(|| { let alt: String = format!("{}.c", name); slurp(h, fs, &alt) })
}

/// `args[0]` is the program name, `args[1]` the source file. Returns the exit status.
pub fn cc_main<H: Host, F: Fs>(h: &mut H, fs: &mut F, args: &[String], do_run: bool) -> i32 {
    let who = if do_run { "run" } else { "cc" };
    let Some(name) = args.get(1) else {
        h.puts(&format!("usage: {} <file.c>   (the .c is optional)\n", who));
        return 1;
    };
    let Some(src) = load_source(h, fs, name) else {
        h.log(1, &format!("{}: no such file: {}", who, name));
        h.puts("no such file\n");
        return 1;
    };
    h.log(3, &format!("{}: compiling {}", who, name));
    let mut prog = match compile(&src) {
        Ok(p) => p,
        Err(e) => { report_error(h, &e); h.log(1, &format!("{}: {} did not compile", who, name)); return 1; }
    };
    if !do_run {
        h.log(3, &format!("cc: {} compiled, {} instructions", name, prog.code_size()));
        h.puts(&format!("ok: {} instructions\n", prog.code_size()));
        return 0;
    }
    let r = prog.run(h);
    h.log(3, &format!("run: {} finished with value {}", name, r));
    (r & 0xFF) as i32
}
