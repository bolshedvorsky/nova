#ifndef NOVA_POLL_H
#define NOVA_POLL_H
#ifdef __cplusplus
extern "C" {
#endif
#define POLLIN   0x001
#define POLLPRI  0x002
#define POLLOUT  0x004
#define POLLERR  0x008
#define POLLHUP  0x010
#define POLLNVAL 0x020
#define POLLRDNORM 0x040
#define POLLWRNORM 0x100
typedef unsigned int nfds_t;
struct pollfd { int fd; short events, revents; };
/* see select(): files/pipes ready, stdin ready when a key is waiting; waits up to timeout ms by polling the keyboard */
int poll(struct pollfd *fds, nfds_t n, int timeout_ms);
#ifdef __cplusplus
}
#endif
#endif
