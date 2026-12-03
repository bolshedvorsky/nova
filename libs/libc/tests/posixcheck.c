/* posixcheck: piped input and random bytes on the real machine.
 *   posixcheck cat       copies standard input to standard output
 *   posixcheck random    two draws must differ; prints the first */
#include <stdio.h>
#include <string.h>
#include <sys/random.h>
#include <unistd.h>

int main(int argc, char **argv) {
    if (argc > 1 && !strcmp(argv[1], "cat")) {
        int c, n = 0;
        if (isatty(0)) { puts("nothing is piped in"); return 2; }
        while ((c = getchar()) != EOF) { putchar(c); n++; }
        return n ? 0 : 1;
    }
    if (argc > 1 && !strcmp(argv[1], "random")) {
        unsigned char a[16], b[16];
        if (getentropy(a, sizeof a) || getentropy(b, sizeof b)) { puts("getentropy failed"); return 1; }
        for (int i = 0; i < 16; i++) printf("%02x", a[i]);
        puts("");
        return memcmp(a, b, sizeof a) ? 0 : 1;
    }
    puts("usage: posixcheck cat|random");
    return 2;
}
