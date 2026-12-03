/*
 * nova/uefi.h - raw UEFI definitions for Nova native programs (ARM64, LLP64: `long` is 32 bits).
 *
 * Only what Nova's own programs need: the system table, console in/out, boot-services slot numbers,
 * the simple file system protocol, graphics output and the loaded-image protocol. Boot services are called
 * through numbered slots (the UEFI spec's table order) with a cast to the right function type, e.g.
 *
 *     ((EFI_STATUS (*)(u64))nova_st->bs->fn[BS_STALL])(1000);      // stall 1 ms
 *
 * The C library keeps the system table and the image handle in nova_st / nova_image.
 */
#ifndef NOVA_UEFI_H
#define NOVA_UEFI_H
#ifdef __cplusplus
extern "C" {
#endif
typedef unsigned long long u64;
typedef unsigned int       u32;
typedef unsigned short     u16;
typedef unsigned char      u8;
typedef u64                EFI_STATUS;
typedef void              *EFI_HANDLE;

typedef struct { u32 a; u16 b, c; u8 d[8]; } EFI_GUID;

/* ---- console ---- */
typedef struct EFI_TEXT_OUT {
    EFI_STATUS (*Reset)(struct EFI_TEXT_OUT *, u8);
    EFI_STATUS (*OutputString)(struct EFI_TEXT_OUT *, u16 *);
    void *TestString;
    EFI_STATUS (*QueryMode)(struct EFI_TEXT_OUT *, u64 mode, u64 *cols, u64 *rows);
    void *SetMode;
    EFI_STATUS (*SetAttribute)(struct EFI_TEXT_OUT *, u64);
    EFI_STATUS (*ClearScreen)(struct EFI_TEXT_OUT *);
    EFI_STATUS (*SetCursorPosition)(struct EFI_TEXT_OUT *, u64 col, u64 row);
    EFI_STATUS (*EnableCursor)(struct EFI_TEXT_OUT *, u8);
    void *Mode;
} EFI_TEXT_OUT;

typedef struct { u16 ScanCode; u16 Unicode; } EFI_INPUT_KEY;
typedef struct EFI_TEXT_IN {
    EFI_STATUS (*Reset)(struct EFI_TEXT_IN *, u8);
    EFI_STATUS (*ReadKeyStroke)(struct EFI_TEXT_IN *, EFI_INPUT_KEY *);
    void *WaitForEvent;                                   /* EFI_EVENT, for BS_WAIT_FOR_EVENT */
} EFI_TEXT_IN;

/* ---- boot services: numbered slots (see the UEFI spec's table order) ---- */
typedef struct { char hdr[24]; void *fn[64]; } EFI_BOOT_SERVICES;
#define BS_ALLOCATE_POOL   5    /* (type, size, void **) ; type 2 = EfiLoaderData */
#define BS_FREE_POOL       6
#define BS_WAIT_FOR_EVENT  9    /* (count, events *, index *) */
#define BS_CHECK_EVENT     12   /* (event): 0 = signalled (e.g. a key is waiting), NOT_READY otherwise; does not consume it */
#define BS_HANDLE_PROTOCOL 16   /* (handle, guid *, void **) */
#define BS_EXIT            24   /* (image, status, datasize, data) */
#define BS_STALL           28   /* (microseconds) */
#define BS_WATCHDOG        29   /* (timeout, code, datasize, data) */
#define BS_LOCATE_PROTOCOL 37   /* (guid, registration, void **) */

/* ---- runtime services (only GetTime is declared) ---- */
typedef struct { u16 Year; u8 Month, Day, Hour, Minute, Second, Pad1; u32 Nanosecond; short TimeZone; u8 Daylight, Pad2; } EFI_TIME;
typedef struct { char hdr[24]; EFI_STATUS (*GetTime)(EFI_TIME *, void *caps); void *rest[15]; } EFI_RUNTIME_SERVICES;

typedef struct {
    char hdr[24];
    u16 *vendor; u32 rev; EFI_HANDLE cin_h; EFI_TEXT_IN *cin; EFI_HANDLE cout_h; EFI_TEXT_OUT *cout;
    EFI_HANDLE err_h; EFI_TEXT_OUT *err; EFI_RUNTIME_SERVICES *runtime; EFI_BOOT_SERVICES *bs;
} EFI_SYSTEM_TABLE;

/* ---- loaded image: Opt/OptSize are the UCS-2 command line ---- */
typedef struct { u32 Revision; void *Parent; void *SystemTable; EFI_HANDLE Device; void *FilePath; void *Reserved; u32 OptSize; void *Opt; } EFI_LOADED_IMAGE;

/* ---- file protocol ---- */
#define EFI_FILE_MODE_READ   1ULL
#define EFI_FILE_MODE_WRITE  2ULL
#define EFI_FILE_MODE_CREATE 0x8000000000000000ULL
#define EFI_FILE_DIRECTORY   0x10ULL                     /* attribute for Open(..., CREATE, attrs) */
typedef struct EFI_FILE {
    u64 Revision;
    EFI_STATUS (*Open)(struct EFI_FILE *, struct EFI_FILE **, u16 *, u64 mode, u64 attrs);
    EFI_STATUS (*Close)(struct EFI_FILE *);
    EFI_STATUS (*Delete)(struct EFI_FILE *);
    EFI_STATUS (*Read)(struct EFI_FILE *, u64 *, void *);
    EFI_STATUS (*Write)(struct EFI_FILE *, u64 *, void *);
    EFI_STATUS (*GetPosition)(struct EFI_FILE *, u64 *);
    EFI_STATUS (*SetPosition)(struct EFI_FILE *, u64);   /* ~0 = end of file */
    EFI_STATUS (*GetInfo)(struct EFI_FILE *, const EFI_GUID *, u64 *size, void *buf);
    EFI_STATUS (*SetInfo)(struct EFI_FILE *, const EFI_GUID *, u64 size, void *buf);
    EFI_STATUS (*Flush)(struct EFI_FILE *);
} EFI_FILE;
typedef struct EFI_SFS { u64 Revision; EFI_STATUS (*OpenVolume)(struct EFI_SFS *, EFI_FILE **); } EFI_SFS;
/* EFI_FILE_INFO as returned by GetInfo(&NOVA_FILE_INFO_GUID) */
typedef struct { u64 Size, FileSize, PhysicalSize; EFI_TIME Create, Access, Modify; u64 Attribute; u16 FileName[1]; } EFI_FILE_INFO;

/* ---- graphics output ---- */
typedef struct { u32 Version, HRes, VRes, PixelFormat; u32 Mask[4]; u32 PixelsPerScanLine; } GOP_INFO;
typedef struct { u32 MaxMode, Mode; GOP_INFO *Info; u64 InfoSize; u64 FrameBufferBase; u64 FrameBufferSize; } GOP_MODE;
typedef struct EFI_GOP {
    void *QueryMode, *SetMode;
    EFI_STATUS (*Blt)(struct EFI_GOP *, void *buf, u32 op, u64 sx, u64 sy, u64 dx, u64 dy, u64 w, u64 h, u64 delta);
    GOP_MODE *Mode;
} EFI_GOP;
#define BLT_BUFFER_TO_VIDEO 2

/* ---- protocol GUIDs ---- */
static const EFI_GUID NOVA_GOP_GUID          = { 0x9042a9de, 0x23dc, 0x4a38, { 0x96, 0xfb, 0x7a, 0xde, 0xd0, 0x80, 0x51, 0x6a } };
static const EFI_GUID NOVA_LOADED_IMAGE_GUID = { 0x5B1B31A1, 0x9562, 0x11d2, { 0x8E, 0x3F, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B } };
static const EFI_GUID NOVA_SFS_GUID          = { 0x964E5B22, 0x6459, 0x11D2, { 0x8E, 0x39, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B } };
static const EFI_GUID NOVA_FILE_INFO_GUID    = { 0x09576e92, 0x6d3f, 0x11d2, { 0x8E, 0x39, 0x00, 0xA0, 0xC9, 0x69, 0x72, 0x3B } };

/* ---- provided by the C library's crt0 ---- */
extern EFI_SYSTEM_TABLE *nova_st;       /* the firmware's system table */
extern EFI_HANDLE        nova_image;    /* this program's image handle */
unsigned long long nova_ticks_ms(void); /* milliseconds on the ARM generic timer (monotonic, since power-on) */
#ifdef __cplusplus
}
#endif
#endif
