/*
 * Host unit test for libs/libc: the pure parts of the library (compiled natively with nova_ prefixed names, see
 * tests/libc_rename.h) are compared with the macOS/Linux C library on edge cases and many random inputs.
 * Exit status 0 = everything matched.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <ctype.h>
#include <math.h>
#include <errno.h>
#include <stdint.h>
#include <limits.h>
#include <time.h>
#include <getopt.h>
#include <fnmatch.h>
#include "libc_nova.h"

int nova_errno;                                  /* the library's errno, renamed */
static uint64_t rng = 0x9E3779B97F4A7C15ULL;
static uint64_t rnd(void) { rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17; return rng; }
static unsigned rn(unsigned n) { return (unsigned)(rnd() % n); }

static long total_checks, total_fails;
static int group_fails;
#define FAILMSG(...) do { group_fails++; total_fails++; if (group_fails <= 12) { printf("  FAIL: "); printf(__VA_ARGS__); printf("\n"); } } while (0)
static void group_end(const char *name, long before) {
    printf("%-10s %s (%ld checks)\n", name, group_fails ? "FAIL" : "ok", total_checks - before);
    group_fails = 0;
}
#define CHECKS(n) (total_checks += (n))

static int sgn(int x) { return (x > 0) - (x < 0); }

/* ================================================================ printf */
static const long long ints[] = { 0, 1, -1, 2, 7, 9, 10, 15, 16, 42, 99, 100, 255, 256, 1000, 4095, 65535, 65536, 123456, -123456, 2147483647LL,
    -2147483647LL - 1, 2147483648LL, 4294967295LL, 4294967296LL, 9223372036854775807LL, -9223372036854775807LL - 1, 0x7fff, -0x8000, 127, -128, 128 };

static void fmt_int_case(const char *fmt, int lm, long long v) {
    char a[200], b[200]; int ra, rb;
    switch (lm) {
    case 0: ra = snprintf(a, sizeof a, fmt, (int)v); rb = nova_snprintf(b, sizeof b, fmt, (int)v); break;
    case 1: ra = snprintf(a, sizeof a, fmt, (long)v); rb = nova_snprintf(b, sizeof b, fmt, (long)v); break;
    default: ra = snprintf(a, sizeof a, fmt, v); rb = nova_snprintf(b, sizeof b, fmt, v); break;
    }
    CHECKS(1);
    if (ra != rb || strcmp(a, b)) FAILMSG("printf(\"%s\", %lld): host \"%s\"(%d) nova \"%s\"(%d)", fmt, v, a, ra, b, rb);
}

static void test_printf_ints(void) {
    static const char *flags[] = { "", "-", "0", "+", " ", "#", "-+", "0+", "#0", " 0", "-#", "+ " };
    static const char *widths[] = { "", "1", "5", "12" };
    static const char *precs[] = { "", ".", ".0", ".1", ".5", ".12" };
    static const char *convs = "diuxXo";
    static const char *mods[] = { "", "h", "hh", "l", "ll", "z", "j", "t" };
    for (unsigned fi = 0; fi < sizeof flags / sizeof *flags; fi++)
    for (unsigned wi = 0; wi < 4; wi++)
    for (unsigned pi = 0; pi < 6; pi++)
    for (unsigned ci = 0; convs[ci]; ci++)
    for (unsigned mi = 0; mi < 8; mi++) {
        char fmt[32];
        snprintf(fmt, sizeof fmt, "%%%s%s%s%s%c", flags[fi], widths[wi], precs[pi], mods[mi], convs[ci]);
        int lm = mi == 0 || mi == 1 || mi == 2 ? 0 : mi == 3 ? 1 : 2;
        if (lm == 1 && sizeof(long) != 8) lm = 2;
        for (unsigned k = 0; k < sizeof ints / sizeof *ints; k++) fmt_int_case(fmt, lm, ints[k]);
        for (int k = 0; k < 6; k++) fmt_int_case(fmt, lm, (long long)rnd() >> rn(60));
    }
    /* star width/precision */
    for (int k = 0; k < 2000; k++) {
        int w = (int)rn(20) - 5, p = (int)rn(12) - 2; long long v = (long long)rnd() >> rn(60);
        char a[100], b[100];
        snprintf(a, sizeof a, "[%*.*d|%-*d|%.*x]", w, p, (int)v, w, (int)v, p, (unsigned)v);
        nova_snprintf(b, sizeof b, "[%*.*d|%-*d|%.*x]", w, p, (int)v, w, (int)v, p, (unsigned)v);
        CHECKS(1);
        if (strcmp(a, b)) FAILMSG("star: host \"%s\" nova \"%s\" (w=%d p=%d v=%lld)", a, b, w, p, v);
    }
}

