/* Text console: output through EFI_SIMPLE_TEXT_OUTPUT, input through EFI_SIMPLE_TEXT_INPUT (line mode and raw key mode). */
#include <stdio.h>
#include <nova/uefi.h>
#include "internal.h"

void __nova_console_write(const char *s, size_t n) {
    u16 b[132]; size_t k = 0;
    EFI_TEXT_OUT *o = nova_st->cout;
    for (size_t i = 0; i < n; i++) {
        if (s[i] == '\n') b[k++] = '\r';
        b[k++] = (u8)s[i];
        if (k >= 128) { b[k] = 0; o->OutputString(o, b); k = 0; }
    }
    if (k) { b[k] = 0; o->OutputString(o, b); }
}

static void wait_key(void) {
    EFI_TEXT_IN *in = nova_st->cin;
    u64 idx;
    ((EFI_STATUS (*)(u64, void **, u64 *))nova_st->bs->fn[BS_WAIT_FOR_EVENT])(1, &in->WaitForEvent, &idx);
}

/* 1 if a key is waiting (the key is not consumed) */
int __nova_console_ready(void) {
    return ((EFI_STATUS (*)(void *))nova_st->bs->fn[BS_CHECK_EVENT])(nova_st->cin->WaitForEvent) == 0;
}

/* One raw key as bytes: printable keys are themselves, Enter is '\n', arrows are ANSI sequences ("\033[A"); other
 * function keys are dropped. Returns the byte count (0 if block == 0 and no key is waiting). */
int __nova_console_getkey(char *out, int block) {
    EFI_TEXT_IN *in = nova_st->cin;
    for (;;) {
        EFI_INPUT_KEY k;
        if (in->ReadKeyStroke(in, &k)) { if (!block) return 0; wait_key(); continue; }
        if (k.Unicode == 13) { out[0] = '\n'; return 1; }
        if (k.Unicode) { out[0] = (char)(k.Unicode < 256 ? k.Unicode : '?'); return 1; }
        static const char arrows[] = { 'A', 'B', 'C', 'D' };            /* scan codes 1..4: up down right left */
        if (k.ScanCode >= 1 && k.ScanCode <= 4) { out[0] = 27; out[1] = '['; out[2] = arrows[k.ScanCode - 1]; return 3; }
        if (!block) return 0;
    }
}

/* Reads one line with echo and backspace editing. Returns its length including the '\n', or 0 for Ctrl-D. */
int __nova_console_getline(char *buf, int max) {
    int n = 0;
    EFI_TEXT_IN *in = nova_st->cin;
    for (;;) {
        EFI_INPUT_KEY k;
        if (in->ReadKeyStroke(in, &k)) { wait_key(); continue; }
        u16 ch = k.Unicode;
        if (ch == 13 || ch == 10) { __nova_console_write("\n", 1); buf[n++] = '\n'; return n; }
        if (ch == 4) { if (n == 0) return 0; continue; }
        if (ch == 8 || ch == 127) { if (n > 0) { n--; __nova_console_write("\b \b", 3); } continue; }
        if (ch >= 32 && ch < 256 && n < max - 1) { buf[n++] = (char)ch; __nova_console_write(&buf[n - 1], 1); }
    }
}
