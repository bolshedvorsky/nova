/* Host harness for the cc / run programs (apps/cc/ccmain.c): runs them on REAL files with the fake screen and scripted
 * keys of host_tui.c. Usage: host_cc cc|run '<keys>' [arguments...]; prints "[status N]" with the program's exit status. */
#include <stdio.h>
#include <string.h>
#include "tui.h"
#include "host_tui.h"
#include "ccmain.h"

int main(int argc, char **argv) {
    if (argc < 3) return 2;
    host_tui_script(argv[2]);
    int st = cc_main(argc - 2, argv + 2, !strcmp(argv[1], "run"));   /* argv[2] (the keys) stands for the program name */
    fflush(stdout);
    printf("[status %d]\n", st);
    return 0;
}
