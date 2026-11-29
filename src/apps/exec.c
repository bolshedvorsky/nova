/* "exec" module: run native UEFI (ARM64 .efi) programs stored on the disk. */
#include "os.h"
#include "fs.h"
#include "cmd.h"
#include "klog.h"

static int ends_efi(const char *n) {
    int l = 0; while (n[l]) l++;
    return l > 4 && n[l - 4] == '.' && (n[l - 3] | 32) == 'e' && (n[l - 2] | 32) == 'f' && (n[l - 1] | 32) == 'i';
}

static void c_exec(const char *args) {
    char name[PATHMAX]; int n = 0;
    while (*args == ' ') args++;
    while (*args && *args != ' ' && n < PATHMAX - 6) name[n++] = *args++;
    name[n] = 0;
    while (*args == ' ') args++;
    if (!n) { puts_("usage: exec <program[.efi]> [arguments]\n"); return; }
    File *f = fs_find(name);
    if (!f && !ends_efi(name)) { name[n] = '.'; name[n + 1] = 'e'; name[n + 2] = 'f'; name[n + 3] = 'i'; name[n + 4] = 0; f = fs_find(name); }
    if (!f || f->isdir) { dos_status = 127; klog_warn(KF_EXEC, "no such program: %s", name); puts_("no such program\n"); return; }
    char cmdline[300]; int k = 0;
    for (const char *p = fs_base(f->name); *p && k < 120; p++) cmdline[k++] = *p;       /* argv[0], like a UEFI shell */
    if (*args) { cmdline[k++] = ' '; for (; *args && k < 299; args++) cmdline[k++] = *args; }
    cmdline[k] = 0;
    u64 status = 0;
    int ran = f->big ? os_exec_file(f->name, f->disksize, cmdline, &status) : os_exec(f->data, f->len, cmdline, &status);
    dos_status = ran ? (int)(status & 0xFF) : 126;
    if (!ran) {
        klog_err(KF_EXEC, "cannot start /%s: not a valid ARM64 UEFI application (status 0x%llx)", f->name, status);
        os_color(0x0C); puts_("cannot start program: not a valid ARM64 UEFI application (firmware status 0x");
        for (int i = 15; i >= 0; i--) putc16("0123456789abcdef"[(status >> (4 * i)) & 15]);
        puts_(")\n"); os_reset_color(); return;
    }
    os_color(0x0E); puts_("[exit 0x");
    int started = 0;
    for (int i = 15; i >= 0; i--) { int d = (int)((status >> (4 * i)) & 15); if (d || started || i == 0) { putc16("0123456789abcdef"[d]); started = 1; } }
    puts_("]\n"); os_reset_color();
}

void exec_init(void) {
    static const Command cmds[] = {
        { "exec", "Programs", "exec <program.efi> [args]", "run a native ARM64 UEFI program (or just type its name)", c_exec },
        { 0 }
    };
    cmd_register_all(cmds);
}
