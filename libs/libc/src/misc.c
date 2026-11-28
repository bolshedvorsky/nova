/*
 * The long tail of POSIX: identity (always root), system information, resource limits, terminal attributes, locale,
 * and the calls that succeed without doing anything (chmod, chown, utime) or fail with a clear errno (link, symlink).
 */
#include <errno.h>
#include <fcntl.h>
#include <langinfo.h>
#include <poll.h>
#include <stdarg.h>
#include <limits.h>
#include <locale.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <sys/uio.h>
#include <sys/utsname.h>
#include <termios.h>
#include <unistd.h>
#include <utime.h>
#include <nova/uefi.h>
#include "internal.h"
#include "posix.h"

/* ---- identity ---- */
uid_t getuid(void) { return 0; }
uid_t geteuid(void) { return 0; }
gid_t getgid(void) { return 0; }
gid_t getegid(void) { return 0; }
int setuid(uid_t u) { (void)u; return 0; }
int setgid(gid_t g) { (void)g; return 0; }
int seteuid(uid_t u) { (void)u; return 0; }
int setegid(gid_t g) { (void)g; return 0; }
int getgroups(int n, gid_t *list) { if (n > 0) list[0] = 0; return 1; }
char *getlogin(void) { return "root"; }
int getlogin_r(char *buf, size_t n) { if (n < 5) return ERANGE; strcpy(buf, "root"); return 0; }
int gethostname(char *buf, size_t n) { if (n < 5) { errno = ENAMETOOLONG; return -1; } strcpy(buf, "nova"); return 0; }
int sethostname(const char *name, size_t n) { (void)name; (void)n; errno = EPERM; return -1; }
int nice(int inc) { (void)inc; return 0; }
int getpriority(int which, id_t who) { (void)which; (void)who; return 0; }
int setpriority(int which, id_t who, int prio) { (void)which; (void)who; (void)prio; return 0; }

int uname(struct utsname *u) {
    memset(u, 0, sizeof *u);
    strcpy(u->sysname, "Nova"); strcpy(u->nodename, "nova"); strcpy(u->release, "0.5");
    strcpy(u->version, "UEFI"); strcpy(u->machine, "aarch64");
    return 0;
}

/* ---- system limits ---- */
long sysconf(int name) {
    switch (name) {
    case _SC_ARG_MAX: return ARG_MAX;
    case _SC_CHILD_MAX: return CHILD_MAX;
    case _SC_CLK_TCK: return 100;
    case _SC_NGROUPS_MAX: return NGROUPS_MAX;
    case _SC_OPEN_MAX: return OPEN_MAX;
    case _SC_PAGESIZE: return 4096;
    case _SC_VERSION: return 200809L;
    case _SC_LINE_MAX: return LINE_MAX;
    case _SC_HOST_NAME_MAX: return HOST_NAME_MAX;
    case _SC_LOGIN_NAME_MAX: return LOGIN_NAME_MAX;
    case _SC_TTY_NAME_MAX: return TTY_NAME_MAX;
    case _SC_NPROCESSORS_CONF: case _SC_NPROCESSORS_ONLN: return 1;
    case _SC_STREAM_MAX: return FOPEN_MAX;
    case _SC_TZNAME_MAX: return 6;
    case _SC_ATEXIT_MAX: return ATEXIT_MAX;
    case _SC_IOV_MAX: return IOV_MAX;
    case _SC_SYMLOOP_MAX: return 0;
    case _SC_MONOTONIC_CLOCK: case _SC_TIMERS: return 200809L;
    case _SC_JOB_CONTROL: case _SC_SAVED_IDS: case _SC_PHYS_PAGES: case _SC_AVPHYS_PAGES: return -1;     /* not supported / unknown */
    }
    errno = EINVAL;
    return -1;
}
int getpagesize(void) { return 4096; }
long pathconf(const char *path, int name) {
    (void)path;
    switch (name) {
    case _PC_LINK_MAX: return 1;
    case _PC_MAX_CANON: case _PC_MAX_INPUT: return 255;
    case _PC_NAME_MAX: return NAME_MAX;
    case _PC_PATH_MAX: return PATH_MAX;
    case _PC_PIPE_BUF: return PIPE_BUF;
    case _PC_CHOWN_RESTRICTED: return 1;
    case _PC_NO_TRUNC: return 1;
    case _PC_VDISABLE: return 0;
    }
    errno = EINVAL;
    return -1;
}
long fpathconf(int fd, int name) { if (fcntl(fd, F_GETFL) < 0) return -1; return pathconf("/", name); }
size_t confstr(int name, char *buf, size_t n) {
    if (name != _CS_PATH) { errno = EINVAL; return 0; }
    if (n) { strncpy(buf, "/apps:/", n); buf[n - 1] = 0; }
    return 8;
}
int getrlimit(int res, struct rlimit *r) {
    switch (res) {
    case RLIMIT_NOFILE: r->rlim_cur = r->rlim_max = OPEN_MAX; break;
    case RLIMIT_STACK: r->rlim_cur = r->rlim_max = 1024 * 1024; break;
    case RLIMIT_CORE: r->rlim_cur = r->rlim_max = 0; break;
    default: r->rlim_cur = r->rlim_max = RLIM_INFINITY; break;
    }
    return 0;
}
int setrlimit(int res, const struct rlimit *r) { (void)res; (void)r; return 0; }
void *sbrk(intptr_t inc) { (void)inc; errno = ENOMEM; return (void *)-1; }
int brk(void *addr) { (void)addr; errno = ENOMEM; return -1; }
char *getpass(const char *prompt) {
    static char buf[128];
    fputs(prompt ? prompt : "", stderr);
    if (!fgets(buf, sizeof buf, stdin)) return NULL;
    buf[strcspn(buf, "\n")] = 0;
    return buf;
}

