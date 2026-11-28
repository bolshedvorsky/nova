/*
 * The scanf engine (sscanf / vsscanf). Supports whitespace and literal matching, %d %i %u %x %X %o, %f %e %g,
 * %s %c %[set] %n %%, `*` (assignment suppression), field widths and the length modifiers hh h l ll z j t L.
 * Not supported: %p, %a, locale. Like C says, only one character of push-back is available, so "0x" followed
 * by a non-hex digit fails the conversion.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <ctype.h>
#include <limits.h>
#include "internal.h"

typedef struct { nova_in *in; int consumed; } S;

#define END (-2)                    /* field width used up: nothing was read */
static int nxt(S *s, int *w) {
    if (*w <= 0) return END;
    int c = s->in->get(s->in->ctx);
    if (c >= 0) { s->consumed++; (*w)--; }
    return c;
}
static void back(S *s, int c) { if (c >= 0) { s->in->unget(s->in->ctx, c); s->consumed--; } }

static void skip_ws(S *s) {
    for (;;) {
        int c = s->in->get(s->in->ctx);
        if (c < 0) return;
        if (!isspace(c)) { s->in->unget(s->in->ctx, c); return; }
        s->consumed++;
    }
}

/* 0 ok, 1 matching failure, 2 input failure (end of input before anything) */
static int scan_int(S *s, int w, int base, unsigned long long *out, int *neg) {
    int c = nxt(s, &w), any = 0, first = c;
    unsigned long long v = 0;
    *neg = 0;
    if (c == '-' || c == '+') { *neg = c == '-'; c = nxt(s, &w); }
    if ((base == 0 || base == 16) && c == '0') {
        any = 1; c = nxt(s, &w);
        if (c == 'x' || c == 'X') { c = nxt(s, &w); base = 16; }
        else if (base == 0) base = 8;
    } else if (base == 0) base = 10;
    for (;; c = nxt(s, &w)) {
        int d = c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'z' ? c - 'a' + 10 : c >= 'A' && c <= 'Z' ? c - 'A' + 10 : 99;
        if (c < 0 || d >= base) break;
        v = v * (unsigned)base + (unsigned)d; any = 1;
    }
    back(s, c);
    *out = v;
    if (any) return 0;
    return first == -1 ? 2 : 1;
}

/* collects the text of a floating point number into buf and converts it */
static int scan_float(S *s, int w, double *out) {
    char buf[96]; int n = 0, c = nxt(s, &w), digits = 0, first = c;
    if (w > 90) w = 90;
    if (c == '-' || c == '+') { buf[n++] = (char)c; c = nxt(s, &w); }
    if (c == 'i' || c == 'I' || c == 'n' || c == 'N') {                  /* inf / infinity / nan */
        while (c >= 0 && isalpha(c) && n < 90) { buf[n++] = (char)c; c = nxt(s, &w); }
        digits = 1;
    } else {
        for (; c >= '0' && c <= '9'; c = nxt(s, &w)) { buf[n++] = (char)c; digits = 1; }
        if (c == '.') { buf[n++] = '.'; c = nxt(s, &w); for (; c >= '0' && c <= '9'; c = nxt(s, &w)) { buf[n++] = (char)c; digits = 1; } }
        if (digits && (c == 'e' || c == 'E')) {
            buf[n++] = 'e'; c = nxt(s, &w);
            if (c == '-' || c == '+') { buf[n++] = (char)c; c = nxt(s, &w); }
            for (; c >= '0' && c <= '9'; c = nxt(s, &w)) buf[n++] = (char)c;
        }
    }
    back(s, c);
    buf[n] = 0;
    if (!digits) return first == -1 ? 2 : 1;
    *out = strtod(buf, NULL);
    return 0;
}

static void store_int(va_list *ap, int lm, unsigned long long v) {
    switch (lm) {
    case -2: *va_arg(*ap, unsigned char *) = (unsigned char)v; break;
    case -1: *va_arg(*ap, unsigned short *) = (unsigned short)v; break;
    case 1: *va_arg(*ap, unsigned long *) = (unsigned long)v; break;
    case 2: *va_arg(*ap, unsigned long long *) = v; break;
    default: *va_arg(*ap, unsigned int *) = (unsigned int)v; break;
    }
}

