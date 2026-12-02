//! Behaviour beyond the golden sessions: the whole screen at any resolution, colours, limits and error cases.
mod common;
use common::*;
use logview_core::model::{Entry, LogModel, LogSource, CAP};

#[test]
fn the_view_scales_with_the_screen() {
    // 2560x2112 at scale 2 = 160x66 cells of 8x16: header, 64 log rows, footer; the 40 entries end at the bottom of the list while following
    let s = session_on("<dump>q", (2560, 2112), 2);
    let d = &dumps(&s.out)[0];
    assert_eq!(d.len(), 66);
    assert!(d[0].starts_with(" Nova log   level: verbose   facility: all   FOLLOW   40 of 40 entries"));
    assert!(d[1].starts_with("[    0.000] I kernel   Nova starting"), "all 40 entries fit: {:?}", d[1]);
    assert!(d[40].starts_with("[    5.343] E app"));
    assert_eq!(d[41], "");
    assert!(d[65].starts_with(" 1-6 level"));
    assert_eq!(s.exit.status, 0);
    assert_eq!(s.restored, 1);
}

#[test]
fn colours_follow_the_level_and_the_selection() {
    let s = session("<up><dumpc>q");
    let d = &dumps(&s.out)[0];
    assert!(d[0].starts_with("[1F]"));
    assert!(d[27].starts_with("[70]"), "the selected row is grey: {:?}", d[27]);         // paused after Up: the entry before the last
    let s = session("<dumpc>q");
    let d = &dumps(&s.out)[0];
    assert!(d[9].starts_with("[4F]"), "critical is white on red");
    assert!(d[11].starts_with("[0C]"), "error is red");
    assert!(d[3].starts_with("[0E]"), "warning is yellow");
    assert!(d[5].starts_with("[0B]"), "debug is cyan");
    assert!(d[22].starts_with("[08]"), "verbose is dark grey");
    assert!(d[29].starts_with("[70]"), "footer");
}

#[test]
fn a_tiny_screen_is_refused_and_a_kernel_without_log_service_too() {
    let s = session_on("", (8 * 30, 16 * 5), 1);
    assert_eq!((s.exit.status, s.exit.message.as_str()), (1, "screen too small for logview (need 40x6)"));
    let mut log = FakeLog::new(None);
    log.facilities = 0;
    let mut con = nova_tui::Console::with_scale(nova_tui::testing::MemPlatform::new(1600, 960), 2);
    let e = logview_core::run(&mut con, &mut log);
    assert_eq!(e.status, 1);
    assert!(e.message.contains("no log service"));
}

#[test]
fn escape_cancels_the_search_prompt_and_keeps_the_old_text() {
    let s = session("/abc<esc><dump>/tablet<enter>q");
    let d = &dumps(&s.out)[0];
    assert!(d[0].starts_with(" Nova log"), "viewer goes on after Esc in the prompt");
    assert!(d[29].starts_with(" 1-6"), "footer is back: {:?}", d[29]);
    assert_eq!(s.exit.status, 0);
}

#[test]
fn level_filter_digits_and_sideways_scroll_never_go_out_of_range() {
    let s = session("1<dump><left><left><dump>q");
    let d = dumps(&s.out);
    assert!(d[0][0].contains("level: critical") && d[0][0].contains("1 of 40"), "{:?}", d[0][0]);
    assert!(d[1][1].starts_with("[    2.740] C kernel"));
}

#[test]
fn search_is_case_insensitive_over_text_and_facility() {
    let s = session("/DISK<enter><dump>q");
    let d = &dumps(&s.out)[0];
    assert!(d[0].contains("paused"));
    assert!(d.iter().any(|l| l.contains("volume loaded")));
}

fn model_with(n: usize) -> (LogModel, FakeLog) {
    let mut log = FakeLog::new(None);
    for i in 40..n { log.add((i % 10) as u8, 3, "x"); }
    (LogModel::new(&mut log), log)
}

#[test]
fn the_local_copy_is_trimmed_when_it_is_full() {
    let (mut m, mut log) = model_with(CAP);
    assert_eq!(m.n(), CAP);
    log.add(0, 3, "one more");
    assert_eq!(m.poll(&mut log), 1);
    assert_eq!(m.n(), CAP - CAP / 4 + 1, "the oldest quarter was dropped");
    assert_eq!(m.e.last().unwrap().text, "one more");
    assert_eq!(m.nvis(), m.n(), "the filter was rebuilt");
}

struct Gappy { next_seq: u64 }
impl LogSource for Gappy {
    fn read(&mut self, cursor: u64, _max: usize) -> (Vec<Entry>, u64) {
        if cursor >= 7 { return (vec![], cursor); }
        let first = if cursor == 0 { 0 } else { 5 };                        // the second fetch starts later: entries 2..5 were lost
        let seqs: Vec<u64> = if cursor == 0 { vec![0, 1] } else { vec![first, 6] };
        self.next_seq = seqs.last().unwrap() + 1;
        (seqs.iter().map(|&q| Entry { seq: q, ms: 0, facility: 0, level: 3, text: String::new() }).collect(), self.next_seq)
    }
    fn facility(&mut self, i: usize) -> Option<String> { if i == 0 { Some("kernel".into()) } else { None } }
    fn clear(&mut self) {}
    fn sleep(&mut self) {}
}

#[test]
fn entries_the_kernel_dropped_are_counted_as_lost() {
    let mut g = Gappy { next_seq: 0 };
    let mut m = LogModel::new(&mut g);
    assert_eq!(m.lost, 3, "entries 2, 3 and 4 never arrived");
    assert_eq!(m.poll(&mut g), 0);
}
