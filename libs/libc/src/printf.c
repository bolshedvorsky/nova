/*
 * The printf engine. __nova_vformat() formats into small chunks handed to a callback, so the same code serves
 * the console, FILE streams and snprintf. Supports: flags - + space # 0, width, .precision, `*` for both,
 * length hh h l ll z j t L, conversions d i u x X o c s p f F e E g G %.
 * Floating point is exact: the double is expanded to its full decimal value with a small big-number
 * routine and rounded half-to-even there, so %f/%e/%g agree digit for digit with a hosted libc.
 */
#include <stdio.h>
#include <string.h>
#include <stdint.h>
#include "internal.h"

typedef struct {
    nova_out_fn out; void *ctx;
    size_t total;                    /* characters produced */
    size_t dry_n; int dry;           /* dry run: only measure */
    char buf[64]; int bn;
} F;

static void flush(F *f) { if (f->bn) { f->out(f->ctx, f->buf, (size_t)f->bn); f->bn = 0; } }
static void put(F *f, char c) {
    if (f->dry) { f->dry_n++; return; }
    f->buf[f->bn++] = c; f->total++;
    if (f->bn == (int)sizeof f->buf) flush(f);
}
static void putn(F *f, char c, long n) { while (n-- > 0) put(f, c); }
static void putstr(F *f, const char *s, long n) { while (n-- > 0) put(f, *s++); }

/* ------------------------------------------------------------------ floating point */
#define DMAX 800                      /* enough for the exact expansion of any double (<= ~770 digits) */
typedef struct { char d[DMAX]; int L, dp, keep; } D;   /* d[0] = '0' sentinel; digits d[1..L]; value = 0.d1d2.. * 10^dp */

static void mul_small(uint32_t *limb, int *n, uint32_t m) {
    uint64_t carry = 0;
    for (int i = 0; i < *n; i++) { uint64_t t = (uint64_t)limb[i] * m + carry; limb[i] = (uint32_t)(t % 1000000000u); carry = t / 1000000000u; }
    while (carry) { limb[(*n)++] = (uint32_t)(carry % 1000000000u); carry /= 1000000000u; }
}

/* exact decimal digits of a finite, positive double */
static void expand(D *x, double v) {
    union { double d; uint64_t u; } c = { v };
    int ex = (int)((c.u >> 52) & 0x7ff);
    uint64_t m = c.u & ((1ULL << 52) - 1);
    if (ex) m |= 1ULL << 52; else ex = 1;
    int e = ex - 1075, shift = 0;
    while (e < 0 && !(m & 1)) { m >>= 1; e++; }
    uint32_t limb[96]; int n = 0;
    while (m) { limb[n++] = (uint32_t)(m % 1000000000u); m /= 1000000000u; }
    if (e >= 0) { for (; e >= 29; e -= 29) mul_small(limb, &n, 1u << 29); if (e) mul_small(limb, &n, 1u << e); }
    else {
        int k = -e; shift = k;
        for (; k >= 13; k -= 13) mul_small(limb, &n, 1220703125u);      /* 5^13 */
        if (k) { uint32_t p = 1; while (k--) p *= 5; mul_small(limb, &n, p); }
    }
    int L = 0; x->d[0] = '0';
    for (int i = n - 1; i >= 0; i--) {
        char t[9]; uint32_t w = limb[i];
        for (int j = 8; j >= 0; j--) { t[j] = (char)('0' + w % 10); w /= 10; }
        int j = 0;
        if (i == n - 1) while (j < 8 && t[j] == '0') j++;               /* no leading zeros */
        for (; j < 9; j++) x->d[1 + L++] = t[j];
    }
    x->dp = L - shift;
    while (L > 1 && x->d[L] == '0') L--;
    x->L = L;
}

static char dig(const D *x, int i) { return (i < 0 || i > x->L || i >= x->keep) ? '0' : x->d[i]; }

