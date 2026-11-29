/*
 * app.c - Minesweeper application logic above the platform layer: pointer/keyboard state machines (press, release and
 * chord are derived from button-bitmask changes), menus, dialogs, timer, best-times file, and composition of the
 * desktop. The game window is rendered into its own surface (window-local coordinates), so only the final blit onto
 * the desktop buffer knows where it sits on the screen.
 */
#include <stdio.h>
#include <string.h>
#include "app.h"

unsigned R_fb[SCR_W * SCR_H];

static Board bd;
static int level, marks = 1;
static Best best;
static Layout lay;
static int win_x, win_y;
static unsigned win_px[WIN_MAXW * WIN_MAXH];
static unsigned dlg_px[DLG_W * 160];
static const char *ini_path = "winmine.ini";

static int dlg = -1, dlg_hot = -1, dlg_down = -1;        /* dialog, button under the held pointer, button pressed */
static char name[24]; static int name_len;
static int menu = -1, menu_sel = -1, menu_press, bar_focus = -1;
static int running, secs, won_handled;
static unsigned t_start;
static int pbuttons, pmx = -1, pmy = -1;
static int hold, chord, locked, face_hold, face_in;
static int press_x = -1, press_y = -1;
static int cur_x = -1, cur_y = -1;
static int quit, dirty = 1;
static unsigned last_now;

const Board *app_board(void) { return &bd; }
const Best *app_best(void) { return &best; }
const Layout *app_layout(void) { return &lay; }
void app_win_pos(int *x, int *y) { *x = win_x; *y = win_y; }
int app_level(void) { return level; }
int app_marks(void) { return marks; }
int app_dialog(void) { return dlg; }
int app_menu(void) { return menu; }
int app_seconds(void) { return secs; }
const char *app_name(void) { return name; }
void app_set_ini(const char *p) { ini_path = p; }

/* ---------------------------------------------------------------- best times file */
static void load_best(void) {
    bt_default(&best);
    FILE *f = fopen(ini_path, "r");
    if (!f) return;
    char buf[1024];
    size_t n = fread(buf, 1, sizeof buf - 1, f);
    fclose(f);
    buf[n] = 0;
    bt_parse(&best, buf);
}
static void save_best(void) {
    char buf[1024];
    int n = bt_serialize(&best, buf, sizeof buf);
    FILE *f = fopen(ini_path, "w");
    if (!f) return;                                   /* read-only disk: carry on, the times just are not kept */
    fwrite(buf, 1, (size_t)n, f);
    fclose(f);
}

/* ---------------------------------------------------------------- game control */
static void new_game(void) {
    int w, h, m; mb_level(level, &w, &h, &m);
    mb_init(&bd, w, h, m, 0);
    ms_layout(&lay, w, h);
    win_x = (SCR_W - lay.ww) / 2; win_y = (SCR_H - lay.wh) / 2;
    running = 0; secs = 0; won_handled = 0;
    hold = chord = face_hold = 0; press_x = press_y = -1;
    if (cur_x >= w || cur_y >= h) cur_x = cur_y = -1;
    dirty = 1;
}

static void open_dialog(int d) { dlg = d; dlg_hot = dlg_down = -1; menu = -1; hold = chord = face_hold = 0; press_x = -1; dirty = 1; }

/* called after every board change */
static void after_move(unsigned now) {
    if (bd.state == GS_PLAY && !running) { running = 1; t_start = now; secs = 1; }
    if (bd.state >= GS_WON && running) {
        int s = 1 + (int)((now - t_start) / 1000); secs = s > 999 ? 999 : s; running = 0;
    }
    if (bd.state == GS_WON && !won_handled) {
        won_handled = 1;
        if (bt_qualifies(&best, level, secs)) {
            strcpy(name, best.name[level]); name_len = (int)strlen(name);
            open_dialog(DLG_NAME);
        }
    }
    dirty = 1;
}

