/* In-memory stand-in for the one TCP connection between the Freeciv client and server, and the turn-taking between
 * them: the server runs on its own stack and hands control back whenever its select() finds nothing to read. */
#pragma once
#include <sys/types.h>
#include <sys/select.h>

int fc_socket(int type);
int fc_listen(int s);
int fc_accept(int s);
int fc_connect(int s);
int fc_select(int nfds, fd_set *r);
long fc_read(int fd, void *buf, unsigned long n);
long fc_write(int fd, const void *buf, unsigned long n);
int fc_close(int fd);

/* client side */
void fc_start_server(void (*entry)(void), unsigned long stack_bytes);
void fc_pump(void);                           /* let the server run until it waits for input again */
void fc_console(const char *line);            /* a command typed at the server console */
unsigned long fc_pending(int fd);             /* bytes waiting to be read */

extern int fc_quiet;                          /* drop what the server and Freeciv print on the console */
int fc_printf(const char *format, ...);
int fc_fprintf(void *stream, const char *format, ...);     /* files are written as usual */
