//! Host tests of the display module: port of tests/host_display.c (the `mode` output is compared byte for byte with
//! tests/cases/display.expected), plus 31 modes, apply_saved with a mode the firmware lacks, and the graphics maths.
use super::gfx::testing::FakeGfx;
use super::gfx::*;
use super::*;
use crate::io::testing::TestIo;
use alloc::vec::Vec;
use std::fmt::Write;

/// A fake firmware: a mode list, the current mode; every SetMode is logged into a transcript.
struct FakeFw { modes: Vec<(u32, u32)>, cur: u32, log: String }
impl Modes for FakeFw {
    fn count(&self) -> u32 { self.modes.len() as u32 }
    fn current(&self) -> Option<u32> { Some(self.cur) }
    fn info(&self, i: u32) -> Option<(u32, u32)> { self.modes.get(i as usize).copied() }
    fn set(&mut self, i: u32) -> bool {
        let Some(&(w, h)) = self.modes.get(i as usize) else { return false };
        self.cur = i;
        writeln!(self.log, "[firmware: SetMode({}) -> {}x{}]", i, w, h).unwrap();
        true
    }
}
/// nova.ini as a string; every write is logged like the C test's disk_save (without the final newline).
struct FakeIni { text: String, log: String }
impl IniStore for FakeIni {
    fn read(&self) -> String { self.text.clone() }
    fn write(&mut self, t: &str) -> bool {
        self.text = t.into();
        writeln!(self.log, "[disk_save nova.ini: {}]", t.strip_suffix('\n').unwrap_or(t)).unwrap();
        true
    }
}

/// The whole transcript in the order things happen: command echo, firmware lines, disk lines, command output.
struct Rig { fw: FakeFw, ini: FakeIni, out: String }
impl Rig {
    fn new(modes: &[(u32, u32)], cur: u32) -> Rig {
        Rig { fw: FakeFw { modes: modes.to_vec(), cur, log: String::new() }, ini: FakeIni { text: String::new(), log: String::new() }, out: String::new() }
    }
    fn flush_logs(&mut self) {
        self.out.push_str(&core::mem::take(&mut self.fw.log));
        self.out.push_str(&core::mem::take(&mut self.ini.log));
    }
    fn run(&mut self, line: &str) {
        self.out.push_str(&format!("> {}\n", line));
        let mut io = TestIo::new();
        let args = line.strip_prefix("mode").unwrap_or("").trim_start_matches(' ');
        mode_command(&mut io, &mut self.fw, &mut self.ini, args);
        self.flush_logs();
        self.out.push_str(&io.out);
    }
    fn boot(&mut self) {
        let ini = self.ini.text.clone();
        apply_saved_with(&mut self.fw, &ini);
        self.flush_logs();
    }
}

#[test]
fn golden_from_the_c_test() {
    let mut r = Rig::new(&[(640, 480), (1280, 800), (1920, 1200), (2560, 1600)], 1);
    for l in ["mode", "mode 2", "mode 2560x1600", "mode 1234x567", "mode 9", "mode banana", "mode 1280X800"] { r.run(l); }
    r.out.push_str("-- boot: saved resolution applied when different --\n");
    r.fw.cur = 0;
    r.boot();
    r.out.push_str(&format!("current mode now {}\n", r.fw.cur));
    r.run("mode default");
    r.fw.cur = 0;
    r.boot();
    r.out.push_str(&format!("after default, current mode stays {}\n", r.fw.cur));
    r.ini.text = "theme=blue\nresolution=1920x1200\nsound=off\n".into();
    r.out.push_str("-- existing ini keeps other keys --\n");
    r.run("mode 1280x800");
    r.out.push_str(&format!("ini now: [{}]\n", r.ini.text));
    assert_eq!(r.out, include_str!("../../../tests/cases/display.expected"));
}

fn vm_modes() -> Vec<(u32, u32)> {
    let w = [640, 800, 1024, 1280, 1280, 1366, 1440, 1600, 1680, 1920, 1920, 2048, 2160, 2304, 2560, 2560, 2880, 3000, 3200, 3440, 3840, 3840, 4096, 4096, 5120, 5120, 5760, 6016, 6144, 7168, 7680];
    let h = [480, 600, 768, 720, 800, 768, 900, 900, 1050, 1080, 1200, 1152, 1440, 1440, 1440, 1600, 1620, 2000, 1800, 1440, 2160, 2400, 2160, 2304, 2880, 3200, 3240, 3384, 3456, 4032, 4320];
    w.iter().zip(h.iter()).map(|(&a, &b)| (a, b)).collect()
}

