/* Host harness for the file manager program (apps/nc/nc.c): runs it on REAL files in the current directory (the test
 * script makes a fresh temp tree) with the fake screen and scripted keys of host_tui.c.
 *   Usage: host_nc '<keys>' [start-directory]
 * Programs nc starts are fakes found through PATH (tests/run_nc_tests.sh puts scripts named edit and run there, and
 * tool.efi is a script too), so posix_spawn / system run for real and leave a trace in $NCLOG.
 * Built twice: with -DNO_DIR_RENAME the harness's rename() refuses directories (as a FAT firmware without
 * directory renames would), which makes nc fall back to copy + delete for directory moves. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <sys/stat.h>
#include <unistd.h>
#include "tui.h"
#include "host_tui.h"
#include "nc.h"

/* nc.c is compiled with -Drename=host_rename */
int host_rename(const char *from, const char *to) {
#ifdef NO_DIR_RENAME
    struct stat st;
    if (stat(from, &st) == 0 && S_ISDIR(st.st_mode)) { errno = EXDEV; return -1; }
#endif
    return rename(from, to);
}

static void put(const char *name, const char *text) { FILE *f = fopen(name, "wb"); if (f) { fputs(text, f); fclose(f); } }

static void fixtures(void) {
    put("hello.c", "int main() {\n    prints(\"Hello!\\n\");\n    return 7;\n}\n");
    put("fib.c", "int fib(int n) { if (n<2) return n; return fib(n-1)+fib(n-2); }\nint main() { print(fib(10)); return 0; }\n");
    put("notes.txt", "line one\nline two\n");
    put("alpha.txt", "a\n"); put("Zeta.txt", "zz\n"); put("Report.TXT", "report\n");
    mkdir("src", 0755); put("src/a.c", "int main() { return 3; }\n"); put("src/notes.txt", "other notes\n");
    mkdir("src/deep", 0755); put("src/deep/b.txt", "bbb\n");
    mkdir("emptydir", 0755);
    FILE *f = fopen("long.txt", "wb");                         /* 100 lines: more than fits on a screen */
    for (int i = 1; i <= 100; i++) fprintf(f, "row %d\n", i);
    fclose(f);
    f = fopen("huge.bin", "wb");                               /* bigger than the 256 KB nc views or edits */
    for (int i = 0; i < 300; i++) { char blk[1024]; memset(blk, 'x', sizeof blk); fwrite(blk, 1, sizeof blk, f); }
    fclose(f);
    put("tool.efi", "#!/bin/sh\necho \"tool.efi ran, cwd ends with $(basename \"$(pwd)\")\" >> \"$NCLOG\"\n");
    chmod("tool.efi", 0755);
}

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    char here[1024];
    host_tui_script(argv[1]); os_clear();
    fixtures();
    if (getcwd(here, sizeof here)) host_tui_substitute(here);
    char *av[3] = { "nc", argc > 2 ? argv[2] : NULL, NULL };
    return nc_main(argc > 2 ? 2 : 1, av);
}