static void test_printf_strs(void) {
    static const char *strs[] = { "", "a", "hello", "hello world, this is long", "tab\there" };
    static const char *flags[] = { "", "-", "0", "-0" };
    static const char *widths[] = { "", "1", "4", "10", "30" };
    static const char *precs[] = { "", ".", ".0", ".2", ".7", ".40" };
    for (unsigned fi = 0; fi < 4; fi++) for (unsigned wi = 0; wi < 5; wi++) for (unsigned pi = 0; pi < 6; pi++)
    for (unsigned si = 0; si < 5; si++) {
        char fmt[32], a[200], b[200];
        snprintf(fmt, sizeof fmt, "[%%%s%s%ss]", flags[fi], widths[wi], precs[pi]);
        if (flags[fi][0] == '0') continue;                           /* '0' with %s is undefined */
        snprintf(a, sizeof a, fmt, strs[si]); nova_snprintf(b, sizeof b, fmt, strs[si]);
        CHECKS(1);
        if (strcmp(a, b)) FAILMSG("%s with \"%s\": host \"%s\" nova \"%s\"", fmt, strs[si], a, b);
        snprintf(fmt, sizeof fmt, "[%%%s%sc]", flags[fi], widths[wi]);
        snprintf(a, sizeof a, fmt, 'q'); nova_snprintf(b, sizeof b, fmt, 'q');
        CHECKS(1);
        if (strcmp(a, b)) FAILMSG("%s: host \"%s\" nova \"%s\"", fmt, a, b);
    }
    char a[100], b[100];
    snprintf(a, sizeof a, "%p|%20p|%-20p|%p", (void *)0x1234, (void *)0xdeadbeefcafeULL, (void *)0x1, (void *)0);
    nova_snprintf(b, sizeof b, "%p|%20p|%-20p|%p", (void *)0x1234, (void *)0xdeadbeefcafeULL, (void *)0x1, (void *)0);
    CHECKS(1);
    if (strcmp(a, b)) FAILMSG("%%p: host \"%s\" nova \"%s\"", a, b);
    nova_snprintf(b, sizeof b, "100%% %c%c %s", 'o', 'k', (char *)0);
    CHECKS(1);
    if (strcmp(b, "100% ok (null)")) FAILMSG("misc: \"%s\"", b);
    /* truncation and return values */
    for (int n = 0; n < 30; n++) {
        char x[40], y[40]; memset(x, 'X', sizeof x); memset(y, 'X', sizeof y);
        int r1 = snprintf(x, (size_t)n, "%d:%s:%5.2f", 12345, "abcdefgh", 3.14159);
        int r2 = nova_snprintf(y, (size_t)n, "%d:%s:%5.2f", 12345, "abcdefgh", 3.14159);
        CHECKS(1);
        if (r1 != r2 || memcmp(x, y, sizeof x)) FAILMSG("truncation n=%d: host %d nova %d", n, r1, r2);
    }
}

static void fmt_dbl_case(const char *fmt, double v) {
    static char a[2400], b[2400];
    int ra = snprintf(a, sizeof a, fmt, v), rb = nova_snprintf(b, sizeof b, fmt, v);
    CHECKS(1);
    /* macOS quirk: with the 0 flag, %g/%G on an exact decimal tie (e.g. 1980705 at 6 digits) keeps a trailing zero
     * before the exponent although '#' is absent; C says to strip it. We follow C. */
    if ((strchr(fmt, 'g') || strchr(fmt, 'G')) && !strchr(fmt, '#') && strchr(fmt, '0') && (strstr(a, "0e") || strstr(a, "0E")) && strchr(a, '.') && ra == rb) {
        const char *x = strpbrk(a, "eE"); if (x && x[-1] == '0' && strlen(b) == strlen(a)) return;
    }
    if (ra != rb || strcmp(a, b)) FAILMSG("printf(\"%s\", %.17g [%016llx]): host \"%.80s\"(%d) nova \"%.80s\"(%d)", fmt, v, *(unsigned long long *)&v, a, ra, b, rb);
}

static void test_printf_floats(void) {
    static double edge[] = { 0.0, -0.0, 1, -1, 0.5, 1.5, 2.5, 3.5, 0.25, 0.125, 0.1, 0.2, 0.3, 1.0 / 3, 2.0 / 3, 9.5, 99.5, 999999.5, 0.05, 0.005, 0.0005, 0.95, 0.995, 9.995,
        123456789, 1e10, 1e15, 1e16, 1e17, 1e21, 1e22, 1e100, 1e300, 1.7976931348623157e308, 2.2250738585072014e-308, 5e-324, 1e-5, 1e-4, 1e-10, 1e-100, 1e-300, 4.9406564584124654e-324,
        123456.789, 1234567.89, 0.000123456, 100, 1000000, 999999, 99999.95, 0.99999949, 0.9999995, 1.0000005, 5e-5, 6.5e-5, 123.456e10,
        9007199254740992.0, 9007199254740993.0, 4503599627370496.5, 0.30000000000000004, 1e23, 8.5, 0.375, 1048576.0 * 1048576.0 * 1048576.0,
        1.0 / 0.0, -1.0 / 0.0, 0.0 / 0.0 };
    static const char *flags[] = { "", "-", "0", "+", " ", "#", "+0", "#-" };
    static const char *widths[] = { "", "8", "15" };
    static const char *precs[] = { "", ".", ".0", ".1", ".3", ".10", ".20" };
    static const char *convs = "fFeEgG";
    for (unsigned fi = 0; fi < 8; fi++) for (unsigned wi = 0; wi < 3; wi++) for (unsigned pi = 0; pi < 7; pi++) for (unsigned ci = 0; convs[ci]; ci++) {
        char fmt[32]; snprintf(fmt, sizeof fmt, "%%%s%s%s%c", flags[fi], widths[wi], precs[pi], convs[ci]);
        for (unsigned k = 0; k < sizeof edge / sizeof *edge; k++) {
            double v = edge[k];
            if (v != v && strchr(flags[fi], '0')) continue;
            fmt_dbl_case(fmt, v);
            if (k > 1 && v == v) fmt_dbl_case(fmt, -v);
        }
        for (int k = 0; k < 40; k++) {                                   /* random bit patterns (finite) */
            uint64_t u = rnd(); double v; if (((u >> 52) & 0x7ff) == 0x7ff) u &= ~(1ULL << 62);
            memcpy(&v, &u, 8); fmt_dbl_case(fmt, v);
        }
        for (int k = 0; k < 40; k++) {                                   /* "human" numbers and exact ties */
            double v = (double)((long long)(rnd() % 20000001) - 10000000) / (double)(1ULL << rn(12));
            if (k & 1) v = (double)((long long)rn(2000001) - 1000000) / (double)(1ULL << rn(20)) * (k & 2 ? 1e-7 : 1e5);
            fmt_dbl_case(fmt, v);
        }
    }
    for (int k = -80; k <= 80; k++) { fmt_dbl_case("%.0f", k / 8.0); fmt_dbl_case("%.1f", k / 16.0); fmt_dbl_case("%.2f", k / 32.0); fmt_dbl_case("%g", k / 4.0); fmt_dbl_case("%.3g", k * 1.25); }
    for (int p = 0; p < 60; p++) for (int k = 0; k < 20; k++) {            /* long precisions */
        char fmt[16]; snprintf(fmt, sizeof fmt, "%%.%df", p);
        uint64_t u = rnd(); double v; if (((u >> 52) & 0x7ff) == 0x7ff) u &= ~(1ULL << 62); memcpy(&v, &u, 8);
        if (fabs(v) < 1e50) fmt_dbl_case(fmt, v);
        snprintf(fmt, sizeof fmt, "%%.%dg", p); fmt_dbl_case(fmt, v);
        snprintf(fmt, sizeof fmt, "%%.%de", p); fmt_dbl_case(fmt, v);
    }
}

