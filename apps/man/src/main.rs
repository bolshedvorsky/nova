//! man: the Nova manual. With no argument (or a page name) a full-screen viewer; `-l`, `-k word` and `-p name` print plain
//! text. The pages and the viewer are in `man-core`.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use nova_gui::uefi::console_window;
use nova_rt::{nova_main, print, println};
use nova_tui::keys::Key;
use nova_tui::platform::Platform;
use nova_tui::uefi::UefiPlatform;
use nova_tui::Console;

/// Text width for plain output.
const WIDTH: usize = 78;

fn page_or_complain(name: &str) -> Option<&'static man_core::Page> {
    let p = man_core::find(name);
    if p.is_none() {
        println!("man: no manual page for '{}'. `man -k {}` searches the summaries, `man -l` lists everything.", name, name);
    }
    p
}

fn captured() -> bool { nova_rt::services().is_some_and(|s| s.version >= 6 && unsafe { (s.stdout_captured)() } != 0) }

fn main(args: &[String]) -> usize {
    let rest: Vec<&String> = args.iter().skip(1).collect();
    match rest.first().map(|s| s.as_str()) {
        Some("-l") => { print!("{}", man_core::index_text(&man_core::all())); 0 }
        Some("-k") => {
            let Some(w) = rest.get(1) else { println!("usage: man -k word"); return 2 };
            let found = man_core::search(w);
            if found.is_empty() { println!("man: nothing about '{}'", w); return 1; }
            print!("{}", man_core::index_text(&found));
            0
        }
        Some("-p") => {
            let Some(n) = rest.get(1) else { println!("usage: man -p name"); return 2 };
            match page_or_complain(n) { Some(p) => { print!("{}", man_core::plain(p, WIDTH)); 0 } None => 1 }
        }
        Some(s) if s.starts_with('-') => { println!("usage: man [name | -l | -k word | -p name]"); 2 }
        Some(n) => { let Some(p) = page_or_complain(n) else { return 1 }; view(Some(p)) }
        None => view(None),
    }
}

/// The viewer in the desktop window the Terminal hands over, or on the console; plain text when the output is piped.
fn view(first: Option<&'static man_core::Page>) -> usize {
    if let Some(p) = console_window("Manual", Key::F(10).to_raw()) { return go(Console::new(p), first); }
    if captured() {
        match first { Some(p) => print!("{}", man_core::plain(p, WIDTH)), None => print!("{}", man_core::index_text(&man_core::all())) }
        return 0;
    }
    go(Console::new(UefiPlatform::new()), first)
}

fn go<P: Platform>(mut console: Console<P>, first: Option<&'static man_core::Page>) -> usize {
    let status = man_core::viewer::run(&mut console, first, &mut || nova_rt::sleep_ms(30));
    console.close();
    if status != 0 { nova_rt::println!("man: the screen is too small (40x6 needed)"); }
    status as usize
}

nova_main!(main);
