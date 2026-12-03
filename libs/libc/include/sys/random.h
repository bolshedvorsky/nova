#ifndef NOVA_SYS_RANDOM_H
#define NOVA_SYS_RANDOM_H
#include <sys/types.h>
#ifdef __cplusplus
extern "C" {
#endif
/* Random bytes from the kernel. On a machine without a hardware random source (VirtualBox ARM may be one) the seed is
 * only timer jitter: good for ids and sequence numbers, not for secrets. */
#define GRND_NONBLOCK 1
#define GRND_RANDOM   2
ssize_t getrandom(void *buf, size_t len, unsigned flags);
int getentropy(void *buf, size_t len);              /* at most 256 bytes */
#ifdef __cplusplus
}
#endif
#endif
