/* <stdio.h> character/line/formatted I/O on top of the stream primitives in file.c. */
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include "file.h"
#include "internal.h"

static FILE f_in  = { NULL, K_CONIN,  F_READ,  NULL, 0, 0, 0, -1, NULL };
static FILE f_out = { NULL, K_CONOUT, F_WRITE, NULL, 0, 0, 0, -1, NULL };
static FILE f_err = { NULL, K_CONOUT, F_WRITE, NULL, 0, 0, 0, -1, NULL };
FILE *stdin = &f_in, *stdout = &f_out, *stderr = &f_err;

/* ---- output ---- */
static void to_stream(void *ctx, const char *s, size_t n) { __nova_fwrite(s, n, (FILE *)ctx); }

int vfprintf(FILE *f, const char *fmt, va_list ap) { return __nova_vformat(to_stream, f, fmt, ap); }
int vprintf(const char *fmt, va_list ap) { return vfprintf(stdout, fmt, ap); }
int fprintf(FILE *f, const char *fmt, ...) { va_list ap; va_start(ap, fmt); int r = vfprintf(f, fmt, ap); va_end(ap); return r; }
int printf(const char *fmt, ...) { va_list ap; va_start(ap, fmt); int r = vfprintf(stdout, fmt, ap); va_end(ap); return r; }

int fputc(int c, FILE *f) { unsigned char ch = (unsigned char)c; return __nova_fwrite(&ch, 1, f) == 1 ? ch : EOF; }
int putc(int c, FILE *f) { return fputc(c, f); }
int putchar(int c) { return fputc(c, stdout); }
int fputs(const char *s, FILE *f) { size_t n = strlen(s); return __nova_fwrite(s, n, f) == n ? 0 : EOF; }
int puts(const char *s) { if (fputs(s, stdout) == EOF) return EOF; return fputc('\n', stdout) == EOF ? EOF : 0; }
void perror(const char *s) { if (s && *s) fprintf(stderr, "%s: ", s); fprintf(stderr, "%s\n", strerror(errno)); }

/* ---- input ---- */
int fgetc(FILE *f) { unsigned char ch; return __nova_fread(&ch, 1, f) == 1 ? ch : EOF; }
int getc(FILE *f) { return fgetc(f); }
int getchar(void) { return fgetc(stdin); }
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

void setbuf(FILE *f, char *buf) { (void)f; (void)buf; }
int setvbuf(FILE *f, char *buf, int mode, size_t size) { (void)f; (void)buf; (void)mode; (void)size; return 0; }
