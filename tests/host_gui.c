/* Host harness for the GUI service (src/gui/wm.c) and its clients: fake display, scripted pointer + keyboard + time,
 * PNG snapshots. The service, the cooperative tasks and the real client programs (Program Manager, Clock, Calculator,
 * Terminal) are linked into one native program; the client programs' main() functions run as tasks on their own stacks
 * exactly as on the target, only the firmware is replaced.
 *
 *   host_gui <script-file> <outdir> <shell-program> [progman.ini]
 *
 * The shell program (progman, terminal, testa) is the first client; the session ends when it exits.
 * The script is a token stream (newlines and lines starting with '#' are ignored; other characters are typed):
 *   <mv X,Y> <lb> <lu>            move the pointer / press / release the left button
 *   <click X,Y> <dbl X,Y>         move + click, double click (two clicks 100 ms apart)
 *   <rclick X,Y>                  move + click with the right button
 *   <drag X1,Y1,X2,Y2>            press at 1, move to 2 in steps, release
 *   <wait MS> <time H:M:S>        advance the virtual clock / set the wall-clock time the Clock shows
 *   <png name>                    write the last presented frame to outdir/name.png (2x scaled)
 *   <state>                       print the windows (z-order), Program Manager's menu/dialog state, calculator display
 *   <text>                        print the Terminal's visible character grid
 *   keys: <up> <down> <left> <right> <home> <end> <pgup> <pgdn> <del> <esc> <enter> <bs> <tab> <f1>..<f10>
 * Console launches show up in the output as "[dos_exec ...]" lines. Exits 0 when the script ends.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "os.h"
#include "gfx.h"
#include "wm.h"
#include "guicli.h"
#include "klog.h"
#include <stdarg.h>
#include <nova/log.h>

/* ---- the kernel interface the service needs ---- */
void putc16(CHAR16 c) { putchar((int)c); }
void puts_(const char *s) { fputs(s, stdout); }
void putnum(u64 n) { printf("%llu", n); }
void *os_alloc(UINTN n) { return calloc(1, (size_t)n); }
void  os_free(void *p) { free(p); }
int dos_status;
void dos_exec(const char *line) { printf("[dos_exec %s]\n", line); }

/* programs the service can start (each one's main() is compiled with a new name) */
int progman_main(int, char **); int clock_main(int, char **); int calc_main(int, char **); int terminal_main(int, char **);
int testa_main(int, char **); int testb_main(int, char **); int logwin_main(int, char **);
void logwin_test_state(char *);
void clock_test_state(char *); void calc_test_state(char *);
void progman_test_state(char *, int *); int progman_test_group(int, char *); int progman_test_extra(char *, int *);
void terminal_test_dump(char *, int);
static const struct { const char *name; int (*fn)(int, char **); } programs[] = {
    { "progman", progman_main }, { "clock", clock_main }, { "calc", calc_main }, { "terminal", terminal_main },
    { "testa", testa_main }, { "testb", testb_main }, { "logwin", logwin_main },
};
int gui_run_program(const char *path, const char *cmdline) {
    const char *base = strrchr(path, '/'); base = base ? base + 1 : path;
    for (unsigned i = 0; i < sizeof programs / sizeof *programs; i++)
        if (!strcmp(programs[i].name, base)) { char *av[2] = { (char *)cmdline, NULL }; return programs[i].fn(1, av); }
    printf("[no such program %s]\n", path);
    return -1;
}
static const char *shell_prog = "progman";

