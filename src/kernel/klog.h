/*
 * klog - the kernel's logging core. Producers (kernel code, programs through the services protocol) write structured
 * entries {time, facility, level, text} into one fixed-size RAM ring buffer; consumers (the `log` command, the viewers,
 * the /nova.log file sink) read them back with cursors. Nothing here allocates or calls the firmware, so it is usable
 * from the earliest boot code and from firmware callbacks at a raised TPL (see tab_callback in kernel.c).
 *
 *   klog(KF_DISK, KL_INFO, "loaded %d files", n);      // filtered out = no formatting, no argument evaluation
 *
 * Adding a facility = one line in KLOG_FACILITIES below (id, name). Levels run from most to least severe.
 */
#ifndef KLOG_H
#define KLOG_H
#include "os.h"

enum { KL_CRITICAL = 0, KL_ERROR, KL_WARNING, KL_INFO, KL_DEBUG, KL_VERBOSE, KL_LEVELS };

/* The facility table: X(identifier suffix, "name"). Each one is a separate log with its own threshold. */
#define KLOG_FACILITIES(X) \
    X(KERNEL,  "kernel")   /* boot, memory */ \
    X(DISK,    "disk")     /* FAT load / rescan / write */ \
    X(FS,      "fs")       /* the RAM file store */ \
    X(EXEC,    "exec")     /* program start/exit, spawn, run_command */ \
    X(SHELL,   "shell")    /* the command interpreter */ \
    X(DISPLAY, "display")  /* graphics modes, GOP */ \
    X(INPUT,   "input")    /* keyboard, USB tablet, pointer */ \
    X(GUI,     "gui")      /* the window service and its clients */ \
    X(POSIX,   "posix")    /* services protocol / libc layer */ \
    X(APP,     "app")      /* messages from programs (syslog, nova_log) */

enum {
#define X(id, name) KF_##id,
    KLOG_FACILITIES(X)
#undef X
    KF_COUNT
};

#define KLOG_TEXT  112                 /* characters kept per entry (longer messages are cut) */
#define KLOG_SLOTS 1024                /* ring capacity: KLOG_SLOTS * 128 bytes = 128 KiB */

/* One log record: exactly 128 bytes. Identical layout to NovaLogEntry in nova/services.h. */
typedef struct { u64 seq; u32 ms; u8 fac, lvl; u16 len; char text[KLOG_TEXT]; } KLogEntry;

extern u8 klog_eff[KF_COUNT];          /* effective threshold per facility (read by klog_on) */

/* Is a message of this level wanted? Cheap: one table lookup. */
static inline int klog_on(int fac, int lvl) { return (unsigned)fac < KF_COUNT && lvl <= (int)klog_eff[fac]; }

void klog_vemit(int fac, int lvl, const char *fmt, __builtin_va_list ap);
void klog_emit(int fac, int lvl, const char *fmt, ...);
void klog_write(int fac, int lvl, const char *msg);          /* a message that is already formatted */
#define klog(fac, lvl, ...) do { if (klog_on((fac), (lvl))) klog_emit((fac), (lvl), __VA_ARGS__); } while (0)
#define klog_crit(fac, ...)  klog(fac, KL_CRITICAL, __VA_ARGS__)
#define klog_err(fac, ...)   klog(fac, KL_ERROR, __VA_ARGS__)
#define klog_warn(fac, ...)  klog(fac, KL_WARNING, __VA_ARGS__)
#define klog_info(fac, ...)  klog(fac, KL_INFO, __VA_ARGS__)
#define klog_debug(fac, ...) klog(fac, KL_DEBUG, __VA_ARGS__)
#define klog_verb(fac, ...)  klog(fac, KL_VERBOSE, __VA_ARGS__)

/* printf-style formatter (%s %d %u %x %X %c %p %% with l/ll/z, width, 0-padding, '-'): returns the length (<= max-1). */
int  klog_vformat(char *out, int max, const char *fmt, __builtin_va_list ap);

void klog_init(u64 (*clock_ms)(void));                       /* start: time zero is now; thresholds reset to the defaults */
void klog_set_clock(u64 (*clock_ms)(void));

/* names */
const char *klog_fac_name(int fac);                          /* NULL if out of range */
int         klog_fac_id(const char *name);                   /* -1 if unknown (case-insensitive) */
const char *klog_level_name(int lvl);
char        klog_level_letter(int lvl);
int         klog_level_id(const char *name);                 /* name, unambiguous prefix or digit 0..5; -1 if unknown */

/* thresholds. fac == KLOG_DEFAULT is the global default; KLOG_FILE the level written to /nova.log. */
#define KLOG_DEFAULT (-1)
#define KLOG_FILE    (-2)
#define KLOG_INHERIT 0xFF
int  klog_get_level(int fac);                                /* the effective level (KLOG_INHERIT-free); -1 if bad fac */
int  klog_override(int fac);                                 /* the facility's own setting, or KLOG_INHERIT */
int  klog_set_level(int fac, int lvl);                       /* lvl KLOG_INHERIT clears an override; 1 ok, 0 bad args */
void klog_set_all(int lvl);                                  /* default := lvl and every override cleared */

/* reading: cursors are sequence numbers (entry n is the n-th ever written) */
u64  klog_total(void);                                       /* entries ever written = the next sequence number */
u64  klog_oldest(void);                                      /* first sequence number still readable */
u64  klog_dropped(void);                                     /* entries lost: overwritten, cleared, or refused when busy */
int  klog_read(u64 cursor, KLogEntry *out, int max, u64 *next);   /* copies up to max entries >= cursor; *next = new cursor */
void klog_clear(void);                                       /* forget everything written so far */
int  klog_format_line(const KLogEntry *e, char *out, int max);     /* "[   12.345] I disk     text" (no newline) */

/* sinks: klog_flush() runs the registered sink (the /nova.log writer) at a safe point; never call it from a callback */
void klog_set_sink(void (*flush)(void));
void klog_flush(void);
extern volatile int klog_atomic;                             /* > 0 while firmware-callback code runs: no immediate flush */
int  klog_fmt(char *out, int max, const char *fmt, ...);     /* snprintf with klog_vformat's conversions */

/* nova.ini: `loglevel=`, `logfile=`, `log.<facility>=` lines */
int   klog_config_apply(const char *text, UINTN len);        /* returns the number of recognised keys */
UINTN klog_config_rewrite(const char *old, UINTN oldlen, char *out, UINTN max);   /* old text minus log keys, plus the current settings */
#endif
