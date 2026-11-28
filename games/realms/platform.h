/*
 * platform.h - the thin layer between Nova Realms and the machine it runs on.
 * Two implementations: platform_uefi.c (raw UEFI, the real thing) and platform_host.c (scripted input, PNG dumps).
 */
#ifndef REALMS_PLATFORM_H
#define REALMS_PLATFORM_H

#define SCR_W 640
#define SCR_H 400

/* key codes: ASCII for characters (lower-case letters), these for everything else */
enum { K_ENTER = 13, K_ESC = 27, K_BACKSPACE = 8, K_TAB = 9,
       K_UP = 0x101, K_DOWN, K_RIGHT, K_LEFT, K_F1 = 0x110, K_F10 = 0x119 };

#define MAXKEYS 32
typedef struct {
    int mx, my;                 /* pointer position in logical (640x400) pixels */
    int buttons;                /* bit0 = left, bit1 = right (current state) */
    int nkeys, keys[MAXKEYS];   /* key presses since the last poll (no release events exist) */
} Input;

unsigned plat_ms(void);                     /* monotonic milliseconds */
void plat_poll(Input *in);                  /* fill pointer + key events */
void plat_present(const unsigned *fb);      /* show a 640x400 0x00RRGGBB frame */
void plat_sleep_ms(unsigned ms);

/* game entry points (app.c) */
void app_init(void);
int  app_frame(const Input *in, unsigned now_ms);   /* returns 1 when the player asked to quit */
extern unsigned R_fb[SCR_W * SCR_H];                 /* the frame app_frame renders into */

#endif
