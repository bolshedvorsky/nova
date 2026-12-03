#ifndef NOVA_SYS_RESOURCE_H
#define NOVA_SYS_RESOURCE_H
#include <sys/types.h>
#include <sys/time.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef unsigned long long rlim_t;
#define RLIM_INFINITY (~0ULL)
#define RLIMIT_CPU 0
#define RLIMIT_FSIZE 1
#define RLIMIT_DATA 2
#define RLIMIT_STACK 3
#define RLIMIT_CORE 4
#define RLIMIT_NOFILE 7
#define RLIMIT_AS 9
#define RUSAGE_SELF 0
#define RUSAGE_CHILDREN (-1)
struct rlimit { rlim_t rlim_cur, rlim_max; };
struct rusage { struct timeval ru_utime, ru_stime; long ru_maxrss, ru_minflt, ru_majflt; };
int getrlimit(int resource, struct rlimit *r);   /* fixed answers: NOFILE 64, STACK 1 MB, others unlimited */
int setrlimit(int resource, const struct rlimit *r);   /* accepted, no effect */
int getrusage(int who, struct rusage *u);        /* user time = ms since start */
int getpriority(int which, id_t who);
int setpriority(int which, id_t who, int prio);
#ifdef __cplusplus
}
#endif
#endif
