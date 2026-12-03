/* Freeciv port: just enough of the BSD network headers for the unmodified source; fcnet.c implements them in memory. */
#pragma once
struct hostent { char *h_name; char **h_aliases; int h_addrtype, h_length; char **h_addr_list; };
#define h_addr h_addr_list[0]
struct hostent *gethostbyname(const char *name);
struct hostent *gethostbyaddr(const char *addr, int len, int type);
