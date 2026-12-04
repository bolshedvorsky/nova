//! Running programs from the volume (port of src/apps/exec.c + os_exec + spawn).
//!
//! Pure part (host tested): where to look for a program, how to build its command line, the `[exit 0x..]` marker.
//! Firmware part (UEFI only): read the `.efi` through the file protocol, `LoadImage`/`StartImage` with the command line as
//! LoadOptions (UCS-2), swap in the capture proxy for ConOut when output is captured, status, cleanup, rescan hook.
//!
//! Lookup rules: a name with a '/' or '\' is a path (absolute or relative to the cwd); a bare name is searched in the
//! cwd, then in every directory of PATH (default `/apps`). For each directory the exact name is tried first, then with
//! `.efi` appended, so the extension is optional.
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use nova_fs::path;

pub const DEFAULT_PATH: &str = "/bin";

/// All files a program name could mean, in the order they are tried.
pub fn candidates(name: &str, cwd: &str, path_var: &str) -> Vec<String> {
    let mut dirs: Vec<String> = Vec::new();
    let direct = name.contains('/') || name.contains('\\');
    if !direct {
        dirs.push(String::from(cwd));
        for d in path_var.split([':', ';']).filter(|d| !d.is_empty()) { dirs.push(path::resolve(cwd, d)); }
    }
    let mut out = Vec::new();
    let mut add = |full: String| {
        out.push(full.clone());
        if !path::ends_with_ci(&full, ".efi") { out.push(format!("{}.efi", full)); }
    };
    if direct { add(path::resolve(cwd, name)); } else { for d in dirs { add(path::join(&d, name)); } }
    out
}

/// The first candidate for which `is_file` says yes.
pub fn find_program(name: &str, cwd: &str, path_var: &str, is_file: &mut dyn FnMut(&str) -> bool) -> Option<String> {
    candidates(name, cwd, path_var).into_iter().find(|c| is_file(c))
}

/// The command line a program gets: argv[0] is the file name (as a UEFI shell does), then the arguments as typed.
pub fn command_line(program_abs: &str, args: &str) -> String {
    let mut s = String::from(path::base_of(program_abs));
    let args = args.trim();
    if !args.is_empty() { s.push(' '); s.push_str(args); }
    s
}

/// Text of the marker printed after a program: `[exit 0x2b]`.
pub fn exit_marker(status: u64) -> String { format!("[exit 0x{:x}]", status) }

/// The first word of a command line (for log messages).
pub fn first_word(line: &str) -> &str { line.split(' ').next().unwrap_or("") }

#[cfg(target_os = "uefi")]
pub use imp::*;

#[cfg(target_os = "uefi")]
mod imp {
    use super::*;
    use crate::klog::Fac;
    use crate::{console, disk, fault, interrupt, reclaim, klog_err, klog_info, klog_warn, platform};
    use core::ffi::c_void;
    use core::ptr::null_mut;
    use nova_sys::*;

    type LoadImageFn = unsafe extern "efiapi" fn(boot_policy: u8, parent: Handle, path: *mut c_void, src: *mut c_void, size: usize, out: *mut Handle) -> Status;
    type StartImageFn = unsafe extern "efiapi" fn(Handle, *mut usize, *mut *mut u16) -> Status;
    type UnloadImageFn = unsafe extern "efiapi" fn(Handle) -> Status;

    /// Result of starting an image.
    pub enum Ran { Exited(u64), NotLoaded(u64) }

    /// Run a native UEFI program held in memory. `cmdline` becomes its load options. While the console output is
    /// captured, ConOut is swapped for the capture proxy for the duration of the run.
    pub fn run_image(image: &[u8], cmdline: &str) -> Ran {
        let t0 = platform::ms64();
        let name = first_word(cmdline);
        klog_info!(Fac::Exec, "start \"{}\" ({} bytes)", cmdline, image.len());
        let bs = nova_rt::boot_services();
        // SAFETY: the BootServices slots are the spec's LoadImage/StartImage/UnloadImage; the image buffer outlives the call.
        let (load, start, unload): (LoadImageFn, StartImageFn, UnloadImageFn) =
            unsafe { (core::mem::transmute(bs.load_image), core::mem::transmute(bs.start_image), core::mem::transmute(bs.unload_image)) };
        let mut h: Handle = null_mut();
        let r = unsafe { load(0, nova_rt::image(), null_mut(), image.as_ptr() as *mut c_void, image.len(), &mut h) };
        if r != SUCCESS { klog_err!(Fac::Exec, "{}: the firmware refused to load the image (status 0x{:x})", name, r); return Ran::NotLoaded(r as u64); }
        let opts: Vec<u16> = cmdline.encode_utf16().chain(core::iter::once(0)).collect();   // must outlive StartImage
        let mut li: *mut c_void = null_mut();
        let (mut base, mut size, mut application) = (0usize, 0usize, false);
        if unsafe { (bs.handle_protocol)(h, &LOADED_IMAGE_GUID, &mut li) } == SUCCESS && !li.is_null() {
            // SAFETY: li is the loaded-image protocol of the image we just loaded.
            unsafe { let li = &mut *(li as *mut LoadedImage); li.load_options = opts.as_ptr() as *mut c_void; li.load_options_size = (opts.len() * 2) as u32; base = li.image_base as usize; size = li.image_size as usize; application = li.image_code_type == 1; }
        }
        crate::store::sync();                                 // programs read the disk directly
        crate::services::child_begin();                       // snapshot of cwd + environment for the program
        let swapped = console::proxy_begin();
        let (a, b) = crate::trace::pack(cmdline);
        crate::trace::event(crate::trace::Kind::Program, a, b);
        crate::trace::event(crate::trace::Kind::Image, base as u64, size as u64);
        interrupt::enter(h as usize);
        fault::enter(h as usize, base, size);
        crate::ps::started(h as usize, cmdline, crate::gui::host::current_task());
        let (mut xs, mut xd): (usize, *mut u16) = (0, null_mut());
        let status = unsafe { start(h, &mut xs, &mut xd) } as u64;
        crate::trace::event(crate::trace::Kind::Exit, status, 0);
        interrupt::leave(h as usize);
        fault::leave(h as usize);
        crate::smp::drain_image(h as usize);                  // a job it left behind
        crate::ps::ended(h as usize);
        if swapped { console::proxy_end(); }
        let (crash, stopped) = (fault::take(h as usize), interrupt::take_stopped(h as usize));
        // an application is unloaded when it ends, so what it still holds is lost to everybody; a driver stays and keeps it
        reclaim::release(h as usize, application || crash.is_some() || stopped);
        if let Some(f) = crash {
            let text = fault::report(&f);
            klog_err!(Fac::Exec, "{} crashed: {}", name, text);
            console::puts(&alloc::format!("\n{}: crashed: {}\n", name, text));
        }
        if status != 0 { klog_warn!(Fac::Exec, "{} exited with status 0x{:x} after {} ms", name, status, platform::ms64() - t0); }
        else { klog_info!(Fac::Exec, "{} exited with status 0 after {} ms", name, platform::ms64() - t0); }
        // (an application that returned or called Exit is already unloaded: UnloadImage then just says so)
        unsafe { if !xd.is_null() { (bs.free_pool)(xd as *mut c_void); } unload(h); }
        if !crate::gui::screen_owned() {                      // a desktop client must not blank the desktop's screen
            crate::display::black_outside_text();             // a graphics program may have drawn beyond the console area
            console::reset_color();
        }
        crate::store::rescan();                               // the program wrote files through UEFI
        crate::klog::global().flush();                        // safe point: the program is gone
        Ran::Exited(status)
    }

