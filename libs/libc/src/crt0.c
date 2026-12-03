/*
 * crt0: the program entry point. The linker entry is efi_main (/entry:efi_main); it records the system table
 * and image handle, disables the firmware watchdog, splits the UCS-2 load options (the command line) into
 * argc/argv, takes over the current directory and environment the kernel passes (nova/services.h) and calls the
 * program's `int main(int argc, char **argv)`. main's return value is the EFI exit status.
 */
#include <stdlib.h>
#include <stdint.h>
#include <nova/uefi.h>
#include "internal.h"

EFI_SYSTEM_TABLE *nova_st;
EFI_HANDLE nova_image;

/* clang emits calls to __chkstk for big stack frames on Windows targets; UEFI stacks are already committed. */
__asm__(".text\n.globl __chkstk\n__chkstk:\n    ret\n");

#define ARGBUF 2048
#define MAXARGS 64
static char argbuf[ARGBUF];
static char *argvec[MAXARGS + 1];

/* UCS-2 -> UTF-8 into argbuf, then split on blanks; "double quotes" group words (the quotes are dropped) */
static int parse_args(const u16 *w, char **argv) {
    int n = 0;
    for (; *w && n < ARGBUF - 4; w++) {
        u16 c = *w;
        if (c < 0x80) argbuf[n++] = (char)c;
        else if (c < 0x800) { argbuf[n++] = (char)(0xC0 | c >> 6); argbuf[n++] = (char)(0x80 | (c & 0x3F)); }
        else { argbuf[n++] = (char)(0xE0 | c >> 12); argbuf[n++] = (char)(0x80 | ((c >> 6) & 0x3F)); argbuf[n++] = (char)(0x80 | (c & 0x3F)); }
    }
    argbuf[n] = 0;
    int argc = 0;
    char *p = argbuf;
    while (*p && argc < MAXARGS) {
        while (*p == ' ' || *p == '\t') p++;
        if (!*p) break;
        char *dst = p; argv[argc++] = dst;
        int inq = 0;
        while (*p && (inq || (*p != ' ' && *p != '\t'))) {
            if (*p == '"') { inq = !inq; p++; continue; }
            *dst++ = *p++;
        }
        if (*p) p++;
        *dst = 0;
    }
    return argc;
}

extern int main(int argc, char **argv);

/* C++ global constructors (and C __attribute__((constructor))): the compiler puts pointers to them in .CRT$XC*
 * sections, which the linker sorts by suffix and merges, so they all lie between these two markers. */
typedef void (*ctor_t)(void);
__attribute__((section(".CRT$XCA"), used)) static const ctor_t ctors_begin = 0;
__attribute__((section(".CRT$XCZ"), used)) static const ctor_t ctors_end = 0;
static void run_ctors(void) {
    /* volatile: the compiler must not conclude from the two markers' own values that the range is empty */
    for (const ctor_t *volatile p = &ctors_begin; p < &ctors_end; p++) if (*p) (*p)();
}

EFI_STATUS efi_main(EFI_HANDLE image, EFI_SYSTEM_TABLE *st) {
    nova_image = image; nova_st = st;
    ((EFI_STATUS (*)(u64, u64, u64, void *))st->bs->fn[BS_WATCHDOG])(0, 0, 0, NULL);
    (void)__nova_t0();
    __nova_start_context();                                   /* cwd and environment from the kernel (svc.c) */

    int argc = 0;
    EFI_LOADED_IMAGE *li = NULL;
    if (((EFI_STATUS (*)(EFI_HANDLE, const EFI_GUID *, void **))st->bs->fn[BS_HANDLE_PROTOCOL])(image, &NOVA_LOADED_IMAGE_GUID, (void **)&li) == 0 && li && li->Opt)
        argc = parse_args((const u16 *)li->Opt, argvec);
    if (argc == 0) { argvec[0] = "nova"; argc = 1; }
    argvec[argc] = NULL;

    run_ctors();
    int r = main(argc, argvec);
    __nova_run_exit();
    return (EFI_STATUS)(long long)r;
}
