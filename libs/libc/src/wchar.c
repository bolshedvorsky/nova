/* <wchar.h>: UTF-16 strings and their conversion to and from UTF-8. */
#include <wchar.h>
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

size_t wcslen(const wchar_t *s) { size_t n = 0; while (s[n]) n++; return n; }
wchar_t *wcscpy(wchar_t *d, const wchar_t *s) { size_t i = 0; while ((d[i] = s[i])) i++; return d; }
wchar_t *wcsncpy(wchar_t *d, const wchar_t *s, size_t n) {
    size_t i = 0;
    for (; i < n && s[i]; i++) d[i] = s[i];
    for (; i < n; i++) d[i] = 0;
    return d;
}
wchar_t *wcscat(wchar_t *d, const wchar_t *s) { wcscpy(d + wcslen(d), s); return d; }
wchar_t *wcsncat(wchar_t *d, const wchar_t *s, size_t n) {
    wchar_t *p = d + wcslen(d);
    while (n-- && *s) *p++ = *s++;
    *p = 0;
    return d;
}
int wcsncmp(const wchar_t *a, const wchar_t *b, size_t n) {
    for (; n; n--, a++, b++) {
        if (*a != *b) return (uint16_t)*a < (uint16_t)*b ? -1 : 1;
        if (!*a) break;
    }
    return 0;
}
int wcscmp(const wchar_t *a, const wchar_t *b) { return wcsncmp(a, b, (size_t)-1); }
int wcscoll(const wchar_t *a, const wchar_t *b) { return wcscmp(a, b); }          /* the "C" locale */
size_t wcsxfrm(wchar_t *d, const wchar_t *s, size_t n) {
    size_t len = wcslen(s);
    if (len < n) wcscpy(d, s);
    return len;
}
wchar_t *wcschr(const wchar_t *s, wchar_t c) {
    for (;; s++) {
        if (*s == c) return (wchar_t *)s;
        if (!*s) return NULL;
    }
}
wchar_t *wcsrchr(const wchar_t *s, wchar_t c) {
    const wchar_t *found = NULL;
    for (;; s++) {
        if (*s == c) found = s;
        if (!*s) return (wchar_t *)found;
    }
}
wchar_t *wcsstr(const wchar_t *s, const wchar_t *what) {
    size_t n = wcslen(what);
    if (!n) return (wchar_t *)s;
    for (; *s; s++) if (!wcsncmp(s, what, n)) return (wchar_t *)s;
    return NULL;
}
size_t wcsspn(const wchar_t *s, const wchar_t *set) { size_t n = 0; while (s[n] && wcschr(set, s[n])) n++; return n; }
size_t wcscspn(const wchar_t *s, const wchar_t *set) { size_t n = 0; while (s[n] && !wcschr(set, s[n])) n++; return n; }
wchar_t *wcspbrk(const wchar_t *s, const wchar_t *set) {
    s += wcscspn(s, set);
    return *s ? (wchar_t *)s : NULL;
}
wchar_t *wcstok(wchar_t *s, const wchar_t *delim, wchar_t **save) {
    if (!s) s = *save;
    if (!s) return NULL;
    s += wcsspn(s, delim);
    if (!*s) { *save = NULL; return NULL; }
    wchar_t *end = s + wcscspn(s, delim);
    if (*end) { *end = 0; *save = end + 1; } else *save = NULL;
    return s;
}

wchar_t *wmemchr(const wchar_t *s, wchar_t c, size_t n) {
    for (; n; n--, s++) if (*s == c) return (wchar_t *)s;
    return NULL;
}
int wmemcmp(const wchar_t *a, const wchar_t *b, size_t n) {
    for (; n; n--, a++, b++) if (*a != *b) return (uint16_t)*a < (uint16_t)*b ? -1 : 1;
    return 0;
}
wchar_t *wmemcpy(wchar_t *d, const wchar_t *s, size_t n) { for (size_t i = 0; i < n; i++) d[i] = s[i]; return d; }
wchar_t *wmemmove(wchar_t *d, const wchar_t *s, size_t n) {
    if (d < s) return wmemcpy(d, s, n);
    while (n--) d[n] = s[n];
    return d;
}
wchar_t *wmemset(wchar_t *d, wchar_t c, size_t n) { for (size_t i = 0; i < n; i++) d[i] = c; return d; }

/* ---- UTF-8 ---------------------------------------------------------------------------------------------------- */
/* Decode the start of s[0..n): the length of the sequence, 0 if it is a valid but incomplete prefix, -1 if invalid
 * (overlong forms, surrogates and values past U+10FFFF included). */