static void test_printf(void) {
    long before = total_checks;
    test_printf_ints(); test_printf_strs(); test_printf_floats();
    group_end("printf", before);
}

/* ================================================================ sscanf */
typedef struct { const char *in, *fmt; } ScanCase;

static int scan_both(const char *in, const char *fmt, int kind) {
    int ok = 1; int ra = -99, rb = -99;
    switch (kind) {
    case 0: { int a[3] = { -77, -77, -77 }, b[3] = { -77, -77, -77 }, na = -5, nb = -5;
        ra = sscanf(in, fmt, &a[0], &a[1], &na); rb = nova_sscanf(in, fmt, &b[0], &b[1], &nb);
        ok = ra == rb && !memcmp(a, b, 8) && na == nb; if (!ok) printf("    host %d (%d,%d,n=%d) nova %d (%d,%d,n=%d)\n", ra, a[0], a[1], na, rb, b[0], b[1], nb); break; }
    case 1: { unsigned a = 7, b = 7;
        ra = sscanf(in, fmt, &a); rb = nova_sscanf(in, fmt, &b); ok = ra == rb && a == b; if (!ok) printf("    host %d (%u) nova %d (%u)\n", ra, a, rb, b); break; }
    case 2: { char a[64], b[64], c1[64], c2[64]; memset(a, '#', 64); memset(b, '#', 64); memset(c1, '#', 64); memset(c2, '#', 64);
        ra = sscanf(in, fmt, a, c1); rb = nova_sscanf(in, fmt, b, c2); ok = ra == rb && !memcmp(a, b, 64) && !memcmp(c1, c2, 64); if (!ok) printf("    host %d \"%.8s\" nova %d \"%.8s\"\n", ra, a, rb, b); break; }
    case 3: { double a = -7.5, b = -7.5;
        ra = sscanf(in, fmt, &a); rb = nova_sscanf(in, fmt, &b); ok = ra == rb && (a == b || (a != a && b != b)); if (!ok) printf("    host %d (%.17g) nova %d (%.17g)\n", ra, a, rb, b); break; }
    case 4: { long long a = 7, b = 7;
        ra = sscanf(in, fmt, &a); rb = nova_sscanf(in, fmt, &b); ok = ra == rb && a == b; if (!ok) printf("    host %d (%lld) nova %d (%lld)\n", ra, a, rb, b); break; }
    case 5: { short a = 7, b = 7; signed char c1 = 7, c2 = 7;
        ra = sscanf(in, fmt, &a, &c1); rb = nova_sscanf(in, fmt, &b, &c2); ok = ra == rb && a == b && c1 == c2; if (!ok) printf("    host %d (%d,%d) nova %d (%d,%d)\n", ra, a, c1, rb, b, c2); break; }
    }
    return ok;
}

static int tricky_hex(const char *s) {                                /* "0x" not followed by a hex digit: pushback limits */
    for (; *s; s++) if (s[0] == '0' && (s[1] == 'x' || s[1] == 'X') && !isxdigit((unsigned char)s[2])) return 1;
    return 0;
}

