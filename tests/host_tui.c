/* Host implementation of the libs/tui interface: a fake text screen plus scripted keys, so the editor and the file
 * manager run unchanged on the Mac against real files. Script (set with host_tui_script): literal chars are typed;
 * tokens: <up> <down> <left> <right> <home> <end> <pgup> <pgdn> <del> <esc> <enter> <bs> <tab> <f1>..<f12>
 * <^s> (Ctrl-S, also <^_> and <^\>) and <dump> (prints the screen to stdout). */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdarg.h>
#include <nova/log.h>
#include "tui.h"
#include "host_tui.h"

/* The kernel log on the host: with NOVA_LOGTRACE=<file> every nova_log() call of the program under test is appended there
 * as "<level letter> <facility> <message>" (tests/run_applog_tests.sh checks what the applications log); otherwise ignored. */
void nova_vlog(const char *facility, int level, const char *fmt, va_list ap) {
    const char *path = getenv("NOVA_LOGTRACE");
    FILE *f = path ? fopen(path, "a") : NULL;
    if (!f) return;
    fprintf(f, "%c %s ", "CEWIDV"[level < 0 || level > 5 ? 3 : level], facility ? facility : "app");
    vfprintf(f, fmt, ap); fputc('\n', f); fclose(f);
}
void nova_log(const char *facility, int level, const char *fmt, ...) { va_list ap; va_start(ap, fmt); nova_vlog(facility, level, fmt, ap); va_end(ap); }

static CHAR16 scr[HT_ROWS][HT_COLS]; static int cx, cy;
static const char *script;
static int dump_sub;                                      /* optional text replaced by "~" in dumps (the temp directory) */
static char sub[512];

void host_tui_script(const char *s) { script = s; }
void host_tui_substitute(const char *text) { snprintf(sub, sizeof sub, "%s", text); dump_sub = text && text[0]; }

void os_size(int *c, int *r) { *c = HT_COLS; *r = HT_ROWS; }
void os_goto(int c, int r) { cx = c; cy = r; }
void os_clear(void) { for (int y = 0; y < HT_ROWS; y++) for (int x = 0; x < HT_COLS; x++) scr[y][x] = ' '; cx = cy = 0; }
void os_cursor(int on) { (void)on; }
void os_color(UINTN a) { (void)a; }
void os_reset_color(void) {}
int  os_interrupted(void) { return 0; }
int  os_key_poll(u16 *scan, CHAR16 *c) { (void)scan; (void)c; return 0; }
void os_draw(const CHAR16 *s) {
    for (; *s; s++) { if (cy < HT_ROWS && cx < HT_COLS) scr[cy][cx] = *s; cx++; if (cx >= HT_COLS) { cx = 0; cy++; } }
}

/* the screen as text: box-drawing characters become | = + so the golden files stay plain ASCII */
void host_tui_dump(void) {
    for (int y = 0; y < HT_ROWS; y++) {
        char line[HT_COLS * 3 + 1]; int n = 0;
        for (int x = 0; x < HT_COLS; x++) {
            CHAR16 c = scr[y][x];
            line[n++] = c == 0x2551 ? '|' : c == 0x2550 ? '=' : (c >= 0x2554 && c <= 0x255D) ? '+' : (c < 128 ? (char)c : '?');
        }
        while (n && line[n - 1] == ' ') n--;
        line[n] = 0;
        if (dump_sub) {                                   /* "~" for the temp directory, so the output does not depend on where it is */
            char out[HT_COLS * 3 + 1]; int o = 0; size_t sl = strlen(sub);
            for (int i = 0; line[i]; ) {
                if (!strncmp(line + i, sub, sl)) { out[o++] = '~'; i += (int)sl; } else out[o++] = line[i++];
            }
            out[o] = 0; printf("%2d %s\n", y, out);
        } else printf("%2d %s\n", y, line);
    }
    printf("-----\n");
}

static const struct { const char *t; u16 sc; CHAR16 ch; } toks[] = {
    {"<up>",1,0},{"<down>",2,0},{"<right>",3,0},{"<left>",4,0},{"<home>",5,0},{"<end>",6,0},{"<del>",8,0},
    {"<pgup>",9,0},{"<pgdn>",10,0},{"<f1>",11,0},{"<f2>",12,0},{"<f3>",13,0},{"<f4>",14,0},{"<f5>",15,0},
    {"<f6>",16,0},{"<f7>",17,0},{"<f8>",18,0},{"<f9>",19,0},{"<f10>",20,0},{"<esc>",0x17,0},
    {"<enter>",0,13},{"<bs>",0,8},{"<tab>",0,9},{"<f11>",21,0},{"<f12>",22,0},
};

CHAR16 os_readkey(u16 *scan) {
    for (;;) {
        *scan = 0;
        if (!*script) {                              /* out of keys: try to quit whichever program is running, then give up */
            static int fb;
            if (++fb > 12) { fprintf(stderr, "[harness: script ended and the program would not quit]\n"); exit(3); }
            if (fb == 1) { *scan = 20; return 0; }            /* F10: quits nc / edit */
            if (fb == 2) return 24;                           /* Ctrl-X: quits nano */
            return 'n';                                       /* answer "discard" to a save prompt */
        }
        if (!strncmp(script, "<dump>", 6)) { script += 6; host_tui_dump(); continue; }
        if (script[0] == '<' && script[1] == '^' && script[3] == '>') {       /* <^s> = Ctrl-S */
            CHAR16 ch = script[2] == '_' ? 31 : script[2] == '\\' ? 28 : (CHAR16)(script[2] - 'a' + 1);
            script += 4; return ch;
        }
        if (*script == '<') for (unsigned i = 0; i < sizeof toks / sizeof *toks; i++) {
            size_t l = strlen(toks[i].t);
            if (!strncmp(script, toks[i].t, l)) { script += l; *scan = toks[i].sc; return toks[i].ch; }
        }
        return (CHAR16)(unsigned char)*script++;
    }
}
