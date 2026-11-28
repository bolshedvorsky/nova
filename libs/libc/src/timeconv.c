/*
 * Calendar arithmetic and text conversion: gmtime/localtime/mktime/timegm, asctime/ctime, strftime, strptime.
 * Pure code (no hardware access) so the host tests can compare it with the host C library. The time zone is always
 * UTC; TZ is ignored (see README), so localtime == gmtime and mktime == timegm.
 */
#include <errno.h>
#include <limits.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <ctype.h>
#include <time.h>

static char tz_utc[] = "UTC";
char *tzname[2] = { tz_utc, tz_utc };
long timezone = 0;
int daylight = 0;
void tzset(void) {}

/* days since 1970-01-01 of a civil date (proleptic Gregorian), and the inverse: Howard Hinnant's algorithms */
long long __nova_days_from_civil(long long y, unsigned m, unsigned d) {
    y -= m <= 2;
    long long era = (y >= 0 ? y : y - 399) / 400;
    unsigned yoe = (unsigned)(y - era * 400);
    unsigned doy = (153 * (m + (m > 2 ? -3 : 9)) + 2) / 5 + d - 1;
    unsigned doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    return era * 146097 + (long long)doe - 719468;
}
static int is_leap(long long y) { return (y % 4 == 0 && y % 100 != 0) || y % 400 == 0; }

struct tm *gmtime_r(const time_t *tp, struct tm *tm) {
    long long t = *tp, days = t / 86400, rem = t % 86400;
    if (rem < 0) { rem += 86400; days--; }
    long long z = days + 719468, era = (z >= 0 ? z : z - 146096) / 146097;
    unsigned doe = (unsigned)(z - era * 146097);
    unsigned yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    long long y = (long long)yoe + era * 400;
    unsigned doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    unsigned mp = (5 * doy + 2) / 153;
    unsigned d = doy - (153 * mp + 2) / 5 + 1, m = mp < 10 ? mp + 3 : mp - 9;
    if (m <= 2) y++;
    if (y - 1900 > INT_MAX || y - 1900 < INT_MIN) { errno = EOVERFLOW; return NULL; }
    tm->tm_hour = (int)(rem / 3600); tm->tm_min = (int)(rem % 3600 / 60); tm->tm_sec = (int)(rem % 60);
    tm->tm_wday = (int)((days % 7 + 11) % 7);                         /* 1970-01-01 was a Thursday */
    tm->tm_year = (int)(y - 1900); tm->tm_mon = (int)m - 1; tm->tm_mday = (int)d; tm->tm_isdst = 0;
    static const int cum[] = { 0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334 };
    tm->tm_yday = cum[m - 1] + (int)d - 1 + (is_leap(y) && m > 2);
    tm->tm_gmtoff = 0; tm->tm_zone = tz_utc;
    return tm;
}
struct tm *gmtime(const time_t *t) { static struct tm buf; return gmtime_r(t, &buf); }
struct tm *localtime_r(const time_t *t, struct tm *tm) { return gmtime_r(t, tm); }
struct tm *localtime(const time_t *t) { return gmtime(t); }

time_t timegm(struct tm *tm) {
    long long y = tm->tm_year + 1900LL, mon = tm->tm_mon;
    y += mon / 12; mon %= 12; if (mon < 0) { mon += 12; y--; }
    time_t t = __nova_days_from_civil(y, (unsigned)mon + 1, 1) * 86400LL + (tm->tm_mday - 1) * 86400LL + tm->tm_hour * 3600LL
             + tm->tm_min * 60LL + tm->tm_sec;
    struct tm n;
    if (!gmtime_r(&t, &n)) return (time_t)-1;
    *tm = n;                                                          /* normalise the fields */
    return t;
}
time_t mktime(struct tm *tm) { return timegm(tm); }
double difftime(time_t a, time_t b) { return (double)(a - b); }

