/*
 * probe.efi - reports the graphics mode and which pointer devices the firmware exposes (and moves/clicks seen).
 * A raw-UEFI program: it uses libc for printf/main and <nova/uefi.h> for the firmware protocols.
 */
#include <stdio.h>
#include <nova/uefi.h>

static const EFI_GUID SPP = { 0x31878c87, 0x0b75, 0x11d5, { 0x9a, 0x4f, 0x00, 0x90, 0x27, 0x3f, 0xc1, 0x4d } };   /* simple pointer */
static const EFI_GUID APP = { 0x8D59D32B, 0xC655, 0x4AE9, { 0x9B, 0x15, 0xF2, 0x59, 0x04, 0x99, 0x2A, 0x43 } };   /* absolute pointer */

typedef struct { u64 x, y, z; u32 act; } AbsState;
typedef struct { void *Reset; EFI_STATUS (*GetState)(void *, AbsState *); void *WaitForInput; void *Mode; } AbsPtr;
typedef struct { int x, y, z; u8 l, r; } RelState;
typedef struct { void *Reset; EFI_STATUS (*GetState)(void *, RelState *); void *Wait; void *Mode; } RelPtr;

typedef EFI_STATUS (*LocFn)(const EFI_GUID *, void *, void **);

int main(void) {
    LocFn loc = (LocFn)nova_st->bs->fn[BS_LOCATE_PROTOCOL];
    EFI_GOP *g = NULL; AbsPtr *ap = NULL; RelPtr *rp = NULL;
    printf("probe: ");
    if (!loc(&NOVA_GOP_GUID, NULL, (void **)&g) && g)
        printf("GOP %ux%u fmt %u; ", g->Mode->Info->HRes, g->Mode->Info->VRes, g->Mode->Info->PixelFormat);
    else printf("no GOP; ");
    printf(loc(&APP, NULL, (void **)&ap) == 0 && ap ? "ABSOLUTE pointer: yes; " : "absolute pointer: no; ");
    printf(loc(&SPP, NULL, (void **)&rp) == 0 && rp ? "SIMPLE pointer: yes\n" : "simple pointer: no\n");
    if (ap || rp) {
        printf("move the mouse / click for 8 seconds...\n");
        int events = 0;
        for (int t = 0; t < 400; t++) {
            if (ap) { AbsState s; if (ap->GetState(ap, &s) == 0) { events++; if (events < 6 || (events % 50) == 0) printf("  abs x=%llu y=%llu buttons=%u\n", s.x, s.y, s.act); } }
            if (rp) { RelState s; if (rp->GetState(rp, &s) == 0) { events++; if (events < 6 || (events % 50) == 0) printf("  rel dx=%d dy=%d L=%d\n", s.x, s.y, s.l); } }
            ((EFI_STATUS (*)(u64))nova_st->bs->fn[BS_STALL])(20000);
        }
        printf("events seen: %d\n", events);
    }
    return 0;
}
