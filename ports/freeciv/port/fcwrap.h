/* Freeciv port: forced into every Freeciv file (-include). Sends its network and descriptor calls to fcnet.c, so the
 * unmodified client and server can live in one program. The system headers come first so the renaming below does not
 * touch their declarations. */
#ifndef FCWRAP_H
#define FCWRAP_H
#include <sys/types.h>
#include <sys/time.h>
#include <sys/select.h>
#include <sys/socket.h>
#include <netinet/in.h>
#include <arpa/inet.h>
#include <netdb.h>
#include <unistd.h>
#include <stdio.h>
#include "fcnet.h"
#define socket(d, t, p) fc_socket(t)
#define bind(s, a, l) 0
#define listen(s, n) fc_listen(s)
#define accept(s, a, l) fc_accept(s)
#define connect(s, a, l) fc_connect(s)
#define setsockopt(s, l, n, v, z) 0
#define sendto(s, b, n, f, a, l) ((int)(n))
#define gethostbyname(n) ((struct hostent *)0)
#define htons(v) ((unsigned short)(v))
#define htonl(v) ((unsigned int)(v))
#define inet_addr(s) 0u
#define gethostbyaddr(a, l, t) ((struct hostent *)0)
#define select(n, r, w, e, t) fc_select(n, r)
#define read(f, b, n) fc_read(f, b, n)
#define write(f, b, n) fc_write(f, b, n)
#define close(f) fc_close(f)
/* with a graphical client the server's console chatter must not scribble over the picture (fcnet.c) */
#define printf(...) fc_printf(__VA_ARGS__)
#define puts(s) fc_printf("%s\n", s)
#define fprintf(f, ...) fc_fprintf(f, __VA_ARGS__)
#define putchar(c) fc_printf("%c", c)
#endif
