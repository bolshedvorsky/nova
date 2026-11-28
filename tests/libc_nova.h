/* Prototypes of the library functions under test (built with tests/libc_rename.h, hence the nova_ prefix). */
#ifndef LIBC_NOVA_H
#define LIBC_NOVA_H
#include <stddef.h>
#include <stdarg.h>
extern int nova_errno;
void *nova_memcpy(void *, const void *, size_t);
void *nova_memmove(void *, const void *, size_t);
void *nova_memset(void *, int, size_t);
int nova_memcmp(const void *, const void *, size_t);
void *nova_memchr(const void *, int, size_t);
size_t nova_strlen(const char *);
size_t nova_strnlen(const char *, size_t);
int nova_strcmp(const char *, const char *);
int nova_strncmp(const char *, const char *, size_t);
int nova_strcasecmp(const char *, const char *);
int nova_strncasecmp(const char *, const char *, size_t);
char *nova_strcpy(char *, const char *);
char *nova_strncpy(char *, const char *, size_t);
char *nova_strcat(char *, const char *);
char *nova_strncat(char *, const char *, size_t);
size_t nova_strlcpy(char *, const char *, size_t);
size_t nova_strlcat(char *, const char *, size_t);
char *nova_strchr(const char *, int);
char *nova_strrchr(const char *, int);
char *nova_strstr(const char *, const char *);
char *nova_strpbrk(const char *, const char *);
size_t nova_strspn(const char *, const char *);
size_t nova_strcspn(const char *, const char *);
char *nova_strtok(char *, const char *);
char *nova_strtok_r(char *, const char *, char **);
char *nova_strdup(const char *);
char *nova_strndup(const char *, size_t);
int nova_isalnum(int), nova_isalpha(int), nova_isblank(int), nova_iscntrl(int), nova_isdigit(int), nova_isgraph(int);
int nova_islower(int), nova_isprint(int), nova_ispunct(int), nova_isspace(int), nova_isupper(int), nova_isxdigit(int);
int nova_toupper(int), nova_tolower(int);
long nova_strtol(const char *, char **, int);
unsigned long nova_strtoul(const char *, char **, int);
long long nova_strtoll(const char *, char **, int);
unsigned long long nova_strtoull(const char *, char **, int);
double nova_strtod(const char *, char **);
int nova_atoi(const char *);
long nova_atol(const char *);
double nova_atof(const char *);
int nova_abs(int);
void nova_srand(unsigned);
int nova_rand(void);
void nova_qsort(void *, size_t, size_t, int (*)(const void *, const void *));
void *nova_bsearch(const void *, const void *, size_t, size_t, int (*)(const void *, const void *));
int nova_vsnprintf(char *, size_t, const char *, va_list);
int nova_snprintf(char *, size_t, const char *, ...);
int nova_sprintf(char *, const char *, ...);
int nova_sscanf(const char *, const char *, ...);
double nova_fabs(double), nova_sqrt(double), nova_floor(double), nova_ceil(double), nova_trunc(double), nova_round(double);
double nova_fmod(double, double), nova_exp(double), nova_log(double), nova_log10(double), nova_pow(double, double);
double nova_sin(double), nova_cos(double), nova_tan(double), nova_atan(double), nova_atan2(double, double);
double nova_frexp(double, int *), nova_ldexp(double, int), nova_modf(double, double *);

/* ---- POSIX layer (time, getopt, fnmatch, environment, errno table): host types are used for struct tm / struct option */
#include <time.h>
struct option;
char *nova_strerror(int);
int nova_strerror_r(int, char *, size_t);
char *nova_strsignal(int);
size_t nova_strftime(char *, size_t, const char *, const struct tm *);
struct tm *nova_gmtime_r(const time_t *, struct tm *);
struct tm *nova_localtime_r(const time_t *, struct tm *);
time_t nova_mktime(struct tm *);
time_t nova_timegm(struct tm *);
char *nova_asctime_r(const struct tm *, char *);
char *nova_ctime_r(const time_t *, char *);
char *nova_strptime(const char *, const char *, struct tm *);
int nova_getopt(int, char *const[], const char *);
int nova_getopt_long(int, char *const[], const char *, const struct option *, int *);
int nova_getopt_long_only(int, char *const[], const char *, const struct option *, int *);
extern char *nova_optarg;
extern int nova_optind, nova_opterr, nova_optopt;
int nova_fnmatch(const char *, const char *, int);
int nova_setenv(const char *, const char *, int);
int nova_unsetenv(const char *);
int nova_putenv(char *);
char *nova_getenv(const char *);
int nova_clearenv(void);
extern char **nova_environ;
/* tests/host_posix.c (compiled against Nova's own headers) */
int nova_posix_tests(long *checks);
struct nova_errno_entry { const char *name; int code; };
extern const struct nova_errno_entry nova_errno_table[];
extern const int nova_errno_count;
#endif
