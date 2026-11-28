/* Private FILE layout shared by file.c, stdio.c, tmp.c and proc.c. A FILE is a buffer over a file descriptor. */
#ifndef NOVA_LIBC_FILE_H
#define NOVA_LIBC_FILE_H
#include <stdio.h>
#include <sys/types.h>

#define F_READ   1
#define F_WRITE  2
#define F_APPEND 4
#define F_EOF    8
#define F_ERR    16
#define F_UNBUF  32            /* never buffer writes (stderr) */

struct NOVA_FILE {
    int fd, flags;
    unsigned char *buf;          /* BUFSIZ bytes: read-ahead (mode 1) or pending writes (mode 2) */
    size_t bpos, blen;
    int bmode;                   /* 0 idle, 1 reading, 2 writing */
    int ungot;                   /* pushed-back character or -1 */
    struct NOVA_FILE *next;      /* list of open files (flushed at exit) */
    char *tmpname;               /* tmpfile(): deleted on fclose */
    int popen_status;            /* popen(): 0 = not a popen stream, 1 = reading the command's output, 2 = collecting its input */
    int popen_fd;                /* popen "w": read end of the pipe collecting the command's input */
    char *popen_cmd; pid_t popen_pid;
};

size_t __nova_fread(void *p, size_t n, FILE *f);          /* bytes in, bytes out; sets F_EOF / F_ERR */
size_t __nova_fwrite(const void *p, size_t n, FILE *f);
int    __nova_fclose_plain(FILE *f);                      /* fclose without popen handling */
#endif
