/* The module list. Add a line here to plug a new module into the kernel. */
#include "os.h"
#include "cmd.h"

const Module modules[] = {
    { "core", "kernel built-ins: help, edit, color, calc, system control", kernel_init },
    { "dos",  "DOS-style tools, pipes, redirection, batch files",         dos_init    },
    { "cc",   "MiniC compiler: cc, run",                                  cc_cmds_init },
    { "exec", "run native ARM64 programs (.efi)",                         exec_init   },
    { "display", "screen resolution: mode",                              display_init },
    { "edit", "full-screen text editor",                                  edit_init   },
    { "nc",   "Nova Commander file manager",                            nc_init     },
    { "gui",  "Program Manager desktop (mouse + keyboard)",             gui_init    },
};
const int n_modules = (int)(sizeof modules / sizeof modules[0]);

void modules_init(void) {
    for (int i = 0; i < n_modules; i++) { cmd_set_module(modules[i].name); modules[i].init(); }
    cmd_set_module("");
}
