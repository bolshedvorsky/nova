#ifndef NOVA_DIRENT_H
#define NOVA_DIRENT_H
#include <sys/types.h>
#ifdef __cplusplus
extern "C" {
#endif
#define DT_UNKNOWN 0
#define DT_FIFO    1
#define DT_CHR     2
#define DT_DIR     4
#define DT_BLK     6
#define DT_REG     8
#define DT_LNK     10
#define DT_SOCK    12
struct dirent { ino_t d_ino; unsigned char d_type; char d_name[256]; };
typedef struct NOVA_DIR DIR;
DIR *opendir(const char *path);
DIR *fdopendir(int fd);
struct dirent *readdir(DIR *d);                     /* "." and ".." first, then the entries in the firmware's order */
int readdir_r(DIR *d, struct dirent *entry, struct dirent **result);
void rewinddir(DIR *d);
int closedir(DIR *d);
long telldir(DIR *d);
void seekdir(DIR *d, long pos);
int dirfd(DIR *d);
int scandir(const char *path, struct dirent ***list, int (*filter)(const struct dirent *),
            int (*compar)(const struct dirent **, const struct dirent **));
int alphasort(const struct dirent **a, const struct dirent **b);
int versionsort(const struct dirent **a, const struct dirent **b);
#ifdef __cplusplus
}
#endif
#endif
