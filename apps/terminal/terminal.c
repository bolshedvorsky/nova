/*
 * terminal.efi - a windowed text terminal, a client of the GUI service.
 *
 * It draws a character grid (the GUI's 5x7 font in 6x10 cells) into its own resizable window and runs whatever is typed
 * there through the services protocol: run_command executes any shell command line (built-ins, pipes, redirection,
 * batch files, native programs) and returns its console output, which is appended to the scrollback. Line editing,
 * history and scrolling are done here. Programs that need the whole screen and the keyboard (editors, nc, games, the
 * nested prompt) cannot run inside a window: those are handed to the service's run_console, which leaves graphics for
 * them and comes back. Limits: a command cannot be interrupted while it runs (the terminal is busy until it ends) and
 * programs that read the keyboard while their output is captured will wait for a key on the real console.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include "gfx.h"
#include "guicli.h"

#define CELL_W   6
#define CELL_H   10
#define MAXCOLS  106
#define NLINES   400                     /* scrollback, in lines */
#define HIST     32
#define LINEMAX  200
#define OUTMAX   32768

static char lines[NLINES][MAXCOLS + 1];  /* ring of finished lines */
static int  nl, first;                   /* count and index of the oldest */
static int  cur_len;                     /* length of the line being filled by output */
static char curline[MAXCOLS + 1];
static int  cols = 76, rows = 23, scroll;   /* grid size; scroll = lines the view is above the bottom */
static char inp[LINEMAX + 1]; static int inlen, incur;
static char hist[HIST][LINEMAX + 1]; static int nhist, hpos;
static char cwd[256] = "/";
static NovaGui *gui; static int win, dirty = 1, quit;
static char outbuf[OUTMAX];

/* ---- scrollback ---- */
static void push_line(void) {
    curline[cur_len] = 0;
    int at = (first + nl) % NLINES;
    if (nl == NLINES) { first = (first + 1) % NLINES; at = (first + nl - 1) % NLINES; } else nl++;
    memcpy(lines[at], curline, (size_t)cur_len + 1);
    cur_len = 0; dirty = 1;
}
static void put_char(char c) {
    if (c == '\r') return;
    if (c == '\n') { push_line(); return; }
    if (c == '\t') { do put_char(' '); while (cur_len % 8); return; }
    if ((unsigned char)c < 32 || (unsigned char)c > 126) c = '?';
    if (cur_len >= cols) push_line();                    /* wrap at the width the window has now */
    curline[cur_len++] = c;
}
static void put_str(const char *s) { for (; *s; s++) put_char(*s); }
static void put_text(const char *s, unsigned long n) { for (unsigned long i = 0; i < n; i++) put_char(s[i]); }
static void end_line(void) { if (cur_len) push_line(); }
static void clear_screen(void) { nl = first = cur_len = scroll = 0; dirty = 1; }

/* ---- the prompt ---- */
static void prompt_text(char *p) { snprintf(p, 280, "nova:%s> ", cwd); }

/* ---- drawing ---- */
static void draw_row(int row, const char *s, int len, u32 fg) {
    char ch[2] = { 0, 0 };
    for (int i = 0; i < len && i < cols; i++) { ch[0] = s[i]; if (s[i] != ' ') gfx_text(i * CELL_W, row * CELL_H + 1, ch, fg); }
}
static void draw(void) {
    NovaGuiSurface sf; gui->get_surface(win, &sf);
    gfx_target(sf.pixels, sf.width, sf.height, sf.stride);
    gfx_rect(0, 0, sf.width, sf.height, C_BLACK);
    char pr[300]; prompt_text(pr);
    int plen = (int)strlen(pr);
    /* the visible lines are the finished lines, the partial output line (if any), then the input line */
    int total = nl + (cur_len ? 1 : 0) + 1;
    int bottom = total - scroll;                             /* index just after the last visible line */
    int top = bottom - rows; if (top < 0) top = 0;
    for (int k = top; k < bottom && k < total; k++) {
        int row = k - top;
        if (k < nl) { const char *l = lines[(first + k) % NLINES]; draw_row(row, l, (int)strlen(l), C_GRAY); }
        else if (k == nl && cur_len) draw_row(row, curline, cur_len, C_GRAY);
        else {                                               /* the input line: prompt + text, the tail stays visible */
            char full[600]; snprintf(full, sizeof full, "%s%s", pr, inp);
            int pos = plen + incur, off = pos >= cols ? pos - cols + 1 : 0, len = (int)strlen(full);
            draw_row(row, full + off, len - off, C_GRAY);
            if (plen > off) draw_row(row, pr + off, plen - off, C_GREEN);        /* the prompt part again, in green */
            if (scroll == 0) {
                int cx = (pos - off) * CELL_W;
                gfx_rect(cx, row * CELL_H, CELL_W, CELL_H, C_GRAY);
                char under[2] = { full[pos] ? full[pos] : ' ', 0 };
                if (under[0] != ' ') gfx_text(cx, row * CELL_H + 1, under, C_BLACK);
            }
        }
    }
    gui->present(win, 0, 0, 0, 0);
}

