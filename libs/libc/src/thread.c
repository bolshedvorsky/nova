/*
 * Cooperative threads (POSIX Tier 2), the waiting calls built on them, and alarm().
 *
 * One processor, no preemption: a thread runs until it waits or yields. Each thread has its own stack from malloc, its own
 * errno and its own thread-specific values. The thread that called main is thread 1. SIGALRM is delivered at the same
 * points where threads switch (and while sleeping): a handler never interrupts computing code.
 *
 * The context switch assembles for the target and for the host test on Apple Silicon (see setjmp.c).
 */
#include <errno.h>
#include <pthread.h>
#include <signal.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include "thread.h"

#define STACK_DEFAULT (256 * 1024)
#define STACK_MIN (16 * 1024)
#define CANARY 0x4e4f56415448524bULL

#ifdef __APPLE__
#define SYM(n) "_" n
#else
#define SYM(n) n
#endif

/* x19-x30, sp, d8-d15 */
typedef struct { unsigned long long r[12], sp, d[8]; } Ctx;
void __nova_ctx_switch(Ctx *from, const Ctx *to);
void __nova_thread_start(void);
__asm__(
    ".text\n"
    ".p2align 2\n"
    ".globl " SYM("__nova_ctx_switch") "\n"
    SYM("__nova_ctx_switch") ":\n"
    "    stp x19, x20, [x0, #0]\n"  "    stp x21, x22, [x0, #16]\n" "    stp x23, x24, [x0, #32]\n"
    "    stp x25, x26, [x0, #48]\n" "    stp x27, x28, [x0, #64]\n" "    stp x29, x30, [x0, #80]\n"
    "    mov x9, sp\n"              "    str x9, [x0, #96]\n"
    "    stp d8, d9, [x0, #104]\n"  "    stp d10, d11, [x0, #120]\n" "    stp d12, d13, [x0, #136]\n" "    stp d14, d15, [x0, #152]\n"
    "    ldp x19, x20, [x1, #0]\n"  "    ldp x21, x22, [x1, #16]\n" "    ldp x23, x24, [x1, #32]\n"
    "    ldp x25, x26, [x1, #48]\n" "    ldp x27, x28, [x1, #64]\n" "    ldp x29, x30, [x1, #80]\n"
    "    ldr x9, [x1, #96]\n"       "    mov sp, x9\n"
    "    ldp d8, d9, [x1, #104]\n"  "    ldp d10, d11, [x1, #120]\n" "    ldp d12, d13, [x1, #136]\n" "    ldp d14, d15, [x1, #152]\n"
    "    ret\n"
    ".p2align 2\n"
    ".globl " SYM("__nova_thread_start") "\n"
    SYM("__nova_thread_start") ":\n"
    "    mov x29, #0\n"
    "    bl " SYM("__nova_thread_main") "\n"
    "    brk #1\n"
);

enum { FREE, READY, WAITING, DONE };
typedef struct {
    Ctx ctx;
    int state, detached, error;
    const void *on;                     /* what a waiting thread waits for (NULL: only the clock) */
    unsigned long long until;           /* when a waiting thread wakes anyway (0: never) */
    void *(*start)(void *);
    void *arg, *result;
    unsigned long long *stack;
    void *values[PTHREAD_KEYS_MAX];
} Thread;

static Thread threads[PTHREAD_THREADS_MAX];
static int current;                     /* index; thread 0 is the one main runs on */
static void (*destructors[PTHREAD_KEYS_MAX])(void *);
static char key_used[PTHREAD_KEYS_MAX];
static unsigned long long alarm_at;     /* 0: no alarm */

static void init(void) { if (threads[0].state == FREE) threads[0].state = READY; }
static unsigned long long now(void) { return nova_ticks_ms(); }

int __nova_threads_alive(void) {
    int n = 0;
    init();
    for (int i = 0; i < PTHREAD_THREADS_MAX; i++) n += threads[i].state == READY || threads[i].state == WAITING;
    return n;
}

