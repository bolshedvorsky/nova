/*
 * nova/pointer.h - mouse position for full-screen programs (games) that do not use the GUI service.
 *
 * The VirtualBox USB tablet is a non-boot HID device that the firmware does not drive, so the firmware's pointer
 * protocols stay silent. The Nova kernel reads the tablet itself (EFI_USB_IO, started at boot) and offers the latest
 * state through the services protocol (version 3, `pointer`). Header-only and freestanding (no libc needed): it
 * only needs the firmware's LocateProtocol function to find the services protocol.
 *
 *     unsigned x, y, b;
 *     if (nova_tablet(locate_protocol_fn, &x, &y, &b)) { ... }   // else fall back to the firmware's pointer protocols
 *
 * x and y are 0..32767 across the WHOLE screen (scale by the screen size, subtract your picture's offset);
 * b: bit0 left, bit1 right, bit2 middle.
 */
#ifndef NOVA_POINTER_H
#define NOVA_POINTER_H
#include <stddef.h>
#include <nova/services.h>

static inline int nova_tablet(void *locate_protocol, unsigned *x, unsigned *y, unsigned *b) {
    static const struct { unsigned int a; unsigned short b, c; unsigned char d[8]; } guid = NOVA_SERVICES_GUID_INIT;
    static NovaServices *svc; static int tried;
    if (!tried) {
        void *p = 0; tried = 1;
        if (locate_protocol && ((long long (*)(const void *, void *, void **))locate_protocol)(&guid, 0, &p) == 0 && p) {
            NovaServices *s = (NovaServices *)p;
            if (s->version >= 3 && s->size >= offsetof(NovaServices, pointer) + sizeof s->pointer) svc = s;
        }
    }
    return svc && svc->pointer ? svc->pointer(x, y, b) : 0;
}
#endif
