/* Finding the kernel's services protocol (nova/services.h) and handing the program its startup context. */
#include <limits.h>
#include <stddef.h>
#include <string.h>
#include <nova/services.h>
#include <nova/uefi.h>
#include "posix.h"

NovaServices *__nova_services(void) {
    static NovaServices *svc; static int tried;
    if (!tried) {
        static const EFI_GUID guid = NOVA_SERVICES_GUID_INIT;
        tried = 1;
        void *p = NULL;
        if (((EFI_STATUS (*)(const EFI_GUID *, void *, void **))nova_st->bs->fn[BS_LOCATE_PROTOCOL])(&guid, NULL, &p) == 0 && p) {
            NovaServices *s = p;
            if (s->version == NOVA_SERVICES_VERSION && s->size >= sizeof(NovaServices)) svc = s;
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
}
