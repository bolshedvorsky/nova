/*
 * The environment: `environ`, getenv/setenv/unsetenv/putenv/clearenv. A program starts with the shell's `set` variables
 * (the kernel hands them over as a "NAME=value\0...\0\0" block, see nova/services.h) plus defaults for PATH, HOME and
 * TMPDIR. Changes affect this program and the children it starts, never the shell.
 * Strings set with setenv are never freed (a few bytes per distinct change).
 */
#include <errno.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include "posix.h"

static char *empty_env[1] = { NULL };
char **environ = empty_env;
static char **owned;                    /* the array environ points to when this file manages it */
static size_t ocap;

static size_t count(void) { size_t n = 0; while (environ && environ[n]) n++; return n; }

/* make environ a private, growable array with room for one more entry */
static int own(void) {
    size_t n = count();
    if (environ == owned && ocap >= n + 2) return 0;
    size_t cap = n + 8;
    char **nv = malloc(cap * sizeof *nv);
    if (!nv) { errno = ENOMEM; return -1; }
    for (size_t i = 0; i < n; i++) nv[i] = environ[i];
    nv[n] = NULL;
    if (owned) free(owned);
    owned = environ = nv; ocap = cap;
    return 0;
}

static size_t find(const char *name, size_t nl) {
    for (size_t i = 0; environ && environ[i]; i++) if (!strncmp(environ[i], name, nl) && environ[i][nl] == '=') return i + 1;
    return 0;
}
static int valid_name(const char *name) { return name && *name && !strchr(name, '='); }

char *getenv(const char *name) {
    if (!name) return NULL;
    size_t i = find(name, strlen(name));
    return i ? strchr(environ[i - 1], '=') + 1 : NULL;
}

int setenv(const char *name, const char *value, int overwrite) {
    if (!valid_name(name) || !value) { errno = EINVAL; return -1; }
    size_t nl = strlen(name), i = find(name, nl);
    if (i && !overwrite) return 0;
    char *s = malloc(nl + strlen(value) + 2);
    if (!s) { errno = ENOMEM; return -1; }
    memcpy(s, name, nl); s[nl] = '=';
    strcpy(s + nl + 1, value);
    if (own() < 0) { free(s); return -1; }
    if (i) { environ[i - 1] = s; return 0; }
    size_t n = count();
    environ[n] = s; environ[n + 1] = NULL;
    return 0;
}

int unsetenv(const char *name) {
    if (!valid_name(name)) { errno = EINVAL; return -1; }
    size_t nl = strlen(name), i;
    while ((i = find(name, nl))) {
        if (own() < 0) return -1;
        for (size_t k = i - 1; environ[k]; k++) environ[k] = environ[k + 1];
    }
    return 0;
}

int putenv(char *string) {
    if (!string) { errno = EINVAL; return -1; }
    char *eq = strchr(string, '=');
    if (!eq) return unsetenv(string);
    if (eq == string) { errno = EINVAL; return -1; }
    size_t i = find(string, (size_t)(eq - string));
    if (own() < 0) return -1;
    if (i) { environ[i - 1] = string; return 0; }
    size_t n = count();
    environ[n] = string; environ[n + 1] = NULL;
    return 0;
}

int clearenv(void) {
    if (own() < 0) return -1;
    environ[0] = NULL;
    return 0;
}

/* crt0: build environ from the kernel's block, then default the variables a POSIX program expects */
void __nova_env_init(const char *block) {
    clearenv();
    while (block && *block) {
        char *copy = strdup(block);
        if (copy) putenv(copy);
        block += strlen(block) + 1;
    }
    if (!getenv("PATH")) setenv("PATH", "/bin:/", 1);
    if (!getenv("HOME")) setenv("HOME", "/root", 1);
    if (!getenv("TMPDIR")) setenv("TMPDIR", "/", 1);
    setenv("PWD", __nova_cwd, 1);
}

/* environ (or envp) -> "NAME=value\0...\0\0"; NULL if it does not fit */
char *__nova_env_block(char *buf, size_t max, char *const *envp) {
    size_t n = 0;
    if (!envp) envp = environ;
    for (size_t i = 0; envp && envp[i]; i++) {
        size_t l = strlen(envp[i]);
        if (n + l + 2 > max) return NULL;
        memcpy(buf + n, envp[i], l + 1);
        n += l + 1;
    }
    if (n + 1 > max) return NULL;
    buf[n] = 0;
    return buf;
}