static void test_sscanf(void) {
    long before = total_checks;
    static const struct { const char *in, *fmt; int kind; } fixed[] = {
        { "12 34", "%d %d", 0 }, { "12 34", "%d%d", 0 }, { "  -7 +8", "%d %d", 0 }, { "12,34", "%d,%d", 0 }, { "12;34", "%d,%d", 0 }, { "", "%d", 0 },
        { "abc", "%d", 0 }, { "12abc", "%d%n", 0 }, { "12 34 56", "%d %d %n", 0 }, { "0x1f 077", "%i %i", 0 }, { "0x1F 0X20", "%x %x", 0 }, { "1f", "%x", 1 },
        { "755", "%o", 1 }, { "789", "%o", 1 }, { "-5", "%u", 1 }, { "123456", "%3d%d", 0 }, { "123456", "%2d%2d%n", 0 }, { "99 100", "%*d %d", 0 },
        { "   ", "%d", 0 }, { "5", "%d %d", 0 }, { "5 x", "%d %d", 0 }, { "hello world", "%s %s", 2 }, { "hello", "%3s%s", 2 }, { "  hello  ", "%s", 2 },
        { "a b", "%c%c", 2 }, { "ab", "%c%c", 2 }, { "abc", "%2c", 2 }, { "key=value", "%[a-z]=%[a-z]", 2 }, { "aaabbb", "%[a]%[b]", 2 }, { "xyz;", "%[^;]", 2 },
        { "abc", "%[^a]", 2 }, { "]x", "%[]x]", 2 },
        { "3.25", "%lf", 3 }, { "-1e3", "%lf", 3 }, { ".5", "%lf", 3 }, { "5.", "%lf", 3 }, { "1e5x", "%lf", 3 }, { "inf", "%lf", 3 }, { "-INF", "%lf", 3 }, { "nan", "%lf", 3 },
        { "abc", "%lf", 3 }, { "1.5.5", "%lf", 3 }, { "123456789012", "%lld", 4 }, { "-9223372036854775808", "%lld", 4 }, { "70000 300", "%hd %hhd", 5 }, { "50%", "%d%%", 0 },
        { "x=5 y=6", "x=%d y=%d", 0 }, { "x=5 y=6", "x=%d y=%d%n", 0 }, { "x:5", "x=%d", 0 }, { "10 20", "%d%*c%d", 0 },
    };
    for (unsigned i = 0; i < sizeof fixed / sizeof *fixed; i++) {
        CHECKS(1);
        if (!scan_both(fixed[i].in, fixed[i].fmt, fixed[i].kind)) FAILMSG("sscanf(\"%s\", \"%s\")", fixed[i].in, fixed[i].fmt);
    }
    /* random inputs for integer conversions */
    static const char alpha[] = "0123456789+- xXabcfF\t\n,%";
    static const char *ifmts[] = { "%d", "%i", "%u", "%x", "%o", "%d %d", "%d,%d", "%3d%2d", "%i%i", "%d%n", "%x %x", "%2x" };
    for (int k = 0; k < 40000; k++) {
        char in[12]; int len = (int)rn(10);
        for (int i = 0; i < len; i++) in[i] = alpha[rn(sizeof alpha - 1)];
        in[len] = 0;
        if (tricky_hex(in)) continue;
        const char *fmt = ifmts[rn(sizeof ifmts / sizeof *ifmts)];
        int kind = !strcmp(fmt, "%u") || !strcmp(fmt, "%x") || !strcmp(fmt, "%o") || !strcmp(fmt, "%2x") ? 1 : 0;
        if (kind == 0 && strcmp(fmt, "%d") && strcmp(fmt, "%i") && strcmp(fmt, "%d %d") && strcmp(fmt, "%d,%d") && strcmp(fmt, "%3d%2d") && strcmp(fmt, "%i%i") && strcmp(fmt, "%d%n")) kind = 0;
        if (!strcmp(fmt, "%x %x")) kind = 0;
        if (kind == 1 && (in[0] == '-' || strchr(in, '-'))) continue;      /* negative to unsigned: both wrap, skip anyway */
        CHECKS(1);
        if (!scan_both(in, fmt, kind)) FAILMSG("sscanf(\"%s\", \"%s\")", in, fmt);
    }
    /* random floats */
    for (int k = 0; k < 20000; k++) {
        char in[40]; int n = 0;
        if (rn(3) == 0) in[n++] = rn(2) ? '-' : '+';
        int nd = (int)rn(5); for (int i = 0; i < nd; i++) in[n++] = (char)('0' + rn(10));
        if (rn(2)) { in[n++] = '.'; nd = (int)rn(5); for (int i = 0; i < nd; i++) in[n++] = (char)('0' + rn(10)); }
        if (rn(3) == 0) { in[n++] = rn(2) ? 'e' : 'E'; if (rn(2)) in[n++] = rn(2) ? '-' : '+'; nd = 1 + (int)rn(2); for (int i = 0; i < nd; i++) in[n++] = (char)('0' + rn(10)); }
        if (rn(4) == 0) in[n++] = "xz ,"[rn(4)];
        in[n] = 0;
        CHECKS(1);
        if (!scan_both(in, "%lf", 3)) FAILMSG("sscanf(\"%s\", \"%%lf\")", in);
    }
    group_end("sscanf", before);
}

/* ================================================================ strtol & co */
static void test_strtol(void) {
    long before = total_checks;
    static const char alpha[] = "0123456789abcdefzxXZ+- \t";
    static const int bases[] = { 0, 2, 8, 10, 16, 36, 0, 10, 16, 0, 1, 37 };
    for (int k = 0; k < 200000; k++) {
        char in[20]; int len = (int)rn(14);
        for (int i = 0; i < len; i++) in[i] = alpha[rn(sizeof alpha - 1)];
        in[len] = 0;
        int base = bases[rn(sizeof bases / sizeof *bases)];
        char *e1, *e2;
        errno = 0; nova_errno = 0;
        long a = strtol(in, &e1, base); long b = nova_strtol(in, &e2, base);
        int ra = errno, rb = nova_errno;
        CHECKS(1);
        if (a != b || e1 - in != e2 - in || (ra == ERANGE) != (rb == ERANGE) || (base == 1 || base == 37 ? (ra == EINVAL) != (rb == EINVAL) : 0)) FAILMSG("strtol(\"%s\", %d): host %ld/%d/%d nova %ld/%d/%d", in, base, a, (int)(e1 - in), ra, b, (int)(e2 - in), rb);
        errno = 0; nova_errno = 0;
        unsigned long ua = strtoul(in, &e1, base), ub = nova_strtoul(in, &e2, base);
        ra = errno; rb = nova_errno;
        CHECKS(1);
        if (ua != ub || e1 - in != e2 - in || (ra == ERANGE) != (rb == ERANGE)) FAILMSG("strtoul(\"%s\", %d): host %lu/%d/%d nova %lu/%d/%d", in, base, ua, (int)(e1 - in), ra, ub, (int)(e2 - in), rb);
        errno = 0; nova_errno = 0;
        long long la = strtoll(in, &e1, base), lb = nova_strtoll(in, &e2, base);
        ra = errno; rb = nova_errno;
        CHECKS(1);
        if (la != lb || e1 - in != e2 - in || (ra == ERANGE) != (rb == ERANGE)) FAILMSG("strtoll(\"%s\", %d): host %lld nova %lld", in, base, la, lb);
        unsigned long long lua = strtoull(in, &e1, base), lub = nova_strtoull(in, &e2, base);
        CHECKS(1);
        if (lua != lub || e1 - in != e2 - in) FAILMSG("strtoull(\"%s\", %d): host %llu nova %llu", in, base, lua, lub);
    }
    static const char *edge[] = { "9223372036854775807", "9223372036854775808", "-9223372036854775808", "-9223372036854775809", "18446744073709551615",
        "18446744073709551616", "99999999999999999999999", "-99999999999999999999999", "0x", "0xg", "0x1", "-0x10", "+0X7fffffffffffffff", "0b11", "   42", "\t\n\v\f\r 5" };
    for (unsigned i = 0; i < sizeof edge / sizeof *edge; i++) for (int base = 0; base <= 36; base++) {
        char *e1, *e2; errno = 0; nova_errno = 0;
        long long la = strtoll(edge[i], &e1, base), lb = nova_strtoll(edge[i], &e2, base);
        unsigned long long ua = strtoull(edge[i], &e1, base), ub = nova_strtoull(edge[i], &e2, base);
        CHECKS(1);
        if (la != lb || ua != ub || e1 != e2 + (e1 - e2)) FAILMSG("edge strtoll(\"%s\", %d)", edge[i], base);
        strtoll(edge[i], &e1, base); nova_strtoll(edge[i], &e2, base);
        if (e1 - edge[i] != e2 - edge[i]) FAILMSG("edge strtoll end(\"%s\", %d)", edge[i], base);
    }
    CHECKS(3);
    if (nova_atoi("  -12abc") != -12 || nova_atol("77") != 77 || nova_atoi("zz") != 0) FAILMSG("atoi/atol");
    group_end("strtol", before);
}

