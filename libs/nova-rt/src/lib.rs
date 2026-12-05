//! Runtime for Nova programs written in Rust (`#![no_std]`, our own code).
//!
//! A program is a crate with `nova_main!(main)` where `fn main(args: &[String]) -> usize` returns the exit status the
//! shell prints as `[exit 0x..]`. Console output goes through `print!`/`println!` (UEFI ConOut, UTF-16), memory comes
//! from the firmware pool, and `services()` reaches the kernel's services protocol.
#![no_std]
extern crate alloc;

pub use nova_sys as sys;

use alloc::string::String;
use alloc::vec::Vec;
use core::alloc::{GlobalAlloc, Layout};
use core::ffi::c_void;
use core::fmt::{self, Write};
use core::ptr::{null_mut, NonNull};
use core::sync::atomic::{AtomicUsize, Ordering};
use nova_sys::*;
use nova_sys::guard;

static mut IMAGE: Handle = null_mut();
static mut TABLE: *mut SystemTable = null_mut();

/// The firmware system table (valid after `start`).
pub fn system_table() -> &'static SystemTable { unsafe { &*TABLE } }
fn boot() -> &'static BootServices { unsafe { &*system_table().boot_services } }
/// The firmware boot services (valid after `start`).
pub fn boot_services() -> &'static BootServices { boot() }

/// The image handle of this program (the kernel passes it as parent to the programs it starts).
pub fn image() -> Handle { unsafe { IMAGE } }

pub mod fs;
pub mod svc;
pub mod devices;
pub mod net;
pub mod log;
pub mod smp;

// ---------------------------------------------------------------- allocator (firmware pool, 8-byte aligned)
struct PoolAlloc;
#[global_allocator]
static ALLOC: PoolAlloc = PoolAlloc;

static HEAP_USED: AtomicUsize = AtomicUsize::new(0);
static HEAP_PEAK: AtomicUsize = AtomicUsize::new(0);
/// Bytes this image has allocated from the firmware pool right now and the most it ever had (sizes as requested).
pub fn heap_stats() -> (usize, usize) { (HEAP_USED.load(Ordering::Relaxed), HEAP_PEAK.load(Ordering::Relaxed)) }

unsafe impl GlobalAlloc for PoolAlloc {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        trap_off_boot_core();
        let p = self.alloc_block(l);
        if !p.is_null() { let u = HEAP_USED.fetch_add(l.size(), Ordering::Relaxed) + l.size(); HEAP_PEAK.fetch_max(u, Ordering::Relaxed); }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        trap_off_boot_core();
        self.dealloc_block(p, l);
        HEAP_USED.fetch_sub(l.size(), Ordering::Relaxed);
    }
}

impl PoolAlloc {
    #[cfg(not(feature = "redzone"))]
    unsafe fn alloc_block(&self, l: Layout) -> *mut u8 { self.alloc_raw(l) }
    #[cfg(not(feature = "redzone"))]
    unsafe fn dealloc_block(&self, p: *mut u8, l: Layout) {
        guard::poison(p, l.size());                           // a use after free reads 0xCC.., not the old data
        self.dealloc_raw(p, l);
    }
    // debug build: red zones around every block, checked when it is freed
    #[cfg(feature = "redzone")]
    unsafe fn alloc_block(&self, l: Layout) -> *mut u8 {
        let raw = self.alloc_raw(Layout::from_size_align_unchecked(guard::total(l.size(), l.align()), 8));
        if raw.is_null() { raw } else { guard::wrap(raw, l.size(), l.align()) }
    }
    #[cfg(feature = "redzone")]
    unsafe fn dealloc_block(&self, p: *mut u8, l: Layout) {
        match guard::unwrap(p, l.size()) {
            Ok(raw) => { guard::poison(p, l.size()); self.dealloc_raw(raw, Layout::from_size_align_unchecked(1, 8)); }
            Err(f) => panic!("heap {:?} on a block of {} bytes at {:p}", f, l.size(), p),
        }
    }
}

impl PoolAlloc {
    unsafe fn alloc_raw(&self, l: Layout) -> *mut u8 {
        let mut p: *mut c_void = null_mut();
        if l.align() <= 8 {
            if (boot().allocate_pool)(2 /* EfiLoaderData */, l.size().max(1), &mut p) != SUCCESS { return null_mut(); }
            return p as *mut u8;
        }
        // over-aligned: allocate extra, align up, and keep the original pointer just before the result
        let extra = l.align() + core::mem::size_of::<usize>();
        if (boot().allocate_pool)(2, l.size() + extra, &mut p) != SUCCESS { return null_mut(); }
        let a = ((p as usize + core::mem::size_of::<usize>() + l.align() - 1) & !(l.align() - 1)) as *mut u8;
        *(a as *mut usize).sub(1) = p as usize;
        a
    }
    unsafe fn dealloc_raw(&self, p: *mut u8, l: Layout) {
        let orig = if l.align() <= 8 { p as *mut c_void } else { *(p as *mut usize).sub(1) as *mut c_void };
        (boot().free_pool)(orig);
    }
}

