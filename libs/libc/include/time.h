#ifndef NOVA_TIME_H
#define NOVA_TIME_H
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
#ifndef NOVA_TIME_T
#define NOVA_TIME_T
typedef long long time_t;
#endif
#ifndef NOVA_CLOCK_T
#define NOVA_CLOCK_T
typedef long long clock_t;
#endif
#ifndef NOVA_CLOCKID_T
#define NOVA_CLOCKID_T
typedef int clockid_t;
#endif
#define CLOCKS_PER_SEC 1000
#define CLOCK_REALTIME           0
#define CLOCK_MONOTONIC          1
#define CLOCK_PROCESS_CPUTIME_ID 2
#define CLOCK_THREAD_CPUTIME_ID  3
#define TIME_UTC 1

struct timespec { time_t tv_sec; long tv_nsec; };
struct tm {
    int tm_sec, tm_min, tm_hour, tm_mday, tm_mon, tm_year, tm_wday, tm_yday, tm_isdst;
    long tm_gmtoff;                                 /* seconds east of UTC (always 0) */
    const char *tm_zone;                            /* "UTC" */
};
extern char *tzname[2];
extern long timezone;
extern int daylight;

clock_t clock(void);                                /* milliseconds since the program started */
time_t time(time_t *t);                             /* seconds since 1970 from the firmware's RTC (treated as UTC) */
double difftime(time_t a, time_t b);
struct tm *gmtime(const time_t *t);
struct tm *gmtime_r(const time_t *t, struct tm *out);
struct tm *localtime(const time_t *t);              /* the time zone is always UTC (TZ is ignored) */
struct tm *localtime_r(const time_t *t, struct tm *out);
time_t mktime(struct tm *tm);
time_t timegm(struct tm *tm);
char *asctime(const struct tm *tm);
char *asctime_r(const struct tm *tm, char *buf);    /* buf: 26 bytes */
char *ctime(const time_t *t);
char *ctime_r(const time_t *t, char *buf);
void tzset(void);
/* strftime: %a %A %b %B %c %C %d %D %e %F %g %G %h %H %I %j %k %l %m %M %n %p %P %r %R %s %S %t %T %u %U %V %w %W %x %X %y %Y %z %Z %% */
size_t strftime(char *s, size_t max, const char *fmt, const struct tm *tm);
char *strptime(const char *s, const char *fmt, struct tm *tm);   /* %Y %m %d %H %M %S %y %j %e %b %B %a %A %T %D %F %R %n %t %% */

int clock_gettime(clockid_t id, struct timespec *ts);   /* REALTIME: RTC (1 s resolution + ms from the timer), MONOTONIC: ARM timer */
int clock_getres(clockid_t id, struct timespec *ts);
int nanosleep(const struct timespec *req, struct timespec *rem);   /* Stall(); never interrupted */
int clock_nanosleep(clockid_t id, int flags, const struct timespec *req, struct timespec *rem);
#ifdef __cplusplus
}
#endif
#endif
