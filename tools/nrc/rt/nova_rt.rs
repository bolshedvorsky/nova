// A stand-in for libs/nova-rt, for programs nrc compiles: nrc cannot compile the real one yet. Only what apps/hello
// uses. `nova_main!` and `println!` are known to the compiler.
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