/// The firmware must only ever be called from core 0: a job on another core that tries is ended by the trap.
fn trap_off_boot_core() {
    if !smp::on_boot_core() {
        // SAFETY: a breakpoint; the kernel's handler for the other cores fails the job.
        unsafe { core::arch::asm!("brk #3") }
    }
}

// ---------------------------------------------------------------- console
/// UTF-8 to UTF-16 text on the firmware console ('\n' becomes "\r\n").
pub struct Console;
impl Write for Console {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let con = system_table().con_out;
        let mut buf = [0u16; 128];
        let mut n = 0;
        let flush = |buf: &mut [u16; 128], n: &mut usize| unsafe {
            if *n > 0 { buf[*n] = 0; ((*con).output_string)(con, buf.as_ptr()); *n = 0; }
        };
        for c in s.chars() {
            let mut units = [0u16; 2];
            if c == '\n' && n < 126 { buf[n] = b'\r' as u16; n += 1; }
            let enc = c.encode_utf16(&mut units);
            if n + enc.len() >= 126 { flush(&mut buf, &mut n); }
            for u in enc.iter() { buf[n] = *u; n += 1; }
        }
        flush(&mut buf, &mut n);
        Ok(())
    }
}
#[doc(hidden)]
pub fn _print(a: fmt::Arguments) { trap_off_boot_core(); let _ = Console.write_fmt(a); }
#[macro_export]
macro_rules! print { ($($t:tt)*) => { $crate::_print(format_args!($($t)*)) }; }
#[macro_export]
macro_rules! println { () => { $crate::print!("\n") }; ($($t:tt)*) => { $crate::print!("{}\n", format_args!($($t)*)) }; }

// ---------------------------------------------------------------- panic: say what happened, return to the shell
#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    trap_off_boot_core();
    println!("\npanic: {}", info);
    unsafe { (boot().exit)(IMAGE, 101, 0, null_mut()); }
    // Exit is refused to a desktop program that is not the newest: trap, and the kernel abandons it
    loop { unsafe { core::arch::asm!("brk #2") } }
}

// ---------------------------------------------------------------- startup
/// Called by `nova_main!`: records the image and system table, parses the command line (argv, quotes honoured) and
/// runs the program.
pub fn start(image: Handle, st: *mut SystemTable, main: fn(&[String]) -> usize) -> Status {
    unsafe { IMAGE = image; TABLE = st; }
    smp::note_boot_core();
    let args = command_line(image);
    main(&args)
}

fn command_line(image: Handle) -> Vec<String> {
    let mut li: *mut c_void = null_mut();
    let mut out = Vec::new();
    unsafe {
        if (boot().handle_protocol)(image, &LOADED_IMAGE_GUID, &mut li) != SUCCESS || li.is_null() { return out; }
        let li = &*(li as *const LoadedImage);
        if li.load_options.is_null() { return out; }
        let n = (li.load_options_size as usize) / 2;
        let w = core::slice::from_raw_parts(li.load_options as *const u16, n);
        let text: String = char::decode_utf16(w.iter().copied().take_while(|&u| u != 0)).map(|r| r.unwrap_or('?')).collect();
        out = nova_fs::args::parse_args(&text);
    }
    out
}

/// The kernel's services protocol, if this program was started by Nova (None under another loader).
pub fn services() -> Option<&'static Services> {
    let mut p: *mut c_void = null_mut();
    unsafe {
        if (boot().locate_protocol)(&NOVA_SERVICES_GUID, null_mut(), &mut p) != SUCCESS || p.is_null() { return None; }
        let s = &*(p as *const Services);
        if s.version >= 1 { Some(s) } else { None }
    }
}

/// Milliseconds since power-on (the kernel's clock), 0 without services.
pub fn ms() -> u64 { services().map(|s| unsafe { (s.ms)() }).unwrap_or(0) }

/// Wait `ms` milliseconds (firmware Stall).
pub fn sleep_ms(ms: usize) { unsafe { (boot().stall)(ms * 1000); } }

/// The program's current directory as the kernel passed it ("/" when unknown).
pub fn cwd() -> String {
    let mut cwd = [0u8; 256]; let mut env = [0u8; 4];
    if let Some(s) = services() {
        unsafe { (s.get_context)(cwd.as_mut_ptr(), cwd.len() as u64, env.as_mut_ptr(), env.len() as u64); }
    }
    let n = cwd.iter().position(|&b| b == 0).unwrap_or(0);
    if n == 0 { String::from("/") } else { String::from_utf8_lossy(&cwd[..n]).into_owned() }
}

/// Entry point macro: `nova_main!(main);` with `fn main(args: &[String]) -> usize`.
#[macro_export]
macro_rules! nova_main {
    ($f:path) => {
        #[no_mangle]
        pub extern "efiapi" fn efi_main(image: $crate::sys::Handle, st: *mut $crate::sys::SystemTable) -> $crate::sys::Status {
            $crate::start(image, st, $f)
        }
    };
}

#[allow(dead_code)]
fn _unused(_: NonNull<u8>) {}
