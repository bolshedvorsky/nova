#ifndef MINI_ASSERT_H
#define MINI_ASSERT_H
void abort(void) __attribute__((noreturn));
#define assert(x) ((x) ? (void)0 : abort())
#endif