/* The kernel log as the libc would give it to a program: straight onto klog (the same ring the kernel uses). */
static u64 log_clock_ms;
static u64 log_clock(void) { return log_clock_ms += 137; }
int nova_log_read(unsigned long long cursor, NovaLogEntry *buf, unsigned max, unsigned long long *next) { return klog_read(cursor, (KLogEntry *)buf, (int)max, next); }
const char *nova_log_facility(unsigned i) { return klog_fac_name((int)i); }
int nova_log_get_level(const char *f) { return klog_get_level(f ? klog_fac_id(f) : KLOG_DEFAULT); }
int nova_log_set_level(const char *f, int l) { return klog_set_level(f ? klog_fac_id(f) : KLOG_DEFAULT, l) ? 0 : -22; }
int nova_log_clear(void) { klog_clear(); return 0; }
const char *nova_log_level_name(int l) { return klog_level_name(l); }
char nova_log_level_letter(int l) { return klog_level_letter(l); }
void nova_log_ident(const char *id) { (void)id; }
void nova_vlog(const char *fac, int level, const char *fmt, va_list ap) { char b[200]; vsnprintf(b, sizeof b, fmt, ap); klog_write(fac ? klog_fac_id(fac) : KF_APP, level, b); }
void nova_log(const char *fac, int level, const char *fmt, ...) { va_list ap; va_start(ap, fmt); nova_vlog(fac, level, fmt, ap); va_end(ap); }
static void seed_log(void) {
    static const char *const msgs[] = { "Nova starting", "volume loaded: 41 files", "file table nearly full", "start \"hello\" (3182 bytes)", "command: dir",
        "mode 2 set: 1920x1200", "USB tablet found: HID interface 1", "client task 1 started: /apps/progman", "run_command \"dir\"", "winmine: started" };
    klog_init(log_clock);
    klog_set_all(KL_DEBUG);
    for (int i = 0; i < 60; i++) {
        int lvl = i % 17 == 5 ? KL_ERROR : i % 11 == 3 ? KL_WARNING : i == 20 ? KL_CRITICAL : i % 5 == 1 ? KL_DEBUG : KL_INFO;
        klog_write(i % KF_COUNT, lvl, msgs[i % 10]);
    }
    klog_set_all(KL_INFO);
}

/* ---- the script ---- */
enum { E_MOUSE, E_KEY, E_WAIT, E_TIME, E_PNG, E_STATE, E_TEXT };
typedef struct { int type, a, b, c; char name[48]; } Ev;
static Ev evs[4096]; static int nev, head;
static u32 vtime;                    /* virtual milliseconds */
int hh = 10, hm = 9, hs = 30; /* wall clock */
static int cur_x = 320, cur_y = 200, cur_b;
static const char *outdir = "build/gui";

static void push(int type, int a, int b, int c, const char *name) {
    if (nev >= 4096) { fprintf(stderr, "script too long\n"); exit(2); }
    Ev *e = &evs[nev++]; e->type = type; e->a = a; e->b = b; e->c = c; e->name[0] = 0;
    if (name) strncpy(e->name, name, 47), e->name[47] = 0;
}
static void push_mouse(int x, int y, int b) { cur_x = x; cur_y = y; cur_b = b; push(E_MOUSE, x, y, b, NULL); }
static void push_click(int x, int y) { push_mouse(x, y, 0); push_mouse(x, y, 1); push_mouse(x, y, 0); }

static const struct { const char *t; u16 sc; CHAR16 ch; } toks[] = {
    {"<up>",1,0},{"<down>",2,0},{"<right>",3,0},{"<left>",4,0},{"<home>",5,0},{"<end>",6,0},{"<del>",8,0},
    {"<pgup>",9,0},{"<pgdn>",10,0},{"<f1>",11,0},{"<f2>",12,0},{"<f3>",13,0},{"<f4>",14,0},{"<f5>",15,0},
    {"<f6>",16,0},{"<f7>",17,0},{"<f8>",18,0},{"<f9>",19,0},{"<f10>",20,0},{"<esc>",0x17,0},
    {"<enter>",0,13},{"<bs>",0,8},{"<tab>",0,9},
};
static void parse(const char *s0) {
    const char *s = s0;
    while (*s) {
        if (*s == '#' && (s == s0 || s[-1] == '\n')) { while (*s && *s != '\n') s++; continue; }
        if (*s == '\n' || *s == '\r') { s++; continue; }
        int x1, y1, x2, y2, n; char nm[48];
        if (sscanf(s, "<mv %d,%d>%n", &x1, &y1, &n) == 2) { push_mouse(x1, y1, cur_b); s += n; continue; }
        if (!strncmp(s, "<lb>", 4)) { push_mouse(cur_x, cur_y, 1); s += 4; continue; }
        if (!strncmp(s, "<lu>", 4)) { push_mouse(cur_x, cur_y, 0); s += 4; continue; }
        if (sscanf(s, "<click %d,%d>%n", &x1, &y1, &n) == 2) { push_click(x1, y1); s += n; continue; }
        if (sscanf(s, "<dbl %d,%d>%n", &x1, &y1, &n) == 2) { push_click(x1, y1); push(E_WAIT, 100, 0, 0, NULL); push_click(x1, y1); s += n; continue; }
        if (sscanf(s, "<drag %d,%d,%d,%d>%n", &x1, &y1, &x2, &y2, &n) == 4) {
            push_mouse(x1, y1, 0); push_mouse(x1, y1, 1);
            for (int i = 1; i <= 4; i++) push_mouse(x1 + (x2 - x1) * i / 4, y1 + (y2 - y1) * i / 4, 1);
            push_mouse(x2, y2, 0); s += n; continue;
        }
        if (sscanf(s, "<wait %d>%n", &x1, &n) == 1) { push(E_WAIT, x1, 0, 0, NULL); s += n; continue; }
        if (sscanf(s, "<time %d:%d:%d>%n", &x1, &y1, &x2, &n) == 3) { push(E_TIME, x1, y1, x2, NULL); s += n; continue; }
        if (sscanf(s, "<png %47[^>]>%n", nm, &n) == 1) { push(E_PNG, 0, 0, 0, nm); s += n; continue; }
        if (sscanf(s, "<rclick %d,%d>%n", &x1, &y1, &n) == 2) { push_mouse(x1, y1, 0); push_mouse(x1, y1, 2); push_mouse(x1, y1, 0); s += n; continue; }
        if (!strncmp(s, "<text>", 6)) { push(E_TEXT, 0, 0, 0, NULL); s += 6; continue; }
        if (!strncmp(s, "<state>", 7)) { push(E_STATE, 0, 0, 0, NULL); s += 7; continue; }
        int hit = 0;
        for (unsigned i = 0; i < sizeof toks / sizeof *toks && !hit; i++) {
            size_t l = strlen(toks[i].t);
            if (!strncmp(s, toks[i].t, l)) { push(E_KEY, toks[i].sc, toks[i].ch, 0, NULL); s += l; hit = 1; }
        }
        if (hit) continue;
        push(E_KEY, 0, (unsigned char)*s++, 0, NULL);
    }
}

