#ifndef NOVA_SYS_STAT_H
#define NOVA_SYS_STAT_H
#include <sys/types.h>
#include <time.h>
#define S_IFMT  0170000
#define S_IFDIR 0040000
#define S_IFREG 0100000
#define S_ISDIR(m) (((m) & S_IFMT) == S_IFDIR)
#define S_ISREG(m) (((m) & S_IFMT) == S_IFREG)
struct stat { mode_t st_mode; off_t st_size; time_t st_mtime; };
int stat(const char *path, struct stat *st);        /* st_mode (file/dir), st_size and st_mtime only */
int mkdir(const char *path, mode_t mode);           /* mode is ignored */
#endif
