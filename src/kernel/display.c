/*
 * "display" module: the `mode` command, and boot-time application of the saved resolution.
 *
 * The firmware offers a list of graphics modes (the VM: 640x480 ... 7680x4320). The text console and every graphics
 * program follow the current mode, so a bigger mode simply gives a bigger screen: graphics programs scale their
 * 640x400 picture by the largest whole number that fits (1280x800 = 2x, 1920x1200 = 3x, 2560x1600 = 4x).
 * The choice is kept in /nova.ini as `resolution=WxH` and applied at every boot.
 */
#include "os.h"
#include "fs.h"
#include "cmd.h"
#include "klog.h"

#define INI "nova.ini"

static int digit(char c) { return c >= '0' && c <= '9'; }
static int starts(const char *s, const char *p) { while (*p && *s == *p) s++, p++; return *p == 0; }

/* "1920x1200" -> w, h. Returns 1 if the whole string has that shape. */
static int parse_wxh(const char *s, int *w, int *h) {
    int a = 0, b = 0, n = 0;
    if (!digit(*s)) return 0;
    while (digit(*s)) { a = a * 10 + (*s++ - '0'); if (++n > 5) return 0; }
    if (*s != 'x' && *s != 'X') return 0;
    s++; n = 0;
    if (!digit(*s)) return 0;
    while (digit(*s)) { b = b * 10 + (*s++ - '0'); if (++n > 5) return 0; }
    if (*s) return 0;
    *w = a; *h = b; return 1;
}

static int find_mode(int w, int h) {
    int n = os_display_modes();
    for (int i = 0; i < n; i++) { int mw, mh; if (os_display_info(i, &mw, &mh) && mw == w && mh == h) return i; }
    return -1;
}

static int saved_resolution(int *w, int *h) {
    File *f = fs_find(INI);
    if (!f || f->isdir || f->big) return 0;
    const char *p = f->data, *end = f->data + f->len;
    while (p < end) {
        const char *e = p; while (e < end && *e != '\n' && *e != '\r') e++;
        if (starts(p, "resolution=")) {
            char t[24]; int n = 0; for (const char *q = p + 11; q < e && n < 23; q++) t[n++] = *q;
            t[n] = 0;
            if (parse_wxh(t, w, h)) return 1;
        }
        p = e; while (p < end && (*p == '\n' || *p == '\r')) p++;
    }
    return 0;
}

/* Rewrite nova.ini: keep every line except resolution=, then add `resolution=WxH` (or nothing when w == 0). */
static void save_resolution(int w, int h) {
    static char out[1024]; int n = 0;
    File *old = fs_find(INI);
    if (old && !old->isdir && !old->big) {
        const char *p = old->data, *end = old->data + old->len;
        while (p < end) {
            const char *e = p; while (e < end && *e != '\n') e++;
            if (!starts(p, "resolution=") && n + (e - p) + 2 < (int)sizeof out) { for (const char *q = p; q < e; q++) out[n++] = *q; out[n++] = '\n'; }
            p = e < end ? e + 1 : e;
        }
    }
    if (w) {
        char t[32]; int k = 0, v;
        const char *key = "resolution=";
        for (; key[k]; k++) t[k] = key[k];
        for (int pass = 0; pass < 2; pass++) {
            v = pass == 0 ? w : h;
            char d[8]; int dn = 0; do { d[dn++] = (char)('0' + v % 10); v /= 10; } while (v);
            while (dn) t[k++] = d[--dn];
            if (pass == 0) t[k++] = 'x';
        }
        t[k++] = '\n';
        for (int i = 0; i < k && n < (int)sizeof out; i++) out[n++] = t[i];
    }
    File *f = fs_create(INI);
    if (!f || f->big || !fs_reserve(f, (UINTN)n)) return;
    for (int i = 0; i < n; i++) f->data[i] = out[i];
    f->len = (UINTN)n; f->data[n] = 0;
    disk_save(f);
}

void display_apply_saved(void) {
    int w, h;
    if (!saved_resolution(&w, &h)) return;
    int i = find_mode(w, h);
    if (i < 0) { klog_warn(KF_DISPLAY, "saved resolution %dx%d (nova.ini) is not offered by the firmware", w, h); return; }
    if (i == os_display_current()) { klog_info(KF_DISPLAY, "saved resolution %dx%d already active (mode %d)", w, h, i); return; }
    klog_info(KF_DISPLAY, "applying saved resolution %dx%d (mode %d)", w, h, i);
    os_display_set(i);
}

static int scale_of(int w, int h) { int a = w / 640, b = h / 400; return a < b ? a : b; }

static void list_modes(void) {
    int n = os_display_modes(), cur = os_display_current(), sw = 0, sh = 0, saved = saved_resolution(&sw, &sh);
    if (!n) { puts_("no graphics output\n"); return; }
    puts_("Graphics modes (the text console and all programs follow the current one):\n");
    for (int i = 0; i < n; i++) {
        int w, h; if (!os_display_info(i, &w, &h)) continue;
        puts_(i < 10 ? "   " : "  "); putnum((u64)i); puts_(": "); putnum((u64)w); putc16('x'); putnum((u64)h);
        if (scale_of(w, h) >= 1 && w % 640 == 0 && h % 400 == 0) { puts_("   (exact "); putnum((u64)scale_of(w, h)); puts_("x for graphics programs)"); }
        if (i == cur) puts_("   <-- current");
        if (saved && w == sw && h == sh) puts_("   [saved default]");
        putc16('\n');
    }
    puts_("Use: mode <number>  or  mode <width>x<height>   (saved for next boot);   mode default   forgets the saved choice.\n");
}

static void c_mode(const char *args) {
    while (*args == ' ') args++;
    if (!*args || starts(args, "list")) { list_modes(); return; }
    if (starts(args, "default")) { save_resolution(0, 0); puts_("saved resolution removed: the firmware default is used at the next boot\n"); return; }
    int w = 0, h = 0, idx = -1;
    char t[24]; int n = 0;
    while (args[n] && args[n] != ' ' && n < 23) { t[n] = args[n]; n++; }
    t[n] = 0;
    if (parse_wxh(t, &w, &h)) { idx = find_mode(w, h); if (idx < 0) { puts_("no such mode; type `mode` for the list\n"); return; } }
    else { int v = 0, ok = n > 0; for (int i = 0; i < n; i++) { if (!digit(t[i])) ok = 0; else v = v * 10 + (t[i] - '0'); } if (!ok) { puts_("usage: mode [list | <number> | <width>x<height> | default]\n"); return; } if (!os_display_info(v, &w, &h)) { puts_("no such mode; type `mode` for the list\n"); return; } idx = v; }
    if (!os_display_set(idx)) { klog_err(KF_DISPLAY, "mode command: could not switch to mode %d", idx); puts_("could not switch to that mode\n"); return; }
    klog_info(KF_DISPLAY, "mode command: now %dx%d (mode %d), saved in nova.ini", w, h, idx);
    save_resolution(w, h);
    putnum((u64)w); putc16('x'); putnum((u64)h);
    puts_(": saved as the default. Graphics programs scale to "); putnum((u64)scale_of(w, h)); puts_("x; text gets smaller at higher resolutions.\n");
}

void display_init(void) {
    static const Command cmds[] = {
        { "mode", "System", "mode [number | WxH | default]", "list / switch the screen resolution (saved for next boot)", c_mode },
        { 0 }
    };
    cmd_register_all(cmds);
}
