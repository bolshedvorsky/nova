/*
 * platform_uefi.c - Minesweeper on raw UEFI + libs/libc, launched from Nova with `apps/winmine`.
 *   video : Graphics Output Protocol Blt; the 640x400 frame is integer-scaled to fit the screen (2x on 1280x800)
 *   mouse : the Absolute pointer if present (USB tablet), else the Simple pointer; BOTH are polled
 *           (ActiveButtons bit0 = left, bit1 = right: only button *state* is reported, never events)
 *   keys  : ConIn ReadKeyStroke (presses only: UEFI has no key-release or modifier events)
 *   time  : the ARM generic timer
 * Quit clears the text console and returns EFI_SUCCESS so Nova's shell comes back.
 * This file is the only place that knows about the firmware: a window-service client would replace just it.
 */
#include <stdlib.h>
#include <string.h>
#include <nova/uefi.h>
#include <nova/pointer.h>
#include <nova/log.h>
#include "app.h"

typedef struct { u64 x, y, z; u32 act; } AbsState;
typedef struct { u64 minx, miny, minz, maxx, maxy, maxz; u32 attr; } AbsMode;
typedef struct AbsPtr { EFI_STATUS (*Reset)(struct AbsPtr *, u8); EFI_STATUS (*GetState)(struct AbsPtr *, AbsState *); void *Wait; AbsMode *Mode; } AbsPtr;
typedef struct { int x, y, z; u8 l, r; } RelState;
typedef struct RelPtr { EFI_STATUS (*Reset)(struct RelPtr *, u8); EFI_STATUS (*GetState)(struct RelPtr *, RelState *); void *Wait; struct { u64 rx, ry, rz; u8 l, r; } *Mode; } RelPtr;

static const EFI_GUID SPP_GUID = { 0x31878c87, 0x0b75, 0x11d5, { 0x9a, 0x4f, 0x00, 0x90, 0x27, 0x3f, 0xc1, 0x4d } };
static const EFI_GUID APP_GUID = { 0x8D59D32B, 0xC655, 0x4AE9, { 0x9B, 0x15, 0xF2, 0x59, 0x04, 0x99, 0x2A, 0x43 } };

typedef EFI_STATUS (*LocFn)(const EFI_GUID *, void *, void **);
typedef EFI_STATUS (*StallFn)(u64);

static EFI_GOP *gop; static AbsPtr *absp; static RelPtr *relp;
static u32 *scaled; static int scale = 1; static u64 org_x, org_y; static int swap_rb;
static int px = SCR_W / 2, py = SCR_H / 2, buttons;
static void *tab_locate;                        /* LocateProtocol, to reach the kernel's tablet (nova/pointer.h) */
static int rel_l, rel_r;

unsigned plat_ms(void) {
    u64 c, f; __asm__ volatile("mrs %0, cntvct_el0" : "=r"(c)); __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(f));
    return (unsigned)((c / f) * 1000 + ((c % f) * 1000) / f);
}
unsigned plat_seed(void) {
    u64 c; __asm__ volatile("mrs %0, cntvct_el0" : "=r"(c));
    c ^= c >> 29; c *= 0xBF58476D1CE4E5B9ull; c ^= c >> 32;
    return (unsigned)c | 1u;
}
void plat_sleep_ms(unsigned ms) { ((StallFn)nova_st->bs->fn[BS_STALL])((u64)ms * 1000); }

static int map_scan(u16 scan, u16 uni) {
    switch (scan) { case 1: return K_UP; case 2: return K_DOWN; case 3: return K_RIGHT; case 4: return K_LEFT; case 0x17: return K_ESC; case 8: return K_BACKSPACE; }
    if (scan >= 0x0B && scan <= 0x14) return K_F1 + (scan - 0x0B);
    if (uni == 13) return K_ENTER;
    if (uni == 27) return K_ESC;
    if (uni == 9) return K_TAB;
    if (uni == 8) return K_BACKSPACE;
    if (uni >= 'A' && uni <= 'Z') return uni + 32;
    if (uni >= 32 && uni < 127) return uni;
    return 0;
}