/* deliver SIGALRM when its time has come; 1 if it did */
static int check_alarm(void) {
    if (!alarm_at || now() < alarm_at) return 0;
    alarm_at = 0;
    raise(SIGALRM);
    return 1;
}

static void reap(void) {
    for (int i = 1; i < PTHREAD_THREADS_MAX; i++) {
        Thread *t = &threads[i];
        if (t->state == DONE && i != current && t->detached) { free(t->stack); memset(t, 0, sizeof *t); }
    }
}

/* Run the next thread that can; returns when the caller (READY again, or woken) gets the processor back. */
static void schedule(void) {
    for (;;) {
        unsigned long long t = now();
        int next = -1, sleeper = 0;
        for (int k = 1; k <= PTHREAD_THREADS_MAX; k++) {
            int i = (current + k) % PTHREAD_THREADS_MAX;
            Thread *x = &threads[i];
            if (x->state == WAITING) {
                if (x->until && t >= x->until) { x->state = READY; x->on = NULL; }
                else if (x->until) sleeper = 1;
            }
            if (x->state == READY) { next = i; break; }
        }
        if (next >= 0) {
            if (next != current) {
                Thread *from = &threads[current], *to = &threads[next];
                if (from->stack && from->state != DONE && from->stack[0] != CANARY) abort();    /* stack overflow */
                from->error = errno;
                current = next;
                __nova_ctx_switch(&from->ctx, &to->ctx);
                errno = threads[current].error;
                reap();
            }
            return;
        }
        if (!sleeper && !alarm_at) abort();            /* every thread waits for another: a deadlock */
        if (check_alarm()) continue;
        __nova_stall_us(1000);
    }
}

/* wait until woken through `on`, or until the time `until` (0: no limit) */
static void wait_for(const void *on, unsigned long long until) {
    Thread *t = &threads[current];
    t->state = WAITING; t->on = on; t->until = until;
    schedule();
}

static void wake(const void *on, int all) {
    for (int k = 1; k <= PTHREAD_THREADS_MAX; k++) {
        Thread *x = &threads[(current + k) % PTHREAD_THREADS_MAX];
        if (x->state == WAITING && x->on == on) { x->state = READY; x->on = NULL; if (!all) return; }
    }
}

int sched_yield(void) { init(); check_alarm(); schedule(); return 0; }

/* Sleep while the others run. -1 with EINTR if SIGALRM arrived meanwhile. */
int __nova_sleep_us(unsigned long long us) {
    init();
    if (!us) { sched_yield(); return 0; }
    unsigned long long end = now() + (us + 999) / 1000;
    for (;;) {
        if (check_alarm()) { errno = EINTR; return -1; }
        unsigned long long t = now();
        if (t >= end) return 0;
        if (__nova_threads_alive() == 1) {             /* alone: wait here, in small steps while an alarm is set */
            unsigned long long left = (end - t) * 1000;
            __nova_stall_us(alarm_at && left > 10000 ? 10000 : left < us ? left : us);
            if (!alarm_at) return 0;
        } else {
            unsigned long long wake_at = alarm_at && alarm_at < end ? alarm_at : end;
            wait_for(NULL, wake_at);
        }
    }
}

unsigned alarm(unsigned seconds) {
    unsigned long long t = now();
    unsigned left = alarm_at > t ? (unsigned)((alarm_at - t + 999) / 1000) : 0;
    alarm_at = seconds ? t + (unsigned long long)seconds * 1000 : 0;
    return left;
}
/* wait for the alarm, the only thing that can interrupt; -1 EINTR (at once when none is set) */
int __nova_wait_signal(void) {
    init();
    while (alarm_at) { if (check_alarm()) break; if (__nova_threads_alive() == 1) __nova_stall_us(10000); else wait_for(NULL, alarm_at); }
    errno = EINTR;
    return -1;
}

