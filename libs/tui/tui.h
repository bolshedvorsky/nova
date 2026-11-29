/*
 * libs/tui - a small text-UI library for Nova's full-screen programs (the editors, the file manager).
 *
 * It is the screen/keyboard layer those programs used to get from the kernel (os_*), now implemented directly on the
 * UEFI text protocols (ConOut / ConIn) through <nova/uefi.h>, so each program is a separate, self-contained image.
 * The interface is a plain C one on purpose: the host tests link the same programs against tests/host_tui.c, which
 * has a fake screen and scripted keys, so the application logic runs unchanged on the Mac.
 *
 * Coordinates are text cells (column, row) from the top-left. Colours are UEFI text attributes
 * (low nibble = foreground, high nibble = background).
 */
#ifndef NOVA_TUI_H
#define NOVA_TUI_H
typedef unsigned char      u8;
typedef unsigned short     u16;
typedef unsigned int       u32;
typedef unsigned long long u64;
typedef u64                UINTN;
typedef u16                CHAR16;

/* Key codes in the `scan` value os_readkey returns (UEFI scan codes); printable keys come back as the character. */
enum { TK_UP = 1, TK_DOWN = 2, TK_RIGHT = 3, TK_LEFT = 4, TK_HOME = 5, TK_END = 6, TK_DEL = 8,
       TK_PGUP = 9, TK_PGDN = 10, TK_F1 = 11, TK_F2, TK_F3, TK_F4, TK_F5, TK_F6, TK_F7, TK_F8, TK_F9, TK_F10 = 20,
       TK_F11 = 21, TK_F12 = 22, TK_ESC = 0x17 };

void   os_size(int *cols, int *rows);   /* size of the text screen */
void   os_goto(int col, int row);
void   os_clear(void);                  /* clear the screen; also paints the whole framebuffer black (see tui.c) */
void   os_cursor(int on);
void   os_color(UINTN attr);
void   os_reset_color(void);            /* back to the colour the program was started with */
void   os_draw(const CHAR16 *s);        /* raw string output at the cursor, no newline translation */
CHAR16 os_readkey(u16 *scan);           /* blocking; returns the unicode char (0 for function keys), scan code in *scan */
int    os_key_poll(u16 *scan, CHAR16 *c);   /* non-blocking: 1 and the key if one is waiting, else 0 */
int    os_interrupted(void);            /* non-blocking: is Ctrl-C or Esc waiting? Other keys stay queued for os_readkey */
#endif
