/* Host harness for the DOS layer: reads command lines from argv[1] and runs them through dos_exec().
 * Uses the real registry (cmd.c), dos.c, fs.c and the compiler; console is stdout. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "os.h"
#include "fs.h"
#include "cmd.h"

static int fake_run(const char *cmdline, u64 *status);
void console_putc(CHAR16 c) { putchar((int)c); }
/* like the kernel: everything goes through putc16 (defined in dos.c) so output capture works */
void putc16(CHAR16 c);
void puts_(const char *s) { while (*s) putc16((unsigned char)*s++); }
void putnum(u64 n) { char b[24]; snprintf(b, sizeof b, "%llu", n); puts_(b); }
void os_color(UINTN a) { (void)a; }
void os_reset_color(void) {}
int  os_interrupted(void) { return 0; }
long long os_getchar(void) { return 'x'; }
void os_size(int *c, int *r) { *c = 80; *r = 8; }          /* tiny screen: forces `more` to paginate */
void os_goto(int c, int r) { (void)c; (void)r; }
void os_clear(void) {}
void os_cursor(int on) { (void)on; }
void os_draw(const CHAR16 *s) { (void)s; }
CHAR16 os_readkey(u16 *scan) { *scan = 0; return 'y'; }
int  os_time(int *y, int *mo, int *d, int *h, int *mi, int *s) { *y = 2026; *mo = 11; *d = 28; *h = 12; *mi = 0; *s = 0; return 1; }
void *os_alloc(UINTN n) { return malloc((size_t)n); }
void  os_free(void *p) { free(p); }
int  os_exec(const void *img, UINTN size, const char *cmdline, u64 *status) { (void)img; if (!strncmp(cmdline, "run.efi ", 8)) return fake_run(cmdline, status); printf("[native program: %zu bytes, command line \"%s\"]\n", (size_t)size, cmdline); *status = 0; return 1; }
int  os_exec_file(const char *abs, UINTN size, const char *cmdline, u64 *status) { printf("[native program from disk: %s, %zu bytes, command line \"%s\"]\n", abs, (size_t)size, cmdline); *status = 0; return 1; }
int  disk_save(File *f) { (void)f; return 1; }
int  disk_mkdir(const char *n) { fprintf(stderr, "  [disk_mkdir %s]\n", n); return 1; }
void disk_delete(const char *n) { (void)n; }

const Module modules[] = { { "dos", "dos", dos_init } };
const int n_modules = 1;

/* ---- the MiniC runner: /apps/run.efi is a real program on the target (apps/cc, tested on real files by
 * tests/run_cc_tests.sh). Here the fake firmware "starts" it by running the same compiler core on the source file
 * named in the command line, with the console hooks writing through the shell's captured output. ---- */
#include "cc.h"
void cc_putc(int c) { putc16((CHAR16)(c & 0xFFFF)); }
void cc_puts(const char *s) { puts_(s); }
void cc_putnum(unsigned long long n) { putnum(n); }
void cc_color(int attr) { (void)attr; }
int  cc_interrupted(void) { return 0; }
long long cc_getchar(void) { return 'x'; }
static int fake_run(const char *cmdline, u64 *status) {
    const char *a = strchr(cmdline, ' ');
    File *f = a ? fs_find(a + 1) : NULL;
    *status = 1;
    if (!f || cc_compile(f->data)) return 1;
    *status = (u64)(cc_run() & 0xFF);
    return 1;
}

/* ---- the pieces the kernel's services protocol is built from (src/kernel/services.c): environment blocks,
 * commands run for a program with captured output / piped input, exit statuses, nested captures ---- */
