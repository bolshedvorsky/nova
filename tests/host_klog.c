/*
 * Host test of the logging core (src/kernel/klog.c): formatter, ring buffer (wrap, overwrite, drop counters), levels and
 * facility filtering, structured reads with cursors, nova.ini keys. klog.c is included, not linked, so the test can reach
 * its internals (the `busy` flag that models a firmware callback interrupting a writer). Exit status 0 = all passed.
 */
#include <stdio.h>
#include <string.h>
#include "klog.c"

static int fails;
#define CHECK(c) do { if (!(c)) { fails++; printf("FAIL line %d: %s\n", __LINE__, #c); } } while (0)

static u64 fake_ms;
static u64 clock_now(void) { return fake_ms; }

/* format with klog_fmt and compare */
#define FMT_IS(expect, ...) do { char b[128]; klog_fmt(b, sizeof b, __VA_ARGS__); if (strcmp(b, expect)) { fails++; printf("FAIL line %d: got [%s] want [%s]\n", __LINE__, b, expect); } } while (0)

static void formatter(void) {
    FMT_IS("plain text", "plain text");
    FMT_IS("a b 42 -7 x", "a %s %d %d %c", "b", 42, -7, 'x');
    FMT_IS("4294967295 ff FF", "%u %x %X", 4294967295u, 255u, 255u);
    FMT_IS("18446744073709551615", "%llu", 18446744073709551615ull);
    FMT_IS("-9223372036854775807", "%lld", -9223372036854775807ll);
    FMT_IS("0000042|   42|42   |", "%07d|%5d|%-5d|", 42, 42, 42);
    FMT_IS("-0042", "%05d", -42);
    FMT_IS("  -42|-42  ", "%5d|%-5d", -42, -42);
    FMT_IS("0xbeef|0x0000beef", "%p|%10p", (void *)0xbeefull, (void *)0xbeefull);
    FMT_IS("  ab|ab  |a", "%4s|%-4s|%.1s", "ab", "ab", "ab");
    FMT_IS("(null)", "%s", (char *)0);
    FMT_IS("100%", "100%%");
    FMT_IS("1f 0A", "%02x %02X", 31u, 10u);
    FMT_IS("zu 12345678901", "%s %zu", "zu", (size_t)12345678901ull);
    FMT_IS("%q", "%q");
    FMT_IS("abc", "%.*s", 3, "abcdef");
    FMT_IS("0", "%d", 0);
    char small[6]; int n = klog_fmt(small, sizeof small, "%s", "truncated text");
    CHECK(n == 5 && !strcmp(small, "trunc"));                      /* never overruns, always terminated */
    CHECK(klog_fmt(small, 0, "x") == 0);
}

static void names_and_levels(void) {
    CHECK(klog_fac_id("disk") == KF_DISK && klog_fac_id("DISK") == KF_DISK && klog_fac_id("nope") < 0);
    CHECK(!strcmp(klog_fac_name(KF_APP), "app") && klog_fac_name(KF_COUNT) == NULL);
    CHECK(klog_level_id("critical") == 0 && klog_level_id("verbose") == 5 && klog_level_id("Warning") == 2);
    CHECK(klog_level_id("warn") == 2 && klog_level_id("err") == 1 && klog_level_id("3") == 3 && klog_level_id("x") < 0);
    CHECK(klog_level_id("") < 0 && klog_level_id("d") == 4);       /* "d" = debug only (the only level starting with d) */
    CHECK(klog_level_letter(KL_ERROR) == 'E' && !strcmp(klog_level_name(KL_VERBOSE), "verbose"));
}

