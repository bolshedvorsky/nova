/*
 * posixtest.efi - conformance-style self-test of Nova's POSIX layer (libs/libc), to be run inside Nova: `apps/posixtest`.
 * Prints PASS/FAIL per group and a summary; exits with status 0 only if every check passed.
 *
 * It needs the sample programs in /apps (it starts apps/hello, which exits with status 42) and works in a scratch
 * directory `ptest_d` in the current directory, which it removes again. Some children print to the console on purpose.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <fcntl.h>
#include <unistd.h>
#include <signal.h>
#include <setjmp.h>
#include <spawn.h>
#include <time.h>
#include <dirent.h>
#include <glob.h>
#include <fnmatch.h>
#include <libgen.h>
#include <getopt.h>
#include <poll.h>
#include <termios.h>
#include <locale.h>
#include <limits.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <sys/time.h>
#include <sys/select.h>
#include <sys/utsname.h>
#include <utime.h>
#include <nova/uefi.h>
#include <nova/services.h>

static int checks, failed, group_failed;
static const char *group;
#define CHECK(cond) do { checks++; if (!(cond)) { failed++; group_failed++; printf("    FAIL line %d: %s (errno %d)\n", __LINE__, #cond, errno); } } while (0)
#define CHECK_STR(got, want) do { checks++; const char *g_ = (got); if (!g_ || strcmp(g_, (want))) { failed++; group_failed++; printf("    FAIL line %d: got \"%s\" want \"%s\"\n", __LINE__, g_ ? g_ : "(null)", (want)); } } while (0)
#define CHECK_ERRNO(call, e) do { errno = 0; checks++; long r_ = (long)(call); if (r_ != -1 || errno != (e)) { failed++; group_failed++; printf("    FAIL line %d: %s -> %ld, errno %d (want -1 / %d)\n", __LINE__, #call, r_, errno, (e)); } } while (0)

static void begin(const char *name) { group = name; group_failed = 0; }
static void end(void) { printf("%s %s\n", group_failed ? "FAIL" : "PASS", group); }

#define DIR_ "ptest_d"

/* remove everything in the scratch directory (also leftovers of an earlier failed run) */
static void rm_tree(const char *dir) {
    struct dirent **list;
    int n = scandir(dir, &list, NULL, NULL);
    if (n < 0) return;
    for (int i = 0; i < n; i++) {
        char p[PATH_MAX]; struct stat st;
        if (strcmp(list[i]->d_name, ".") && strcmp(list[i]->d_name, "..")) {
            snprintf(p, sizeof p, "%s/%s", dir, list[i]->d_name);
            if (stat(p, &st) == 0 && S_ISDIR(st.st_mode)) rm_tree(p);
            remove(p);
        }
        free(list[i]);
    }
    free(list);
    rmdir(dir);
}
static int put_file(const char *path, const char *text) {
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (fd < 0) return -1;
    ssize_t n = write(fd, text, strlen(text));
    close(fd);
    return n == (ssize_t)strlen(text) ? 0 : -1;
}
static int slurp(const char *path, char *buf, size_t max) {
    int fd = open(path, O_RDONLY);
    if (fd < 0) return -1;
    ssize_t n = read(fd, buf, max - 1);
    close(fd);
    if (n < 0) return -1;
    buf[n] = 0;
    return (int)n;
}
static char start_cwd[PATH_MAX];

/* ---- startup context and the kernel services ---- */
static void test_context(void) {
    begin("context + services");
    char buf[PATH_MAX];
    CHECK(getcwd(buf, sizeof buf) != NULL && buf[0] == '/');
    CHECK_STR(getenv("PWD"), buf);
    CHECK(getenv("PATH") != NULL && getenv("HOME") != NULL);
    CHECK(environ != NULL && environ[0] != NULL);
    /* the services protocol, found the raw UEFI way */
    static const EFI_GUID guid = NOVA_SERVICES_GUID_INIT;
    NovaServices *svc = NULL;
    ((EFI_STATUS (*)(const EFI_GUID *, void *, void **))nova_st->bs->fn[BS_LOCATE_PROTOCOL])(&guid, NULL, (void **)&svc);
    CHECK(svc != NULL);
    if (svc) {
        CHECK(svc->version == NOVA_SERVICES_VERSION && svc->size >= sizeof *svc);
        char cwd[PATH_MAX], env[4096];
        CHECK(svc->shell_getcwd(cwd, sizeof cwd) == 0 && strcmp(cwd, start_cwd) == 0);   /* chdir in this program does not move the shell */
        CHECK(svc->get_context(cwd, sizeof cwd, env, sizeof env) == 0);
        /* the kernel log (services version 4): write a message, read it back */
        unsigned long long lcur = 0; NovaLogEntry le[8];
        CHECK(svc->size >= sizeof *svc && svc->log_write && svc->log_read && svc->log_facility && svc->log_facility(0) != NULL);
        if (svc->log_write && svc->log_read) {
            CHECK(svc->log_write("app", 3, "posixtest: log write check") == 0 && svc->log_write("app", 9, "x") < 0);
            int found = 0, got;
            while ((got = svc->log_read(lcur, le, 8, &lcur)) > 0) for (int i = 0; i < got; i++) if (strstr(le[i].text, "posixtest: log write check")) found++;
            CHECK(found == 1 && svc->log_get_level("app") >= 0 && svc->log_get_level("nosuch") < 0);
        }
        unsigned long long t1 = svc->ms();
        usleep(20000);
        CHECK(svc->ms() > t1);
        setenv("PTEST_VAR", "from-posixtest", 1);
        char val[64];
        CHECK(svc->shell_getenv("PTEST_VAR", val, sizeof val) == -1);                    /* a program's setenv never reaches the shell */
        CHECK(svc->shell_environ(env, sizeof env) > 0);
        char out[256]; unsigned long long n = 0;
        int st = svc->run_command("echo %PTEST_VAR%", start_cwd, "PTEST_VAR=explicit\0", NULL, 0, out, sizeof out, &n);
        CHECK(st == 0 && n >= 8 && !strncmp(out, "explicit", 8));                          /* the explicit environment of the call wins */
        unsetenv("PTEST_VAR");
    }
    end();
}

