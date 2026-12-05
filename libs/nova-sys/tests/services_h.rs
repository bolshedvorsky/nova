//! `Services` and `LogEntry` must stay in sync with libs/libc/include/nova/services.h (the C definition is the source of
//! truth while C programs exist): same version, same function order, same record layout.
use nova_sys::{LogEntry, Services, SERVICES_VERSION};
use std::mem::{offset_of, size_of};

fn header() -> String {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../libs/libc/include/nova/services.h");
    std::fs::read_to_string(p).unwrap()
}

#[test]
fn version_matches_the_header() {
    let h = header();
    let line = h.lines().find(|l| l.starts_with("#define NOVA_SERVICES_VERSION")).unwrap();
    let v: u32 = line.split_whitespace().nth(2).unwrap().parse().unwrap();
    assert_eq!(v, SERVICES_VERSION);
}

#[test]
fn function_order_matches_the_header() {
    // the members of struct NovaServices that are function pointers, in declaration order
    let h = header();
    let body = &h[h.find("typedef struct NovaServices {").unwrap()..];
    let body = &body[..body.find("} NovaServices;").unwrap()];
    let names: Vec<&str> = body.lines().filter_map(|l| {
        let l = l.trim_start();
        if l.starts_with("/*") || l.starts_with('*') { return None; }
        let i = l.find("(*")?;
        let rest = &l[i + 2..];
        Some(&rest[..rest.find(')')?])
    }).collect();
    assert_eq!(names.last(), Some(&"idle_add"));
    let first_log = names.iter().position(|n| *n == "log_write").unwrap();
    assert_eq!(&names[first_log..], ["log_write", "log_read", "log_get_level", "log_set_level", "log_facility", "log_clear", "acct", "read_stdin", "stdout_captured", "entropy", "cores", "job_start", "job_poll", "core_busy_us", "service_register", "service_lookup", "idle_add"]);
    // every function pointer takes 8 bytes after the two u32 header words; `gui` is a pointer too
    let ptr = size_of::<usize>();
    assert_eq!(offset_of!(Services, log_write), 8 + 12 * ptr);
    assert_eq!(offset_of!(Services, log_clear), 8 + 17 * ptr);
    assert_eq!(offset_of!(Services, acct), 8 + 18 * ptr);
    assert_eq!(size_of::<Services>(), 8 + 29 * ptr);
    assert_eq!(names.len(), 28, "every member but version, size and gui (not a function pointer)");
}

#[test]
fn log_entry_layout_matches_the_header() {
    assert_eq!(size_of::<LogEntry>(), 128);
    assert_eq!((offset_of!(LogEntry, seq), offset_of!(LogEntry, ms), offset_of!(LogEntry, facility)), (0, 8, 12));
    assert_eq!((offset_of!(LogEntry, level), offset_of!(LogEntry, len), offset_of!(LogEntry, text)), (13, 14, 16));
    assert!(header().contains("#define NOVA_LOG_TEXT 112"));
}
