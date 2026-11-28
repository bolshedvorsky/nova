/* "cc" module: the cc / run commands (the compiler itself is cc.c). */
#include "os.h"
#include "fs.h"
#include "cc.h"
#include "cmd.h"

static File *find_src(const char *args) {
    char name[PATHMAX]; int n = 0;
    while (*args == ' ') args++;
    while (*args && *args != ' ' && n < PATHMAX - 4) name[n++] = *args++;
    name[n] = 0;
    if (!n) { puts_("usage: cc <file.c>   (the .c is optional)\n"); return NULL; }
    File *f = fs_find(name);
    if (!f) { name[n] = '.'; name[n + 1] = 'c'; name[n + 2] = 0; f = fs_find(name); }
    if (!f) puts_("no such file\n");
    return f;
}

static void c_cc(const char *args) {
    File *f = find_src(args);
    if (!f || cc_compile(f->data)) return;
    puts_("ok: "); putnum((u64)cc_code_size()); puts_(" instructions\n");
}

static void c_run(const char *args) {
    File *f = find_src(args);
    if (!f || cc_compile(f->data)) return;
    long long r = cc_run();
    os_color(0x0E); puts_("[exit "); if (r < 0) { putc16('-'); r = -r; } putnum((u64)r); puts_("]\n"); os_reset_color();
}

void cc_cmds_init(void) {
    static const Command cmds[] = {
        { "cc",  "Programs", "cc <file>",  "compile a C file and report errors",           c_cc  },
        { "run", "Programs", "run <file>", "compile and run a C file (Ctrl-C/Esc stops)",  c_run },
        { 0 }
    };
    cmd_register_all(cmds);
}