/* ---- running commands ---- */
static const char *interactive[] = { "edit", "nano", "nc", "ed", "command", "doom", "realms", "winmine", "apps/doom", "apps/realms", "apps/winmine", NULL };
static int needs_console(const char *line) {
    char w[40]; int n = 0;
    while (*line == ' ') line++;
    while (*line && *line != ' ' && n < 39) { char c = *line++; w[n++] = c >= 'A' && c <= 'Z' ? (char)(c + 32) : c; }
    w[n] = 0;
    for (int i = 0; interactive[i]; i++) if (!strcmp(w, interactive[i])) return 1;
    return 0;
}
/* cd inside the terminal: chdir on the program's own directory (the shell's is untouched). */
static void do_cd(const char *arg) {
    while (*arg == ' ') arg++;
    if (!*arg) { put_str(cwd); put_char('\n'); return; }
    if (chdir(arg) != 0) { put_str("The system cannot find the path specified.\n"); return; }
    if (!getcwd(cwd, sizeof cwd)) strcpy(cwd, "/");
}
static void run_line(const char *raw) {
    char line[LINEMAX + 1]; strncpy(line, raw, LINEMAX); line[LINEMAX] = 0;
    char *s = line; while (*s == ' ') s++;
    int n = (int)strlen(s); while (n && s[n - 1] == ' ') s[--n] = 0;
    if (!*s) return;
    if (!strcmp(s, "exit")) { quit = 1; return; }
    if (!strcmp(s, "cls") || !strcmp(s, "clear")) { clear_screen(); return; }
    if ((s[0] == 'c' || s[0] == 'C') && (s[1] == 'd' || s[1] == 'D') && (s[2] == ' ' || !s[2])) { do_cd(s + 2); return; }
    NovaServices *svc = gui_services();
    if (!svc) { put_str("terminal: no services protocol\n"); return; }
    if (needs_console(s)) {
        if (svc->shell_chdir) svc->shell_chdir(cwd);
        gui->run_console(s);
        return;
    }
    unsigned long long got = 0;
    int st = svc->run_command(s, cwd, NULL, NULL, 0, outbuf, sizeof outbuf - 1, &got);
    put_text(outbuf, (unsigned long)got);
    end_line();
    (void)st;
}
static void submit(void) {
    char pr[300]; prompt_text(pr);
    put_str(pr); put_str(inp); end_line();
    if (inlen && (!nhist || strcmp(hist[(nhist - 1) % HIST], inp))) { strcpy(hist[nhist % HIST], inp); nhist++; }
    hpos = nhist;
    char cmd[LINEMAX + 1]; strcpy(cmd, inp);
    inp[0] = 0; inlen = incur = 0; scroll = 0;
    run_line(cmd);
    dirty = 1;
}

