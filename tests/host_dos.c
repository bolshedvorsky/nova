/* Host harness for the DOS layer: reads command lines from argv[1] and runs them through dos_exec().
 * Uses the real registry (cmd.c), dos.c, fs.c and the compiler; console is stdout. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "os.h"
#include "fs.h"
#include "cmd.h"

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
int  os_exec(const void *img, UINTN size, const char *cmdline, u64 *status) { (void)img; printf("[native program: %zu bytes, command line \"%s\"]\n", (size_t)size, cmdline); *status = 0; return 1; }
int  os_exec_file(const char *abs, UINTN size, const char *cmdline, u64 *status) { printf("[native program from disk: %s, %zu bytes, command line \"%s\"]\n", abs, (size_t)size, cmdline); *status = 0; return 1; }
int  disk_save(File *f) { (void)f; return 1; }
int  disk_mkdir(const char *n) { fprintf(stderr, "  [disk_mkdir %s]\n", n); return 1; }
void disk_delete(const char *n) { (void)n; }

const Module modules[] = { { "dos", "dos", dos_init }, { "cc", "cc", cc_cmds_init } };
const int n_modules = 2;

int main(int argc, char **argv) {
    (void)argc;
    cmd_set_module("dos"); dos_init(); cmd_set_module("cc"); cc_cmds_init(); cmd_set_module("exec"); exec_init();
    fs_put(fs_create("hello.c"), "int main() {\n    prints(\"Hello!\\n\");\n    return 7;\n}\n");
    fs_put(fs_create("fib.c"), "int fib(int n) { if (n<2) return n; return fib(n-1)+fib(n-2); }\nint main() { print(fib(10)); return 0; }\n");
    fs_create_big("huge.efi", 5000000);
    fs_put(fs_create("tool.efi"), "MZ-pretend-binary");
    fs_put(fs_create("notes.txt"), "pear\nApple\nfig\nbanana\n");
    fs_put(fs_create("loop.bat"),
        "@echo off\nset N=a\n:again\nif %N%==aaa goto done\necho N is %N%\nset N=%N%a\ngoto again\n:done\necho finished %1\n");
    { File *big = fs_create("big.txt");               /* 12000 lines, 120 KB: far beyond the old 4 KB limit */
      for (int i = 11999; i >= 0; i--) { char b[24]; snprintf(b, sizeof b, "row %05d\n", i); fs_put(big, b); } }
    FILE *f = fopen(argv[1], "r"); if (!f) return 2;
    char line[256];
    while (fgets(line, sizeof line, f)) {
        size_t n = strlen(line); while (n && (line[n - 1] == '\n' || line[n - 1] == '\r')) line[--n] = 0;
        printf("> %s\n", line);
        dos_exec(line);
    }
    return 0;
}
