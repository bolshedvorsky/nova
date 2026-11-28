/* <time.h>, <unistd.h> sleep: the ARM generic timer for clock()/delays, the firmware RTC for time(). */
#include <time.h>
#include <unistd.h>
#include <stdio.h>
#include <nova/uefi.h>
#include "internal.h"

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

static long long days_from_civil(long long y, unsigned m, unsigned d) {
    y -= m <= 2;
    long long era = (y >= 0 ? y : y - 399) / 400;
    unsigned yoe = (unsigned)(y - era * 400);
    unsigned doy = (153 * (m + (m > 2 ? -3 : 9)) + 2) / 5 + d - 1;
    unsigned doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    return era * 146097 + (long long)doe - 719468;
}
long long __nova_efi_time(const void *p) {
    const EFI_TIME *t = p;
    return days_from_civil(t->Year, t->Month, t->Day) * 86400 + t->Hour * 3600 + t->Minute * 60 + t->Second;
}

time_t time(time_t *out) {
    EFI_TIME t; time_t r = 0;
    if (nova_st->runtime && nova_st->runtime->GetTime(&t, NULL) == 0) r = (time_t)__nova_efi_time(&t);
    if (out) *out = r;
    return r;
}
double difftime(time_t a, time_t b) { return (double)(a - b); }

static struct tm tmbuf;
struct tm *gmtime(const time_t *tp) {
    long long t = *tp, days = t / 86400, rem = t % 86400;
    if (rem < 0) { rem += 86400; days--; }
    tmbuf.tm_hour = (int)(rem / 3600); tmbuf.tm_min = (int)(rem % 3600 / 60); tmbuf.tm_sec = (int)(rem % 60);
    tmbuf.tm_wday = (int)((days % 7 + 11) % 7);                       /* 1970-01-01 was a Thursday */
    long long z = days + 719468, era = (z >= 0 ? z : z - 146096) / 146097;
    unsigned doe = (unsigned)(z - era * 146097);
    unsigned yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    long long y = (long long)yoe + era * 400;
    unsigned doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    unsigned mp = (5 * doy + 2) / 153;
    unsigned d = doy - (153 * mp + 2) / 5 + 1, m = mp < 10 ? mp + 3 : mp - 9;
    if (m <= 2) y++;
    tmbuf.tm_year = (int)(y - 1900); tmbuf.tm_mon = (int)m - 1; tmbuf.tm_mday = (int)d; tmbuf.tm_isdst = 0;
    static const int cum[] = { 0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334 };
    int leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    tmbuf.tm_yday = cum[m - 1] + (int)d - 1 + (leap && m > 2);
    return &tmbuf;
}
struct tm *localtime(const time_t *t) { return gmtime(t); }

time_t mktime(struct tm *tm) {
    long long y = tm->tm_year + 1900LL, mon = tm->tm_mon;
    y += mon / 12; mon %= 12; if (mon < 0) { mon += 12; y--; }
    time_t t = days_from_civil(y, (unsigned)mon + 1, 1) * 86400LL + (tm->tm_mday - 1) * 86400LL + tm->tm_hour * 3600LL + tm->tm_min * 60LL + tm->tm_sec;
    struct tm *n = gmtime(&t);
    *tm = *n;                                                         /* normalise the fields */
    return t;
}

size_t strftime(char *s, size_t max, const char *fmt, const struct tm *tm) {
    static const char *wd[] = { "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday" };
    static const char *mn[] = { "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December" };
    size_t n = 0;
    for (; *fmt; fmt++) {
        char t[32]; const char *src = t; size_t len;
        if (*fmt != '%') { t[0] = *fmt; t[1] = 0; }
        else switch (*++fmt) {
        case 'Y': snprintf(t, sizeof t, "%d", tm->tm_year + 1900); break;
        case 'y': snprintf(t, sizeof t, "%02d", tm->tm_year % 100); break;
        case 'm': snprintf(t, sizeof t, "%02d", tm->tm_mon + 1); break;
        case 'd': snprintf(t, sizeof t, "%02d", tm->tm_mday); break;
        case 'H': snprintf(t, sizeof t, "%02d", tm->tm_hour); break;
        case 'M': snprintf(t, sizeof t, "%02d", tm->tm_min); break;
        case 'S': snprintf(t, sizeof t, "%02d", tm->tm_sec); break;
        case 'j': snprintf(t, sizeof t, "%03d", tm->tm_yday + 1); break;
        case 'p': snprintf(t, sizeof t, "%s", tm->tm_hour < 12 ? "AM" : "PM"); break;
        case 'a': snprintf(t, sizeof t, "%.3s", wd[(unsigned)tm->tm_wday % 7]); break;
        case 'A': src = wd[(unsigned)tm->tm_wday % 7]; break;
        case 'b': snprintf(t, sizeof t, "%.3s", mn[(unsigned)tm->tm_mon % 12]); break;
        case 'B': src = mn[(unsigned)tm->tm_mon % 12]; break;
        case '%': t[0] = '%'; t[1] = 0; break;
        default: t[0] = '%'; t[1] = *fmt; t[2] = 0; break;
        }
        for (len = 0; src[len]; len++) {}
        if (n + len + 1 > max) return 0;
        for (size_t i = 0; i < len; i++) s[n++] = src[i];
    }
    if (n + 1 > max) return 0;
    s[n] = 0;
    return n;
}

int usleep(unsigned long long us) {
    ((EFI_STATUS (*)(u64))nova_st->bs->fn[BS_STALL])(us);
    return 0;
}
unsigned sleep(unsigned s) {
    while (s--) usleep(1000000);
    return 0;
}
