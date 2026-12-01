/*
 * nova/gui.h - the Nova GUI service: windows, pointer and keyboard focus, event routing, for native programs.
 *
 * The GUI is a SYSTEM SERVICE inside the kernel (src/gui), not an application. It owns the screen, the pointer and the
 * keyboard, draws the window frames (Windows 3.1 look), composes the windows' pixel surfaces onto the 640x400 logical
 * desktop (which the kernel scales to the display) and sends each client the input that belongs to it. Program Manager,
 * Clock, Calculator and Terminal are ordinary programs that are clients of this service.
 *
 * A client finds the table through the services protocol (nova/services.h): NovaServices.gui, which is NULL (or beyond
 * NovaServices.size) when the kernel is older. The table is versioned like the services protocol: new functions are only
 * ever appended; check `offsetof(NovaGui, fn) < gui->size`. Functions return >= 0 on success and -errno on failure.
 *
 * Model
 *   - A window has a client area of w*h pixels backed by a SURFACE: 32-bit pixels, 0x00RRGGBB (BGRX in memory), the
 *     memory is shared (same address space): the client draws straight into it and tells the service with present().
 *     The service allocates the memory; the client owns the CONTENT. After a RESIZE event call get_surface() again.
 *   - The service draws the frame (title bar, borders, system/minimise/maximise buttons) around the client area unless
 *     NGUI_WF_NOFRAME is given. Moving, raising, focusing, minimising, maximising and resizing by the user are done
 *     by the service; the client is told with events. Clicking the close gadget sends NGUI_EV_CLOSE; the client decides.
 *   - Every window has its own event queue. wait_event() returns the next event of ANY window of the calling client.
 *   - Clients are cooperative tasks (see docs/DIRECTIONS.md): a client runs until it calls wait_event() (or present(),
 *     which may yield too). A client that never waits freezes the desktop.
 *   - Coordinates in mouse events are relative to the window's client area.
 */
#ifndef NOVA_GUI_H
#define NOVA_GUI_H

#define NOVA_GUI_VERSION 1

enum {                                   /* NovaGuiEvent.type */
    NGUI_EV_NONE = 0,
    NGUI_EV_KEY,                         /* a = UEFI scan code (arrows, F-keys, ...), b = Unicode character (0 if none) */
    NGUI_EV_MOUSE,                       /* the pointer moved: a, b = x, y in the client area, c = button mask now */
    NGUI_EV_BUTTON,                      /* a, b = x, y; c = button mask now (bit0 left, bit1 right); d = mask that changed */
    NGUI_EV_FOCUS,                       /* a = 1 the window got the keyboard focus, 0 it lost it */
    NGUI_EV_CLOSE,                       /* the user asked to close the window (close gadget, system menu) */
    NGUI_EV_RESIZE,                      /* a, b = new client size; the surface changed: call get_surface() */
    NGUI_EV_WHEEL                        /* the wheel turned over the client area: a, b = x, y; c = notches (positive = down) */
};

typedef struct NovaGuiEvent {
    int type;
    int win;                             /* the window the event is for */
    int a, b, c, d;
    unsigned int ms;                     /* time stamp: service milliseconds */
} NovaGuiEvent;

enum {                                   /* create_window flags */
    NGUI_WF_RESIZABLE  = 1,              /* has a maximise button and can be resized at the borders */
    NGUI_WF_NOFRAME    = 2,              /* no title bar or border: the client draws everything (Program Manager) */
    NGUI_WF_DESKTOP    = 4,              /* lowest layer, placed at 0,0, never raised above other windows */
    NGUI_WF_FULLSCREEN = 8,              /* exclusive: only this window is shown, all input goes to it (games) */
    NGUI_WF_NOMIN      = 16              /* no minimise button */
};

enum { NGUI_NORMAL = 0, NGUI_MINIMIZED = 1, NGUI_MAXIMIZED = 2 };      /* set_state / NovaGuiInfo.state */
enum { NGUI_LAUNCH_SINGLE = 1 };         /* launch(): if the program is already running, show its windows instead */

typedef struct NovaGuiSurface {
    unsigned int *pixels;                /* width*height pixels (rows `stride` pixels apart) */
    int width, height, stride;
} NovaGuiSurface;