/* ------------------------------------------------------------------ asctime / ctime */
static const char *const wd_name[] = { "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday" };
static const char *const mon_name[] = { "January", "February", "March", "April", "May", "June", "July", "August", "September",
                                        "October", "November", "December" };

char *asctime_r(const struct tm *tm, char *buf) {                     /* "Thu Jan  1 00:00:00 1970\n" */
    snprintf(buf, 26, "%.3s %.3s%3d %.2d:%.2d:%.2d %d\n", wd_name[(unsigned)tm->tm_wday % 7], mon_name[(unsigned)tm->tm_mon % 12],
             tm->tm_mday, tm->tm_hour, tm->tm_min, tm->tm_sec, 1900 + tm->tm_year);
    return buf;
}
char *asctime(const struct tm *tm) { static char buf[26]; return asctime_r(tm, buf); }
char *ctime_r(const time_t *t, char *buf) { struct tm tm; return gmtime_r(t, &tm) ? asctime_r(&tm, buf) : NULL; }
char *ctime(const time_t *t) { static char buf[26]; return ctime_r(t, buf); }

/* ------------------------------------------------------------------ strftime */
static int p_of(long long y) { return (int)((y + y / 4 - y / 100 + y / 400) % 7); }
static int weeks_in(long long y) { return (p_of(y) == 4 || p_of(y - 1) == 3) ? 53 : 52; }
static int iso_week(const struct tm *tm, int *year) {                 /* ISO 8601 week number; *year = its week-year */
    int wd = (tm->tm_wday + 6) % 7;                                   /* Monday = 0 */
    int week = (tm->tm_yday - wd + 10) / 7;
    long long y = tm->tm_year + 1900LL;
    if (week < 1) { y--; week = weeks_in(y); }
    else if (week == 53 && weeks_in(y) == 52) { week = 1; y++; }
    *year = (int)y;
    return week;
}

/* One conversion into out; flag: 0, '-', '_' or '0'; width < 0 = default. Returns the length or -1 (unknown / too long). */
static int conv(char *out, size_t cap, int c, const struct tm *tm, int flag, int width, int upper) {
    char t[64]; const char *s = t; int len, y;
    int num = 0, numw = 2, pad = '0', is_num = 1;
    switch (c) {
    case 'Y': num = tm->tm_year + 1900; numw = 1; break;
    case 'C': num = (tm->tm_year + 1900) / 100; break;
    case 'y': num = ((tm->tm_year % 100) + 100) % 100; break;
    case 'm': num = tm->tm_mon + 1; break;
    case 'd': num = tm->tm_mday; break;
    case 'e': num = tm->tm_mday; pad = ' '; break;
    case 'H': num = tm->tm_hour; break;
    case 'k': num = tm->tm_hour; pad = ' '; break;
    case 'I': num = tm->tm_hour % 12 ? tm->tm_hour % 12 : 12; break;
    case 'l': num = tm->tm_hour % 12 ? tm->tm_hour % 12 : 12; pad = ' '; break;
    case 'M': num = tm->tm_min; break;
    case 'S': num = tm->tm_sec; break;
    case 'j': num = tm->tm_yday + 1; numw = 3; break;
    case 'u': num = tm->tm_wday ? tm->tm_wday : 7; numw = 1; break;
    case 'w': num = tm->tm_wday; numw = 1; break;
    case 'U': num = (tm->tm_yday + 7 - tm->tm_wday) / 7; break;
    case 'W': num = (tm->tm_yday + 7 - (tm->tm_wday + 6) % 7) / 7; break;
    case 'V': num = iso_week(tm, &y); break;
    case 'G': iso_week(tm, &y); num = y; numw = 1; break;
    case 'g': iso_week(tm, &y); num = ((y % 100) + 100) % 100; break;
    default: is_num = 0;
    }
    if (is_num) {
        if (flag == '-') numw = 1; else if (flag == '_') pad = ' '; else if (flag == '0') pad = '0';
        if (width >= 0) numw = width > 40 ? 40 : width;
        char d[24]; int dl = snprintf(d, sizeof d, "%d", num < 0 ? -num : num), o = 0;
        if (num < 0) t[o++] = '-';
        for (int i = dl + o; i < numw; i++) t[o++] = (char)pad;
        memcpy(t + o, d, (size_t)dl + 1);
        len = o + dl;
    } else {
        switch (c) {
        case 'a': snprintf(t, sizeof t, "%.3s", wd_name[(unsigned)tm->tm_wday % 7]); break;
        case 'A': s = wd_name[(unsigned)tm->tm_wday % 7]; break;
        case 'b': case 'h': snprintf(t, sizeof t, "%.3s", mon_name[(unsigned)tm->tm_mon % 12]); break;
        case 'B': s = mon_name[(unsigned)tm->tm_mon % 12]; break;
        case 'p': s = tm->tm_hour < 12 ? "AM" : "PM"; break;
        case 'P': s = tm->tm_hour < 12 ? "am" : "pm"; break;
        case 'n': s = "\n"; break;
        case 't': s = "\t"; break;
        case '%': s = "%"; break;
        case 'Z': s = tm->tm_zone ? tm->tm_zone : "UTC"; break;
        case 'z': { long off = tm->tm_gmtoff / 60, a = off < 0 ? -off : off; snprintf(t, sizeof t, "%c%02ld%02ld", off < 0 ? '-' : '+', a / 60, a % 60); break; }
        case 's': { struct tm c2 = *tm; snprintf(t, sizeof t, "%lld", (long long)timegm(&c2)); break; }
        default: return -1;
        }
        len = (int)strlen(s);
    }
    if ((size_t)len >= cap) return -1;
    memcpy(out, s, (size_t)len); out[len] = 0;
    if (upper) for (int i = 0; i < len; i++) out[i] = (char)toupper((unsigned char)out[i]);
    return len;
}

