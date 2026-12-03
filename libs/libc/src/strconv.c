/* Number conversions (strtol family, strtod, atoi...) and small <stdlib.h> arithmetic (abs, div, rand). */
#include <stdlib.h>
#include <string.h>
#include <ctype.h>
#include <errno.h>
#include <limits.h>
#include <stdint.h>
#include <math.h>
#include "internal.h"

static int digit_val(int c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'z') return c - 'a' + 10;
    if (c >= 'A' && c <= 'Z') return c - 'A' + 10;
    return 99;
}

/* Shared core: parses [space][sign][0x]digits. On no conversion *end = s and 0 is returned. */
unsigned long long __nova_strtoull(const char *s, char **end, int base, int *neg, int *overflow) {
    const char *p = s;
    unsigned long long v = 0;
    int any = 0;
    *neg = 0; *overflow = 0;
    while (isspace((unsigned char)*p)) p++;
    if (*p == '-') { *neg = 1; p++; } else if (*p == '+') p++;
    if ((base == 0 || base == 16) && p[0] == '0' && (p[1] == 'x' || p[1] == 'X') && digit_val((unsigned char)p[2]) < 16) { p += 2; base = 16; }
    else if (base == 0) base = p[0] == '0' ? 8 : 10;
    if (base < 2 || base > 36) { errno = EINVAL; if (end) *end = (char *)s; return 0; }
    for (;; p++) {
        int d = digit_val((unsigned char)*p);
        if (d >= base) break;
        any = 1;
        if (v > (~0ULL - (unsigned)d) / (unsigned)base) *overflow = 1;
        v = v * (unsigned)base + (unsigned)d;
    }
    if (end) *end = (char *)(any ? p : s);
    if (!any) return 0;
    return *overflow ? ~0ULL : v;
}

unsigned long long strtoull(const char *s, char **end, int base) {
    int neg, ov;
    unsigned long long v = __nova_strtoull(s, end, base, &neg, &ov);
    if (ov) { errno = ERANGE; return ~0ULL; }
    return neg ? 0ULL - v : v;
}
long long strtoll(const char *s, char **end, int base) {
    int neg, ov;
    unsigned long long v = __nova_strtoull(s, end, base, &neg, &ov);
    if (neg) {
        if (ov || v > (unsigned long long)LLONG_MAX + 1) { errno = ERANGE; return LLONG_MIN; }
        return (long long)(0ULL - v);
    }
    if (ov || v > (unsigned long long)LLONG_MAX) { errno = ERANGE; return LLONG_MAX; }
    return (long long)v;
}
unsigned long strtoul(const char *s, char **end, int base) {
    int neg, ov;
    unsigned long long v = __nova_strtoull(s, end, base, &neg, &ov);
    if (ov || v > ULONG_MAX) { errno = ERANGE; return ULONG_MAX; }
    return neg ? 0UL - (unsigned long)v : (unsigned long)v;
}
long strtol(const char *s, char **end, int base) {
    int neg, ov;
    unsigned long long v = __nova_strtoull(s, end, base, &neg, &ov);
    if (neg) {
        if (ov || v > (unsigned long long)LONG_MAX + 1) { errno = ERANGE; return LONG_MIN; }
        return (long)(0ULL - v);
    }
    if (ov || v > (unsigned long long)LONG_MAX) { errno = ERANGE; return LONG_MAX; }
    return (long)v;
}
int atoi(const char *s) { return (int)strtol(s, NULL, 10); }
long atol(const char *s) { return strtol(s, NULL, 10); }
long long atoll(const char *s) { return strtoll(s, NULL, 10); }

/* ---- strtod: decimal, inf, nan (no hex floats). Correctly rounded (round half to even): short inputs take an
 * exact fast path, everything else goes through a small big-integer division. ---- */
static int ci_prefix(const char *s, const char *word) {
    int n = 0;
    for (; word[n]; n++) if (tolower((unsigned char)s[n]) != word[n]) return 0;
    return n;
}

#define BW 160                                   /* big integers: little-endian u32 words */
typedef struct { uint32_t w[BW]; int n; } Big;

