/* The kernel log from a program: nova_log() / syslog() write through the services protocol (version 4), nova_log_read()
 * and friends read it back for viewers. Without the protocol everything is a silent no-op. */
#include <errno.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>
#include <syslog.h>
#include <nova/log.h>
#include "posix.h"

#define NOSYS 38

static char ident[32];
static int  logmask = 0xFF;                 /* syslog priorities that are written (bit per LOG_* value) */
static int  to_stderr;

/* The service table if it is new enough to hold the function at `off` (+ its size). */
static NovaServices *log_services(size_t off, size_t sz) {
    NovaServices *s = __nova_services();
    return s && s->size >= off + sz ? s : NULL;
}

void nova_log_ident(const char *id) {
    size_t n = 0;
    if (id) for (; id[n] && n < sizeof ident - 1; n++) ident[n] = id[n];
    ident[n] = 0;
}

void nova_vlog(const char *facility, int level, const char *fmt, va_list ap) {
    char msg[NOVA_LOG_TEXT + 40]; int n = 0;
    NovaServices *s = log_services(offsetof(NovaServices, log_write), sizeof s->log_write);
    if (!s || !s->log_write) return;
    if (ident[0]) { n = snprintf(msg, sizeof msg, "%s: ", ident); if (n < 0 || n >= (int)sizeof msg) n = 0; }
    vsnprintf(msg + n, sizeof msg - (size_t)n, fmt, ap);
    s->log_write(facility, level, msg);
}

void nova_log(const char *facility, int level, const char *fmt, ...) {
    va_list ap; va_start(ap, fmt);
    nova_vlog(facility, level, fmt, ap);
    va_end(ap);
}

/* ---- syslog(3) ---- */
void openlog(const char *id, int option, int facility) {
    (void)facility;
    nova_log_ident(id);
    to_stderr = (option & LOG_PERROR) != 0;
}
void closelog(void) { ident[0] = 0; to_stderr = 0; }
int setlogmask(int mask) { int old = logmask; if (mask) logmask = mask; return old; }

static int nova_level_of(int pri) {
    switch (LOG_PRI(pri)) {
    case LOG_EMERG: case LOG_ALERT: case LOG_CRIT: return NOVA_LOG_CRITICAL;
    case LOG_ERR: return NOVA_LOG_ERROR;
    case LOG_WARNING: return NOVA_LOG_WARNING;
    case LOG_NOTICE: case LOG_INFO: return NOVA_LOG_INFO;
    default: return NOVA_LOG_DEBUG;
    }
}

/* Copy fmt, replacing %m by the text of errno (syslog extension). */
static void expand_m(char *out, size_t max, const char *fmt) {
    size_t n = 0;
    for (; *fmt && n + 1 < max; fmt++) {
        if (fmt[0] == '%' && fmt[1] == 'm') {
            const char *e = strerror(errno);
            for (fmt++; *e && n + 2 < max; e++) { if (*e == '%') out[n++] = '%'; out[n++] = *e; }
        } else out[n++] = *fmt;
    }
    out[n] = 0;
}

void vsyslog(int pri, const char *fmt, va_list ap) {
    char f[256];
    if (!(logmask & LOG_MASK(LOG_PRI(pri)))) return;
    expand_m(f, sizeof f, fmt);
    if (to_stderr) { va_list c; va_copy(c, ap); vfprintf(stderr, f, c); fputc('\n', stderr); va_end(c); }
    nova_vlog("app", nova_level_of(pri), f, ap);
}
void syslog(int pri, const char *fmt, ...) {
    va_list ap; va_start(ap, fmt);
    vsyslog(pri, fmt, ap);
    va_end(ap);
}

/* ---- reading and configuring ---- */
int nova_log_read(unsigned long long cursor, NovaLogEntry *buf, unsigned max, unsigned long long *next) {
    NovaServices *s = log_services(offsetof(NovaServices, log_read), sizeof s->log_read);
    if (!s || !s->log_read) return -NOSYS;
    return s->log_read(cursor, buf, max, next);
}
const char *nova_log_facility(unsigned i) {
    NovaServices *s = log_services(offsetof(NovaServices, log_facility), sizeof s->log_facility);
    return s && s->log_facility ? s->log_facility(i) : NULL;
}
int nova_log_get_level(const char *facility) {
    NovaServices *s = log_services(offsetof(NovaServices, log_get_level), sizeof s->log_get_level);
    return s && s->log_get_level ? s->log_get_level(facility) : -NOSYS;
}
int nova_log_set_level(const char *facility, int level) {
    NovaServices *s = log_services(offsetof(NovaServices, log_set_level), sizeof s->log_set_level);
    return s && s->log_set_level ? s->log_set_level(facility, level) : -NOSYS;
}
int nova_log_clear(void) {
    NovaServices *s = log_services(offsetof(NovaServices, log_clear), sizeof s->log_clear);
    if (!s || !s->log_clear) return -NOSYS;
    s->log_clear();
    return 0;
}
const char *nova_log_level_name(int l) {
    static const char *const n[NOVA_LOG_LEVELS] = { "critical", "error", "warning", "info", "debug", "verbose" };
    return l >= 0 && l < NOVA_LOG_LEVELS ? n[l] : "?";
}
char nova_log_level_letter(int l) { return l >= 0 && l < NOVA_LOG_LEVELS ? "CEWIDV"[l] : '?'; }