size_t strftime(char *s, size_t max, const char *fmt, const struct tm *tm) {
    size_t n = 0;
    if (!max) return 0;
    for (; *fmt; fmt++) {
        char piece[160]; int len;
        if (*fmt != '%') { piece[0] = *fmt; piece[1] = 0; len = 1; }
        else {
            const char *start = fmt++;
            int flag = 0, width = -1, upper = 0;
            for (;; fmt++) {                                          /* flags */
                if (*fmt == '-' || *fmt == '_' || *fmt == '0') flag = *fmt;
                else if (*fmt == '^') upper = 1;
                else if (*fmt == '#') upper = 1;
                else break;
            }
            if (isdigit((unsigned char)*fmt)) { width = 0; while (isdigit((unsigned char)*fmt)) width = width * 10 + (*fmt++ - '0'); }
            if (*fmt == 'E' || *fmt == 'O') fmt++;                    /* alternative formats: same as the plain one in "C" */
            int c = (unsigned char)*fmt;
            const char *sub = NULL;
            switch (c) {                                              /* composite conversions */
            case 'c': sub = "%a %b %e %H:%M:%S %Y"; break;
            case 'D': case 'x': sub = "%m/%d/%y"; break;
            case 'F': sub = "%Y-%m-%d"; break;
            case 'r': sub = "%I:%M:%S %p"; break;
            case 'R': sub = "%H:%M"; break;
            case 'T': case 'X': sub = "%H:%M:%S"; break;
            }
            if (!c) { len = (int)(fmt - start); memcpy(piece, start, (size_t)len); piece[len] = 0; fmt--; }
            else if (sub) {
                len = (int)strftime(piece, sizeof piece, sub, tm);
                if (upper) for (int i = 0; i < len; i++) piece[i] = (char)toupper((unsigned char)piece[i]);
            } else {
                len = conv(piece, sizeof piece, c, tm, flag, width, upper);
                if (len < 0) { len = (int)(fmt - start) + 1; memcpy(piece, start, (size_t)len); piece[len] = 0; }   /* unknown: copy as is */
            }
        }
        if (n + (size_t)len + 1 > max) return 0;
        memcpy(s + n, piece, (size_t)len);
        n += (size_t)len;
    }
    s[n] = 0;
    return n;
}

