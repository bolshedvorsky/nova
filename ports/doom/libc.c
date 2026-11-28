/*
 * A tiny C library for the Doom port: just what the engine links against (about 45 functions),
 * on top of UEFI boot services. Files are read through the firmware's file protocol (read-only);
 * stdout/stderr go to the text console.
 */
#include <stddef.h>
#include <stdarg.h>
#include <stdint.h>
#include "uefi.h"

EFI_SYSTEM_TABLE *g_st;
EFI_HANDLE g_image;
int errno;

/* ---- compiler support ---- */
__asm__(".text\n.globl __chkstk\n__chkstk:\n    ret\n");

void *memcpy(void *d, const void *s, size_t n) { unsigned char *a = d; const unsigned char *b = s; while (n--) *a++ = *b++; return d; }
void *memmove(void *d, const void *s, size_t n) {
    unsigned char *a = d; const unsigned char *b = s;
    if (a < b) while (n--) *a++ = *b++; else { a += n; b += n; while (n--) *--a = *--b; }
    return d;
}
void *memset(void *d, int c, size_t n) { unsigned char *a = d; while (n--) *a++ = (unsigned char)c; return d; }
int memcmp(const void *x, const void *y, size_t n) {
    const unsigned char *a = x, *b = y;
    for (; n; n--, a++, b++) if (*a != *b) return *a - *b;
    return 0;
}

/* ---- strings ---- */
size_t strlen(const char *s) { size_t n = 0; while (s[n]) n++; return n; }
int strcmp(const char *a, const char *b) { while (*a && *a == *b) a++, b++; return (unsigned char)*a - (unsigned char)*b; }
int strncmp(const char *a, const char *b, size_t n) {
    for (; n; n--, a++, b++) { if (*a != *b) return (unsigned char)*a - (unsigned char)*b; if (!*a) return 0; }
    return 0;
}
int toupper(int c) { return c >= 'a' && c <= 'z' ? c - 32 : c; }
static int lower(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }
int strcasecmp(const char *a, const char *b) { while (*a && lower(*a) == lower(*b)) a++, b++; return lower((unsigned char)*a) - lower((unsigned char)*b); }
int strncasecmp(const char *a, const char *b, size_t n) {
    for (; n; n--, a++, b++) { if (lower(*a) != lower(*b)) return lower((unsigned char)*a) - lower((unsigned char)*b); if (!*a) return 0; }
    return 0;
}
char *strncpy(char *d, const char *s, size_t n) { size_t i = 0; for (; i < n && s[i]; i++) d[i] = s[i]; for (; i < n; i++) d[i] = 0; return d; }
char *strchr(const char *s, int c) { for (;; s++) { if (*s == (char)c) return (char *)s; if (!*s) return NULL; } }
char *strrchr(const char *s, int c) { const char *r = NULL; for (;; s++) { if (*s == (char)c) r = s; if (!*s) return (char *)r; } }
char *strstr(const char *h, const char *n) {
    size_t nl = strlen(n);
    if (!nl) return (char *)h;
    for (; *h; h++) if (!strncmp(h, n, nl)) return (char *)h;
    return NULL;
}

/* ---- memory (UEFI pool; an 16-byte header remembers the size for realloc) ---- */
typedef EFI_STATUS (*AllocFn)(u32, u64, void **);
typedef EFI_STATUS (*FreeFn)(void *);
void *malloc(size_t n) {
    u64 *p = NULL;
    if (((AllocFn)g_st->bs->fn[BS_ALLOCATE_POOL])(2 /* EfiLoaderData */, n + 16, (void **)&p) || !p) return NULL;
    p[0] = n; return p + 2;
}
void free(void *q) { if (q) ((FreeFn)g_st->bs->fn[BS_FREE_POOL])((u64 *)q - 2); }
void *calloc(size_t n, size_t m) { void *p = malloc(n * m); if (p) memset(p, 0, n * m); return p; }
void *realloc(void *q, size_t n) {
    if (!q) return malloc(n);
    size_t old = ((u64 *)q)[-2];
    if (n <= old) return q;
    void *p = malloc(n);
    if (p) { memcpy(p, q, old); free(q); }
    return p;
}
char *strdup(const char *s) { size_t n = strlen(s) + 1; char *p = malloc(n); if (p) memcpy(p, s, n); return p; }