/* ---- keyboard ---- */
static void set_input(const char *s) { strncpy(inp, s, LINEMAX); inp[LINEMAX] = 0; inlen = incur = (int)strlen(inp); }
static void history(int dir) {
    int lo = nhist > HIST ? nhist - HIST : 0, np = hpos + dir;
    if (np < lo || np > nhist) return;
    hpos = np;
    if (hpos == nhist) set_input(""); else set_input(hist[hpos % HIST]);
}
static void key(int sc, int c) {
    dirty = 1;
    if (sc == 0) {
        if (c == 13 || c == 10) { submit(); return; }
        if (c == 8) { if (incur > 0) { memmove(inp + incur - 1, inp + incur, (size_t)(inlen - incur + 1)); incur--; inlen--; } scroll = 0; return; }
        if (c >= 32 && c < 127 && inlen < LINEMAX) { memmove(inp + incur + 1, inp + incur, (size_t)(inlen - incur + 1)); inp[incur++] = (char)c; inlen++; scroll = 0; return; }
        return;
    }
    switch (sc) {
    case 1: history(-1); break;                              /* up */
    case 2: history(1); break;                               /* down */
    case 3: if (incur < inlen) incur++; break;               /* right */
    case 4: if (incur > 0) incur--; break;                   /* left */
    case 5: incur = 0; break;                                /* home */
    case 6: incur = inlen; break;                            /* end */
    case 8: if (incur < inlen) { memmove(inp + incur, inp + incur + 1, (size_t)(inlen - incur)); inlen--; } break;   /* delete */
    case 9: scroll += rows - 1; { int max = nl + (cur_len ? 1 : 0); if (scroll > max) scroll = max; } break;        /* page up */
    case 10: scroll -= rows - 1; if (scroll < 0) scroll = 0; break;                                              /* page down */
    case 0x17: set_input(""); break;                         /* Esc clears the line */
    default: break;
    }
}

static void fit_grid(const NovaGuiSurface *sf) {
    cols = sf->width / CELL_W; rows = sf->height / CELL_H;
    if (cols > MAXCOLS) cols = MAXCOLS;
    if (cols < 10) cols = 10;
    if (rows < 3) rows = 3;
}

#ifdef NOVA_HOST_TEST
/* Dump the visible grid as text (for the host tests). */
void terminal_test_dump(char *out, int max) {
    char pr[300]; prompt_text(pr);
    int total = nl + (cur_len ? 1 : 0) + 1, bottom = total - scroll, top = bottom - rows; if (top < 0) top = 0;
    int o = 0;
    for (int k = top; k < bottom && k < total; k++) {
        const char *l = k < nl ? lines[(first + k) % NLINES] : (k == nl && cur_len) ? curline : NULL;
        char full[600]; if (!l) { snprintf(full, sizeof full, "%s%s", pr, inp); l = full; }
        int len = (int)strlen(l); if (k == nl && cur_len) len = cur_len;
        o += snprintf(out + o, (size_t)(max - o), "|%.*s\n", len, l);
    }
}
#endif

int main(int argc, char **argv) {
    (void)argc; (void)argv;
    gui = gui_get();
    if (!gui) { puts("terminal: the GUI service is not available (start the desktop with `gui`)"); return 1; }
    win = gui->create_window("Terminal", 456, 230, NGUI_WF_RESIZABLE);
    if (win < 0) { puts("terminal: no desktop session (start it with `gui`)"); return 1; }
    gui->move_window(win, 60, 50);
    gui->set_icon(win, IC_PROMPT);
    if (!getcwd(cwd, sizeof cwd)) strcpy(cwd, "/");
    NovaGuiSurface sf; gui->get_surface(win, &sf); fit_grid(&sf);
    put_str("Nova Terminal - type a command; `exit` closes the window.\n");
    while (!quit) {
        if (dirty) { dirty = 0; draw(); }
        NovaGuiEvent ev;
        int r = gui->wait_event(&ev, -1);
        if (r <= 0) break;
        do {
            if (ev.type == NGUI_EV_CLOSE) quit = 1;
            else if (ev.type == NGUI_EV_KEY) key(ev.a, ev.b);
            else if (ev.type == NGUI_EV_RESIZE) { gui->get_surface(win, &sf); fit_grid(&sf); dirty = 1; }
            else if (ev.type == NGUI_EV_FOCUS) dirty = 1;
        } while (!quit && gui->poll_event(&ev) > 0);
    }
    gui->destroy_window(win);
    return 0;
}
