/*
 * Nova - a tiny command-line operating system for ARM64 (UEFI).
 *
 * No libc, no external headers: the few UEFI structures we need are declared
 * below. Layouts must match the UEFI spec exactly (padding with void* slots).
 */

#include "os.h"
#include "fs.h"
#include "cmd.h"
#include "efi_file.h"
#include "version.h"
#include "klog.h"
#include "logfile.h"

typedef void              *EFI_HANDLE;

typedef struct { u64 sig; u32 rev, size, crc, reserved; } EFI_TABLE_HEADER;
typedef struct { u16 ScanCode; CHAR16 Unicode; } EFI_INPUT_KEY;
typedef struct { u32 Type; u32 Pad; u64 PhysStart, VirtStart, NumPages, Attr; } EFI_MEMORY_DESCRIPTOR;

typedef struct { int MaxMode, Mode, Attribute, CursorColumn, CursorRow; u8 CursorVisible; } EFI_TEXT_MODE;

typedef struct EFI_TEXT_OUT {
    void *Reset;
    EFI_STATUS (EFIAPI *OutputString)(struct EFI_TEXT_OUT *, CHAR16 *);
    void *TestString;
    EFI_STATUS (EFIAPI *QueryMode)(struct EFI_TEXT_OUT *, UINTN, UINTN *, UINTN *);
    void *SetMode;
    EFI_STATUS (EFIAPI *SetAttribute)(struct EFI_TEXT_OUT *, UINTN);
    EFI_STATUS (EFIAPI *ClearScreen)(struct EFI_TEXT_OUT *);
    EFI_STATUS (EFIAPI *SetCursorPosition)(struct EFI_TEXT_OUT *, UINTN, UINTN);
    EFI_STATUS (EFIAPI *EnableCursor)(struct EFI_TEXT_OUT *, u8);
    EFI_TEXT_MODE *Mode;
} EFI_TEXT_OUT;

typedef struct EFI_TEXT_IN {
    void *Reset;
    EFI_STATUS (EFIAPI *ReadKeyStroke)(struct EFI_TEXT_IN *, EFI_INPUT_KEY *);
    void *WaitForEvent;   /* EFI_EVENT */
} EFI_TEXT_IN;

typedef struct {
    EFI_TABLE_HEADER Hdr;
    void *slots0[4];  /* RaiseTPL, RestoreTPL, AllocatePages, FreePages */
    EFI_STATUS (EFIAPI *GetMemoryMap)(UINTN *, EFI_MEMORY_DESCRIPTOR *, UINTN *, UINTN *, u32 *);
    EFI_STATUS (EFIAPI *AllocatePool)(u32, UINTN, void **);
    EFI_STATUS (EFIAPI *FreePool)(void *);
    void *slots1[2];  /* CreateEvent, SetTimer */
    EFI_STATUS (EFIAPI *WaitForEvent)(UINTN, void **, UINTN *);
    void *slots2a[3]; /* SignalEvent, CloseEvent, CheckEvent */
    EFI_STATUS (EFIAPI *InstallProtocolInterface)(EFI_HANDLE *, const void *, u32, void *);   /* slot 13 */
    void *slots2a2[2]; /* ReinstallProtocolInterface, UninstallProtocolInterface */
    EFI_STATUS (EFIAPI *HandleProtocol)(EFI_HANDLE, const void *, void **);
    void *slots2b[5]; /* Reserved .. InstallConfigurationTable */
    EFI_STATUS (EFIAPI *LoadImage)(u8, EFI_HANDLE, void *, void *, UINTN, EFI_HANDLE *);
    EFI_STATUS (EFIAPI *StartImage)(EFI_HANDLE, UINTN *, CHAR16 **);
    void *slot_exit;
    EFI_STATUS (EFIAPI *UnloadImage)(EFI_HANDLE);
    void *slots2c[2]; /* ExitBootServices, GetNextMonotonicCount */
    EFI_STATUS (EFIAPI *Stall)(UINTN);
    EFI_STATUS (EFIAPI *SetWatchdogTimer)(UINTN, u64, UINTN, CHAR16 *);
    void *slots3[7];  /* ConnectController ... LocateHandleBuffer (slots 30..36) */
    EFI_STATUS (EFIAPI *LocateProtocol)(const void *, void *, void **);   /* slot 37 */
} EFI_BOOT_SERVICES;

typedef struct {
    EFI_TABLE_HEADER Hdr;
    EFI_STATUS (EFIAPI *GetTime)(EFI_TIME *, void *);
    void *slots[8];   /* SetTime ... GetNextHighMonotonicCount */
    void (EFIAPI *ResetSystem)(u32, EFI_STATUS, UINTN, void *);
} EFI_RUNTIME_SERVICES;

typedef struct {
    EFI_TABLE_HEADER Hdr;
    CHAR16 *FirmwareVendor;
    u32 FirmwareRevision;
    EFI_HANDLE ConsoleInHandle;
    EFI_TEXT_IN *ConIn;
    EFI_HANDLE ConsoleOutHandle;
    EFI_TEXT_OUT *ConOut;
    EFI_HANDLE StdErrHandle;
    EFI_TEXT_OUT *StdErr;
    EFI_RUNTIME_SERVICES *RuntimeServices;
    EFI_BOOT_SERVICES *BootServices;
} EFI_SYSTEM_TABLE;

typedef struct { u32 a; u16 b, c; u8 d[8]; } EFI_GUID;
static const EFI_GUID G_LOADED_IMAGE = {0x5B1B31A1, 0x9562, 0x11d2, {0x8E,0x3F,0x00,0xA0,0xC9,0x69,0x72,0x3B}};
static const EFI_GUID G_SIMPLE_FS    = {0x964E5B22, 0x6459, 0x11D2, {0x8E,0x39,0x00,0xA0,0xC9,0x69,0x72,0x3B}};

typedef struct { u32 Revision; void *Parent; void *SystemTable; EFI_HANDLE DeviceHandle; void *FilePath; void *Reserved; u32 LoadOptionsSize; void *LoadOptions; } EFI_LOADED_IMAGE;

enum { RESET_COLD = 0, RESET_WARM = 1, RESET_SHUTDOWN = 2 };

/* ---- compiler-required helpers (we have no libc) ---- */
void *memset(void *d, int c, UINTN n) { u8 *p = d; while (n--) *p++ = (u8)c; return d; }
void *memcpy(void *d, const void *s, UINTN n) { u8 *a = d; const u8 *b = s; while (n--) *a++ = *b++; return d; }

/* ---- tiny string helpers ---- */
static int   seq(const char *a, const char *b) { while (*a && *a == *b) a++, b++; return *a == *b; }

/* Windows-ABI stack probe, referenced by functions with big stack frames. UEFI hands us a fully
 * committed stack, so there is nothing to probe: just return (x15 = size/16, x16/x17 are scratch). */
__asm__(".text\n.globl __chkstk\n__chkstk:\n    ret\n");

/* ---- console ---- */
static EFI_SYSTEM_TABLE *ST;
static EFI_TEXT_OUT *con_real;    /* the firmware console while ST->ConOut is temporarily replaced by the capture proxy (see os_exec) */
#define CON() (con_real ? con_real : ST->ConOut)

