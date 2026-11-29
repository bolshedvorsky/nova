/* Cooperative tasks: see task.h. The switch saves/restores the AArch64 callee-saved registers (x19-x30, sp, d8-d15). */
#include "task.h"

static CoCtx sched_ctx;          /* where co_yield() returns to: the scheduler's own context */
static Co   *current;

/* Save the callee-saved state into *from and load it from *to; "returns" into whatever `to` saved (or, for a fresh
 * coroutine, into co_entry through the prepared link register). x18 is the platform register and is never touched. */
__attribute__((naked)) static void co_switch(CoCtx *from, CoCtx *to) {
    __asm__ volatile(
        "stp x19, x20, [x0, #0]\n"   "stp x21, x22, [x0, #16]\n" "stp x23, x24, [x0, #32]\n"
        "stp x25, x26, [x0, #48]\n"  "stp x27, x28, [x0, #64]\n" "stp x29, x30, [x0, #80]\n"
        "mov x9, sp\n"               "str x9, [x0, #96]\n"
        "stp d8, d9, [x0, #104]\n"   "stp d10, d11, [x0, #120]\n" "stp d12, d13, [x0, #136]\n" "stp d14, d15, [x0, #152]\n"
        "ldp x19, x20, [x1, #0]\n"   "ldp x21, x22, [x1, #16]\n" "ldp x23, x24, [x1, #32]\n"
        "ldp x25, x26, [x1, #48]\n"  "ldp x27, x28, [x1, #64]\n" "ldp x29, x30, [x1, #80]\n"
        "ldr x9, [x1, #96]\n"        "mov sp, x9\n"
        "ldp d8, d9, [x1, #104]\n"   "ldp d10, d11, [x1, #120]\n" "ldp d12, d13, [x1, #136]\n" "ldp d14, d15, [x1, #152]\n"
        "ret\n");
}

/* First code a coroutine runs: call its function, then hand the CPU back for good. */
static void co_entry(void) {
    Co *c = current;
    c->fn(c->arg);
    c->done = 1;
    co_switch(&c->ctx, &sched_ctx);
    for (;;) { }                 /* a finished coroutine is never resumed */
}

void co_init(Co *c, void (*fn)(void *), void *arg, void *stack, unsigned long stack_size) {
    unsigned long long top = ((unsigned long long)stack + stack_size) & ~15ull;
    for (unsigned i = 0; i < sizeof c->ctx / 8; i++) ((unsigned long long *)&c->ctx)[i] = 0;
    c->ctx.r[11] = (unsigned long long)(void *)co_entry;      /* x30 (link register): where the first switch "returns" to */
    c->ctx.sp = top;
    c->fn = fn; c->arg = arg; c->stack = stack; c->done = 0;
}

void co_resume(Co *c) {
    Co *prev = current;
    current = c;
    co_switch(&sched_ctx, &c->ctx);
    current = prev;
}

void co_yield(void) {
    Co *c = current;
    if (c) co_switch(&c->ctx, &sched_ctx);
}

Co *co_current(void) { return current; }
