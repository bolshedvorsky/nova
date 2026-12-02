//! The seam between the console logic and the machine: pixels out, keys in.
use crate::keys::RawKey;

pub trait Platform {
    /// Framebuffer size in pixels, None when there is no graphics output (then the firmware text console is used).
    fn pixel_size(&self) -> Option<(u32, u32)>;
    /// Copy `w`*`h` pixels (0x00RRGGBB, rows contiguous) to the screen at (x,y).
    fn blit(&mut self, x: u32, y: u32, w: u32, h: u32, pixels: &[u32]);
    /// Fill a rectangle with one colour.
    fn fill(&mut self, x: u32, y: u32, w: u32, h: u32, color: u32);

    /// Copy a rectangle upwards on the screen (scrolling). False (nothing done) when the platform cannot: the console
    /// then redraws the cells instead.
    fn move_up(&mut self, _x: u32, _src_y: u32, _dst_y: u32, _w: u32, _h: u32) -> bool { false }

    /// Next key if one is waiting (ConIn ReadKeyStroke).
    fn poll_raw(&mut self) -> Option<RawKey>;
    /// Block until a key is waiting (WaitForEvent on ConIn).
    fn wait_raw(&mut self);

    /// The text attribute the program was started with (restored by `reset_color`).
    fn base_attr(&self) -> u8 { 0x07 }
    /// Firmware text console size (text mode only).
    fn text_size(&self) -> (usize, usize) { (80, 25) }
    /// Firmware text console: put `text` at (col,row) with `attr` (text mode only).
    fn text_put(&mut self, _col: usize, _row: usize, _attr: u8, _text: &[char]) {}
    /// Firmware text console: cursor position and visibility (text mode only).
    fn text_cursor(&mut self, _col: usize, _row: usize, _visible: bool) {}
    /// Colour for the firmware text output (`print`).
    fn text_attr(&mut self, _attr: u8) {}
    /// Plain firmware text output (used while the console is suspended).
    fn print(&mut self, _s: &str) {}
    /// Hand the screen back to the firmware: framebuffer blank, text cursor on, base colour, cursor home.
    fn restore(&mut self);
    /// Test hook: does the platform want to see the screen text whenever the program waits for a key?
    fn wants_snapshots(&self) -> bool { false }
    /// Test hook: called when the program waits for a key, with the grid as text (only if `wants_snapshots`).
    fn idle(&mut self, _screen: &[alloc::string::String]) {}
    /// Test hook: the colour attribute of the first cell of every row, called just before `idle`.
    fn idle_attrs(&mut self, _first_cells: &[u8]) {}
    /// The console takes the screen again after `restore` (hide the firmware cursor).
    fn reclaim(&mut self) {}
}
