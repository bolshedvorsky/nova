/* Host harness for the desktop (src/gui/gui.c): fake graphics, scripted mouse + keyboard + time, PNG snapshots.
 *
 *   host_gui <script-file> [outdir]
 *
 * The script is a token stream (newlines and lines starting with '#' are ignored; other characters are typed):
 *   <mv X,Y> <lb> <lu>            move the pointer / press / release the left button
 *   <click X,Y> <dbl X,Y>         move + click, double click (two clicks 100 ms apart)
 *   <drag X1,Y1,X2,Y2>            press at 1, move to 2 in steps, release
 *   <wait MS> <time H:M:S>        advance the virtual clock / set the wall-clock time the Clock shows
 *   <png name>                    write the last presented frame to outdir/name.png (2x scaled)
 *   <state>                       print windows (z-order), menu, dialog, calculator display
 *   keys: <up> <down> <left> <right> <home> <end> <pgup> <pgdn> <del> <esc> <enter> <bs> <tab> <f1>..<f10>
 * Program launches show up in the output as "[dos_exec ...]" lines. Exits 0 when the script ends.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "gui.c"

/* ---- the kernel interface the desktop needs ---- */
void putc16(CHAR16 c) { putchar((int)c); }
void puts_(const char *s) { fputs(s, stdout); }
void putnum(u64 n) { printf("%llu", n); }
void *os_alloc(UINTN n) { return malloc((size_t)n); }
void  os_free(void *p) { free(p); }
int  disk_save(File *f) { (void)f; return 1; }
int  disk_mkdir(const char *n) { (void)n; return 1; }
void disk_delete(const char *n) { (void)n; }
void dos_exec(const char *line) { printf("[dos_exec %s]\n", line); }

/* ---- the script ---- */
enum { E_MOUSE, E_KEY, E_WAIT, E_TIME, E_PNG, E_STATE };
typedef struct { int type, a, b, c; char name[48]; } Ev;
static Ev evs[4096]; static int nev, head;
static u32 vtime;                    /* virtual milliseconds */
static int hh = 10, hm = 9, hs = 30; /* wall clock */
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
int  os_time(int *y, int *mo, int *d, int *h, int *mi, int *s) { *y = 2026; *mo = 11; *d = 28; *h = hh; *mi = hm; *s = hs; return 1; }

static void print_state(void) {
    printf("state: t=%u active=%s menu=%d sel=%d dlg=%d\n", vtime, active_win() >= 0 ? wins[active_win()].title : "-", menu_open, menu_sel, dlg);
    for (int j = 0; j < nz; j++) {
        Win *w = &wins[zord[j]];
        printf("  %-12s %s at %d,%d size %dx%d%s%s sel=%d\n", w->title, w->kind == K_GROUP ? "group" : "app  ", w->x, w->y, w->w, w->h, w->min ? " min" : "", w->max ? " max" : "", w->sel);
    }
    printf("  calc=\"%s\" mem=%g auto=%d clock=%02d:%02d:%02d\n", c_disp, c_mem, auto_arrange, clk_h, clk_m, clk_s);
    if (dlg == D_RUN) printf("  run text=\"%s\"\n", dlg_text);
}
static void snapshot(const char *name) {
    char path[256]; snprintf(path, sizeof path, "%s/%s.png", outdir, name);
    if (!have_frame) { fprintf(stderr, "no frame yet for %s\n", name); exit(2); }
    write_png(path, last_frame, GW, GH);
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
        else if (e->type == E_MOUSE) { *x = e->a; *y = e->b; *buttons = e->c; head++; return 1; }
        else return 0;
    }
}
int os_key_poll(u16 *scan, CHAR16 *c) {
    if (head < nev && evs[head].type == E_KEY) { *scan = (u16)evs[head].a; *c = (CHAR16)evs[head].b; head++; return 1; }
    return 0;
}
CHAR16 os_readkey(u16 *scan) { *scan = 0; return ' '; }   /* "Press any key": pretend one was pressed (scripted keys stay for the desktop) */

int main(int argc, char **argv) {
    if (argc < 2) { fprintf(stderr, "usage: host_gui script [outdir]\n"); return 2; }
    if (argc > 2) outdir = argv[2];
    FILE *f = fopen(argv[1], "rb");
    if (!f) { fprintf(stderr, "cannot open %s\n", argv[1]); return 2; }
    static char buf[1 << 16]; size_t n = fread(buf, 1, sizeof buf - 1, f); buf[n] = 0; fclose(f);
    parse(buf);
    gui_init();
    if (argc > 3) {                                  /* optional third argument: a progman.ini to put on the "disk" */
        FILE *g = fopen(argv[3], "rb"); static char ini[4096]; size_t m = g ? fread(ini, 1, sizeof ini - 1, g) : 0; if (g) fclose(g);
        ini[m] = 0; fs_put(fs_create("progman.ini"), ini);
    }
    fs_put(fs_create("hello.c"), "int main() { return 0; }\n");
    cmd_find("gui")->fn("");
    puts("[gui returned]");
    return 0;
}