typedef struct NovaGuiInfo {
    int x, y;                            /* top-left of the client area on the desktop */
    int width, height;                   /* client area size */
    unsigned int flags;
    int state;                           /* NGUI_NORMAL / MINIMIZED / MAXIMIZED */
    int focused;                         /* 1 if this window has the keyboard focus */
} NovaGuiInfo;

/* One row of the process list (96 bytes). flags bit 0 = the kernel itself. mem_kb is an estimate (stack + window surfaces). */
typedef struct NovaGuiProc {
    unsigned int id, flags, windows, cpu_ms, start_ms, mem_kb;
    unsigned long long disk_read, disk_write, net_rx, net_tx;
    char name[40];
} NovaGuiProc;

/* System-wide numbers (64 bytes). net_present is 0 until there is networking. */
typedef struct NovaGuiSys {
    unsigned int uptime_ms, tasks, windows, heap_kb, heap_peak_kb, net_present;
    unsigned long long disk_read, disk_write, disk_ops, net_rx, net_tx;
} NovaGuiSys;

typedef struct NovaGui {
    unsigned int version;                /* NOVA_GUI_VERSION */
    unsigned int size;                   /* sizeof(NovaGui) in the kernel that built it */

    /* Create a window with a w*h client area; returns its handle (> 0) or -errno (-ENODEV: no desktop session is
     * running, i.e. the program was not started from the `gui` desktop). */
    int (*create_window)(const char *title, int w, int h, unsigned int flags);
    int (*destroy_window)(int win);
    int (*get_surface)(int win, NovaGuiSurface *s);
    /* The client changed the pixels in the rectangle (w <= 0: the whole window): show them. */
    int (*present)(int win, int x, int y, int w, int h);

    /* Next event of any window of this client. Waits up to timeout_ms (0 = just look, < 0 = until one arrives) by
     * yielding to the service so that other clients and the pointer keep running. Returns 1 with *ev filled, 0 on
     * timeout, -errno if the client has no windows and would wait forever. */
    int (*wait_event)(NovaGuiEvent *ev, int timeout_ms);
    int (*poll_event)(NovaGuiEvent *ev); /* wait_event with timeout 0 */

    int (*set_title)(int win, const char *title);
    int (*set_icon)(int win, int icon);  /* icon number of src/gui/gfx.h (IC_*) shown when the window is minimised */
    int (*move_window)(int win, int x, int y);          /* top-left of the FRAME on the desktop (clamped to the screen) */
    int (*resize_window)(int win, int w, int h);        /* new client size; queues NGUI_EV_RESIZE */
    int (*raise_window)(int win);
    int (*focus_window)(int win);
    int (*set_state)(int win, int state);
    int (*get_info)(int win, NovaGuiInfo *info);
    int (*set_fullscreen)(int win, int on);             /* switch a window into / out of exclusive full-screen mode */
    void (*screen_size)(int *w, int *h);                /* the logical desktop below the taskbar (screen/2 pixels: 960x600 at 1920x1200) */

    /* Start another client program ("/apps/clock") as a task of the desktop; returns at once (>= 0) or -errno. */
    int (*launch)(const char *path, const char *cmdline, unsigned int flags);
    /* Leave the graphics, run a command line on the text console (editors, nc, games, the nested prompt), wait for a
     * key and come back. Every client is paused meanwhile. Returns the shell's exit status. */
    int (*run_console)(const char *cmdline);
    unsigned int (*ms)(void);            /* service milliseconds, the clock events are stamped with */

    /* Activity Monitor. proc_info fills row `index` of the process list (0 = the kernel, then the client tasks) and
     * returns 1, or 0 past the last row. sys_info fills the system-wide numbers. Counters only grow. */
    int (*proc_info)(int index, NovaGuiProc *p);
    void (*sys_info)(NovaGuiSys *s);

    /* System clipboard: UTF-8 text shared by all clients (at most 65536 bytes). clip_set replaces it (0 or -errno);
     * clip_get copies up to `cap` bytes into `buf` (NULL asks only) and returns the full length. */
    int (*clip_set)(const char *data, unsigned int len);
    int (*clip_get)(char *buf, unsigned int cap);
} NovaGui;

#endif