static int decode(const unsigned char *s, size_t n, uint32_t *out) {
    if (!n) return 0;
    unsigned c = s[0], lo = 0x80, hi = 0xBF;
    int len;
    uint32_t v;
    if (c < 0x80) { *out = c; return 1; }
    if (c >= 0xC2 && c <= 0xDF) { len = 2; v = c & 0x1F; }
    else if (c >= 0xE0 && c <= 0xEF) { len = 3; v = c & 0x0F; if (c == 0xE0) lo = 0xA0; if (c == 0xED) hi = 0x9F; }
    else if (c >= 0xF0 && c <= 0xF4) { len = 4; v = c & 0x07; if (c == 0xF0) lo = 0x90; if (c == 0xF4) hi = 0x8F; }
    else return -1;
    for (int i = 1; i < len; i++) {
        if ((size_t)i >= n) return 0;
        if (s[i] < (i == 1 ? lo : 0x80) || s[i] > (i == 1 ? hi : 0xBF)) return -1;
        v = (v << 6) | (s[i] & 0x3F);
    }
    *out = v;
    return len;
}
static int encode(char *d, uint32_t v) {
    if (v < 0x80) { d[0] = (char)v; return 1; }
    if (v < 0x800) { d[0] = (char)(0xC0 | (v >> 6)); d[1] = (char)(0x80 | (v & 0x3F)); return 2; }
    if (v < 0x10000) { d[0] = (char)(0xE0 | (v >> 12)); d[1] = (char)(0x80 | ((v >> 6) & 0x3F)); d[2] = (char)(0x80 | (v & 0x3F)); return 3; }
    d[0] = (char)(0xF0 | (v >> 18)); d[1] = (char)(0x80 | ((v >> 12) & 0x3F));
    d[2] = (char)(0x80 | ((v >> 6) & 0x3F)); d[3] = (char)(0x80 | (v & 0x3F));
    return 4;
}
static int is_surrogate(uint32_t v) { return v >= 0xD800 && v <= 0xDFFF; }

wint_t btowc(int c) { return c >= 0 && c < 0x80 ? (wint_t)c : WEOF; }
int wctob(wint_t c) { return c < 0x80 ? (int)c : -1; }
int mbsinit(const mbstate_t *st) { return !st || !st->n; }

size_t mbrtowc(wchar_t *pwc, const char *s, size_t n, mbstate_t *st) {
    static mbstate_t own;
    if (!st) st = &own;
    if (!s) { s = ""; n = 1; pwc = NULL; }
    for (size_t used = 0; used < n; ) {
        st->buf[st->n++] = (unsigned char)s[used++];
        uint32_t v;
        int len = decode(st->buf, st->n, &v);
        if (!len) continue;
        st->n = 0;
        if (len < 0 || v > 0xFFFF) { errno = EILSEQ; return (size_t)-1; }
        if (pwc) *pwc = (wchar_t)v;
        return v ? used : 0;
    }
    return (size_t)-2;
}
size_t mbrlen(const char *s, size_t n, mbstate_t *st) {
    static mbstate_t own;
    return mbrtowc(NULL, s, n, st ? st : &own);
}
size_t wcrtomb(char *s, wchar_t c, mbstate_t *st) {
    if (st) st->n = 0;
    if (!s) return 1;
    if (is_surrogate((uint16_t)c)) { errno = EILSEQ; return (size_t)-1; }
    return (size_t)encode(s, (uint16_t)c);
}