/* ---- calls with no effect on FAT / UEFI ---- */
int chmod(const char *path, mode_t mode) { struct stat st; (void)mode; return stat(path, &st); }
int fchmod(int fd, mode_t mode) { struct stat st; (void)mode; return fstat(fd, &st); }
int chown(const char *path, uid_t u, gid_t g) { struct stat st; (void)u; (void)g; return stat(path, &st); }
int fchown(int fd, uid_t u, gid_t g) { struct stat st; (void)u; (void)g; return fstat(fd, &st); }
int lchown(const char *path, uid_t u, gid_t g) { return chown(path, u, g); }
int utime(const char *path, const struct utimbuf *t) { struct stat st; (void)t; return stat(path, &st); }
int utimes(const char *path, const struct timeval tv[2]) { struct stat st; (void)tv; return stat(path, &st); }
int futimes(int fd, const struct timeval tv[2]) { struct stat st; (void)tv; return fstat(fd, &st); }
int link(const char *from, const char *to) { (void)from; (void)to; errno = ENOSYS; return -1; }
int symlink(const char *target, const char *path) { (void)target; (void)path; errno = ENOSYS; return -1; }
ssize_t readlink(const char *path, char *buf, size_t n) {
    struct stat st; (void)buf; (void)n;
    if (stat(path, &st) < 0) return -1;
    errno = EINVAL;                                    /* it exists, and is not a link */
    return -1;
}
int mkfifo(const char *path, mode_t mode) { (void)path; (void)mode; errno = ENOSYS; return -1; }

ssize_t readv(int fd, const struct iovec *iov, int n) {
    ssize_t total = 0;
    for (int i = 0; i < n; i++) {
        ssize_t r = read(fd, iov[i].iov_base, iov[i].iov_len);
        if (r < 0) return total ? total : -1;
        total += r;
        if ((size_t)r < iov[i].iov_len) break;
    }
    return total;
}
ssize_t writev(int fd, const struct iovec *iov, int n) {
    ssize_t total = 0;
    for (int i = 0; i < n; i++) {
        ssize_t r = write(fd, iov[i].iov_base, iov[i].iov_len);
        if (r < 0) return total ? total : -1;
        total += r;
        if ((size_t)r < iov[i].iov_len) break;
    }
    return total;
}

