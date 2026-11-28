/*
 * platform.h - the whole interface between Minesweeper and the machine: present a 640x400 buffer, poll input,
 * a millisecond clock, a seed. Two implementations: platform_uefi.c (GOP + pointers + keys) and platform_host.c
 * (scripted input, PNG dumps). A future window-service client replaces only platform_uefi.c.
 */
#ifndef MS_PLATFORM_H
#define MS_PLATFORM_H

#define SCR_W 640
#define SCR_H 400

/* key codes: ASCII for characters (lower-case letters), these for everything else */
enum { K_ENTER = 13, K_ESC = 27, K_BACKSPACE = 8, K_TAB = 9,
       K_UP = 0x101, K_DOWN, K_RIGHT, K_LEFT, K_F1 = 0x110, K_F2 = 0x111, K_F10 = 0x119 };

#define MAXKEYS 32
typedef struct {
    int mx, my;                 /* pointer position in logical (640x400) pixels */
    int buttons;                /* bit0 = left, bit1 = right, bit2 = middle (current state, not events) */
    int nkeys, keys[MAXKEYS];   /* key presses since the last poll (UEFI has no release events) */
} Input;

unsigned plat_ms(void);                     /* monotonic milliseconds */
unsigned plat_seed(void);                   /* entropy for the RNG (ARM generic timer on the target) */
void plat_poll(Input *in);                  /* fill pointer + key events */
void plat_present(const unsigned *fb);      /* show a 640x400 0x00RRGGBB frame */
void plat_sleep_ms(unsigned ms);

#endif
