/* threadtest: threads, locks, sleeping, errno, alarm and poll on the real machine. Exit status 0 = all passed. */
#include <errno.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <time.h>
#include <unistd.h>

static int failed;
#define CHECK(c) do { if (!(c)) { failed++; printf("FAIL line %d: %s\n", __LINE__, #c); } } while (0)

static pthread_mutex_t m = PTHREAD_MUTEX_INITIALIZER;
static long long total;
static volatile int rang;
static void ring(int sig) { rang = sig; }

static void *add(void *arg) {
    int id = (int)(long long)arg;
    double x = 1.25 * id;
    errno = id;
    for (int i = 0; i < 1000; i++) {
        pthread_mutex_lock(&m);
        long long t = total;
        if (i % 7 == 0) sched_yield();                 /* while holding the lock: the others must wait */
        total = t + 1;
        pthread_mutex_unlock(&m);
    }
    CHECK(x == 1.25 * id && errno == id);
    char buf[2048];                                    /* a real stack frame and printf on a thread stack */
    snprintf(buf, sizeof buf, "thread %d done (%.2f)", id, x);
    puts(buf);
    return arg;
}
static void *nap(void *arg) { usleep(200000); return arg; }

static long long ms(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1000LL + t.tv_nsec / 1000000; }

int main(void) {
    pthread_t t[8];
    for (int i = 0; i < 8; i++) CHECK(!pthread_create(&t[i], NULL, add, (void *)(long long)(i + 1)));
    for (int i = 0; i < 8; i++) { void *r; CHECK(!pthread_join(t[i], &r) && r == (void *)(long long)(i + 1)); }
    CHECK(total == 8000);

    long long t0 = ms();
    for (int i = 0; i < 8; i++) pthread_create(&t[i], NULL, nap, NULL);
    for (int i = 0; i < 8; i++) pthread_join(t[i], NULL);
    long long took = ms() - t0;
    CHECK(took >= 200 && took < 600);                  /* eight 200 ms naps at once, not 1.6 s */
    printf("8 naps of 200 ms took %lld ms\n", took);

    signal(SIGALRM, ring);
    alarm(1);
    t0 = ms();
    CHECK(sleep(5) > 0 && rang == SIGALRM);            /* the alarm cuts the sleep short */
    printf("alarm after %lld ms\n", ms() - t0);

    struct pollfd p = { 0, POLLIN, 0 };
    t0 = ms();
    CHECK(poll(&p, 1, 150) == 0 && ms() - t0 >= 150);

    printf("threadtest: %s\n", failed ? "FAILED" : "all passed");
    return failed != 0;
}
