/*
 * hello.efi - a tiny *native* ARM64 UEFI program for MiniOS's `exec`.
 * Freestanding, no libraries: it prints a greeting and the arguments it was started with,
 * then returns an exit status.
 */
typedef unsigned long long u64;
typedef unsigned int       u32;
typedef unsigned short     u16;
typedef void              *HANDLE;

typedef struct Out { void *Reset; u64 (*OutputString)(struct Out *, u16 *); } Out;

typedef struct {
    char hdr[24];
    u16 *vendor; u32 rev; HANDLE cin_h; void *cin; HANDLE cout_h; Out *cout; HANDLE err_h; void *err; void *runtime;
    struct BS *bs;
} SystemTable;

typedef struct BS {
    char hdr[24];
    void *s[16];                                                     /* RaiseTPL .. UninstallProtocolInterface */
    u64 (*HandleProtocol)(HANDLE, const void *, void **);
} BS;

typedef struct { u32 Revision; void *Parent; void *SystemTable; HANDLE Device; void *FilePath; void *Reserved; u32 OptSize; void *Opt; } LoadedImage;

static const struct { u32 a; u16 b, c; unsigned char d[8]; } LOADED_IMAGE_GUID =
    { 0x5B1B31A1, 0x9562, 0x11d2, { 0x8E, 0x3F, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B } };

static Out *con;
static void say(const char *s) { u16 b[2]; for (; *s; s++) { if (*s == '\n') { b[0] = '\r'; b[1] = 0; con->OutputString(con, b); } b[0] = (u16)*s; b[1] = 0; con->OutputString(con, b); } }

u64 efi_main(HANDLE image, SystemTable *st) {
    con = st->cout;
    say("Hello from a native ARM64 EFI program!\n");
    LoadedImage *li;
    if (st->bs->HandleProtocol(image, &LOADED_IMAGE_GUID, (void **)&li) == 0 && li->Opt) {
        say("arguments: ");
        for (u16 *w = (u16 *)li->Opt; *w; w++) { u16 b[2] = { *w, 0 }; con->OutputString(con, b); }
        say("\n");
    }
    return 42;
}
