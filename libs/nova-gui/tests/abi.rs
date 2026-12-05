//! The Rust bindings of the GUI table and the services v4 log functions against the C headers (field order = offsets).
use core::mem::{offset_of, size_of};
use nova_sys::gui::*;
use nova_sys::{LogEntry, Services};

fn header(name: &str) -> String {
    let p = format!("{}/../../libs/libc/include/nova/{}", env!("CARGO_MANIFEST_DIR"), name);
    std::fs::read_to_string(p).unwrap()
}

/// Names of the function-pointer members `(*name)` in order of appearance inside `struct_name { ... }`.
fn fn_members(src: &str, struct_name: &str) -> Vec<String> {
    let end = src.find(&format!("}} {};", struct_name)).unwrap();
    let start = src[..end].rfind("typedef struct").unwrap();
    let body = &src[start..end];
    let mut out = Vec::new();
    let mut rest = body;
    while let Some(i) = rest.find("(*") {
        let after = &rest[i + 2..];
        let j = after.find(')').unwrap();
        out.push(after[..j].to_string());
        rest = &after[j..];
    }
    out
}

#[test]
fn gui_table_matches_gui_h() {
    let names = fn_members(&header("gui.h"), "NovaGui");
    let rust: Vec<(&str, usize)> = vec![
        ("create_window", offset_of!(Gui, create_window)), ("destroy_window", offset_of!(Gui, destroy_window)),
        ("get_surface", offset_of!(Gui, get_surface)), ("present", offset_of!(Gui, present)),
        ("wait_event", offset_of!(Gui, wait_event)), ("poll_event", offset_of!(Gui, poll_event)),
        ("set_title", offset_of!(Gui, set_title)), ("set_icon", offset_of!(Gui, set_icon)),
        ("move_window", offset_of!(Gui, move_window)), ("resize_window", offset_of!(Gui, resize_window)),
        ("raise_window", offset_of!(Gui, raise_window)), ("focus_window", offset_of!(Gui, focus_window)),
        ("set_state", offset_of!(Gui, set_state)), ("get_info", offset_of!(Gui, get_info)),
        ("set_fullscreen", offset_of!(Gui, set_fullscreen)), ("screen_size", offset_of!(Gui, screen_size)),
        ("launch", offset_of!(Gui, launch)), ("run_console", offset_of!(Gui, run_console)), ("ms", offset_of!(Gui, ms)),
        ("proc_info", offset_of!(Gui, proc_info)), ("sys_info", offset_of!(Gui, sys_info)),
        ("clip_set", offset_of!(Gui, clip_set)), ("clip_get", offset_of!(Gui, clip_get)),
    ];
    assert_eq!(names.len(), rust.len(), "C members: {:?}", names);
    for (i, n) in names.iter().enumerate() {
        assert_eq!(rust[i].0, n, "member {} differs", i);
        assert_eq!(rust[i].1, 8 + 8 * i, "offset of {}", n);     // two u32, then one 8-byte pointer per function
    }
    assert_eq!(size_of::<Gui>(), 8 + 8 * names.len());
}

#[test]
fn gui_structs_have_the_c_sizes() {
    assert_eq!(size_of::<GuiEvent>(), 7 * 4);        // type, win, a, b, c, d, ms
    assert_eq!(size_of::<GuiInfo>(), 7 * 4);
    assert_eq!(size_of::<nova_sys::gui::GuiProc>(), 96);
    assert_eq!(size_of::<nova_sys::gui::GuiSys>(), 64);
    assert_eq!(size_of::<GuiSurface>(), 8 + 3 * 4 + 4);
    assert_eq!(size_of::<LogEntry>(), 128);
    assert_eq!(offset_of!(LogEntry, text), 16);
}

#[test]
fn gui_constants_match_gui_h() {
    let h = header("gui.h");
    for (name, val) in [("NGUI_EV_KEY", ev::KEY), ("NGUI_EV_MOUSE", ev::MOUSE), ("NGUI_EV_BUTTON", ev::BUTTON), ("NGUI_EV_FOCUS", ev::FOCUS),
                        ("NGUI_EV_CLOSE", ev::CLOSE), ("NGUI_EV_RESIZE", ev::RESIZE)] {
        let line = h.lines().find(|l| l.trim_start().starts_with(name)).unwrap();
        assert!(line.contains(name));
        // enumerators are consecutive from NGUI_EV_NONE = 0
        let order = ["NGUI_EV_NONE", "NGUI_EV_KEY", "NGUI_EV_MOUSE", "NGUI_EV_BUTTON", "NGUI_EV_FOCUS", "NGUI_EV_CLOSE", "NGUI_EV_RESIZE"];
        assert_eq!(order.iter().position(|n| *n == name).unwrap() as i32, val);
    }
    for (name, val) in [("NGUI_WF_RESIZABLE", wf::RESIZABLE), ("NGUI_WF_NOFRAME", wf::NOFRAME), ("NGUI_WF_DESKTOP", wf::DESKTOP),
                        ("NGUI_WF_FULLSCREEN", wf::FULLSCREEN), ("NGUI_WF_NOMIN", wf::NOMIN)] {
        let line = h.lines().find(|l| l.contains(name) && l.contains('=')).unwrap();
        let num: u32 = line.split('=').nth(1).unwrap().trim().split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap();
        assert_eq!(num, val, "{}", name);
    }
}

#[test]
fn services_v4_log_functions_match_services_h() {
    let names = fn_members(&header("services.h"), "NovaServices");
    let at = |n: &str| names.iter().position(|x| x == n).unwrap();
    // the log functions are the last six, in this order, right after `pointer`
    let rust = [("pointer", offset_of!(Services, pointer)), ("log_write", offset_of!(Services, log_write)),
                ("log_read", offset_of!(Services, log_read)), ("log_get_level", offset_of!(Services, log_get_level)),
                ("log_set_level", offset_of!(Services, log_set_level)), ("log_facility", offset_of!(Services, log_facility)),
                ("log_clear", offset_of!(Services, log_clear))];
    for w in rust.windows(2) { assert_eq!(w[1].1, w[0].1 + 8, "{} follows {}", w[1].0, w[0].0); }
    for (n, _) in rust { assert!(names.iter().any(|x| x == n), "{} in services.h", n); }
    assert_eq!(at("log_clear") + 1, at("acct"), "version 5 appends acct right after the log functions");
    assert_eq!(at("acct") + 1, at("read_stdin"), "version 6 appends the standard streams");
    assert_eq!(at("read_stdin") + 2, at("entropy"), "version 7");
    assert_eq!(at("entropy") + 1, at("cores"), "version 8");
    assert_eq!(at("cores") + 4, at("service_register"), "version 9: resident services");
    assert_eq!(at("service_register") + 3, names.len());
    assert_eq!(offset_of!(Services, acct), offset_of!(Services, log_clear) + 8);
    assert!(at("pointer") < at("log_write"));
    assert_eq!(rust[0].1, offset_of!(Services, gui) + 8);
}
