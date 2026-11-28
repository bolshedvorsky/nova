#ifndef NOVA_UTIME_H
#define NOVA_UTIME_H
#include <sys/types.h>
struct utimbuf { time_t actime, modtime; };
int utime(const char *path, const struct utimbuf *times);   /* accepted, no effect (the firmware sets modification times itself) */
#endif
