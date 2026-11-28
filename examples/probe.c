/* probe.efi - reports the graphics mode and which pointer devices the firmware exposes (and moves/clicks seen). */
typedef unsigned long long u64; typedef unsigned int u32; typedef unsigned short u16; typedef unsigned char u8;
typedef void *HANDLE;
typedef struct Out { void *Reset; u64 (*OutputString)(struct Out *, u16 *); } Out;
typedef struct { char hdr[24]; u16 *vendor; u32 rev; HANDLE cin_h; void *cin; HANDLE cout_h; Out *cout; HANDLE err_h; void *err; void *runtime; struct { char hdr[24]; void *fn[64]; } *bs; } ST;
typedef struct { u32 a; u16 b, c; u8 d[8]; } GUID;
typedef u64 (*Loc)(const GUID *, void *, void **);
typedef u64 (*Stall)(u64);

static const GUID GOP = { 0x9042a9de, 0x23dc, 0x4a38, { 0x96, 0xfb, 0x7a, 0xde, 0xd0, 0x80, 0x51, 0x6a } };
static const GUID SPP = { 0x31878c87, 0x0b75, 0x11d5, { 0x9a, 0x4f, 0x00, 0x90, 0x27, 0x3f, 0xc1, 0x4d } };   /* simple pointer */
static const GUID APP = { 0x8D59D32B, 0xC655, 0x4AE9, { 0x9B, 0x15, 0xF2, 0x59, 0x04, 0x99, 0x2A, 0x43 } };   /* absolute pointer */

static Out *con;
static void say(const char *s) { u16 b[2]; for (; *s; s++) { if (*s == '\n') { b[0] = '\r'; b[1] = 0; con->OutputString(con, b); } b[0] = (u16)*s; b[1] = 0; con->OutputString(con, b); } }
static void num(u64 v) { char t[24]; int i = 23; t[i] = 0; do { t[--i] = '0' + v % 10; v /= 10; } while (v); say(t + i); }

typedef struct { u32 MaxMode, Mode; struct { u32 Ver, H, V, Fmt; } *Info; u64 InfoSize, Base, Size; } GopMode;
typedef struct { void *q, *s, *blt; GopMode *Mode; } Gop;
typedef struct { u64 x, y, z; u32 act; } AbsState;
typedef struct { u64 Min, Max, Min2; u64 mx, my, mz; u32 attr; } AbsMode;   /* AbsoluteMinX.. (UINT64 each), Attributes */
typedef struct { void *Reset; u64 (*GetState)(void *, AbsState *); void *WaitForInput; void *Mode; } AbsPtr;
typedef struct { int x, y, z; u8 l, r; } RelState;
typedef struct { void *Reset; u64 (*GetState)(void *, RelState *); void *Wait; struct { u64 ResX, ResY, ResZ; u8 L, R; } *Mode; } RelPtr;

u64 efi_main(HANDLE image, ST *st) {
    (void)image; con = st->cout;
    Loc loc = (Loc)st->bs->fn[37];
    Gop *g = 0; AbsPtr *ap = 0; RelPtr *rp = 0;
    say("probe: ");
    if (!loc(&GOP, 0, (void **)&g) && g) { say("GOP "); num(g->Mode->Info->H); say("x"); num(g->Mode->Info->V); say(" fmt "); num(g->Mode->Info->Fmt); say("; "); } else say("no GOP; ");
    say(loc(&APP, 0, (void **)&ap) == 0 && ap ? "ABSOLUTE pointer: yes; " : "absolute pointer: no; ");
    say(loc(&SPP, 0, (void **)&rp) == 0 && rp ? "SIMPLE pointer: yes\n" : "simple pointer: no\n");
    if (ap || rp) {
        say("move the mouse / click for 8 seconds...\n");
        int events = 0;
        for (int t = 0; t < 400; t++) {
            if (ap) { AbsState s; if (ap->GetState(ap, &s) == 0) { events++; if (events < 6 || (events % 50) == 0) { say("  abs x="); num(s.x); say(" y="); num(s.y); say(" buttons="); num(s.act); say("\n"); } } }
            if (rp) { RelState s; if (rp->GetState(rp, &s) == 0) { events++; if (events < 6 || (events % 50) == 0) { say("  rel dx="); num((u64)(long long)s.x); say(" dy="); num((u64)(long long)s.y); say(" L="); num(s.l); say("\n"); } } }
            ((Stall)st->bs->fn[28])(20000);
        }
        say("events seen: "); num((u64)events); say("\n");
    }
    return 0;
}
