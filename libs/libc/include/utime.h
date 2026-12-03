#ifndef NOVA_UTIME_H
#define NOVA_UTIME_H
#include <sys/types.h>
#ifdef __cplusplus
extern "C" {
#endif
struct utimbuf { time_t actime, modtime; };
int utime(const char *path, const struct utimbuf *times);   /* accepted, no effect (the firmware sets modification times itself) */
#ifdef __cplusplus
}
#endif
#endif