#[test]
fn thirty_one_modes_list_marks_and_pads() {
    let m = vm_modes();
    assert_eq!(m.len(), 31);
    let mut r = Rig::new(&m, 4);
    r.ini.text = "startup=gui\nresolution=1920x1200\nloglevel=debug\n".into();
    r.run("mode list");
    let lines: Vec<&str> = r.out.lines().collect();
    assert_eq!(lines.len(), 1 + 1 + 31 + 1);                              // echo, heading, 31 modes, usage
    assert_eq!(lines[2], "   0: 640x480");
    assert_eq!(lines[5], "   3: 1280x720");
    assert_eq!(lines[6], "   4: 1280x800   (exact 2x for graphics programs)   <-- current");
    assert_eq!(lines[12], "  10: 1920x1200   (exact 3x for graphics programs)   [saved default]");
    assert_eq!(lines[32], "  30: 7680x4320");                                // 4320 is not a multiple of 400: no "exact" note
    assert!(r.fw.log.is_empty() && r.ini.log.is_empty());                 // listing changes nothing
}

#[test]
fn errors_and_switching_keep_other_ini_keys() {
    let mut r = Rig::new(&vm_modes(), 0);
    r.ini.text = "startup=gui\nloglevel=debug\nlog.disk=verbose\nresolution=640x480\n".into();
    for l in ["mode 31", "mode 99999999999", "mode 12x", "mode -1", "mode 1x1", "mode 10 extra words"] { r.run(l); }
    assert_eq!(r.out.matches("no such mode; type `mode` for the list\n").count(), 3);
    assert!(r.out.contains("usage: mode [list | <number> | <width>x<height> | default]\n"));
    assert_eq!(r.fw.cur, 10);                                            // extra words after the argument are ignored
    assert_eq!(r.ini.text, "startup=gui\nloglevel=debug\nlog.disk=verbose\nresolution=1920x1200\n");
    r.run("mode default");
    assert_eq!(r.ini.text, "startup=gui\nloglevel=debug\nlog.disk=verbose\n");
    assert!(r.out.contains("saved resolution removed"));
}

#[test]
fn failed_switch_reports_and_saves_nothing() {
    struct Dead(FakeFw);
    impl Modes for Dead {
        fn count(&self) -> u32 { self.0.count() }
        fn current(&self) -> Option<u32> { self.0.current() }
        fn info(&self, i: u32) -> Option<(u32, u32)> { self.0.info(i) }
        fn set(&mut self, _i: u32) -> bool { false }
    }
    let mut fw = Dead(FakeFw { modes: vm_modes(), cur: 0, log: String::new() });
    let mut ini = FakeIni { text: "a=b\n".into(), log: String::new() };
    let mut io = TestIo::new();
    mode_command(&mut io, &mut fw, &mut ini, "3");
    assert_eq!(io.out, "could not switch to that mode\n");
    assert_eq!(ini.text, "a=b\n");
    let mut none = Dead(FakeFw { modes: vec![], cur: 0, log: String::new() });
    let mut io = TestIo::new();
    mode_command(&mut io, &mut none, &mut ini, "");
    assert_eq!(io.out, "no graphics output\n");
}

#[test]
fn apply_saved_with_a_mode_the_firmware_does_not_offer() {
    let mut fw = FakeFw { modes: vm_modes(), cur: 0, log: String::new() };
    apply_saved_with(&mut fw, "resolution=1234x567\n");
    assert_eq!((fw.cur, fw.log.as_str()), (0, ""));                      // warned, nothing switched
    apply_saved_with(&mut fw, "resolution=garbage\nstartup=gui\n");
    assert_eq!(fw.cur, 0);
    apply_saved_with(&mut fw, "resolution=640x480\n");                   // already active: no SetMode
    assert_eq!(fw.log, "");
    apply_saved_with(&mut fw, "startup=gui\nresolution=1920x1200\n");
    assert_eq!((fw.cur, fw.log.as_str()), (10, "[firmware: SetMode(10) -> 1920x1200]\n"));
}

#[test]
fn registered_command_exists_and_reports_no_graphics_on_the_host() {
    let mut reg = cmd::Registry::new();                                  // a local registry: the global one is shared by parallel tests
    reg.register_all("display", &commands());
    let c = reg.find("MODE").expect("mode registered");
    assert_eq!((c.group, c.usage), (Some("System"), "mode [number | WxH | default]"));
    let mut io = TestIo::new();
    let mut fs = nova_fs::std_fs::StdFs::new(&std::env::temp_dir(), "/");
    let mut cx = Cx { io: &mut io, fs: &mut fs, status: 0 };
    (c.run)(&mut cx, "list");
    assert_eq!(io.out, "no graphics output\n");
}

