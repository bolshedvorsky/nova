/* Freeciv port: just enough of the BSD network headers for the unmodified source; fcnet.c implements them in memory. */
#pragma once
#include <netinet/in.h>
unsigned int inet_addr(const char *s);
