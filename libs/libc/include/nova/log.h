/*
 * nova/log.h - writing to and reading from the Nova kernel log (see docs/ARCHITECTURE.md, "Logging").
 *
 * The kernel keeps one ring buffer of structured entries {time, facility, level, text}. Programs add to it through the
 * services protocol (version 4); everything here quietly does nothing when the kernel is older or the protocol is absent.
 *
 *     NLOG_INFO("opened %s (%d bytes)", path, n);          // facility "app", prefixed with the program's name
 *     nova_log("disk", NOVA_LOG_WARNING, "slow write");    // another facility ("kernel" "disk" "fs" "exec" "shell"
 *                                                          //   "display" "input" "gui" "posix" "app")
 *
 * Levels run from most to least severe: critical 0, error 1, warning 2, info 3, debug 4, verbose 5. The kernel drops
 * what is above the facility's threshold (default info); `log level app debug` on the shell changes it.
 * syslog(3) (<syslog.h>) is the same thing under its POSIX names. Reading (for log viewers) is nova_log_read().
 */
#ifndef NOVA_LOG_H
#define NOVA_LOG_H
#include <stdarg.h>
#include <nova/services.h>

enum { NOVA_LOG_CRITICAL = 0, NOVA_LOG_ERROR, NOVA_LOG_WARNING, NOVA_LOG_INFO, NOVA_LOG_DEBUG, NOVA_LOG_VERBOSE, NOVA_LOG_LEVELS };

/* Write a message (printf style; cut after about 110 characters). facility NULL = "app". */
#ifdef __cplusplus
extern "C" {
#endif
void nova_log(const char *facility, int level, const char *fmt, ...);
void nova_vlog(const char *facility, int level, const char *fmt, va_list ap);
/* The name put in front of every message of this program ("cc: ..."); default: none. openlog() sets it as well. */
void nova_log_ident(const char *ident);

#define NLOG_CRITICAL(...) nova_log("app", NOVA_LOG_CRITICAL, __VA_ARGS__)
#define NLOG_ERROR(...)    nova_log("app", NOVA_LOG_ERROR, __VA_ARGS__)
#define NLOG_WARNING(...)  nova_log("app", NOVA_LOG_WARNING, __VA_ARGS__)
#define NLOG_INFO(...)     nova_log("app", NOVA_LOG_INFO, __VA_ARGS__)
#define NLOG_DEBUG(...)    nova_log("app", NOVA_LOG_DEBUG, __VA_ARGS__)
#define NLOG_VERBOSE(...)  nova_log("app", NOVA_LOG_VERBOSE, __VA_ARGS__)

/* Reading and configuring (log viewers). All return -ENOSYS (-38) when the kernel has no log service. */
int         nova_log_read(unsigned long long cursor, NovaLogEntry *buf, unsigned max, unsigned long long *next);
const char *nova_log_facility(unsigned index);            /* name of facility `index` (the entries' `facility` field); NULL past the end */
int         nova_log_get_level(const char *facility);     /* NULL = the default; the level, or -EINVAL */
int         nova_log_set_level(const char *facility, int level);   /* "all" = default and clear every facility's own setting */
int         nova_log_clear(void);                         /* forget every entry; 0, or -ENOSYS */
const char *nova_log_level_name(int level);               /* "critical" .. "verbose" */
char        nova_log_level_letter(int level);             /* 'C' 'E' 'W' 'I' 'D' 'V' */
#ifdef __cplusplus
}
#endif
#endif
