/*
 * klog core: formatter, ring buffer, thresholds, cursors, nova.ini keys. See klog.h. No allocation, no firmware calls,
 * no libc: the file sink (logfile.c) and the `log` command (logcmd.c) are separate so this file can be tested on the host
 * and used from any context.
 *
 * Concurrency: the only concurrent writer is a firmware callback running at a raised TPL on the same CPU while the main
 * code is inside klog_write. A `busy` flag serialises them: a writer that finds it set drops its entry and counts it
 * (never spins, never blocks). Readers copy an entry and re-check its sequence number, so a slot overwritten during the
 * copy is detected and skipped.
 */
#include "klog.h"

static const char *const fac_names[KF_COUNT] = {
#define X(id, name) name,
    KLOG_FACILITIES(X)
#undef X
};
static const char *const level_names[KL_LEVELS] = { "critical", "error", "warning", "info", "debug", "verbose" };
static const char level_letters[KL_LEVELS + 1] = "CEWIDV";

u8 klog_eff[KF_COUNT];                      /* effective thresholds */
static u8 over[KF_COUNT];                   /* per-facility overrides (KLOG_INHERIT = none) */
static u8 deflevel = KL_INFO;               /* global default */
static u8 filelevel = KL_INFO;              /* what the file sink writes */

static KLogEntry ring[KLOG_SLOTS];
static volatile u64 total;                  /* entries ever committed; ring slot = seq % KLOG_SLOTS */
static u64 floor_seq;                       /* `log -c`: entries below this are hidden */
static volatile u64 busy_drops;
static volatile int busy;
static u64 (*clock_fn)(void);
static u64 origin_ms;
static void (*sink)(void);
static int in_flush;
volatile int klog_atomic;

/* ---- small helpers ---- */
static int lower(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }
static int ieq(const char *a, const char *b) { while (*a && lower(*a) == lower(*b)) a++, b++; return *a == 0 && *b == 0; }

/* ---- formatter ---- */
typedef struct { char *p, *end; } Out;
static void put(Out *o, char c) { if (o->p < o->end) *o->p++ = c; }

/* digits of v in `base`, padded to `width` with `pad` (after the sign) or with spaces on the right when left-aligned */
static void put_num(Out *o, u64 v, int base, int upper, int neg, int width, char pad, int left) {
    char t[24]; int n = 0;
    do { int d = (int)(v % (u64)base); t[n++] = (char)(d < 10 ? '0' + d : (upper ? 'A' : 'a') + d - 10); v /= (u64)base; } while (v);
    int len = n + (neg ? 1 : 0);
    if (neg && (pad == '0' || left)) put(o, '-');
    for (int i = len; !left && i < width; i++) put(o, pad);
    if (neg && pad != '0' && !left) put(o, '-');
    while (n) put(o, t[--n]);
    for (int i = len; left && i < width; i++) put(o, ' ');
}

