/*
 * Host test of the logging subsystem's kernel side: the /nova.log file sink (logfile.c) on a fake UEFI volume, the nova.ini
 * keys, and the `log` command (logcmd.c) whose output goes to tests/cases/log.expected. The fake volume is flat (the log
 * files live in the root), models appends through SetPosition(end), counts Write calls, and can be told to fail writes.
 * The core (formatter, ring, filters) has its own test: tests/host_klog.c. Exit status 0 = all checks passed.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "os.h"
#include "fs.h"
#include "cmd.h"
#include "klog.h"
#include "logfile.h"
#include "efi_file.h"

/* ---- what the kernel units need from the rest of the system ---- */
void *os_alloc(UINTN n) { return malloc((size_t)n); }
void  os_free(void *p) { free(p); }
void  putc16(CHAR16 c) { putchar((int)c); }
void  puts_(const char *s) { fputs(s, stdout); }
void  os_color(UINTN a) { printf("<%02X>", (unsigned)a); }       /* colours show up in the golden file */
void  os_reset_color(void) { printf("</>"); }
int   dos_capturing(void) { return 0; }
static int polls_before_key;
int   os_key_poll(u16 *scan, CHAR16 *c) { if (polls_before_key-- > 0) return 0; *scan = 0; *c = 'q'; return 1; }
static int sleeps;
void  os_sleep(u32 ms) { (void)ms; sleeps++; }
static u64 fake_now;
static u64 clock_now(void) { return fake_now += 7; }

/* ---- the fake volume ---- */
#define NN 16
typedef struct { int used; char name[24]; char *data; size_t len; } Node;
static Node nodes[NN];
typedef struct { EFI_FILE f; int node; u64 pos; } H;
static int write_calls, fail_write, fail_open;
static int fn_find(const char *name) { for (int i = 0; i < NN; i++) if (nodes[i].used && !strcasecmp(nodes[i].name, name)) return i; return -1; }
static int fn_add(const char *name) {
    for (int i = 0; i < NN; i++) if (!nodes[i].used) { memset(&nodes[i], 0, sizeof nodes[i]); nodes[i].used = 1; strncpy(nodes[i].name, name, 23); return i; }
    return -1;
}
static void fn_put(const char *name, const char *text) {
    int n = fn_find(name); if (n < 0) n = fn_add(name);
    free(nodes[n].data); nodes[n].len = strlen(text); nodes[n].data = strdup(text);
}
static H *new_handle(int node);
static EFI_STATUS Close(EFI_FILE *f) { free(f); return 0; }
static EFI_STATUS Delete(EFI_FILE *f) { H *h = (H *)f; nodes[h->node].used = 0; free(nodes[h->node].data); nodes[h->node].data = NULL; free(f); return 0; }
static EFI_STATUS Read(EFI_FILE *f, UINTN *sz, void *buf) {
    H *h = (H *)f; Node *n = &nodes[h->node];
    size_t c = n->len > h->pos ? n->len - (size_t)h->pos : 0; if (c > *sz) c = *sz;
    memcpy(buf, n->data + h->pos, c); h->pos += c; *sz = c; return 0;
}
static EFI_STATUS Write(EFI_FILE *f, UINTN *sz, void *buf) {
    H *h = (H *)f; Node *n = &nodes[h->node];
    write_calls++;
    if (fail_write) { *sz = 0; return 9; }
    if (h->pos + *sz > n->len) { n->data = realloc(n->data, (size_t)(h->pos + *sz) + 1); n->len = (size_t)(h->pos + *sz); }
    memcpy(n->data + h->pos, buf, *sz); h->pos += *sz; n->data[n->len] = 0;
    return 0;
}
static EFI_STATUS GetPosition(EFI_FILE *f, u64 *p) { *p = ((H *)f)->pos; return 0; }
static EFI_STATUS SetPosition(EFI_FILE *f, u64 p) { H *h = (H *)f; h->pos = p == ~(u64)0 ? nodes[h->node].len : p; return 0; }
static EFI_STATUS Open(EFI_FILE *f, EFI_FILE **out, CHAR16 *w, u64 mode, u64 attrs) {
    (void)f; (void)attrs;
    char p[64]; int k = 0;
    for (; w[k] && k < 62; k++) p[k] = (char)w[k];
    p[k] = 0;
    if (fail_open) return 1;
    int n = fn_find(p);
    if (n < 0) {
        if (!(mode & FILE_CREATE)) return 0x8000000000000000ULL | 14;
        n = fn_add(p); if (n < 0) return 1;
        nodes[n].data = calloc(1, 1);
    }
    *out = (EFI_FILE *)new_handle(n);
    return 0;
}
static H *new_handle(int node) {
    H *h = calloc(1, sizeof *h);
    h->f.Open = Open; h->f.Close = Close; h->f.Delete = Delete; h->f.Read = Read; h->f.Write = Write; h->f.GetPosition = GetPosition; h->f.SetPosition = SetPosition;
    h->node = node;
    return h;
}
static const char *content(const char *name) { int n = fn_find(name); return n < 0 ? NULL : nodes[n].data; }
static int count_lines(const char *s, const char *needle) { int n = 0; for (; s && (s = strstr(s, needle)); s += strlen(needle)) n++; return n; }

