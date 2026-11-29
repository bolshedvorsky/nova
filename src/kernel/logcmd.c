/*
 * "log" module: the `log` command (alias `dmesg`) - the shell's window onto the kernel log (klog.c).
 *
 *   log [-n N] [-l level] [-f facility]   show the last N entries (default 20; everything when the output is piped)
 *   log -c                                clear the buffer
 *   log level                             show the thresholds
 *   log level <facility|all|default|file> <level>      change one (all = default + clear every override)
 *   log tail                              show the latest entries, then follow new ones until a key is pressed
 *   log save | save-config                write /nova.log now | write the thresholds into nova.ini
 *   log stats                             buffer fill, lost entries, file state
 */
#include "os.h"
#include "cmd.h"
#include "klog.h"
#include "logfile.h"

#define SHOW_DEFAULT 20
#define BATCH 16

/* printf into the console (through putc16, so pipes and > capture it) */
static void pf(const char *fmt, ...) {
    char b[256];
    __builtin_va_list ap; __builtin_va_start(ap, fmt);
    klog_vformat(b, sizeof b, fmt, ap);
    __builtin_va_end(ap);
    puts_(b);
}

static UINTN level_color(int lvl) {
    switch (lvl) { case KL_CRITICAL: return 0x4F; case KL_ERROR: return 0x0C; case KL_WARNING: return 0x0E;
                   case KL_DEBUG: return 0x0B; case KL_VERBOSE: return 0x08; default: return 0; }
}

static void print_entry(const KLogEntry *e) {
    char line[KLOG_TEXT + 40];
    klog_format_line(e, line, sizeof line);
    UINTN c = level_color(e->lvl);
    if (c) os_color(c);
    puts_(line);
    if (c) os_reset_color();
    putc16('\n');
}

static const char *skip(const char *s) { while (*s == ' ') s++; return s; }
static const char *word(const char *s, char *out, int max) {
    int n = 0; s = skip(s);
    while (*s && *s != ' ') { if (n < max - 1) out[n++] = *s; s++; }
    out[n] = 0; return s;
}
static int seq(const char *a, const char *b) { while (*a && *a == *b) a++, b++; return *a == *b; }
static int number(const char *s, int *v) {
    int n = 0, any = 0;
    for (; *s >= '0' && *s <= '9'; s++) { n = n * 10 + (*s - '0'); any = 1; if (n > 100000) break; }
    if (!any || *s) return 0;
    *v = n; return 1;
}

typedef struct { int n; int minlvl; int fac; } Filter;     /* minlvl: show entries at or below this level */

static int wanted(const KLogEntry *e, const Filter *f) { return e->lvl <= f->minlvl && (f->fac < 0 || e->fac == f->fac); }

/* The last f->n entries that pass the filter, oldest first. Two passes keep the buffer off the stack. */
static void show(const Filter *f) {
    KLogEntry e[BATCH]; u64 cur, next; int match = 0;
    for (cur = klog_oldest(); cur < klog_total(); cur = next) {          /* pass 1: how many match */
        int got = klog_read(cur, e, BATCH, &next);
        for (int i = 0; i < got; i++) if (wanted(&e[i], f)) match++;
    }
    int skipn = match > f->n ? match - f->n : 0;
    for (cur = klog_oldest(); cur < klog_total(); cur = next) {          /* pass 2: print the tail */
        int got = klog_read(cur, e, BATCH, &next);
        for (int i = 0; i < got; i++) if (wanted(&e[i], f)) { if (skipn) skipn--; else print_entry(&e[i]); }
    }
    if (!match) puts_("(no log entries match)\n");
}

static void tail(const Filter *f) {
    show(f);
    puts_("-- following the log; press a key to stop --\n");
    u64 cur = klog_total();
    for (;;) {
        KLogEntry e[BATCH]; u64 next;
        u16 scan; CHAR16 c;
        while (cur < klog_total()) {
            int got = klog_read(cur, e, BATCH, &next);
            for (int i = 0; i < got; i++) if (wanted(&e[i], f)) print_entry(&e[i]);
            cur = next;
        }
        if (os_key_poll(&scan, &c)) break;
        os_sleep(50);
    }
}