static void big_mul(Big *a, uint32_t m) {
    uint64_t c = 0;
    for (int i = 0; i < a->n; i++) { uint64_t t = (uint64_t)a->w[i] * m + c; a->w[i] = (uint32_t)t; c = t >> 32; }
    if (c) a->w[a->n++] = (uint32_t)c;
}
static void big_add(Big *a, uint32_t v) {
    uint64_t c = v;
    for (int i = 0; i < a->n && c; i++) { uint64_t t = (uint64_t)a->w[i] + c; a->w[i] = (uint32_t)t; c = t >> 32; }
    if (c) a->w[a->n++] = (uint32_t)c;
}
static int big_bits(const Big *a) {
    if (!a->n) return 0;
    int b = 32; uint32_t t = a->w[a->n - 1];
    while (!(t & 0x80000000u)) { t <<= 1; b--; }
    return (a->n - 1) * 32 + b;
}
static void big_shl(Big *a, int s) {
    int ws = s / 32, bs = s % 32;
    if (!a->n) return;
    int n = a->n + ws + 1;
    for (int i = n - 1; i >= 0; i--) {
        int j = i - ws;
        uint64_t v = j >= 0 && j < a->n ? a->w[j] : 0, lo = j - 1 >= 0 && j - 1 < a->n ? a->w[j - 1] : 0;
        a->w[i] = (uint32_t)((v << bs) | (bs ? lo >> (32 - bs) : 0));
    }
    a->n = n;
    while (a->n && !a->w[a->n - 1]) a->n--;
}
static void big_shr1(Big *a) {
    for (int i = 0; i < a->n; i++) a->w[i] = (a->w[i] >> 1) | (i + 1 < a->n ? a->w[i + 1] << 31 : 0);
    while (a->n && !a->w[a->n - 1]) a->n--;
}
static int big_cmp(const Big *a, const Big *b) {
    if (a->n != b->n) return a->n > b->n ? 1 : -1;
    for (int i = a->n - 1; i >= 0; i--) if (a->w[i] != b->w[i]) return a->w[i] > b->w[i] ? 1 : -1;
    return 0;
}
static void big_sub(Big *a, const Big *b) {                  /* a -= b, a >= b */
    int64_t br = 0;
    for (int i = 0; i < a->n; i++) {
        int64_t t = (int64_t)a->w[i] - (i < b->n ? b->w[i] : 0) - br;
        br = t < 0; a->w[i] = (uint32_t)t;
    }
    while (a->n && !a->w[a->n - 1]) a->n--;
}

/* (q + sticky/2) * 2^e2, q < 2^70, rounded to a double */
static double make_double(unsigned __int128 q, int sticky, int e2) {
    int bl = 0; for (unsigned __int128 t = q; t; t >>= 1) bl++;
    if (!bl) return 0;
    int shift = bl > 53 ? bl - 53 : 0;
    if (e2 + shift < -1074) shift = -1074 - e2;               /* subnormal: fewer mantissa bits */
    if (shift > bl + 1) return 0;
    unsigned __int128 m = shift >= 128 ? 0 : q >> shift, rem = shift >= 128 ? q : q & (((unsigned __int128)1 << shift) - 1);
    if (shift > 0) {
        unsigned __int128 half = (unsigned __int128)1 << (shift - 1);
        if (rem > half || (rem == half && (sticky || (m & 1)))) m++;
        else if (rem == half && !sticky && !(m & 1)) {}
    }
    return ldexp((double)(uint64_t)m, e2 + shift);
}

