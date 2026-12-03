/* Finding the kernel's services protocol (nova/services.h) and handing the program its startup context. */
#include <limits.h>
#include <stddef.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <sys/random.h>
#include <unistd.h>
#include <nova/services.h>
#include <nova/uefi.h>
#include "posix.h"
#include "internal.h"

NovaServices *__nova_services(void) {
    static NovaServices *svc; static int tried;
    if (!tried) {
        static const EFI_GUID guid = NOVA_SERVICES_GUID_INIT;
        tried = 1;
        void *p = NULL;
        if (((EFI_STATUS (*)(const EFI_GUID *, void *, void **))nova_st->bs->fn[BS_LOCATE_PROTOCOL])(&guid, NULL, &p) == 0 && p) {
            NovaServices *s = p;
            /* the table only ever grows: a newer kernel is fine */
            if (s->version >= NOVA_SERVICES_VERSION && s->size >= sizeof(NovaServices)) svc = s;
        }
    }
    return svc;
}

/* crt0: cwd + environment from the kernel; without the protocol (a program run by some other loader) the program
 * starts in the root with an empty environment. */
void __nova_start_context(void) {   /* declared in internal.h */
    char cwd[PATH_MAX], env[10240];
    NovaServices *s = __nova_services();
    cwd[0] = 0; env[0] = env[1] = 0;
    if (s) s->get_context(cwd, sizeof cwd, env, sizeof env);
    __nova_cwd_init(cwd[0] ? cwd : "/");
    __nova_env_init(env);
    if (s && s->read_stdin(0, NULL, 0) >= 0) {                 /* something is piped in: it becomes descriptor 0 */
        char chunk[4096], *all = NULL;
        size_t len = 0;
        long long n;
        while ((n = s->read_stdin(len, chunk, sizeof chunk)) > 0) {
            char *more = realloc(all, len + (size_t)n);
            if (!more) break;
            all = more;
            memcpy(all + len, chunk, (size_t)n);
            len += (size_t)n;
        }
        __nova_stdin_piped(all, len);
    }
}

ssize_t getrandom(void *buf, size_t len, unsigned flags) {
    NovaServices *s = __nova_services();
    (void)flags;                                    /* it never blocks */
    if (!s) { errno = ENOSYS; return -1; }
    if (len > 1 << 20) len = 1 << 20;
    if (s->entropy(buf, len) < 0) { errno = EFAULT; return -1; }
    return (ssize_t)len;
}
int getentropy(void *buf, size_t len) {
    if (len > 256) { errno = EIO; return -1; }
    return getrandom(buf, len, 0) < 0 ? -1 : 0;
}
