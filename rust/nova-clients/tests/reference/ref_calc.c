#include "ref_common.h"
#include "../../../../apps/calc/calc.c"
NovaGui *gui_get(void) { return 0; }
static void shot(const char *name) { static unsigned px[CW * CH]; NovaGuiSurface sf = { px, CW, CH, CW }; draw(&sf); emit(name, px, CW, CH); }
static void keys(const char *s) { for (; *s; s++) calc_key(*s); }
int run_ref(void) {
    shot("calc_initial");
    keys("12+30="); shot("calc_12_plus_30");
    calc_key('C'); keys("100/8="); shot("calc_100_div_8");
    calc_key('C'); keys("5/0="); shot("calc_error");
    calc_key('C'); keys("25"); calc_key('c'); calc_key('C'); shot("calc_memory");
    calc_key(0x61); calc_key(0x43); pressed = 7; mx = 6 + 1 * 34 + 5; my = 64 + 1 * 26 + 5; shot("calc_pressed_7");
    pressed = -1; calc_key('C'); keys("0.1+0.2="); shot("calc_decimals");
    return 0;
}