void *os_alloc(UINTN n) { void *p = NULL; return ST->BootServices->AllocatePool(2 /* EfiLoaderData */, n, &p) == 0 ? p : NULL; }
void  os_free(void *p)  { if (p) ST->BootServices->FreePool(p); }
static UINTN base_attr = 0x0F;
static EFI_HANDLE self_image;     /* our own image handle: parent of programs started with exec */   /* user-selected text colour (the `color` command) */

void console_putc(CHAR16 c) {
    CHAR16 b[3];
    if (c == '\n') { b[0] = '\r'; b[1] = '\n'; b[2] = 0; }
    else           { b[0] = c;    b[1] = 0; }
    CON()->OutputString(CON(), b);
}
void puts_(const char *s) { while (*s) putc16((u8)*s++); }
void putnum(u64 n) {
    char buf[24]; int i = 23; buf[i] = 0;
    do { buf[--i] = '0' + n % 10; n /= 10; } while (n);
    puts_(buf + i);
}
static void put2(u32 n) { putc16('0' + n / 10 % 10); putc16('0' + n % 10); }
static void color(UINTN attr) { CON()->SetAttribute(CON(), attr); }
void os_color(UINTN attr) { color(attr); }
void os_reset_color(void) { color(base_attr); }

#define C_WHITE  base_attr
#define C_GREEN  0x0A
#define C_CYAN   0x0B
#define C_YELLOW 0x0E

/* Keys that os_interrupted() had to read while looking for Ctrl-C are queued here (FIFO), not lost. */
static CHAR16 kq_c[64]; static u16 kq_s[64]; static int kq_h, kq_t;

static CHAR16 getkey(u16 *scan) {
    EFI_INPUT_KEY k;
    for (;;) {
        if (kq_h != kq_t) { *scan = kq_s[kq_h]; CHAR16 c = kq_c[kq_h]; kq_h = (kq_h + 1) & 63; return c; }
        UINTN idx;
        ST->BootServices->WaitForEvent(1, &ST->ConIn->WaitForEvent, &idx);
        if (ST->ConIn->ReadKeyStroke(ST->ConIn, &k) == 0) { *scan = k.ScanCode; return k.Unicode; }
    }
}

/* Non-blocking: true if Ctrl-C or Esc is waiting in the keyboard buffer. */
int os_interrupted(void) {
    EFI_INPUT_KEY k; int hit = 0;
    while (ST->ConIn->ReadKeyStroke(ST->ConIn, &k) == 0) {
        if (k.Unicode == 3 || k.ScanCode == 0x17) hit = 1;                 /* Ctrl-C / Esc */
        else if (((kq_t + 1) & 63) != kq_h) { kq_c[kq_t] = k.Unicode; kq_s[kq_t] = k.ScanCode; kq_t = (kq_t + 1) & 63; }
    }
    return hit;
}
/* ---- graphics + pointer (used by the desktop, src/gui/gui.c) ---- */
static const EFI_GUID G_GOP = {0x9042a9de, 0x23dc, 0x4a38, {0x96,0xfb,0x7a,0xde,0xd0,0x80,0x51,0x6a}};
static const EFI_GUID G_SPP = {0x31878c87, 0x0b75, 0x11d5, {0x9a,0x4f,0x00,0x90,0x27,0x3f,0xc1,0x4d}};   /* simple pointer */
static const EFI_GUID G_APP = {0x8D59D32B, 0xC655, 0x4AE9, {0x9B,0x15,0xF2,0x59,0x04,0x99,0x2A,0x43}};   /* absolute pointer */

typedef struct { u32 Version, H, V, Format; } GOP_INFO;     /* the fields we need of EFI_GRAPHICS_OUTPUT_MODE_INFORMATION */
typedef struct { u32 MaxMode, Mode; GOP_INFO *Info; u64 InfoSize, Base, Size; } GOP_MODE;
typedef struct GOP {
    void *QueryMode, *SetMode;
    EFI_STATUS (EFIAPI *Blt)(struct GOP *, void *, u32, UINTN, UINTN, UINTN, UINTN, UINTN, UINTN, UINTN);
    GOP_MODE *Mode;
} GOP;
typedef struct { u64 x, y, z; u32 buttons; } ABS_STATE;
typedef struct { u64 minx, miny, minz, maxx, maxy, maxz; u32 attr; } ABS_MODE;
typedef struct ABSP { void *Reset; EFI_STATUS (EFIAPI *GetState)(struct ABSP *, ABS_STATE *); void *Wait; ABS_MODE *Mode; } ABSP;
typedef struct { int x, y, z; u8 l, r; } REL_STATE;
typedef struct RELP { void *Reset; EFI_STATUS (EFIAPI *GetState)(struct RELP *, REL_STATE *); void *Wait; void *Mode; } RELP;

static GOP *gop; static ABSP *absp; static RELP *relp;
static int  gfx_lw, gfx_lh, gfx_scale, gfx_ox, gfx_oy;       /* logical size, integer scale, centring offset (screen px) */
static u32 *gfx_big; static UINTN gfx_big_n;                  /* scaled copy of the frame, allocated once */
static int  ptr_x, ptr_y, ptr_b;                              /* pointer state in logical pixels */

/* ---- USB HID tablet read directly through EFI_USB_IO_PROTOCOL ----------------------------------------------------
 * The VirtualBox USB tablet is a HID device WITHOUT the boot protocol (class 3, subclass 0, protocol 0). The firmware's
 * pointer drivers only bind boot-protocol mice, so nothing drives the tablet and the pointer protocols stay silent (the
 * ones we can locate are empty shells from the console splitter). The firmware's USB bus driver still enumerates the
 * device, so we start an asynchronous interrupt transfer ourselves and keep the latest report.
 * Report layout (8 bytes, measured on the VM): [0] buttons (bit0 left, bit1 right, bit2 middle), [4..5] X and [6..7] Y,
 * little endian, 0..0x7FFF over the whole screen. */
static const EFI_GUID G_USBIO = {0x2B2F68D6, 0x0CD2, 0x44cf, {0x8E,0x8B,0xBB,0xA2,0x0B,0x1B,0x5B,0x75}};
typedef struct { u8 len, type, num, alt, neps, cls, sub, proto, str; } USB_IF;
typedef struct { u8 len, type, addr, attr; u16 maxpkt; u8 interval; } USB_EP;
typedef EFI_STATUS (EFIAPI *USB_ASYNC_CB)(void *data, UINTN len, void *ctx, u32 result);
static volatile u32 tab_x, tab_y, tab_b, tab_seq;       /* written by the transfer callback, read by os_pointer */
static u32 tab_last_seq; static int tab_started;

