#include "ref_common.h"
#include "../../../../libs/logmodel/logmodel.c"
#include "../../../../apps/logwin/logwin.c"
/* a deterministic kernel log: 60 entries over 10 facilities, like the seeded one of tests/host_gui.c */
static const char *const facs[10] = { "kernel", "disk", "fs", "exec", "shell", "display", "input", "gui", "posix", "app" };
static const char *const msgs[10] = { "Nova starting", "volume loaded: 41 files", "file table nearly full", "start \"hello\" (3182 bytes)", "command: dir",
    "mode 2 set: 1920x1200", "USB tablet found: HID interface 1", "client task 1 started: /apps/progman", "run_command \"dir\"", "winmine: started" };
static NovaLogEntry ents[60]; static int cleared;
static void seed(void) {
    for (int i = 0; i < 60; i++) {
        NovaLogEntry *e = &ents[i]; memset(e, 0, sizeof *e);
        e->seq = (unsigned long long)i; e->ms = (unsigned)(137 * (i + 1)); e->facility = (unsigned char)(i % 10);
        e->level = (unsigned char)(i % 17 == 5 ? 1 : i % 11 == 3 ? 2 : i == 20 ? 0 : i % 5 == 1 ? 4 : 3);
        snprintf(e->text, sizeof e->text, "%s", msgs[i % 10]); e->len = (unsigned short)strlen(e->text);
    }
}
int nova_log_read(unsigned long long cursor, NovaLogEntry *buf, unsigned max, unsigned long long *next) {
    int n = 0;
    for (int i = 0; i < 60 && (unsigned)n < max; i++) if (!cleared && ents[i].seq >= cursor) buf[n++] = ents[i];
    *next = n ? buf[n - 1].seq + 1 : cursor;
    return n;
}
const char *nova_log_facility(unsigned i) { return i < 10 ? facs[i] : NULL; }
int nova_log_clear(void) { cleared = 1; return 0; }
const char *nova_log_level_name(int l) { static const char *const n[6] = { "critical", "error", "warning", "info", "debug", "verbose" }; return l >= 0 && l < 6 ? n[l] : "?"; }
char nova_log_level_letter(int l) { return l >= 0 && l < 6 ? "CEWIDV"[l] : '?'; }
void nova_log_ident(const char *id) { (void)id; }
void nova_log(const char *f, int l, const char *fmt, ...) { (void)f; (void)l; (void)fmt; }
NovaGui *gui_get(void) { return 0; }
static void shot(const char *name) { static unsigned px[CW * CH]; NovaGuiSurface sf = { px, CW, CH, CW }; draw(&sf); emit(name, px, CW, CH); }
int run_ref(void) {
    seed(); lm_init(&M); lm_refilter(&M);
    shot("logwin_start");
    on_key(0, '3'); shot("logwin_warning");
    on_key(0, '6'); on_key(5, 0); on_key(10, 0); shot("logwin_scrolled");
    on_key(6, 0); on_click(174, 10, 0); on_click(174, 10, 0); shot("logwin_facility");
    on_click(54, 10, 1); on_click(300, 10, 0); shot("logwin_level_unfollow");
    on_click(592 - 44, 200, 0); shot("logwin_scrollbar");
    on_click(384 - 44, 10, 0); shot("logwin_cleared");
    return 0;
}