/* ---- PNG writer: stored (uncompressed) deflate blocks, CRC32 + Adler32, 2x scaled ---- */
static u32 crc_tab[256];
static void crc_init(void) { for (u32 n = 0; n < 256; n++) { u32 c = n; for (int k = 0; k < 8; k++) c = c & 1 ? 0xEDB88320u ^ (c >> 1) : c >> 1; crc_tab[n] = c; } }
static u32 crc_upd(u32 c, const u8 *b, size_t n) { for (size_t i = 0; i < n; i++) c = crc_tab[(c ^ b[i]) & 255] ^ (c >> 8); return c; }
static void be32(u8 *p, u32 v) { p[0] = (u8)(v >> 24); p[1] = (u8)(v >> 16); p[2] = (u8)(v >> 8); p[3] = (u8)v; }
static void chunk(FILE *f, const char *type, const u8 *data, u32 len) {
    u8 h[8]; be32(h, len); memcpy(h + 4, type, 4); fwrite(h, 1, 8, f);
    if (len) fwrite(data, 1, len, f);
    u32 c = crc_upd(0xFFFFFFFFu, (const u8 *)type, 4); c = crc_upd(c, data, len) ^ 0xFFFFFFFFu;
    u8 t[4]; be32(t, c); fwrite(t, 1, 4, f);
}
static void write_png(const char *path, const u32 *px, int w, int h) {
    crc_init();
    int S = 2, W = w * S, H = h * S;
    size_t rowb = (size_t)W * 3 + 1, rawn = rowb * (size_t)H;
    u8 *raw = malloc(rawn);
    for (int y = 0; y < H; y++) {
        u8 *r = raw + (size_t)y * rowb; *r++ = 0;
        for (int x = 0; x < W; x++) { u32 c = px[(y / S) * w + x / S]; *r++ = (u8)(c >> 16); *r++ = (u8)(c >> 8); *r++ = (u8)c; }
    }
    size_t blocks = (rawn + 65534) / 65535, zn = 2 + rawn + blocks * 5 + 4;
    u8 *z = malloc(zn); size_t o = 0;
    z[o++] = 0x78; z[o++] = 0x01;
    u32 a = 1, b = 0;
    for (size_t i = 0; i < rawn; i++) { a = (a + raw[i]) % 65521; b = (b + a) % 65521; }
    for (size_t p = 0; p < rawn; p += 65535) {
        size_t n = rawn - p < 65535 ? rawn - p : 65535;
        z[o++] = p + n >= rawn; z[o++] = (u8)n; z[o++] = (u8)(n >> 8); z[o++] = (u8)~n; z[o++] = (u8)(~n >> 8);
        memcpy(z + o, raw + p, n); o += n;
    }
    be32(z + o, (b << 16) | a); o += 4;
    FILE *f = fopen(path, "wb");
    if (!f) { fprintf(stderr, "cannot write %s\n", path); exit(2); }
    static const u8 sig[8] = {137, 80, 78, 71, 13, 10, 26, 10};
    fwrite(sig, 1, 8, f);
    u8 ihdr[13]; be32(ihdr, (u32)W); be32(ihdr + 4, (u32)H); ihdr[8] = 8; ihdr[9] = 2; ihdr[10] = ihdr[11] = ihdr[12] = 0;
    chunk(f, "IHDR", ihdr, 13); chunk(f, "IDAT", z, (u32)o); chunk(f, "IEND", NULL, 0);
    fclose(f); free(raw); free(z);
}


