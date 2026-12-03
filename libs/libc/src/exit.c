/* exit / atexit and the assert failure hook (abort is in signal.c, _exit in proc.c). */
#include <stdlib.h>
#include <stdio.h>
#include <unistd.h>
#include <assert.h>
#include <nova/uefi.h>
#include "internal.h"
#include "posix.h"

/* The first 32 handlers (the minimum C promises) need no memory; C++ programs register one per global object, so the
 * list grows on the heap after that. */
#define FIXED_ATEXIT 32
static void (*fixed[FIXED_ATEXIT])(void);
static void (**handlers)(void) = fixed;
static int nhandlers, capacity = FIXED_ATEXIT;

int atexit(void (*fn)(void)) {
    if (nhandlers == capacity) {
        void (**more)(void) = malloc((size_t)capacity * 2 * sizeof *more);
        if (!more) return -1;
        for (int i = 0; i < nhandlers; i++) more[i] = handlers[i];
        if (handlers != fixed) free(handlers);
        handlers = more; capacity *= 2;
    }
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
