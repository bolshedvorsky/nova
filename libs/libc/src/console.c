/* Text console: output through EFI_SIMPLE_TEXT_OUTPUT, line input through EFI_SIMPLE_TEXT_INPUT. */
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

/* Reads one line with echo and backspace editing. Returns its length including the '\n', or 0 for Ctrl-D. */
int __nova_console_getline(char *buf, int max) {
    int n = 0;
    EFI_TEXT_IN *in = nova_st->cin;
    for (;;) {
        EFI_INPUT_KEY k;
        u64 idx;
        if (in->ReadKeyStroke(in, &k)) {
            ((EFI_STATUS (*)(u64, void **, u64 *))nova_st->bs->fn[BS_WAIT_FOR_EVENT])(1, &in->WaitForEvent, &idx);
            continue;
        }
        u16 ch = k.Unicode;
        if (ch == 13 || ch == 10) { __nova_console_write("\n", 1); buf[n++] = '\n'; return n; }
        if (ch == 4) { if (n == 0) return 0; continue; }
        if (ch == 8 || ch == 127) { if (n > 0) { n--; __nova_console_write("\b \b", 3); } continue; }
        if (ch >= 32 && ch < 256 && n < max - 1) { buf[n++] = (char)ch; __nova_console_write(&buf[n - 1], 1); }
    }
}
