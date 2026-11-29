/* The firmware's file protocol, as much of it as the kernel's disk code (disk.c) uses. Layout must match the UEFI spec. */
#ifndef EFI_FILE_H
#define EFI_FILE_H
#include "os.h"
typedef u64                EFI_STATUS;
#define EFIAPI
typedef struct { u16 Year; u8 Month, Day, Hour, Minute, Second, Pad1;
                 u32 Nanosecond; i16 TimeZone; u8 Daylight, Pad2; } EFI_TIME;

typedef struct EFI_FILE {
    u64 Revision;
    EFI_STATUS (EFIAPI *Open)(struct EFI_FILE *, struct EFI_FILE **, CHAR16 *, u64 mode, u64 attrs);
    EFI_STATUS (EFIAPI *Close)(struct EFI_FILE *);
    EFI_STATUS (EFIAPI *Delete)(struct EFI_FILE *);
    EFI_STATUS (EFIAPI *Read)(struct EFI_FILE *, UINTN *, void *);
    EFI_STATUS (EFIAPI *Write)(struct EFI_FILE *, UINTN *, void *);
    EFI_STATUS (EFIAPI *GetPosition)(struct EFI_FILE *, u64 *);
    EFI_STATUS (EFIAPI *SetPosition)(struct EFI_FILE *, u64);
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

void  disk_set_root(EFI_FILE *root);       /* disk.c: the volume's root directory (NULL = no disk) */
EFI_FILE *disk_root(void);
int   disk_widen(const char *n, CHAR16 *w); /* "a/b" -> L"a\b" */
void  disk_load(void);                      /* first load of the whole volume into the RAM store */
#endif