static EFI_STATUS EFIAPI tab_callback(void *data, UINTN len, void *ctx, u32 result) {
    const u8 *d = (const u8 *)data; (void)ctx;
    if (result == 0 && d && len >= 8) {
        tab_b = d[0] & 7; tab_x = (u32)d[4] | ((u32)d[5] << 8); tab_y = (u32)d[6] | ((u32)d[7] << 8); tab_seq++;
        /* We run as a firmware callback at a raised TPL: logging only touches the RAM ring (klog_atomic stops any file write). */
        klog_atomic++;
        if (tab_seq == 1) klog_info(KF_INPUT, "USB tablet: first report x=%u y=%u buttons=%u", tab_x, tab_y, tab_b);
        else if (klog_on(KF_INPUT, KL_VERBOSE)) {               /* rate limited: at most four reports a second */
            static u64 last_log;
            u64 t = os_ms64();
            if (t - last_log >= 250) { last_log = t; klog_verb(KF_INPUT, "pointer report #%u x=%u y=%u buttons=%u", tab_seq, tab_x, tab_y, tab_b); }
        }
        klog_atomic--;
    } else if (result != 0) {
        klog_atomic++; klog_debug(KF_INPUT, "USB tablet: transfer result 0x%x", result); klog_atomic--;
    }
    return 0;
}

/* Start reading every non-boot HID interface that has an interrupt IN endpoint (once). */
static void tablet_start(void) {
    EFI_BOOT_SERVICES *bs = ST->BootServices;
    typedef EFI_STATUS (EFIAPI *LocBufFn)(int, const void *, void *, UINTN *, EFI_HANDLE **);
    UINTN n = 0; EFI_HANDLE *h = NULL;
    if (tab_started) return;
    tab_started = 1;
    if (((LocBufFn)bs->slots3[6])(2 /* ByProtocol */, &G_USBIO, NULL, &n, &h) || !h) { klog_info(KF_INPUT, "no USB devices found (no tablet driver started)"); return; }
    klog_debug(KF_INPUT, "%u USB I/O handles to examine", (unsigned)n);
    for (UINTN i = 0; i < n && !tab_seq; i++) {
        void **io = NULL; USB_IF id; USB_EP ep; int found = 0;
        if (bs->HandleProtocol(h[i], &G_USBIO, (void **)&io) || !io) continue;
        if (((EFI_STATUS (EFIAPI *)(void *, USB_IF *))io[8])(io, &id) || id.cls != 3 || id.proto != 0) continue;   /* HID, no boot protocol */
        for (u8 e = 0; e < id.neps && !found; e++)
            if (((EFI_STATUS (EFIAPI *)(void *, u8, USB_EP *))io[9])(io, e, &ep) == 0 && (ep.addr & 0x80) && (ep.attr & 3) == 3) found = 1;
        if (!found || ep.maxpkt < 8) continue;
        /* AsyncInterruptTransfer(This, Endpoint, IsNewTransfer, PollingInterval ms, DataLength, Callback, Context) */
        EFI_STATUS rc = ((EFI_STATUS (EFIAPI *)(void *, u8, u8, UINTN, UINTN, USB_ASYNC_CB, void *))io[2])(io, ep.addr, 1, 8, ep.maxpkt, tab_callback, NULL);
        if (rc) klog_warn(KF_INPUT, "USB HID interface %u: cannot start the interrupt transfer (status 0x%llx)", (unsigned)i, (u64)rc);
        else klog_info(KF_INPUT, "USB tablet found: HID interface %u, endpoint 0x%x, packet %u bytes, polling started", (unsigned)i, (unsigned)ep.addr, (unsigned)ep.maxpkt);
    }
    bs->FreePool(h);
}

/* Latest tablet state for programs (services protocol `pointer`). The transfer is started at boot, so it is live in every program. */
int os_tablet(unsigned int *x, unsigned int *y, unsigned int *buttons) {
    tablet_start();
    if (!tab_seq) return 0;
    *x = tab_x; *y = tab_y; *buttons = tab_b;
    return 1;
}

/* Find the graphics output and pointer devices. Returns 0 if there is no graphics. */
int os_gfx_open(int *w, int *h) {
    EFI_BOOT_SERVICES *bs = ST->BootServices;
    gop = NULL; absp = NULL; relp = NULL;
    if (bs->LocateProtocol(&G_GOP, NULL, (void **)&gop) || !gop || !gop->Mode || !gop->Mode->Info) { gop = NULL; klog_warn(KF_DISPLAY, "no graphics output (GOP) found"); return 0; }
    if (bs->LocateProtocol(&G_APP, NULL, (void **)&absp)) absp = NULL;
    if (bs->LocateProtocol(&G_SPP, NULL, (void **)&relp)) relp = NULL;
    tablet_start();                                                 /* USB tablet without boot protocol (VirtualBox) */
    gfx_lw = *w = 640; gfx_lh = *h = 400;
    int sw = (int)gop->Mode->Info->H, sh = (int)gop->Mode->Info->V;
    gfx_scale = sw / gfx_lw < sh / gfx_lh ? sw / gfx_lw : sh / gfx_lh;
    if (gfx_scale < 1) gfx_scale = 1;
    gfx_ox = (sw - gfx_lw * gfx_scale) / 2; gfx_oy = (sh - gfx_lh * gfx_scale) / 2;
    if (gfx_ox < 0) gfx_ox = 0;
    if (gfx_oy < 0) gfx_oy = 0;
    klog_info(KF_DISPLAY, "graphics opened: screen %dx%d, desktop %dx%d at %dx, absolute pointer %s, relative pointer %s, USB tablet %s",
              sw, sh, gfx_lw, gfx_lh, gfx_scale, absp ? "yes" : "no", relp ? "yes" : "no", tab_seq ? "reporting" : "silent");
    ptr_x = gfx_lw / 2; ptr_y = gfx_lh / 2; ptr_b = 0;
    ST->ConOut->EnableCursor(ST->ConOut, 0);
    u32 black = 0;
    gop->Blt(gop, &black, 0 /* VideoFill */, 0, 0, 0, 0, (UINTN)sw, (UINTN)sh, 0);      /* black borders around the picture */
    return 1;
}

/* Show a w*h frame: integer-scaled as large as fits, centred. */
void os_gfx_present(const u32 *px, int w, int h) {
    if (!gop) return;
    int s = gfx_scale, sw = w * s, sh = h * s;
    int vw = (int)gop->Mode->Info->H, vh = (int)gop->Mode->Info->V;
    if (sw > vw) sw = vw;                                    /* screen smaller than the picture: clip */
    if (sh > vh) sh = vh;
    UINTN need = (UINTN)(w * s) * (UINTN)(h * s);
    if (need > gfx_big_n) { os_free(gfx_big); gfx_big = os_alloc(need * 4); gfx_big_n = gfx_big ? need : 0; }
    if (!gfx_big) return;
    int stride = w * s;
    for (int y = 0; y < h && y * s < sh; y++) {               /* widen one source row, then copy it s-1 times */
        u32 *row = gfx_big + (UINTN)(y * s) * (UINTN)stride; const u32 *src = px + y * w;
        for (int x = 0; x < w; x++) { u32 c = src[x]; for (int k = 0; k < s; k++) row[x * s + k] = c; }
        for (int k = 1; k < s && y * s + k < sh; k++) memcpy(row + (UINTN)k * (UINTN)stride, row, (UINTN)stride * 4);
    }
    gop->Blt(gop, gfx_big, 2 /* BufferToVideo */, 0, 0, (UINTN)gfx_ox, (UINTN)gfx_oy, (UINTN)sw, (UINTN)sh, (UINTN)stride * 4);
}

