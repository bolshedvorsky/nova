#ifndef NOVA_FENV_H
#define NOVA_FENV_H
/* <fenv.h>, minimal: Nova programs always round to nearest and floating-point exception flags are not tracked. */
#define FE_INVALID    0x01
#define FE_DIVBYZERO  0x02
#define FE_OVERFLOW   0x04
#define FE_UNDERFLOW  0x08
#define FE_INEXACT    0x10
#define FE_ALL_EXCEPT 0x1F
#define FE_TONEAREST  0
#define FE_UPWARD     0x400000
#define FE_DOWNWARD   0x800000
#define FE_TOWARDZERO 0xC00000
typedef struct { unsigned long long fpcr, fpsr; } fenv_t;
typedef unsigned long long fexcept_t;
static inline int fegetround(void) { return FE_TONEAREST; }
static inline int fesetround(int mode) { return mode == FE_TONEAREST ? 0 : -1; }
static inline int feraiseexcept(int excepts) { (void)excepts; return 0; }
static inline int feclearexcept(int excepts) { (void)excepts; return 0; }
static inline int fetestexcept(int excepts) { (void)excepts; return 0; }
#endif