void plat_poll(Input *in) {
    in->nkeys = 0;
    EFI_INPUT_KEY k;
    while (in->nkeys < MAXKEYS && nova_st->cin->ReadKeyStroke(nova_st->cin, &k) == 0) { int c = map_scan(k.ScanCode, k.Unicode); if (c) in->keys[in->nkeys++] = c; }
    int abs_b = 0;
    unsigned tx, ty, tb;
    if (nova_tablet(tab_locate, &tx, &ty, &tb)) {              /* the kernel-driven USB tablet: whole-screen 0..32767 */
        long sx = (long)((u64)tx * gop->Mode->Info->HRes / 0x8000), sy = (long)((u64)ty * gop->Mode->Info->VRes / 0x8000);
        px = (int)((sx - (long)org_x) / scale); py = (int)((sy - (long)org_y) / scale);
        abs_b = (int)(tb & 7);
    } else if (absp) {
        AbsState s;
        if (absp->GetState(absp, &s) == 0) {
            u64 rx = absp->Mode->maxx - absp->Mode->minx + 1, ry = absp->Mode->maxy - absp->Mode->miny + 1;
            if (rx && ry) { px = (int)((s.x - absp->Mode->minx) * SCR_W / rx); py = (int)((s.y - absp->Mode->miny) * SCR_H / ry); }
            abs_b = (int)(s.act & 7);
        }
    }
    if (relp) {
        RelState s;
        if (relp->GetState(relp, &s) == 0) { px += s.x / 2; py += s.y / 2; rel_l = s.l; rel_r = s.r; }
    }
    buttons = abs_b | (rel_l ? 1 : 0) | (rel_r ? 2 : 0);
    if (px < 0) px = 0;
    if (py < 0) py = 0;
    if (px >= SCR_W) px = SCR_W - 1;
    if (py >= SCR_H) py = SCR_H - 1;
    in->mx = px; in->my = py; in->buttons = buttons;
}

void plat_present(const unsigned *fb) {
    if (!gop) return;
    if (scale == 1 && !swap_rb) { gop->Blt(gop, (void *)fb, BLT_BUFFER_TO_VIDEO, 0, 0, org_x, org_y, SCR_W, SCR_H, 0); return; }
    int w2 = SCR_W * scale;
    for (int y = 0; y < SCR_H; y++) {
        const u32 *src = fb + y * SCR_W; u32 *row = scaled + (u64)y * scale * w2;
        for (int x = 0; x < SCR_W; x++) {
            u32 c = src[x];
            if (swap_rb) c = (c & 0xFF00FF00u) | (c >> 16 & 255) | (c & 255) << 16;
            for (int k = 0; k < scale; k++) row[x * scale + k] = c;
        }
        for (int k = 1; k < scale; k++) memcpy(row + (u64)k * w2, row, (size_t)w2 * 4);
    }
    gop->Blt(gop, scaled, BLT_BUFFER_TO_VIDEO, 0, 0, org_x, org_y, (u64)w2, (u64)SCR_H * scale, 0);
}

static void say(const char *s) {
    u16 b[2]; b[1] = 0;
    for (; *s; s++) { if (*s == '\n') { b[0] = '\r'; nova_st->cout->OutputString(nova_st->cout, b); } b[0] = (u16)*s; nova_st->cout->OutputString(nova_st->cout, b); }
}

int main(int argc, char **argv) {
    (void)argc; (void)argv;
    EFI_SYSTEM_TABLE *st = nova_st;
    LocFn loc = (LocFn)st->bs->fn[BS_LOCATE_PROTOCOL];
    if (loc(&NOVA_GOP_GUID, 0, (void **)&gop) || !gop) { say("winmine: no graphics output available\n"); return 1; }
    swap_rb = gop->Mode->Info->PixelFormat == 0;     /* 0 = RGB reserved, 1 = BGR reserved (what we draw) */
    u32 hr = gop->Mode->Info->HRes, vr = gop->Mode->Info->VRes;
    int sx = (int)(hr / SCR_W), sy = (int)(vr / SCR_H); scale = sx < sy ? sx : sy; if (scale < 1) scale = 1;
    org_x = (hr - (u32)(SCR_W * scale)) / 2; org_y = (vr - (u32)(SCR_H * scale)) / 2;
    if (scale > 1 || swap_rb) {
        scaled = malloc((size_t)SCR_W * scale * SCR_H * scale * 4);
        if (!scaled) { scale = 1; if (swap_rb) { say("winmine: out of memory\n"); return 1; } }
    }
    tab_locate = (void *)loc;
    if (loc(&APP_GUID, 0, (void **)&absp) || !absp) absp = 0;
    if (loc(&SPP_GUID, 0, (void **)&relp) || !relp) relp = 0;
    if (absp) absp->Reset(absp, 0);
    if (relp) relp->Reset(relp, 0);
    st->cout->EnableCursor(st->cout, 0); st->cout->ClearScreen(st->cout);
    st->cin->Reset(st->cin, 0);

    NLOG_INFO("winmine: started on a %ux%u screen, scale %d, mouse %s", (unsigned)hr, (unsigned)vr, scale, absp ? "absolute" : relp ? "relative" : "none");
    app_init(0);
    for (;;) {
        Input in; plat_poll(&in);
        int r = app_frame(&in, plat_ms());
        if (r & APP_REDRAW) plat_present(R_fb);
        if (r & APP_QUIT) break;
        plat_sleep_ms(20);
    }
    st->cout->ClearScreen(st->cout); st->cout->EnableCursor(st->cout, 1);
    NLOG_INFO("winmine: closed");
    return 0;
}
