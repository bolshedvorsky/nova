/* <stdio.h> character/line/formatted I/O on top of the stream primitives in file.c. */
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <unistd.h>
#include "file.h"
#include "internal.h"

/* stdin/stdout/stderr are streams over descriptors 0, 1, 2 (the console unless redirected with dup2) */
static FILE f_in  = { 0, F_READ,  NULL, 0, 0, 0, -1, NULL, NULL, 0, 0, NULL, 0 };
static FILE f_out = { 1, F_WRITE, NULL, 0, 0, 0, -1, NULL, NULL, 0, 0, NULL, 0 };
static FILE f_err = { 2, F_WRITE | F_UNBUF, NULL, 0, 0, 0, -1, NULL, NULL, 0, 0, NULL, 0 };
FILE *stdin = &f_in, *stdout = &f_out, *stderr = &f_err;

/* ---- output ---- */
static void to_stream(void *ctx, const char *s, size_t n) { __nova_fwrite(s, n, (FILE *)ctx); }

int vfprintf(FILE *f, const char *fmt, va_list ap) { return __nova_vformat(to_stream, f, fmt, ap); }
int vprintf(const char *fmt, va_list ap) { return vfprintf(stdout, fmt, ap); }
int fprintf(FILE *f, const char *fmt, ...) { va_list ap; va_start(ap, fmt); int r = vfprintf(f, fmt, ap); va_end(ap); return r; }
int printf(const char *fmt, ...) { va_list ap; va_start(ap, fmt); int r = vfprintf(stdout, fmt, ap); va_end(ap); return r; }

int vasprintf(char **out, const char *fmt, va_list ap) {
    va_list ap2; va_copy(ap2, ap);
    int n = vsnprintf(NULL, 0, fmt, ap2);
    va_end(ap2);
    if (n < 0 || !(*out = malloc((size_t)n + 1))) { *out = NULL; if (n >= 0) errno = ENOMEM; return -1; }
    return vsnprintf(*out, (size_t)n + 1, fmt, ap);
}
int asprintf(char **out, const char *fmt, ...) { va_list ap; va_start(ap, fmt); int r = vasprintf(out, fmt, ap); va_end(ap); return r; }
int vdprintf(int fd, const char *fmt, va_list ap) {
    char *s; int n = vasprintf(&s, fmt, ap);
    if (n < 0) return -1;
    size_t done = 0;
    while (done < (size_t)n) { ssize_t w = write(fd, s + done, (size_t)n - done); if (w <= 0) { n = -1; break; } done += (size_t)w; }
    free(s);
    return n;
}
int dprintf(int fd, const char *fmt, ...) { va_list ap; va_start(ap, fmt); int r = vdprintf(fd, fmt, ap); va_end(ap); return r; }

int fputc(int c, FILE *f) { unsigned char ch = (unsigned char)c; return __nova_fwrite(&ch, 1, f) == 1 ? ch : EOF; }
int putc(int c, FILE *f) { return fputc(c, f); }
int putchar(int c) { return fputc(c, stdout); }
int fputs(const char *s, FILE *f) { size_t n = strlen(s); return __nova_fwrite(s, n, f) == n ? 0 : EOF; }
int puts(const char *s) { if (fputs(s, stdout) == EOF) return EOF; return fputc('\n', stdout) == EOF ? EOF : 0; }
int putc_unlocked(int c, FILE *f) { return fputc(c, f); }
int putchar_unlocked(int c) { return fputc(c, stdout); }
void perror(const char *s) { int e = errno; if (s && *s) fprintf(stderr, "%s: ", s); fprintf(stderr, "%s\n", strerror(e)); }
void flockfile(FILE *f) { (void)f; }
void funlockfile(FILE *f) { (void)f; }
int ftrylockfile(FILE *f) { (void)f; return 0; }

/* ---- input ---- */
int fgetc(FILE *f) { unsigned char ch; return __nova_fread(&ch, 1, f) == 1 ? ch : EOF; }
int getc(FILE *f) { return fgetc(f); }
int getchar(void) { return fgetc(stdin); }
int getc_unlocked(FILE *f) { return fgetc(f); }
int getchar_unlocked(void) { return fgetc(stdin); }
int ungetc(int c, FILE *f) {
    if (c == EOF || !f || f->ungot >= 0) return EOF;
    f->ungot = (unsigned char)c; f->flags &= ~F_EOF;
    return (unsigned char)c;
}
char *fgets(char *s, int n, FILE *f) {
    int i = 0;
    if (n <= 0) return NULL;
    while (i < n - 1) {
        int c = fgetc(f);
        if (c == EOF) break;
        s[i++] = (char)c;
        if (c == '\n') break;
    }
    if (i == 0) return NULL;
    s[i] = 0;
    return s;
}

ssize_t getdelim(char **line, size_t *n, int delim, FILE *f) {
    if (!line || !n || !f) { errno = EINVAL; return -1; }
    if (!*line || !*n) {
        *n = 120;
        if (!(*line = malloc(*n))) { errno = ENOMEM; return -1; }
    }
    size_t len = 0;
    for (;;) {
        int c = fgetc(f);
        if (c == EOF) break;
        if (len + 2 > *n) {
            size_t nn = *n * 2;
            char *p = realloc(*line, nn);
            if (!p) { errno = ENOMEM; return -1; }
            *line = p; *n = nn;
        }
        (*line)[len++] = (char)c;
        if (c == delim) break;
    }
    if (len == 0) return -1;                                    /* end of file (or error) with nothing read */
    (*line)[len] = 0;
    return (ssize_t)len;
}
ssize_t getline(char **line, size_t *n, FILE *f) { return getdelim(line, n, '\n', f); }

/* ---- scanf family: the engine reads one character at a time from a stream */
static int sget(void *ctx) { return fgetc((FILE *)ctx); }
static void sunget(void *ctx, int c) { if (c != EOF) ungetc(c, (FILE *)ctx); }
int vfscanf(FILE *f, const char *fmt, va_list ap) { nova_in in = { sget, sunget, f }; return __nova_vscan(&in, fmt, ap); }
int vscanf(const char *fmt, va_list ap) { return vfscanf(stdin, fmt, ap); }
int fscanf(FILE *f, const char *fmt, ...) { va_list ap; va_start(ap, fmt); int r = vfscanf(f, fmt, ap); va_end(ap); return r; }
int scanf(const char *fmt, ...) { va_list ap; va_start(ap, fmt); int r = vfscanf(stdin, fmt, ap); va_end(ap); return r; }

void setbuf(FILE *f, char *buf) { (void)f; (void)buf; }
void setlinebuf(FILE *f) { (void)f; }
int setvbuf(FILE *f, char *buf, int mode, size_t size) { (void)f; (void)buf; (void)mode; (void)size; return 0; }
char *ctermid(char *buf) { static char s[L_ctermid]; if (!buf) buf = s; strcpy(buf, "/dev/console"); return buf; }
