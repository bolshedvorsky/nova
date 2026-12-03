#ifndef NOVA_SYS_SELECT_H
#define NOVA_SYS_SELECT_H
#include <sys/types.h>
#include <time.h>
#include <signal.h>
#ifdef __cplusplus
extern "C" {
#endif
#ifndef NOVA_TIMEVAL
#define NOVA_TIMEVAL
struct timeval;
#endif
#define FD_SETSIZE 1024
typedef struct { unsigned int fds_bits[FD_SETSIZE / 32]; } fd_set;
#define FD_ZERO(s)   do { for (unsigned _i = 0; _i < FD_SETSIZE / 32; _i++) (s)->fds_bits[_i] = 0; } while (0)
#define FD_SET(n, s)   ((s)->fds_bits[(n) / 32] |= 1u << ((n) % 32))
#define FD_CLR(n, s)   ((s)->fds_bits[(n) / 32] &= ~(1u << ((n) % 32)))
#define FD_ISSET(n, s) (((s)->fds_bits[(n) / 32] >> ((n) % 32)) & 1)
/* Files and pipes are always ready; the console (fd 0) is readable when a key is waiting. Never blocks for longer than the
 * timeout (it waits by polling the keyboard). */
int select(int nfds, fd_set *r, fd_set *w, fd_set *e, struct timeval *timeout);
int pselect(int nfds, fd_set *r, fd_set *w, fd_set *e, const struct timespec *timeout, const sigset_t *mask);
#ifdef __cplusplus
}
#endif
#endif
