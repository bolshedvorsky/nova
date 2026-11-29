/*
 * libs/tui target implementation: the UEFI simple text output/input protocols, plus the graphics output protocol
 * to blank the framebuffer. Needs the C library's crt0 (nova_st).
 */
#include <stddef.h>
#include <nova/uefi.h>
#include "tui.h"

/* EFI_SIMPLE_TEXT_OUTPUT_MODE (EFI_TEXT_OUT.Mode points at it) */
typedef struct { int MaxMode, Mode, Attribute, CursorColumn, CursorRow; u8 CursorVisible; } TXT_MODE;

static EFI_TEXT_OUT *con(void) { return nova_st->cout; }

/* ---- colour: remember the attribute the program started with so os_reset_color restores the user's choice ---- */
static UINTN base_attr = 0x0F;
static int   base_known;
static void note_base(void) {
    if (base_known) return;
    base_known = 1;
    TXT_MODE *m = con()->Mode;
    if (m && m->Attribute > 0) base_attr = (UINTN)m->Attribute;
}
void os_color(UINTN attr) { note_base(); con()->SetAttribute(con(), attr); }
void os_reset_color(void) { note_base(); con()->SetAttribute(con(), base_attr); }

/* ---- screen ---- */
void os_size(int *cols, int *rows) {
    u64 c = 80, r = 25;
    TXT_MODE *m = con()->Mode;
    note_base();
    if (m) con()->QueryMode(con(), (u64)m->Mode, &c, &r);
    *cols = (int)c; *rows = (int)r;
}
void os_goto(int col, int row) { con()->SetCursorPosition(con(), (u64)col, (u64)row); }
void os_cursor(int on) { con()->EnableCursor(con(), (u8)on); }
void os_draw(const CHAR16 *s) { con()->OutputString(con(), (u16 *)s); }

/* The firmware's text console only clears the area it believes in (1280x800); above that resolution, or after a graphics
 * program, the rest of the framebuffer keeps old pixels. So clearing also fills the whole GOP framebuffer with black. */
static void gop_black(void) {
    EFI_GOP *g = NULL;
    u32 black = 0;
    if (((EFI_STATUS (*)(const EFI_GUID *, void *, void **))nova_st->bs->fn[BS_LOCATE_PROTOCOL])(&NOVA_GOP_GUID, NULL, (void **)&g) || !g
        || !g->Mode || !g->Mode->Info || !g->Blt) return;
    g->Blt(g, &black, 0 /* EfiBltVideoFill */, 0, 0, 0, 0, g->Mode->Info->HRes, g->Mode->Info->VRes, 0);
}
void os_clear(void) { note_base(); gop_black(); con()->ClearScreen(con()); }

/* ---- keyboard: a FIFO of keys read ahead by os_interrupted() ---- */
#define KQ 64
static CHAR16 kq_c[KQ]; static u16 kq_s[KQ]; static int kq_h, kq_t;

static int kq_push(u16 scan, CHAR16 c) {
    if (((kq_t + 1) % KQ) == kq_h) return 0;
    kq_c[kq_t] = c; kq_s[kq_t] = scan; kq_t = (kq_t + 1) % KQ;
    return 1;
}
static int kq_pop(u16 *scan, CHAR16 *c) {
    if (kq_h == kq_t) return 0;
    *scan = kq_s[kq_h]; *c = kq_c[kq_h]; kq_h = (kq_h + 1) % KQ;
    return 1;
}

int os_key_poll(u16 *scan, CHAR16 *c) {
    EFI_INPUT_KEY k;
    if (kq_pop(scan, c)) return 1;
    EFI_TEXT_IN *in = nova_st->cin;
    if (in->ReadKeyStroke(in, &k) == 0) { *scan = k.ScanCode; *c = k.Unicode; return 1; }
    return 0;
}

CHAR16 os_readkey(u16 *scan) {
    CHAR16 c;
    EFI_TEXT_IN *in = nova_st->cin;
    for (;;) {
        if (os_key_poll(scan, &c)) return c;
        u64 idx;
        ((EFI_STATUS (*)(u64, void **, u64 *))nova_st->bs->fn[BS_WAIT_FOR_EVENT])(1, &in->WaitForEvent, &idx);
    }
}

int os_interrupted(void) {
    EFI_INPUT_KEY k; int hit = 0;
    EFI_TEXT_IN *in = nova_st->cin;
    while (in->ReadKeyStroke(in, &k) == 0) {
        if (k.Unicode == 3 || k.ScanCode == TK_ESC) hit = 1;
        else kq_push(k.ScanCode, k.Unicode);
    }
    return hit;
}
