/*
 * malloc family on top of the firmware's pool allocator. Every block is 16-byte aligned and preceded by a
 * 16-byte header {raw pointer, usable size}; free() hands the raw pointer back. Nothing is cached or merged:
 * the firmware does the bookkeeping.
 * Freed blocks are filled with 0xCC. With -DNOVA_REDZONE (`make DEBUG=1`) 16 guard bytes sit on each side of the
 * block and free() reports a write into them. realloc grows by allocate-copy-free and never shrinks in place.
 */
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <nova/uefi.h>

typedef struct { void *raw; size_t size; } Hdr;

#define ZONE 16
#ifdef NOVA_REDZONE
#define FRONT 32                                    /* header, then the front zone */
#define BACK ZONE
void __nova_heap_fault(const void *p, size_t n, const char *what);
#else
#define FRONT 16
#define BACK 0
#endif
#define HDR(q) ((Hdr *)((uintptr_t)(q) - FRONT))

void *malloc(size_t n) {
    if (n > ((size_t)1 << 40)) return NULL;
    void *raw = NULL;
    if (((EFI_STATUS (*)(u32, u64, void **))nova_st->bs->fn[BS_ALLOCATE_POOL])(2 /* EfiLoaderData */, n + FRONT + 16 + BACK, &raw) || !raw) return NULL;
    uintptr_t p = ((uintptr_t)raw + FRONT + 15) & ~(uintptr_t)15;
    Hdr *h = HDR(p);
    h->raw = raw; h->size = n;
#ifdef NOVA_REDZONE
    memset((void *)(p - ZONE), 0xFD, ZONE);
    memset((void *)(p + n), 0xFD, ZONE);
#endif
    return (void *)p;
}
#ifdef NOVA_REDZONE
static int intact(const unsigned char *z) { for (int i = 0; i < ZONE; i++) if (z[i] != 0xFD) return 0; return 1; }
#endif
void free(void *q) {
    if (!q) return;
    Hdr *h = HDR(q);
#ifdef NOVA_REDZONE
    if (!intact((unsigned char *)q - ZONE)) { __nova_heap_fault(q, 0, "underrun"); return; }
    if (!intact((unsigned char *)q + h->size)) { __nova_heap_fault(q, h->size, "overrun"); return; }
#endif
    void *raw = h->raw;
    memset(q, 0xCC, h->size);                       /* a use after free reads 0xCC.., not the old data */
    ((EFI_STATUS (*)(void *))nova_st->bs->fn[BS_FREE_POOL])(raw);
}
void *calloc(size_t n, size_t m) {
    if (m && n > ((size_t)1 << 40) / m) return NULL;
    void *p = malloc(n * m);
    if (p) memset(p, 0, n * m);
    return p;
}
void *realloc(void *q, size_t n) {
    if (!q) return malloc(n);
    if (n == 0) { free(q); return NULL; }
    size_t old = HDR(q)->size;
    if (n <= old) return q;
    void *p = malloc(n);
    if (p) { memcpy(p, q, old); free(q); }
    return p;
}