/* Both string conversions: whole characters only; st is not needed (nothing is left over between calls). */
size_t mbsrtowcs(wchar_t *d, const char **src, size_t len, mbstate_t *st) {
    const unsigned char *s = (const unsigned char *)*src;
    size_t out = 0;
    if (st) st->n = 0;
    for (;;) {
        uint32_t v;
        int used = decode(s, 4, &v);                     /* a NUL is not a continuation byte, so this stops at it */
        if (used <= 0) { errno = EILSEQ; if (d) *src = (const char *)s; return (size_t)-1; }
        size_t units = v > 0xFFFF ? 2 : 1;
        if (d && (v ? out + units > len : out >= len)) { *src = (const char *)s; return out; }
        if (!v) { if (d) { d[out] = 0; *src = NULL; } return out; }
        if (d) {
            if (units == 2) { d[out] = (wchar_t)(0xD800 + ((v - 0x10000) >> 10)); d[out + 1] = (wchar_t)(0xDC00 + ((v - 0x10000) & 0x3FF)); }
            else d[out] = (wchar_t)v;
        }
        out += units;
        s += used;
    }
}
size_t wcsrtombs(char *d, const wchar_t **src, size_t len, mbstate_t *st) {
    const wchar_t *s = *src;
    size_t out = 0;
    if (st) st->n = 0;
    for (;;) {
        uint32_t v = (uint16_t)s[0];
        size_t units = 1;
        if (v >= 0xD800 && v <= 0xDBFF && (uint16_t)s[1] >= 0xDC00 && (uint16_t)s[1] <= 0xDFFF) {
            v = 0x10000 + ((v - 0xD800) << 10) + ((uint16_t)s[1] - 0xDC00);
            units = 2;
        } else if (is_surrogate(v)) { errno = EILSEQ; if (d) *src = s; return (size_t)-1; }
        char tmp[4];
        size_t n = (size_t)encode(tmp, v);
        if (d && (v ? out + n > len : out >= len)) { *src = s; return out; }
        if (!v) { if (d) { d[out] = 0; *src = NULL; } return out; }
        if (d) for (size_t i = 0; i < n; i++) d[out + i] = tmp[i];
        out += n;
        s += units;
    }
}

/* ---- numbers and formatting, through the narrow functions ------------------------------------------------------- */
/* A number is plain ASCII, so the leading ASCII part of the wide string is copied and parsed as bytes: the offset the
 * narrow parser stops at is then the offset in the wide string too. */
#define PARSE(type, name, call)                                                          \
    type name {                                                                          \
        size_t n = 0;                                                                    \
        while (s[n] && (uint16_t)s[n] < 0x80) n++;                                       \
        char fixed[128], *a = n < sizeof fixed ? fixed : malloc(n + 1), *stop;           \
        if (!a) { errno = ENOMEM; if (end) *end = (wchar_t *)s; return 0; }              \
        for (size_t i = 0; i < n; i++) a[i] = (char)s[i];                                \
        a[n] = 0;                                                                        \
        type r = call;                                                                   \
        if (end) *end = (wchar_t *)s + (stop - a);                                       \
        if (a != fixed) free(a);                                                         \
        return r;                                                                        \
    }
PARSE(long, wcstol(const wchar_t *s, wchar_t **end, int base), strtol(a, &stop, base))
PARSE(unsigned long, wcstoul(const wchar_t *s, wchar_t **end, int base), strtoul(a, &stop, base))
PARSE(long long, wcstoll(const wchar_t *s, wchar_t **end, int base), strtoll(a, &stop, base))
PARSE(unsigned long long, wcstoull(const wchar_t *s, wchar_t **end, int base), strtoull(a, &stop, base))
PARSE(float, wcstof(const wchar_t *s, wchar_t **end), strtof(a, &stop))
PARSE(double, wcstod(const wchar_t *s, wchar_t **end), strtod(a, &stop))
long double wcstold(const wchar_t *s, wchar_t **end) { return wcstod(s, end); }

/* The format is converted to UTF-8, formatted by vsnprintf and converted back. Widths and precisions of %s / %ls
 * therefore count bytes, not characters. Returns -1 if the result does not fit in n wide characters. */
int vswprintf(wchar_t *d, size_t n, const wchar_t *fmt, va_list ap) {
    const wchar_t *w = fmt;
    size_t flen = wcsrtombs(NULL, &w, 0, NULL);
    if (flen == (size_t)-1) return -1;
    char *f = malloc(flen + 1), *text = NULL;
    int result = -1;
    if (!f) return -1;
    w = fmt;
    wcsrtombs(f, &w, flen + 1, NULL);
    va_list again;
    va_copy(again, ap);
    int len = vsnprintf(NULL, 0, f, ap);
    if (len >= 0 && (text = malloc((size_t)len + 1))) {
        vsnprintf(text, (size_t)len + 1, f, again);
        const char *t = text;
        size_t units = mbsrtowcs(NULL, &t, 0, NULL);
        if (units != (size_t)-1 && units < n) { t = text; mbsrtowcs(d, &t, n, NULL); result = (int)units; }
        else if (n) d[0] = 0;
    }
    va_end(again);
    free(text);
    free(f);
    return result;
}
int swprintf(wchar_t *d, size_t n, const wchar_t *fmt, ...) {
    va_list ap;
    va_start(ap, fmt);
    int r = vswprintf(d, n, fmt, ap);
    va_end(ap);
    return r;
}