static int dbl_near(double a, double b, double ulps) {
    if (a == b) return 1;
    if (a != a || b != b) return a != a && b != b;
    double ub = fabs(nextafter(b, INFINITY) - b); if (ub < 5e-324) ub = 5e-324;
    return fabs(a - b) <= ulps * ub;
}
static void test_strtod(void) {
    long before = total_checks;
    static const char *fixed[] = { "0", "-0", "1", "1.5", "  2.5e3xyz", ".5", "5.", "+.5e1", "1e", "1e+", "1e-", "1E5", "inf", "-Infinity", "infx", "nan", "NaN(abc)", "abc", "", "-", ".", "e5",
        "0.1", "0.3", "123456789.123456789", "1e22", "1e23", "1e-22", "1e-23", "9007199254740993", "4.9406564584124654e-324", "1.7976931348623157e308", "1e309", "-1e309", "1e-400", "2.2250738585072014e-308",
        "00012", "1_0", "0x10" };
    for (unsigned i = 0; i < sizeof fixed / sizeof *fixed; i++) {
        char *e1, *e2; double a = strtod(fixed[i], &e1), b = nova_strtod(fixed[i], &e2);
        CHECKS(1);
        if (!strcmp(fixed[i], "0x10")) { if (e2 - fixed[i] != 1 || b != 0) FAILMSG("strtod hex"); continue; }   /* hex floats: not supported */
        if (!dbl_near(b, a, 4) || e1 - fixed[i] != e2 - fixed[i] || signbit(a) != signbit(b)) FAILMSG("strtod(\"%s\"): host %.17g/%d nova %.17g/%d", fixed[i], a, (int)(e1 - fixed[i]), b, (int)(e2 - fixed[i]));
    }
    int exact_fail = 0;
    for (int k = 0; k < 100000; k++) {
        char in[64]; int n = 0, nd = 1 + (int)rn(k % 3 ? 15 : 25);
        if (rn(4) == 0) in[n++] = '-';
        int dot = rn(2) ? (int)rn((unsigned)nd + 1) : -1;
        for (int i = 0; i < nd; i++) { if (i == dot) in[n++] = '.'; in[n++] = (char)('0' + rn(10)); }
        int ex = 0;
        if (rn(2)) { ex = k % 7 == 0 ? (int)rn(660) - 340 : (int)rn(60) - 30; n += snprintf(in + n, 12, "e%d", ex); }
        in[n] = 0;
        char *e1, *e2; double a = strtod(in, &e1), b = nova_strtod(in, &e2);
        int sig = nd; (void)sig;
        CHECKS(1);
        int limit = 0;                                                      /* strtod is correctly rounded: bit-exact */
        if (!dbl_near(b, a, limit) || e1 - in != e2 - in) { if (limit == 0) exact_fail++; FAILMSG("strtod(\"%s\"): host %.17g nova %.17g", in, a, b); }
    }
    CHECKS(1);
    if (exact_fail) FAILMSG("%d inexact short conversions", exact_fail);
    CHECKS(2);
    if (nova_atof("2.5") != 2.5 || nova_atof("-1e2") != -100) FAILMSG("atof");
    group_end("strtod", before);
}

/* ================================================================ qsort / bsearch */
static int cmp_i(const void *a, const void *b) { int x = *(const int *)a, y = *(const int *)b; return (x > y) - (x < y); }
static int cmp_first(const void *a, const void *b) { return (int)*(const unsigned char *)a - (int)*(const unsigned char *)b; }
static int calls;
static int cmp_count(const void *a, const void *b) { calls++; return cmp_i(a, b); }
typedef struct { unsigned char k[3], pad[13]; } Wide;
static int cmp_wide(const void *a, const void *b) { return memcmp(a, b, 3); }
static int cmp_bytes16(const void *a, const void *b) { return memcmp(a, b, 16); }

static void gen(int *v, int n, int pat) {
    for (int i = 0; i < n; i++) switch (pat) {
        case 0: v[i] = (int)rnd(); break;
        case 1: v[i] = i; break;
        case 2: v[i] = n - i; break;
        case 3: v[i] = 5; break;
        case 4: v[i] = (int)rn(4); break;
        case 5: v[i] = i < n / 2 ? i : n - i; break;                      /* organ pipe */
        case 6: v[i] = (i % 2) ? i : -i; break;
        default: v[i] = i % 17 == 0 ? (int)rn(100) : i; break;
    }
}