static void do_marks_toggle(void) {
    marks = !marks;
    if (!marks) for (int i = 0; i < bd.w * bd.h; i++) if (bd.st[i] == CS_QUESTION) bd.st[i] = CS_HIDDEN;
    dirty = 1;
}

static void activate(int id, unsigned now) {
    menu = -1; menu_sel = -1; bar_focus = -1; dirty = 1;
    switch (id) {
    case MI_NEW: new_game(); break;
    case MI_BEGINNER: level = LV_BEGINNER; new_game(); break;
    case MI_INTERMEDIATE: level = LV_INTERMEDIATE; new_game(); break;
    case MI_EXPERT: level = LV_EXPERT; new_game(); break;
    case MI_MARKS: do_marks_toggle(); break;
    case MI_BEST: open_dialog(DLG_BEST); break;
    case MI_EXIT: quit = 1; break;
    case MI_ABOUT: open_dialog(DLG_ABOUT); break;
    }
    (void)now;
}

static int cell_at(int lx, int ly, int *cx, int *cy) {
    int x = lx - lay.bd_x, y = ly - lay.bd_y;
    if (x < 0 || y < 0 || x >= bd.w * 16 || y >= bd.h * 16) return 0;
    *cx = x / 16; *cy = y / 16; return 1;
}
static int in_rect(int x, int y, int rx, int ry, int rw, int rh) { return x >= rx && y >= ry && x < rx + rw && y < ry + rh; }
static int on_face(int lx, int ly) { return in_rect(lx, ly, lay.face_x, lay.face_y, 26, 26); }

/* ---------------------------------------------------------------- dialogs */
static int dlg_x(void) { return (SCR_W - DLG_W) / 2; }
static int dlg_y(void) { return (SCR_H - ms_dlg_height(dlg)) / 2; }
static int dlg_button_at(int mx, int my) {
    int lx = mx - dlg_x(), ly = my - dlg_y();
    for (int b = 0; b < 2; b++) {
        if (b == 1 && dlg != DLG_BEST) continue;
        int x, y, w, h; ms_dlg_button(dlg, b, &x, &y, &w, &h);
        if (in_rect(lx, ly, x, y, w, h)) return b;
    }
    return -1;
}
static void dlg_press(int which) {                      /* a dialog button was clicked */
    if (dlg == DLG_NAME) {
        bt_set(&best, level, secs, name_len ? name : "Anonymous"); save_best();
        dlg = -1; open_dialog(DLG_BEST);
    } else if (dlg == DLG_BEST && which == 1) {
        bt_default(&best); save_best(); dirty = 1;
    } else { dlg = -1; dirty = 1; }
}

static void dialog_mouse(const Input *in) {
    int b = dlg_button_at(in->mx, in->my), l = in->buttons & 1, pl = pbuttons & 1;
    if (l && !pl) dlg_down = b;
    if (!l && pl) { int d = dlg_down; dlg_down = -1; if (d >= 0 && d == b) dlg_press(d); dirty = 1; }
    int hot = l ? (b == dlg_down ? b : -1) : -1;
    if (hot != dlg_hot) { dlg_hot = hot; dirty = 1; }
}

static void dialog_key(int k) {
    if (dlg == DLG_NAME) {
        if (k == K_ENTER) dlg_press(0);
        else if (k == K_ESC) dlg_press(0);
        else if (k == K_BACKSPACE) { if (name_len) name[--name_len] = 0; dirty = 1; }
        else if (k >= 32 && k < 127 && name_len < 15) { name[name_len++] = (char)k; name[name_len] = 0; dirty = 1; }
        return;
    }
    if (k == K_ENTER || k == K_ESC || k == ' ') { dlg = -1; dirty = 1; }
}