static int svc_fail;
#define SCHECK(c) do { if (!(c)) { svc_fail++; printf("services FAIL line %d: %s\n", __LINE__, #c); } } while (0)
static char nested_out[128]; static UINTN nested_n;
static void nested_job(void *arg) { (void)arg; dos_exec_ex("echo inner", NULL, 0, nested_out, sizeof nested_out, &nested_n); puts_("outer text\n"); }
static int services_checks(void) {
    char blk[2048], out[256]; UINTN n = 0;
    dos_exec("set FOO=bar");
    int sz = dos_env_export(blk, sizeof blk);
    SCHECK(sz == 9 && !memcmp(blk, "FOO=bar\0\0", 9));
    dos_env_import("A=1\0b=two words\0\0");
    SCHECK(dos_env_get("a", out, sizeof out) == 1 && !strcmp(out, "1"));          /* names are upper-case, lookups ignore case */
    SCHECK(dos_env_get("B", out, sizeof out) == 9 && !strcmp(out, "two words"));
    SCHECK(dos_env_get("FOO", out, sizeof out) < 0);                              /* import replaces everything */
    dos_env_set("C", "3"); dos_env_set("A", NULL);
    sz = dos_env_export(blk, sizeof blk);
    SCHECK(sz == (int)(strlen("B=two words") + strlen("C=3") + 3) && !memcmp(blk, "B=two words\0C=3\0\0", (size_t)sz));
    SCHECK(dos_env_export(blk, 5) < 0);                                           /* does not fit */
    dos_exec_ex("echo %B%", NULL, 0, out, sizeof out, &n);
    SCHECK(n == 10 && !memcmp(out, "two words\n", 10));
    dos_exec_ex("echo hi", NULL, 0, out, sizeof out, &n);
    SCHECK(n == 3 && !memcmp(out, "hi\n", 3) && dos_status == 0);
    dos_exec_ex("sort", "pear\napple\nfig\n", 15, out, sizeof out, &n);           /* input text acts like the left side of a pipe */
    SCHECK(n == 15 && !memcmp(out, "apple\nfig\npear\n", 15));
    dos_exec_ex("type notes.txt | find /i \"an\"", NULL, 0, out, sizeof out, &n);
    out[n] = 0;
    SCHECK(n > 0 && strstr(out, "banana") && !strstr(out, "pear"));
    dos_exec_ex("no_such_command", NULL, 0, out, sizeof out, &n);
    out[n] = 0;
    SCHECK(dos_status == 127 && strstr(out, "Bad command"));
    dos_exec_ex("tool", NULL, 0, out, sizeof out, &n);                            /* a native program: the status comes from exec */
    out[n] = 0;
    SCHECK(dos_status == 0);
    dos_exec_ex("echo to-file> svc.txt", NULL, 0, NULL, 0, NULL);
    dos_exec_ex("type svc.txt", NULL, 0, out, sizeof out, &n);
    SCHECK(n == 8 && !memcmp(out, "to-file\n", 8));
    dos_exec_ex("echo   ", NULL, 0, out, 3, &n);                                  /* capture buffer too small: truncated, no overrun */
    SCHECK(n <= 2);
    /* nested: a command run (with its own buffer) while an outer capture is active leaves the outer text alone */
    UINTN on = 0; char outer[128];
    dos_capture(nested_job, NULL, outer, sizeof outer, &on);
    SCHECK(on == 11 && !memcmp(outer, "outer text\n", 11));
    SCHECK(nested_n == 6 && !memcmp(nested_out, "inner\n", 6));
    SCHECK(!dos_capturing());
    printf("services: %s\n", svc_fail ? "FAILED" : "OK");
    return svc_fail != 0;
}

int main(int argc, char **argv) {
    (void)argc;
    cmd_set_module("dos"); dos_init(); cmd_set_module("exec"); exec_init();
    fs_put(fs_create("hello.c"), "int main() {\n    prints(\"Hello!\\n\");\n    return 7;\n}\n");
    fs_put(fs_create("fib.c"), "int fib(int n) { if (n<2) return n; return fib(n-1)+fib(n-2); }\nint main() { print(fib(10)); return 0; }\n");
    fs_create_big("huge.efi", 5000000);
    fs_create_abs("apps", 1); fs_put(fs_create("apps/run.efi"), "MZ-run");   /* the installed MiniC runner (see fake_run) */
    fs_put(fs_create("tool.efi"), "MZ-pretend-binary");
    fs_put(fs_create("notes.txt"), "pear\nApple\nfig\nbanana\n");
    fs_put(fs_create("loop.bat"),
        "@echo off\nset N=a\n:again\nif %N%==aaa goto done\necho N is %N%\nset N=%N%a\ngoto again\n:done\necho finished %1\n");
    { File *big = fs_create("big.txt");               /* 12000 lines, 120 KB: far beyond the old 4 KB limit */
      for (int i = 11999; i >= 0; i--) { char b[24]; snprintf(b, sizeof b, "row %05d\n", i); fs_put(big, b); } }
    if (!strcmp(argv[1], "--services")) return services_checks();
    FILE *f = fopen(argv[1], "r"); if (!f) return 2;
    char line[256];
    while (fgets(line, sizeof line, f)) {
        size_t n = strlen(line); while (n && (line[n - 1] == '\n' || line[n - 1] == '\r')) line[--n] = 0;
        printf("> %s\n", line);
        dos_exec(line);
    }
    return 0;
}
