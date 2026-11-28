/*
 * doomgeneric platform layer for MiniOS / UEFI (ARM64).
 *   video : UEFI Graphics Output Protocol (Blt), the 640x400 frame is integer-scaled to fit the screen
 *   timer : the ARM generic timer (cntvct_el0)
 *   input : the text console's key events. UEFI reports presses but never releases, so a release is
 *           synthesised shortly after the last press/auto-repeat of a key.
 *   files : see libc.c (the WAD is read straight from the disk, it is far too big to load into memory)
 */
#include <stdint.h>
#include <string.h>
#include "uefi.h"
#include "doomgeneric.h"
#include "doomkeys.h"

extern EFI_SYSTEM_TABLE *g_st;
extern EFI_HANDLE g_image;

typedef EFI_STATUS (*LocFn)(const EFI_GUID *, void *, void **);
typedef EFI_STATUS (*StallFn)(u64);
typedef EFI_STATUS (*HandleFn)(EFI_HANDLE, const EFI_GUID *, void **);
typedef EFI_STATUS (*WdFn)(u64, u64, u64, void *);

static const EFI_GUID GOP_GUID = { 0x9042a9de, 0x23dc, 0x4a38, { 0x96, 0xfb, 0x7a, 0xde, 0xd0, 0x80, 0x51, 0x6a } };
static const EFI_GUID LI_GUID  = { 0x5B1B31A1, 0x9562, 0x11d2, { 0x8E, 0x3F, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B } };

/* ------------------------------------------------------------------ time */
uint32_t DG_GetTicksMs(void) {
    u64 c, f;
    __asm__ volatile("mrs %0, cntvct_el0" : "=r"(c));
    __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(f));
    return (uint32_t)((c / f) * 1000 + ((c % f) * 1000) / f);
}
void DG_SleepMs(uint32_t ms) { ((StallFn)g_st->bs->fn[BS_STALL])((u64)ms * 1000); }
void DG_SetWindowTitle(const char *title) { (void)title; }

/* ------------------------------------------------------------------ video */
static EFI_GOP *gop;
static uint32_t *scaled;
static int scale = 1;
static u64 org_x, org_y;

void DG_Init(void) {
    if (((LocFn)g_st->bs->fn[BS_LOCATE_PROTOCOL])(&GOP_GUID, NULL, (void **)&gop) || !gop) {
        gop = NULL;
        g_st->cout->OutputString(g_st->cout, (u16 *)L"\r\nno graphics output available\r\n");
        return;
    }
    u32 hr = gop->Mode->Info->HRes, vr = gop->Mode->Info->VRes;
    int sx = (int)(hr / DOOMGENERIC_RESX), sy = (int)(vr / DOOMGENERIC_RESY);
    scale = sx < sy ? sx : sy;
    if (scale < 1) scale = 1;
    org_x = (hr - (u32)(DOOMGENERIC_RESX * scale)) / 2;
    org_y = (vr - (u32)(DOOMGENERIC_RESY * scale)) / 2;
    if (scale > 1) scaled = malloc((size_t)DOOMGENERIC_RESX * scale * DOOMGENERIC_RESY * scale * 4);
    if (scale > 1 && !scaled) scale = 1;
    g_st->cout->ClearScreen(g_st->cout);
    g_st->cout->EnableCursor(g_st->cout, 0);
}

void DG_DrawFrame(void) {
    if (!gop) return;
    if (scale == 1) { gop->Blt(gop, DG_ScreenBuffer, BLT_BUFFER_TO_VIDEO, 0, 0, org_x, org_y, DOOMGENERIC_RESX, DOOMGENERIC_RESY, 0); return; }
    const int w2 = DOOMGENERIC_RESX * scale;
    for (int y = 0; y < DOOMGENERIC_RESY; y++) {
        const uint32_t *src = DG_ScreenBuffer + (size_t)y * DOOMGENERIC_RESX;
        uint32_t *row = scaled + (size_t)y * scale * w2;
        for (int x = 0; x < DOOMGENERIC_RESX; x++) for (int k = 0; k < scale; k++) row[x * scale + k] = src[x];
        for (int k = 1; k < scale; k++) memcpy(row + (size_t)k * w2, row, (size_t)w2 * 4);
    }
    gop->Blt(gop, scaled, BLT_BUFFER_TO_VIDEO, 0, 0, org_x, org_y, (u64)w2, (u64)DOOMGENERIC_RESY * scale, 0);
}

/* ------------------------------------------------------------------ input */
#define FIRST_MS  280          /* how long a single tap keeps the key "down" */
#define REPEAT_MS 110          /* each auto-repeat from the firmware extends it by this much */

