#ifndef NOVA_UNISTD_H
#define NOVA_UNISTD_H
#include <stddef.h>
#include <sys/types.h>
unsigned sleep(unsigned seconds);
int usleep(unsigned long long usec);
int unlink(const char *path);
int access(const char *path, int mode);
char *getcwd(char *buf, size_t n);                  /* always "/" */
#define F_OK 0
#define R_OK 4
#define W_OK 2
#define X_OK 1
#endif
