/* qsort (introsort: quicksort + insertion sort, heapsort when the recursion gets too deep) and bsearch. */
#include <stdlib.h>
#include <string.h>

typedef int (*cmp_fn)(const void *, const void *);

static void swap(char *a, char *b, size_t size) {
    while (size--) { char t = *a; *a++ = *b; *b++ = t; }
}

static void insertion(char *base, size_t n, size_t size, cmp_fn cmp) {
    for (size_t i = 1; i < n; i++)
        for (size_t j = i; j > 0 && cmp(base + (j - 1) * size, base + j * size) > 0; j--)
            swap(base + (j - 1) * size, base + j * size, size);
}

static void sift(char *base, size_t start, size_t n, size_t size, cmp_fn cmp) {
    for (size_t root = start;;) {
        size_t child = 2 * root + 1;
        if (child >= n) return;
        if (child + 1 < n && cmp(base + child * size, base + (child + 1) * size) < 0) child++;
        if (cmp(base + root * size, base + child * size) >= 0) return;
        swap(base + root * size, base + child * size, size);
        root = child;
    }
}
static void heapsort(char *base, size_t n, size_t size, cmp_fn cmp) {
    for (size_t i = n / 2; i-- > 0;) sift(base, i, n, size, cmp);
    for (size_t end = n; end-- > 1;) { swap(base, base + end * size, size); sift(base, 0, end, size, cmp); }
}

static void intro(char *base, size_t n, size_t size, cmp_fn cmp, int depth) {
    while (n > 12) {
        if (depth-- <= 0) { heapsort(base, n, size, cmp); return; }
        /* median of three to the front, Hoare partition around it */
        char *a = base, *b = base + (n / 2) * size, *c = base + (n - 1) * size;
        char *m = cmp(a, b) < 0 ? (cmp(b, c) < 0 ? b : (cmp(a, c) < 0 ? c : a))
                                : (cmp(a, c) < 0 ? a : (cmp(b, c) < 0 ? c : b));
        swap(base, m, size);
        size_t i = 0, j = n;
        for (;;) {
            do i++; while (i < n && cmp(base + i * size, base) < 0);
            do j--; while (cmp(base + j * size, base) > 0);
            if (i >= j) break;
            swap(base + i * size, base + j * size, size);
        }
        swap(base, base + j * size, size);
        /* recurse into the smaller side, loop on the larger */
        if (j < n - j - 1) { intro(base, j, size, cmp, depth); base += (j + 1) * size; n -= j + 1; }
        else { intro(base + (j + 1) * size, n - j - 1, size, cmp, depth); n = j; }
    }
    insertion(base, n, size, cmp);
}

void qsort(void *base, size_t n, size_t size, cmp_fn cmp) {
    if (n < 2 || !size) return;
    int depth = 0;
    for (size_t k = n; k; k >>= 1) depth += 2;
    intro(base, n, size, cmp, depth);
}

void *bsearch(const void *key, const void *base, size_t n, size_t size, cmp_fn cmp) {
    size_t lo = 0, hi = n;
    while (lo < hi) {
        size_t mid = lo + (hi - lo) / 2;
        const char *p = (const char *)base + mid * size;
        int c = cmp(key, p);
        if (c == 0) return (void *)p;
        if (c < 0) hi = mid; else lo = mid + 1;
    }
    return NULL;
}
