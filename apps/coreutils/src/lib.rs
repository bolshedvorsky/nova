//! The firmware side shared by every utility: arguments, piped input, the volume and printing.
#![no_std]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

/// Everything piped into this program, `None` when nothing is.
fn stdin() -> Option<Vec<u8>> {
    let s = nova_rt::services().filter(|s| s.version >= 6)?;
    let (mut all, mut buf) = (Vec::new(), [0u8; 4096]);
    loop {
        // SAFETY: read_stdin copies at most `max` bytes into `buf`.
        let n = unsafe { (s.read_stdin)(all.len() as u64, buf.as_mut_ptr(), buf.len() as u64) };
        if n < 0 { return None; }
        if n == 0 { return Some(all); }
        all.extend_from_slice(&buf[..n as usize]);
    }
}

/// Run the utility `name` and print what it produced.
pub fn run(name: &str, args: &[String]) -> usize {
    let services = nova_rt::services().filter(|s| s.version >= 6);
    // SAFETY: a version 6 table has the function.
    let piped_out = services.is_some_and(|s| unsafe { (s.stdout_captured)() } != 0);
    let input = stdin();
    let mut fs = nova_rt::fs::UefiFs::new();
    let mut env = coreutils_core::Env { fs: &mut fs, stdin: input.as_deref(), out: Vec::new(), piped_out };
    let status = coreutils_core::run(name, args.get(1..).unwrap_or(&[]), &mut env);
    let out = core::mem::take(&mut env.out);
    nova_rt::print!("{}", String::from_utf8_lossy(&out));
    nova_fs::Fs::rescan(&mut fs);
    if name == "sleep" && status == 0 {
        let seconds: usize = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(0);
        for _ in 0..seconds.min(86_400) * 10 { nova_rt::sleep_ms(100); }
    }
    status as usize
}

/// `utility!("ls");` is the whole of a program.
#[macro_export]
macro_rules! utility {
    ($name:literal) => {
        extern crate alloc;
        fn main(args: &[alloc::string::String]) -> usize { coreutils::run($name, args) }
        nova_rt::nova_main!(main);
    };
}