/* ---- descriptors, pipes, dup2 ---- */
static void test_fds(void) {
    begin("fds + pipes + dup2");
    int p[2];
    CHECK(isatty(0) && isatty(1) && isatty(2));
    CHECK(fileno(stdin) == 0 && fileno(stdout) == 1 && fileno(stderr) == 2);
    CHECK(pipe(p) == 0 && p[0] > 2 && p[1] > 2);
    CHECK(write(p[1], "hello pipe", 10) == 10);
    char b[32];
    CHECK(read(p[0], b, 5) == 5 && !memcmp(b, "hello", 5));
    CHECK(read(p[0], b, 32) == 5 && !memcmp(b, " pipe", 5));
    CHECK(read(p[0], b, 32) == 0);                          /* empty and nobody else could write: EOF, not a hang */
    fcntl(p[0], F_SETFL, O_NONBLOCK);
    CHECK_ERRNO(read(p[0], b, 32), EAGAIN);
    close(p[1]);
    CHECK(read(p[0], b, 32) == 0);
    close(p[0]);
    /* stdout redirected into a pipe with dup2, then restored */
    CHECK(pipe(p) == 0);
    fflush(stdout);
    int saved = dup(1);
    CHECK(saved > 2 && dup2(p[1], 1) == 1);
    printf("captured by dup2");
    fflush(stdout);
    CHECK(!isatty(1));
    dup2(saved, 1);
    close(saved);
    CHECK(isatty(1));
    CHECK(read(p[0], b, 32) == 16 && !memcmp(b, "captured by dup2", 16));
    close(p[0]); close(p[1]);
    /* stdio on a pipe */
    CHECK(pipe(p) == 0);
    FILE *w = fdopen(p[1], "w"), *r = fdopen(p[0], "r");
    CHECK(w && r && fileno(w) == p[1]);
    fprintf(w, "line one\nline two\n"); fflush(w);
    char line[64];
    CHECK(fgets(line, sizeof line, r) && !strcmp(line, "line one\n"));
    fclose(w);
    CHECK(fgets(line, sizeof line, r) && !strcmp(line, "line two\n"));
    CHECK(fgets(line, sizeof line, r) == NULL && feof(r));
    fclose(r);
    CHECK_ERRNO(close(p[0]), EBADF);
    CHECK_ERRNO(write(99, "x", 1), EBADF);
    CHECK(fcntl(1, F_GETFL) >= 0 && fcntl(1, F_DUPFD, 40) == 40);
    close(40);
    end();
}

/* ---- files, stat, names ---- */
static void test_files(void) {
    begin("files + stat");
    char b[64]; struct stat st;
    CHECK(mkdir(DIR_, 0755) == 0);
    CHECK_ERRNO(mkdir(DIR_, 0755), EEXIST);
    CHECK(stat(DIR_, &st) == 0 && S_ISDIR(st.st_mode));
    int fd = open(DIR_ "/a.txt", O_RDWR | O_CREAT | O_EXCL, 0644);
    CHECK(fd >= 3);
    CHECK_ERRNO(open(DIR_ "/a.txt", O_RDWR | O_CREAT | O_EXCL, 0644), EEXIST);
    CHECK(write(fd, "0123456789", 10) == 10);
    CHECK(fstat(fd, &st) == 0 && st.st_size == 10 && S_ISREG(st.st_mode));
    CHECK(lseek(fd, 3, SEEK_SET) == 3 && read(fd, b, 4) == 4 && !memcmp(b, "3456", 4));
    CHECK(lseek(fd, -2, SEEK_END) == 8 && read(fd, b, 10) == 2);
    CHECK(ftruncate(fd, 4) == 0 && fstat(fd, &st) == 0 && st.st_size == 4);
    CHECK(fsync(fd) == 0);
    close(fd);
    fd = open(DIR_ "/a.txt", O_WRONLY | O_APPEND);
    CHECK(write(fd, "XY", 2) == 2);
    close(fd);
    CHECK(slurp(DIR_ "/a.txt", b, sizeof b) == 6 && !strcmp(b, "0123XY"));
    fd = open(DIR_ "/a.txt", O_WRONLY | O_TRUNC);
    close(fd);
    CHECK(stat(DIR_ "/a.txt", &st) == 0 && st.st_size == 0);
    CHECK(st.st_mtime > 1577836800);                         /* after 2020-01-01: the RTC and the file time agree */
    CHECK(put_file(DIR_ "/b.txt", "bee") == 0);
    CHECK(rename(DIR_ "/b.txt", DIR_ "/c.txt") == 0);
    CHECK_ERRNO(stat(DIR_ "/b.txt", &st), ENOENT);
    CHECK(slurp(DIR_ "/c.txt", b, sizeof b) == 3);
    CHECK(put_file(DIR_ "/d.txt", "dee") == 0);
    CHECK(rename(DIR_ "/d.txt", DIR_ "/c.txt") == 0);        /* replaces */
    CHECK(slurp(DIR_ "/c.txt", b, sizeof b) == 3 && !strcmp(b, "dee"));
    CHECK(access(DIR_ "/c.txt", R_OK | W_OK) == 0);
    CHECK_ERRNO(access(DIR_ "/zzz", F_OK), ENOENT);
    CHECK(truncate(DIR_ "/c.txt", 1) == 0 && stat(DIR_ "/c.txt", &st) == 0 && st.st_size == 1);
    CHECK(chmod(DIR_ "/c.txt", 0600) == 0 && chown(DIR_ "/c.txt", 0, 0) == 0 && utime(DIR_ "/c.txt", NULL) == 0);
    CHECK_ERRNO(rmdir(DIR_), ENOTEMPTY);
    CHECK_ERRNO(unlink(DIR_), EISDIR);
    CHECK_ERRNO(open(DIR_ "/nope/x", O_CREAT | O_WRONLY), ENOENT);
    CHECK_ERRNO(open(DIR_, O_WRONLY), EISDIR);
    CHECK_ERRNO(link(DIR_ "/c.txt", DIR_ "/l"), ENOSYS);
    CHECK_ERRNO(symlink("x", DIR_ "/s"), ENOSYS);
    CHECK_ERRNO(readlink(DIR_ "/c.txt", b, sizeof b), EINVAL);
    CHECK(unlink(DIR_ "/a.txt") == 0 && unlink(DIR_ "/c.txt") == 0);
    CHECK_ERRNO(unlink(DIR_ "/a.txt"), ENOENT);
    end();
}