// ---------------------------------------------------------------- graphics maths
#[test]
fn scale_and_centre() {
    let l = |w, h| { let i = layout(w, h); (i.scale, i.logical_w, i.logical_h, i.org_x, i.org_y) };
    assert_eq!(l(640, 480), (1, 640, 480, 0, 0));
    assert_eq!(l(800, 600), (1, 800, 600, 0, 0));
    assert_eq!(l(1280, 800), (2, 640, 400, 0, 0));
    assert_eq!(l(1920, 1200), (2, 960, 600, 0, 0));
    assert_eq!(l(2561, 1601), (2, 1280, 800, 0, 0));                      // the odd pixel stays a border
    assert_eq!(l(3840, 2160), (2, 1920, 1080, 0, 0));
    assert_eq!(l(320, 200), (1, 640, 400, 0, 0));                         // smaller than the minimum picture: it is clipped
    let i = layout(1920, 1200);
    assert_eq!((i.screen_w, i.screen_h), (1920, 1200));
}

#[test]
fn frame_scaling() {
    let mut out = Vec::new();
    scale_frame(&[1, 2, 3, 4], 2, 2, 3, &mut out);
    assert_eq!(out.len(), 36);
    assert_eq!(&out[0..6], &[1, 1, 1, 2, 2, 2]);
    assert_eq!(&out[6..12], &out[0..6]);
    assert_eq!(&out[12..18], &out[0..6]);
    assert_eq!(&out[18..24], &[3, 3, 3, 4, 4, 4]);
    assert_eq!(&out[30..36], &out[18..24]);
    scale_frame(&[9], 1, 1, 1, &mut out);                                 // buffer is reused and resized
    assert_eq!(out, [9]);
}

#[test]
fn tablet_mapping_to_logical_pixels() {
    let info = layout(1920, 1200);                                        // a 960x600 desktop at 2x
    let mut p = PointerState::new(&info);
    assert_eq!(p.get(), None);
    p.tablet(&info, 0x4000, 0x4000, 1);
    assert_eq!(p.get(), Some((480, 300, 1)));
    p.tablet(&info, 0x7FFF, 0x7FFF, 0x0B);
    assert_eq!(p.get(), Some((959, 599, 3)));                             // corner stays inside the frame; the unused bit is dropped
    p.tablet(&info, 0, 0, 4);
    assert_eq!(p.get(), Some((0, 0, 4)));                                 // middle button is bit 2
    let info = layout(1280, 800);
    p.tablet(&info, 0x4000, 0x4000, 0);
    assert_eq!(p.get(), Some((320, 200, 0)));
    let info = layout(3840, 2160);                                        // 1920x1080 at 2x, no border
    p.tablet(&info, 0, 0, 0);
    assert_eq!(p.get(), Some((0, 0, 0)));
    p.tablet(&info, 0x4000, 0x4000, 0);
    assert_eq!(p.get(), Some((960, 540, 0)));
    p.tablet(&info, 0x7FFF, 0x7FFF, 0);
    assert_eq!(p.get(), Some((1919, 1079, 0)));
}

#[test]
fn absolute_and_relative_pointers() {
    let info = layout(1280, 800);
    let mut p = PointerState::new(&info);
    p.absolute(&info, (32768, 32768), ((0, 0), (65535, 65535)), 3);       // the middle of a 16-bit device
    assert_eq!(p.get(), Some((320, 200, 3)));
    p.absolute(&info, (0, 0), ((0, 0), (0, 0)), 0xFF);                    // degenerate range does not divide by zero
    assert_eq!(p.get(), Some((0, 0, 3)));
    let mut q = PointerState::new(&info);
    assert_eq!(q.get(), None);
    q.relative(&info, 5, -7, true, false);
    assert_eq!(q.get(), Some((325, 193, 1)));                             // starts in the middle of the frame
    q.relative(&info, 1000, 1000, false, true);
    assert_eq!(q.get(), Some((639, 399, 2)));
    q.relative(&info, -1000, -1000, false, false);
    assert_eq!(q.get(), Some((0, 0, 0)));
}

#[test]
fn the_gui_can_run_on_a_fake_screen() {
    fn session(g: &mut dyn Gfx) -> Option<(GfxInfo, Option<(i32, i32, u32)>)> {
        let info = g.open()?;
        g.present(&vec![7u32; (info.logical_w * info.logical_h) as usize]);
        let p = g.pointer();
        g.close();
        Some((info, p))
    }
    let mut f = FakeGfx::new(1920, 1200);
    f.pointer_script.push_back((10, 20, 1));
    let (info, p) = session(&mut f).unwrap();
    assert_eq!((info.scale, p), (2, Some((10, 20, 1))));
    assert_eq!((f.frames.len(), f.frames[0].len(), f.closes, f.opened), (1, 960 * 600, 1, false));
    let mut none = FakeGfx::new(800, 600);
    none.has_gfx = false;
    assert!(session(&mut none).is_none());
    // the host build of the real backend: no GOP
    assert!(open().is_none() && pointer().is_none() && key_poll().is_none());
}