/* ---- display modes: list and switch the firmware's graphics mode (the text console follows it) ---- */
typedef EFI_STATUS (EFIAPI *GopQueryFn)(GOP *, u32, UINTN *, GOP_INFO **);
typedef EFI_STATUS (EFIAPI *GopSetFn)(GOP *, u32);
static GOP *display_gop(void) {
    GOP *g = NULL;
    if (ST->BootServices->LocateProtocol(&G_GOP, NULL, (void **)&g) || !g || !g->Mode || !g->Mode->Info) return NULL;
    return g;
}
/* Paint the whole framebuffer black. The UEFI text console only clears the screen area it believes in (1280x800), so
 * after a graphics program, or at a different resolution, this removes everything else. */
static void gop_black(void) {
    GOP *g = display_gop();
    u32 black = 0;
    if (g) g->Blt(g, &black, 0 /* VideoFill */, 0, 0, 0, 0, g->Mode->Info->H, g->Mode->Info->V, 0);
}
/* After a program: blank only what lies OUTSIDE the text console's area (graphics leftovers at a bigger resolution),
 * so text the program printed stays. The console grid is 8x19 pixels per cell. */
static void gop_black_outside_text(void) {
    GOP *g = display_gop();
    UINTN cols = 0, rows = 0; u32 black = 0;
    if (!g || ST->ConOut->QueryMode(ST->ConOut, (UINTN)ST->ConOut->Mode->Mode, &cols, &rows)) return;
    UINTN W = g->Mode->Info->H, H = g->Mode->Info->V, tw = cols * 8, th = rows * 19;
    if (tw < W) g->Blt(g, &black, 0, 0, 0, tw, 0, W - tw, H, 0);          /* strip to the right of the text area */
    if (th < H) g->Blt(g, &black, 0, 0, 0, 0, th, tw < W ? tw : W, H - th, 0);   /* strip below it */
}
int os_display_modes(void)   { GOP *g = display_gop(); return g ? (int)g->Mode->MaxMode : 0; }
int os_display_current(void) { GOP *g = display_gop(); return g ? (int)g->Mode->Mode : -1; }
int os_display_info(int i, int *w, int *h) {
    GOP *g = display_gop(); UINTN sz = 0; GOP_INFO *inf = NULL;
    if (!g || ((GopQueryFn)g->QueryMode)(g, (u32)i, &sz, &inf) || !inf) return 0;
    *w = (int)inf->H; *h = (int)inf->V;
    ST->BootServices->FreePool(inf);
    return 1;
}
int os_display_set(int i) {
    GOP *g = display_gop();
    if (!g || i < 0 || (u32)i >= g->Mode->MaxMode) { klog_warn(KF_DISPLAY, "mode %d does not exist", i); return 0; }
    EFI_STATUS rc = ((GopSetFn)g->SetMode)(g, (u32)i);
    if (rc) { klog_err(KF_DISPLAY, "SetMode(%d) failed (status 0x%llx)", i, (u64)rc); return 0; }
    klog_info(KF_DISPLAY, "graphics mode %d set: %ux%u", i, g->Mode->Info->H, g->Mode->Info->V);
    gop_black();
    ST->ConOut->ClearScreen(ST->ConOut);
    return 1;
}

void os_gfx_close(void) {
    klog_debug(KF_DISPLAY, "graphics closed, back to the text console");
    gop = NULL;
    gop_black();                                    /* the desktop covers more than the text console area */
    ST->ConOut->ClearScreen(ST->ConOut);
    ST->ConOut->EnableCursor(ST->ConOut, 1);
}

static int clampi(long long v, int lo, int hi) { return v < lo ? lo : v > hi ? hi : (int)v; }

/* Poll both pointer devices; the absolute one (tablet) is mapped onto the picture, the relative one (mouse) accumulates. */
int os_pointer(int *x, int *y, int *buttons, int w, int h) {
    int got = 0;
    if (!gop) return 0;
    if (absp && absp->Mode) {
        ABS_STATE a;
        if (absp->GetState(absp, &a) == 0) {
            u64 rx = absp->Mode->maxx - absp->Mode->minx + 1, ry = absp->Mode->maxy - absp->Mode->miny + 1;
            long long sx = (long long)((a.x - absp->Mode->minx) * (u64)gop->Mode->Info->H / rx);   /* screen pixel */
            long long sy = (long long)((a.y - absp->Mode->miny) * (u64)gop->Mode->Info->V / ry);
            ptr_x = clampi((sx - gfx_ox) / gfx_scale, 0, w - 1); ptr_y = clampi((sy - gfx_oy) / gfx_scale, 0, h - 1);
            ptr_b = (int)(a.buttons & 3); got = 1;
        }
    }
    if (tab_seq != tab_last_seq) {                                  /* new report from the directly driven USB tablet */
        u32 tx = tab_x, ty = tab_y, tb = tab_b; tab_last_seq = tab_seq;
        long long sx = (long long)tx * gop->Mode->Info->H / 0x8000, sy = (long long)ty * gop->Mode->Info->V / 0x8000;
        ptr_x = clampi((sx - gfx_ox) / gfx_scale, 0, w - 1); ptr_y = clampi((sy - gfx_oy) / gfx_scale, 0, h - 1);
        ptr_b = (int)(tb & 3); got = 1;
    }
    if (relp) {
        REL_STATE r;
        if (relp->GetState(relp, &r) == 0) {
            ptr_x = clampi(ptr_x + r.x, 0, w - 1); ptr_y = clampi(ptr_y + r.y, 0, h - 1);
            ptr_b = (r.l ? 1 : 0) | (r.r ? 2 : 0); got = 1;
        }
    }
    *x = ptr_x; *y = ptr_y; *buttons = ptr_b;
    return got;
}

/* Non-blocking key read (queue first, then the firmware). */
int os_key_poll(u16 *scan, CHAR16 *c) {
    EFI_INPUT_KEY k;
    if (kq_h != kq_t) { *scan = kq_s[kq_h]; *c = kq_c[kq_h]; kq_h = (kq_h + 1) & 63; return 1; }
    if (ST->ConIn->ReadKeyStroke(ST->ConIn, &k) == 0) { *scan = k.ScanCode; *c = k.Unicode; return 1; }
    return 0;
}

u64 os_ms64(void) {
    u64 v, f;
    __asm__ volatile("mrs %0, cntvct_el0" : "=r"(v));
    __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(f));
    if (!f) f = 1;
    return (v / f) * 1000 + (v % f) * 1000 / f;
}

/* Publish a protocol interface on a new handle (the Nova services protocol, see services.c). */
int os_install_protocol(const void *guid, void *iface) {
    EFI_HANDLE h = NULL;
    return ST->BootServices->InstallProtocolInterface(&h, guid, 0 /* EFI_NATIVE_INTERFACE */, iface) == 0;
}

/* Milliseconds from the ARM generic timer. */
u32 os_ms(void) {
    u64 v, f;
    __asm__ volatile("mrs %0, cntvct_el0" : "=r"(v));
    __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(f));
    f /= 1000; if (!f) f = 1;
    return (u32)(v / f);
}
void os_sleep(u32 ms) { ST->BootServices->Stall((UINTN)ms * 1000); }

/* Run a native UEFI program held in memory. cmdline becomes its "load options" (UCS-2), like a shell command line.
 * Returns 1 if the program ran (its exit status is in *status), 0 if it could not be loaded (*status = firmware error). */