static void levels(void) {
    pf("Log thresholds: an entry is kept when its level is at or below the threshold\n");
    pf("(critical error warning info debug verbose).\n");
    pf("  %-8s %s\n", "default", klog_level_name(klog_get_level(KLOG_DEFAULT)));
    for (int i = 0; i < KF_COUNT; i++)
        pf("  %-8s %s%s\n", klog_fac_name(i), klog_level_name(klog_get_level(i)), klog_override(i) == KLOG_INHERIT ? "" : "  (set)");
    pf("  %-8s %-8s (written to /nova.log)\n", "file", klog_level_name(klog_get_level(KLOG_FILE)));
    pf("Change: log level <facility|all|default|file> <level>;  log save-config keeps it in nova.ini.\n");
}

static void set_level(const char *name, const char *lvl) {
    int l = klog_level_id(lvl);
    if (l < 0) { pf("unknown level \"%s\" (critical, error, warning, info, debug, verbose)\n", lvl); return; }
    if (seq(name, "all")) klog_set_all(l);
    else if (seq(name, "default")) klog_set_level(KLOG_DEFAULT, l);
    else if (seq(name, "file")) klog_set_level(KLOG_FILE, l);
    else {
        int f = klog_fac_id(name);
        if (f < 0) { pf("unknown facility \"%s\"; try ", name); for (int i = 0; i < KF_COUNT; i++) pf("%s%s", i ? ", " : "", klog_fac_name(i)); pf(", all\n"); return; }
        klog_set_level(f, l);
    }
    klog_info(KF_SHELL, "log level %s = %s", name, klog_level_name(l));
    pf("%s = %s\n", name, klog_level_name(l));
}

static void stats(void) {
    u64 held = klog_total() - klog_oldest();
    pf("%u of %u entries in the buffer, %u written since boot, %u lost (overwritten or refused)\n",
       (unsigned)held, (unsigned)KLOG_SLOTS, (unsigned)klog_total(), (unsigned)klog_dropped());
    pf("file /nova.log: %s, threshold %s\n", logfile_failed() ? "OFF after a write error (log save retries)" : "on", klog_level_name(klog_get_level(KLOG_FILE)));
}

static void c_log(const char *args) {
    char w[24], v[24]; const char *p = word(args, w, sizeof w);
    Filter f = { 0, KL_VERBOSE, -1 };
    f.n = dos_capturing() ? 1 << 30 : SHOW_DEFAULT;
    if (seq(w, "level")) {
        p = word(p, w, sizeof w); p = word(p, v, sizeof v);
        if (!w[0]) levels(); else if (!v[0]) pf("usage: log level <facility|all|default|file> <level>\n"); else set_level(w, v);
        return;
    }
    if (seq(w, "save")) {
        int n = logfile_save();
        if (n < 0) puts_("could not write /nova.log (no writable disk, or a write error)\n");
        else pf("%d new entries written to /nova.log\n", n);
        return;
    }
    if (seq(w, "save-config")) { puts_(logfile_save_config() ? "log settings saved in nova.ini\n" : "could not write nova.ini\n"); return; }
    if (seq(w, "stats")) { stats(); return; }
    int do_tail = 0, n_given = 0;
    for (p = skip(args); *p; ) {                                   /* words: tail, -n N, -l level, -f facility, -c */
        p = word(p, w, sizeof w);
        if (seq(w, "tail")) do_tail = 1;
        else if (seq(w, "-c")) { klog_clear(); puts_("log cleared\n"); return; }
        else if (seq(w, "-n")) { p = word(p, v, sizeof v); if (!number(v, &f.n)) { puts_("usage: log -n <count>\n"); return; } n_given = 1; }
        else if (seq(w, "-l")) { p = word(p, v, sizeof v); f.minlvl = klog_level_id(v); if (f.minlvl < 0) { pf("unknown level \"%s\"\n", v); return; } }
        else if (seq(w, "-f")) { p = word(p, v, sizeof v); f.fac = klog_fac_id(v); if (f.fac < 0) { pf("unknown facility \"%s\"\n", v); return; } }
        else { pf("usage: log [-n N] [-l level] [-f facility] | -c | tail | level [facility level] | save | save-config | stats\n"); return; }
    }
    if (do_tail && !n_given) f.n = 10;
    if (do_tail) tail(&f); else show(&f);
}

void log_init(void) {
    static const Command cmds[] = {
        { "log",   "System", "log [-n N] [-l lvl] [-f fac] | tail | level | save", "kernel log: show, filter, follow, thresholds, save to /nova.log", c_log },
        { "dmesg", 0, "", "", c_log },
        { 0 }
    };
    cmd_register_all(cmds);
}