/* keep the first `keep` entries (sentinel included), round half to even on the exact tail */
static void round_at(D *x, int keep) {
    if (keep < 0) keep = 0;
    x->keep = keep;
    if (keep > x->L) return;
    char first = x->d[keep]; int rest = 0;
    for (int i = keep + 1; i <= x->L; i++) if (x->d[i] != '0') { rest = 1; break; }
    int up = first > '5' || (first == '5' && (rest || (keep >= 1 && ((x->d[keep - 1] - '0') & 1))));
    if (!up) return;
    for (int i = keep - 1; i >= 0; i--) { if (x->d[i] == '9') x->d[i] = '0'; else { x->d[i]++; break; } }
}

static void body_f(F *f, D *x, int prec, int alt) {
    round_at(x, x->dp + prec + 1);
    int top = dig(x, 0) != '0' ? x->dp : x->dp - 1;
    for (int q = top > 0 ? top : 0; q >= 0; q--) put(f, dig(x, x->dp - q));
    if (prec > 0 || alt) put(f, '.');
    for (int j = 1; j <= prec; j++) put(f, dig(x, x->dp + j));
}
static void body_e(F *f, D *x, int prec, int alt, int upper) {
    round_at(x, prec + 2);
    int s = dig(x, 0) != '0' ? 0 : 1;
    int e10 = x->L == 0 ? 0 : (s == 0 ? x->dp : x->dp - 1);
    put(f, dig(x, s));
    if (prec > 0 || alt) put(f, '.');
    for (int j = 1; j <= prec; j++) put(f, dig(x, s + j));
    put(f, upper ? 'E' : 'e');
    put(f, e10 < 0 ? '-' : '+');
    if (e10 < 0) e10 = -e10;
    if (e10 >= 100) put(f, (char)('0' + e10 / 100));
    put(f, (char)('0' + e10 / 10 % 10)); put(f, (char)('0' + e10 % 10));
}

/* writes the number body for conversion c; D is consumed (rounded in place) */
static void float_body(F *f, const D *src, char c, int prec, int alt) {
    D x = *src;
    int upper = c == 'E' || c == 'G' || c == 'F';
    char lc = (char)(c | 0x20);
    if (lc == 'f') { body_f(f, &x, prec, alt); return; }
    if (lc == 'e') { body_e(f, &x, prec, alt, upper); return; }
    int P = prec < 0 ? 6 : prec == 0 ? 1 : prec;                          /* %g */
    D t = x;
    round_at(&t, P + 1);
    int s = dig(&t, 0) != '0' ? 0 : 1;
    int X = t.L == 0 ? 0 : (s == 0 ? t.dp : t.dp - 1);
    int tz = 0;
    while (tz < P - 1 && dig(&t, s + P - 1 - tz) == '0') tz++;
    if (X < -4 || X >= P) body_e(f, &x, alt ? P - 1 : P - 1 - tz, alt, upper);
    else { int pf = alt ? P - 1 - X : P - 1 - X - tz; body_f(f, &x, pf < 0 ? 0 : pf, alt); }
}

