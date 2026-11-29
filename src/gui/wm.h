#ifndef WM_H
#define WM_H
/*
 * The GUI service (window manager + compositor + input router + client scheduler), see wm.c and nova/gui.h.
 */
#include "../../libs/libc/include/nova/gui.h"

/* Run a desktop session: show the desktop, start `shell_prog` (Program Manager) as the first client and keep serving
 * until that client exits; then ask the remaining clients to close. Graphics must already be open (os_gfx_open).
 * Returns 0, or -1 if the first client could not be started. */
int wm_session(const char *shell_prog, const char *cmdline);

extern NovaGui nova_gui;                 /* the client API table published in NovaServices.gui */

/* Platform hook: run a client program to completion (spawn it as a UEFI image). Called on the client's own stack.
 * Implemented by the kernel (services.c) and replaced by the host tests. */
int gui_run_program(const char *path, const char *cmdline);

/* For tests: describe the i-th window from the back of the z-order; returns 0 when i is out of range. */
typedef struct { char title[40]; int x, y, w, h, state, focused, owner; unsigned flags; } WmDebug;
int wm_debug_window(int i, WmDebug *d);
int wm_debug_selected_min(void);
#endif
