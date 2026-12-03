/* Clocks and delays: the ARM generic timer (monotonic), the firmware RTC (wall clock), BootServices Stall (sleeping). */
#include <errno.h>
#include <sys/resource.h>
#include <sys/time.h>
#include <sys/times.h>
#include <time.h>
#include <unistd.h>
#include <nova/uefi.h>
#include "internal.h"
#include "thread.h"

long long __nova_days_from_civil(long long y, unsigned m, unsigned d);     /* timeconv.c */

unsigned long long nova_ticks_ms(void) {
    u64 c, f;
    __asm__ volatile("mrs %0, cntvct_el0" : "=r"(c));
    __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(f));
    return (c / f) * 1000 + ((c % f) * 1000) / f;
}

unsigned long long __nova_t0(void) {
    static unsigned long long t0; static int set;
    if (!set) { t0 = nova_ticks_ms(); set = 1; }
    return t0;
}
clock_t clock(void) { return (clock_t)(nova_ticks_ms() - __nova_t0()); }

long long __nova_efi_time(const void *p) {
    const EFI_TIME *t = p;
    return __nova_days_from_civil(t->Year, t->Month, t->Day) * 86400 + t->Hour * 3600 + t->Minute * 60 + t->Second;
}

time_t time(time_t *out) {
    EFI_TIME t; time_t r = 0;
    if (nova_st->runtime && nova_st->runtime->GetTime(&t, NULL) == 0) r = (time_t)__nova_efi_time(&t);
    if (out) *out = r;
    return r;
}

/* wall clock with millisecond resolution: the RTC second sampled once, advanced by the monotonic timer */
static long long realtime_ms(void) {
    static long long base_wall, base_mono; static int set;
    if (!set) { base_wall = (long long)time(NULL) * 1000; base_mono = (long long)nova_ticks_ms(); set = 1; }
    return base_wall + ((long long)nova_ticks_ms() - base_mono);
}

int clock_gettime(clockid_t id, struct timespec *ts) {
    long long ms;
    switch (id) {
    case CLOCK_REALTIME: ms = realtime_ms(); break;
    case CLOCK_MONOTONIC: ms = (long long)nova_ticks_ms(); break;
    case CLOCK_PROCESS_CPUTIME_ID: case CLOCK_THREAD_CPUTIME_ID: ms = (long long)(nova_ticks_ms() - __nova_t0()); break;
    default: errno = EINVAL; return -1;
    }
    ts->tv_sec = ms / 1000; ts->tv_nsec = (long)(ms % 1000) * 1000000L;
    return 0;
}
int clock_getres(clockid_t id, struct timespec *ts) {
    if (id < 0 || id > CLOCK_THREAD_CPUTIME_ID) { errno = EINVAL; return -1; }
    if (ts) { ts->tv_sec = 0; ts->tv_nsec = 1000000L; }            /* 1 ms */
    return 0;
}
int gettimeofday(struct timeval *tv, struct timezone *tz) {
    if (tv) { long long ms = realtime_ms(); tv->tv_sec = ms / 1000; tv->tv_usec = (suseconds_t)(ms % 1000) * 1000; }
    if (tz) { tz->tz_minuteswest = 0; tz->tz_dsttime = 0; }
    return 0;
}
int settimeofday(const struct timeval *tv, const struct timezone *tz) { (void)tv; (void)tz; errno = EPERM; return -1; }

void __nova_stall_us(unsigned long long us) {
    while (us) {                                                   /* Stall takes a UINTN: do it in chunks */
        unsigned long long c = us > 1000000 ? 1000000 : us;
        ((EFI_STATUS (*)(u64))nova_st->bs->fn[BS_STALL])(c);
        us -= c;
    }
}
int nanosleep(const struct timespec *req, struct timespec *rem) {
    if (!req || req->tv_sec < 0 || req->tv_nsec < 0 || req->tv_nsec >= 1000000000L) { errno = EINVAL; return -1; }
    unsigned long long us = (unsigned long long)req->tv_sec * 1000000ULL + (unsigned long long)(req->tv_nsec + 999) / 1000;
    unsigned long long start = nova_ticks_ms();
    int r = __nova_sleep_us(us);                                   /* the other threads run meanwhile */
    if (rem) {
        unsigned long long spent = (nova_ticks_ms() - start) * 1000, left = r && us > spent ? us - spent : 0;
        rem->tv_sec = (time_t)(left / 1000000); rem->tv_nsec = (long)(left % 1000000) * 1000;
    }
    return r;
}
int clock_nanosleep(clockid_t id, int flags, const struct timespec *req, struct timespec *rem) {
    if (flags & 1) {                                               /* TIMER_ABSTIME */
        struct timespec now; clock_gettime(id, &now);
        long long d = ((long long)req->tv_sec - now.tv_sec) * 1000000000LL + (req->tv_nsec - now.tv_nsec);
        if (d <= 0) return 0;
        struct timespec rel = { (time_t)(d / 1000000000LL), (long)(d % 1000000000LL) };
        return nanosleep(&rel, NULL) ? errno : 0;
    }
    return nanosleep(req, rem) ? errno : 0;
}
int usleep(useconds_t us) { return __nova_sleep_us(us); }
unsigned sleep(unsigned s) {                                       /* the seconds left if SIGALRM cut it short */
    unsigned long long start = nova_ticks_ms();
    if (!__nova_sleep_us((unsigned long long)s * 1000000ULL)) return 0;
    unsigned long long spent = (nova_ticks_ms() - start) / 1000;
    return s > spent ? (unsigned)(s - spent) : 0;
}

clock_t times(struct tms *b) {
    clock_t t = (clock_t)((nova_ticks_ms() - __nova_t0()) / 10);   /* 100 ticks per second */
    if (b) { b->tms_utime = t; b->tms_stime = b->tms_cutime = b->tms_cstime = 0; }
    return t;
}
int getrusage(int who, struct rusage *u) {
    (void)who;
    unsigned long long ms = nova_ticks_ms() - __nova_t0();
    u->ru_utime.tv_sec = (time_t)(ms / 1000); u->ru_utime.tv_usec = (suseconds_t)(ms % 1000) * 1000;
    u->ru_stime.tv_sec = 0; u->ru_stime.tv_usec = 0; u->ru_maxrss = u->ru_minflt = u->ru_majflt = 0;
    return 0;
}
int setitimer(int which, const struct itimerval *nv, struct itimerval *old) { (void)which; (void)nv; (void)old; errno = ENOSYS; return -1; }
int getitimer(int which, struct itimerval *cur) {
    (void)which;
    if (cur) { cur->it_interval.tv_sec = cur->it_interval.tv_usec = cur->it_value.tv_sec = cur->it_value.tv_usec = 0; }
    return 0;
}
