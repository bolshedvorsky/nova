#ifndef TASK_H
#define TASK_H
/*
 * Cooperative tasks (coroutines) for the GUI service: every GUI client program runs on its own stack and gives the CPU
 * back to the service loop when it waits for an event. There is no preemption and no timer: a task runs until it calls
 * co_yield() or its function returns. AArch64 only (the context switch is a few instructions of assembly).
 */
typedef struct { unsigned long long r[12]; unsigned long long sp; double d[8]; } CoCtx;   /* x19-x30, sp, d8-d15 */

typedef struct Co {
    CoCtx ctx;
    void (*fn)(void *);
    void *arg;
    void *stack;                 /* memory handed in by the caller (not owned) */
    int done;
} Co;

/* Prepare a coroutine that will run fn(arg) on `stack` (stack_size bytes) when first resumed. */
void co_init(Co *c, void (*fn)(void *), void *arg, void *stack, unsigned long stack_size);
/* Run `c` until it yields or finishes. Called from the scheduler (the original stack). */
void co_resume(Co *c);
/* Give the CPU back to whoever resumed the running coroutine. Call only from inside a coroutine. */
void co_yield(void);
/* The coroutine that is running now, NULL when the scheduler itself runs. */
Co  *co_current(void);
#endif
