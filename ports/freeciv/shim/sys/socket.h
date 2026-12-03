/* Freeciv port: just enough of the BSD network headers for the unmodified source; fcnet.c implements them in memory. */
#pragma once
#include <sys/types.h>
#include <sys/select.h>
#define AF_INET 2
#define SOCK_STREAM 1
#define SOCK_DGRAM 2
#define SOL_SOCKET 1
#define SO_REUSEADDR 2
struct sockaddr { unsigned short sa_family; char sa_data[14]; };
int socket(int domain, int type, int protocol);
int bind(int s, const struct sockaddr *a, int len);
int listen(int s, int backlog);
int accept(int s, struct sockaddr *a, int *len);
int connect(int s, const struct sockaddr *a, int len);
int setsockopt(int s, int level, int name, const void *v, int len);
int sendto(int s, const void *buf, unsigned long long n, int flags, const struct sockaddr *to, int len);
