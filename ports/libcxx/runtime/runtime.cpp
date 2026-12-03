// Nova's own C++ runtime: allocation and the few hooks the compiler expects. Built without exceptions or RTTI, so a
// failed allocation ends the program with a message.
#include <new>
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>

namespace std { const nothrow_t nothrow{}; }

static void out_of_memory(size_t n) {
    fprintf(stderr, "out of memory (new of %zu bytes)\n", n);
    abort();
}
static void *plain(size_t n) { return malloc(n ? n : 1); }
// Over-aligned objects: allocate extra and keep malloc's pointer just below the one handed out.
static void *aligned(size_t n, size_t a) {
    void *raw = malloc(n + a + sizeof(void *));
    if (!raw) return nullptr;
    uintptr_t p = (reinterpret_cast<uintptr_t>(raw) + sizeof(void *) + a - 1) & ~static_cast<uintptr_t>(a - 1);
    reinterpret_cast<void **>(p)[-1] = raw;
    return reinterpret_cast<void *>(p);
}
static void aligned_free(void *p) { if (p) free(static_cast<void **>(p)[-1]); }
static void *checked(void *p, size_t n) { if (!p) out_of_memory(n); return p; }

void *operator new(size_t n) { return checked(plain(n), n); }
void *operator new[](size_t n) { return checked(plain(n), n); }
void *operator new(size_t n, const std::nothrow_t &) noexcept { return plain(n); }
void *operator new[](size_t n, const std::nothrow_t &) noexcept { return plain(n); }
void *operator new(size_t n, std::align_val_t a) { return checked(aligned(n, static_cast<size_t>(a)), n); }
void *operator new[](size_t n, std::align_val_t a) { return checked(aligned(n, static_cast<size_t>(a)), n); }
void *operator new(size_t n, std::align_val_t a, const std::nothrow_t &) noexcept { return aligned(n, static_cast<size_t>(a)); }
void *operator new[](size_t n, std::align_val_t a, const std::nothrow_t &) noexcept { return aligned(n, static_cast<size_t>(a)); }
void operator delete(void *p) noexcept { free(p); }
void operator delete[](void *p) noexcept { free(p); }
void operator delete(void *p, size_t) noexcept { free(p); }
void operator delete[](void *p, size_t) noexcept { free(p); }
void operator delete(void *p, const std::nothrow_t &) noexcept { free(p); }
void operator delete[](void *p, const std::nothrow_t &) noexcept { free(p); }
void operator delete(void *p, std::align_val_t) noexcept { aligned_free(p); }
void operator delete[](void *p, std::align_val_t) noexcept { aligned_free(p); }
void operator delete(void *p, size_t, std::align_val_t) noexcept { aligned_free(p); }
void operator delete[](void *p, size_t, std::align_val_t) noexcept { aligned_free(p); }
void operator delete(void *p, std::align_val_t, const std::nothrow_t &) noexcept { aligned_free(p); }
void operator delete[](void *p, std::align_val_t, const std::nothrow_t &) noexcept { aligned_free(p); }

// Reached only if a pure virtual function is called (during construction or after destruction of an object).
extern "C" int _purecall() {
    fputs("pure virtual function called\n", stderr);
    abort();
}