/* ---- stdio over descriptors ---- */
static void test_stdio(void) {
    begin("stdio");
    char b[128];
    FILE *f = fopen(DIR_ "/s.txt", "w");
    CHECK(f != NULL);
    fprintf(f, "alpha\nbeta\n\ngamma-without-newline");
    CHECK(fclose(f) == 0);
    f = fopen(DIR_ "/s.txt", "r");
    char *line = NULL; size_t cap = 0; ssize_t n;
    CHECK((n = getline(&line, &cap, f)) == 6 && !strcmp(line, "alpha\n"));
    CHECK((n = getline(&line, &cap, f)) == 5);
    CHECK((n = getline(&line, &cap, f)) == 1 && !strcmp(line, "\n"));
    CHECK((n = getline(&line, &cap, f)) == 21 && !strcmp(line, "gamma-without-newline"));
    CHECK(getline(&line, &cap, f) == -1 && feof(f));
    free(line);
    CHECK(fseek(f, 6, SEEK_SET) == 0 && ftell(f) == 6 && fgetc(f) == 'b');
    CHECK(fseek(f, 0, SEEK_END) == 0 && ftell(f) == 33);
    fclose(f);
    /* descriptor and stream on the same file */
    int fd = open(DIR_ "/s.txt", O_RDWR);
    f = fdopen(fd, "r+");
    CHECK(f && fileno(f) == fd);
    CHECK(fread(b, 1, 5, f) == 5 && !memcmp(b, "alpha", 5));
    CHECK(fseek(f, 0, SEEK_SET) == 0);
    fputs("ALPHA", f);
    fflush(f);
    CHECK(lseek(fd, 0, SEEK_CUR) == 5);
    fclose(f);
    CHECK(slurp(DIR_ "/s.txt", b, sizeof b) > 5 && !strncmp(b, "ALPHA\nbeta", 10));
    errno = 0; CHECK(fdopen(99, "r") == NULL && errno == EBADF);
    f = fopen(DIR_ "/s.txt", "a");
    fprintf(f, "\nappended");
    fclose(f);
    f = fopen(DIR_ "/s.txt", "r");
    fseek(f, -8, SEEK_END);
    CHECK(fread(b, 1, 8, f) == 8 && !memcmp(b, "appended", 8));
    fclose(f);
    CHECK(fopen(DIR_ "/missing.txt", "r") == NULL && errno == ENOENT);
    CHECK(fopen(DIR_ "/s.txt", "wx") == NULL && errno == EEXIST);
    CHECK(fopen(DIR_, "w") == NULL && errno == EISDIR);
    f = fopen(DIR_ "/s.txt", "r");
    CHECK(fwrite("x", 1, 1, f) == 0 && ferror(f));          /* read-only stream */
    fclose(f);
    /* dprintf, fscanf, tmpfile, mkstemp */
    fd = open(DIR_ "/n.txt", O_WRONLY | O_CREAT | O_TRUNC);
    CHECK(dprintf(fd, "%d %s %.2f\n", 42, "word", 3.14159) == 13);
    close(fd);
    f = fopen(DIR_ "/n.txt", "r");
    int i; char w[16]; double d;
    CHECK(fscanf(f, "%d %15s %lf", &i, w, &d) == 3 && i == 42 && !strcmp(w, "word") && d > 3.13 && d < 3.15);
    fclose(f);
    f = tmpfile();
    CHECK(f != NULL);
    fputs("temporary", f); rewind(f);
    CHECK(fgets(b, sizeof b, f) && !strcmp(b, "temporary"));
    fclose(f);
    char tmpl[] = DIR_ "/tmpXXXXXX";
    fd = mkstemp(tmpl);
    CHECK(fd >= 3 && strlen(tmpl) == strlen(DIR_ "/tmpXXXXXX") && strcmp(tmpl + strlen(DIR_) + 4, "XXXXXX") != 0);
    close(fd);
    CHECK(unlink(tmpl) == 0);
    char dtmpl[] = DIR_ "/dXXXXXX";
    CHECK(mkdtemp(dtmpl) != NULL && rmdir(dtmpl) == 0);
    { char bad[] = "noXs"; CHECK_ERRNO(mkstemp(bad), EINVAL); }
    fprintf(stderr, "(stderr works)\n");
    CHECK(remove(DIR_ "/s.txt") == 0 && remove(DIR_ "/n.txt") == 0);
    end();
}

