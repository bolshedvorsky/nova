/*
 * Signals, the minimal model: there is one program and nothing can interrupt it, so a handler runs only when the
 * program asks for it - raise(), kill(getpid(), sig), abort() (SIGABRT) - or when sigprocmask()/sigsuspend() unblocks a
 * signal that was raised while blocked. No timers (alarm is a no-op), no SIGINT from the keyboard, no SIGCHLD.
 * Tier 2 can add cooperative delivery points (e.g. at yields and blocking calls) without changing this interface.
 */
#include <errno.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include "posix.h"

static struct sigaction act[NSIG + 1];
static sigset_t blocked, pending;
#define BIT(s) (1ULL << ((s) - 1))
#define VALID(s) ((s) >= 1 && (s) <= NSIG)
#define UNBLOCKABLE (BIT(SIGKILL) | BIT(SIGSTOP))

int sigemptyset(sigset_t *s) { *s = 0; return 0; }
int sigfillset(sigset_t *s) { *s = ~0ULL >> (64 - NSIG); return 0; }
int sigaddset(sigset_t *s, int sig) { if (!VALID(sig)) { errno = EINVAL; return -1; } *s |= BIT(sig); return 0; }
int sigdelset(sigset_t *s, int sig) { if (!VALID(sig)) { errno = EINVAL; return -1; } *s &= ~BIT(sig); return 0; }
int sigismember(const sigset_t *s, int sig) { if (!VALID(sig)) { errno = EINVAL; return -1; } return (*s & BIT(sig)) != 0; }
int sigpending(sigset_t *s) { *s = pending; return 0; }

static int default_ignored(int sig) { return sig == SIGCHLD || sig == SIGURG || sig == SIGWINCH || sig == SIGCONT; }

static void deliver(int sig) {
    struct sigaction a = act[sig];
    if (a.sa_handler == SIG_IGN) return;
    if (a.sa_handler == SIG_DFL) {
        if (default_ignored(sig)) return;
        __nova_proc_killed(sig);
    }
    sigset_t saved = blocked;
    blocked |= a.sa_mask;
    if (!(a.sa_flags & SA_NODEFER)) blocked |= BIT(sig);
    if (a.sa_flags & SA_RESETHAND) { act[sig].sa_handler = SIG_DFL; act[sig].sa_flags = 0; }
    if (a.sa_flags & SA_SIGINFO) {
        siginfo_t si; memset(&si, 0, sizeof si); si.si_signo = sig; si.si_pid = getpid();
        a.sa_sigaction(sig, &si, NULL);
    } else a.sa_handler(sig);
    blocked = saved & ~UNBLOCKABLE;
}

/* deliver pending signals that are no longer blocked, lowest number first */
static void deliver_pending(void) {
    for (int s = 1; s <= NSIG; s++) if ((pending & BIT(s)) && !(blocked & BIT(s))) { pending &= ~BIT(s); deliver(s); }
}

int raise(int sig) {
    if (!VALID(sig)) { errno = EINVAL; return -1; }
    if (blocked & BIT(sig)) { pending |= BIT(sig); return 0; }
    deliver(sig);
    return 0;
}

int sigaction(int sig, const struct sigaction *a, struct sigaction *old) {
    if (!VALID(sig) || ((a) && (sig == SIGKILL || sig == SIGSTOP))) { errno = EINVAL; return -1; }
    if (old) *old = act[sig];
    if (a) act[sig] = *a;
    return 0;
}
sighandler_t signal(int sig, sighandler_t h) {
    struct sigaction a, old;
    memset(&a, 0, sizeof a);
    a.sa_handler = h; a.sa_flags = SA_RESTART;
    if (h == SIG_ERR || sigaction(sig, &a, &old) < 0) return SIG_ERR;
    return old.sa_handler;
}

int sigprocmask(int how, const sigset_t *set, sigset_t *old) {
    if (old) *old = blocked;
    if (!set) return 0;
    switch (how) {
    case SIG_BLOCK: blocked |= *set; break;
    case SIG_UNBLOCK: blocked &= ~*set; break;
    case SIG_SETMASK: blocked = *set; break;
    default: errno = EINVAL; return -1;
    }
    blocked &= ~UNBLOCKABLE;
    deliver_pending();
    return 0;
}

int sigsuspend(const sigset_t *mask) {
    sigset_t saved = blocked;
    blocked = *mask & ~UNBLOCKABLE;
    deliver_pending();
    blocked = saved;
    errno = EINTR;                                  /* nothing else can wake a suspended program */
    return -1;
}

int kill(pid_t pid, int sig) {
    if (sig != 0 && !VALID(sig)) { errno = EINVAL; return -1; }
    if (pid == getpid() || pid == 0 || pid == -1 || pid == -getpid()) return sig ? raise(sig) : 0;
    errno = ESRCH;                                  /* there is no other process to signal */
    return -1;
}
int killpg(pid_t pg, int sig) { return kill(-pg, sig); }
unsigned alarm(unsigned seconds) { (void)seconds; return 0; }     /* unsupported: no timer ever fires */
int pause(void) { deliver_pending(); errno = EINTR; return -1; }

void psignal(int sig, const char *msg) { fprintf(stderr, "%s%s%s\n", msg ? msg : "", msg && *msg ? ": " : "", strsignal(sig)); }

void abort(void) {
    sigset_t s; sigemptyset(&s); sigaddset(&s, SIGABRT);
    sigprocmask(SIG_UNBLOCK, &s, NULL);
    raise(SIGABRT);                                 /* a handler may return... */
    act[SIGABRT].sa_handler = SIG_DFL;              /* ...then abort() still terminates */
    raise(SIGABRT);
    for (;;) {}
}