/* ------------------------------------------------------------------ strptime */
static int num_in(const char **sp, int lo, int hi, int maxdigits, int *out) {
    const char *s = *sp; int v = 0, n = 0;
    while (isspace((unsigned char)*s)) s++;
    while (n < maxdigits && isdigit((unsigned char)*s)) { v = v * 10 + (*s++ - '0'); n++; }
    if (!n || v < lo || v > hi) return 0;
    *out = v; *sp = s;
    return 1;
}
static int name_in(const char **sp, const char *const *names, int count, int *out) {
    const char *s = *sp;
    for (int pass = 0; pass < 2; pass++)                              /* full names first, then 3-letter abbreviations */
        for (int i = 0; i < count; i++) {
            size_t l = pass ? 3 : strlen(names[i]);
            if (!strncasecmp(s, names[i], l)) { *out = i; *sp = s + l; return 1; }
        }
    return 0;
}
char *strptime(const char *s, const char *fmt, struct tm *tm) {
    int v;
    for (; *fmt; fmt++) {
        if (isspace((unsigned char)*fmt)) { while (isspace((unsigned char)*s)) s++; continue; }
        if (*fmt != '%') { if (*s++ != *fmt) return NULL; continue; }
        fmt++;
        if (*fmt == 'E' || *fmt == 'O') fmt++;
        switch (*fmt) {
        case '%': if (*s++ != '%') return NULL; break;
        case 'n': case 't': while (isspace((unsigned char)*s)) s++; break;
        case 'Y': if (!num_in(&s, 0, 9999, 4, &v)) return NULL; tm->tm_year = v - 1900; break;
        case 'y': if (!num_in(&s, 0, 99, 2, &v)) return NULL; tm->tm_year = v < 69 ? v + 100 : v; break;
        case 'm': if (!num_in(&s, 1, 12, 2, &v)) return NULL; tm->tm_mon = v - 1; break;
        case 'd': case 'e': if (!num_in(&s, 1, 31, 2, &v)) return NULL; tm->tm_mday = v; break;
        case 'H': case 'k': if (!num_in(&s, 0, 23, 2, &v)) return NULL; tm->tm_hour = v; break;
        case 'I': case 'l': if (!num_in(&s, 1, 12, 2, &v)) return NULL; tm->tm_hour = v % 12; break;
        case 'M': if (!num_in(&s, 0, 59, 2, &v)) return NULL; tm->tm_min = v; break;
        case 'S': if (!num_in(&s, 0, 61, 2, &v)) return NULL; tm->tm_sec = v; break;
        case 'j': if (!num_in(&s, 1, 366, 3, &v)) return NULL; tm->tm_yday = v - 1; break;
        case 'p': case 'P':
            if (!strncasecmp(s, "PM", 2)) { if (tm->tm_hour < 12) tm->tm_hour += 12; }
            else if (!strncasecmp(s, "AM", 2)) { if (tm->tm_hour == 12) tm->tm_hour = 0; }
            else return NULL;
            s += 2; break;
        case 'b': case 'B': case 'h': if (!name_in(&s, mon_name, 12, &v)) return NULL; tm->tm_mon = v; break;
        case 'a': case 'A': if (!name_in(&s, wd_name, 7, &v)) return NULL; tm->tm_wday = v; break;
        case 'T': s = strptime(s, "%H:%M:%S", tm); if (!s) return NULL; break;
        case 'R': s = strptime(s, "%H:%M", tm); if (!s) return NULL; break;
        case 'D': s = strptime(s, "%m/%d/%y", tm); if (!s) return NULL; break;
        case 'F': s = strptime(s, "%Y-%m-%d", tm); if (!s) return NULL; break;
        default: return NULL;
        }
    }
    return (char *)s;
}