/* ---- directories ---- */
static int only_txt(const struct dirent *e) { size_t l = strlen(e->d_name); return l > 4 && !strcmp(e->d_name + l - 4, ".txt"); }
static void test_dirs(void) {
    begin("directories + glob");
    char b[PATH_MAX];
    CHECK(put_file(DIR_ "/one.txt", "1") == 0 && put_file(DIR_ "/two.txt", "2") == 0 && put_file(DIR_ "/three.dat", "3") == 0 && put_file(DIR_ "/File10.txt", "x") == 0 && put_file(DIR_ "/File9.txt", "y") == 0);
    CHECK(mkdir(DIR_ "/sub", 0755) == 0 && put_file(DIR_ "/sub/in.txt", "i") == 0);
    DIR *d = opendir(DIR_);
    CHECK(d != NULL);
    int count = 0, saw_dot = 0, saw_dotdot = 0, saw_sub = 0, saw_dir_type = 0;
    struct dirent *e;
    while ((e = readdir(d))) {
        count++;
        if (!strcmp(e->d_name, ".")) saw_dot = 1;
        if (!strcmp(e->d_name, "..")) saw_dotdot = 1;
        if (!strcasecmp(e->d_name, "sub")) { saw_sub = 1; saw_dir_type = e->d_type == DT_DIR; }
    }
    CHECK(count == 8 && saw_dot && saw_dotdot && saw_sub && saw_dir_type);
    rewinddir(d);
    CHECK(readdir(d) != NULL);
    long pos = telldir(d);
    struct dirent *second = readdir(d);
    char second_name[NAME_MAX + 1];
    CHECK(second != NULL); strcpy(second_name, second->d_name);
    seekdir(d, pos);
    CHECK((e = readdir(d)) != NULL && !strcmp(e->d_name, second_name));
    CHECK(closedir(d) == 0);
    CHECK(opendir(DIR_ "/nope") == NULL && errno == ENOENT);
    CHECK(opendir(DIR_ "/one.txt") == NULL && errno == ENOTDIR);
    struct dirent **list;
    int n = scandir(DIR_, &list, only_txt, alphasort);
    CHECK(n == 4);
    if (n == 4) CHECK(!strcasecmp(list[0]->d_name, "File10.txt") && !strcasecmp(list[1]->d_name, "File9.txt") && !strcasecmp(list[2]->d_name, "one.txt") && !strcasecmp(list[3]->d_name, "two.txt"));
    for (int i = 0; i < n; i++) free(list[i]);
    if (n >= 0) free(list);
    n = scandir(DIR_, &list, only_txt, versionsort);
    CHECK(n == 4 && !strcasecmp(list[0]->d_name, "File9.txt") && !strcasecmp(list[1]->d_name, "File10.txt"));
    for (int i = 0; i < n; i++) free(list[i]);
    if (n >= 0) free(list);
    glob_t g;
    CHECK(glob(DIR_ "/*.txt", 0, NULL, &g) == 0 && g.gl_pathc == 4);
    globfree(&g);
    CHECK(glob(DIR_ "/t*", GLOB_MARK, NULL, &g) == 0 && g.gl_pathc == 2);
    globfree(&g);
    CHECK(glob(DIR_ "/*/in.*", 0, NULL, &g) == 0 && g.gl_pathc == 1 && !strcasecmp(g.gl_pathv[0], DIR_ "/sub/in.txt"));
    globfree(&g);
    CHECK(glob(DIR_ "/*.zip", 0, NULL, &g) == GLOB_NOMATCH);
    CHECK(fnmatch("*.txt", "a.txt", 0) == 0 && fnmatch("*.txt", "a.dat", 0) == FNM_NOMATCH && fnmatch("[a-c]?", "bz", 0) == 0);
    CHECK(fnmatch("*", ".hidden", FNM_PERIOD) == FNM_NOMATCH && fnmatch("A.TXT", "a.txt", FNM_CASEFOLD) == 0);
    /* relative paths and the current directory */
    CHECK(getcwd(b, sizeof b) && !strcmp(b, start_cwd));
    CHECK(chdir(DIR_ "/sub") == 0);
    CHECK(getcwd(b, sizeof b) != NULL);
    char *base = strrchr(b, '/');
    CHECK(base && !strcasecmp(base, "/sub"));
    CHECK(access("in.txt", F_OK) == 0 && access("../one.txt", F_OK) == 0);
    int fd = open("./in.txt", O_RDONLY);
    CHECK(fd >= 0);
    close(fd);
    CHECK(put_file("rel.txt", "relative") == 0);
    CHECK(chdir("..") == 0 && access("sub/rel.txt", F_OK) == 0);
    char *rp = realpath("sub/../sub/./rel.txt", NULL);
    CHECK(rp != NULL && strrchr(rp, '/') && !strcasecmp(strrchr(rp, '/'), "/rel.txt") && strstr(rp, "..") == NULL);
    free(rp);
    CHECK(realpath("sub/none", NULL) == NULL && errno == ENOENT);
    int dfd = open("sub", O_RDONLY | O_DIRECTORY);
    CHECK(dfd >= 0 && fchdir(dfd) == 0 && access("rel.txt", F_OK) == 0);
    close(dfd);
    CHECK(chdir(start_cwd) == 0);
    CHECK_ERRNO(chdir(DIR_ "/one.txt"), ENOTDIR);
    CHECK_ERRNO(chdir(DIR_ "/nope"), ENOENT);
    CHECK_STR(basename(strcpy(b, "/usr/lib/x.so")), "x.so");
    CHECK_STR(dirname(strcpy(b, "/usr/lib/x.so")), "/usr/lib");
    CHECK_STR(dirname(strcpy(b, "plain")), ".");
    char small[3];
    CHECK(getcwd(small, 1) == NULL && errno == ERANGE);
    rm_tree(DIR_);
    CHECK(access(DIR_, F_OK) == -1);
    CHECK(mkdir(DIR_, 0755) == 0);
    end();
}

/* ---- environment ---- */
static void test_env(void) {
    begin("environment");
    CHECK(getenv("NOPE_NOT_SET") == NULL);
    CHECK(setenv("PT_A", "one", 0) == 0 && !strcmp(getenv("PT_A"), "one"));
    CHECK(setenv("PT_A", "two", 0) == 0 && !strcmp(getenv("PT_A"), "one"));
    CHECK(setenv("PT_A", "two", 1) == 0 && !strcmp(getenv("PT_A"), "two"));
    CHECK_ERRNO(setenv("BAD=NAME", "x", 1), EINVAL);
    static char put[] = "PT_P=put";
    CHECK(putenv(put) == 0 && !strcmp(getenv("PT_P"), "put"));
    CHECK(unsetenv("PT_P") == 0 && getenv("PT_P") == NULL);
    /* the environment reaches the shell commands this program runs, and nothing of it leaks back */
    FILE *p = popen("echo %PT_A%", "r");
    char b[128] = "";
    CHECK(p != NULL);
    if (p) { CHECK(fgets(b, sizeof b, p) != NULL && !strncmp(b, "two", 3)); pclose(p); }
    p = popen("set PT_A", "r");
    if (p) { b[0] = 0; fgets(b, sizeof b, p); CHECK(!strncmp(b, "PT_A=two", 8)); pclose(p); }
    int found = 0;
    for (char **e = environ; *e; e++) if (!strncmp(*e, "PT_A=", 5)) found = 1;
    CHECK(found);
    unsetenv("PT_A");
    end();
}

