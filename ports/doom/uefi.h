/* Minimal UEFI definitions for the Doom port (a standalone program: it does not share headers with the kernel). */
#ifndef DOOM_UEFI_H
#define DOOM_UEFI_H
typedef unsigned long long u64;
typedef unsigned int       u32;
typedef unsigned short     u16;
typedef unsigned char      u8;
typedef u64                EFI_STATUS;
typedef void              *EFI_HANDLE;

typedef struct { u32 a; u16 b, c; u8 d[8]; } EFI_GUID;

typedef struct EFI_TEXT_OUT {
    void *Reset;
    EFI_STATUS (*OutputString)(struct EFI_TEXT_OUT *, u16 *);
    void *TestString, *QueryMode, *SetMode;
    EFI_STATUS (*SetAttribute)(struct EFI_TEXT_OUT *, u64);
    EFI_STATUS (*ClearScreen)(struct EFI_TEXT_OUT *);
    void *SetCursorPosition;
    EFI_STATUS (*EnableCursor)(struct EFI_TEXT_OUT *, u8);
} EFI_TEXT_OUT;

typedef struct { u16 ScanCode; u16 Unicode; } EFI_INPUT_KEY;
typedef struct EFI_TEXT_IN { void *Reset; EFI_STATUS (*ReadKeyStroke)(struct EFI_TEXT_IN *, EFI_INPUT_KEY *); void *WaitForEvent; } EFI_TEXT_IN;

/* Boot services are called through numbered slots (see the UEFI spec's table order). */
typedef struct { char hdr[24]; void *fn[64]; } EFI_BOOT_SERVICES;
#define BS_ALLOCATE_POOL   5    /* (type, size, void **) */
#define BS_FREE_POOL       6
#define BS_HANDLE_PROTOCOL 16
#define BS_EXIT            24   /* (image, status, datasize, data) */
#define BS_STALL           28   /* (microseconds) */
#define BS_WATCHDOG        29
#define BS_LOCATE_PROTOCOL 37   /* (guid, registration, void **) */

typedef struct {
    char hdr[24];
    u16 *vendor; u32 rev; EFI_HANDLE cin_h; EFI_TEXT_IN *cin; EFI_HANDLE cout_h; EFI_TEXT_OUT *cout;
    EFI_HANDLE err_h; EFI_TEXT_OUT *err; void *runtime; EFI_BOOT_SERVICES *bs;
} EFI_SYSTEM_TABLE;

typedef struct { u32 Revision; void *Parent; void *SystemTable; EFI_HANDLE Device; void *FilePath; void *Reserved; u32 OptSize; void *Opt; } EFI_LOADED_IMAGE;

/* file protocol */
typedef struct EFI_FILE {
    u64 Revision;
    EFI_STATUS (*Open)(struct EFI_FILE *, struct EFI_FILE **, u16 *, u64, u64);
    EFI_STATUS (*Close)(struct EFI_FILE *);
    EFI_STATUS (*Delete)(struct EFI_FILE *);
    EFI_STATUS (*Read)(struct EFI_FILE *, u64 *, void *);
    EFI_STATUS (*Write)(struct EFI_FILE *, u64 *, void *);
    EFI_STATUS (*GetPosition)(struct EFI_FILE *, u64 *);
    EFI_STATUS (*SetPosition)(struct EFI_FILE *, u64);
} EFI_FILE;
typedef struct EFI_SFS { u64 Revision; EFI_STATUS (*OpenVolume)(struct EFI_SFS *, EFI_FILE **); } EFI_SFS;

/* graphics output */
typedef struct { u32 Version, HRes, VRes, PixelFormat; u32 Mask[4]; u32 PixelsPerScanLine; } GOP_INFO;
typedef struct { u32 MaxMode, Mode; GOP_INFO *Info; u64 InfoSize; u64 FrameBufferBase; u64 FrameBufferSize; } GOP_MODE;
typedef struct EFI_GOP {
    void *QueryMode, *SetMode;
    EFI_STATUS (*Blt)(struct EFI_GOP *, void *buf, u32 op, u64 sx, u64 sy, u64 dx, u64 dy, u64 w, u64 h, u64 delta);
    GOP_MODE *Mode;
} EFI_GOP;
#define BLT_BUFFER_TO_VIDEO 2
#endif
