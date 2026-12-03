/* thread.c natively on Apple Silicon: the real context switch and scheduler, with a virtual clock. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "host_pthread.h"

int nova_errno;
static unsigned long long clock_ms = 1000;
unsigned long long nova_ticks_ms(void) { return clock_ms; }
void __nova_stall_us(unsigned long long us) { clock_ms += (us + 999) / 1000; }
int nova_clock_gettime(int id, struct nova_timespec *ts) { (void)id; ts->tv_sec = clock_ms / 1000; ts->tv_nsec = (long)(clock_ms % 1000) * 1000000; return 0; }
static int alarms;
int nova_raise(int sig) { if (sig == 14) alarms++; return 0; }

static int checks, failed;
#define CHECK(c) do { checks++; if (!(c)) { failed++; printf("FAIL line %d: %s\n", __LINE__, #c); } } while (0)

static char trace[256];
static void note(const char *s) { strcat(trace, s); }
static nova_pthread_mutex_t m = PTHREAD_MUTEX_INITIALIZER;
static nova_pthread_cond_t c = PTHREAD_COND_INITIALIZER;
static int queued, total;
static nova_pthread_key_t key;
static int destroyed;
static void destroy(void *p) { destroyed += *(int *)p; }

static void *yielder(void *arg) {
    double x = 1.5 * (double)(*(const char *)arg);       /* a callee-saved FP register must survive switches */
    for (int i = 0; i < 3; i++) { note(arg); nova_sched_yield(); }
    CHECK(x == 1.5 * (double)(*(const char *)arg));
    return arg;
}
static void *consumer(void *arg) {
    static int one = 1;
    nova_pthread_setspecific(key, &one);
    for (;;) {
        nova_pthread_mutex_lock(&m);
        while (!queued) nova_pthread_cond_wait(&c, &m);
        int v = queued; queued = 0;
        nova_pthread_cond_broadcast(&c);
        nova_pthread_mutex_unlock(&m);
        if (v < 0) return arg;
        total += v;
        CHECK(nova_pthread_getspecific(key) == &one);
    }
}
static void produce(int v) {
    nova_pthread_mutex_lock(&m);
    while (queued) nova_pthread_cond_wait(&c, &m);
    queued = v;
    nova_pthread_cond_broadcast(&c);
    nova_pthread_mutex_unlock(&m);
}
static void *sleeper(void *arg) { __nova_sleep_us((unsigned long long)(*(const char *)arg - '0') * 10000); note(arg); return NULL; }
static void *errno_user(void *arg) { nova_errno = 77; nova_sched_yield(); CHECK(nova_errno == 77); return arg; }

int main(void) {
    nova_pthread_t a, b, d;
    void *r = NULL;
    CHECK(!nova_pthread_create(&a, NULL, yielder, "a") && !nova_pthread_create(&b, NULL, yielder, "b"));
    CHECK(!nova_pthread_join(a, &r) && !strcmp(r, "a") && !nova_pthread_join(b, NULL));
    CHECK(!strcmp(trace, "ababab"));
    CHECK(nova_pthread_join(a, NULL) == ESRCH && nova_pthread_join(1, NULL) == ESRCH);

    nova_pthread_key_create(&key, destroy);
    CHECK(!nova_pthread_create(&a, NULL, consumer, NULL) && !nova_pthread_create(&b, NULL, consumer, NULL));
    for (int i = 1; i <= 100; i++) produce(i);
    produce(-1); produce(-1);
    CHECK(!nova_pthread_join(a, NULL) && !nova_pthread_join(b, NULL));
    CHECK(total == 5050 && destroyed == 2);

    trace[0] = 0;
    nova_pthread_create(&a, NULL, sleeper, "3"); nova_pthread_create(&b, NULL, sleeper, "1"); nova_pthread_create(&d, NULL, sleeper, "2");
    unsigned long long t0 = clock_ms;
    nova_pthread_join(a, NULL); nova_pthread_join(b, NULL); nova_pthread_join(d, NULL);
    CHECK(!strcmp(trace, "123") && clock_ms - t0 == 30);          /* they slept at the same time */

    nova_errno = 5;
    nova_pthread_create(&a, NULL, errno_user, NULL); nova_pthread_join(a, NULL);
    CHECK(nova_errno == 5);

    CHECK(!nova_pthread_mutex_lock(&m) && nova_pthread_mutex_lock(&m) == EDEADLK && nova_pthread_mutex_trylock(&m) == EBUSY);
    struct nova_timespec at; nova_clock_gettime(0, &at); at.tv_sec += 1;
    CHECK(nova_pthread_cond_timedwait(&c, &m, &at) == ETIMEDOUT && !nova_pthread_mutex_unlock(&m));
    CHECK(nova_pthread_mutex_unlock(&m) == EPERM);

    CHECK(nova_alarm(2) == 0 && nova_alarm(1) == 2);
    CHECK(__nova_sleep_us(5000000) == -1 && nova_errno == EINTR && alarms == 1);
    CHECK(__nova_sleep_us(20000) == 0 && nova_alarm(0) == 0);

    int made = 0;
    for (int i = 0; i < 80; i++) if (!nova_pthread_create(&d, NULL, errno_user, NULL)) { made++; nova_pthread_detach(d); }
    CHECK(made == 63);
    while (__nova_threads_alive() > 1) nova_sched_yield();
    CHECK(!nova_pthread_create(&d, NULL, errno_user, NULL) && !nova_pthread_join(d, NULL));   /* detached ones were freed */

    printf("pthread: %d checks, %d failed\n", checks, failed);
    return failed != 0;
}