/* ---- time ---- */
static void test_time(void) {
    begin("time");
    struct tm tm; memset(&tm, 0, sizeof tm);
    tm.tm_year = 100; tm.tm_mon = 1; tm.tm_mday = 29; tm.tm_hour = 12; tm.tm_min = 34; tm.tm_sec = 56;
    time_t t = timegm(&tm);
    CHECK(t == 951827696LL);
    CHECK(tm.tm_wday == 2 && tm.tm_yday == 59);
    char b[64];
    CHECK(strftime(b, sizeof b, "%Y-%m-%d %H:%M:%S %j %a %b", &tm) > 0);
    CHECK_STR(b, "2000-02-29 12:34:56 060 Tue Feb");
    strftime(b, sizeof b, "%A %B %e %y %I:%M %p %F %T %z %Z", &tm);
    CHECK_STR(b, "Tuesday February 29 00 12:34 PM 2000-02-29 12:34:56 +0000 UTC");
    struct tm *g = gmtime(&t);
    CHECK(g && g->tm_year == 100 && g->tm_hour == 12);
    struct tm norm; memset(&norm, 0, sizeof norm);
    norm.tm_year = 99; norm.tm_mon = 12; norm.tm_mday = 32;      /* 1999-13-32 -> 2000-02-01 */
    CHECK(mktime(&norm) == 949363200LL && norm.tm_mon == 1 && norm.tm_mday == 1 && norm.tm_year == 100);
    CHECK_STR(asctime(gmtime(&t)), "Tue Feb 29 12:34:56 2000\n");
    CHECK_STR(ctime(&t), "Tue Feb 29 12:34:56 2000\n");
    CHECK(difftime(t + 90, t) == 90.0);
    time_t now = time(NULL);
    CHECK(now > 1577836800LL);                                   /* the RTC says it is after 2020 */
    struct timespec a, c; struct timeval tv;
    CHECK(clock_gettime(CLOCK_MONOTONIC, &a) == 0);
    struct timespec req = { 0, 50 * 1000000L };
    CHECK(nanosleep(&req, NULL) == 0);
    CHECK(clock_gettime(CLOCK_MONOTONIC, &c) == 0);
    long long dms = ((long long)c.tv_sec - a.tv_sec) * 1000 + (c.tv_nsec - a.tv_nsec) / 1000000;
    CHECK(dms >= 45 && dms < 400);
    CHECK(clock_gettime(CLOCK_REALTIME, &a) == 0 && labs((long)(a.tv_sec - now)) <= 3);
    CHECK(gettimeofday(&tv, NULL) == 0 && labs((long)(tv.tv_sec - now)) <= 3);
    CHECK(clock_getres(CLOCK_MONOTONIC, &a) == 0 && a.tv_nsec > 0);
    CHECK_ERRNO(clock_gettime(77, &a), EINVAL);
    clock_t c0 = clock(); usleep(30000);
    CHECK(clock() - c0 >= 25);
    CHECK(sleep(0) == 0);
    struct tm pt; memset(&pt, 0, sizeof pt);
    CHECK(strptime("2024-03-15 08:09:10", "%Y-%m-%d %H:%M:%S", &pt) != NULL && pt.tm_year == 124 && pt.tm_mon == 2 && pt.tm_mday == 15 && pt.tm_sec == 10);
    end();
}

/* ---- errno ---- */
static void test_errno(void) {
    begin("errno + strerror");
    CHECK_STR(strerror(0), "Success");
    CHECK_STR(strerror(ENOENT), "No such file or directory");
    CHECK_STR(strerror(EEXIST), "File exists");
    CHECK_STR(strerror(ENOTEMPTY), "Directory not empty");
    CHECK_STR(strerror(ENOSYS), "Function not implemented");
    CHECK_STR(strerror(9999), "Unknown error 9999");
    CHECK(EPERM == 1 && ENOENT == 2 && EAGAIN == 11 && EINVAL == 22 && ERANGE == 34 && ENOSYS == 38 && ETIMEDOUT == 110);
    int bad = 0;
    for (int e = 1; e <= 131; e++) {                              /* every number up to ENOTRECOVERABLE gives a message (or "Unknown error N") */
        const char *m = strerror(e);
        if (!m || !*m) bad++;
    }
    CHECK(bad == 0);
    char b[16];
    CHECK(strerror_r(ENOENT, b, sizeof b) == ERANGE && strlen(b) == 15);
    char big[64];
    CHECK(strerror_r(EIO, big, sizeof big) == 0 && !strcmp(big, "Input/output error"));      /* (the 16-byte buffer above is too small for it) */
    errno = 0; FILE *f = fopen("/no/such/dir/file", "r");
    CHECK(f == NULL && errno == ENOENT);
    CHECK_STR(strsignal(SIGSEGV), "Segmentation fault");
    end();
}

/* ---- setjmp / longjmp ---- */
static jmp_buf jb;
static __attribute__((noinline)) void deep(int n) { volatile char pad[200]; pad[0] = (char)n; if (n) deep(n - 1); else longjmp(jb, 5); }
static void test_setjmp(void) {
    begin("setjmp/longjmp");
    volatile int stage = 0;
    int r = setjmp(jb);
    if (r == 0) { stage = 1; deep(30); CHECK(0); }
    CHECK(r == 5 && stage == 1);
    int zero = setjmp(jb);
    if (zero == 0) longjmp(jb, 0);
    CHECK(zero == 1);                                            /* longjmp(env, 0) delivers 1 */
    sigjmp_buf sj;
    sigset_t m, old; sigemptyset(&m); sigaddset(&m, SIGUSR1);
    sigprocmask(SIG_BLOCK, &m, &old);
    volatile int phase = 0;
    if (sigsetjmp(sj, 1) == 0) {
        sigset_t none; sigemptyset(&none);
        sigprocmask(SIG_SETMASK, &none, NULL);                   /* change the mask, then jump back */
        phase = 1;
        siglongjmp(sj, 1);
    }
    sigset_t cur; sigprocmask(SIG_BLOCK, NULL, &cur);
    CHECK(phase == 1 && sigismember(&cur, SIGUSR1) == 1);        /* the mask saved by sigsetjmp is back */
    sigprocmask(SIG_SETMASK, &old, NULL);
    /* callee-saved registers survive (compilers keep these in x19..x28 / d8..d15 across the call) */
    volatile double dv = 1.5; volatile long long lv = 0x123456789ABCLL;
    r = setjmp(jb);
    if (r == 0) { dv = 2.5; lv = 7; deep(3); }
    CHECK(dv == 2.5 && lv == 7);                                 /* volatile locals keep their latest value */
    end();
}

