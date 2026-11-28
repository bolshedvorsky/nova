/* Temporary files and names (mkstemp, mkdtemp, tmpfile, tmpnam, tempnam) and the small random generators POSIX adds. */
#include <errno.h>
#include <fcntl.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>
#include "file.h"

static unsigned long long rng_state;
static unsigned next_rand(void) {                                /* xorshift64*, seeded from the clock on first use */
    if (!rng_state) { struct timespec ts; clock_gettime(CLOCK_MONOTONIC, &ts); rng_state = 0x9E3779B97F4A7C15ULL ^ (unsigned long long)ts.tv_nsec ^ ((unsigned long long)ts.tv_sec << 20); }
    rng_state ^= rng_state >> 12; rng_state ^= rng_state << 25; rng_state ^= rng_state >> 27;
    return (unsigned)((rng_state * 0x2545F4914F6CDD1DULL) >> 33);
}
long random(void) { return (long)(next_rand() & 0x7fffffff); }
void srandom(unsigned seed) { rng_state = seed ? ((unsigned long long)seed << 1) | 1 : 0; }
int rand_r(unsigned *seed) {
    unsigned s = *seed * 1103515245u + 12345u;
    *seed = s;
    return (int)((s >> 16) & 0x7fff);
}

/* replace the trailing XXXXXX of tmpl; returns the start of the X's or NULL (EINVAL) */
static char *x_part(char *tmpl) {
    size_t l = tmpl ? strlen(tmpl) : 0;
    if (l < 6 || strcmp(tmpl + l - 6, "XXXXXX")) { errno = EINVAL; return NULL; }
    return tmpl + l - 6;
}
static void fill_x(char *x) {
    static const char set[] = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    for (int i = 0; i < 6; i++) x[i] = set[next_rand() % 62];
}

int mkstemp(char *tmpl) {
    char *x = x_part(tmpl);
    if (!x) return -1;
    for (int tries = 0; tries < 100; tries++) {
        fill_x(x);
        int fd = open(tmpl, O_RDWR | O_CREAT | O_EXCL, 0600);
        if (fd >= 0 || errno != EEXIST) return fd;
    }
    errno = EEXIST;
    return -1;
}
char *mkdtemp(char *tmpl) {
    char *x = x_part(tmpl);
    if (!x) return NULL;
    for (int tries = 0; tries < 100; tries++) {
        fill_x(x);
        if (mkdir(tmpl, 0700) == 0) return tmpl;
        if (errno != EEXIST) return NULL;
    }
    errno = EEXIST;
    return NULL;
}

static const char *tmpdir(void) { const char *d = getenv("TMPDIR"); return d && *d ? d : "/"; }

char *tmpnam(char *buf) {
    static char sbuf[L_tmpnam];
    char name[L_tmpnam];
    if (!buf) buf = sbuf;
    for (int tries = 0; tries < 100; tries++) {
        strcpy(name, "/tmpXXXXXX");
        fill_x(name + 4);
        if (access(name, F_OK) < 0 && errno == ENOENT) { strcpy(buf, name); return buf; }
    }
    return NULL;
}
char *tempnam(const char *dir, const char *prefix) {
    const char *d = dir && *dir ? dir : tmpdir();
    size_t l = strlen(d) + (prefix ? strlen(prefix) : 0) + 9;
    char *name = malloc(l);
    if (!name) { errno = ENOMEM; return NULL; }
    for (int tries = 0; tries < 100; tries++) {
        snprintf(name, l, "%s%s%sXXXXXX", d, d[strlen(d) - 1] == '/' ? "" : "/", prefix ? prefix : "");
        fill_x(name + strlen(name) - 6);
        if (access(name, F_OK) < 0 && errno == ENOENT) return name;
    }
    free(name);
    return NULL;
}

FILE *tmpfile(void) {
    const char *d = tmpdir();
    char *name = malloc(strlen(d) + 20);
    if (!name) { errno = ENOMEM; return NULL; }
    snprintf(name, strlen(d) + 20, "%s%snovatmpXXXXXX", d, d[strlen(d) - 1] == '/' ? "" : "/");
    int fd = mkstemp(name);
    if (fd < 0) { free(name); return NULL; }
    FILE *f = fdopen(fd, "w+");
    if (!f) { int e = errno; close(fd); unlink(name); free(name); errno = e; return NULL; }
    f->tmpname = name;                                          /* FAT cannot unlink an open file: removed at fclose / exit */
    return f;
}
