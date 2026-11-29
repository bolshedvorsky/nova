/* Host harness for the editor program (apps/edit/edit.c): runs it on REAL files in the current directory (the test script
 * makes a fresh temp directory) with the fake screen and scripted keys of host_tui.c, then prints the files it was
 * told about.   Usage: host_edit '<keys>' edit|nano <file> [more files to print afterwards]
 * With the file name "-" nothing is edited (fixtures only). */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include "tui.h"
#include "host_tui.h"
#include "edit.h"

static void put(const char *name, const char *text) { FILE *f = fopen(name, "wb"); if (f) { fputs(text, f); fclose(f); } }

static void fixtures(void) {
    put("hello.c", "int main() {\n    prints(\"Hello!\\n\");\n    return 7;\n}\n");
    put("fib.c", "int fib(int n) { if (n<2) return n; return fib(n-1)+fib(n-2); }\nint main() { print(fib(10)); return 0; }\n");
    put("notes.txt", "line one\nline two\n");
    mkdir("src", 0755); put("src/a.c", "int main() { return 3; }\n");
    FILE *f = fopen("long.txt", "wb");                         /* 100 lines: more than fits on a screen */
    for (int i = 1; i <= 100; i++) fprintf(f, "row %d\n", i);
    fclose(f);
    f = fopen("huge.bin", "wb");                               /* bigger than the 256 KB the editor accepts */
    for (int i = 0; i < 300; i++) { char blk[1024]; memset(blk, 'x', sizeof blk); fwrite(blk, 1, sizeof blk, f); }
    fclose(f);
}

int main(int argc, char **argv) {
    if (argc < 4) return 2;
    host_tui_script(argv[1]); os_clear();
    fixtures();
    char *av[] = { argv[2], argv[3], NULL };
    int style_nano = !strcmp(argv[2], "nano");
    if (strcmp(argv[3], "-")) edit_main(2, av, style_nano);
    fflush(stdout);
    for (int i = 3; i < argc; i++) {                           /* print the edited file, then any extra files named after it */
        struct stat st;
        FILE *ef = stat(argv[i], &st) == 0 && S_ISREG(st.st_mode) ? fopen(argv[i], "rb") : NULL;
        if (!ef) { printf(stat(argv[i], &st) == 0 ? "--- %s is not a regular file ---\n" : "--- %s not present ---\n", argv[i]); continue; }
        static char data[300 * 1024]; size_t n = fread(data, 1, sizeof data - 1, ef); fclose(ef); data[n] = 0;
        int lines = 0; for (size_t k = 0; k < n; k++) if (data[k] == '\n') lines++;
        if (n > 400) {                                         /* long files: the first and last two lines and the counts */
            const char *e = data + n, *p = data;
            printf("--- %s (%zu bytes, %d lines) ---\n", argv[i], n, lines);
            for (int l = 0; l < lines && p < e; l++) {
                const char *q = memchr(p, '\n', (size_t)(e - p));
                if (l < 2 || l >= lines - 2) fwrite(p, 1, (size_t)(q - p) + 1, stdout);
                else if (l == 2) puts("[...]");
                p = q + 1;
            }
            continue;
        }
        printf("--- %s (%zu bytes) ---\n%s", argv[i], n, data);
        if (n && data[n - 1] != '\n') putchar('\n');
    }
    return 0;
}
