#include "ref_common.h"
#include "../../../../apps/clock/clock.c"
int gui_wallclock(int *y, int *mo, int *d, int *h, int *mi, int *s) { *y = 2026; *mo = 11; *d = 28; *h = 10; *mi = 9; *s = 30; return 1; }
NovaGui *gui_get(void) { return 0; }
static void shot(const char *name, int h, int m, int s) {
    static unsigned px[CW * CH]; NovaGuiSurface sf = { px, CW, CH, CW };
    clk_h = h; clk_m = m; clk_s = s; clk_y = 2026; clk_mo = 11; clk_d = 28;
    draw(&sf); emit(name, px, CW, CH);
}
int run_ref(void) {
    shot("clock_10_09_30", 10, 9, 30); shot("clock_03_00_00", 3, 0, 0); shot("clock_09_45_15", 9, 45, 15); shot("clock_12_30_45", 12, 30, 45);
    shot("clock_00_00_00", 0, 0, 0); shot("clock_23_59_59", 23, 59, 59);
    return 0;
}
