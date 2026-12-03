#ifndef NOVA_SETJMP_H
#define NOVA_SETJMP_H
#ifdef __cplusplus
extern "C" {
#endif
/*
 * setjmp/longjmp in AArch64 assembly (libs/libc/src/setjmp.c): saves x19-x28, x29 (fp), x30 (lr), sp and d8-d15
 * (21 words; word 21 = "signal mask saved" flag, word 22 = the mask, used by sigsetjmp). x18 (the Windows platform
 * register) is neither saved nor touched.
 */
typedef long long jmp_buf[24];
typedef long long sigjmp_buf[24];
int  setjmp(jmp_buf env) __attribute__((returns_twice));
int  _setjmp(jmp_buf env) __attribute__((returns_twice));
void longjmp(jmp_buf env, int val) __attribute__((noreturn));
void _longjmp(jmp_buf env, int val) __attribute__((noreturn));
void __nova_sigsave(sigjmp_buf env, int savemask);
void siglongjmp(sigjmp_buf env, int val) __attribute__((noreturn));
#define sigsetjmp(env, savemask) (__nova_sigsave((env), (savemask)), setjmp(env))
#ifdef __cplusplus
}
#endif
#endif
