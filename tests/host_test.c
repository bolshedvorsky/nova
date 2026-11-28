/* Host-side harness: compiles src/cc.c natively and runs a .c file given as argv[1]. */
#include <stdio.h>
#include <stdlib.h>
#include "../src/os.h"
#include "../src/cc.h"
void putc16(CHAR16 c) { putchar((int)c); }
void puts_(const char *s) { fputs(s, stdout); }
void putnum(u64 n) { printf("%llu", n); }
void os_color(UINTN a) { (void)a; }
void os_reset_color(void) {}
int os_interrupted(void) { return 0; }
long long os_getchar(void) { return getchar(); }
int main(int argc, char **argv) {
    FILE *f = fopen(argv[1], "rb"); if (!f) return 2;
    static char buf[65536]; size_t n = fread(buf, 1, sizeof buf - 1, f); buf[n] = 0; fclose(f);
    if (cc_compile(buf)) return 1;
    long long r = cc_run(); printf("[exit %lld]\n", r); return 0;
}
