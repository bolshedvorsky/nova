//! Shared test harness: a fake console that records text and colour changes, scripted keys (MemPlatform), real temp
//! directories behind `StdFs`. The Rust twin of tests/host_cc.c + tests/run_cc_tests.sh.
#![allow(dead_code)]
use nova_fs::std_fs::StdFs;
use nova_tui::testing::MemPlatform;
use nova_tui::{Platform, RawKey};
use rcc_core::{cc_main, PlatformHost};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// MemPlatform plus a record of the colour changes: (byte offset in the output, attribute).
pub struct TestPlatform { pub inner: MemPlatform, pub colors: Vec<(usize, u8)> }

impl TestPlatform {
    pub fn new(keys: &str) -> TestPlatform { TestPlatform { inner: MemPlatform::text_only(80, 25).with_script(keys), colors: Vec::new() } }
}

impl Platform for TestPlatform {
    fn pixel_size(&self) -> Option<(u32, u32)> { None }
    fn blit(&mut self, _: u32, _: u32, _: u32, _: u32, _: &[u32]) {}
    fn fill(&mut self, _: u32, _: u32, _: u32, _: u32, _: u32) {}
    fn poll_raw(&mut self) -> Option<RawKey> { self.inner.poll_raw() }
    fn wait_raw(&mut self) { self.inner.wait_raw() }
    fn text_attr(&mut self, a: u8) { let n = self.inner.out.len(); self.colors.push((n, a)); }
    fn print(&mut self, s: &str) { self.inner.print(s) }
    fn restore(&mut self) {}
}

static COUNTER: AtomicUsize = AtomicUsize::new(0);

pub fn temp_dir() -> PathBuf {
    let d = std::env::temp_dir().join(format!("rcc-test-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::SeqCst)));
    std::fs::create_dir_all(&d).unwrap();
    d
}

pub fn cases() -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/cases") }

pub struct Run { pub out: String, pub status: i32, pub colors: Vec<(usize, u8)> }

/// One session of the program: `mode` "cc" or "run", scripted `keys`, the arguments after the program name.
pub fn session(dir: &Path, mode: &str, keys: &str, args: &[&str]) -> Run {
    let mut host = PlatformHost::new(TestPlatform::new(keys));
    let mut fs = StdFs::new(dir, "/");
    let mut argv: Vec<String> = vec![mode.to_string()];
    argv.extend(args.iter().map(|s| s.to_string()));
    let status = cc_main(&mut host, &mut fs, &argv, mode == "run");
    host.flush();
    Run { out: host.platform.inner.out.clone(), status, colors: host.platform.colors.clone() }
}

/// Compile and run a source text with a fresh host; the output and the result.
pub fn run_source(src: &str, keys: &str) -> (String, i64) {
    let mut host = PlatformHost::new(TestPlatform::new(keys));
    let r = match rcc_core::compile(src.as_bytes()) {
        Ok(mut p) => p.run(&mut host),
        Err(e) => { rcc_core::driver::report_error(&mut host, &e); -1000 }
    };
    host.flush();
    (host.platform.inner.out.clone(), r)
}