/* ---- numbers ---- */
int abs(int x) { return x < 0 ? -x : x; }
double fabs(double x) { return x < 0 ? -x : x; }
int atoi(const char *s) {
    int n = 0, neg = 0;
    while (*s == ' ' || *s == '\t') s++;
    if (*s == '-') { neg = 1; s++; } else if (*s == '+') s++;
    while (*s >= '0' && *s <= '9') n = n * 10 + (*s++ - '0');
    return neg ? -n : n;
}
double atof(const char *s) {
    double v = 0, f = 1; int neg = 0;
    while (*s == ' ') s++;
    if (*s == '-') { neg = 1; s++; }
    while (*s >= '0' && *s <= '9') v = v * 10 + (*s++ - '0');
    if (*s == '.') { s++; while (*s >= '0' && *s <= '9') { f /= 10; v += (*s++ - '0') * f; } }
    return neg ? -v : v;
}

/* ---- console output ---- */
static void console_write(const char *s, size_t n) {
    u16 b[130]; size_t k = 0;
    for (size_t i = 0; i < n; i++) {
        if (s[i] == '\n') b[k++] = '\r';
        b[k++] = (u8)s[i];
        if (k >= 126) { b[k] = 0; g_st->cout->OutputString(g_st->cout, b); k = 0; }
    }
    if (k) { b[k] = 0; g_st->cout->OutputString(g_st->cout, b); }
}

/* ---- printf family ---- */
typedef struct { char *buf; size_t cap, len; } Sink;
static void put(Sink *s, char c) { if (s->len + 1 < s->cap) s->buf[s->len] = c; s->len++; }

static void put_padded(Sink *s, const char *body, int blen, int width, int left, char padc, int signlen) {
    int pad = width > blen ? width - blen : 0;
    if (!left && padc == ' ') while (pad-- > 0) put(s, ' ');
    if (!left && padc == '0') { for (int i = 0; i < signlen; i++) put(s, body[i]); body += signlen; blen -= signlen; while (pad-- > 0) put(s, '0'); }
    for (int i = 0; i < blen; i++) put(s, body[i]);
    if (left) while (pad-- > 0) put(s, ' ');
}

int vsnprintf(char *buf, size_t n, const char *fmt, va_list ap) {
    Sink s = { buf, n, 0 };
    for (; *fmt; fmt++) {
        if (*fmt != '%') { put(&s, *fmt); continue; }
        fmt++;
        int left = 0, zero = 0, plus = 0, space = 0, alt = 0, width = 0, prec = -1, lmod = 0;
        for (;; fmt++) { if (*fmt == '-') left = 1; else if (*fmt == '0') zero = 1; else if (*fmt == '+') plus = 1; else if (*fmt == ' ') space = 1; else if (*fmt == '#') alt = 1; else break; }
        if (*fmt == '*') { width = va_arg(ap, int); if (width < 0) { left = 1; width = -width; } fmt++; }
        else while (*fmt >= '0' && *fmt <= '9') width = width * 10 + (*fmt++ - '0');
        if (*fmt == '.') { fmt++; prec = 0; if (*fmt == '*') { prec = va_arg(ap, int); fmt++; } else while (*fmt >= '0' && *fmt <= '9') prec = prec * 10 + (*fmt++ - '0'); }
        for (;; fmt++) { if (*fmt == 'l') lmod++; else if (*fmt == 'h' || *fmt == 'z' || *fmt == 'j' || *fmt == 't') { if (*fmt != 'h') lmod = 2; } else break; }
        char t[80]; int tl = 0, signlen = 0; char c = *fmt;
        if (c == 'd' || c == 'i' || c == 'u' || c == 'x' || c == 'X' || c == 'o' || c == 'p') {
            unsigned long long v; int neg = 0;
            if (c == 'p') { v = (unsigned long long)(uintptr_t)va_arg(ap, void *); alt = 1; c = 'x'; }
            else if (c == 'd' || c == 'i') {
                long long sv = lmod >= 2 ? va_arg(ap, long long) : lmod == 1 ? va_arg(ap, long) : va_arg(ap, int);
                neg = sv < 0; v = neg ? 0ULL - (unsigned long long)sv : (unsigned long long)sv;
            } else v = lmod >= 2 ? va_arg(ap, unsigned long long) : lmod == 1 ? va_arg(ap, unsigned long) : va_arg(ap, unsigned int);
            unsigned base = (c == 'x' || c == 'X') ? 16 : c == 'o' ? 8 : 10;
            char rev[70]; int k = 0;
            do { unsigned d = (unsigned)(v % base); rev[k++] = (char)(d < 10 ? '0' + d : (c == 'X' ? 'A' : 'a') + d - 10); v /= base; } while (v);
            while (prec > k) rev[k++] = '0';
            if (neg) t[tl++] = '-'; else if (plus && (c == 'd' || c == 'i')) t[tl++] = '+'; else if (space && (c == 'd' || c == 'i')) t[tl++] = ' ';
            if (alt && base == 16) { t[tl++] = '0'; t[tl++] = c == 'X' ? 'X' : 'x'; }
            signlen = tl;
            while (k) t[tl++] = rev[--k];
            put_padded(&s, t, tl, width, left, (zero && !left && prec < 0) ? '0' : ' ', signlen);
        } else if (c == 'c') { t[0] = (char)va_arg(ap, int); put_padded(&s, t, 1, width, left, ' ', 0); }
        else if (c == 's') {
            const char *str = va_arg(ap, const char *);
            if (!str) str = "(null)";
            int sl = 0; while (str[sl] && (prec < 0 || sl < prec)) sl++;
            put_padded(&s, str, sl, width, left, ' ', 0);
        } else if (c == 'f' || c == 'g' || c == 'e') {            /* basic: fixed notation only */
            double v = va_arg(ap, double); int neg = v < 0; if (neg) v = -v;
            int pr = prec < 0 ? 6 : prec; double r = 0.5; for (int i = 0; i < pr; i++) r /= 10; v += r;
            unsigned long long ip = (unsigned long long)v; double fp = v - (double)ip;
            char rev[40]; int k = 0; do { rev[k++] = (char)('0' + ip % 10); ip /= 10; } while (ip);
            if (neg) t[tl++] = '-'; signlen = tl;
            while (k) t[tl++] = rev[--k];
            if (pr) { t[tl++] = '.'; for (int i = 0; i < pr && tl < 70; i++) { fp *= 10; int d = (int)fp; t[tl++] = (char)('0' + d); fp -= d; } }
            put_padded(&s, t, tl, width, left, zero ? '0' : ' ', signlen);
        } else if (c == '%') put(&s, '%');
        else if (!c) break;
        else { put(&s, '%'); put(&s, c); }
    }
    if (n) buf[s.len < n ? s.len : n - 1] = 0;
    return (int)s.len;
}
int snprintf(char *buf, size_t n, const char *fmt, ...) { va_list ap; va_start(ap, fmt); int r = vsnprintf(buf, n, fmt, ap); va_end(ap); return r; }
int sprintf(char *buf, const char *fmt, ...) { va_list ap; va_start(ap, fmt); int r = vsnprintf(buf, 1 << 20, fmt, ap); va_end(ap); return r; }