int klog_vformat(char *out, int max, const char *fmt, __builtin_va_list ap) {
    Out o = { out, out + (max > 0 ? max - 1 : 0) };
    if (max <= 0) return 0;
    for (; *fmt; fmt++) {
        if (*fmt != '%') { put(&o, *fmt); continue; }
        fmt++;
        int left = 0, width = 0, prec = -1, lng = 0; char pad = ' ';
        for (; *fmt == '-' || *fmt == '0'; fmt++) { if (*fmt == '-') left = 1; else pad = '0'; }
        if (*fmt == '*') { width = __builtin_va_arg(ap, int); if (width < 0) { left = 1; width = -width; } fmt++; }
        else while (*fmt >= '0' && *fmt <= '9') width = width * 10 + (*fmt++ - '0');
        if (*fmt == '.') {
            fmt++; prec = 0;
            if (*fmt == '*') { prec = __builtin_va_arg(ap, int); fmt++; }
            else while (*fmt >= '0' && *fmt <= '9') prec = prec * 10 + (*fmt++ - '0');
        }
        for (; *fmt == 'l' || *fmt == 'z' || *fmt == 'h'; fmt++) if (*fmt == 'l' || *fmt == 'z') lng++;
        switch (*fmt) {
        case 0: goto done;
        case '%': put(&o, '%'); break;
        case 'c': put(&o, (char)__builtin_va_arg(ap, int)); break;
        case 's': {
            const char *s = __builtin_va_arg(ap, const char *); int n = 0;
            if (!s) s = "(null)";
            while (s[n] && (prec < 0 || n < prec)) n++;
            for (int i = n; !left && i < width; i++) put(&o, ' ');
            for (int i = 0; i < n; i++) put(&o, s[i]);
            for (int i = n; left && i < width; i++) put(&o, ' ');
            break; }
        case 'd': case 'i': {
            long long v = lng ? __builtin_va_arg(ap, long long) : (long long)__builtin_va_arg(ap, int);
            int neg = v < 0; u64 m = neg ? (u64)0 - (u64)v : (u64)v;
            put_num(&o, m, 10, 0, neg, width, pad, left); break; }
        case 'u': case 'x': case 'X': {
            u64 v = lng ? __builtin_va_arg(ap, u64) : (u64)__builtin_va_arg(ap, unsigned);
            put_num(&o, v, *fmt == 'u' ? 10 : 16, *fmt == 'X', 0, width, pad, left); break; }
        case 'p': {
            u64 v = (u64)(UINTN)__builtin_va_arg(ap, void *);
            put(&o, '0'); put(&o, 'x'); put_num(&o, v, 16, 0, 0, width > 2 ? width - 2 : 0, '0', 0); break; }
        default: put(&o, '%'); put(&o, *fmt); break;       /* unknown conversion: show it, consume nothing */
        }
    }
done:
    *o.p = 0;
    return (int)(o.p - out);
}

int klog_fmt(char *out, int max, const char *fmt, ...) {
    __builtin_va_list ap; __builtin_va_start(ap, fmt);
    int n = klog_vformat(out, max, fmt, ap);
    __builtin_va_end(ap);
    return n;
}

/* ---- names ---- */
const char *klog_fac_name(int f) { return (unsigned)f < KF_COUNT ? fac_names[f] : NULL; }
int klog_fac_id(const char *name) { for (int i = 0; i < KF_COUNT; i++) if (ieq(fac_names[i], name)) return i; return -1; }
const char *klog_level_name(int l) { return (unsigned)l < KL_LEVELS ? level_names[l] : "?"; }
char klog_level_letter(int l) { return (unsigned)l < KL_LEVELS ? level_letters[l] : '?'; }
int klog_level_id(const char *name) {
    int hit = -1;
    if (!name || !*name) return -1;
    if (name[0] >= '0' && name[0] <= '5' && !name[1]) return name[0] - '0';
    for (int i = 0; i < KL_LEVELS; i++) {
        if (ieq(level_names[i], name)) return i;
        int k = 0; while (name[k] && lower(name[k]) == level_names[i][k]) k++;
        if (!name[k]) hit = hit == -1 ? i : -2;           /* a prefix ("warn", "crit"); ambiguous ones stay -2 */
    }
    return hit >= 0 ? hit : -1;
}

/* ---- thresholds ---- */
static void recompute(void) { for (int i = 0; i < KF_COUNT; i++) klog_eff[i] = over[i] == KLOG_INHERIT ? deflevel : over[i]; }
int klog_get_level(int fac) {
    if (fac == KLOG_DEFAULT) return deflevel;
    if (fac == KLOG_FILE) return filelevel;
    return (unsigned)fac < KF_COUNT ? klog_eff[fac] : -1;
}
int klog_override(int fac) { return (unsigned)fac < KF_COUNT ? over[fac] : KLOG_INHERIT; }
int klog_set_level(int fac, int lvl) {
    if (lvl != KLOG_INHERIT && (lvl < 0 || lvl >= KL_LEVELS)) return 0;
    if (fac == KLOG_FILE || fac == KLOG_DEFAULT) {
        if (lvl == KLOG_INHERIT) return 0;
        if (fac == KLOG_FILE) filelevel = (u8)lvl; else { deflevel = (u8)lvl; recompute(); }
        return 1;
    }
    if ((unsigned)fac >= KF_COUNT) return 0;
    over[fac] = (u8)lvl; recompute(); return 1;
}
void klog_set_all(int lvl) {
    if (lvl < 0 || lvl >= KL_LEVELS) return;
    deflevel = (u8)lvl;
    for (int i = 0; i < KF_COUNT; i++) over[i] = KLOG_INHERIT;
    recompute();
}

