/*
 * The Nova services protocol (kernel side): what native programs can ask of the kernel. The interface is declared in
 * libs/libc/include/nova/services.h (shared with the C library); services_init() installs it as a UEFI protocol, and
 * programs find it with LocateProtocol. See that header for the semantics of each function.
 */
#include "os.h"
#include "fs.h"
#include "../../libs/libc/include/nova/services.h"
#include "../gui/wm.h"

#define E_NOENT  2
#define E_NOEXEC 8
#define E_RANGE  34
#define ENVBLK   10240                       /* >= 32 variables of up to 32 + 256 bytes */

typedef struct { u32 a; u16 b, c; u8 d[8]; } Guid;
static const Guid services_guid = NOVA_SERVICES_GUID_INIT;

/* ---- the context handed to a program that is about to start: a snapshot taken by os_exec ---- */
static char ctx_cwd[PATHMAX + 2];
static char ctx_env[ENVBLK];

static void make_abs(char *out, const char *cwd) {          /* kernel "a/b" -> program "/a/b" */
    int n = 0; out[n++] = '/';
    while (*cwd && n < PATHMAX + 1) out[n++] = *cwd++;
    out[n] = 0;
}

void services_child_begin(void) {
    make_abs(ctx_cwd, fs_cwd());
    if (dos_env_export(ctx_env, ENVBLK) < 0) ctx_env[0] = ctx_env[1] = 0;
}

static int svc_get_context(char *cwd, u64 cwdmax, char *env, u64 envmax) {
    int rc = 0;
    if (cwd && cwdmax) {
        u64 n = 0; while (ctx_cwd[n] && n + 1 < cwdmax) { cwd[n] = ctx_cwd[n]; n++; }
        cwd[n] = 0; if (ctx_cwd[n]) rc = -E_RANGE;
    }
    if (env && envmax) {
        u64 n = 0, i = 0;                                       /* copy whole NAME=value strings that fit */
        while (ctx_env[i]) {
            u64 l = 0; while (ctx_env[i + l]) l++;
            if (n + l + 2 > envmax) { rc = -E_RANGE; break; }
            for (u64 k = 0; k <= l; k++) env[n + k] = ctx_env[i + k];
            n += l + 1; i += l + 1;
        }
        if (n < envmax) env[n++] = 0;
        if (n < envmax) env[n] = 0;
    }
    return rc;
}

/* ---- temporary command context: the shell's cwd and environment are swapped for the duration of a call ---- */
typedef struct { char cwd[PATHMAX]; int has_cwd; char *env; } Saved;

static int ctx_push(Saved *sv, const char *cwd, const char *env) {
    sv->has_cwd = 0; sv->env = NULL;
    if (cwd) {
        const char *old = fs_cwd(); int i = 0;
        while (old[i] && i < PATHMAX - 1) { sv->cwd[i] = old[i]; i++; }
        sv->cwd[i] = 0;
        if (!fs_chdir(cwd)) return -E_NOENT;
        sv->has_cwd = 1;
    }
    if (env) {
        sv->env = os_alloc(ENVBLK);
        if (sv->env && dos_env_export(sv->env, ENVBLK) >= 0) dos_env_import(env);
        else { os_free(sv->env); sv->env = NULL; }
    }
    return 0;
}
static void ctx_pop(Saved *sv) {
    if (sv->has_cwd) fs_setcwd_abs(sv->cwd);
    if (sv->env) { dos_env_import(sv->env); os_free(sv->env); sv->env = NULL; }
}

/* ---- protocol functions ---- */
static int svc_run_command(const char *line, const char *cwd, const char *env, const char *input, u64 inlen,
                           char *out, u64 outmax, u64 *outlen) {
    Saved sv; UINTN n = 0;
    if (outlen) *outlen = 0;
    disk_rescan();                                           /* the caller may have written files behind our back */
    int rc = ctx_push(&sv, cwd, env);
    if (rc) return 127;
    dos_exec_ex(line, input, (UINTN)inlen, out, (UINTN)outmax, &n);
    int status = dos_status;
    ctx_pop(&sv);
    disk_rescan();
    if (outlen) *outlen = n;
    return status & 0xFF;
}

static int svc_getcwd(char *buf, u64 max) {
    char tmp[PATHMAX + 2]; make_abs(tmp, fs_cwd());
    u64 n = 0; while (tmp[n]) n++;
    if (n + 1 > max) return -E_RANGE;
    for (u64 i = 0; i <= n; i++) buf[i] = tmp[i];
    return 0;
}
static int svc_chdir(const char *path) { return fs_chdir(path) ? 0 : -E_NOENT; }
static int svc_getenv(const char *name, char *value, u64 max) { return dos_env_get(name, value, (UINTN)max); }
static int svc_setenv(const char *name, const char *value) { dos_env_set(name, value); return 0; }
static int svc_environ(char *block, u64 max) { return dos_env_export(block, (UINTN)max); }
static void svc_rescan(void) { disk_rescan(); }
static u64 svc_ms(void) { return os_ms64(); }

typedef struct { File *f; const char *cmdline; u64 *status; int ran; } SpawnJob;
static void spawn_job(void *p) {
    SpawnJob *j = p;
    j->ran = j->f->big ? os_exec_file(j->f->name, j->f->disksize, j->cmdline, j->status)
                       : os_exec(j->f->data, j->f->len, j->cmdline, j->status);
}

static int svc_spawn(const char *path, const char *cmdline, const char *cwd, const char *env,
                     char *out, u64 outmax, u64 *outlen, u64 *status) {
    Saved sv; UINTN n = 0; u64 st = 0;
    if (outlen) *outlen = 0;
    disk_rescan();
    File *f = fs_find(path);
    if (!f || f->isdir) {                                    /* try with ".efi" */
        char p[PATHMAX + 6]; int i = 0;
        while (path[i] && i < PATHMAX - 1) { p[i] = path[i]; i++; }
        p[i++] = '.'; p[i++] = 'e'; p[i++] = 'f'; p[i++] = 'i'; p[i] = 0;
        f = fs_find(p);
    }
    if (!f || f->isdir) return -E_NOENT;
    int rc = ctx_push(&sv, cwd, env);
    if (rc) return rc;
    SpawnJob j = { f, cmdline, &st, 0 };
    dos_capture(spawn_job, &j, out, (UINTN)outmax, &n);
    ctx_pop(&sv);
    if (outlen) *outlen = n;
    if (status) *status = st;
    return j.ran ? 0 : -E_NOEXEC;
}

static int svc_pointer(unsigned int *x, unsigned int *y, unsigned int *b) { return os_tablet(x, y, b); }

static NovaServices services = {
    NOVA_SERVICES_VERSION, sizeof(NovaServices),
    svc_get_context, svc_run_command, svc_getcwd, svc_chdir, svc_getenv, svc_setenv, svc_environ,
    svc_rescan, svc_spawn, svc_ms,
    &nova_gui,
    svc_pointer,
};

/* The GUI service starts every client program through here (on the client's own task stack). */
int gui_run_program(const char *path, const char *cmdline) {
    u64 status = 0;
    return svc_spawn(path, cmdline, NULL, NULL, NULL, 0, NULL, &status);
}

void services_init(void) {
    services_child_begin();
    os_install_protocol(&services_guid, &services);
}