/* ---- threads */
static void finish(void *result) __attribute__((noreturn));
static void finish(void *result) {
    Thread *t = &threads[current];
    for (int round = 0; round < 4; round++)
        for (int k = 0; k < PTHREAD_KEYS_MAX; k++) {
            void *v = t->values[k];
            if (v && destructors[k]) { t->values[k] = NULL; destructors[k](v); }
        }
    t->result = result;
    if (current == 0) {                                /* main left by pthread_exit: the program ends with the last thread */
        t->state = READY;
        while (__nova_threads_alive() > 1) { wait_for(threads, 0); }
        exit(0);
    }
    t->state = DONE;
    wake(t, 1);
    if (__nova_threads_alive() == 1) wake(threads, 1);
    schedule();
    abort();
}

void __nova_thread_main(void) {
    reap();
    errno = 0;
    finish(threads[current].start(threads[current].arg));
}

void pthread_exit(void *result) { init(); finish(result); }
pthread_t pthread_self(void) { return current + 1; }
int pthread_equal(pthread_t a, pthread_t b) { return a == b; }

int pthread_create(pthread_t *out, const pthread_attr_t *attr, void *(*start)(void *), void *arg) {
    init();
    reap();
    int i = 1;
    while (i < PTHREAD_THREADS_MAX && threads[i].state != FREE) i++;
    if (i == PTHREAD_THREADS_MAX) return EAGAIN;
    size_t size = attr && attr->stacksize ? attr->stacksize : STACK_DEFAULT;
    if (size < STACK_MIN) size = STACK_MIN;
    unsigned long long *stack = malloc(size);
    if (!stack) return EAGAIN;
    Thread *t = &threads[i];
    memset(t, 0, sizeof *t);
    stack[0] = CANARY;
    t->stack = stack; t->start = start; t->arg = arg;
    t->detached = attr ? attr->detached : 0;
    t->ctx.sp = ((unsigned long long)stack + size) & ~15ULL;
    t->ctx.r[11] = (unsigned long long)__nova_thread_start;             /* x30 */
    t->state = READY;
    if (out) *out = i + 1;
    return 0;
}

static Thread *find(pthread_t id) {
    if (id < 1 || id > PTHREAD_THREADS_MAX || threads[id - 1].state == FREE) return NULL;
    return &threads[id - 1];
}

int pthread_join(pthread_t id, void **result) {
    init();
    Thread *t = find(id);
    if (!t || id == 1) return ESRCH;
    if (id == pthread_self()) return EDEADLK;
    if (t->detached) return EINVAL;
    while (t->state != DONE) wait_for(t, 0);
    if (result) *result = t->result;
    free(t->stack);
    memset(t, 0, sizeof *t);
    return 0;
}

int pthread_detach(pthread_t id) {
    init();
    Thread *t = find(id);
    if (!t) return ESRCH;
    if (t->detached) return EINVAL;
    t->detached = 1;
    reap();
    return 0;
}

int pthread_once(pthread_once_t *once, void (*fn)(void)) {
    init();
    while (*once == 1) sched_yield();                  /* someone else is in it */
    if (*once == 2) return 0;
    *once = 1;
    fn();
    *once = 2;
    return 0;
}

int pthread_attr_init(pthread_attr_t *a) { a->stacksize = STACK_DEFAULT; a->detached = 0; return 0; }
int pthread_attr_destroy(pthread_attr_t *a) { (void)a; return 0; }
int pthread_attr_setstacksize(pthread_attr_t *a, size_t n) { if (n < STACK_MIN) return EINVAL; a->stacksize = n; return 0; }
int pthread_attr_getstacksize(const pthread_attr_t *a, size_t *n) { *n = a->stacksize; return 0; }
int pthread_attr_setdetachstate(pthread_attr_t *a, int s) { if (s != 0 && s != 1) return EINVAL; a->detached = s; return 0; }