/* ---- the ring ---- */
void klog_set_clock(u64 (*fn)(void)) { clock_fn = fn; origin_ms = fn ? fn() : 0; }
void klog_set_sink(void (*fn)(void)) { sink = fn; }

void klog_init(u64 (*clock_ms)(void)) {
    for (int i = 0; i < KF_COUNT; i++) over[i] = KLOG_INHERIT;
    deflevel = filelevel = KL_INFO; recompute();
    total = 0; floor_seq = 0; busy_drops = 0; busy = 0; in_flush = 0; sink = NULL; klog_atomic = 0;
    for (int i = 0; i < KLOG_SLOTS; i++) ring[i].seq = ~(u64)0;
    klog_set_clock(clock_ms);
}

u64 klog_total(void) { return total; }
u64 klog_oldest(void) { u64 o = total > KLOG_SLOTS ? total - KLOG_SLOTS : 0; return o < floor_seq ? floor_seq : o; }
u64 klog_dropped(void) { return (total > KLOG_SLOTS ? total - KLOG_SLOTS : 0) + busy_drops; }
void klog_clear(void) { floor_seq = total; }

void klog_write(int fac, int lvl, const char *msg) {
    if ((unsigned)fac >= KF_COUNT || lvl < 0 || lvl >= KL_LEVELS) return;
    u64 now = clock_fn ? clock_fn() - origin_ms : 0;
    if (__atomic_exchange_n(&busy, 1, __ATOMIC_ACQUIRE)) { busy_drops++; return; }      /* interrupted a writer: never wait */
    u64 seq = total; KLogEntry *e = &ring[seq % KLOG_SLOTS];
    e->seq = ~(u64)0;                                     /* readers skip a slot that is being rewritten */
    e->ms = (u32)now; e->fac = (u8)fac; e->lvl = (u8)lvl;
    int n = 0;
    for (; msg[n] && n < KLOG_TEXT - 1; n++) e->text[n] = (u8)msg[n] >= 32 && msg[n] != 127 ? msg[n] : ' ';
    e->text[n] = 0; e->len = (u16)n;
    __atomic_thread_fence(__ATOMIC_RELEASE);
    e->seq = seq; total = seq + 1;
    __atomic_store_n(&busy, 0, __ATOMIC_RELEASE);
    if (lvl <= KL_ERROR && !klog_atomic && !in_flush && sink) klog_flush();   /* errors reach the disk now, except inside firmware callbacks */
}

void klog_vemit(int fac, int lvl, const char *fmt, __builtin_va_list ap) {
    char buf[KLOG_TEXT];
    klog_vformat(buf, sizeof buf, fmt, ap);
    klog_write(fac, lvl, buf);
}
void klog_emit(int fac, int lvl, const char *fmt, ...) {
    __builtin_va_list ap; __builtin_va_start(ap, fmt);
    klog_vemit(fac, lvl, fmt, ap);
    __builtin_va_end(ap);
}

int klog_read(u64 cursor, KLogEntry *out, int max, u64 *next) {
    int n = 0; u64 seq = cursor, end = total, old = klog_oldest();
    if (seq < old) seq = old;                             /* what we missed was overwritten: continue at the oldest */
    for (; seq < end && n < max; seq++) {
        const KLogEntry *e = &ring[seq % KLOG_SLOTS];
        if (e->seq != seq) continue;                      /* being rewritten right now */
        out[n] = *e;
        if (out[n].seq != seq) continue;                  /* replaced while copying */
        n++;
    }
    if (next) *next = seq;
    return n;
}

