#include "ref_common.h"
#include "../../../../apps/terminal/terminal.c"
/* the fake shell of tests/host_gui.c */
static int fake_run(const char *line, const char *cwd, const char *env, const char *input, unsigned long long inlen,
                    char *out, unsigned long long outmax, unsigned long long *outlen) {
    (void)env; (void)input; (void)inlen;
    char tmp[2048]; int st = 0;
    if (!strncmp(line, "echo ", 5)) snprintf(tmp, sizeof tmp, "%s\n", line + 5);
    else if (!strcmp(line, "ver")) snprintf(tmp, sizeof tmp, "Nova 0.5 (host test)\n");
    else if (!strcmp(line, "dir")) snprintf(tmp, sizeof tmp, " Directory of %s\n\nHELLO   C        28\nNOTES   TXT       0\n        2 file(s)\n", cwd);
    else if (!strcmp(line, "long")) { tmp[0] = 0; for (int i = 1; i <= 40; i++) { char l[32]; snprintf(l, sizeof l, "line %d\n", i); strcat(tmp, l); } }
    else if (!strcmp(line, "wide")) snprintf(tmp, sizeof tmp, "0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789\n");
    else { snprintf(tmp, sizeof tmp, "Bad command or file name\n"); st = 127; }
    size_t n = strlen(tmp); if (n > outmax) n = (size_t)outmax;
    memcpy(out, tmp, n); *outlen = n;
    return st;
}
static NovaServices svc = { NOVA_SERVICES_VERSION, sizeof(NovaServices), NULL, fake_run };
NovaServices *gui_services(void) { return &svc; }
NovaGui *gui_get(void) { return 0; }
static unsigned px[456 * 230]; static int sw = 456, sh = 230;
static int g_get(int w, NovaGuiSurface *s) { (void)w; s->pixels = px; s->width = sw; s->height = sh; s->stride = sw; return 0; }
static int g_present(int w, int x, int y, int a, int b) { (void)w; (void)x; (void)y; (void)a; (void)b; return 0; }
static NovaGui fake;
static void shot(const char *name) { draw(); emit(name, px, sw, sh); }
static void type(const char *s) { for (; *s; s++) key(0, *s); }
int run_ref(void) {
    fake.get_surface = g_get; fake.present = g_present; gui = &fake; win = 1;
    NovaGuiSurface sf; g_get(1, &sf); fit_grid(&sf);
    put_str("Nova Terminal - type a command; `exit` closes the window.\n");
    shot("terminal_start");
    type("ver"); key(0, 13); type("echo hello world"); key(0, 13); type("dir"); key(0, 13); shot("terminal_commands");
    type("echo abcd"); key(4, 0); key(4, 0); shot("terminal_editing");
    key(0, 8); key(5, 0); key(8, 0); type("Y"); shot("terminal_edited");
    key(0x17, 0); type("long"); key(0, 13); key(9, 0); key(9, 0); shot("terminal_scrolled");
    key(10, 0); key(10, 0); key(10, 0); type("wide"); key(0, 13); shot("terminal_wrapped");
    sw = 200; sh = 100; g_get(1, &sf); fit_grid(&sf); shot("terminal_small");
    return 0;
}
