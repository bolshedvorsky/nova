// A stand-in for libs/nova-rt, for programs nrc compiles: nrc cannot compile the real one yet. Only what apps/hello
// and apps/gopmodes use. `nova_main!` and `println!` are known to the compiler.
//   nrc --extern nova_sys=/usr/src/nova-sys/lib.rs --extern nova_rt=/usr/src/nrc/rt/nova_rt.rs main.rs -o hello.efi

use nova_sys::{Services, SystemTable, NOVA_SERVICES_GUID, SUCCESS};

extern "C" {
    fn system_table() -> *mut u8;
}

/// The kernel's services table; None when the program was not started by Nova.
pub unsafe fn services() -> Option<&'static Services> {
    let st = system_table() as *mut SystemTable;
    let bs = (*st).boot_services;
    let mut found = 0 as *mut u8;
    if ((*bs).locate_protocol)(&NOVA_SERVICES_GUID, 0 as *mut u8, &mut found) != SUCCESS {
        return None;
    }
    Some(&*(found as *mut Services))
}

/// The shell's current directory ("/" without Nova).
pub unsafe fn cwd() -> String {
    let mut buf = [0u8; 256];
    let mut out = String::from("/");
    if let Some(s) = services() {
        if (s.shell_getcwd)(buf.as_mut_ptr(), 256) >= 0 {
            out.clear();
            let mut i: usize = 0;
            while i < 256 && buf[i] != 0 {
                out.push(buf[i] as char);
                i += 1;
            }
        }
    }
    out
}

/// Milliseconds the machine has been up (0 without Nova).
pub unsafe fn ms() -> u64 {
    match services() {
        Some(s) => (s.ms)(),
        None => 0,
    }
}

/// The graphics output, as `nova_rt::devices` gives it (apps/gopmodes).
pub mod devices {
    use nova_sys::{Gop, GopInfo, SystemTable, Status, GOP_GUID, SUCCESS, UNSUPPORTED};

    #[derive(Clone, Copy)]
    pub struct GopSummary { pub current: u32, pub max: u32, pub hres: u32, pub vres: u32, pub format: u32, pub framebuffer_kb: u64 }
    #[derive(Clone, Copy)]
    pub struct GopModeInfo { pub index: u32, pub hres: u32, pub vres: u32, pub format: u32 }

    unsafe fn gop() -> Option<*mut Gop> {
        let st = super::system_table() as *mut SystemTable;
        let mut p = 0 as *mut u8;
        if ((*(*st).boot_services).locate_protocol)(&GOP_GUID, 0 as *mut u8, &mut p) != SUCCESS || p.is_null() {
            return None;
        }
        Some(p as *mut Gop)
    }

    pub unsafe fn gop_summary() -> Option<GopSummary> {
        let g = gop()?;
        let m = (*g).mode;
        if m.is_null() || (*m).info.is_null() {
            return None;
        }
        let i = (*m).info;
        Some(GopSummary { current: (*m).mode, max: (*m).max_mode, hres: (*i).hres, vres: (*i).vres, format: (*i).pixel_format, framebuffer_kb: (*m).frame_buffer_size / 1024 })
    }

    pub unsafe fn gop_modes() -> Vec<GopModeInfo> {
        let mut v: Vec<GopModeInfo> = Vec::new();
        let g = match gop() {
            Some(g) => g,
            None => return v,
        };
        let max = (*(*g).mode).max_mode;
        let mut index: u32 = 0;
        while index < max {
            let mut size: usize = 0;
            let mut i = 0 as *mut GopInfo;
            if ((*g).query_mode)(g, index, &mut size, &mut i) == SUCCESS && !i.is_null() {
                v.push(GopModeInfo { index: index, hres: (*i).hres, vres: (*i).vres, format: (*i).pixel_format });
            }
            index += 1;
        }
        v
    }

    pub unsafe fn gop_set_mode(n: u32) -> Status {
        match gop() {
            Some(g) => ((*g).set_mode)(g, n),
            None => UNSUPPORTED,
        }
    }
}
