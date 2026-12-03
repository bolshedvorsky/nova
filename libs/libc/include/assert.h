#ifndef NOVA_ASSERT_H
#define NOVA_ASSERT_H
#ifdef __cplusplus
extern "C" {
#endif
void __nova_assert_fail(const char *expr, const char *file, int line) __attribute__((noreturn));
#ifdef __cplusplus
}
#endif
#endif
#undef assert
#ifdef NDEBUG
#define assert(x) ((void)0)
#else
#define assert(x) ((x) ? (void)0 : __nova_assert_fail(#x, __FILE__, __LINE__))
#endif