/* ---- processes: vfork + exec + wait, posix_spawn ---- */
static void test_processes(void) {
    begin("vfork/exec/wait/spawn");
    int st = 0;
    CHECK_ERRNO(wait(&st), ECHILD);
    CHECK_ERRNO(fork(), ENOSYS);
    CHECK(getpid() == 1 && getppid() == 0 && getuid() == 0 && geteuid() == 0 && getgid() == 0);
    /* vfork child execs apps/hello (exit status 42), stdout redirected to a file by the child */
    int out = open(DIR_ "/child.out", O_WRONLY | O_CREAT | O_TRUNC, 0644);
    CHECK(out >= 0);
    pid_t pid = vfork();
    if (pid == 0) {
        char *argv[] = { "hello", "first arg", "second", NULL };
        dup2(out, 1);
        execv("/apps/hello", argv);
        _exit(127);                                              /* only reached if exec failed */
    }
    CHECK(pid > 1);
    CHECK(isatty(1));                                            /* the child's dup2 did not touch our stdout */
    close(out);
    CHECK(waitpid(pid, &st, 0) == pid && WIFEXITED(st) && WEXITSTATUS(st) == 42);
    char b[512];
    CHECK(slurp(DIR_ "/child.out", b, sizeof b) > 20 && strstr(b, "Hello from a native ARM64 EFI program!") && strstr(b, "argv[1] = \"first arg\"") && strstr(b, "argv[2] = \"second\""));
    CHECK_ERRNO(waitpid(pid, &st, 0), ECHILD);                   /* reaped */
    /* a failing exec: the child falls through to _exit(127) */
    pid = vfork();
    if (pid == 0) { char *argv[] = { "nonexistent", NULL }; execv("/apps/nonexistent", argv); _exit(127); }
    CHECK(pid > 1 && waitpid(pid, &st, 0) == pid && WIFEXITED(st) && WEXITSTATUS(st) == 127);
    /* a child that just exits with a status, without exec */
    pid = vfork();
    if (pid == 0) _exit(7);
    CHECK(pid > 1 && waitpid(pid, &st, 0) == pid && WEXITSTATUS(st) == 7);
    /* a child killed by a signal (default action of SIGTERM) */
    pid = vfork();
    if (pid == 0) { raise(SIGTERM); _exit(0); }
    CHECK(pid > 1 && waitpid(pid, &st, 0) == pid && WIFSIGNALED(st) && WTERMSIG(st) == SIGTERM && !WIFEXITED(st));
    /* the child's changes to the descriptor table and directory are its own */
    int before = dup(0); close(before);
    pid = vfork();
    if (pid == 0) { (void)open(DIR_ "/child.out", O_RDONLY); chdir(DIR_); _exit(3); }
    waitpid(pid, &st, 0);
    int after = dup(0); close(after);
    CHECK(before == after && access(DIR_, F_OK) == 0);
    /* execvp searches PATH (default /apps:/) and appends .efi */
    pid = vfork();
    if (pid == 0) {
        char *argv[] = { "hello", NULL };
        int o2 = open(DIR_ "/child2.out", O_WRONLY | O_CREAT | O_TRUNC, 0644);
        dup2(o2, 1);
        execvp("hello", argv);
        _exit(126);
    }
    CHECK(waitpid(pid, &st, 0) == pid && WEXITSTATUS(st) == 42);
    /* posix_spawn with stdout sent to a file through file actions */
    posix_spawn_file_actions_t fa;
    posix_spawn_file_actions_init(&fa);
    posix_spawn_file_actions_addopen(&fa, 1, DIR_ "/spawn.out", O_WRONLY | O_CREAT | O_TRUNC, 0644);
    char *sargv[] = { "hello", "via spawn", NULL };
    CHECK(posix_spawn(&pid, "/apps/hello", &fa, NULL, sargv, environ) == 0);
    posix_spawn_file_actions_destroy(&fa);
    CHECK(waitpid(pid, &st, 0) == pid && WEXITSTATUS(st) == 42);
    CHECK(slurp(DIR_ "/spawn.out", b, sizeof b) > 20 && strstr(b, "via spawn"));
    CHECK(posix_spawn(&pid, "/apps/does-not-exist", NULL, NULL, sargv, environ) == ENOENT);
    CHECK(posix_spawnp(&pid, "hello", NULL, NULL, (char *[]){ "hello", NULL }, environ) == 0 && waitpid(-1, &st, 0) == pid && WEXITSTATUS(st) == 42);   /* (console output) */
    end();
}

/* ---- system() and popen() ---- */
static void test_shell(void) {
    begin("system + popen");
    char b[1024];
    CHECK(system(NULL) != 0);
    CHECK(system("rem nothing") == 0);
    int st = system("echo from-system > " DIR_ "/sys.txt");
    CHECK(WIFEXITED(st) && WEXITSTATUS(st) == 0);
    CHECK(slurp(DIR_ "/sys.txt", b, sizeof b) > 0 && !strncmp(b, "from-system", 11));        /* a file written by the shell is visible at once */
    st = system("no_such_command_xyz");
    CHECK(WIFEXITED(st) && WEXITSTATUS(st) == 127);
    FILE *p = popen("echo hello popen", "r");
    CHECK(p != NULL);
    if (p) { CHECK(fgets(b, sizeof b, p) && !strncmp(b, "hello popen", 11)); CHECK(pclose(p) == 0); }
    /* files written by this program are visible to the shell (the kernel resyncs its file store) */
    CHECK(put_file(DIR_ "/seen.txt", "line A\nline B\n") == 0);
    p = popen("type " DIR_ "/seen.txt", "r");
    if (p) { size_t n = fread(b, 1, sizeof b - 1, p); b[n] = 0; CHECK(strstr(b, "line A") && strstr(b, "line B")); pclose(p); }
    p = popen("dir " DIR_, "r");
    if (p) { size_t n = fread(b, 1, sizeof b - 1, p); b[n] = 0; CHECK(strstr(b, "SEEN") || strstr(b, "seen")); pclose(p); }
    CHECK(unlink(DIR_ "/seen.txt") == 0);
    p = popen("dir " DIR_ "/seen.txt", "r");                                                   /* ...and so is a deletion */
    if (p) { size_t n = fread(b, 1, sizeof b - 1, p); b[n] = 0; CHECK(strstr(b, "File not found") != NULL); pclose(p); }
    /* pipes in the command line, and a native program through the shell */
    p = popen("type " DIR_ "/sys.txt | find /i \"SYSTEM\"", "r");
    if (p) { size_t n = fread(b, 1, sizeof b - 1, p); b[n] = 0; CHECK(strstr(b, "from-system") != NULL); pclose(p); }
    p = popen("/apps/hello x y", "r");
    CHECK(p != NULL);
    if (p) {
        size_t n = fread(b, 1, sizeof b - 1, p); b[n] = 0;
        CHECK(strstr(b, "Hello from a native ARM64 EFI program!") && strstr(b, "argv[2] = \"y\""));
        st = pclose(p);
        CHECK(WIFEXITED(st) && WEXITSTATUS(st) == 42);
    }
    st = system("/apps/hello");
    CHECK(WIFEXITED(st) && WEXITSTATUS(st) == 42);
    /* write mode: the data is the command's standard input (here: sort) */
    p = popen("sort > " DIR_ "/sorted.txt", "w");
    CHECK(p != NULL);
    if (p) { fputs("pear\napple\nfig\n", p); st = pclose(p); CHECK(WIFEXITED(st) && WEXITSTATUS(st) == 0); }
    CHECK(slurp(DIR_ "/sorted.txt", b, sizeof b) > 0 && !strncmp(b, "apple\nfig\npear", 14));
    /* system() inherits a redirected stdout */
    int out = open(DIR_ "/sysout.txt", O_WRONLY | O_CREAT | O_TRUNC, 0644);
    fflush(stdout);
    int saved = dup(1);
    dup2(out, 1);
    system("echo into-the-file");
    dup2(saved, 1); close(saved); close(out);
    CHECK(slurp(DIR_ "/sysout.txt", b, sizeof b) > 0 && !strncmp(b, "into-the-file", 13));
    errno = 0; CHECK(popen("x", "q") == NULL && errno == EINVAL);
    end();
}

