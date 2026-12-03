#ifndef NOVA_STDLIB_H
#define NOVA_STDLIB_H
#include <stddef.h>
#ifdef __cplusplus
extern "C" {
#endif
#define EXIT_SUCCESS 0
#define EXIT_FAILURE 1
#define RAND_MAX 32767
void *malloc(size_t n);
void *calloc(size_t n, size_t m);
void *realloc(void *p, size_t n);
void  free(void *p);
void exit(int code) __attribute__((noreturn));   /* runs atexit handlers, flushes files, leaves the program (in a vfork child: like _exit) */
void abort(void) __attribute__((noreturn));
int  atexit(void (*fn)(void));                   /* as many as memory allows */
int  atoi(const char *s);
long atol(const char *s);
long long atoll(const char *s);
double atof(const char *s);
double strtod(const char *s, char **end);
float  strtof(const char *s, char **end);
long double strtold(const char *s, char **end);   /* long double is double on this target */
long strtol(const char *s, char **end, int base);
unsigned long strtoul(const char *s, char **end, int base);
long long strtoll(const char *s, char **end, int base);
unsigned long long strtoull(const char *s, char **end, int base);
int  abs(int x);
long labs(long x);
long long llabs(long long x);
typedef struct { int quot, rem; } div_t;
typedef struct { long quot, rem; } ldiv_t;
typedef struct { long long quot, rem; } lldiv_t;
div_t div(int a, int b);
lldiv_t lldiv(long long a, long long b);
ldiv_t ldiv(long a, long b);
int  rand(void);
void srand(unsigned seed);
extern char **environ;
char *getenv(const char *name);                  /* the environment the program was started with (see README) */
int  setenv(const char *name, const char *value, int overwrite);
int  unsetenv(const char *name);
int  putenv(char *string);
int  clearenv(void);
int  system(const char *cmd);                    /* runs a shell command line synchronously; system(NULL) = 1 */
void _Exit(int code) __attribute__((noreturn));
char *realpath(const char *path, char *resolved);   /* resolved may be NULL (malloc'd); the path must exist */
int  mkstemp(char *tmpl);                        /* tmpl ends in XXXXXX */
char *mkdtemp(char *tmpl);
int  rand_r(unsigned *seed);
long random(void);
void srandom(unsigned seed);
void qsort(void *base, size_t n, size_t size, int (*cmp)(const void *, const void *));
void *bsearch(const void *key, const void *base, size_t n, size_t size, int (*cmp)(const void *, const void *));
#ifdef __cplusplus
}
#endif
#endif