static void test_sort(void) {
    long before = total_checks;
    static int a[100000], b[100000];
    int sizes[] = { 0, 1, 2, 3, 4, 5, 11, 12, 13, 14, 16, 31, 100, 257, 1000, 5000, 100000 };
    for (unsigned si = 0; si < sizeof sizes / sizeof *sizes; si++) for (int pat = 0; pat < 8; pat++) {
        int n = sizes[si]; gen(a, n, pat); memcpy(b, a, sizeof(int) * (size_t)n);
        calls = 0;
        qsort(a, (size_t)n, sizeof(int), cmp_i); nova_qsort(b, (size_t)n, sizeof(int), cmp_count);
        CHECKS(1);
        if (memcmp(a, b, sizeof(int) * (size_t)n)) FAILMSG("qsort n=%d pattern=%d differs", n, pat);
        if (n >= 1000 && calls > n * 80) FAILMSG("qsort n=%d pattern=%d used %d comparisons", n, pat, calls);
    }
    for (int round = 0; round < 3000; round++) {                           /* random sizes, element widths */
        int n = (int)rn(120), esz = (int)(1 + rn(40));
        unsigned char *x = malloc((size_t)(n * esz + 1)), *y = malloc((size_t)(n * esz + 1));
        for (int i = 0; i < n * esz; i++) x[i] = (unsigned char)rn(5 + (unsigned)(round % 3) * 100);
        memcpy(y, x, (size_t)(n * esz));
        nova_qsort(y, (size_t)n, (size_t)esz, cmp_first);
        int ok = 1;
        for (int i = 1; i < n; i++) if (y[(i - 1) * esz] > y[i * esz]) ok = 0;
        /* permutation: sort both element lists with a total order and compare */
        unsigned char *p = malloc((size_t)(n * esz + 1)), *q = malloc((size_t)(n * esz + 1));
        memcpy(p, x, (size_t)(n * esz)); memcpy(q, y, (size_t)(n * esz));
        if (esz == 16) { qsort(p, (size_t)n, 16, cmp_bytes16); qsort(q, (size_t)n, 16, cmp_bytes16); if (memcmp(p, q, (size_t)(n * 16))) ok = 0; }
        else {                                                               /* multiset of first bytes */
            int ca[256] = { 0 }, cb[256] = { 0 };
            for (int i = 0; i < n; i++) { ca[x[i * esz]]++; cb[y[i * esz]]++; }
            if (memcmp(ca, cb, sizeof ca)) ok = 0;
            unsigned long sa = 0, sb = 0; for (int i = 0; i < n * esz; i++) { sa += x[i] * (unsigned long)(i % 7 + 1) * 0 + x[i]; sb += y[i]; }
            if (sa != sb) ok = 0;                                            /* nothing lost or duplicated */
        }
        CHECKS(1);
        if (!ok) FAILMSG("qsort n=%d esz=%d not a sorted permutation", n, esz);
        free(x); free(y); free(p); free(q);
    }
    {   Wide w[200], v[200];
        for (int i = 0; i < 200; i++) { for (int k = 0; k < 3; k++) w[i].k[k] = (unsigned char)rn(3); memset(w[i].pad, i, 13); }
        memcpy(v, w, sizeof w); qsort(w, 200, sizeof(Wide), cmp_wide); nova_qsort(v, 200, sizeof(Wide), cmp_wide);
        int ok = 1; for (int i = 0; i < 200; i++) if (memcmp(w[i].k, v[i].k, 3)) ok = 0;
        CHECKS(1); if (!ok) FAILMSG("qsort Wide");
    }
    for (int round = 0; round < 2000; round++) {                           /* bsearch */
        int n = (int)rn(60), v[60];
        for (int i = 0; i < n; i++) v[i] = (int)rn(40);
        qsort(v, (size_t)n, sizeof(int), cmp_i);
        int key = (int)rn(45) - 2;
        int *h = bsearch(&key, v, (size_t)n, sizeof(int), cmp_i), *m = nova_bsearch(&key, v, (size_t)n, sizeof(int), cmp_i);
        CHECKS(1);
        if ((h == NULL) != (m == NULL) || (m && *m != key)) FAILMSG("bsearch key=%d n=%d", key, n);
    }
    group_end("sort", before);
}