/* ---- getopt ---- */
static void test_getopt(void) {
    begin("getopt");
    char *argv[] = { "prog", "in1", "-a", "-b", "val", "in2", "-cx", "--", "-notopt", NULL };
    int argc = 9, c, seen_a = 0, seen_c = 0; char *bval = NULL;
    optind = 0; opterr = 0;                                      /* (no messages on the console) */
    while ((c = getopt(argc, argv, "ab:c")) != -1) {
        switch (c) { case 'a': seen_a = 1; break; case 'b': bval = optarg; break; case 'c': seen_c = 1; break; case '?': break; }
    }
    CHECK(seen_a && seen_c && bval && !strcmp(bval, "val"));
    CHECK(optopt == 'x');                                        /* the invalid option in "-cx" */
    CHECK(argc - optind == 3 && !strcmp(argv[optind], "in1") && !strcmp(argv[optind + 1], "in2") && !strcmp(argv[optind + 2], "-notopt"));
    static const struct option lo[] = { { "verbose", no_argument, NULL, 'v' }, { "output", required_argument, NULL, 'o' }, { "level", optional_argument, NULL, 'l' }, { NULL, 0, NULL, 0 } };
    char *av2[] = { "prog", "--verbose", "--output=file.txt", "--level", "--level=3", "rest", NULL };
    optind = 0;
    int idx = -1, got_v = 0, levels = 0; char *outname = NULL;
    while ((c = getopt_long(6, av2, "vo:l::", lo, &idx)) != -1) {
        if (c == 'v') got_v = 1;
        else if (c == 'o') outname = optarg;
        else if (c == 'l') levels += optarg ? atoi(optarg) : 100;
    }
    CHECK(got_v && outname && !strcmp(outname, "file.txt") && levels == 103 && optind == 5 && !strcmp(av2[optind], "rest"));
    char *av3[] = { "prog", "-q", NULL };
    optind = 0; opterr = 0;
    CHECK(getopt(2, av3, ":q:") == ':' && optopt == 'q');
    optind = 0;
    CHECK(getopt(2, av3, "x") == '?' && optopt == 'q');
    opterr = 1;
    end();
}

/* ---- signals ---- */
static volatile int got_sig, got_count;
static void on_sig(int s) { got_sig = s; got_count++; }
static sigjmp_buf abort_jb;
static void on_abort(int s) { got_sig = s; siglongjmp(abort_jb, 1); }
static void test_signals(void) {
    begin("signals");
    CHECK(signal(SIGUSR1, on_sig) == SIG_DFL);
    CHECK(raise(SIGUSR1) == 0 && got_sig == SIGUSR1);
    got_sig = 0;
    CHECK(kill(getpid(), SIGUSR1) == 0 && got_sig == SIGUSR1);
    CHECK(kill(getpid(), 0) == 0);
    CHECK_ERRNO(kill(4242, SIGTERM), ESRCH);
    CHECK_ERRNO(raise(0 + 999), EINVAL);
    CHECK(signal(SIGUSR1, SIG_IGN) == on_sig);
    got_sig = 0; raise(SIGUSR1);
    CHECK(got_sig == 0);
    CHECK_ERRNO(sigaction(SIGKILL, &(struct sigaction){ .sa_handler = on_sig }, NULL), EINVAL);
    /* blocking and pending */
    signal(SIGUSR2, on_sig);
    sigset_t m, pend; sigemptyset(&m); sigaddset(&m, SIGUSR2);
    CHECK(sigprocmask(SIG_BLOCK, &m, NULL) == 0);
    got_sig = 0; got_count = 0;
    raise(SIGUSR2); raise(SIGUSR2);
    CHECK(got_sig == 0 && sigpending(&pend) == 0 && sigismember(&pend, SIGUSR2) == 1);
    CHECK(sigprocmask(SIG_UNBLOCK, &m, NULL) == 0);
    CHECK(got_sig == SIGUSR2 && got_count == 1);                 /* standard signals do not queue */
    /* sigaction flags */
    struct sigaction sa; memset(&sa, 0, sizeof sa);
    sa.sa_handler = on_sig; sa.sa_flags = SA_RESETHAND; sigemptyset(&sa.sa_mask);
    CHECK(sigaction(SIGUSR1, &sa, NULL) == 0);
    got_sig = 0; raise(SIGUSR1);
    CHECK(got_sig == SIGUSR1);
    struct sigaction cur;
    CHECK(sigaction(SIGUSR1, NULL, &cur) == 0 && cur.sa_handler == SIG_DFL);
    sigset_t s; CHECK(sigemptyset(&s) == 0 && sigismember(&s, SIGINT) == 0 && sigaddset(&s, SIGINT) == 0 && sigismember(&s, SIGINT) == 1);
    CHECK(sigfillset(&s) == 0 && sigismember(&s, SIGTERM) == 1 && sigdelset(&s, SIGTERM) == 0 && sigismember(&s, SIGTERM) == 0);
    CHECK_ERRNO(sigaddset(&s, 0), EINVAL);
    /* abort() runs the SIGABRT handler; here it jumps out of it */
    signal(SIGABRT, on_abort);
    got_sig = 0;
    if (sigsetjmp(abort_jb, 1) == 0) { abort(); CHECK(0); }
    CHECK(got_sig == SIGABRT);
    signal(SIGABRT, SIG_DFL);
    CHECK(alarm(5) == 0);                                        /* unsupported: accepted, never fires */
    CHECK_ERRNO(pause(), EINTR);
    end();
}

