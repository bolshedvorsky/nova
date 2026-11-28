/*
 * setjmp / longjmp for AArch64, written in assembly. The same text assembles for the target
 * (aarch64-unknown-windows-msvc, COFF) and for the host unit test on Apple Silicon (Mach-O, where C symbols get a
 * leading underscore); the host test runs it natively, so the register save/restore logic is really exercised.
 *
 * jmp_buf layout (long long words):  0..9  x19..x28      10 x29 (frame pointer)   11 x30 (return address)
 *                                    12 sp               13..20 d8..d15 (low 64 bits of v8..v15)
 *                                    21 sigsetjmp "mask saved" flag    22 saved signal mask
 *
 * Differences of the Windows ARM64 ABI from AAPCS64 that matter here: x18 is the reserved platform register (the TEB
 * pointer) - it must not be changed, and we neither save nor restore it - and x29 is a mandatory frame pointer, which is
 * saved like any callee-saved register. The callee-saved set is otherwise the same (x19-x28, d8-d15). `long` is 32 bits,
 * so every slot is declared long long and addressed explicitly.
 */
#include <setjmp.h>
#include <signal.h>

#define STR_(x) #x
#define STR(x) STR_(x)
#ifdef __APPLE__
#define SYM(n) "_" STR(n)
#else
#define SYM(n) STR(n)
#endif

__asm__(
    ".text\n"
    ".p2align 2\n"
    ".globl " SYM(setjmp) "\n"
    ".globl " SYM(_setjmp) "\n"
    SYM(setjmp) ":\n"
    SYM(_setjmp) ":\n"
    "    mov x9, sp\n"
    "    stp x19, x20, [x0, #0]\n"
    "    stp x21, x22, [x0, #16]\n"
    "    stp x23, x24, [x0, #32]\n"
    "    stp x25, x26, [x0, #48]\n"
    "    stp x27, x28, [x0, #64]\n"
    "    stp x29, x30, [x0, #80]\n"
    "    str x9, [x0, #96]\n"
    "    stp d8, d9, [x0, #104]\n"
    "    stp d10, d11, [x0, #120]\n"
    "    stp d12, d13, [x0, #136]\n"
    "    stp d14, d15, [x0, #152]\n"
    "    mov x0, #0\n"
    "    ret\n"

    ".p2align 2\n"
    ".globl " SYM(longjmp) "\n"
    ".globl " SYM(_longjmp) "\n"
    SYM(longjmp) ":\n"
    SYM(_longjmp) ":\n"
    "    ldp x19, x20, [x0, #0]\n"
    "    ldp x21, x22, [x0, #16]\n"
    "    ldp x23, x24, [x0, #32]\n"
    "    ldp x25, x26, [x0, #48]\n"
    "    ldp x27, x28, [x0, #64]\n"
    "    ldp x29, x30, [x0, #80]\n"
    "    ldr x9, [x0, #96]\n"
    "    mov sp, x9\n"
    "    ldp d8, d9, [x0, #104]\n"
    "    ldp d10, d11, [x0, #120]\n"
    "    ldp d12, d13, [x0, #136]\n"
    "    ldp d14, d15, [x0, #152]\n"
    "    cmp w1, #0\n"
    "    csinc w0, w1, wzr, ne\n"            /* val, or 1 if val == 0 */
    "    ret\n"                              /* returns to the saved x30 */
);

/* sigsetjmp/siglongjmp: the signal mask rides along in words 21 and 22 (setjmp never touches them) */
void __nova_sigsave(sigjmp_buf env, int savemask) {
    env[21] = savemask != 0;
    if (savemask) { sigset_t m; sigprocmask(SIG_BLOCK, (const sigset_t *)0, &m); env[22] = (long long)m; }
}
void siglongjmp(sigjmp_buf env, int val) {
    if (env[21]) { sigset_t m = (sigset_t)env[22]; sigprocmask(SIG_SETMASK, &m, (sigset_t *)0); }
    longjmp(env, val);
}
