/*
 * cc / run as a program: reads the C source through the C library (stdio), compiles it with the MiniC core (cc.c) and
 * optionally runs it on the VM. The VM's console goes through stdout; colours, the Ctrl-C / Esc check and single-key
 * input come from libs/tui (on the host tests: the fake screen with scripted keys).
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <nova/log.h>
#include "tui.h"
#include "cc.h"
#include "ccmain.h"

/* ---- the console hooks of the compiler core ---- */
void cc_putc(int c) { putchar(c & 0xFF); }
void cc_puts(const char *s) { fputs(s, stdout); }
void cc_putnum(unsigned long long n) { printf("%llu", n); }
void cc_color(int attr) {
    fflush(stdout);                                   /* text printed so far must keep its old colour */
    if (attr < 0) os_reset_color(); else os_color((UINTN)attr);
}
int cc_interrupted(void) { return os_interrupted(); }
long long cc_getchar(void) {
    fflush(stdout);                                   /* a prompt must be visible before we wait for the key */
    for (;;) {
        u16 scan; CHAR16 c = os_readkey(&scan);
        if (c == 0) continue;                         /* function keys: ignored */
        return c == '\r' ? '\n' : c;
    }
}

#define MAX_SOURCE (4L * 1024 * 1024)

/* The whole file as a NUL-terminated string (caller frees), or NULL. */
static char *slurp(const char *path) {
    FILE *f = fopen(path, "rb");
    if (!f) return NULL;
    size_t cap = 8192, n = 0;
    char *buf = malloc(cap);
    while (buf) {
        size_t got = fread(buf + n, 1, cap - n - 1, f);
        n += got;
        if (n < cap - 1) break;                       /* short read: end of file */
        if (cap > (size_t)MAX_SOURCE) { puts("file too large"); free(buf); fclose(f); return NULL; }
        char *bigger = realloc(buf, cap * 2);
        if (!bigger) { free(buf); buf = NULL; break; }
        buf = bigger; cap *= 2;
    }
    fclose(f);
    if (buf) buf[n] = 0;
    return buf;
}

/* "name" as given, else "name.c" */
static char *load_source(const char *name) {
    char *src = slurp(name);
    if (src) return src;
    char alt[512];
    if (strlen(name) + 3 > sizeof alt) return NULL;
    snprintf(alt, sizeof alt, "%s.c", name);
    return slurp(alt);
}

int cc_main(int argc, char **argv, int do_run) {
    if (argc < 2) { puts(do_run ? "usage: run <file.c>   (the .c is optional)" : "usage: cc <file.c>   (the .c is optional)"); return 1; }
    char *src = load_source(argv[1]);
    if (!src) { NLOG_ERROR("%s: no such file: %s", do_run ? "run" : "cc", argv[1]); puts("no such file"); return 1; }
    NLOG_INFO("%s: compiling %s", do_run ? "run" : "cc", argv[1]);
    int bad = cc_compile(src);
    free(src);
    if (bad) { NLOG_ERROR("%s: %s did not compile", do_run ? "run" : "cc", argv[1]); fflush(stdout); return 1; }
    if (!do_run) { NLOG_INFO("cc: %s compiled, %d instructions", argv[1], cc_code_size()); printf("ok: %d instructions\n", cc_code_size()); return 0; }
    long long r = cc_run();
    NLOG_INFO("run: %s finished with value %lld", argv[1], r);
    fflush(stdout);
    return (int)(r & 0xFF);                           /* the shell shows it as "[exit 0x..]" like any program */
}