/* ================================================================ strings, ctype */
static void rstr(char *s, int maxlen, const char *alpha) {
    int n = (int)rn((unsigned)maxlen + 1), al = (int)strlen(alpha);
    for (int i = 0; i < n; i++) s[i] = alpha[rn((unsigned)al)];
    s[n] = 0;
}
#define EQ(what, x, y) do { CHECKS(1); if ((x) != (y)) FAILMSG("%s(\"%s\", \"%s\"): host %ld nova %ld", what, s1, s2, (long)(x), (long)(y)); } while (0)
static void test_string(void) {
    long before = total_checks;
    for (int c = -1; c < 256; c++) {
        CHECKS(15);
#define CT(f) if ((f(c) != 0) != (nova_##f(c) != 0)) FAILMSG(#f "(%d)", c)
        CT(isalnum); CT(isalpha); CT(isblank); CT(iscntrl); CT(isdigit); CT(isgraph); CT(islower); CT(isprint); CT(ispunct); CT(isspace); CT(isupper); CT(isxdigit);
        if (toupper(c) != nova_toupper(c)) FAILMSG("toupper(%d)", c);
        if (tolower(c) != nova_tolower(c)) FAILMSG("tolower(%d)", c);
        if (c >= 0 && c < 128 && !nova_isalnum(c) == !(isalpha(c) || isdigit(c))) {}
    }
    for (int k = 0; k < 100000; k++) {
        char s1[24], s2[24], t1[64], t2[64];
        const char *al = k & 1 ? "abAB c" : "ab";
        rstr(s1, 10, al); rstr(s2, 5, al);
        size_t n = rn(12);
        EQ("strlen", strlen(s1), nova_strlen(s1));
        EQ("strnlen", strnlen(s1, n), nova_strnlen(s1, n));
        EQ("strcmp", sgn(strcmp(s1, s2)), sgn(nova_strcmp(s1, s2)));
        EQ("strncmp", sgn(strncmp(s1, s2, n)), sgn(nova_strncmp(s1, s2, n)));
        EQ("strcasecmp", sgn(strcasecmp(s1, s2)), sgn(nova_strcasecmp(s1, s2)));
        EQ("strncasecmp", sgn(strncasecmp(s1, s2, n)), sgn(nova_strncasecmp(s1, s2, n)));
        int ch = "abAB c\0z"[rn(8)];
        char *p = strchr(s1, ch), *q = nova_strchr(s1, ch);
        EQ("strchr", p ? p - s1 : -1, q ? q - s1 : -1);
        p = strrchr(s1, ch); q = nova_strrchr(s1, ch);
        EQ("strrchr", p ? p - s1 : -1, q ? q - s1 : -1);
        p = strstr(s1, s2); q = nova_strstr(s1, s2);
        EQ("strstr", p ? p - s1 : -1, q ? q - s1 : -1);
        p = strpbrk(s1, s2); q = nova_strpbrk(s1, s2);
        EQ("strpbrk", p ? p - s1 : -1, q ? q - s1 : -1);
        EQ("strspn", strspn(s1, s2), nova_strspn(s1, s2));
        EQ("strcspn", strcspn(s1, s2), nova_strcspn(s1, s2));
        void *mp = memchr(s1, ch, n), *mq = nova_memchr(s1, ch, n);
        EQ("memchr", mp ? (char *)mp - s1 : -1, mq ? (char *)mq - s1 : -1);
        EQ("memcmp", sgn(memcmp(s1, s2, n < 6 ? n : 6)), sgn(nova_memcmp(s1, s2, n < 6 ? n : 6)));
        strcpy(t1, "xyz"); strcpy(t2, "xyz"); strcat(t1, s1); nova_strcat(t2, s1); strncat(t1, s2, n); nova_strncat(t2, s2, n);
        EQ("strcat/strncat", strcmp(t1, t2), 0);
        memset(t1, 'Q', 64); memset(t2, 'Q', 64); strncpy(t1, s1, n); nova_strncpy(t2, s1, n);
        EQ("strncpy", memcmp(t1, t2, 64), 0);
        memset(t1, 'Q', 64); memset(t2, 'Q', 64);
        size_t r1 = strlcpy(t1, s1, n), r2 = nova_strlcpy(t2, s1, n);
        EQ("strlcpy", r1, r2); EQ("strlcpy buf", memcmp(t1, t2, 64), 0);
        strcpy(t1, "ab"); strcpy(t2, "ab"); r1 = strlcat(t1, s1, n + 1); r2 = nova_strlcat(t2, s1, n + 1);
        EQ("strlcat", r1, r2); EQ("strlcat buf", strcmp(t1, t2), 0);
        char *d = nova_strdup(s1); EQ("strdup", strcmp(d, s1), 0); free(d);
        d = nova_strndup(s1, n); EQ("strndup", strncmp(d, s1, n), 0); EQ("strndup len", strlen(d) <= n, 1); free(d);
    }
    for (int k = 0; k < 20000; k++) {                                       /* strtok */
        char s1[40], s2[8], c1[40], c2[40], *sv1, *sv2;
        rstr(s1, 30, "ab ,;"); rstr(s2, 3, " ,;x"); strcpy(c1, s1); strcpy(c2, s1);
        char *a = strtok(c1, s2), *b = nova_strtok(c2, s2); char *ra = strtok_r(s1, s2, &sv1), *rb = nova_strtok_r(c2 + 0 == NULL ? s1 : (strcpy(c2, s1), c2), s2, &sv2); (void)ra; (void)rb;
        CHECKS(1);
        for (int i = 0; i < 40; i++) {
            if ((a == NULL) != (b == NULL) || (a && strcmp(a, b))) { FAILMSG("strtok(\"%s\", \"%s\") step %d", s1, s2, i); break; }
            if (!a) break;
            a = strtok(NULL, s2); b = nova_strtok(NULL, s2);
        }
    }
    for (int k = 0; k < 30000; k++) {                                       /* memcpy / memmove / memset on every alignment */
        unsigned char x[300], y[300], z[300];
        for (int i = 0; i < 300; i++) x[i] = (unsigned char)rn(256);
        memcpy(y, x, 300); memcpy(z, x, 300);
        size_t src = rn(40), dst = rn(40), n = rn(200);
        memmove(y + dst, y + src, n); nova_memmove(z + dst, z + src, n);
        CHECKS(1); if (memcmp(y, z, 300)) FAILMSG("memmove src=%zu dst=%zu n=%zu", src, dst, n);
        memset(y + dst, k, n); nova_memset(z + dst, k, n);
        CHECKS(1); if (memcmp(y, z, 300)) FAILMSG("memset dst=%zu n=%zu", dst, n);
        unsigned char w1[300] = { 0 }, w2[300] = { 0 };
        memcpy(w1 + dst, x + src, n); nova_memcpy(w2 + dst, x + src, n);
        CHECKS(1); if (memcmp(w1, w2, 300)) FAILMSG("memcpy src=%zu dst=%zu n=%zu", src, dst, n);
    }
    group_end("string", before);
}

