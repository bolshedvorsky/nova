//! `WindowPlatform`: the software text console (`nova_tui::Console`) inside a GUI window. A console program (nc, edit,
//! nano, logview) asks `WindowPlatform::open` for a window and falls back to the full-screen firmware platform when there
//! is no desktop session, so the same program runs on the plain shell and as a desktop window.
//!
//! Pixels go to the window surface, keys come from the window's key events, and a close request (the title bar's close
//! gadget) is turned into the program's own quit key, so an editor still asks about unsaved changes.
use crate::api::{Errno, Event, Gui};
use alloc::collections::VecDeque;
use nova_tui::keys::RawKey;
use nova_tui::platform::Platform;

/// Client size of a console window: as big as the 640x400 logical desktop allows below the taskbar and the title bar.
pub const CON_W: i32 = 624;
pub const CON_H: i32 = 340;

/// Shell variable with the handle of the window a text program should draw in (set by the Terminal while it runs one).
pub const HOST_WINDOW: &str = "NOVA_WINDOW";

pub struct WindowPlatform<G: Gui> {
    gui: G,
    win: i32,
    quit: RawKey,
    keys: VecDeque<RawKey>,
    gone: bool,
    /// false when the window belongs to a host (the Terminal): it is not destroyed with the platform
    owned: bool,
    size: (u32, u32),
}

impl<G: Gui> WindowPlatform<G> {
    /// Open the window `title`; `quit` is the key that makes the program leave (injected when the window is closed).
    /// `Err` (usually -ENODEV) when there is no desktop session.
    pub fn open(mut gui: G, title: &str, quit: RawKey) -> Result<WindowPlatform<G>, Errno> {
        let (sw, sh) = gui.screen_size();
        let (w, h) = (CON_W.min(sw.max(1)), CON_H.min((sh - 40).max(1)));
        let win = gui.create_window(title, w, h, 0)?;
        let size = gui.surface(win).map_or((w as u32, h as u32), |s| (s.width() as u32, s.height() as u32));
        Ok(WindowPlatform { gui, win, quit, keys: VecDeque::new(), gone: false, owned: true, size })
    }

    /// Draw into the existing window `win` of this client (the Terminal's own window); it stays open afterwards.
    pub fn attach(mut gui: G, win: i32, quit: RawKey) -> Result<WindowPlatform<G>, Errno> {
        let size = gui.surface(win).map(|s| (s.width() as u32, s.height() as u32)).ok_or(crate::api::EINVAL)?;
        Ok(WindowPlatform { gui, win, quit, keys: VecDeque::new(), gone: false, owned: false, size })
    }

    pub fn gui(&mut self) -> &mut G { &mut self.gui }
    pub fn window(&self) -> i32 { self.win }

    fn take(&mut self, e: Event) {
        match e {
            Event::Key { scan, ch } => self.keys.push_back(RawKey { scan, unicode: ch }),
            Event::Close => self.keys.push_back(self.quit),
            _ => {}
        }
    }
    /// Move every pending window event into the key queue.
    fn pump(&mut self) {
        while let Some(e) = self.gui.poll_event() { if e.win == self.win { self.take(e.ev); } }
    }
}

impl<G: Gui> Platform for WindowPlatform<G> {
    fn pixel_size(&self) -> Option<(u32, u32)> {
        Some(self.size)
    }
    fn blit(&mut self, x: u32, y: u32, w: u32, h: u32, pixels: &[u32]) {
        let Some(s) = self.gui.surface(self.win) else { return };
        let (sw, sh, stride) = (s.width() as usize, s.height() as usize, s.stride());
        let (x, y, w, h) = (x as usize, y as usize, w as usize, h as usize);
        if x >= sw || y >= sh { return; }
        let cw = w.min(sw - x);
        let dst = s.pixels();
        for r in 0..h.min(sh - y) {
            let o = (y + r) * stride + x;
            if o + cw <= dst.len() && (r + 1) * w <= pixels.len() { dst[o..o + cw].copy_from_slice(&pixels[r * w..r * w + cw]); }
        }
        self.gui.present(self.win, x as i32, y as i32, w as i32, h as i32);
    }
    fn fill(&mut self, x: u32, y: u32, w: u32, h: u32, color: u32) {
        if let Some(s) = self.gui.surface(self.win) { s.rect(x as i32, y as i32, w as i32, h as i32, color); }
        self.gui.present(self.win, x as i32, y as i32, w as i32, h as i32);
    }
    fn poll_raw(&mut self) -> Option<RawKey> {
        if self.keys.is_empty() { self.pump(); }
        self.keys.pop_front()
    }
    fn wait_raw(&mut self) {
        while self.keys.is_empty() {
            match self.gui.wait_event(-1) {
                Ok(Some(e)) => { if e.win == self.win { self.take(e.ev); } }
                Ok(None) => {}
                Err(_) => { self.keys.push_back(self.quit); }      // the window is gone: ask the program to leave
            }
        }
    }
    /// The window is not handed back to the firmware: it stays and is destroyed when the platform is dropped.
    fn restore(&mut self) {}
}

impl<G: Gui> Drop for WindowPlatform<G> {
    fn drop(&mut self) { if !self.gone { self.gone = true; if self.owned { self.gui.destroy_window(self.win); } } }
}
