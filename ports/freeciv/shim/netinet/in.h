/* Freeciv port: just enough of the BSD network headers for the unmodified source; fcnet.c implements them in memory. */
#pragma once
#include <sys/socket.h>
#define INADDR_ANY 0u
struct in_addr { unsigned int s_addr; };
struct sockaddr_in { unsigned short sin_family, sin_port; struct in_addr sin_addr; char sin_zero[8]; };
unsigned short htons(unsigned short v);
unsigned int htonl(unsigned int v);
