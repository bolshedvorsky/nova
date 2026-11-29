/* Host harness for the text-mode log viewer (apps/logview/logview.c + libs/logmodel): the very same sources run against the fake
 * screen and scripted keys of host_tui.c and a fake kernel log. Usage: host_logview '<keys>'
 * The fake log holds 40 entries; every time the viewer sleeps (usleep is replaced by host_usleep) one more "live" entry arrives,
 * which is how follow mode is tested. Tokens: see host_tui.c; <idle> = a poll without a key (the viewer sleeps once). */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "tui.h"
#include "host_tui.h"
#include "logview.h"
#include <nova/log.h>

static NovaLogEntry log_[2048];
static int total, floor_;
static const char *const fac_[] = { "kernel", "disk", "fs", "exec", "shell", "display", "input", "gui", "posix", "app" };
static unsigned fake_ms;

static void add(int fac, int lvl, const char *text) {
    NovaLogEntry *e = &log_[total];
    memset(e, 0, sizeof *e);
    e->seq = (unsigned long long)total; e->ms = fake_ms; e->facility = (unsigned char)fac; e->level = (unsigned char)lvl;
    snprintf(e->text, sizeof e->text, "%s", text); e->len = (unsigned short)strlen(e->text);
    total++; fake_ms += 137;
}

/* ---- the kernel log API the viewer uses (normally libs/libc/src/log.c) ---- */
int nova_log_read(unsigned long long cursor, NovaLogEntry *buf, unsigned max, unsigned long long *next) {
    int n = 0; int seq = (int)cursor < floor_ ? floor_ : (int)cursor;
    for (; seq < total && (unsigned)n < max; seq++) buf[n++] = log_[seq];
    if (next) *next = (unsigned long long)seq;
    return n;
}
const char *nova_log_facility(unsigned i) { return i < 10 ? fac_[i] : NULL; }
int nova_log_get_level(const char *f) { (void)f; return 3; }
int nova_log_set_level(const char *f, int l) { (void)f; return l; }
int nova_log_clear(void) { floor_ = total; printf("[kernel: log cleared at entry %d]\n", total); return 0; }
const char *nova_log_level_name(int l) { static const char *const n[] = { "critical", "error", "warning", "info", "debug", "verbose" }; return l >= 0 && l < 6 ? n[l] : "?"; }
char nova_log_level_letter(int l) { return l >= 0 && l < 6 ? "CEWIDV"[l] : '?'; }

/* the viewer sleeps between polls: let a new entry arrive instead */
static int live;
void host_usleep(unsigned us) { (void)us; char t[64]; snprintf(t, sizeof t, "live entry %d", ++live); add(9, 3, t); }

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    static const char *const msgs[] = { "Nova starting", "volume loaded: 41 files", "ext table full", "start \"hello\" (3182 bytes)", "command: dir",
        "mode 2 set: 1920x1200", "USB tablet found: HID interface 1", "client task 1 started: /apps/progman", "run_command \"dir\"", "winmine: started" };
    for (int i = 0; i < 40; i++) {
        int lvl = i % 17 == 5 ? 1 : i % 11 == 3 ? 2 : i == 20 ? 0 : i % 5 == 1 ? 4 : i % 13 == 7 ? 5 : 3;
        add(i % 10, lvl, msgs[i % 10]);
    }
    host_tui_script(argv[1]); host_tui_poll_keys(1); os_clear();
    int rc = logview_main(1, (char *[]){ "logview", NULL });
    fflush(stdout);
    printf("[exit %d]\n", rc);
    return 0;
}