/* While the shell captures output (pipes, >, popen), a native program's console writes must be captured too. Programs
 * write through ST->ConOut, so for the duration of the run ConOut points to a proxy whose OutputString feeds putc16
 * (which the shell captures). The proxy's other methods forward to the real console with the real `This`. */
static EFI_TEXT_OUT proxy_out;
static EFI_STATUS EFIAPI px_string(EFI_TEXT_OUT *t, CHAR16 *s) { (void)t; for (; *s; s++) if (*s != '\r') putc16(*s); return 0; }
static EFI_STATUS EFIAPI px_reset(EFI_TEXT_OUT *t, UINTN a) { (void)t; return ((EFI_STATUS (EFIAPI *)(EFI_TEXT_OUT *, UINTN))con_real->Reset)(con_real, a); }
static EFI_STATUS EFIAPI px_test(EFI_TEXT_OUT *t, CHAR16 *a) { (void)t; return ((EFI_STATUS (EFIAPI *)(EFI_TEXT_OUT *, CHAR16 *))con_real->TestString)(con_real, a); }
static EFI_STATUS EFIAPI px_query(EFI_TEXT_OUT *t, UINTN m, UINTN *c, UINTN *r) { (void)t; return con_real->QueryMode(con_real, m, c, r); }
static EFI_STATUS EFIAPI px_setmode(EFI_TEXT_OUT *t, UINTN a) { (void)t; return ((EFI_STATUS (EFIAPI *)(EFI_TEXT_OUT *, UINTN))con_real->SetMode)(con_real, a); }
static EFI_STATUS EFIAPI px_attr(EFI_TEXT_OUT *t, UINTN a) { (void)t; return con_real->SetAttribute(con_real, a); }
static EFI_STATUS EFIAPI px_clear(EFI_TEXT_OUT *t) { (void)t; return con_real->ClearScreen(con_real); }
static EFI_STATUS EFIAPI px_pos(EFI_TEXT_OUT *t, UINTN c, UINTN r) { (void)t; return con_real->SetCursorPosition(con_real, c, r); }
static EFI_STATUS EFIAPI px_cursor(EFI_TEXT_OUT *t, u8 on) { (void)t; return con_real->EnableCursor(con_real, on); }

static int word_len(const char *s) { int n = 0; while (s[n] && s[n] != ' ') n++; return n; }

int os_exec(const void *image, UINTN size, const char *cmdline, u64 *status) {
    u64 t0 = os_ms64();
    klog_info(KF_EXEC, "start \"%s\" (%u bytes)", cmdline, (unsigned)size);
    EFI_HANDLE h; EFI_STATUS r = ST->BootServices->LoadImage(0, self_image, NULL, (void *)image, size, &h);
    if (r) { *status = r; klog_err(KF_EXEC, "%.*s: the firmware refused to load the image (status 0x%llx)", word_len(cmdline), cmdline, (u64)r); return 0; }
    CHAR16 *opts = NULL; UINTN n = 0;
    while (cmdline[n]) n++;
    EFI_LOADED_IMAGE *li;
    if (ST->BootServices->HandleProtocol(h, &G_LOADED_IMAGE, (void **)&li) == 0 && (opts = os_alloc((n + 1) * 2))) {
        for (UINTN i = 0; i <= n; i++) opts[i] = (u8)cmdline[i];
        li->LoadOptions = opts; li->LoadOptionsSize = (u32)((n + 1) * 2);
    }
    UINTN xs = 0; CHAR16 *xd = NULL;
    services_child_begin();                                  /* snapshot of cwd + environment for the program's crt0 */
    int swapped = !con_real && dos_capturing();
    if (swapped) {
        con_real = ST->ConOut;
        proxy_out.Reset = (void *)px_reset; proxy_out.OutputString = px_string; proxy_out.TestString = (void *)px_test;
        proxy_out.QueryMode = px_query; proxy_out.SetMode = (void *)px_setmode; proxy_out.SetAttribute = px_attr;
        proxy_out.ClearScreen = px_clear; proxy_out.SetCursorPosition = px_pos; proxy_out.EnableCursor = px_cursor;
        proxy_out.Mode = con_real->Mode;
        ST->ConOut = &proxy_out;
    }
    *status = ST->BootServices->StartImage(h, &xs, &xd);
    if (*status) klog_warn(KF_EXEC, "%.*s exited with status 0x%llx after %llu ms", word_len(cmdline), cmdline, *status, os_ms64() - t0);
    else klog_info(KF_EXEC, "%.*s exited with status 0 after %llu ms", word_len(cmdline), cmdline, os_ms64() - t0);
    if (swapped) { ST->ConOut = con_real; con_real = NULL; }
    if (xd) os_free(xd);
    ST->BootServices->UnloadImage(h);
    gop_black_outside_text();                       /* a graphics program may have drawn beyond the console area */
    if (opts) os_free(opts);
    color(base_attr);
    disk_rescan();                                           /* the program wrote files through UEFI: resync the RAM store */
    klog_flush();                                            /* safe point: the program is gone */
    return 1;
}

int os_time(int *y, int *mo, int *d, int *h, int *mi, int *sec) {
    EFI_TIME t;
    if (ST->RuntimeServices->GetTime(&t, NULL) != 0) return 0;
    *y = t.Year; *mo = t.Month; *d = t.Day; *h = t.Hour; *mi = t.Minute; *sec = t.Second;
    return 1;
}
void os_size(int *cols, int *rows) {
    UINTN c = 80, r = 25;
    ST->ConOut->QueryMode(ST->ConOut, (UINTN)ST->ConOut->Mode->Mode, &c, &r);
    *cols = (int)c; *rows = (int)r;
}
void   os_goto(int col, int row) { ST->ConOut->SetCursorPosition(ST->ConOut, (UINTN)col, (UINTN)row); }
void   os_clear(void)            { gop_black(); ST->ConOut->ClearScreen(ST->ConOut); }
void   os_cursor(int on)         { ST->ConOut->EnableCursor(ST->ConOut, (u8)on); }
void   os_draw(const CHAR16 *s)  { ST->ConOut->OutputString(ST->ConOut, (CHAR16 *)s); }
CHAR16 os_readkey(u16 *scan)     { return getkey(scan); }

long long os_getchar(void) {
    u16 scan; CHAR16 c = getkey(&scan);
    return c == '\r' ? '\n' : c;
}

/* Read a line: backspace, and (when hist_on) Up/Down recall earlier commands. */
#define HIST_N 16
static char hist[HIST_N][256];
static int  hist_count, hist_on;

static void erase_chars(UINTN n) { while (n--) puts_("\b \b"); }