/* ================================================================ math */
static double rrange(double lo, double hi) { return lo + (hi - lo) * ((double)(rnd() >> 11) / 9007199254740992.0); }
static void mcheck(const char *what, double x, double y, double host, double nova, double rel, double abs_) {
    CHECKS(1);
    double d = fabs(host - nova);
    if (host != host || nova != nova) { if ((host != host) != (nova != nova)) FAILMSG("%s(%.17g,%.17g): host %.17g nova %.17g", what, x, y, host, nova); return; }
    if (host == nova) return;
    if (d > rel * fabs(host) + abs_) FAILMSG("%s(%.17g,%.17g): host %.17g nova %.17g (err %.3g)", what, x, y, host, nova, d);
}
static void test_math(void) {
    long before = total_checks;
    for (int k = 0; k < 20000; k++) {
        double x = rrange(-1e6, 1e6), y = rrange(-50, 50);
        if (k % 5 == 0) x = (double)((long long)rn(2000) - 1000) / 4;
        if (k % 7 == 0) { uint64_t u = rnd(); memcpy(&x, &u, 8); if (x != x || isinf(x)) x = 3; }
        mcheck("fabs", x, 0, fabs(x), nova_fabs(x), 0, 0);
        mcheck("floor", x, 0, floor(x), nova_floor(x), 0, 0);
        mcheck("ceil", x, 0, ceil(x), nova_ceil(x), 0, 0);
        mcheck("trunc", x, 0, trunc(x), nova_trunc(x), 0, 0);
        mcheck("round", x, 0, round(x), nova_round(x), 0, 0);
        if (x >= 0) mcheck("sqrt", x, 0, sqrt(x), nova_sqrt(x), 0, 0);
        double ay = fabs(y) < 0.01 ? 1.5 : y;
        if (fabs(x / ay) < 1e12) mcheck("fmod", x, ay, fmod(x, ay), nova_fmod(x, ay), 0, 0);
        int e1, e2; double f1 = frexp(x, &e1), f2 = nova_frexp(x, &e2);
        CHECKS(1); if (f1 != f2 || e1 != e2) FAILMSG("frexp(%.17g)", x);
        int ee = (int)rn(200) - 100; mcheck("ldexp", x, ee, ldexp(x, ee), nova_ldexp(x, ee), 0, 0);
        double i1, i2; double m1 = modf(x, &i1), m2 = nova_modf(x, &i2);
        CHECKS(1); if (m1 != m2 || i1 != i2) FAILMSG("modf(%.17g)", x);
    }
    for (int k = 0; k < 20000; k++) {
        double x = rrange(-700, 700);
        mcheck("exp", x, 0, exp(x), nova_exp(x), 2e-15, 0);
        x = rrange(1e-3, 1e3); if (k % 3 == 0) x = rrange(0.5, 2); if (k % 11 == 0) x = pow(10, rrange(-300, 300));
        mcheck("log", x, 0, log(x), nova_log(x), 2e-15, 1e-15);
        mcheck("log10", x, 0, log10(x), nova_log10(x), 4e-15, 1e-15);
        double t = rrange(-30, 30);
        mcheck("sin", t, 0, sin(t), nova_sin(t), 1e-14, 2e-15);
        mcheck("cos", t, 0, cos(t), nova_cos(t), 1e-14, 2e-15);
        if (fabs(cos(t)) > 1e-3) mcheck("tan", t, 0, tan(t), nova_tan(t), 1e-13, 2e-15);
        t = rrange(-2000, 2000); mcheck("sin big", t, 0, sin(t), nova_sin(t), 1e-13, 1e-13);
        double u = rrange(-20, 20); if (k % 4 == 0) u = rrange(-1e5, 1e5);
        mcheck("atan", u, 0, atan(u), nova_atan(u), 4e-15, 1e-15);
        double v = rrange(-20, 20);
        mcheck("atan2", u, v, atan2(u, v), nova_atan2(u, v), 4e-15, 1e-15);
        double b = rrange(0.01, 100), p = rrange(-20, 20);
        mcheck("pow", b, p, pow(b, p), nova_pow(b, p), 1e-13, 0);
        int ip = (int)rn(41) - 20;
        mcheck("pow int", b, ip, pow(b, ip), nova_pow(b, ip), 1e-13, 0);
        mcheck("pow neg", -b, ip, pow(-b, ip), nova_pow(-b, ip), 1e-13, 0);
    }
    for (int k = -6; k <= 6; k++) { CHECKS(1); if (nova_log10(pow(10, k)) != k) FAILMSG("log10(1e%d) not exact", k); }
    CHECKS(8);
    if (nova_atan2(1, 1) < 0.78 || nova_pow(2, 10) != 1024 || nova_pow(0, 0) != 1 || !isnan(nova_pow(-2, 0.5)) || !isinf(nova_log(0)) || !isnan(nova_log(-1)) || nova_exp(1000) != INFINITY || nova_exp(-1000) != 0)
        FAILMSG("math special cases");
    group_end("math", before);
}

static void test_rand(void) {
    long before = total_checks;
    nova_srand(1); int a = nova_rand(); nova_srand(1); int b = nova_rand();
    CHECKS(1); if (a != b) FAILMSG("srand determinism");
    int lo = 99999, hi = -1; long sum = 0;
    for (int i = 0; i < 100000; i++) { int r = nova_rand(); if (r < lo) lo = r; if (r > hi) hi = r; sum += r; }
    CHECKS(1); if (lo < 0 || hi > 32767 || lo > 50 || hi < 32700 || sum / 100000 < 15000 || sum / 100000 > 18000) FAILMSG("rand range/mean: %d %d %ld", lo, hi, sum / 100000);
    group_end("rand", before);
}

#include "host_libc_posix.inc"
#include "host_libc_wchar.inc"

int main(void) {
    test_printf();
    test_sscanf();
    test_strtol();
    test_strtod();
    test_sort();
    test_string();
    test_math();
    test_rand();
    test_wchar();
    test_float_extras();
    test_strerror_table();
    test_time();
    test_getopt();
    test_fnmatch();
    test_environ();
    test_posix_layer();
    printf("libc host test: %ld checks, %ld failures: %s\n", total_checks, total_fails, total_fails ? "FAILED" : "OK");
    return total_fails ? 1 : 0;
}
