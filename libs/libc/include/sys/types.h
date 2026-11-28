#ifndef NOVA_SYS_TYPES_H
#define NOVA_SYS_TYPES_H
#include <stddef.h>
typedef long long ssize_t;
typedef long long off_t;
typedef long long off64_t;
typedef unsigned int mode_t;
typedef int pid_t;
typedef unsigned int uid_t;
typedef unsigned int gid_t;
typedef unsigned long long dev_t;
typedef unsigned long long ino_t;
typedef unsigned int nlink_t;
typedef int blksize_t;
typedef long long blkcnt_t;
typedef unsigned int useconds_t;
typedef long suseconds_t;
typedef int id_t;
typedef int clockid_t;
#ifndef NOVA_TIME_T
#define NOVA_TIME_T
typedef long long time_t;
#endif
#ifndef NOVA_CLOCK_T
#define NOVA_CLOCK_T
typedef long long clock_t;
#endif
typedef unsigned char u_char;
typedef unsigned short u_short;
typedef unsigned int u_int;
typedef unsigned long u_long;
#endif
