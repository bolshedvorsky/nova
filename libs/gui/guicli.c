/* guicli: locating the services protocol (and with it the GUI service) from a native program. */
#include <stddef.h>
#include <nova/uefi.h>
#include "guicli.h"

NovaServices *gui_services(void) {
    static NovaServices *svc; static int tried;
    if (!tried) {
        static const EFI_GUID guid = NOVA_SERVICES_GUID_INIT;
        void *p = NULL;
        tried = 1;
        if (((EFI_STATUS (*)(const EFI_GUID *, void *, void **))nova_st->bs->fn[BS_LOCATE_PROTOCOL])(&guid, NULL, &p) == 0 && p) svc = p;
    }
    return svc;
}

NovaGui *gui_get(void) {
    NovaServices *s = gui_services();
    if (!s || s->size < offsetof(NovaServices, gui) + sizeof s->gui) return NULL;
    return s->gui;
}

int gui_wallclock(int *y, int *mo, int *d, int *h, int *mi, int *s) {
    EFI_TIME t;
    if (!nova_st->runtime || nova_st->runtime->GetTime(&t, NULL)) return 0;
    *y = t.Year; *mo = t.Month; *d = t.Day; *h = t.Hour; *mi = t.Minute; *s = t.Second;
    return 1;
}
