#ifndef NOVA_STDIO_H
#define NOVA_STDIO_H
#include <stddef.h>
#include <stdarg.h>
#include <sys/types.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef struct NOVA_FILE FILE;
typedef long long fpos_t;
extern FILE *stdin, *stdout, *stderr;       /* stdout/stderr: the text console; stdin: the keyboard (line-edited) */
#define EOF (-1)
#define BUFSIZ 4096
#define FILENAME_MAX 260
#define FOPEN_MAX 64
#define L_tmpnam 32
#define P_tmpdir "/"
#define TMP_MAX 238328
#define L_ctermid 16
#define SEEK_SET 0
#define SEEK_CUR 1
#define SEEK_END 2
#define _IOFBF 0
#define _IOLBF 1
#define _IONBF 2

/* Streams are buffered layers over the file descriptors of <unistd.h> (fileno/fdopen interoperate with read/write).
 * Paths use '/' or '\\' and are relative to the current directory. Modes: r w a, with b, x and/or +. */
FILE *fopen(const char *path, const char *mode);
FILE *freopen(const char *path, const char *mode, FILE *f);
FILE *fdopen(int fd, const char *mode);
FILE *tmpfile(void);                        /* a hidden file deleted on fclose / exit */
int   fileno(FILE *f);
int   fclose(FILE *f);
size_t fread(void *p, size_t size, size_t n, FILE *f);
size_t fwrite(const void *p, size_t size, size_t n, FILE *f);
int   fseek(FILE *f, long off, int whence);
long  ftell(FILE *f);
int   fseeko(FILE *f, off_t off, int whence);
off_t ftello(FILE *f);
int   fgetpos(FILE *f, fpos_t *pos);
int   fsetpos(FILE *f, const fpos_t *pos);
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
int   getc_unlocked(FILE *f);
int   putc_unlocked(int c, FILE *f);
int   getchar_unlocked(void);
int   putchar_unlocked(int c);
void  flockfile(FILE *f);                   /* no-ops: single thread */
void  funlockfile(FILE *f);
int   ftrylockfile(FILE *f);
ssize_t getline(char **line, size_t *n, FILE *f);
ssize_t getdelim(char **line, size_t *n, int delim, FILE *f);
int   remove(const char *path);
int   rename(const char *from, const char *to);
void  setbuf(FILE *f, char *buf);
void  setlinebuf(FILE *f);
int   setvbuf(FILE *f, char *buf, int mode, size_t size);   /* accepted and ignored */
void  perror(const char *s);
char *tmpnam(char *buf);
char *tempnam(const char *dir, const char *prefix);
char *ctermid(char *buf);
FILE *popen(const char *cmd, const char *mode);   /* runs the shell command synchronously (see README) */
int   pclose(FILE *f);                      /* the command's wait status */

int printf(const char *fmt, ...);
int fprintf(FILE *f, const char *fmt, ...);
int dprintf(int fd, const char *fmt, ...);
int sprintf(char *buf, const char *fmt, ...);
int snprintf(char *buf, size_t n, const char *fmt, ...);
int vprintf(const char *fmt, va_list ap);
int vfprintf(FILE *f, const char *fmt, va_list ap);
int vdprintf(int fd, const char *fmt, va_list ap);
int vsprintf(char *buf, const char *fmt, va_list ap);
int vsnprintf(char *buf, size_t n, const char *fmt, va_list ap);
int asprintf(char **out, const char *fmt, ...);
int vasprintf(char **out, const char *fmt, va_list ap);
int sscanf(const char *s, const char *fmt, ...);
int vsscanf(const char *s, const char *fmt, va_list ap);
int scanf(const char *fmt, ...);
int fscanf(FILE *f, const char *fmt, ...);
int vscanf(const char *fmt, va_list ap);
int vfscanf(FILE *f, const char *fmt, va_list ap);
#ifdef __cplusplus
}
#endif
#endif
