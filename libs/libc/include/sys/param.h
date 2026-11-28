#ifndef NOVA_SYS_PARAM_H
#define NOVA_SYS_PARAM_H
#include <limits.h>
#include <sys/types.h>
#define MAXPATHLEN PATH_MAX
#define MAXNAMLEN NAME_MAX
#define NOFILE OPEN_MAX
#define MAXHOSTNAMELEN HOST_NAME_MAX
#define BSIZE 512
#define DEV_BSIZE 512
#define MIN(a, b) ((a) < (b) ? (a) : (b))
#define MAX(a, b) ((a) > (b) ? (a) : (b))
#define howmany(x, y) (((x) + ((y) - 1)) / (y))
#define roundup(x, y) ((((x) + ((y) - 1)) / (y)) * (y))
#endif
