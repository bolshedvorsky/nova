/* Oracle for the Rust port: runs the C UI test unchanged but prints a hash of every "screenshot" (the 640x400 frame).
 * Build (from the repository root, see tests/ui.rs): clang -O0 -o dump_ui dump_ui.c games/minesweeper/{app,mine,render,platform_host}.c */
#include <stdio.h>
#include <string.h>
#include "../../../../games/minesweeper/app.h"
#include "../../../../games/minesweeper/host.h"
static int hash_png(const char *path, int scale) {
    unsigned h = 2166136261u; (void)scale;
    for (int i = 0; i < SCR_W * SCR_H; i++) h = (h ^ R_fb[i]) * 16777619u;
    const char *n = strrchr(path, '/'); printf("shot %s %08x\n", n ? n + 1 : path, h); return 0;
}
#define host_png hash_png
#include "../../../../games/minesweeper/test/test_ui.c"