/* ---- stdio ---- */
typedef struct MFILE { EFI_FILE *h; u64 size; int console; } FILE;
static FILE f_out = { NULL, 0, 1 }, f_err = { NULL, 0, 1 };
FILE *stdout = &f_out, *stderr = &f_err, *stdin = NULL;

static int out_text(FILE *f, const char *s, size_t n) { if (f && f->console) { console_write(s, n); return (int)n; } return -1; }
int vfprintf(FILE *f, const char *fmt, va_list ap) {
    char b[1024]; int n = vsnprintf(b, sizeof b, fmt, ap);
    if (n >= (int)sizeof b) n = (int)sizeof b - 1;
    out_text(f, b, (size_t)n); return n;
}
int fprintf(FILE *f, const char *fmt, ...) { va_list ap; va_start(ap, fmt); int r = vfprintf(f, fmt, ap); va_end(ap); return r; }
int printf(const char *fmt, ...) { va_list ap; va_start(ap, fmt); int r = vfprintf(stdout, fmt, ap); va_end(ap); return r; }
int putchar(int c) { char ch = (char)c; console_write(&ch, 1); return c; }
int puts(const char *s) { console_write(s, strlen(s)); console_write("\n", 1); return 0; }
int fflush(FILE *f) { (void)f; return 0; }
size_t fwrite(const void *p, size_t size, size_t n, FILE *f) { return (f && f->console && out_text(f, p, size * n) >= 0) ? n : 0; }

static EFI_FILE *root;
static const EFI_GUID SFS_GUID = { 0x964E5B22, 0x6459, 0x11D2, { 0x8E, 0x39, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B } };
typedef EFI_STATUS (*LocFn)(const EFI_GUID *, void *, void **);