static void filtering(void) {
    klog_init(clock_now);
    CHECK(klog_get_level(KLOG_DEFAULT) == KL_INFO && klog_on(KF_DISK, KL_INFO) && !klog_on(KF_DISK, KL_DEBUG));
    int side = 0;
    klog(KF_DISK, KL_DEBUG, "never %d", side++);                   /* filtered: arguments are not even evaluated */
    CHECK(side == 0 && klog_total() == 0);
    klog_set_level(KF_DISK, KL_DEBUG);
    klog(KF_DISK, KL_DEBUG, "now %d", side++);
    CHECK(side == 1 && klog_total() == 1 && klog_on(KF_DISK, KL_DEBUG) && !klog_on(KF_FS, KL_DEBUG));
    klog_set_level(KF_DISK, KLOG_INHERIT);
    CHECK(!klog_on(KF_DISK, KL_DEBUG) && klog_override(KF_DISK) == KLOG_INHERIT);
    klog_set_level(KLOG_DEFAULT, KL_WARNING);
    CHECK(!klog_on(KF_FS, KL_INFO) && klog_on(KF_FS, KL_ERROR) && klog_on(KF_FS, KL_WARNING));
    klog_set_level(KF_FS, KL_VERBOSE);
    CHECK(klog_on(KF_FS, KL_VERBOSE) && !klog_on(KF_GUI, KL_INFO));
    klog_set_all(KL_DEBUG);                                        /* default := debug, overrides cleared */
    CHECK(klog_on(KF_GUI, KL_DEBUG) && klog_override(KF_FS) == KLOG_INHERIT);
    CHECK(!klog_set_level(KF_DISK, 9) && !klog_set_level(99, KL_INFO) && !klog_set_level(KLOG_DEFAULT, KLOG_INHERIT));
    CHECK(!klog_on(-1, KL_ERROR) && !klog_on(KF_COUNT, KL_ERROR));
    klog_set_level(KLOG_FILE, KL_WARNING);
    CHECK(klog_get_level(KLOG_FILE) == KL_WARNING);
}

static void reading(void) {
    KLogEntry e[16]; u64 next = 0;
    fake_ms = 100; klog_init(clock_now);
    fake_ms = 1234;
    klog(KF_KERNEL, KL_INFO, "boot %s", "ok");
    fake_ms = 5678;
    klog(KF_EXEC, KL_ERROR, "exit %d", 3);
    klog_write(KF_APP, KL_CRITICAL, "tab\there\nline");
    int n = klog_read(0, e, 16, &next);
    CHECK(n == 3 && next == 3);
    CHECK(e[0].seq == 0 && e[0].ms == 1134 && e[0].fac == KF_KERNEL && e[0].lvl == KL_INFO && !strcmp(e[0].text, "boot ok") && e[0].len == 7);
    CHECK(e[1].ms == 5578 && !strcmp(e[1].text, "exit 3"));        /* time since klog_init */
    CHECK(!strcmp(e[2].text, "tab here line"));                    /* control characters never reach a line-based sink */
    CHECK(klog_read(next, e, 16, &next) == 0 && next == 3);        /* nothing new */
    klog(KF_DISK, KL_WARNING, "more");
    CHECK(klog_read(next, e, 16, &next) == 1 && next == 4 && !strcmp(e[0].text, "more"));
    CHECK(klog_read(1, e, 1, &next) == 1 && next == 2 && e[0].seq == 1);   /* max honoured, cursor advances by what was read */
    char line[160];
    klog_read(0, e, 1, NULL);
    klog_format_line(&e[0], line, sizeof line);
    CHECK(!strcmp(line, "[    1.134] I kernel   boot ok"));
    fake_ms = 1000000; klog(KF_GUI, KL_INFO, "late");
    klog_read(4, e, 1, NULL); klog_format_line(&e[0], line, sizeof line);
    CHECK(!strcmp(line, "[  999.900] I gui      late"));
    char longmsg[300]; memset(longmsg, 'x', 299); longmsg[299] = 0;
    klog_write(KF_APP, KL_INFO, longmsg);
    klog_read(5, e, 1, NULL);
    CHECK(e[0].len == KLOG_TEXT - 1 && strlen(e[0].text) == KLOG_TEXT - 1);       /* cut, terminated */
    CHECK(sizeof(KLogEntry) == 128);
}

static void wrapping(void) {
    KLogEntry e[8]; u64 next = 0;
    klog_init(clock_now);
    for (int i = 0; i < KLOG_SLOTS + 10; i++) klog(KF_FS, KL_INFO, "m%d", i);
    CHECK(klog_total() == KLOG_SLOTS + 10 && klog_oldest() == 10 && klog_dropped() == 10);
    int n = klog_read(0, e, 8, &next);                              /* cursor 0 was overwritten: reading resumes at the oldest */
    CHECK(n == 8 && e[0].seq == 10 && !strcmp(e[0].text, "m10") && next == 18);
    n = klog_read(KLOG_SLOTS + 8, e, 8, &next);
    CHECK(n == 2 && !strcmp(e[0].text, "m1032") && !strcmp(e[1].text, "m1033") && next == KLOG_SLOTS + 10);
    /* a slot a callback is rewriting is skipped, not returned half written */
    ring[(KLOG_SLOTS + 9) % KLOG_SLOTS].seq = ~(u64)0;
    n = klog_read(KLOG_SLOTS + 8, e, 8, &next);
    CHECK(n == 1 && !strcmp(e[0].text, "m1032"));
    ring[(KLOG_SLOTS + 9) % KLOG_SLOTS].seq = KLOG_SLOTS + 9;
    /* an entry written while another writer is inside the critical section is dropped and counted */
    u64 before = klog_dropped(), tot = klog_total();
    busy = 1; klog(KF_FS, KL_INFO, "refused"); busy = 0;
    CHECK(klog_total() == tot && klog_dropped() == before + 1);
    /* clear hides everything older, keeps counting */
    klog_clear();
    CHECK(klog_read(0, e, 8, &next) == 0 && klog_oldest() == klog_total());
    klog(KF_FS, KL_INFO, "after clear");
    n = klog_read(0, e, 8, &next);
    CHECK(n == 1 && !strcmp(e[0].text, "after clear"));
}

