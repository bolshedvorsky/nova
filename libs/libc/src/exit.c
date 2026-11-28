/* exit / abort / atexit, plus the stubs for getenv and system. */
#include <stdlib.h>
#include <stdio.h>
#include <assert.h>
#include <nova/uefi.h>
#include "internal.h"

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
}

void exit(int code) {
    __nova_run_exit();
    ((EFI_STATUS (*)(EFI_HANDLE, EFI_STATUS, u64, void *))nova_st->bs->fn[BS_EXIT])(nova_image, (EFI_STATUS)(long long)code, 0, NULL);
    for (;;) {}
}

void abort(void) {
    __nova_console_write("abort()\n", 8);
    exit(1);
}

void __nova_assert_fail(const char *expr, const char *file, int line) {
    fprintf(stderr, "assertion failed: %s (%s:%d)\n", expr, file, line);
    abort();
}

char *getenv(const char *name) { (void)name; return NULL; }
int system(const char *cmd) { (void)cmd; return -1; }
