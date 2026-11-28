/*
 * malloc family on top of the firmware's pool allocator. Every block is 16-byte aligned and preceded by a
 * 16-byte header {raw pointer, usable size}; free() hands the raw pointer back. Nothing is cached or merged:
 * the firmware does the bookkeeping. realloc grows by allocate-copy-free and never shrinks in place.
 */
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <nova/uefi.h>

typedef struct { void *raw; size_t size; } Hdr;

void *malloc(size_t n) {
    if (n > ((size_t)1 << 40)) return NULL;
    void *raw = NULL;
    if (((EFI_STATUS (*)(u32, u64, void **))nova_st->bs->fn[BS_ALLOCATE_POOL])(2 /* EfiLoaderData */, n + 32, &raw) || !raw) return NULL;
    uintptr_t p = ((uintptr_t)raw + 16 + 15) & ~(uintptr_t)15;
    Hdr *h = (Hdr *)(p - sizeof(Hdr));
    h->raw = raw; h->size = n;
    return (void *)p;
}
void free(void *q) {
    if (!q) return;
    Hdr *h = (Hdr *)((uintptr_t)q - sizeof(Hdr));
    ((EFI_STATUS (*)(void *))nova_st->bs->fn[BS_FREE_POOL])(h->raw);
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
    size_t old = ((Hdr *)((uintptr_t)q - sizeof(Hdr)))->size;
    if (n <= old) return q;
    void *p = malloc(n);
    if (p) { memcpy(p, q, old); free(q); }
    return p;
}