static struct { unsigned char key; uint32_t until; int used; } held[10];
static struct { int pressed; unsigned char key; } evq[48];
static int qh, qt;

static void qpush(int pressed, unsigned char key) {
    int n = (qt + 1) % 48;
    if (n != qh) { evq[qt].pressed = pressed; evq[qt].key = key; qt = n; }
}

static unsigned char map_key(u16 scan, u16 uni) {
    switch (scan) {
    case 1: return KEY_UPARROW;   case 2: return KEY_DOWNARROW;
    case 3: return KEY_RIGHTARROW; case 4: return KEY_LEFTARROW;
    case 8: return KEY_BACKSPACE;  case 0x17: return KEY_ESCAPE;
    case 0x0B: case 0x0C: case 0x0D: case 0x0E: case 0x0F: case 0x10: case 0x11: case 0x12: case 0x13: case 0x14:
        return (unsigned char)(KEY_F1 + (scan - 0x0B));
    }
    if (uni == 13) return KEY_ENTER;
    if (uni == 9) return KEY_TAB;
    if (uni == 8) return KEY_BACKSPACE;
    if (uni == 27) return KEY_ESCAPE;
    if (uni == 'z' || uni == 'Z' || uni == 'f' || uni == 'F') return KEY_FIRE;              /* fire */
    if (uni == 'x' || uni == 'X') return KEY_RSHIFT;                                         /* run */
    if (uni >= 1 && uni <= 26) return KEY_FIRE;                                              /* any Ctrl-letter: fire */
    if (uni >= 'A' && uni <= 'Z') return (unsigned char)(uni + 32);
    if (uni >= 32 && uni < 127) return (unsigned char)uni;                                   /* space = use, 1-7 = weapons, ,. = strafe */
    return 0;
}

int DG_GetKey(int *pressed, unsigned char *key) {
    uint32_t now = DG_GetTicksMs();
    EFI_INPUT_KEY k;
    while (g_st->cin->ReadKeyStroke(g_st->cin, &k) == 0) {
        unsigned char dk = map_key(k.ScanCode, k.Unicode);
        if (!dk) continue;
        int slot = -1, freeslot = -1;
        for (int i = 0; i < 10; i++) { if (held[i].used && held[i].key == dk) slot = i; if (!held[i].used && freeslot < 0) freeslot = i; }
        if (slot >= 0) held[slot].until = now + REPEAT_MS;                 /* auto-repeat: still held */
        else if (freeslot >= 0) { qpush(1, dk); held[freeslot].used = 1; held[freeslot].key = dk; held[freeslot].until = now + FIRST_MS; }
    }
    for (int i = 0; i < 10; i++)
        if (held[i].used && (int32_t)(now - held[i].until) >= 0) { qpush(0, held[i].key); held[i].used = 0; }
    if (qh == qt) return 0;
    *pressed = evq[qh].pressed; *key = evq[qh].key; qh = (qh + 1) % 48;
    return 1;
}

/* ------------------------------------------------------------------ entry point */
EFI_STATUS efi_main(EFI_HANDLE image, EFI_SYSTEM_TABLE *st) {
    g_image = image; g_st = st;
    ((WdFn)st->bs->fn[BS_WATCHDOG])(0, 0, 0, NULL);

    static char argbuf[600]; static char *argv[40]; int argc = 0, have_iwad = 0;
    argv[argc++] = "doom";
    EFI_LOADED_IMAGE *li = NULL;
    if (((HandleFn)st->bs->fn[BS_HANDLE_PROTOCOL])(image, &LI_GUID, (void **)&li) == 0 && li && li->Opt) {
        const u16 *w = (const u16 *)li->Opt; int n = 0;
        while (*w && n < 598) argbuf[n++] = (char)*w++;
        argbuf[n] = 0;
        char *p = argbuf; int first = 1;                                       /* first word is the program name */
        while (*p && argc < 36) {
            while (*p == ' ') p++;
            if (!*p) break;
            char *start = p; while (*p && *p != ' ') p++;
            if (*p) *p++ = 0;
            if (first) { first = 0; continue; }
            if (!strcmp(start, "-iwad")) have_iwad = 1;
            argv[argc++] = start;
        }
    }
    if (!have_iwad) { argv[argc++] = "-iwad"; argv[argc++] = "freedoom1.wad"; }

    st->cout->ClearScreen(st->cout);
    doomgeneric_Create(argc, argv);
    for (;;) doomgeneric_Tick();
}
