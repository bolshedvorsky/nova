/*
 * Nova - a tiny command-line operating system for ARM64 (UEFI).
 *
 * No libc, no external headers: the few UEFI structures we need are declared
 * below. Layouts must match the UEFI spec exactly (padding with void* slots).
 */

#include "os.h"
#include "cc.h"
#include "fs.h"
#include "nc.h"
#include "cmd.h"

typedef u64                EFI_STATUS;
typedef void              *EFI_HANDLE;

#define EFIAPI

typedef struct { u64 sig; u32 rev, size, crc, reserved; } EFI_TABLE_HEADER;
typedef struct { u16 ScanCode; CHAR16 Unicode; } EFI_INPUT_KEY;
typedef struct { u16 Year; u8 Month, Day, Hour, Minute, Second, Pad1;
                 u32 Nanosecond; i16 TimeZone; u8 Daylight, Pad2; } EFI_TIME;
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
    void *slots2a[6]; /* SignalEvent ... UninstallProtocolInterface */
    EFI_STATUS (EFIAPI *HandleProtocol)(EFI_HANDLE, const void *, void **);
    void *slots2b[5]; /* Reserved .. InstallConfigurationTable */
    EFI_STATUS (EFIAPI *LoadImage)(u8, EFI_HANDLE, void *, void *, UINTN, EFI_HANDLE *);
    EFI_STATUS (EFIAPI *StartImage)(EFI_HANDLE, UINTN *, CHAR16 **);
    void *slot_exit;
    EFI_STATUS (EFIAPI *UnloadImage)(EFI_HANDLE);
    void *slots2c[2]; /* ExitBootServices, GetNextMonotonicCount */
    EFI_STATUS (EFIAPI *Stall)(UINTN);
    EFI_STATUS (EFIAPI *SetWatchdogTimer)(UINTN, u64, UINTN, CHAR16 *);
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

typedef struct EFI_FILE {
    u64 Revision;
    EFI_STATUS (EFIAPI *Open)(struct EFI_FILE *, struct EFI_FILE **, CHAR16 *, u64 mode, u64 attrs);
    EFI_STATUS (EFIAPI *Close)(struct EFI_FILE *);
    EFI_STATUS (EFIAPI *Delete)(struct EFI_FILE *);
    EFI_STATUS (EFIAPI *Read)(struct EFI_FILE *, UINTN *, void *);
    EFI_STATUS (EFIAPI *Write)(struct EFI_FILE *, UINTN *, void *);
} EFI_FILE;

typedef struct EFI_SFS {
    u64 Revision;
    EFI_STATUS (EFIAPI *OpenVolume)(struct EFI_SFS *, EFI_FILE **);
} EFI_SFS;

typedef struct { u64 Size, FileSize, PhysicalSize; EFI_TIME Create, Access, Modify; u64 Attribute; CHAR16 FileName[1]; } EFI_FILE_INFO;

#define FILE_READ   1ULL
#define FILE_WRITE  2ULL
#define FILE_CREATE 0x8000000000000000ULL
#define ATTR_DIR    0x10ULL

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

void *os_alloc(UINTN n) { void *p = NULL; return ST->BootServices->AllocatePool(2 /* EfiLoaderData */, n, &p) == 0 ? p : NULL; }
void  os_free(void *p)  { if (p) ST->BootServices->FreePool(p); }
static UINTN base_attr = 0x0F;
static EFI_HANDLE self_image;     /* our own image handle: parent of programs started with exec */   /* user-selected text colour (the `color` command) */

void console_putc(CHAR16 c) {
    CHAR16 b[3];
    if (c == '\n') { b[0] = '\r'; b[1] = '\n'; b[2] = 0; }
    else           { b[0] = c;    b[1] = 0; }
    ST->ConOut->OutputString(ST->ConOut, b);
}
void puts_(const char *s) { while (*s) putc16((u8)*s++); }
void putnum(u64 n) {
    char buf[24]; int i = 23; buf[i] = 0;
    do { buf[--i] = '0' + n % 10; n /= 10; } while (n);
    puts_(buf + i);
}
static void put2(u32 n) { putc16('0' + n / 10 % 10); putc16('0' + n % 10); }
static void color(UINTN attr) { ST->ConOut->SetAttribute(ST->ConOut, attr); }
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
/* Run a native UEFI program held in memory. cmdline becomes its "load options" (UCS-2), like a shell command line.
 * Returns 1 if the program ran (its exit status is in *status), 0 if it could not be loaded (*status = firmware error). */