/* ---------------------------------------------------------------- menus */
static int next_item(int m, int i, int dir) {
    int n = ms_menu_count(m);
    for (int k = 0; k < n; k++) { i = (i + dir + n) % n; if (ms_menu_item(m, i)->id) return i; }
    return -1;
}
static void menu_key(int k, unsigned now) {
    if (menu < 0) {                                        /* bar focus, no menu dropped */
        return;
    }
    if (k == K_ESC || k == K_F10) { menu = -1; menu_sel = -1; dirty = 1; }
    else if (k == K_LEFT || k == K_RIGHT) { menu = menu ? 0 : 1; menu_sel = next_item(menu, -1, 1); dirty = 1; }
    else if (k == K_DOWN) { menu_sel = next_item(menu, menu_sel < 0 ? -1 : menu_sel, 1); dirty = 1; }
    else if (k == K_UP) { menu_sel = next_item(menu, menu_sel < 0 ? 0 : menu_sel, -1); dirty = 1; }
    else if (k == K_ENTER || k == ' ') { if (menu_sel >= 0) activate(ms_menu_item(menu, menu_sel)->id, now); }
    else if (k >= 'a' && k <= 'z') {
        for (int i = 0; i < ms_menu_count(menu); i++) {
            const MenuItem *it = ms_menu_item(menu, i);
            if (it->id) { char c = it->label[it->mnem]; if (c >= 'A' && c <= 'Z') c = (char)(c + 32); if (c == k) { activate(it->id, now); break; } }
        }
    }
}

static void menu_mouse(const Input *in, unsigned now) {
    int lx = in->mx - win_x, ly = in->my - win_y;
    int l = in->buttons & 1, pl = pbuttons & 1;
    int bar = ms_menubar_hit(&lay, lx, ly), it = menu >= 0 ? ms_menu_hit(&lay, menu, lx, ly) : -1;
    if (it >= 0 && !ms_menu_item(menu, it)->id) it = -1;
    if (menu >= 0 && it != menu_sel && (in->mx != pmx || in->my != pmy || (l && !pl))) { menu_sel = it; dirty = 1; }
    if (menu >= 0 && bar >= 0 && bar != menu && (l || menu_press)) { menu = bar; menu_sel = -1; dirty = 1; }
    if (l && !pl) {
        if (bar >= 0) {
            if (menu == bar) { menu = -1; menu_sel = -1; locked = 1; menu_press = 0; }
            else { menu = bar; menu_sel = -1; menu_press = 1; }
            dirty = 1;
        } else if (it >= 0) { menu_sel = it; dirty = 1; }
        else if (menu >= 0) { menu = -1; menu_sel = -1; locked = 1; dirty = 1; }
    }
    if (!l && pl) {
        if (menu >= 0 && it >= 0) activate(ms_menu_item(menu, it)->id, now);
        else if (menu >= 0 && bar < 0 && !menu_press) { menu = -1; menu_sel = -1; dirty = 1; }
        else if (menu >= 0 && bar < 0) { menu = -1; menu_sel = -1; dirty = 1; }
        menu_press = 0;
    }
}

/* ---------------------------------------------------------------- the board with the mouse */
static void set_press(int x, int y) { if (x != press_x || y != press_y) { press_x = x; press_y = y; dirty = 1; } }

