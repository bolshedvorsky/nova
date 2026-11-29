/*
 * gui - the `gui` shell command: start a desktop session of the GUI service (wm.c). The service shows the desktop and
 * starts Program Manager (/apps/progman.efi) as its first client; the command returns to the prompt when Program
 * Manager exits (File > Exit Nova).
 */
#include "gfx.h"
#include "cmd.h"
#include "fs.h"
#include "wm.h"
#include "klog.h"

static void cmd_gui(const char *args) {
    (void)args;
    int w, h;
    File *pm = fs_find_abs("apps/progman.efi");
    if (!pm || pm->isdir) { klog_err(KF_GUI, "/apps/progman.efi not found: the desktop cannot start"); puts_("gui: /apps/progman.efi not found (run make disk)\n"); return; }
    if (!os_gfx_open(&w, &h)) { klog_err(KF_GUI, "no graphics output: the desktop cannot start"); puts_("gui: no graphics output on this machine\n"); return; }
    if (wm_session("/apps/progman", "progman") < 0) puts_("gui: could not start Program Manager\n");
    os_gfx_close();
    klog_flush();
}

void gui_init(void) {
    static const Command cmds[] = {
        { "gui", "System", "gui", "open the desktop: Program Manager + windows (mouse + keyboard)", cmd_gui },
        { 0 }
    };
    cmd_register_all(cmds);
}
