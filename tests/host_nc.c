/* Host harness for nc.c: fake screen + scripted keys. Usage: host_nc '<script>'
 * Script: literal chars are typed; tokens: <up> <down> <left> <right> <home> <end> <pgup> <pgdn>
 * <del> <esc> <enter> <bs> <f1>..<f10> <dump>  (<dump> prints the screen). */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "os.h"
#include "fs.h"
#include "cc.h"
#include "nc.h"
#include "cmd.h"

#define COLS 100
#define ROWS 30
static CHAR16 scr[ROWS][COLS]; static int cx, cy;
static const char *script;

void putc16(CHAR16 c) { putchar((int)c); }
void puts_(const char *s) { fputs(s, stdout); }
void putnum(u64 n) { printf("%llu", n); }
void os_color(UINTN a) { (void)a; }
void os_reset_color(void) {}
int  os_interrupted(void) { return 0; }
long long os_getchar(void) { return 'x'; }
void os_size(int *c, int *r) { *c = COLS; *r = ROWS; }
void os_goto(int c, int r) { cx = c; cy = r; }
void os_clear(void) { for (int y = 0; y < ROWS; y++) for (int x = 0; x < COLS; x++) scr[y][x] = ' '; cx = cy = 0; }
void os_cursor(int on) { (void)on; }
void os_draw(const CHAR16 *s) {
    for (; *s; s++) { if (cy < ROWS && cx < COLS) scr[cy][cx] = *s; cx++; if (cx >= COLS) { cx = 0; cy++; } }
}
void *os_alloc(UINTN n) { return malloc((size_t)n); }
void  os_free(void *p) { free(p); }
int disk_save(File *f) { fprintf(stderr, "  [disk_save %s %zu bytes]\n", f->name, (size_t)f->len); return 1; }
int  disk_mkdir(const char *n) { fprintf(stderr, "  [disk_mkdir %s]\n", n); return 1; }
void disk_delete(const char *n) { fprintf(stderr, "  [disk_delete %s]\n", n); }

static void dump(void) {
    for (int y = 0; y < ROWS; y++) {
        char line[COLS * 3 + 1]; int n = 0;
        for (int x = 0; x < COLS; x++) {
            CHAR16 c = scr[y][x];
            line[n++] = c == 0x2551 ? '|' : c == 0x2550 ? '=' : (c >= 0x2554 && c <= 0x255D) ? '+' : (c < 128 ? (char)c : '?');
        }
        while (n && line[n - 1] == ' ') n--;
        line[n] = 0; printf("%2d %s\n", y, line);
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
        if (!strncmp(script, "<dump>", 6)) { script += 6; dump(); continue; }
        if (script[0] == '<' && script[1] == '^' && script[3] == '>') { CHAR16 ch = script[2] == '_' ? 31 : script[2] == '\\' ? 28 : (CHAR16)(script[2] - 'a' + 1); script += 4; *scan = 0; return ch; }   /* <^s> = Ctrl-S */
        if (*script == '<') for (unsigned i = 0; i < sizeof toks / sizeof *toks; i++) {
            size_t l = strlen(toks[i].t);
            if (!strncmp(script, toks[i].t, l)) { script += l; *scan = toks[i].sc; return toks[i].ch; }
        }
        return (CHAR16)(unsigned char)*script++;
    }
}
int main(int argc, char **argv) {
    if (argc < 2) return 2;
    script = argv[1]; os_clear();
    fs_put(fs_create("hello.c"), "int main() {\n    prints(\"Hello!\\n\");\n    return 7;\n}\n");
    fs_put(fs_create("fib.c"), "int fib(int n) { if (n<2) return n; return fib(n-1)+fib(n-2); }\nint main() { print(fib(10)); return 0; }\n");
    fs_put(fs_create("notes.txt"), "line one\nline two\n");
    fs_mkdir("src"); fs_put(fs_create("src/a.c"), "int main() { return 3; }\n");
    if (argc > 3 && (!strcmp(argv[2], "edit") || !strcmp(argv[2], "nano"))) {             /* ./host_nc '<keys>' edit <file>: run the editor, print the file */
        edit_init(); cmd_find(argv[2])->fn(argv[3]);
        for (int i = 3; i < argc; i++) {                          /* print the edited file, then any extra files named after it */
            File *ef = fs_find(argv[i]);
            if (ef) printf("--- %s (%zu bytes) ---\n%s", ef->name, (size_t)ef->len, ef->data); else printf("--- %s not present ---\n", argv[i]);
        }
        return 0;
    }
    nc_main();
    return 0;
}
