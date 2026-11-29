/*
 * Host test of the libc side of logging (libs/libc/src/log.c): nova_log(), the NLOG_* macros, syslog(3) with its priority
 * mapping, setlogmask, the program-name prefix, %m, and the reading helpers' behaviour against an old kernel (no log
 * functions: everything is a no-op / -ENOSYS). log.c is compiled natively against a fake services table that records what
 * the program writes. Exit status 0 = all checks passed.
 */
#include <stdio.h>
#include <string.h>
#include <errno.h>
#include <stddef.h>
#include <syslog.h>
#include <nova/log.h>

/* ---- the fake kernel ---- */
static NovaServices fake;
static int use_fake;
static char wrote_fac[16], wrote_msg[200]; static int wrote_level, writes;
NovaServices *__nova_services(void) { return use_fake ? &fake : NULL; }

static int f_write(const char *fac, int level, const char *msg) {
    snprintf(wrote_fac, sizeof wrote_fac, "%s", fac ? fac : "(null)"); snprintf(wrote_msg, sizeof wrote_msg, "%s", msg); wrote_level = level; writes++; return 0;
}
static int f_read(unsigned long long cur, NovaLogEntry *b, unsigned max, unsigned long long *next) {
    (void)max; memset(b, 0, sizeof *b); b->seq = cur; snprintf(b->text, sizeof b->text, "entry %llu", cur); b->len = (unsigned short)strlen(b->text);
    if (next) *next = cur + 1;
    return 1;
}
static int f_get(const char *fac) { return fac && !strcmp(fac, "disk") ? 4 : 3; }
static int f_set(const char *fac, int lvl) { return fac && !strcmp(fac, "bad") ? -22 : lvl; }
static int cleared;
static void f_clear(void) { cleared++; }
static const char *f_facility(unsigned i) { static const char *n[] = { "kernel", "disk" }; return i < 2 ? n[i] : NULL; }

static int fails;
#define CHECK(c) do { if (!(c)) { fails++; printf("FAIL line %d: %s\n", __LINE__, #c); } } while (0)

static void expect(int level, const char *msg) {
    CHECK(writes == 1 && wrote_level == level && !strcmp(wrote_fac, "app") && !strcmp(wrote_msg, msg));
    if (writes != 1 || wrote_level != level || strcmp(wrote_msg, msg)) printf("   got level %d [%s] writes %d, wanted level %d [%s]\n", wrote_level, wrote_msg, writes, level, msg);
    writes = 0;
}

