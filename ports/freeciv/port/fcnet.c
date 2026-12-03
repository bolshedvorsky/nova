/* See fcnet.h. Not compiled with fcwrap.h: read/write/close here are the C library's. */
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include "fcnet.h"
#include "fcswitch.h"

enum { LISTEN = 40, SERVER_END = 41, CLIENT_END = 42, SPARE = 43 };

typedef struct { unsigned char *data; unsigned long len, cap; int closed; } Pipe;
static Pipe to_server, to_client, console;
static int connecting;                          /* connect() happened, accept() not yet */
static void *client_sp, *server_sp;

static void put(Pipe *p, const void *buf, unsigned long n) {
    if (p->len + n > p->cap) {
        p->cap = (p->len + n) * 2;
        p->data = realloc(p->data, p->cap);
        if (!p->data) { fprintf(stderr, "fcnet: out of memory\n"); exit(1); }
    }
    memcpy(p->data + p->len, buf, n);
    p->len += n;
}
static long take(Pipe *p, void *buf, unsigned long n) {
    if (n > p->len) n = p->len;
    memcpy(buf, p->data, n);
    p->len -= n;
    memmove(p->data, p->data + n, p->len);
    return (long)n;
}
static Pipe *incoming(int fd) { return fd == SERVER_END ? &to_server : fd == CLIENT_END ? &to_client : fd == 0 ? &console : NULL; }

int fc_socket(int type) { static int made; return type != 1 ? SPARE : made++ == 0 ? LISTEN : CLIENT_END; }
int fc_listen(int s) { (void)s; return 0; }
int fc_connect(int s) { (void)s; connecting = 1; return 0; }
int fc_accept(int s) { (void)s; if (!connecting) return -1; connecting = 0; return SERVER_END; }

static int ready(int fd) {
    if (fd == LISTEN) return connecting;
    Pipe *p = incoming(fd);
    return p && (p->len || p->closed);
}
/* Server side only: when nothing is readable the client gets a turn; still nothing afterwards is a timeout. */
int fc_select(int nfds, fd_set *r) {
    for (int turn = 0; turn < 2; turn++) {
        int n = 0;
        for (int fd = 0; fd < nfds; fd++) n += FD_ISSET(fd, r) && ready(fd);
        if (n) {
            for (int fd = 0; fd < nfds; fd++) if (FD_ISSET(fd, r) && !ready(fd)) FD_CLR(fd, r);
            return n;
        }
        if (turn == 0) fc_switch(&server_sp, client_sp);
    }
    FD_ZERO(r);
    return 0;
}
long fc_read(int fd, void *buf, unsigned long n) {
    Pipe *p = incoming(fd);
    return p ? take(p, buf, n) : read(fd, buf, n);
}
long fc_write(int fd, const void *buf, unsigned long n) {
    if (fd == SERVER_END) put(&to_client, buf, n);
    else if (fd == CLIENT_END) put(&to_server, buf, n);
    else return write(fd, buf, n);
    return (long)n;
}
int fc_close(int fd) {
    if (fd == SERVER_END) to_client.closed = 1;
    else if (fd == CLIENT_END) to_server.closed = 1;
    else if (fd < LISTEN || fd > SPARE) return close(fd);
    return 0;
}

void fc_start_server(void (*entry)(void), unsigned long stack_bytes) {
    unsigned char *stack = malloc(stack_bytes);
    if (!stack) { fprintf(stderr, "fcnet: no memory for the server stack\n"); exit(1); }
    unsigned long top = ((unsigned long)(size_t)stack + stack_bytes) & ~15ull;
    void **frame = (void **)(size_t)(top - 160);
    memset(frame, 0, 160);
    frame[1] = (void *)entry;                    /* x30 of the first switch */
    server_sp = frame;
}
void fc_pump(void) { fc_switch(&client_sp, server_sp); }
void fc_console(const char *line) { put(&console, line, strlen(line)); }
unsigned long fc_pending(int fd) { Pipe *p = incoming(fd); return p ? p->len : 0; }

int fc_quiet;
int fc_printf(const char *format, ...) {
    if (fc_quiet) return 0;
    va_list ap;
    va_start(ap, format);
    int n = vprintf(format, ap);
    va_end(ap);
    return n;
}
int fc_fprintf(void *stream, const char *format, ...) {
    if (fc_quiet && (stream == stdout || stream == stderr)) return 0;
    va_list ap;
    va_start(ap, format);
    int n = vfprintf(stream, format, ap);
    va_end(ap);
    return n;
}