void klog_flush(void) {
    if (!sink || in_flush) return;
    in_flush = 1;
    sink();
    in_flush = 0;
}

/* "[   12.345] I disk     text" */
int klog_format_line(const KLogEntry *e, char *out, int max) {
    const char *fn = klog_fac_name(e->fac);
    return klog_fmt(out, max, "[%5u.%03u] %c %-8s %s", e->ms / 1000, e->ms % 1000, klog_level_letter(e->lvl), fn ? fn : "?", e->text);
}

/* ---- nova.ini keys: loglevel=, logfile=, log.<facility>= ---- */
static int starts(const char *s, const char *p) { while (*p && *s == *p) s++, p++; return *p == 0; }

/* Which setting does the line name? Returns 1 and the target (fac id, KLOG_DEFAULT or KLOG_FILE) and the value text. */
static int parse_key(const char *p, const char *e, int *target, char *val, int vmax) {
    int t;
    const char *v = p;
    while (v < e && *v != '=') v++;
    if (v >= e) return 0;
    char key[24]; int kn = 0;
    for (const char *q = p; q < v && kn < 23; q++) key[kn++] = (char)lower(*q);
    while (kn && key[kn - 1] == ' ') kn--;                  /* "log.gui = verbose" */
    key[kn] = 0;
    if (starts(key, "loglevel") && !key[8]) t = KLOG_DEFAULT;
    else if (starts(key, "logfile") && !key[7]) t = KLOG_FILE;
    else if (starts(key, "log.") && (t = klog_fac_id(key + 4)) >= 0) { }
    else return 0;
    v++;
    int n = 0;
    while (v < e && *v == ' ') v++;
    while (v < e && *v != ' ' && n < vmax - 1) val[n++] = *v++;
    val[n] = 0;
    *target = t;
    return 1;
}

int klog_config_apply(const char *text, UINTN len) {
    const char *p = text, *end = text + len; int found = 0;
    while (p < end) {
        const char *e = p; while (e < end && *e != '\n' && *e != '\r') e++;
        int t; char val[16];
        if (parse_key(p, e, &t, val, sizeof val)) {
            int lv = klog_level_id(val);
            if (lv >= 0 && klog_set_level(t, lv)) found++;
        }
        p = e; while (p < end && (*p == '\n' || *p == '\r')) p++;
    }
    return found;
}

UINTN klog_config_rewrite(const char *old, UINTN oldlen, char *out, UINTN max) {
    UINTN n = 0; const char *p = old, *end = old + oldlen;
    while (p < end) {                                      /* keep every line that is not one of ours */
        const char *e = p; while (e < end && *e != '\n' && *e != '\r') e++;
        int t; char val[16];
        if (e > p && !parse_key(p, e, &t, val, sizeof val) && n + (UINTN)(e - p) + 1 < max) { for (const char *q = p; q < e; q++) out[n++] = *q; out[n++] = '\n'; }
        p = e; while (p < end && (*p == '\n' || *p == '\r')) p++;
    }
    char line[48];
    if (klog_get_level(KLOG_DEFAULT) != KL_INFO) { int k = klog_fmt(line, sizeof line, "loglevel=%s\n", klog_level_name(klog_get_level(KLOG_DEFAULT))); if (n + (UINTN)k < max) for (int i = 0; i < k; i++) out[n++] = line[i]; }
    if (klog_get_level(KLOG_FILE) != KL_INFO) { int k = klog_fmt(line, sizeof line, "logfile=%s\n", klog_level_name(klog_get_level(KLOG_FILE))); if (n + (UINTN)k < max) for (int i = 0; i < k; i++) out[n++] = line[i]; }
    for (int f = 0; f < KF_COUNT; f++) {
        if (klog_override(f) == KLOG_INHERIT) continue;
        int k = klog_fmt(line, sizeof line, "log.%s=%s\n", klog_fac_name(f), klog_level_name(klog_override(f)));
        if (n + (UINTN)k < max) for (int i = 0; i < k; i++) out[n++] = line[i];
    }
    if (n < max) out[n] = 0;
    return n;
}