int main(void) {
    fake.version = NOVA_SERVICES_VERSION; fake.size = sizeof fake;
    fake.log_write = f_write; fake.log_read = f_read; fake.log_get_level = f_get; fake.log_set_level = f_set; fake.log_facility = f_facility; fake.log_clear = f_clear;
    use_fake = 1;

    nova_log("disk", NOVA_LOG_WARNING, "slow write: %d ms", 250);
    CHECK(writes == 1 && !strcmp(wrote_fac, "disk") && wrote_level == 2 && !strcmp(wrote_msg, "slow write: 250 ms")); writes = 0;
    NLOG_CRITICAL("c%d", 0); expect(0, "c0");
    NLOG_ERROR("e"); expect(1, "e");
    NLOG_WARNING("w"); expect(2, "w");
    NLOG_INFO("i %s", "x"); expect(3, "i x");
    NLOG_DEBUG("d"); expect(4, "d");
    NLOG_VERBOSE("v"); expect(5, "v");
    nova_log(NULL, NOVA_LOG_INFO, "no facility"); CHECK(!strcmp(wrote_fac, "(null)")); writes = 0;     /* the kernel maps NULL to "app" */

    nova_log_ident("cc");                                              /* the program's name goes in front */
    NLOG_INFO("compiled %s", "a.c"); expect(3, "cc: compiled a.c");

    /* syslog(3): priority mapping */
    syslog(LOG_EMERG, "m"); expect(0, "cc: m");
    syslog(LOG_ALERT, "m"); expect(0, "cc: m");
    syslog(LOG_CRIT, "m"); expect(0, "cc: m");
    syslog(LOG_ERR, "m"); expect(1, "cc: m");
    syslog(LOG_WARNING, "m"); expect(2, "cc: m");
    syslog(LOG_NOTICE, "m"); expect(3, "cc: m");
    syslog(LOG_INFO, "m"); expect(3, "cc: m");
    syslog(LOG_DEBUG, "m"); expect(4, "cc: m");
    syslog(LOG_USER | LOG_ERR, "with facility %d", 5); expect(1, "cc: with facility 5");     /* the facility bits are ignored */
    openlog("editor", LOG_PID, LOG_USER);
    syslog(LOG_INFO, "opened"); expect(3, "editor: opened");
    errno = ENOENT; syslog(LOG_ERR, "open failed: %m (100%%)"); CHECK(strstr(wrote_msg, "open failed: ") && strstr(wrote_msg, "(100%)") && !strstr(wrote_msg, "%m")); writes = 0;
    int old = setlogmask(LOG_UPTO(LOG_WARNING));                      /* only critical..warning pass */
    CHECK(old == 0xFF);
    syslog(LOG_INFO, "hidden"); syslog(LOG_DEBUG, "hidden"); CHECK(writes == 0);
    syslog(LOG_ERR, "shown"); CHECK(writes == 1); writes = 0;
    CHECK(setlogmask(0) == LOG_UPTO(LOG_WARNING));                    /* 0 only queries */
    setlogmask(LOG_MASK(LOG_DEBUG)); syslog(LOG_ERR, "x"); CHECK(writes == 0); syslog(LOG_DEBUG, "only"); CHECK(writes == 1); writes = 0;
    setlogmask(0xFF);
    closelog(); NLOG_INFO("after close"); expect(3, "after close");   /* closelog drops the name */

    /* a long message is cut by the formatter's buffer, never overflows */
    char big[400]; memset(big, 'z', 399); big[399] = 0;
    NLOG_INFO("%s", big); CHECK(writes == 1 && strlen(wrote_msg) < 160); writes = 0;

    /* reading */
    NovaLogEntry e[2]; unsigned long long next = 0;
    CHECK(nova_log_read(7, e, 2, &next) == 1 && next == 8 && !strcmp(e[0].text, "entry 7"));
    CHECK(!strcmp(nova_log_facility(1), "disk") && nova_log_facility(5) == NULL);
    CHECK(nova_log_get_level("disk") == 4 && nova_log_get_level(NULL) == 3);
    CHECK(nova_log_set_level("app", 2) == 2 && nova_log_set_level("bad", 2) == -22);
    CHECK(nova_log_clear() == 0 && cleared == 1);
    CHECK(!strcmp(nova_log_level_name(0), "critical") && !strcmp(nova_log_level_name(5), "verbose") && !strcmp(nova_log_level_name(9), "?"));
    CHECK(nova_log_level_letter(2) == 'W' && nova_log_level_letter(-1) == '?');

    /* an older kernel: a table that ends before the log functions */
    fake.size = (unsigned)offsetof(NovaServices, log_write);
    writes = 0; NLOG_ERROR("nobody hears this"); syslog(LOG_ERR, "nor this"); CHECK(writes == 0);
    CHECK(nova_log_read(0, e, 2, &next) == -38 && nova_log_facility(0) == NULL && nova_log_get_level("disk") == -38 && nova_log_set_level("disk", 1) == -38 && nova_log_clear() == -38);
    /* and no services at all (a program run by another loader) */
    use_fake = 0; NLOG_ERROR("x"); CHECK(writes == 0 && nova_log_read(0, e, 1, &next) == -38);

    printf("libc log: %s\n", fails ? "FAILED" : "OK");
    return fails != 0;
}
