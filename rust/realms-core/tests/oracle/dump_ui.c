/* Oracle for the Rust port: runs the C UI test unchanged but prints a hash of every "screenshot" (the 640x400 frame). */
#include <stdio.h>
#include <string.h>
#include "../../../../games/realms/platform.h"
#include "../../../../games/realms/host.h"
static int hash_png(const char *path, int scale) {
    unsigned h = 2166136261u; (void)scale;
    for (int i = 0; i < SCR_W * SCR_H; i++) h = (h ^ R_fb[i]) * 16777619u;
    const char *n = strrchr(path, '/'); printf("shot %s %08x\n", n ? n + 1 : path, h); return 0;
}
#define host_png hash_png
#include "../../../../games/realms/test/test_ui.c"
