/* exit / atexit and the assert failure hook (abort is in signal.c, _exit in proc.c). */
#include <stdlib.h>
#include <stdio.h>
#include <unistd.h>
#include <assert.h>
#include <nova/uefi.h>
#include "internal.h"
#include "posix.h"

#define MAX_ATEXIT 32
static void (*handlers[MAX_ATEXIT])(void);
static int nhandlers;

int atexit(void (*fn)(void)) {
    if (nhandlers >= MAX_ATEXIT) return -1;
    handlers[nhandlers++] = fn;
    return 0;
}

void __nova_run_exit(void) {
    while (nhandlers > 0) { void (*fn)(void) = handlers[--nhandlers]; fn(); }
    __nova_fclose_all();
    __nova_fd_closeall();
}

void exit(int code) {
    if (__nova_in_vfork()) _exit(code);          /* undefined by POSIX in a vfork child; we treat it like _exit */
    __nova_run_exit();
    _exit(code);
}

void __nova_assert_fail(const char *expr, const char *file, int line) {
    fprintf(stderr, "assertion failed: %s (%s:%d)\n", expr, file, line);
    abort();
}