/* ---- select / poll ---- */
static void test_select(void) {
    begin("select + poll");
    int p[2];
    CHECK(pipe(p) == 0);
    struct pollfd pf[3] = { { p[0], POLLIN, 0 }, { p[1], POLLOUT, 0 }, { 0, POLLIN, 0 } };
    CHECK(poll(pf, 2, 0) == 1 && (pf[1].revents & POLLOUT) && !(pf[0].revents & POLLIN));
    write(p[1], "x", 1);
    CHECK(poll(pf, 2, 0) == 2 && (pf[0].revents & POLLIN));
    char c; read(p[0], &c, 1);
    CHECK(poll(pf, 1, 0) == 0);
    pf[0].fd = 99;
    CHECK(poll(pf, 1, 0) == 1 && (pf[0].revents & POLLNVAL));
    pf[0].fd = p[0];
    CHECK(poll(pf, 1, -1) == 0);                                 /* nothing could ever arrive: no hang */
    /* stdin: not ready unless a key is waiting (nobody is pressing one) */
    pf[2].revents = 0;
    CHECK(poll(&pf[2], 1, 30) == 0);
    /* select */
    fd_set rf, wf; FD_ZERO(&rf); FD_ZERO(&wf);
    FD_SET(p[0], &rf); FD_SET(p[1], &wf);
    struct timeval tv = { 0, 0 };
    CHECK(select(p[1] + 1, &rf, &wf, NULL, &tv) == 1 && !FD_ISSET(p[0], &rf) && FD_ISSET(p[1], &wf));
    write(p[1], "yy", 2);
    FD_ZERO(&rf); FD_SET(p[0], &rf);
    CHECK(select(p[0] + 1, &rf, NULL, NULL, &tv) == 1 && FD_ISSET(p[0], &rf));
    int fd = open(DIR_ "/sel.txt", O_RDWR | O_CREAT | O_TRUNC, 0644);
    FD_ZERO(&rf); FD_SET(fd, &rf);
    CHECK(select(fd + 1, &rf, NULL, NULL, &tv) == 1);            /* files are always ready */
    close(fd);
    unlink(DIR_ "/sel.txt");
    FD_ZERO(&rf); FD_SET(0, &rf);
    tv.tv_sec = 0; tv.tv_usec = 20000;
    CHECK(select(1, &rf, NULL, NULL, &tv) == 0 && !FD_ISSET(0, &rf));
    close(p[0]); close(p[1]);
    end();
}

/* ---- the rest: identity, system information, terminal, locale ---- */
static void test_misc(void) {
    begin("system information");
    struct utsname u;
    CHECK(uname(&u) == 0 && !strcmp(u.sysname, "Nova") && !strcmp(u.machine, "aarch64"));
    CHECK(sysconf(_SC_PAGESIZE) == 4096 && sysconf(_SC_CLK_TCK) == 100 && sysconf(_SC_OPEN_MAX) == OPEN_MAX);
    CHECK_ERRNO(sysconf(12345), EINVAL);
    char host[64];
    CHECK(gethostname(host, sizeof host) == 0 && !strcmp(host, "nova"));
    CHECK(isatty(0) && ttyname(0) != NULL && !isatty(open(DIR_ "/tty.txt", O_CREAT | O_RDWR)));
    CHECK(errno == ENOTTY);
    unlink(DIR_ "/tty.txt");
    struct termios t;
    CHECK(tcgetattr(0, &t) == 0 && (t.c_lflag & ICANON) && (t.c_lflag & ECHO));
    struct termios raw = t; cfmakeraw(&raw);
    CHECK(!(raw.c_lflag & ICANON) && raw.c_cc[VMIN] == 1);
    CHECK(tcsetattr(0, TCSANOW, &t) == 0);
    CHECK(setlocale(LC_ALL, "") != NULL && !strcmp(setlocale(LC_ALL, NULL), "C") && setlocale(LC_ALL, "de_DE.UTF-8") == NULL);
    mode_t old = umask(077);
    CHECK(umask(old) == 077);
    CHECK(getuid() == 0 && getpgrp() == 1 && setsid() == 1);
    CHECK(getpagesize() == 4096);
    errno = 0;
    CHECK(execl("/apps/does-not-exist", "x", (char *)NULL) == -1 && errno == ENOENT);
    CHECK(strtol("0x1f", NULL, 16) == 31);                       /* the older library is still there */
    end();
}

int main(int argc, char **argv) {
    (void)argc; (void)argv;
    setvbuf(stdout, NULL, _IONBF, 0);
    if (!getcwd(start_cwd, sizeof start_cwd)) { printf("getcwd failed\n"); return 2; }
    printf("posixtest: Nova POSIX layer self-test (cwd %s)\n", start_cwd);
    test_context();
    test_fds();
    rm_tree(DIR_);                                               /* leftovers of an earlier failed run */
    test_files();
    test_stdio();
    test_dirs();
    test_env();
    test_time();
    test_errno();
    test_setjmp();
    test_processes();
    test_shell();
    test_getopt();
    test_signals();
    test_select();
    test_misc();
    rm_tree(DIR_);
    printf("\n%d checks, %d failed: %s\n", checks, failed, failed ? "FAILED" : "ALL PASSED");
    return failed ? 1 : 0;
}
