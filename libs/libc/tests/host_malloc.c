/* malloc.c on the host with a fake firmware pool: freed blocks must reach FreePool filled with 0xCC. */
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <nova/uefi.h>

void *nova_malloc(size_t n); void nova_free(void *p); void *nova_realloc(void *p, size_t n);

static void *raw_block; static unsigned char *user; static size_t user_len; static int poisoned, freed;
static EFI_STATUS fake_alloc(u32 type, u64 n, void **out) { (void)type; *out = raw_block = malloc((size_t)n); return *out ? 0 : 1; }
static EFI_STATUS fake_free(void *p) {
    freed++;
    if (user) { size_t i = 0; while (i < user_len && user[i] == 0xCC) i++; poisoned += i == user_len; user = NULL; }
    free(p); return 0;
}

#ifdef NOVA_REDZONE
static const char *fault;
void __nova_heap_fault(const void *p, size_t n, const char *what) { (void)p; (void)n; fault = what; }
#endif

EFI_SYSTEM_TABLE *nova_st;
static EFI_BOOT_SERVICES bs;
static EFI_SYSTEM_TABLE st;

int main(void) {
    bs.fn[BS_ALLOCATE_POOL] = (void *)fake_alloc; bs.fn[BS_FREE_POOL] = (void *)fake_free; st.bs = &bs; nova_st = &st;
    unsigned char *a = nova_malloc(100); memset(a, 'x', 100);
    user = a; user_len = 100; nova_free(a);
    unsigned char *b = nova_malloc(8); memcpy(b, "secrets", 8);
    user = b; user_len = 8;
    unsigned char *c = nova_realloc(b, 64);             /* growing frees the old block */
    int kept = memcmp(c, "secrets", 8) == 0;
    user = NULL; nova_free(c); nova_free(NULL);
    if (poisoned != 2 || freed != 3 || !kept) { printf("libc malloc: FAILED (poisoned %d, freed %d, kept %d)\n", poisoned, freed, kept); return 1; }
#ifdef NOVA_REDZONE
    unsigned char *d = nova_malloc(10);
    d[10] = 0; nova_free(d);
    int over = fault && strcmp(fault, "overrun") == 0;
    fault = NULL; d = nova_malloc(10);
    d[-1] = 0; nova_free(d);
    int under = fault && strcmp(fault, "underrun") == 0;
    if (!over || !under || freed != 3) { printf("libc red zones: FAILED (over %d, under %d, freed %d)\n", over, under, freed); return 1; }
    printf("libc malloc: red zones catch overruns and underruns: OK\n");
#endif
    printf("libc malloc: freed blocks are poisoned: OK\n");
    return 0;
}
