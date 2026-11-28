#ifndef NOVA_STDIO_H
#define NOVA_STDIO_H
#include <stddef.h>
#include <stdarg.h>
typedef struct NOVA_FILE FILE;
extern FILE *stdin, *stdout, *stderr;       /* stdout/stderr: the text console; stdin: the keyboard (line-edited) */
#define EOF (-1)
#define BUFSIZ 4096
#define FILENAME_MAX 260
#define SEEK_SET 0
#define SEEK_CUR 1
#define SEEK_END 2
#define _IOFBF 0
#define _IOLBF 1
#define _IONBF 2

/* files: paths use '/' or '\\', relative to the root of the first FAT volume. Modes: r w a, with b and/or + */
FILE *fopen(const char *path, const char *mode);
int   fclose(FILE *f);
size_t fread(void *p, size_t size, size_t n, FILE *f);
size_t fwrite(const void *p, size_t size, size_t n, FILE *f);
int   fseek(FILE *f, long off, int whence);
long  ftell(FILE *f);
void  rewind(FILE *f);
int   fflush(FILE *f);                      /* fflush(NULL) flushes every open file */
int   feof(FILE *f);
int   ferror(FILE *f);
void  clearerr(FILE *f);
int   fgetc(FILE *f);
int   getc(FILE *f);
int   ungetc(int c, FILE *f);
int   fputc(int c, FILE *f);
int   putc(int c, FILE *f);
int   fputs(const char *s, FILE *f);
char *fgets(char *s, int n, FILE *f);
int   getchar(void);
int   putchar(int c);
int   puts(const char *s);
int   remove(const char *path);
int   rename(const char *from, const char *to);
void  setbuf(FILE *f, char *buf);
int   setvbuf(FILE *f, char *buf, int mode, size_t size);   /* accepted and ignored */
void  perror(const char *s);

int printf(const char *fmt, ...);
int fprintf(FILE *f, const char *fmt, ...);
int sprintf(char *buf, const char *fmt, ...);
int snprintf(char *buf, size_t n, const char *fmt, ...);
int vprintf(const char *fmt, va_list ap);
int vfprintf(FILE *f, const char *fmt, va_list ap);
int vsprintf(char *buf, const char *fmt, va_list ap);
int vsnprintf(char *buf, size_t n, const char *fmt, va_list ap);
int sscanf(const char *s, const char *fmt, ...);
int vsscanf(const char *s, const char *fmt, va_list ap);
#endif