static void readline(char *buf, UINTN max) {
    UINTN len = 0; int hpos = hist_count;   /* hpos == hist_count means "the line being typed" */
    for (;;) {
        u16 scan; CHAR16 c = getkey(&scan);
        if (c == '\r' || c == '\n') { putc16('\n'); break; }
        if (c == 0x08) { if (len) { len--; puts_("\b \b"); } continue; }
        if (hist_on && (scan == 1 || scan == 2)) {
            int np = scan == 1 ? hpos - 1 : hpos + 1;
            if (np < 0 || np > hist_count || hist_count - np > HIST_N) continue;
            erase_chars(len); len = 0; hpos = np;
            if (np < hist_count) {
                const char *h = hist[np % HIST_N];
                while (h[len] && len < max - 1) { buf[len] = h[len]; putc16((u8)h[len]); len++; }
            }
            continue;
        }
        if (c >= 32 && c < 127 && len < max - 1) { buf[len++] = (char)c; putc16(c); }
    }
    buf[len] = 0;
    if (hist_on && len && !(hist_count && seq(hist[(hist_count - 1) % HIST_N], buf))) {
        UINTN k = 0; for (; buf[k] && k < 255; k++) hist[hist_count % HIST_N][k] = buf[k];
        hist[hist_count % HIST_N][k] = 0; hist_count++;
    }
}

/* ---- commands ---- */
static void cmd_time(void) {
    EFI_TIME t;
    if (ST->RuntimeServices->GetTime(&t, NULL) != 0) { puts_("time unavailable\n"); return; }
    putnum(t.Year); putc16('-'); put2(t.Month); putc16('-'); put2(t.Day);
    putc16(' '); put2(t.Hour); putc16(':'); put2(t.Minute); putc16(':'); put2(t.Second);
    putc16('\n');
}

static u8 mmap_buf[64 * 1024];
static void cmd_mem(void) {
    UINTN size = sizeof mmap_buf, key, dsz; u32 ver;
    if (ST->BootServices->GetMemoryMap(&size, (EFI_MEMORY_DESCRIPTOR *)mmap_buf, &key, &dsz, &ver) != 0) {
        klog_warn(KF_KERNEL, "memory map unavailable");
        puts_("memory map unavailable\n"); return;
    }
    u64 total = 0, free_ = 0;
    for (UINTN off = 0; off + dsz <= size; off += dsz) {
        EFI_MEMORY_DESCRIPTOR *d = (EFI_MEMORY_DESCRIPTOR *)(mmap_buf + off);
        u64 bytes = d->NumPages * 4096;
        if (d->Type != 0 && d->Type != 11 && d->Type != 12) total += bytes;  /* skip reserved/MMIO */
        if (d->Type == 7) free_ += bytes;                                     /* conventional */
    }
    klog_debug(KF_KERNEL, "memory: %llu MiB free of %llu MiB", free_ >> 20, total >> 20);
    puts_("free:  "); putnum(free_ >> 20);  puts_(" MiB\n");
    puts_("total: "); putnum(total >> 20); puts_(" MiB\n");
}

static const char *skip_ws(const char *s) { while (*s == ' ') s++; return s; }

static int parse_int(const char **sp, long long *out) {
    const char *s = skip_ws(*sp); int neg = 0, any = 0; long long v = 0;
    if (*s == '-') { neg = 1; s++; }
    while (*s >= '0' && *s <= '9') { v = v * 10 + (*s++ - '0'); any = 1; }
    if (!any) return 0;
    *out = neg ? -v : v; *sp = s; return 1;
}

static void cmd_calc(const char *args) {
    long long a, b, r; const char *s = args;
    if (!parse_int(&s, &a)) goto usage;
    s = skip_ws(s); char op = *s++;
    if (!parse_int(&s, &b)) goto usage;
    switch (op) {
        case '+': r = a + b; break;
        case '-': r = a - b; break;
        case '*': r = a * b; break;
        case '/': if (!b) { puts_("divide by zero\n"); return; } r = a / b; break;
        case '%': if (!b) { puts_("divide by zero\n"); return; } r = a % b; break;
        default: goto usage;
    }
    if (r < 0) { putc16('-'); r = -r; }
    putnum((u64)r); putc16('\n');
    return;
usage:
    puts_("usage: calc <int> <+|-|*|/|%> <int>\n");
}


/* ---- persistence: files live in the root of the boot (FAT) volume ---- */
static void disk_init(EFI_HANDLE image) {
    EFI_LOADED_IMAGE *li; EFI_SFS *sfs; EFI_FILE *r = NULL;
    disk_set_root(NULL);
    if (ST->BootServices->HandleProtocol(image, &G_LOADED_IMAGE, (void **)&li)) { klog_err(KF_DISK, "boot image has no loaded-image protocol: no disk"); return; }
    if (ST->BootServices->HandleProtocol(li->DeviceHandle, &G_SIMPLE_FS, (void **)&sfs)) { klog_err(KF_DISK, "boot device has no file system protocol: no disk"); return; }
    if (sfs->OpenVolume(sfs, &r)) { r = NULL; klog_err(KF_DISK, "cannot open the boot volume: no disk"); }
    else klog_debug(KF_DISK, "boot volume opened");
    disk_set_root(r);
}

/* Like os_exec, but the program is read from the disk (for programs too big for the file store). */
int os_exec_file(const char *abs, UINTN size, const char *cmdline, u64 *status) {
    CHAR16 w[PATHMAX + 2]; EFI_FILE *h;
    *status = 1;
    EFI_FILE *root = disk_root();
    if (!root || !disk_widen(abs, w) || root->Open(root, &h, w, FILE_READ, 0)) return 0;
    void *buf = os_alloc(size);
    if (!buf) { h->Close(h); *status = 9; return 0; }
    UINTN n = size;
    EFI_STATUS r = h->Read(h, &n, buf);
    h->Close(h);
    if (r || n != size) { os_free(buf); *status = r ? r : 4; return 0; }
    int ran = os_exec(buf, size, cmdline, status);
    os_free(buf);
    return ran;
}

static const char S_HELLO[] =
    "int main() {\n"
    "    prints(\"Hello from Nova!\\n\");\n"
    "    return 0;\n"
    "}\n";
static const char S_FIB[] =
    "int fib(int n) {\n"
    "    if (n < 2) return n;\n"
    "    return fib(n - 1) + fib(n - 2);\n"
    "}\n"
    "int main() {\n"
    "    for (int i = 0; i < 15; i++) print(fib(i));\n"
    "    return 0;\n"
    "}\n";
static const char S_PRIMES[] =
    "int sieve[200];\n"
    "int main() {\n"
    "    for (int i = 2; i < 200; i++) sieve[i] = 1;\n"
    "    for (int i = 2; i < 200; i++) {\n"
    "        if (sieve[i]) {\n"
    "            print(i);\n"
    "            for (int j = i * i; j < 200; j += i) sieve[j] = 0;\n"
    "        }\n"
    "    }\n"
    "    return 0;\n"
    "}\n";

static const char S_DEMO[] =
    "@echo off\n"
    "rem Nova demo batch file.  Try:  demo World\n"
    "echo Hello, %1!\n"
    "date\n"
    "echo.\n"
    "echo C programs on this disk:\n"
    "dir *.c\n"
    "echo Lines that mention main:\n"
    "type fib.c | find /n main\n";

static const char S_STRINGS[] =
    "/* strings, pointers and the built-in library */\n"
    "char name[40];\n"
    "int main() {\n"
    "    prints(\"Your name? \");\n"
    "    readline(name, 40);\n"
    "    prints(\"Hello, \"); prints(name); prints(\"! (\");\n"
    "    print(strlen(name));\n"
    "    puts(\" letters)\");\n"
    "    return 0;\n"
    "}\n";

