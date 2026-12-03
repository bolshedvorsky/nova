/* What a debug build (-DNOVA_REDZONE) does when free() finds a damaged red zone: say so and stop the program. */
#include <stdio.h>
#include <stdlib.h>

void __nova_heap_fault(const void *p, size_t n, const char *what) {
    fprintf(stderr, "heap %s on a block of %llu bytes at %p\n", what, (unsigned long long)n, p);
    abort();
}