int os_exec(const void *image, UINTN size, const char *cmdline, u64 *status) {
    EFI_HANDLE h; EFI_STATUS r = ST->BootServices->LoadImage(0, self_image, NULL, (void *)image, size, &h);
    if (r) { *status = r; return 0; }
    CHAR16 *opts = NULL; UINTN n = 0;
    while (cmdline[n]) n++;
    EFI_LOADED_IMAGE *li;
    if (ST->BootServices->HandleProtocol(h, &G_LOADED_IMAGE, (void **)&li) == 0 && (opts = os_alloc((n + 1) * 2))) {
        for (UINTN i = 0; i <= n; i++) opts[i] = (u8)cmdline[i];
        li->LoadOptions = opts; li->LoadOptionsSize = (u32)((n + 1) * 2);
    }
    UINTN xs = 0; CHAR16 *xd = NULL;
    *status = ST->BootServices->StartImage(h, &xs, &xd);
    if (xd) os_free(xd);
    ST->BootServices->UnloadImage(h);
    if (opts) os_free(opts);
    color(base_attr);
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
void   os_clear(void)            { ST->ConOut->ClearScreen(ST->ConOut); }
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
        puts_("memory map unavailable\n"); return;
    }
    u64 total = 0, free_ = 0;
    for (UINTN off = 0; off + dsz <= size; off += dsz) {
        EFI_MEMORY_DESCRIPTOR *d = (EFI_MEMORY_DESCRIPTOR *)(mmap_buf + off);
        u64 bytes = d->NumPages * 4096;
        if (d->Type != 0 && d->Type != 11 && d->Type != 12) total += bytes;  /* skip reserved/MMIO */
        if (d->Type == 7) free_ += bytes;                                     /* conventional */
    }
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
static EFI_FILE *root;

static void disk_init(EFI_HANDLE image) {
    EFI_LOADED_IMAGE *li; EFI_SFS *sfs;
    root = NULL;
    if (ST->BootServices->HandleProtocol(image, &G_LOADED_IMAGE, (void **)&li)) return;
    if (ST->BootServices->HandleProtocol(li->DeviceHandle, &G_SIMPLE_FS, (void **)&sfs)) return;
    if (sfs->OpenVolume(sfs, &root)) root = NULL;
}

static int widen(const char *n, CHAR16 *w) {          /* "a/b" -> L"a\b" */
    UINTN i = 0;
    for (; n[i]; i++) { if (i >= PATHMAX + 1) return 0; w[i] = n[i] == '/' ? '\\' : (u8)n[i]; }
    w[i] = 0; return 1;
}

int disk_save(File *f) {
    CHAR16 w[PATHMAX + 2]; EFI_FILE *h;
    if (f->big) return 0;                                 /* never overwrite a big file with its empty stub */
    if (!root || !widen(f->name, w)) return 0;
    if (root->Open(root, &h, w, FILE_READ | FILE_WRITE, 0) == 0) h->Delete(h);  /* start from empty */
    if (root->Open(root, &h, w, FILE_READ | FILE_WRITE | FILE_CREATE, 0)) return 0;
    UINTN n = f->len;
    int ok = h->Write(h, &n, f->data) == 0 && n == f->len;
    h->Close(h);
    return ok;
}

int disk_mkdir(const char *abs) {
    CHAR16 w[PATHMAX + 2]; EFI_FILE *h;
    if (!root || !widen(abs, w)) return 0;
    if (root->Open(root, &h, w, FILE_READ | FILE_WRITE | FILE_CREATE, ATTR_DIR)) return 0;
    h->Close(h);
    return 1;
}

void disk_delete(const char *abs) {                    /* file or empty directory */
    CHAR16 w[PATHMAX + 2]; EFI_FILE *h;
    if (!root || !widen(abs, w)) return;
    if (root->Open(root, &h, w, FILE_READ | FILE_WRITE, 0) == 0) h->Delete(h);
}

static int pathcat(char *out, const char *prefix, const char *name) {
    int n = 0;
    for (; prefix[n]; n++) out[n] = prefix[n];
    if (n) out[n++] = '/';
    for (int k = 0; name[k]; k++) { if (n >= PATHMAX - 1) return 0; out[n++] = name[k]; }
    out[n] = 0; return 1;
}

/* Recursively mirror the boot volume into the RAM store. The firmware's own "EFI" directory is skipped. */
static void load_dir(EFI_FILE *dir, const char *prefix, int depth) {
    u64 info[96];                                       /* one EFI_FILE_INFO, 8-byte aligned */
    for (;;) {
        UINTN sz = sizeof info;
        if (dir->Read(dir, &sz, info) || sz == 0) break;
        EFI_FILE_INFO *fi = (EFI_FILE_INFO *)info;
        if (fi->FileName[0] == '.') continue;
        char name[PATHMAX]; UINTN k = 0; int ok = 1;
        for (; fi->FileName[k]; k++) { if (k >= PATHMAX - 6 || fi->FileName[k] > 127) { ok = 0; break; } name[k] = (char)fi->FileName[k]; }
        name[k] = 0;
        if (!ok) continue;
        if (depth == 0 && (name[0] | 32) == 'e' && (name[1] | 32) == 'f' && (name[2] | 32) == 'i' && !name[3]) continue;
        char path[PATHMAX]; CHAR16 w[PATHMAX + 2]; EFI_FILE *h;
        if (!pathcat(path, prefix, name) || !widen(path, w) || root->Open(root, &h, w, FILE_READ, 0)) continue;
        if (fi->Attribute & ATTR_DIR) {
            if (fs_create_abs(path, 1) && depth < 12) load_dir(h, path, depth + 1);
        } else {
            if (fi->FileSize > FILESZ) {          /* too big for the RAM store: list it, but never load (or rewrite) it */
                fs_create_big(path, (UINTN)fi->FileSize);
                h->Close(h); continue;
            }
            UINTN want = (UINTN)fi->FileSize;
            File *f = fs_create_abs(path, 0);
            if (f && fs_reserve(f, want)) { UINTN n = want; if (h->Read(h, &n, f->data) == 0) { f->len = n; f->data[n] = 0; } }
            else if (f) { color(C_YELLOW); puts_("note: out of memory loading "); puts_(path); putc16('\n'); color(C_WHITE); }
        }
        h->Close(h);
    }
}
static void disk_load(void) { if (root) load_dir(root, "", 0); }