static void board_mouse(const Input *in, unsigned now) {
    int lx = in->mx - win_x, ly = in->my - win_y;
    int b = in->buttons, pb = pbuttons;
    int l = b & 1, r = (b >> 1) & 1, m = (b >> 2) & 1, pl = pb & 1, pr = (pb >> 1) & 1, pm = (pb >> 2) & 1;
    int cx = -1, cy = -1, over = cell_at(lx, ly, &cx, &cy);
    int live = bd.state <= GS_PLAY;
    if (b == 0) { locked = 0; }
    if (locked) { return; }

    if (!pb && b) {                                              /* first button goes down */
        int bar = ms_menubar_hit(&lay, lx, ly);
        if (l && !r && on_face(lx, ly)) { face_hold = 1; face_in = 1; dirty = 1; }
        else if (l && bar >= 0) { menu = bar; menu_sel = -1; menu_press = 1; dirty = 1; }
        else if (live && over) {
            if (m || (l && r)) { chord = 1; hold = 0; set_press(cx, cy); }
            else if (l) { hold = 1; set_press(cx, cy); }
            else if (r) { if (mb_mark(&bd, cx, cy, marks)) dirty = 1; }
        }
    } else if (pb && b) {                                        /* still down: another button joined or the pointer moves */
        int join = (r && !pr && l) || (l && !pl && r) || (m && !pm);
        if (join && (hold || chord)) chord = 1;
        else if (join && !face_hold && live && over) { chord = 1; hold = 0; }
        else if (!hold && !chord && !face_hold && r && !pr && live && over) { if (mb_mark(&bd, cx, cy, marks)) dirty = 1; }
        if (hold || chord) { if (over) set_press(cx, cy); else set_press(-1, -1); }
    }
    if (face_hold) { int in_f = on_face(lx, ly); if (in_f != face_in) { face_in = in_f; dirty = 1; } }

    int released = (pl && !l) || (pr && !r) || (pm && !m);
    if (released) {
        if (chord) {
            if (over && live && mb_chord(&bd, cx, cy)) after_move(now);
            chord = hold = 0; set_press(-1, -1);
            if (b) locked = 1;
        } else if (hold && pl && !l) {
            if (over && live && mb_reveal(&bd, cx, cy)) after_move(now);
            hold = 0; set_press(-1, -1);
        }
        if (face_hold && pl && !l) {
            if (on_face(lx, ly)) new_game();
            face_hold = 0; dirty = 1;
        }
    }
    if (!b) { hold = chord = face_hold = 0; if (press_x >= 0) set_press(-1, -1); }
}

/* ---------------------------------------------------------------- keyboard on the board */
static void board_key(int k, unsigned now) {
    if (cur_x < 0) { cur_x = bd.w / 2; cur_y = bd.h / 2; dirty = 1; if (k >= K_UP && k <= K_LEFT) return; }
    switch (k) {
    case K_LEFT: if (cur_x > 0) cur_x--; dirty = 1; break;
    case K_RIGHT: if (cur_x < bd.w - 1) cur_x++; dirty = 1; break;
    case K_UP: if (cur_y > 0) cur_y--; dirty = 1; break;
    case K_DOWN: if (cur_y < bd.h - 1) cur_y++; dirty = 1; break;
    case ' ': case K_ENTER:
        if (bd.st[cur_y * bd.w + cur_x] == CS_OPEN) { if (mb_chord(&bd, cur_x, cur_y)) after_move(now); }
        else if (mb_reveal(&bd, cur_x, cur_y)) after_move(now);
        break;
    case 'c': if (mb_chord(&bd, cur_x, cur_y)) after_move(now); break;
    case 'f': if (mb_mark(&bd, cur_x, cur_y, marks)) dirty = 1; break;
    case 'm':
        if (marks && bd.state <= GS_PLAY) {
            int i = cur_y * bd.w + cur_x;
            if (bd.st[i] == CS_QUESTION) bd.st[i] = CS_HIDDEN;
            else if (bd.st[i] == CS_HIDDEN) bd.st[i] = CS_QUESTION;
            else if (bd.st[i] == CS_FLAG) { bd.st[i] = CS_QUESTION; bd.flags--; }
            dirty = 1;
        }
        break;
    }
}