static int sink_runs, sink_reenter;
static void test_sink(void) {
    sink_runs++;
    klog(KF_DISK, KL_ERROR, "failure inside the sink");             /* must not recurse into another flush */
    sink_reenter = klog_total();
}
static void sinks(void) {
    klog_init(clock_now);
    klog_set_sink(test_sink);
    klog(KF_DISK, KL_INFO, "plain");
    CHECK(sink_runs == 0);                                          /* informational entries wait for a safe point */
    klog(KF_DISK, KL_ERROR, "boom");
    CHECK(sink_runs == 1 && klog_total() == 3);                     /* errors flush at once; the sink's own error is only stored */
    klog_atomic++; klog(KF_DISK, KL_CRITICAL, "from a callback"); klog_atomic--;
    CHECK(sink_runs == 1);                                          /* never from a firmware callback */
    klog_flush(); CHECK(sink_runs == 2);
    klog_set_sink(NULL); klog(KF_DISK, KL_ERROR, "no sink"); klog_flush(); CHECK(sink_runs == 2);
}

static void config(void) {
    klog_init(clock_now);
    const char *ini = "theme=blue\nloglevel=warning\nresolution=1920x1200\nlog.disk=debug\nlogfile=error\nLOG.GUI = verbose\nlog.nosuch=debug\nloglevel=bogus\n";
    int n = klog_config_apply(ini, strlen(ini));
    CHECK(n == 4);                                                   /* loglevel, log.disk, logfile, LOG.GUI (blanks around = are fine) */
    CHECK(klog_get_level(KLOG_DEFAULT) == KL_WARNING && klog_get_level(KF_DISK) == KL_DEBUG && klog_get_level(KLOG_FILE) == KL_ERROR);
    CHECK(klog_get_level(KF_FS) == KL_WARNING && klog_get_level(KF_GUI) == KL_VERBOSE);
    char out[512];
    UINTN len = klog_config_rewrite(ini, strlen(ini), out, sizeof out);
    CHECK(len == strlen(out));
    CHECK(strstr(out, "theme=blue\n") && strstr(out, "resolution=1920x1200\n") && strstr(out, "log.nosuch=debug\n"));   /* other keys survive */
    CHECK(strstr(out, "loglevel=warning\n") && strstr(out, "logfile=error\n") && strstr(out, "log.disk=debug\n"));
    CHECK(!strstr(out, "bogus") && !strstr(out, "LOG.GUI") && strstr(out, "log.gui=verbose\n"));
    klog_set_all(KL_INFO); klog_set_level(KLOG_FILE, KL_INFO);
    char tiny[1]; len = klog_config_rewrite(ini, strlen(ini), tiny, 0);   /* no room: nothing written, no overrun */
    CHECK(len == 0);
    static char again[512];
    len = klog_config_rewrite(out, strlen(out), again, sizeof again);
    CHECK(strstr(again, "theme=blue\n") && !strstr(again, "loglevel=") && !strstr(again, "log.disk") && !strstr(again, "logfile"));
    len = klog_config_rewrite("", 0, again, sizeof again);           /* no ini yet and everything at defaults: empty */
    CHECK(len == 0);
    klog_set_level(KF_APP, KL_VERBOSE);
    len = klog_config_rewrite("a=b\r\nc=d", 8, again, sizeof again); /* CRLF and a missing final newline */
    CHECK(!strcmp(again, "a=b\nc=d\nlog.app=verbose\n"));
}

int main(void) {
    formatter(); names_and_levels(); filtering(); reading(); wrapping(); sinks(); config();
    printf("klog: %s\n", fails ? "FAILED" : "OK");
    return fails != 0;
}