/* ---- mutexes */
int pthread_mutexattr_init(pthread_mutexattr_t *a) { a->type = PTHREAD_MUTEX_NORMAL; return 0; }
int pthread_mutexattr_destroy(pthread_mutexattr_t *a) { (void)a; return 0; }
int pthread_mutexattr_settype(pthread_mutexattr_t *a, int type) { if (type < 0 || type > 2) return EINVAL; a->type = type; return 0; }
int pthread_mutex_init(pthread_mutex_t *m, const pthread_mutexattr_t *a) { m->owner = 0; m->count = 0; m->type = a ? a->type : 0; return 0; }
int pthread_mutex_destroy(pthread_mutex_t *m) { return m->owner ? EBUSY : 0; }

int pthread_mutex_trylock(pthread_mutex_t *m) {
    init();
    pthread_t me = pthread_self();
    if (m->owner == me && m->type == PTHREAD_MUTEX_RECURSIVE) { m->count++; return 0; }
    if (m->owner) return EBUSY;
    m->owner = me; m->count = 1;
    return 0;
}
int pthread_mutex_lock(pthread_mutex_t *m) {
    init();
    if (m->owner == pthread_self() && m->type != PTHREAD_MUTEX_RECURSIVE) return EDEADLK;   /* it would never end */
    while (pthread_mutex_trylock(m) == EBUSY) wait_for(m, 0);
    return 0;
}
int pthread_mutex_unlock(pthread_mutex_t *m) {
    if (m->owner != pthread_self()) return EPERM;
    if (--m->count == 0) { m->owner = 0; wake(m, 1); }
    return 0;
}

/* ---- condition variables */
int pthread_cond_init(pthread_cond_t *c, const pthread_condattr_t *a) { (void)a; c->seq = 0; return 0; }
int pthread_cond_destroy(pthread_cond_t *c) { (void)c; return 0; }

static int cond_wait(pthread_cond_t *c, pthread_mutex_t *m, unsigned long long until) {
    init();
    if (m->owner != pthread_self()) return EPERM;
    int count = m->count;
    m->owner = 0; m->count = 0;
    wake(m, 1);
    wait_for(c, until);
    int expired = until && now() >= until;
    while (pthread_mutex_trylock(m) == EBUSY) wait_for(m, 0);
    m->count = count;
    return expired ? ETIMEDOUT : 0;
}
int pthread_cond_wait(pthread_cond_t *c, pthread_mutex_t *m) { return cond_wait(c, m, 0); }
int pthread_cond_timedwait(pthread_cond_t *c, pthread_mutex_t *m, const struct timespec *at) {
    struct timespec ts;
    clock_gettime(CLOCK_REALTIME, &ts);
    long long ms = ((long long)at->tv_sec - ts.tv_sec) * 1000 + (at->tv_nsec - ts.tv_nsec) / 1000000;
    return cond_wait(c, m, now() + (ms > 0 ? (unsigned long long)ms : 0));
}
int pthread_cond_signal(pthread_cond_t *c) { init(); wake(c, 0); return 0; }
int pthread_cond_broadcast(pthread_cond_t *c) { init(); wake(c, 1); return 0; }

/* ---- thread-specific data */
int pthread_key_create(pthread_key_t *key, void (*destructor)(void *)) {
    for (int k = 0; k < PTHREAD_KEYS_MAX; k++)
        if (!key_used[k]) { key_used[k] = 1; destructors[k] = destructor; *key = (pthread_key_t)k; return 0; }
    return EAGAIN;
}
int pthread_key_delete(pthread_key_t k) {
    if (k >= PTHREAD_KEYS_MAX || !key_used[k]) return EINVAL;
    key_used[k] = 0; destructors[k] = NULL;
    for (int i = 0; i < PTHREAD_THREADS_MAX; i++) threads[i].values[k] = NULL;
    return 0;
}
int pthread_setspecific(pthread_key_t k, const void *v) {
    if (k >= PTHREAD_KEYS_MAX || !key_used[k]) return EINVAL;
    threads[current].values[k] = (void *)v;
    return 0;
}
void *pthread_getspecific(pthread_key_t k) { return k < PTHREAD_KEYS_MAX ? threads[current].values[k] : NULL; }