double strtod(const char *s, char **end) {
    const char *p = s;
    int neg = 0, nd = 0, seen_dot = 0, e10 = 0, sticky = 0, any = 0;
    static char dg[820];
    while (isspace((unsigned char)*p)) p++;
    if (*p == '-') { neg = 1; p++; } else if (*p == '+') p++;
    int k;
    if ((k = ci_prefix(p, "infinity")) || (k = ci_prefix(p, "inf"))) {
        if (end) *end = (char *)(p + k);
        return neg ? -__builtin_inf() : __builtin_inf();
    }
    if ((k = ci_prefix(p, "nan"))) {
        if (p[k] == '(') { const char *q = p + k + 1; while (isalnum((unsigned char)*q) || *q == '_') q++; if (*q == ')') k = (int)(q - p) + 1; }
        if (end) *end = (char *)(p + k);
        return __builtin_nan("");
    }
    for (;; p++) {
        if (*p >= '0' && *p <= '9') {
            any = 1;
            if (nd == 0 && *p == '0') { if (seen_dot) e10--; continue; }          /* leading zeros */
            if (nd < 800) { dg[nd++] = *p; if (seen_dot) e10--; }
            else { if (*p != '0') sticky = 1; if (!seen_dot) e10++; }
        } else if (*p == '.' && !seen_dot) seen_dot = 1;
        else break;
    }
    if (!any) { if (end) *end = (char *)s; return 0; }
    if (*p == 'e' || *p == 'E') {
        const char *q = p + 1; int eneg = 0, ev = 0;
        if (*q == '-') { eneg = 1; q++; } else if (*q == '+') q++;
        if (*q >= '0' && *q <= '9') {
            while (*q >= '0' && *q <= '9') { if (ev < 100000) ev = ev * 10 + (*q - '0'); q++; }
            e10 += eneg ? -ev : ev;
            p = q;
        }
    }
    if (end) *end = (char *)p;
    if (nd == 0) return neg ? -0.0 : 0.0;
    if (sticky) { dg[nd++] = '1'; e10--; }
    while (nd > 1 && dg[nd - 1] == '0') { nd--; e10++; }
    double v;
    static const double p10[] = { 1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16, 1e17, 1e18, 1e19, 1e20, 1e21, 1e22 };
    if (nd + e10 > 310) v = __builtin_inf();                                       /* certainly overflows */
    else if (nd + e10 < -330) v = 0;                                               /* certainly underflows */
    else if (nd <= 15 && e10 >= -22 && e10 <= 22) {                                /* exact fast path */
        uint64_t m = 0; for (int i = 0; i < nd; i++) m = m * 10 + (uint64_t)(dg[i] - '0');
        v = e10 < 0 ? (double)m / p10[-e10] : (double)m * p10[e10];
    } else {
        static Big n, d;
        n.n = 0; for (int i = 0; i < nd; i++) { big_mul(&n, 10); big_add(&n, (uint32_t)(dg[i] - '0')); }
        if (e10 >= 0) {
            for (int i = 0; i < e10; i++) big_mul(&n, 10);
            int bl = big_bits(&n);
            if (bl <= 66) { unsigned __int128 q = 0; for (int i = n.n - 1; i >= 0; i--) q = (q << 32) | n.w[i]; v = make_double(q, 0, 0); }
            else {
                int sh = bl - 66, st = 0; unsigned __int128 q = 0;
                for (int i = bl - 1; i >= sh; i--) q = (q << 1) | ((n.w[i / 32] >> (i % 32)) & 1);
                for (int i = 0; i < sh && !st; i++) if ((n.w[i / 32] >> (i % 32)) & 1) st = 1;
                v = make_double(q, st, sh);
            }
        } else {
            d.n = 1; d.w[0] = 1;
            for (int i = 0; i < -e10; i++) big_mul(&d, 10);
            int s2 = 70 + big_bits(&d) - big_bits(&n); if (s2 < 0) s2 = 0;
            big_shl(&n, s2);
            int qb = big_bits(&n) - big_bits(&d) + 1;                                 /* quotient has at most qb bits */
            Big m = d; big_shl(&m, qb - 1);
            unsigned __int128 q = 0;
            for (int i = qb - 1; i >= 0; i--) {
                q <<= 1;
                if (big_cmp(&n, &m) >= 0) { big_sub(&n, &m); q |= 1; }
                big_shr1(&m);
            }
            v = make_double(q, n.n != 0, -s2);
        }
    }
    return neg ? -v : v;
}
float strtof(const char *s, char **end) { return (float)strtod(s, end); }
long double strtold(const char *s, char **end) { return strtod(s, end); }
double atof(const char *s) { return strtod(s, NULL); }

/* ---- arithmetic ---- */
int abs(int x) { return x < 0 ? -x : x; }
long labs(long x) { return x < 0 ? -x : x; }
long long llabs(long long x) { return x < 0 ? -x : x; }
div_t div(int a, int b) { div_t r = { a / b, a % b }; return r; }
ldiv_t ldiv(long a, long b) { ldiv_t r = { a / b, a % b }; return r; }
lldiv_t lldiv(long long a, long long b) { lldiv_t r = { a / b, a % b }; return r; }

static unsigned long long rand_state = 1;
void srand(unsigned seed) { rand_state = seed; }
int rand(void) {
    rand_state = rand_state * 6364136223846793005ULL + 1442695040888963407ULL;
    return (int)((rand_state >> 33) & 0x7fff);
}