    /// Read a program from the volume and run it. Err = a short reason for the user (and log).
    pub fn run_file(abs: &str, cmdline: &str) -> Result<u64, String> {
        let bytes = disk::read_file(abs).map_err(|s| format!("cannot read {} (status 0x{:x})", abs, s))?;
        match run_image(&bytes, cmdline) {
            Ran::Exited(s) => Ok(s),
            Ran::NotLoaded(s) => Err(format!("not a valid ARM64 UEFI application (firmware status 0x{:x})", s)),
        }
    }

    /// The shell's program runner (`dos::set_runner`): start the program, with its console output redirected into `io`
    /// when `io.capturing()`. A big file (empty image, size > 0) is read from the disk. stdin is handed over
    /// through the services protocol (`read_stdin`).
    pub fn device_runner(io: &mut dyn crate::io::Io, req: &crate::dos::RunRequest) -> Result<u64, String> {
        let capture = io.capturing();
        if capture { console::capture_begin(); }
        let outer = crate::services::swap_stdin(req.input.map(|d| d.to_vec()));
        let r = if req.image.is_empty() && req.size > 0 { run_file(req.abs, req.cmdline) } else {
            match run_image(req.image, req.cmdline) {
                Ran::Exited(s) => Ok(s),
                Ran::NotLoaded(s) => Err(format!("not a valid ARM64 UEFI application (firmware status 0x{:x})", s)),
            }
        };
        crate::services::swap_stdin(outer);
        if capture { let t = console::capture_end(); io.write_str(&String::from_utf8_lossy(&t)); }
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn candidates_cwd_then_path() {
        let c = candidates("hello", "/work", "/apps:/bin");
        assert_eq!(c, ["/work/hello", "/work/hello.efi", "/apps/hello", "/apps/hello.efi", "/bin/hello", "/bin/hello.efi"]);
    }
    #[test]
    fn candidates_explicit_paths_and_extension() {
        assert_eq!(candidates("apps\\hello.EFI", "/", "/apps"), ["/apps/hello.EFI"]);
        assert_eq!(candidates("../x", "/a/b", "/apps"), ["/a/x", "/a/x.efi"]);
        assert_eq!(candidates("/apps/q/hello", "/", ""), ["/apps/q/hello", "/apps/q/hello.efi"]);
        assert_eq!(candidates("x", "/", "")[..], ["/x", "/x.efi"]);   // empty PATH: cwd only
        assert_eq!(candidates("x", "/d", "rel;;/abs"), ["/d/x", "/d/x.efi", "/d/rel/x", "/d/rel/x.efi", "/abs/x", "/abs/x.efi"]);
    }
    #[test]
    fn find_uses_first_file() {
        let present = ["/apps/hello.efi", "/work/hello.efi"];
        let mut seen = 0;
        let r = find_program("hello", "/", "/work:/apps", &mut |p| { seen += 1; present.contains(&p) });
        assert_eq!(r.as_deref(), Some("/work/hello.efi"));
        assert_eq!(seen, 4);                                          // /hello, /hello.efi, /work/hello, /work/hello.efi
        assert_eq!(find_program("nope", "/", "/apps", &mut |_| false), None);
    }
    #[test]
    fn command_line_and_marker() {
        assert_eq!(command_line("/apps/hello.efi", " a \"b c\" "), "hello.efi a \"b c\"");
        assert_eq!(command_line("/apps/hello.efi", ""), "hello.efi");
        assert_eq!(exit_marker(0), "[exit 0x0]");
        assert_eq!(exit_marker(0x2b), "[exit 0x2b]");
        assert_eq!(first_word("hello a b"), "hello");
    }
}
