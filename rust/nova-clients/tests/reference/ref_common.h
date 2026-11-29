/* Reference harness for the Rust clients: renders the C clients' (apps/*) surfaces for fixed states and prints
 * "name hash" lines (FNV-1a 64 over the 0x00RRGGBB pixel values, the same function as nova_gui::surface::hash_pixels).
 * Run with `rust/nova-clients/tests/reference/gen.sh`; the output is committed as c_hashes.txt and compared by the Rust tests. */
#include <stdio.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

static void emit(const char *name, const unsigned *px, int w, int h) {
    uint64_t hsh = 0xcbf29ce484222325ull;
    for (int i = 0; i < w * h; i++) { hsh ^= px[i]; hsh *= 0x100000001b3ull; }
    printf("%s %016llx\n", name, (unsigned long long)hsh);
}
