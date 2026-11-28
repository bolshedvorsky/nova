/* Private FILE layout shared by file.c and stdio.c. */
#ifndef NOVA_LIBC_FILE_H
#define NOVA_LIBC_FILE_H
#include <stdio.h>
#include <nova/uefi.h>

#define F_READ   1
#define F_WRITE  2
#define F_APPEND 4
#define F_EOF    8
#define F_ERR    16

enum { K_FILE, K_CONOUT, K_CONIN };

struct NOVA_FILE {
    EFI_FILE *h;                 /* NULL for the console streams */
    int kind, flags;
    unsigned char *buf;          /* BUFSIZ bytes: read-ahead (mode 1) or pending writes (mode 2); for stdin the current line */
    size_t bpos, blen;
    int bmode;                   /* 0 idle, 1 reading, 2 writing */
    int ungot;                   /* pushed-back character or -1 */
    struct NOVA_FILE *next;      /* list of open files (flushed at exit) */
};

size_t __nova_fread(void *p, size_t n, FILE *f);          /* bytes in, bytes out; sets F_EOF / F_ERR */
size_t __nova_fwrite(const void *p, size_t n, FILE *f);
#endif