static const char S_STRUCTS[] =
    "/* structs and printf */\n"
    "struct Point { int x; int y; };\n"
    "struct Node { int val; struct Node *next; };\n"
    "struct Node pool[3];\n"
    "\n"
    "int main() {\n"
    "    struct Point p; p.x = 3; p.y = 4;\n"
    "    printf(\"point (%d, %d), distance^2 = %d\\n\", p.x, p.y, p.x * p.x + p.y * p.y);\n"
    "    for (int i = 0; i < 3; i++) { pool[i].val = i * 100; if (i < 2) pool[i].next = &pool[i + 1]; }\n"
    "    struct Node *n = pool; int total = 0;\n"
    "    while (n) { printf(\"node %3d\\n\", n->val); total += n->val; n = n->next; }\n"
    "    printf(\"total = %d, hex = 0x%x\\n\", total, total);\n"
    "    return 0;\n"
    "}\n";

static void seed_one(const char *name, const char *text) {
    if (fs_find(name)) return;            /* user's saved version wins */
    File *f = fs_create(name);
    if (f) { fs_put(f, text); disk_save(f); }
}
static void fs_seed(void) {
    seed_one("hello.c", S_HELLO);
    seed_one("fib.c", S_FIB);
    seed_one("primes.c", S_PRIMES);
    seed_one("demo.bat", S_DEMO);
    seed_one("strings.c", S_STRINGS);
    seed_one("structs.c", S_STRUCTS);
}

/* copy first word of s into out, return pointer after it */
static const char *word(const char *s, char *out, UINTN max) {
    UINTN n = 0; s = skip_ws(s);
    while (*s && *s != ' ') { if (n < max - 1) out[n++] = *s; s++; }
    out[n] = 0; return skip_ws(s);
}

static void cmd_cat(const char *args) {
    char name[PATHMAX]; word(args, name, sizeof name);
    File *f = fs_find(name);
    if (!f) { puts_("no such file\n"); return; }
    if (f->isdir) { puts_("is a directory\n"); return; }
    UINTN ln = 1; int bol = 1;
    for (UINTN i = 0; i < f->len; i++) {
        if (bol) { color(C_CYAN); if (ln < 10) putc16(' '); putnum(ln++); puts_("  "); color(C_WHITE); bol = 0; }
        putc16((u8)f->data[i]);
        if (f->data[i] == '\n') bol = 1;
    }
}

static void cmd_edit(const char *args) {
    char a[PATHMAX], name[PATHMAX];
    const char *rest = word(args, a, sizeof a);
    int append = seq(a, "-a");
    if (append) word(rest, name, sizeof name); else for (UINTN k = 0; (name[k] = a[k]); k++) {}
    if (!name[0]) { puts_("usage: ed [-a] <file>\n"); return; }
    File *f = fs_create(name);
    if (!f) { puts_("cannot create file (bad name, missing directory, or disk full)\n"); return; }
    if (!append) { f->len = 0; f->data[0] = 0; }
    color(C_YELLOW);
    puts_(append ? "Appending" : "Writing"); puts_(" "); puts_(name);
    puts_(". Type lines; a single '.' on its own line saves and exits.\n");
    color(C_WHITE);
    char line[256];
    for (;;) {
        readline(line, sizeof line);
        if (seq(line, ".")) break;
        fs_put(f, line); fs_put(f, "\n");
    }
    if (disk_save(f)) puts_("saved to disk.\n");
    else { color(C_YELLOW); puts_("warning: could not save to disk (kept in RAM only)\n"); color(C_WHITE); }
}

static void banner(void) {
    color(C_CYAN);
    puts_("\n _   _   ___  __     __    _    \n"
          "| \\ | | / _ \\ \\ \\   / /   / \\   \n"
          "|  \\| || | | | \\ \\ / /   / _ \\  \n"
          "| |\\  || |_| |  \\ V /   / ___ \\ \n"
          "|_| \\_| \\___/    \\_/   /_/   \\_\\\n\n");
    color(C_WHITE);
    puts_("Nova " NOVA_VERSION " (arm64) - type 'help' for commands, 'nc' for the file manager.\n\n");
}

/* color <bf>: DOS-style, b = background (0-7), f = foreground (0-F) in hex. "color" alone resets. */
static void cmd_color(const char *args) {
    args = skip_ws(args);
    UINTN v = 0x0F;
    if (*args) {
        int d[2], n = 0;
        for (; n < 2 && args[n]; n++) {
            char c = args[n];
            d[n] = c >= '0' && c <= '9' ? c - '0' : c >= 'a' && c <= 'f' ? c - 'a' + 10 : c >= 'A' && c <= 'F' ? c - 'A' + 10 : -1;
            if (d[n] < 0) break;
        }
        if (n != 2 || d[0] > 7 || d[0] == d[1]) { puts_("usage: color <bg><fg>  e.g. color 1f (white on blue), color 0a (green on black)\n"); return; }
        v = (UINTN)(d[0] * 16 + d[1]);
    }
    base_attr = v; color(base_attr); ST->ConOut->ClearScreen(ST->ConOut);
}

/* ---- core module: kernel built-ins, registered through the command registry ---- */
static void c_time(const char *a)  { (void)a; cmd_time(); }
static void c_mem(const char *a)   { (void)a; cmd_mem(); }
static void c_clear(const char *a) { (void)a; ST->ConOut->ClearScreen(ST->ConOut); }
static void c_about(const char *a) { (void)a; puts_("Nova " NOVA_VERSION ": a tiny hobby OS. Kernel in C, boots via UEFI on ARM64.\nBuilt from git " NOVA_GIT " after "); putnum(NOVA_PROMPTS); puts_(" prompts (see docs/PROMPTS.md).\n"); }
static void c_reboot(const char *a)   { (void)a; klog_info(KF_KERNEL, "reboot"); klog_flush(); ST->RuntimeServices->ResetSystem(RESET_COLD, 0, 0, NULL); }
static void c_shutdown(const char *a) { (void)a; klog_info(KF_KERNEL, "shutdown"); klog_flush(); ST->RuntimeServices->ResetSystem(RESET_SHUTDOWN, 0, 0, NULL); }

static void pad_to(const char *s, int w) { int n = 0; while (s[n]) { putc16((u8)s[n]); n++; } for (; n < w; n++) putc16(' '); }