static int fails;
#define CHECK(c) do { if (!(c)) { fails++; printf("FAIL line %d: %s\n", __LINE__, #c); } } while (0)

/* ---- the file sink ---- */
static void sink_tests(void) {
    fn_put("nova.log", "old boot line\n");
    File *ini = fs_create("nova.ini"); fs_put(ini, "theme=blue\nloglevel=warning\nlog.disk=debug\nlogfile=info\n");
    klog_init(clock_now);
    klog(KF_KERNEL, KL_INFO, "dropped by the default");               /* logged before the ini is read (default level info) */
    logfile_init();                                                   /* applies nova.ini, rotates, writes the boot entries */
    CHECK(klog_get_level(KLOG_DEFAULT) == KL_WARNING && klog_get_level(KF_DISK) == KL_DEBUG);
    CHECK(content("nova.log.1") && !strcmp(content("nova.log.1"), "old boot line\n"));      /* the previous log was moved aside */
    CHECK(content("nova.log") && strstr(content("nova.log"), "dropped by the default") && strstr(content("nova.log"), "previous log moved to /nova.log.1"));
    int w0 = write_calls;
    for (int i = 0; i < 40; i++) klog(KF_DISK, KL_INFO, "entry %d", i);
    CHECK(write_calls == w0);                                         /* batched: nothing is written per message */
    klog(KF_FS, KL_INFO, "filtered: fs is at warning");
    klog(KF_FS, KL_WARNING, "fs warning");
    klog_flush();
    CHECK(write_calls == w0 + 1);                                     /* one write for the whole batch */
    const char *log = content("nova.log");
    CHECK(strstr(log, "entry 0\n") && strstr(log, "entry 39\n") && strstr(log, "fs warning") && !strstr(log, "filtered"));
    CHECK(count_lines(log, "entry 7\n") == 1);
    klog_flush(); CHECK(write_calls == w0 + 1);                       /* nothing pending: no write, no duplicates */
    klog(KF_DISK, KL_DEBUG, "debug entry");                           /* stored (disk is at debug) but below the file threshold (info) */
    klog_flush();
    CHECK(!strstr(content("nova.log"), "debug entry") && klog_total() > 0);
    klog_set_level(KLOG_FILE, KL_DEBUG);
    klog(KF_DISK, KL_DEBUG, "debug entry two");
    klog_flush();
    CHECK(strstr(content("nova.log"), "debug entry two"));
    klog_set_level(KLOG_FILE, KL_INFO);
    int w1 = write_calls;
    klog(KF_APP, KL_ERROR, "an error is written at once");            /* errors flush immediately */
    CHECK(write_calls == w1 + 1 && strstr(content("nova.log"), "an error is written at once"));
    klog_atomic++; w1 = write_calls;
    klog(KF_APP, KL_CRITICAL, "from a firmware callback");           /* ... but never from inside a callback */
    CHECK(write_calls == w1);
    klog_atomic--; klog_flush();
    CHECK(strstr(content("nova.log"), "from a firmware callback"));

    /* a failing disk: one error entry, no recursion, no retry storm, nothing lost once it recovers */
    fail_write = 1; w1 = write_calls;
    klog(KF_APP, KL_ERROR, "disk is about to fail");                  /* flush at once -> write fails -> error entry about it */
    CHECK(write_calls == w1 + 1 && logfile_failed());
    CHECK(klog_total() > 0);
    klog(KF_APP, KL_ERROR, "second error while failed"); klog_flush(); klog_flush();
    CHECK(write_calls == w1 + 1);                                     /* the sink stays off: no write attempts */
    KLogEntry e[256]; u64 nx;
    int n = klog_read(klog_oldest(), e, 256, &nx), seen_fail = 0;
    for (int i = 0; i < n; i++) if (strstr(e[i].text, "file logging off")) seen_fail++;
    CHECK(seen_fail == 1);                                            /* exactly one entry reports it */
    fail_write = 0;
    int saved = logfile_save();                                       /* `log save` retries */
    CHECK(saved >= 2 && !logfile_failed());
    log = content("nova.log");
    CHECK(count_lines(log, "disk is about to fail") == 1 && count_lines(log, "second error while failed") == 1 && strstr(log, "file logging off"));
    CHECK(logfile_save() == 0);                                       /* nothing new */

    /* an unwritable volume: open fails once, error entry, file sink off */
    fail_open = 1; klog(KF_APP, KL_ERROR, "no volume"); fail_open = 0;
    CHECK(logfile_failed());
    CHECK(logfile_save() >= 1 && !logfile_failed());

    /* entries overwritten before they reached the disk are reported as lost */
    for (int i = 0; i < KLOG_SLOTS + 50; i++) klog(KF_DISK, KL_INFO, "burst %d", i);
    klog_flush();
    CHECK(strstr(content("nova.log"), "log entries lost before they were written") != NULL);
    CHECK(strstr(content("nova.log"), "burst 1073\n") && !strstr(content("nova.log"), "burst 10\n"));
}