int __nova_vscan(nova_in *in, const char *fmt, va_list ap0) {
    S s = { in, 0 };
    va_list ap; va_copy(ap, ap0);
    int got = 0, input_fail = 0;
    for (; *fmt; fmt++) {
        if (isspace((unsigned char)*fmt)) { skip_ws(&s); continue; }
        if (*fmt != '%') {
            int c = in->get(in->ctx);
            if (c < 0) { input_fail = 1; break; }
            if (c != (unsigned char)*fmt) { in->unget(in->ctx, c); break; }
            s.consumed++;
            continue;
        }
        fmt++;
        int suppress = 0, width = 0, lm = 0;
        if (*fmt == '*') { suppress = 1; fmt++; }
        while (*fmt >= '0' && *fmt <= '9') width = width * 10 + (*fmt++ - '0');
        for (;; fmt++) {
            if (*fmt == 'h') lm = lm == -1 ? -2 : -1;
            else if (*fmt == 'l') lm = lm == 1 ? 2 : 1;
            else if (*fmt == 'z' || *fmt == 'j' || *fmt == 't') lm = 2;
            else if (*fmt == 'L') lm = 3;
            else break;
        }
        char cv = *fmt;
        if (!cv) break;
        int w = width ? width : INT_MAX, r = 0;
        if (cv == 'n') { if (!suppress) store_int(&ap, lm == 3 ? 0 : lm, (unsigned long long)s.consumed); continue; }
        if (cv == '%') { skip_ws(&s); int c = in->get(in->ctx); if (c < 0) { input_fail = 1; break; } if (c != '%') { in->unget(in->ctx, c); break; } s.consumed++; continue; }
        if (cv != 'c' && cv != '[') skip_ws(&s);
        if (cv == 'd' || cv == 'i' || cv == 'u' || cv == 'x' || cv == 'X' || cv == 'o') {
            unsigned long long v; int neg;
            r = scan_int(&s, w, cv == 'i' ? 0 : (cv == 'x' || cv == 'X') ? 16 : cv == 'o' ? 8 : 10, &v, &neg);
            if (r) { input_fail = r == 2; break; }
            if (neg) v = 0ULL - v;
            if (!suppress) { store_int(&ap, lm == 3 ? 0 : lm, v); got++; }
        } else if (cv == 'f' || cv == 'e' || cv == 'g' || cv == 'E' || cv == 'G') {
            double d;
            r = scan_float(&s, w, &d);
            if (r) { input_fail = r == 2; break; }
            if (!suppress) { if (lm == 1 || lm == 3) *va_arg(ap, double *) = d; else *va_arg(ap, float *) = (float)d; got++; }
        } else if (cv == 's') {
            char *d = suppress ? NULL : va_arg(ap, char *); int n = 0, c;
            while ((c = nxt(&s, &w)) >= 0 && !isspace(c)) { if (d) d[n] = (char)c; n++; }
            back(&s, c);
            if (!n) { input_fail = c == -1; break; }
            if (d) { d[n] = 0; got++; }
        } else if (cv == 'c') {
            char *d = suppress ? NULL : va_arg(ap, char *); int n = 0, cnt = width ? width : 1, c = 0;
            while (n < cnt && (c = in->get(in->ctx)) >= 0) { s.consumed++; if (d) d[n] = (char)c; n++; }
            if (n < cnt) { input_fail = n == 0; break; }
            if (d) got++;
        } else if (cv == '[') {
            const char *p = fmt + 1; int inv = 0; unsigned char set[256];
            memset(set, 0, sizeof set);
            if (*p == '^') { inv = 1; p++; }
            if (*p == ']') { set[']'] = 1; p++; }
            for (; *p && *p != ']'; p++) {
                if (p[1] == '-' && p[2] && p[2] != ']') { for (int ch = (unsigned char)p[0]; ch <= (unsigned char)p[2]; ch++) set[ch] = 1; p += 2; }
                else set[(unsigned char)*p] = 1;
            }
            fmt = p;                                                  /* at the closing ] */
            char *d = suppress ? NULL : va_arg(ap, char *); int n = 0, c;
            while ((c = nxt(&s, &w)) >= 0 && (set[c] != 0) != inv) { if (d) d[n] = (char)c; n++; }
            back(&s, c);
            if (!n) { input_fail = c == -1; break; }
            if (d) { d[n] = 0; got++; }
        } else break;
    }
    va_end(ap);
    if (got == 0 && input_fail) return EOF;
    return got;
}

/* ---- string source ---- */
typedef struct { const char *p; } StrSrc;
static int str_get(void *ctx) { StrSrc *s = ctx; return *s->p ? (unsigned char)*s->p++ : -1; }
static void str_unget(void *ctx, int c) { (void)c; ((StrSrc *)ctx)->p--; }

int vsscanf(const char *str, const char *fmt, va_list ap) {
    StrSrc src = { str };
    nova_in in = { str_get, str_unget, &src };
    return __nova_vscan(&in, fmt, ap);
}
int sscanf(const char *str, const char *fmt, ...) {
    va_list ap; va_start(ap, fmt);
    int r = vsscanf(str, fmt, ap);
    va_end(ap);
    return r;
}