static void c_help(const char *args) {
    char w[24]; UINTN n = 0; args = skip_ws(args);
    while (*args && *args != ' ' && n < 23) { char ch = *args++; w[n++] = (char)(ch >= 'A' && ch <= 'Z' ? ch + 32 : ch); }
    w[n] = 0;
    if (n) {
        const Command *c = cmd_find(w);
        if (!c) { puts_("No such command: "); puts_(w); putc16('\n'); return; }
        puts_("usage:  "); puts_(c->usage[0] ? c->usage : c->name); putc16('\n');
        puts_("        "); puts_(c->help[0] ? c->help : "(alias)"); putc16('\n');
        puts_("module: "); puts_(c->module); putc16('\n');
        return;
    }
    puts_("Nova commands (case-insensitive; Up/Down recall history; 'help <cmd>' for details)\n");
    const char *seen[16]; int nseen = 0;
    for (int i = 0; i < cmd_count(); i++) {
        const char *g = cmd_at(i)->group;
        if (!g) continue;
        int dup = 0; for (int k = 0; k < nseen; k++) if (seq(seen[k], g)) dup = 1;
        if (dup || nseen >= 16) continue;
        seen[nseen++] = g;
        color(C_CYAN); puts_("\n"); puts_(g); puts_("\n"); color(C_WHITE);
        for (int j = 0; j < cmd_count(); j++) {
            const Command *c = cmd_at(j);
            if (c->group && seq(c->group, g)) { puts_("  "); pad_to(c->usage, 38); puts_(c->help); putc16('\n'); }
        }
    }
    puts_("\nPipes and redirection: type big.txt | find /i main | sort     dir > list.txt\n"
          "Typing the name of a .bat or .c file runs it. autoexec.bat runs at boot.\n"
          "Programs in /apps run by name: edit, nano (editors), nc (file manager), hello, ...\n");
}

static void c_mods(const char *a) {
    (void)a;
    for (int i = 0; i < n_modules; i++) {
        int cnt = 0;
        for (int j = 0; j < cmd_count(); j++) if (seq(cmd_at(j)->module, modules[i].name)) cnt++;
        puts_("  "); pad_to(modules[i].name, 8); putnum((u64)cnt); puts_(" cmds   "); puts_(modules[i].desc); putc16('\n');
    }
}

static void c_command(const char *a);

void kernel_init(void) {
    static const Command cmds[] = {
        { "help",     "System", "help [command]",      "list commands, or explain one",              c_help },
        { "mods",     "System", "mods",                "list loaded modules",                        c_mods },
        { "about",    "System", "about",               "about Nova",                               c_about },
        { "time",     "System", "time",                "show the current date and time",             c_time },
        { "mem",      "System", "mem",                 "free / total memory",                        c_mem },
        { "color",    "System", "color <bg><fg>",      "set text colours, e.g. color 1f; none resets", cmd_color },
        { "clear",    0, "", "", c_clear },
        { "command",  "System", "command",             "start a nested command prompt (EXIT returns)", c_command },
        { "reboot",   "System", "reboot",              "restart the machine",                        c_reboot },
        { "shutdown", "System", "shutdown",            "power off",                                  c_shutdown },
        { "calc",     "Tools",  "calc a op b",         "integer math: + - * / %",                    cmd_calc },
        { "ed",       "Files",  "ed [-a] <file>",      "simple line editor; a single '.' line saves", cmd_edit },
        { "cat",      "Files",  "cat <file>",          "show a file with line numbers",              cmd_cat },
        { 0 }
    };
    cmd_register_all(cmds);
}


/* The command loop. The top-level shell never returns; a nested one (the `command` command) returns on `exit`. */
static void shell_loop(int nested) {
    char line[256];
    for (;;) {
        color(C_GREEN); puts_("nova"); color(C_WHITE); puts_(":/"); puts_(fs_cwd()); puts_("> ");
        hist_on = 1; readline(line, sizeof line); hist_on = 0;
        if (nested) {
            const char *l = skip_ws(line);
            if ((l[0] | 32) == 'e' && (l[1] | 32) == 'x' && (l[2] | 32) == 'i' && (l[3] | 32) == 't' && !skip_ws(l + 4)[0]) break;
        }
        klog_debug(KF_SHELL, "command: %s", line);
        dos_exec(line);
        klog_debug(KF_SHELL, "command finished, status %d", dos_status);
        klog_flush();                                        /* safe point: the command is done */
    }
}
static void c_command(const char *a) {
    (void)a;
    color(C_CYAN); puts_("Nova command prompt - type EXIT to return.\n"); color(C_WHITE);
    shell_loop(1);
}

/* nova.ini `startup=<command>`: run after boot (before the first prompt), e.g. `startup=gui` opens the desktop. Empty or
 * `none` disables it; when the command ends (the desktop's File > Exit) the shell prompt follows as usual. */
static void run_startup(void) {
    File *f = fs_find("nova.ini");
    if (!f || f->isdir || !f->data) return;
    const char *p = (const char *)f->data, *end = p + f->len;
    while (p < end) {
        const char *eol = p; while (eol < end && *eol != '\n' && *eol != '\r') eol++;
        if (eol - p > 8 && p[0] == 's' && p[1] == 't' && p[2] == 'a' && p[3] == 'r' && p[4] == 't' && p[5] == 'u' && p[6] == 'p' && p[7] == '=') {
            char cmd[96]; int n = 0;
            for (const char *v = p + 8; v < eol && n < 94; v++) cmd[n++] = *v;
            while (n > 0 && (cmd[n - 1] == ' ' || cmd[n - 1] == '\t')) n--;
            cmd[n] = 0;
            if (n && !seq(cmd, "none")) { klog_info(KF_SHELL, "startup command: %s", cmd); dos_exec(cmd); }
            return;
        }
        p = eol; while (p < end && (*p == '\n' || *p == '\r')) p++;
    }
}

EFI_STATUS EFIAPI efi_main(EFI_HANDLE image, EFI_SYSTEM_TABLE *st) {
    ST = st;
    self_image = image;
    u64 boot_t0 = os_ms64();
    klog_init(os_ms64);                              /* first thing: every later step can log */
    klog_info(KF_KERNEL, "Nova " NOVA_VERSION " (git " NOVA_GIT ") starting, firmware revision 0x%x", st->FirmwareRevision);
    st->BootServices->SetWatchdogTimer(0, 0, 0, NULL);  /* firmware would reboot us after 5 min otherwise */
    st->ConOut->EnableCursor(st->ConOut, 1);
    st->ConOut->ClearScreen(st->ConOut);
    disk_init(image);
    u64 t_disk = os_ms64();
    disk_load();
    { int nf = 0, nd = 0; for (int i = 0; i < MAXFILES; i++) if (files[i].used) { if (files[i].isdir) nd++; else nf++; }
      klog_info(KF_DISK, "volume loaded: %d files, %d directories in %llu ms", nf, nd, os_ms64() - t_disk); }
    logfile_init();                                  /* nova.ini log settings, /nova.log rotation, first flush */
    tablet_start();                                  /* USB tablet: read it ourselves, programs get it via the services protocol */
    fs_seed();
    display_apply_saved();                  /* the resolution chosen with `mode` (nova.ini), before anything is drawn */
    banner();
    if (!disk_root()) { color(C_YELLOW); puts_("note: no writable disk found - files are RAM only.\n\n"); color(C_WHITE); }
    modules_init();
    klog_info(KF_KERNEL, "%d modules, %d commands registered", n_modules, cmd_count());
    services_init();
    if (fs_find("autoexec.bat")) { klog_info(KF_SHELL, "running autoexec.bat"); dos_exec("autoexec.bat"); }
    run_startup();                                   /* nova.ini startup=gui: `make run` lands on the desktop */
#ifdef AUTOCMD        /* -DAUTOCMD: run tests/autocmd.inc at boot (headless checks) */
#include "autocmd.inc"
#endif

    klog_info(KF_KERNEL, "boot complete after %llu ms, shell ready", os_ms64() - boot_t0);
    klog_flush();
    shell_loop(0);
    return 0;
}
