/*
 * gopmodes - list the firmware's graphics modes and optionally switch.
 *   gopmodes            list modes (current one marked)
 *   gopmodes <n>        switch to mode number n (the text console follows; run `cls` afterwards)
 */
#include <stdio.h>
#include <stdlib.h>
#include <nova/uefi.h>

typedef EFI_STATUS (*QueryFn)(EFI_GOP *, u32, u64 *, GOP_INFO **);
typedef EFI_STATUS (*SetFn)(EFI_GOP *, u32);
typedef EFI_STATUS (*LocFn)(const EFI_GUID *, void *, void **);

int main(int argc, char **argv) {
    EFI_GOP *gop = NULL;
    if (((LocFn)nova_st->bs->fn[37])(&NOVA_GOP_GUID, NULL, (void **)&gop) || !gop) { printf("no graphics output\n"); return 1; }
    u32 cur = gop->Mode->Mode, max = gop->Mode->MaxMode;
    if (argc > 1) {
        u32 n = (u32)atoi(argv[1]);
        if (n >= max) { printf("mode %u does not exist (0..%u)\n", n, max - 1); return 1; }
        EFI_STATUS s = ((SetFn)gop->SetMode)(gop, n);
        printf("SetMode(%u) -> status 0x%llx; now %ux%u\n", n, (unsigned long long)s, gop->Mode->Info->HRes, gop->Mode->Info->VRes);
        return s ? 1 : 0;
    }
    printf("%u graphics modes, current %u (%ux%u, framebuffer %llu KB)\n", max, cur, gop->Mode->Info->HRes, gop->Mode->Info->VRes,
           (unsigned long long)(gop->Mode->FrameBufferSize / 1024));
    for (u32 i = 0; i < max; i++) {
        u64 sz; GOP_INFO *inf = NULL;
        if (((QueryFn)gop->QueryMode)(gop, i, &sz, &inf) == 0 && inf)
            printf("  %2u: %4u x %-4u  format %u%s\n", i, inf->HRes, inf->VRes, inf->PixelFormat, i == cur ? "   <-- current" : "");
    }
    return 0;
}