/* ---- fake graphics, input, time ---- */
static u32 last_frame[GW * GH]; static int have_frame;
int  os_gfx_open(int *w, int *h) { *w = GW; *h = GH; puts("[gfx_open]"); return 1; }
void os_gfx_present(const u32 *px, int w, int h) { memcpy(last_frame, px, (size_t)w * (size_t)h * 4); have_frame = 1; }
void os_gfx_close(void) { puts("[gfx_close]"); }
u32  os_ms(void) { return vtime; }
void os_sleep(u32 ms) { vtime += ms; }
CHAR16 os_readkey(u16 *scan) { *scan = 0; return ' '; }   /* "Press any key": pretend one was pressed (scripted keys stay for the desktop) */

/* what the client libraries ask the kernel for */
int gui_wallclock(int *y, int *mo, int *d, int *h, int *mi, int *s) { *y = 2026; *mo = 11; *d = 28; *h = hh; *mi = hm; *s = hs; return 1; }
NovaGui *gui_get(void) { return &nova_gui; }
static int fake_run_command(const char *line, const char *cwd, const char *env, const char *input, unsigned long long inlen,
                            char *out, unsigned long long outmax, unsigned long long *outlen) {
    (void)env; (void)input; (void)inlen;
    char tmp[2048]; int st = 0;
    if (!strncmp(line, "echo ", 5)) snprintf(tmp, sizeof tmp, "%s\n", line + 5);
    else if (!strcmp(line, "ver")) snprintf(tmp, sizeof tmp, "Nova 0.5 (host test)\n");
    else if (!strcmp(line, "dir")) snprintf(tmp, sizeof tmp, " Directory of %s\n\nHELLO   C        28\nNOTES   TXT       0\n        2 file(s)\n", cwd);
    else if (!strcmp(line, "long")) { tmp[0] = 0; for (int i = 1; i <= 40; i++) { char l[32]; snprintf(l, sizeof l, "line %d\n", i); strcat(tmp, l); } }
    else if (!strcmp(line, "wide")) snprintf(tmp, sizeof tmp, "0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789\n");
    else { snprintf(tmp, sizeof tmp, "Bad command or file name\n"); st = 127; }
    size_t n = strlen(tmp); if (n > outmax) n = (size_t)outmax;
    memcpy(out, tmp, n); *outlen = n;
    return st;
}
static int fake_chdir(const char *p) { (void)p; return 0; }
static NovaServices fake_services = { NOVA_SERVICES_VERSION, sizeof(NovaServices), NULL, fake_run_command, NULL, fake_chdir };
NovaServices *gui_services(void) { return &fake_services; }

/* the Terminal's virtual directory tree: / /apps /docs */
static char vcwd[64] = "/";
char *host_getcwd(char *buf, size_t n) { if (strlen(vcwd) + 1 > n) return NULL; strcpy(buf, vcwd); return buf; }
int host_chdir(const char *p) {
    char t[64];
    if (!strcmp(p, "/") || !strcmp(p, "..")) strcpy(vcwd, "/");
    else if (!strcmp(p, "apps") || !strcmp(p, "/apps")) strcpy(vcwd, "/apps");
    else if (!strcmp(p, "docs") || !strcmp(p, "/docs")) strcpy(vcwd, "/docs");
    else return -1;
    (void)t; return 0;
}
/* Program Manager reads /progman.ini: map it to the file named on the command line */
static const char *ini_path;
FILE *host_fopen(const char *path, const char *mode) { return ini_path && !strcmp(path, "/progman.ini") ? fopen(ini_path, mode) : NULL; }

