/* Host-side harness: compiles apps/cc/cc.c natively and runs a .c file given as argv[1]. */
#include <stdio.h>
#include <stdlib.h>
#include "cc.h"
/* the compiler core's console hooks, on the host's stdio */
void cc_putc(int c) { putchar(c); }
void cc_puts(const char *s) { fputs(s, stdout); }
void cc_putnum(unsigned long long n) { printf("%llu", n); }
void cc_color(int attr) { (void)attr; }
int cc_interrupted(void) { return 0; }
long long cc_getchar(void) { return getchar(); }
int main(int argc, char **argv) {
    FILE *f = fopen(argv[1], "rb"); if (!f) return 2;
    static char buf[65536]; size_t n = fread(buf, 1, sizeof buf - 1, f); buf[n] = 0; fclose(f);
    if (cc_compile(buf)) return 1;
    long long r = cc_run(); printf("[exit %lld]\n", r); return 0;
}
