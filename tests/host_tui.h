/* The host side of libs/tui (tests/host_tui.c): fake screen and scripted keys. */
#ifndef HOST_TUI_H
#define HOST_TUI_H
#define HT_COLS 100
#define HT_ROWS 30
void host_tui_script(const char *s);        /* the keys to "type" (see host_tui.c for the syntax) */
void host_tui_poll_keys(int on);            /* 1: os_key_poll also delivers the script (token <idle> = one poll without a key) */
void host_tui_dump(void);                   /* print the screen */
void host_tui_substitute(const char *text); /* show this text as "~" in dumps */
#endif