/* size limit: the log is rotated into nova.log.1 */
static void rotation_tests(void) {
    size_t before = strlen(content("nova.log"));
    char long_msg[112]; memset(long_msg, 'x', 100); long_msg[100] = 0;
    for (int round = 0; round < 40; round++) {
        for (int i = 0; i < 80; i++) klog(KF_APP, KL_WARNING, "%s %d", long_msg, round * 80 + i);
        klog_flush();
    }
    size_t now = strlen(content("nova.log")), old = content("nova.log.1") ? strlen(content("nova.log.1")) : 0;
    CHECK(old > before && now < 200000 + 20000);                      /* the big file moved to .1, a fresh one carries on */
    CHECK(strstr(content("nova.log"), "3199\n") != NULL);              /* the newest entry is in the new file */
}

/* ---- nova.ini ---- */
static void config_tests(void) {
    klog_set_all(KL_INFO); klog_set_level(KLOG_FILE, KL_INFO);
    klog_set_level(KF_INPUT, KL_VERBOSE); klog_set_level(KLOG_DEFAULT, KL_ERROR);
    File *ini = fs_find("nova.ini"); fs_put(ini, "sound=off\n");
    CHECK(logfile_save_config());
    ini = fs_find("nova.ini");
    CHECK(strstr(ini->data, "theme=blue\n") && strstr(ini->data, "sound=off\n") && strstr(ini->data, "loglevel=error\n") && strstr(ini->data, "log.input=verbose\n"));
    CHECK(count_lines(ini->data, "loglevel=") == 1 && count_lines(ini->data, "log.disk=") == 0 && count_lines(content("nova.ini"), "log.input=verbose") == 1);   /* also on the disk */
    klog_set_all(KL_INFO);
    CHECK(logfile_save_config() && !strstr(fs_find("nova.ini")->data, "loglevel"));
}

/* ---- the `log` command: output compared with tests/cases/log.expected ---- */
static void run(const char *line) {
    printf("> %s\n", line);
    const char *sp = strchr(line, ' ');
    char name[16]; size_t n = sp ? (size_t)(sp - line) : strlen(line); memcpy(name, line, n); name[n] = 0;
    cmd_find(name)->fn(sp ? sp + 1 : "");
}
static void command_tests(void) {
    printf("=== the log command ===\n");
    fake_now = 0; klog_init(clock_now);
    logfile_init(); klog_clear();                                    /* the sink is live: `log save` below writes for real */
    klog(KF_KERNEL, KL_INFO, "Nova starting");
    klog(KF_DISK, KL_INFO, "volume loaded: 41 files");
    klog(KF_DISK, KL_WARNING, "rescan found nothing");
    klog(KF_EXEC, KL_ERROR, "cannot start /apps/broken.efi");
    klog(KF_GUI, KL_DEBUG, "dropped (gui is at info)");
    klog(KF_APP, KL_CRITICAL, "assertion failed in app");
    klog(KF_INPUT, KL_INFO, "USB tablet found");
    run("log");
    run("log -n 2");
    run("log -l warning");
    run("log -f disk");
    run("log -f DISK -l info -n 1");
    run("log -f nosuch");
    run("log -l loud");
    run("log -x");
    run("log level");
    run("log level disk debug");
    run("log level gui verbose");
    klog(KF_DISK, KL_DEBUG, "per-facility debug now visible");
    klog(KF_GUI, KL_VERBOSE, "gui verbose");
    run("log -l debug -n 3");
    run("log level nosuch info");
    run("log level disk loud");
    run("log level disk");
    run("log level file warning");
    run("dmesg -n 1 -f gui");
    run("log level all warning");
    run("log level");
    run("log stats");
    printf("-- tail: shows the last entries, then follows --\n");
    polls_before_key = 2;
    run("log tail -n 2");
    printf("(%d sleeps while following)\n", sleeps);
    run("log -c");
    run("log");
    run("log stats");
    klog(KF_APP, KL_WARNING, "a warning to save");
    run("log save");
    run("log save-config");
}

int main(void) {
    cmd_set_module("log"); log_init();
    nodes[0].used = 0;
    H *root = new_handle(0); nodes[0].used = 1; nodes[0].data = calloc(1, 1);      /* node 0 is only a placeholder for the root handle */
    disk_set_root((EFI_FILE *)root);
    sink_tests();
    rotation_tests();
    config_tests();
    if (fails) { printf("log files: FAILED\n"); return 1; }
    fprintf(stderr, "log files: OK\n");
    command_tests();
    return 0;
}
