/* Nova: the picture goes to the screen through GOP (integer scaled), keys from the console, the pointer from the kernel. */
#include <stdlib.h>
#include <string.h>
#include <nova/uefi.h>
#include <nova/pointer.h>
#include "civ.h"
#include "platform.h"

typedef EFI_STATUS (*LocFn)(const EFI_GUID *, void *, void **);
typedef EFI_STATUS (*StallFn)(u64);
static EFI_GOP *gop;
static unsigned *scaled;
static int scale = 1, buttons;
static u64 org_x, org_y;
static const char *datadir = "/usr/share/games/freeciv";
static unsigned seed;

int plat_init(int argc, char **argv) {
    for (int i = 1; i + 1 < argc; i += 2) {
        if (!strcmp(argv[i], "--data")) datadir = argv[i + 1];
        else if (!strcmp(argv[i], "--seed")) seed = (unsigned)atoi(argv[i + 1]);
    }
    if (((LocFn)nova_st->bs->fn[BS_LOCATE_PROTOCOL])(&NOVA_GOP_GUID, 0, (void **)&gop) || !gop) return -1;
    unsigned w = gop->Mode->Info->HRes, h = gop->Mode->Info->VRes;
    if (w < VIEW_W || h < VIEW_H) { nova_st->cout->OutputString(nova_st->cout, (u16 *)L"civ needs a 960x600 screen\r\n"); return -1; }
    scale = (int)(w / VIEW_W < h / VIEW_H ? w / VIEW_W : h / VIEW_H);
    if (scale > 1 && !(scaled = malloc((size_t)VIEW_W * VIEW_H * 4 * scale * scale))) scale = 1;
    org_x = (w - VIEW_W * scale) / 2;
    org_y = (h - VIEW_H * scale) / 2;
    nova_st->cout->ClearScreen(nova_st->cout);
    nova_st->cout->EnableCursor(nova_st->cout, 0);
    return 0;
}
void plat_present(const unsigned *pixels) {
    if (scale > 1)
        for (int y = 0; y < VIEW_H; y++) {
            unsigned *row = scaled + (size_t)y * scale * VIEW_W * scale;
            for (int x = 0; x < VIEW_W; x++) for (int k = 0; k < scale; k++) row[x * scale + k] = pixels[y * VIEW_W + x];
            for (int k = 1; k < scale; k++) memcpy(row + (size_t)k * VIEW_W * scale, row, (size_t)VIEW_W * scale * 4);
        }
    gop->Blt(gop, scale > 1 ? scaled : (unsigned *)pixels, BLT_BUFFER_TO_VIDEO, 0, 0, org_x, org_y, (u64)VIEW_W * scale, (u64)VIEW_H * scale, 0);
}
void plat_pointer(int *x, int *y) {
    unsigned tx, ty, b;
    if (!nova_tablet(nova_st->bs->fn[BS_LOCATE_PROTOCOL], &tx, &ty, &b)) { *x = *y = -1; return; }
    long px = ((long)tx * gop->Mode->Info->HRes / 32768 - (long)org_x) / scale;
    long py = ((long)ty * gop->Mode->Info->VRes / 32768 - (long)org_y) / scale;
    *x = px < 0 ? 0 : px >= VIEW_W ? VIEW_W - 1 : (int)px;
    *y = py < 0 ? 0 : py >= VIEW_H ? VIEW_H - 1 : (int)py;
}
int plat_input(int *x, int *y) {
    EFI_INPUT_KEY k;
    if (nova_st->cin->ReadKeyStroke(nova_st->cin, &k) == 0) {
        switch (k.ScanCode) {
        case 1: return K_UP;    case 2: return K_DOWN;   case 3: return K_RIGHT;  case 4: return K_LEFT;
        case 5: return K_UPLEFT; case 9: return K_UPRIGHT; case 6: return K_DOWNLEFT; case 10: return K_DOWNRIGHT;
        case 0x17: return K_ESC;
        }
        switch (k.Unicode) {
        case 13: return K_ENTER; case 9: return K_NEXT; case ' ': return K_SKIP; case 'c': case 'C': return K_CENTRE;
        case 'q': case 'Q': return K_ESC;
        case 'b': case 'B': return K_BUILD;  case 'o': case 'O': return K_CITY;   case 'r': case 'R': return K_RESEARCH;
        case 'm': case 'M': return K_LOG;    case 'u': case 'U': return K_BUY;
        }
        return K_NONE;
    }
    unsigned tx, ty, b;
    if (nova_tablet(nova_st->bs->fn[BS_LOCATE_PROTOCOL], &tx, &ty, &b)) {
        int pressed = (b & 1) && !(buttons & 1);
        buttons = (int)b;
        if (pressed) { plat_pointer(x, y); return K_CLICK; }
    }
    return K_NONE;
}
void plat_sleep(int ms) { ((StallFn)nova_st->bs->fn[BS_STALL])((u64)ms * 1000); }
void plat_close(void) { nova_st->cout->ClearScreen(nova_st->cout); nova_st->cout->EnableCursor(nova_st->cout, 1); }
const char *plat_datadir(void) { return datadir; }
unsigned plat_seed(void) { return seed ? seed : (unsigned)(nova_ticks_ms() % 100000) + (unsigned)(nova_st->runtime ? 1 : 0); }