/* ---------------------------------------------------------------- frame */
static void compose(void) {
    Surf scr = { R_fb, SCR_W, SCR_H };
    ms_fill(&scr, 0x808080);
    Surf ws = { win_px, lay.ww, lay.wh };
    View v;
    memset(&v, 0, sizeof v);
    v.b = &bd; v.level = level; v.marks = marks; v.time = secs;
    v.face_down = face_hold && face_in; v.menu = menu; v.menu_sel = menu_sel;
    v.press_x = press_x; v.press_y = press_y; v.press_chord = chord;
    v.cur_x = cur_x; v.cur_y = cur_y; v.active = dlg < 0;
    if (menu < 0 && bar_focus >= 0) v.menu_sel = -2 - bar_focus;
    ms_draw_window(&ws, &lay, &v);
    ms_blit(&scr, &ws, win_x, win_y);
    if (dlg >= 0) {
        Surf ds = { dlg_px, DLG_W, ms_dlg_height(dlg) };
        if (dlg == DLG_ABOUT) ms_draw_about(&ds, dlg_hot == 0);
        else if (dlg == DLG_BEST) ms_draw_best(&ds, &best, dlg_hot == 0, dlg_hot == 1);
        else ms_draw_name(&ds, level, name, (last_now / 500) % 2 == 0, dlg_hot == 0);
        ms_blit(&scr, &ds, dlg_x(), dlg_y());
    }
}

void app_init(unsigned seed) {
    level = LV_BEGINNER; marks = 1; quit = 0; dlg = menu = -1; menu_sel = -1; bar_focus = -1;
    pbuttons = 0; pmx = pmy = -1; locked = 0; cur_x = cur_y = -1;
    load_best();
    memset(&bd, 0, sizeof bd);
    bd.rng = seed ? seed : plat_seed();
    if (!bd.rng) bd.rng = 1;
    new_game();
    mb_init(&bd, bd.w, bd.h, bd.mines, bd.rng);
    dirty = 1;
}

int app_frame(const Input *in, unsigned now) {
    last_now = now;
    int moved = in->mx != pmx || in->my != pmy;
    if (dlg >= 0) {
        for (int i = 0; i < in->nkeys; i++) if (dlg >= 0) dialog_key(in->keys[i]);
        if (dlg >= 0) dialog_mouse(in);
    } else {
        for (int i = 0; i < in->nkeys; i++) {
            int k = in->keys[i];
            if (k == K_F2) { new_game(); menu = -1; continue; }
            if (k == K_F10) { if (menu >= 0) { menu = -1; menu_sel = -1; } else { menu = 0; menu_sel = next_item(0, -1, 1); } cur_x = -1; dirty = 1; continue; }
            if (k == K_ESC && menu < 0) { quit = 1; continue; }          /* nothing open: Esc leaves the game */
            if (menu >= 0) menu_key(k, now);
            else if (dlg < 0) board_key(k, now);
            if (dlg >= 0) break;
        }
        if (dlg < 0) {
            /* the window's close box (control-menu box, top left): a click leaves the game */
            if ((in->buttons & 1) && !(pbuttons & 1) && menu < 0 &&
                in_rect(in->mx - win_x, in->my - win_y, lay.sys_x, lay.sys_y, 18, 18)) quit = 1;
            else if (in->buttons != pbuttons || moved) {
                if (moved || in->buttons) { if (cur_x >= 0 && (in->buttons || moved) && pmx >= 0) { cur_x = cur_y = -1; dirty = 1; } }
                if (menu >= 0 || ((in->buttons & 1) && !(pbuttons & 1) && ms_menubar_hit(&lay, in->mx - win_x, in->my - win_y) >= 0 && !locked)) menu_mouse(in, now);
                else board_mouse(in, now);
            }
        }
    }
    if (dlg < 0 && running && bd.state == GS_PLAY) {
        int s = 1 + (int)((now - t_start) / 1000); if (s > 999) s = 999;
        if (s != secs) { secs = s; dirty = 1; }
    }
    if (moved) dirty = 1;
    { static unsigned blink; if (dlg == DLG_NAME && now / 500 != blink) { blink = now / 500; dirty = 1; } }
    pmx = in->mx; pmy = in->my; pbuttons = in->buttons;
    int flags = quit ? APP_QUIT : 0;
    if (dirty) {
        compose();
        Surf scr = { R_fb, SCR_W, SCR_H };
        ms_cursor(&scr, in->mx, in->my);
        dirty = 0; flags |= APP_REDRAW;
    }
    return flags;
}