static void format_double(F *f, double v, char c, int prec, int width, int left, int zero, int plus, int space, int alt) {
    union { double d; uint64_t u; } u = { v };
    int neg = (int)(u.u >> 63);
    char sign = neg ? '-' : plus ? '+' : space ? ' ' : 0;
    int slen = sign ? 1 : 0;
    int upper = c == 'F' || c == 'E' || c == 'G';
    int ex = (int)((u.u >> 52) & 0x7ff); uint64_t m = u.u & ((1ULL << 52) - 1);
    if (ex == 0x7ff) {                                                      /* inf / nan: never zero padded */
        const char *w = m ? (upper ? "NAN" : "nan") : (upper ? "INF" : "inf");
        if (m) { sign = 0; slen = 0; }                                  /* nan carries no sign */
        int pad = width - 3 - slen;
        if (!left) putn(f, ' ', pad);
        if (sign) put(f, sign);
        putstr(f, w, 3);
        if (left) putn(f, ' ', pad);
        return;
    }
    D x;
    if (ex == 0 && m == 0) { x.d[0] = '0'; x.L = 0; x.dp = 1; x.keep = DMAX; } else { expand(&x, neg ? -v : v); x.keep = DMAX; }
    if (prec < 0 && (c | 0x20) != 'g') prec = 6;                              /* %g keeps -1 = default */
    int saved_dry = f->dry; size_t saved_n = f->dry_n;
    f->dry = 1; f->dry_n = 0;
    float_body(f, &x, c, prec, alt);
    long blen = (long)f->dry_n;
    f->dry = saved_dry; f->dry_n = saved_n;
    long pad = width - blen - slen;
    if (!left && !zero) putn(f, ' ', pad);
    if (sign) put(f, sign);
    if (!left && zero) putn(f, '0', pad);
    float_body(f, &x, c, prec, alt);
    if (left) putn(f, ' ', pad);
}

