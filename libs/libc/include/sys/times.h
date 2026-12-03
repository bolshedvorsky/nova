#ifndef NOVA_SYS_TIMES_H
#define NOVA_SYS_TIMES_H
#include <sys/types.h>
#ifdef __cplusplus
extern "C" {
#endif
struct tms { clock_t tms_utime, tms_stime, tms_cutime, tms_cstime; };
clock_t times(struct tms *buf);   /* clock ticks (100/s) since the program started */
#ifdef __cplusplus
}
#endif
#endif
