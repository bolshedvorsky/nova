/*
 * poll / select: files, directories and /dev/null are always ready; a pipe is readable when it holds data or has no
 * writer left; the console is readable when a key is waiting. With nothing ready the call waits (polling the keyboard
 * every 10 ms) until the timeout - but only if a console descriptor is being watched: nothing else could ever become
 * ready for a single thread, so an infinite wait on pipes alone returns 0 instead of hanging.
 */
#include <errno.h>
#include <poll.h>
#include <string.h>
#include <sys/select.h>
#include <sys/time.h>
#include <unistd.h>
#include <time.h>
#include "posix.h"
#include "thread.h"

static long long now_ms(void) { struct timespec ts; clock_gettime(CLOCK_MONOTONIC, &ts); return (long long)ts.tv_sec * 1000 + ts.tv_nsec / 1000000; }

int poll(struct pollfd *fds, nfds_t n, int timeout_ms) {
    long long deadline = timeout_ms < 0 ? -1 : now_ms() + timeout_ms;
    for (;;) {
        int ready = 0, console = 0;
        for (nfds_t i = 0; i < n; i++) {
            fds[i].revents = 0;
            if (fds[i].fd < 0) continue;
            int r = __nova_fd_poll(fds[i].fd, fds[i].events);
            if (r & POLLNVAL) { fds[i].revents = POLLNVAL; ready++; continue; }
            r &= fds[i].events | POLLERR | POLLHUP;
            if (r) { fds[i].revents = (short)r; ready++; }
            else if ((fds[i].events & POLLIN) && isatty(fds[i].fd)) console = 1;
        }
        if (ready || timeout_ms == 0) return ready;
        if (timeout_ms < 0 && !console && __nova_threads_alive() == 1) return 0;   /* nobody could ever make it ready */
        if (deadline >= 0 && now_ms() >= deadline) return 0;
        if (usleep(10000)) return -1;                                /* SIGALRM */
    }
}

int select(int nfds, fd_set *r, fd_set *w, fd_set *e, struct timeval *timeout) {
    if (nfds < 0 || nfds > FD_SETSIZE) { errno = EINVAL; return -1; }
    long long deadline = timeout ? now_ms() + (long long)timeout->tv_sec * 1000 + timeout->tv_usec / 1000 : -1;
    fd_set rr, ww;
    for (;;) {
        int ready = 0, console = 0;
        FD_ZERO(&rr); FD_ZERO(&ww);
        for (int fd = 0; fd < nfds; fd++) {
            int want = (r && FD_ISSET(fd, r) ? POLLIN : 0) | (w && FD_ISSET(fd, w) ? POLLOUT : 0);
            if (!want && !(e && FD_ISSET(fd, e))) continue;
            int rv = __nova_fd_poll(fd, want);
            if (rv & POLLNVAL) { errno = EBADF; return -1; }
            if ((want & POLLIN) && (rv & (POLLIN | POLLHUP))) { FD_SET(fd, &rr); ready++; }
            else if ((want & POLLIN) && isatty(fd)) console = 1;
            if ((want & POLLOUT) && (rv & POLLOUT)) { FD_SET(fd, &ww); ready++; }
        }
        int expired = timeout && now_ms() >= deadline;
        if (ready || expired || (timeout && timeout->tv_sec == 0 && timeout->tv_usec == 0) || (!timeout && !console && __nova_threads_alive() == 1)) {
            if (r) *r = rr;
            if (w) *w = ww;
            if (e) FD_ZERO(e);
            return ready;
        }
        if (usleep(10000)) return -1;                                /* SIGALRM */
    }
}

int pselect(int nfds, fd_set *r, fd_set *w, fd_set *e, const struct timespec *timeout, const sigset_t *mask) {
    (void)mask;
    struct timeval tv;
    if (timeout) { tv.tv_sec = timeout->tv_sec; tv.tv_usec = (suseconds_t)(timeout->tv_nsec / 1000); }
    return select(nfds, r, w, e, timeout ? &tv : NULL);
}
