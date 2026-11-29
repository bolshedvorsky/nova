/*
 * probe.efi - reports the graphics mode and which pointer devices the firmware exposes (and moves/clicks seen).
 * A raw-UEFI program: it uses libc for printf/main and <nova/uefi.h> for the firmware protocols.
 */
#include <stdio.h>
#include <string.h>
#include <nova/uefi.h>

static const EFI_GUID SPP = { 0x31878c87, 0x0b75, 0x11d5, { 0x9a, 0x4f, 0x00, 0x90, 0x27, 0x3f, 0xc1, 0x4d } };   /* simple pointer */
static const EFI_GUID APP = { 0x8D59D32B, 0xC655, 0x4AE9, { 0x9B, 0x15, 0xF2, 0x59, 0x04, 0x99, 0x2A, 0x43 } };   /* absolute pointer */

typedef struct { u64 x, y, z; u32 act; } AbsState;
typedef struct { void *Reset; EFI_STATUS (*GetState)(void *, AbsState *); void *WaitForInput; void *Mode; } AbsPtr;
typedef struct { int x, y, z; u8 l, r; } RelState;
typedef struct { void *Reset; EFI_STATUS (*GetState)(void *, RelState *); void *Wait; void *Mode; } RelPtr;

typedef EFI_STATUS (*LocFn)(const EFI_GUID *, void *, void **);
typedef EFI_STATUS (*LocBufFn)(int, const EFI_GUID *, void *, u64 *, void ***);   /* LocateHandleBuffer(ByProtocol=2, ...) */
typedef struct { u64 minx, miny, minz, maxx, maxy, maxz; u32 attr; } AbsMode;

#define MAXDEV 8
#define NOT_READY ((EFI_STATUS)0x8000000000000006ULL)   /* EFI_NOT_READY: no new pointer data since the last call */
typedef struct { void *proto; long ok, notready, err; EFI_STATUS last_err; long x, y; } Dev;

/* Enumerate EVERY handle carrying the protocol (LocateProtocol only returns the first, which may be a dead device). */
static int enumerate(const EFI_GUID *guid, Dev *d) {
    LocBufFn lb = (LocBufFn)nova_st->bs->fn[36];
    u64 n = 0; void **h = NULL; int cnt = 0;
    if (lb(2, guid, NULL, &n, &h) || !h) return 0;
    for (u64 i = 0; i < n && cnt < MAXDEV; i++) {
        void *p = NULL;
        if (((EFI_STATUS (*)(void *, const EFI_GUID *, void **))nova_st->bs->fn[BS_HANDLE_PROTOCOL])(h[i], guid, &p) == 0 && p) { d[cnt].proto = p; cnt++; }
    }
    return cnt;
}

/* Like the UEFI shell's "connect -r": start drivers on every handle so USB HID devices that firmware left unbound get their
 * pointer protocols. Returns how many handles were visited. */
static int connect_all(void) {
    typedef EFI_STATUS (*LocAllFn)(int, const EFI_GUID *, void *, u64 *, void ***);
    typedef EFI_STATUS (*ConnFn)(void *, void *, void *, int);
    u64 n = 0; void **h = NULL;
    if (((LocAllFn)nova_st->bs->fn[36])(0 /* AllHandles */, NULL, NULL, &n, &h) || !h) return 0;
    for (u64 i = 0; i < n; i++) ((ConnFn)nova_st->bs->fn[30])(h[i], NULL, NULL, 1);
    return (int)n;
}

/* List every USB device the firmware enumerated (EFI_USB_IO_PROTOCOL): vendor:product and the HID class triple
 * (class 3 = HID; subclass 1, protocol 1 = boot keyboard, protocol 2 = boot mouse). */
static const EFI_GUID USBIO = { 0x2B2F68D6, 0x0CD2, 0x44cf, { 0x8E, 0x8B, 0xBB, 0xA2, 0x0B, 0x1B, 0x5B, 0x75 } };
typedef struct { u8 len, type; u16 usb; u8 cls, sub, proto, mps0; u16 vid, pid, rel; u8 m, p, s, nconf; } UsbDev;
typedef struct { u8 len, type, num, alt, neps, cls, sub, proto, str; } UsbIf;
static void list_usb(void) {
    LocBufFn lb = (LocBufFn)nova_st->bs->fn[36];
    u64 n = 0; void **h = NULL;
    if (lb(2, &USBIO, NULL, &n, &h) || !h) { printf("usb: no USB IO handles\n"); return; }
    printf("usb: %llu interface(s):\n", (unsigned long long)n);
    for (u64 i = 0; i < n; i++) {
        void **io = NULL; UsbDev dd; UsbIf id;
        if (((EFI_STATUS (*)(void *, const EFI_GUID *, void **))nova_st->bs->fn[BS_HANDLE_PROTOCOL])(h[i], &USBIO, (void **)&io) || !io) continue;
        if (((EFI_STATUS (*)(void *, UsbDev *))io[6])(io, &dd) || ((EFI_STATUS (*)(void *, UsbIf *))io[8])(io, &id)) continue;
        printf("  usb %04x:%04x  interface class %u sub %u proto %u%s\n", dd.vid, dd.pid, id.cls, id.sub, id.proto,
               id.cls == 3 ? (id.proto == 1 ? "  (HID boot keyboard)" : id.proto == 2 ? "  (HID boot mouse)" : "  (HID, no boot protocol)") : "");
    }
}