FILE *fopen(const char *path, const char *mode) {
    if (mode[0] != 'r' || mode[1] == '+') { errno = 2; return NULL; }            /* read-only filesystem for the game */
    if (!root) {
        EFI_SFS *sfs = NULL;
        if (((LocFn)g_st->bs->fn[BS_LOCATE_PROTOCOL])(&SFS_GUID, NULL, (void **)&sfs) || !sfs || sfs->OpenVolume(sfs, &root)) { root = NULL; return NULL; }
    }
    u16 w[128]; int i = 0;
    while (path[0] == '.' && path[1] == '/') path += 2;
    while (*path == '/') path++;
    for (; path[i] && i < 126; i++) w[i] = path[i] == '/' ? '\\' : (u8)path[i];
    w[i] = 0;
    EFI_FILE *h;
    if (root->Open(root, &h, w, 1 /* READ */, 0)) { errno = 2; return NULL; }
    FILE *f = malloc(sizeof *f);
    if (!f) { h->Close(h); return NULL; }
    f->h = h; f->console = 0; f->size = 0;
    h->SetPosition(h, ~0ULL); h->GetPosition(h, &f->size); h->SetPosition(h, 0);       /* size = position of the end */
    return f;
}
int fclose(FILE *f) { if (f && f->h) { f->h->Close(f->h); free(f); } return 0; }
size_t fread(void *p, size_t size, size_t n, FILE *f) {
    if (!f || !f->h || !size) return 0;
    u64 want = (u64)size * n;
    if (f->h->Read(f->h, &want, p)) return 0;
    return (size_t)(want / size);
}
int fseek(FILE *f, long off, int whence) {
    if (!f || !f->h) return -1;
    u64 pos = 0;
    if (whence == 1) f->h->GetPosition(f->h, &pos); else if (whence == 2) pos = f->size;
    return f->h->SetPosition(f->h, (u64)((long long)pos + off)) ? -1 : 0;
}
long ftell(FILE *f) { u64 pos = 0; if (!f || !f->h) return -1; f->h->GetPosition(f->h, &pos); return (long)pos; }
int remove(const char *p) { (void)p; return -1; }
int rename(const char *a, const char *b) { (void)a; (void)b; return -1; }
int mkdir(const char *p, unsigned m) { (void)p; (void)m; return -1; }
int system(const char *c) { (void)c; return -1; }
char *getenv(const char *n) { (void)n; return NULL; }

/* ---- sscanf: %d %i %u %x %o %s %c, literal characters, whitespace ---- */
int sscanf(const char *s, const char *fmt, ...) {
    va_list ap; va_start(ap, fmt); int got = 0;
    for (; *fmt; fmt++) {
        if (*fmt == ' ') { while (*s == ' ' || *s == '\t' || *s == '\n') s++; continue; }
        if (*fmt != '%') { if (*s != *fmt) break; s++; continue; }
        fmt++;
        int width = 0; while (*fmt >= '0' && *fmt <= '9') width = width * 10 + (*fmt++ - '0');
        char c = *fmt;
        if (c != 'c') while (*s == ' ' || *s == '\t' || *s == '\n') s++;
        if (c == 'd' || c == 'i' || c == 'u' || c == 'x' || c == 'o') {
            int base = c == 'x' ? 16 : c == 'o' ? 8 : 10, neg = 0, any = 0; long v = 0;
            if (*s == '-' && c != 'u') { neg = 1; s++; }
            if (c == 'i' && s[0] == '0' && (s[1] == 'x' || s[1] == 'X')) { base = 16; s += 2; }
            else if (c == 'i' && s[0] == '0') base = 8;
            if (c == 'x' && s[0] == '0' && (s[1] == 'x' || s[1] == 'X')) s += 2;
            for (;; s++) {
                int d = *s >= '0' && *s <= '9' ? *s - '0' : *s >= 'a' && *s <= 'f' ? *s - 'a' + 10 : *s >= 'A' && *s <= 'F' ? *s - 'A' + 10 : 99;
                if (d >= base) break;
                v = v * base + d; any = 1;
            }
            if (!any) break;
            *va_arg(ap, int *) = (int)(neg ? -v : v); got++;
        } else if (c == 's') {
            char *d = va_arg(ap, char *); int n = 0;
            while (*s && *s != ' ' && *s != '\t' && *s != '\n' && (!width || n < width)) d[n++] = *s++;
            d[n] = 0; if (!n) break; got++;
        } else if (c == 'c') { if (!*s) break; *va_arg(ap, char *) = *s++; got++; }
        else break;
    }
    va_end(ap);
    return got;
}

/* ---- process ---- */
typedef EFI_STATUS (*ExitFn)(EFI_HANDLE, EFI_STATUS, u64, void *);
void exit(int code) {
    if (g_st->cout->ClearScreen) g_st->cout->ClearScreen(g_st->cout);        /* wipe the game's last frame */
    ((ExitFn)g_st->bs->fn[BS_EXIT])(g_image, (EFI_STATUS)(long long)code, 0, NULL);
    for (;;) {}
}
void abort(void) { console_write("abort()\n", 8); exit(1); }