/* ------------------------------------------------------------------ the engine */
int __nova_vformat(nova_out_fn out, void *ctx, const char *fmt, va_list ap) {
    F f; f.out = out; f.ctx = ctx; f.total = 0; f.dry = 0; f.dry_n = 0; f.bn = 0;
    for (; *fmt; fmt++) {
        if (*fmt != '%') { put(&f, *fmt); continue; }
        fmt++;
        int left = 0, zero = 0, plus = 0, space = 0, alt = 0, width = 0, prec = -1, lm = 0;
        for (;; fmt++) {
            if (*fmt == '-') left = 1; else if (*fmt == '0') zero = 1; else if (*fmt == '+') plus = 1;
            else if (*fmt == ' ') space = 1; else if (*fmt == '#') alt = 1; else break;
        }
        if (*fmt == '*') { width = va_arg(ap, int); if (width < 0) { left = 1; width = -width; } fmt++; }
        else while (*fmt >= '0' && *fmt <= '9') width = width * 10 + (*fmt++ - '0');
        if (*fmt == '.') {
            fmt++; prec = 0;
            if (*fmt == '*') { prec = va_arg(ap, int); fmt++; }
            else while (*fmt >= '0' && *fmt <= '9') prec = prec * 10 + (*fmt++ - '0');
        }
        /* lm: -2 hh, -1 h, 0 int, 1 long, 2 long long / size_t / intmax_t / ptrdiff_t */
        for (;; fmt++) {
            if (*fmt == 'h') lm = lm == -1 ? -2 : -1;
            else if (*fmt == 'l') lm = lm == 1 ? 2 : 1;
            else if (*fmt == 'z' || *fmt == 'j' || *fmt == 't') lm = 2;
            else if (*fmt == 'L' || *fmt == 'q') lm = 2;
            else break;
        }
        char c = *fmt;
        if (c == 'd' || c == 'i' || c == 'u' || c == 'x' || c == 'X' || c == 'o' || c == 'p') {
            unsigned long long v; int neg = 0, isp = 0; int sgn = c == 'd' || c == 'i';
            if (c == 'p') { v = (unsigned long long)(uintptr_t)va_arg(ap, void *); alt = 1; isp = 1; c = 'x'; lm = 2; prec = -1; }
            else if (sgn) {
                long long sv = lm == 2 ? va_arg(ap, long long) : lm == 1 ? va_arg(ap, long) : lm == -1 ? (short)va_arg(ap, int)
                             : lm == -2 ? (signed char)va_arg(ap, int) : va_arg(ap, int);
                neg = sv < 0; v = neg ? 0ULL - (unsigned long long)sv : (unsigned long long)sv;
            } else {
                v = lm == 2 ? va_arg(ap, unsigned long long) : lm == 1 ? va_arg(ap, unsigned long) : lm == -1 ? (unsigned short)va_arg(ap, unsigned)
                  : lm == -2 ? (unsigned char)va_arg(ap, unsigned) : va_arg(ap, unsigned);
            }
            int nonzero = v != 0;
            unsigned base = (c == 'x' || c == 'X') ? 16 : c == 'o' ? 8 : 10;
            char rev[24]; int k = 0;
            if (!(v == 0 && prec == 0)) do { unsigned d = (unsigned)(v % base); rev[k++] = (char)(d < 10 ? '0' + d : (c == 'X' ? 'A' : 'a') + d - 10); v /= base; } while (v);
            int zeros = prec > k ? prec - k : 0;
            if (c == 'o' && alt && zeros == 0 && (k == 0 || rev[k - 1] != '0')) zeros = 1;      /* # on octal: leading 0 */
            char pre[3]; int pl = 0;
            if (neg) pre[pl++] = '-'; else if (sgn && plus) pre[pl++] = '+'; else if (sgn && space) pre[pl++] = ' ';
            if (alt && base == 16 && (isp || nonzero)) { pre[pl++] = '0'; pre[pl++] = c == 'X' ? 'X' : 'x'; }
            int len = pl + zeros + k;
            int pad = width > len ? width - len : 0;
            if (!left && !(zero && prec < 0)) putn(&f, ' ', pad);
            putstr(&f, pre, pl);
            if (!left && zero && prec < 0) putn(&f, '0', pad);
            putn(&f, '0', zeros);
            while (k) put(&f, rev[--k]);
            if (left) putn(&f, ' ', pad);
        } else if (c == 'c') {
            char ch = (char)va_arg(ap, int);
            int pad = width > 1 ? width - 1 : 0;
            if (!left) putn(&f, ' ', pad);
            put(&f, ch);
            if (left) putn(&f, ' ', pad);
        } else if (c == 's') {
            const char *s = va_arg(ap, const char *);
            if (!s) s = "(null)";
            int sl = 0; while (s[sl] && (prec < 0 || sl < prec)) sl++;
            int pad = width > sl ? width - sl : 0;
            if (!left) putn(&f, ' ', pad);
            putstr(&f, s, sl);
            if (left) putn(&f, ' ', pad);
        } else if (c == 'f' || c == 'F' || c == 'e' || c == 'E') {
            format_double(&f, va_arg(ap, double), c, prec, width, left, zero, plus, space, alt);
        } else if (c == 'g' || c == 'G') {
            format_double(&f, va_arg(ap, double), c, prec, width, left, zero, plus, space, alt);
        } else if (c == '%') put(&f, '%');
        else if (!c) break;
        else { put(&f, '%'); put(&f, c); }
    }
    flush(&f);
    return (int)f.total;
}

/* ------------------------------------------------------------------ snprintf family */
typedef struct { char *buf; size_t cap, len; } Sink;
static void sink_out(void *ctx, const char *s, size_t n) {
    Sink *k = ctx;
    for (size_t i = 0; i < n; i++, k->len++) if (k->len + 1 < k->cap) k->buf[k->len] = s[i];
}
int vsnprintf(char *buf, size_t n, const char *fmt, va_list ap) {
    Sink k = { buf, n, 0 };
    __nova_vformat(sink_out, &k, fmt, ap);
    if (n) buf[k.len < n ? k.len : n - 1] = 0;
    return (int)k.len;
}
int vsprintf(char *buf, const char *fmt, va_list ap) { return vsnprintf(buf, (size_t)1 << 30, fmt, ap); }
int snprintf(char *buf, size_t n, const char *fmt, ...) { va_list ap; va_start(ap, fmt); int r = vsnprintf(buf, n, fmt, ap); va_end(ap); return r; }
int sprintf(char *buf, const char *fmt, ...) { va_list ap; va_start(ap, fmt); int r = vsnprintf(buf, (size_t)1 << 30, fmt, ap); va_end(ap); return r; }
