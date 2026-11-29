# nova-tui: the software text console

The firmware text console only covers about 1280x800 pixels of a bigger framebuffer, so text programs on a 1920x1200 screen
left a black border (the file manager bug). `nova-tui` (Rust, `rust/nova-tui`) draws the character grid itself on the
Graphics Output Protocol framebuffer and therefore uses the whole screen at any resolution.

## Grid
A cell is 6x9 font units (a 5x7 glyph plus one unit of spacing on the right and two below: the second is the line leading, so rows of text do not touch); a unit is `scale` x `scale` pixels, so a cell
is `6*scale` x `9*scale` pixels. The scale comes from the screen height (`choose_scale`):

| height | scale | example | grid |
|---|---|---|---|
| < 480 | 1 | 640x400 | 106x44 |
| < 1800 | 2 | 1920x1200 (12x18 cells) / 1280x800 / 800x600 | 160x66 / 106x44 / 66x33 |
| < 2880 | 3 | 3840x2160 | 213x80 |
| larger | 4 | 5120x2880 | 213x80 |

The scale is lowered when the grid would drop below 64x24. The grid is **centred**: the remainder of the screen (1920x1200: 6 px above and below) is split evenly and stays black, so the last row (the function-key bar) is always fully inside the framebuffer. Box and block characters fill the whole cell so lines join across the leading rows.

## API (`Console<P: Platform>`)
`size()`, `goto`, `clear`, `show_cursor`, `set_color` / `reset_color`, `draw` (at the position, clipped), `put(col,row,attr,text)`,
`print` (terminal style: newline, wrap, scroll), `flush`, `read_key` (blocking, flushes first), `poll_key`, `interrupted`
(Esc / Ctrl-C; other keys stay queued), `suspend` / `resume` (hand the screen to the firmware console or to a child program
and take it back), `close` (restore for the shell; also done on drop).
Keys are the `Key` enum (`Char`, `Enter`, `Tab`, `Backspace`, `Esc`, arrows, `Home`/`End`, `PgUp`/`PgDn`, `Insert`, `Delete`,
`F(1..12)`, `Ctrl(letter)`), mapped from ConIn's scan code + unicode exactly like libs/tui's `os_readkey` pair.

Attributes are UEFI's: foreground 0..15 (low nibble), background 0..7 (bits 4..6). The palette is the firmware console's
(EDK2: `0x000098` blue, `0x989898` light grey, ...), so colours look as before.

## Efficiency: the shadow grid
`Console` keeps the cells it wants (`cells`) and the cells it last drew (`shown`). `flush` walks each row, finds runs of
changed cells, renders the run into one pixel buffer and sends it with a single Blt. Moving the selection bar redraws a
handful of runs instead of the screen. The cursor is a cell in inverse video, part of the same comparison.

## Font
`font_table.rs` is the public-domain 5x7 "glcd" table converted from `src/gui/gfx.c` (ASCII 32..126); g j p q y have 8-row
descender versions. Box-drawing (single and double lines, corners, tees, crosses), block elements, shades and four triangles are
drawn procedurally per scale, so neighbouring cells join without gaps. Any other character shows `?`.

## Layers and tests
`Platform` is the seam: `blit`/`fill` pixels, `poll_raw`/`wait_raw` keys, `restore` (blank the framebuffer, base colour, firmware
cursor on, cursor home), plus optional text-console methods for the fallback when there is no GOP. The UEFI platform
(`nova_tui::uefi::UefiPlatform`: GOP Blt, ConIn, ConOut) is the only unsafe code. Host tests use
`nova_tui::testing::MemPlatform` (feature `std`): a fake framebuffer, scripted keys (`<down>`, `<f5>`, `<^s>`, `<dump>`...),
recorded blits. `cargo test -p nova-tui` or `make test`.