/* ---- terminal ---- */
static struct termios tty = {
    .c_iflag = ICRNL | IXON, .c_oflag = OPOST | ONLCR, .c_cflag = CS8 | CREAD | CLOCAL, .c_lflag = ISIG | ICANON | ECHO | ECHOE | ECHOK | IEXTEN,
    .c_cc = { [VINTR] = 3, [VQUIT] = 28, [VERASE] = 127, [VKILL] = 21, [VEOF] = 4, [VMIN] = 1, [VTIME] = 0, [VSTART] = 17, [VSTOP] = 19, [VSUSP] = 26 },
    .c_ispeed = B115200, .c_ospeed = B115200,
};
int tcgetattr(int fd, struct termios *t) { if (!isatty(fd)) return -1; *t = tty; return 0; }
int tcsetattr(int fd, int when, const struct termios *t) {
    if (!isatty(fd)) return -1;
    if (when < TCSANOW || when > TCSAFLUSH) { errno = EINVAL; return -1; }
    tty = *t;
    __nova_tty_lflag = t->c_lflag & (ICANON | ECHO | ISIG);       /* ICANON off: read(0) returns single keys */
    return 0;
}
void cfmakeraw(struct termios *t) {
    t->c_iflag &= ~(tcflag_t)(IGNBRK | BRKINT | PARMRK | ISTRIP | INLCR | IGNCR | ICRNL | IXON);
    t->c_oflag &= ~(tcflag_t)OPOST;
    t->c_lflag &= ~(tcflag_t)(ECHO | ECHONL | ICANON | ISIG | IEXTEN);
    t->c_cflag &= ~(tcflag_t)(CSIZE | PARENB);
    t->c_cflag |= CS8;
    t->c_cc[VMIN] = 1; t->c_cc[VTIME] = 0;
}
speed_t cfgetispeed(const struct termios *t) { return t->c_ispeed; }
speed_t cfgetospeed(const struct termios *t) { return t->c_ospeed; }
int cfsetispeed(struct termios *t, speed_t s) { t->c_ispeed = s; return 0; }
int cfsetospeed(struct termios *t, speed_t s) { t->c_ospeed = s; return 0; }
int cfsetspeed(struct termios *t, speed_t s) { t->c_ispeed = t->c_ospeed = s; return 0; }
int tcflush(int fd, int q) { (void)q; return isatty(fd) ? 0 : -1; }
int tcdrain(int fd) { return isatty(fd) ? 0 : -1; }
int tcflow(int fd, int a) { (void)a; return isatty(fd) ? 0 : -1; }
int tcsendbreak(int fd, int d) { (void)d; return isatty(fd) ? 0 : -1; }

int ioctl(int fd, unsigned long req, ...) {
    if (req == TIOCGWINSZ) {
        va_list ap; va_start(ap, req);
        struct winsize *ws = va_arg(ap, struct winsize *);
        va_end(ap);
        if (!isatty(fd)) return -1;
        u64 cols = 80, rows = 25;
        EFI_TEXT_OUT *o = nova_st->cout;
        o->QueryMode(o, (u64)((int *)o->Mode)[1], &cols, &rows);      /* Mode->Mode */
        ws->ws_col = (unsigned short)cols; ws->ws_row = (unsigned short)rows; ws->ws_xpixel = ws->ws_ypixel = 0;
        return 0;
    }
    if (req == FIONREAD) {
        va_list ap; va_start(ap, req);
        int *n = va_arg(ap, int *);
        va_end(ap);
        long long p = __nova_fd_pipe_pending(fd);
        *n = p > 0 ? (int)p : (isatty(fd) && __nova_fd_poll(fd, POLLIN) ? 1 : 0);
        return 0;
    }
    errno = ENOTTY;
    return -1;
}

/* ---- locale: only "C" ---- */
char *setlocale(int category, const char *locale) {
    (void)category;
    if (!locale || !*locale || !strcmp(locale, "C") || !strcmp(locale, "POSIX")) return "C";
    return NULL;
}
struct lconv *localeconv(void) {
    static struct lconv lc = { ".", "", "", "", "", "", "", "", "", "", CHAR_MAX, CHAR_MAX, CHAR_MAX, CHAR_MAX, CHAR_MAX, CHAR_MAX, CHAR_MAX, CHAR_MAX };
    return &lc;
}
char *nl_langinfo(nl_item item) {
    static const char *const days[] = { "Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday" };
    static const char *const mons[] = { "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December" };
    static char ab[8];
    if (item >= DAY_1 && item < DAY_1 + 7) return (char *)days[item - DAY_1];
    if (item >= ABDAY_1 && item < ABDAY_1 + 7) { snprintf(ab, sizeof ab, "%.3s", days[item - ABDAY_1]); return ab; }
    if (item >= MON_1 && item < MON_1 + 12) return (char *)mons[item - MON_1];
    if (item >= ABMON_1 && item < ABMON_1 + 12) { snprintf(ab, sizeof ab, "%.3s", mons[item - ABMON_1]); return ab; }
    switch (item) {
    case CODESET: return "ANSI_X3.4-1968";
    case RADIXCHAR: return ".";
    case THOUSEP: return "";
    case D_T_FMT: return "%a %b %e %H:%M:%S %Y";
    case D_FMT: return "%m/%d/%y";
    case T_FMT: return "%H:%M:%S";
    case T_FMT_AMPM: return "%I:%M:%S %p";
    case AM_STR: return "AM";
    case PM_STR: return "PM";
    case YESEXPR: return "^[yY]";
    case NOEXPR: return "^[nN]";
    }
    return "";
}
