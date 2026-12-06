# nova-tui: the software text console

The firmware text console only covers about 1280x800 pixels of a bigger framebuffer, so text on a 1920x1200 screen would leave
a black border. `nova-tui` (Rust, `libs/nova-tui`) draws the character grid itself on the Graphics Output Protocol
framebuffer and therefore uses the whole screen at any resolution. The kernel's own console (`textcon`) is built on it too.

## Grid
A cell is 8x16 font pixels (Terminus), scaled by an integer `scale`, so it is `8*scale` x `16*scale` screen pixels. The scale comes from the
screen height (`choose_scale`; `console_scale=1..4` in `nova.ini` overrides it):

| height | scale | example | grid |
|---|---|---|---|
| < 480 | 1 | 640x400 | 80x25 |
| < 1800 | 2 | 1920x1200 / 1280x800 | 120x37 / 80x25 |
| < 2880 | 3 | 3840x2160 | 160x45 |
| larger | 4 | 5120x2880 | 160x45 |

The scale is lowered when the grid would drop below 64x24 (800x600 gets scale 1). The grid is **centred**: the remainder of the screen is split evenly and stays black, so the last row (the function-key bar) is always fully inside the framebuffer. Box and block characters fill the whole cell so lines join across rows.

## API (`Console<P: Platform>`)
`size()`, `goto`, `clear`, `show_cursor`, `set_color` / `reset_color`, `draw` (at the position, clipped), `put(col,row,attr,text)`,
`print` (terminal style: newline, wrap, scroll), `flush`, `read_key` (blocking, flushes first), `poll_key`, `interrupted`
(Esc / Ctrl-C; other keys stay queued), `suspend` / `resume` (hand the screen to the firmware console or to a child program
and take it back), `close` (restore for the shell; also done on drop).
Keys are the `Key` enum (`Char`, `Enter`, `Tab`, `Backspace`, `Esc`, arrows, `Home`/`End`, `PgUp`/`PgDn`, `Insert`, `Delete`,
`F(1..12)`, `Ctrl(letter)`), mapped from ConIn's scan code + unicode.

Attributes are UEFI's: foreground 0..15 (low nibble), background 0..7 (bits 4..6). The palette is the firmware console's
(EDK2: `0x000098` blue, `0x989898` light grey, ...), so colours look as before.

## Efficiency: the shadow grid
`Console` keeps the cells it wants (`cells`) and the cells it last drew (`shown`). `flush` walks each row, finds runs of
changed cells, renders the run into one pixel buffer and sends it with a single Blt. Moving the selection bar redraws a
handful of runs instead of the screen. The cursor is a cell in inverse video, part of the same comparison.

## Font
The glyphs are [Terminus](../libs/nova-tui/OFL.TXT) 4.49.1 (SIL Open Font License; the one third-party piece in the tree, an owner-approved
exception), ASCII 32..126, generated into `terminus.rs` from the BDF files. Odd scales use the 8x16 face; even scales use the 16x32
face, so 2x text has its own pixels rather than doubled ones. Box-drawing (single and double lines, corners, tees, crosses), block
elements, shades and a few arrows are drawn procedurally per scale, so neighbouring cells join without gaps. Any other character shows `?`.

## Layers and tests
`Platform` is the seam: `blit`/`fill` pixels, `poll_raw`/`wait_raw` keys, `restore` (blank the framebuffer, base colour, firmware
cursor on, cursor home), plus optional text-console methods for the fallback when there is no GOP. The UEFI platform
(`nova_tui::uefi::UefiPlatform`: GOP Blt, ConIn, ConOut) is the only unsafe code. Host tests use
`nova_tui::testing::MemPlatform` (feature `std`): a fake framebuffer, scripted keys (`<down>`, `<f5>`, `<^s>`, `<dump>`...),
recorded blits. `cargo test -p nova-tui` or `make test`.