static void print_state(void) {
    int pm = !strcmp(shell_prog, "progman"), nw = 0; char buf[256], act[40] = "-";
    for (int i = 0; ; i++) { WmDebug d; if (!wm_debug_window(i, &d)) break; if (d.focused && !(d.flags & NGUI_WF_DESKTOP)) strcpy(act, d.title); }
    if (pm) {
        progman_test_state(buf, &nw);
        if (strcmp(act, "-")) { char *p = strstr(buf, "active="); char rest[200]; char *sp = strchr(p, ' '); strcpy(rest, sp ? sp : ""); sprintf(p, "active=%s%s", act, rest); }
        printf("state: t=%u %s\n", vtime, buf);
        for (int j = 0; j < nw; j++) if (progman_test_group(j, buf)) printf("  %s\n", buf);
    } else printf("state: t=%u\n", vtime);
    if (!strcmp(shell_prog, "logwin")) { char b[200]; logwin_test_state(b); printf("  log: %s\n", b); }
    for (int i = 0; ; i++) {
        WmDebug d; if (!wm_debug_window(i, &d)) break;
        if (d.flags & NGUI_WF_DESKTOP) continue;
        int framed = !(d.flags & (NGUI_WF_NOFRAME | NGUI_WF_FULLSCREEN));
        printf("  %-12s app   at %d,%d size %dx%d%s%s%s%s\n", d.title, d.x, d.y, d.w + (framed ? 8 : 0), d.h + (framed ? 26 : 0),
               d.state == NGUI_MINIMIZED ? " min" : "", d.state == NGUI_MAXIMIZED ? " max" : "", pm ? " sel=0" : d.focused ? " focused" : "",
               (d.flags & NGUI_WF_FULLSCREEN) ? " fullscreen" : "");
    }
    if (pm) {
        char c[64], k[64]; int has_run; calc_test_state(c); clock_test_state(k);
        int au = progman_test_extra(buf, &has_run);
        printf("  %s auto=%d clock=%s\n", c, au, k);
        if (has_run) printf("  run text=\"%s\"\n", buf);
    }
}
static void print_text(void) { char b[8192]; terminal_test_dump(b, sizeof b); fputs(b, stdout); }
static void snapshot(const char *name) {
    char path[256]; snprintf(path, sizeof path, "%s/%s.png", outdir, name);
    if (!have_frame) { fprintf(stderr, "no frame yet for %s\n", name); exit(2); }
    write_png(path, last_frame, GW, GH);
    const char *hf = getenv("NOVA_GUI_HASH_FILE"), *hc = getenv("NOVA_GUI_CASE");   /* reference frames for the Rust service tests */
    if (hf && hc) {
        unsigned long long h = 0xcbf29ce484222325ull;
        for (int i = 0; i < GW * GH; i++) h = (h ^ last_frame[i]) * 0x100000001b3ull;
        FILE *f = fopen(hf, "a");
        if (f) { fprintf(f, "%s/%s %016llx\n", hc, name, h); fclose(f); }
    }
    printf("[png %s]\n", name);
}

/* First poll of each loop iteration: everything before this point has been drawn and presented. */
int os_pointer(int *x, int *y, int *buttons, int w, int h) {
    (void)w; (void)h;
    static long iters;
    if (++iters > 2000000) { fprintf(stderr, "runaway loop\n"); exit(3); }
    vtime += 10;
    for (;;) {
        if (head >= nev) { puts("[end of script]"); exit(0); }
        Ev *e = &evs[head];
        if (e->type == E_WAIT) { vtime += (u32)e->a; head++; return 0; }          /* time passes: let the desktop tick */
        else if (e->type == E_TIME) { hh = e->a; hm = e->b; hs = e->c; head++; return 0; }
        else if (e->type == E_PNG) { snapshot(e->name); head++; }
        else if (e->type == E_STATE) { print_state(); head++; }
        else if (e->type == E_TEXT) { print_text(); head++; }
        else if (e->type == E_MOUSE) { *x = e->a; *y = e->b; *buttons = e->c; head++; return 1; }
        else return 0;
    }
}
int os_key_poll(u16 *scan, CHAR16 *c) {
    if (head < nev && evs[head].type == E_KEY) { *scan = (u16)evs[head].a; *c = (CHAR16)evs[head].b; head++; return 1; }
    return 0;
}

int main(int argc, char **argv) {
    if (argc < 4) { fprintf(stderr, "usage: host_gui script outdir shell-program [progman.ini]\n"); return 2; }
    outdir = argv[2]; shell_prog = argv[3];
    if (argc > 4) ini_path = argv[4];
    FILE *f = fopen(argv[1], "rb");
    if (!f) { fprintf(stderr, "cannot open %s\n", argv[1]); return 2; }
    static char buf[1 << 16]; size_t n = fread(buf, 1, sizeof buf - 1, f); buf[n] = 0; fclose(f);
    parse(buf);
    if (!strcmp(shell_prog, "logwin")) seed_log();
    int w, h;
    os_gfx_open(&w, &h);
    char path[64]; snprintf(path, sizeof path, "/apps/%s", shell_prog);
    wm_session(path, shell_prog);
    os_gfx_close();
    puts("[gui returned]");
    return 0;
}