/* Read raw HID reports straight from a non-boot HID device (the VirtualBox USB tablet) through EFI_USB_IO_PROTOCOL. */
typedef struct { u8 len, type, addr, attr; u16 maxpkt; u8 interval; } UsbEp;
static void read_tablet(void) {
    LocBufFn lb = (LocBufFn)nova_st->bs->fn[36];
    u64 n = 0; void **h = NULL;
    if (lb(2, &USBIO, NULL, &n, &h) || !h) return;
    for (u64 i = 0; i < n; i++) {
        void **io = NULL; UsbIf id;
        if (((EFI_STATUS (*)(void *, const EFI_GUID *, void **))nova_st->bs->fn[BS_HANDLE_PROTOCOL])(h[i], &USBIO, (void **)&io) || !io) continue;
        if (((EFI_STATUS (*)(void *, UsbIf *))io[8])(io, &id) || id.cls != 3 || id.proto != 0) continue;
        UsbEp ep; int found = 0;
        for (u8 e = 0; e < id.neps; e++)
            if (((EFI_STATUS (*)(void *, u8, UsbEp *))io[9])(io, e, &ep) == 0 && (ep.addr & 0x80) && (ep.attr & 3) == 3) { found = 1; break; }
        if (!found) { printf("tablet: no interrupt IN endpoint\n"); continue; }
        printf("tablet: endpoint 0x%02x maxpkt %u interval %u; reading reports for 8 s (move the mouse)\n", ep.addr, ep.maxpkt, ep.interval);
        int got = 0, tmo = 0, other = 0;
        for (int t = 0; t < 4000; t++) {
            u8 buf[32]; u64 len = ep.maxpkt < sizeof buf ? ep.maxpkt : sizeof buf; u32 st = 0;
            EFI_STATUS r = ((EFI_STATUS (*)(void *, u8, void *, u64 *, u64, u32 *))io[3])(io, ep.addr, buf, &len, 2, &st);
            if (r == 0 && len) {
                got++;
                if (got <= 12 || got % 100 == 0) { printf("  report #%d len %llu:", got, (unsigned long long)len); for (u64 k = 0; k < len; k++) printf(" %02x", buf[k]); printf("\n"); }
            } else if (r == 0x8000000000000012ULL /* EFI_TIMEOUT */) tmo++;
            else { if (!other++) printf("  transfer status 0x%llx usb 0x%x\n", (unsigned long long)r, st); }
        }
        printf("tablet: %d reports, %d timeouts, %d other errors\n", got, tmo, other);
    }
}

int main(void) {
    LocFn loc = (LocFn)nova_st->bs->fn[BS_LOCATE_PROTOCOL];
    EFI_GOP *g = NULL;
    Dev ad[MAXDEV] = {0}, rd[MAXDEV] = {0};
    printf("probe: ");
    if (!loc(&NOVA_GOP_GUID, NULL, (void **)&g) && g)
        printf("GOP %ux%u fmt %u\n", g->Mode->Info->HRes, g->Mode->Info->VRes, g->Mode->Info->PixelFormat);
    else printf("no GOP\n");
    list_usb();
    read_tablet();
    int na = enumerate(&APP, ad), nr = enumerate(&SPP, rd);
    printf("before connect: absolute pointer devices %d, simple pointer devices %d\n", na, nr);
    printf("connecting all %d handles...\n", connect_all());
    memset(ad, 0, sizeof ad); memset(rd, 0, sizeof rd);
    na = enumerate(&APP, ad); nr = enumerate(&SPP, rd);
    printf("after connect:  absolute pointer devices %d, simple pointer devices %d\n", na, nr);
    for (int i = 0; i < na; i++) {
        AbsMode *m = (AbsMode *)((AbsPtr *)ad[i].proto)->Mode;
        if (m) printf("  abs[%d] range x %llu..%llu y %llu..%llu attr %u\n", i, m->minx, m->maxx, m->miny, m->maxy, m->attr);
        else printf("  abs[%d] has no Mode\n", i);
    }
    if (na + nr) {
        printf("move the mouse AND click for 10 seconds...\n");
        for (int t = 0; t < 500; t++) {
            for (int i = 0; i < na; i++) {
                AbsState s; EFI_STATUS r = ((AbsPtr *)ad[i].proto)->GetState(ad[i].proto, &s);
                if (r == 0) { ad[i].ok++; ad[i].x = (long)s.x; ad[i].y = (long)s.y; if (ad[i].ok < 4) printf("  abs[%d] x=%llu y=%llu buttons=%u\n", i, s.x, s.y, s.act); }
                else if (r == NOT_READY) ad[i].notready++;
                else { ad[i].err++; ad[i].last_err = r; }
            }
            for (int i = 0; i < nr; i++) {
                RelState s; EFI_STATUS r = ((RelPtr *)rd[i].proto)->GetState(rd[i].proto, &s);
                if (r == 0) { rd[i].ok++; rd[i].x += s.x; rd[i].y += s.y; if (rd[i].ok < 4) printf("  rel[%d] dx=%d dy=%d L=%d R=%d\n", i, s.x, s.y, s.l, s.r); }
                else if (r == NOT_READY) rd[i].notready++;
                else { rd[i].err++; rd[i].last_err = r; }
            }
            ((EFI_STATUS (*)(u64))nova_st->bs->fn[BS_STALL])(20000);
        }
        for (int i = 0; i < na; i++) printf("abs[%d]: events %ld, not-ready %ld, errors %ld (last 0x%llx), last pos %ld,%ld\n", i, ad[i].ok, ad[i].notready, ad[i].err, (unsigned long long)ad[i].last_err, ad[i].x, ad[i].y);
        for (int i = 0; i < nr; i++) printf("rel[%d]: events %ld, not-ready %ld, errors %ld (last 0x%llx), total move %ld,%ld\n", i, rd[i].ok, rd[i].notready, rd[i].err, (unsigned long long)rd[i].last_err, rd[i].x, rd[i].y);
    }
    return 0;
}
