/*
 * hello.efi - a native ARM64 UEFI program for Nova's `exec`, written against libs/libc.
 * Prints a greeting and the command line it was started with; the exit status (42) is shown by Nova.
 */
#include <stdio.h>

int main(int argc, char **argv) {
    printf("Hello from a native ARM64 EFI program!\n");
    printf("argc = %d\n", argc);
    for (int i = 0; i < argc; i++) printf("  argv[%d] = \"%s\"\n", i, argv[i]);
    return 42;
}
