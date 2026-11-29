#include "ref_common.h"
#include "../../../../apps/progman/progman.c"
NovaGui *gui_get(void) { return 0; }
static unsigned px[GW * GH];
static int g_get(int win, NovaGuiSurface *s) { (void)win; s->pixels = px; s->width = GW; s->height = GH; s->stride = GW; return 0; }
static int g_present(int w, int x, int y, int a, int b) { (void)w; (void)x; (void)y; (void)a; (void)b; return 0; }
static NovaGui fake;
static void shot(const char *name) { draw_all(); emit(name, px, GW, GH); }
static void feed(const char *s) { for (; *s; s++) on_key(0, (CHAR16)*s); }
int run_ref(void) {
    fake.get_surface = g_get; fake.present = g_present; gui = &fake;
    desktop_reset(); shot("progman_default");
    on_key(20, 0); shot("progman_menu_file");
    on_key(2, 0); on_key(2, 0); shot("progman_menu_file_sel3");
    on_key(0x17, 0); on_key(20, 0); on_key(3, 0); on_key(3, 0); shot("progman_menu_window");
    on_key(0x17, 0); on_key(20, 0); on_key(2, 0); on_key(0, 13); shot("progman_dlg_run");
    feed("run primes.c"); shot("progman_dlg_run_typed");
    on_key(0x17, 0); on_key(20, 0); on_key(0, 'h'); on_key(0, 'a'); shot("progman_dlg_about");
    on_key(0, 13); on_key(20, 0); on_key(0, 'x'); shot("progman_dlg_exit");
    on_key(0x17, 0); on_key(20, 0); on_key(3, 0); shot("progman_menu_options");
    on_key(0x17, 0); on_key(0, 9); shot("progman_tab");
    on_key(20, 0); on_key(3, 0); on_key(3, 0); on_key(0, 't'); shot("progman_tile");
    on_pointer(120, 60, 0); on_pointer(120, 60, 1); on_pointer(120, 60, 0); shot("progman_click_icon");
    return 0;
}