/* Like os_exec, but the program is read from the disk (for programs too big for the file store). */
int os_exec_file(const char *abs, UINTN size, const char *cmdline, u64 *status) {
    CHAR16 w[PATHMAX + 2]; EFI_FILE *h;
    *status = 1;
    if (!root || !widen(abs, w) || root->Open(root, &h, w, FILE_READ, 0)) return 0;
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
    if (!name[0]) { puts_("usage: edit [-a] <file>\n"); return; }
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
    puts_("Nova 0.5 (arm64) - type 'help' for commands, 'nc' for the file manager.\n\n");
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
static void c_about(const char *a) { (void)a; puts_("Nova: a tiny hobby OS. Kernel in C, boots via UEFI on ARM64.\n"); }
static void c_reboot(const char *a)   { (void)a; ST->RuntimeServices->ResetSystem(RESET_COLD, 0, 0, NULL); }
static void c_shutdown(const char *a) { (void)a; ST->RuntimeServices->ResetSystem(RESET_SHUTDOWN, 0, 0, NULL); }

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
          "Typing the name of a .bat or .c file runs it. autoexec.bat runs at boot.\n");
}

static void c_mods(const char *a) {
    (void)a;
    for (int i = 0; i < n_modules; i++) {
        int cnt = 0;
        for (int j = 0; j < cmd_count(); j++) if (seq(cmd_at(j)->module, modules[i].name)) cnt++;
        puts_("  "); pad_to(modules[i].name, 8); putnum((u64)cnt); puts_(" cmds   "); puts_(modules[i].desc); putc16('\n');
    }
}

void kernel_init(void) {
    static const Command cmds[] = {
        { "help",     "System", "help [command]",      "list commands, or explain one",              c_help },
        { "mods",     "System", "mods",                "list loaded modules",                        c_mods },
        { "about",    "System", "about",               "about Nova",                               c_about },
        { "time",     "System", "time",                "show the current date and time",             c_time },
        { "mem",      "System", "mem",                 "free / total memory",                        c_mem },
        { "color",    "System", "color <bg><fg>",      "set text colours, e.g. color 1f; none resets", cmd_color },
        { "clear",    0, "", "", c_clear },
        { "reboot",   "System", "reboot",              "restart the machine",                        c_reboot },
        { "shutdown", "System", "shutdown",            "power off",                                  c_shutdown },
        { "calc",     "Tools",  "calc a op b",         "integer math: + - * / %",                    cmd_calc },
        { "ed",       "Files",  "ed [-a] <file>",      "simple line editor; a single '.' line saves", cmd_edit },
        { "cat",      "Files",  "cat <file>",          "show a file with line numbers",              cmd_cat },
        { 0 }
    };
    cmd_register_all(cmds);
}

EFI_STATUS EFIAPI efi_main(EFI_HANDLE image, EFI_SYSTEM_TABLE *st) {
    ST = st;
    self_image = image;
    st->BootServices->SetWatchdogTimer(0, 0, 0, NULL);  /* firmware would reboot us after 5 min otherwise */
    st->ConOut->EnableCursor(st->ConOut, 1);
    st->ConOut->ClearScreen(st->ConOut);
    disk_init(image);
    disk_load();
    fs_seed();
    banner();
    if (!root) { color(C_YELLOW); puts_("note: no writable disk found - files are RAM only.\n\n"); color(C_WHITE); }
#ifdef AUTONC     /* make with -DAUTONC: start the commander immediately (for screenshots) */
    nc_main();
#endif
    modules_init();
    if (fs_find("autoexec.bat")) dos_exec("autoexec.bat");
#ifdef AUTOCMD        /* -DAUTOCMD: run tests/autocmd.inc at boot (headless checks) */
#include "autocmd.inc"
#endif

    char line[256];
    for (;;) {
        color(C_GREEN); puts_("nova"); color(C_WHITE); puts_(":/"); puts_(fs_cwd()); puts_("> ");
        hist_on = 1; readline(line, sizeof line); hist_on = 0;
        dos_exec(line);
    }
}
