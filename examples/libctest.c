/*
 * libctest.efi - self-test of Nova's C library (libs/libc), meant to be run inside Nova: `apps/libctest`.
 * Prints PASS/FAIL per group and a summary; exits with status 0 only if every check passed.
 * It creates and deletes a few temporary files (libctest*.tmp, libctest.d) in the root of the disk.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <ctype.h>
#include <math.h>
#include <errno.h>
#include <limits.h>
#include <time.h>
#include <unistd.h>
#include <sys/stat.h>

static int checks, failed, group_failed;
static const char *group;

#define CHECK(cond) do { checks++; if (!(cond)) { failed++; group_failed++; printf("    FAIL line %d: %s\n", __LINE__, #cond); } } while (0)
#define CHECK_STR(got, want) do { checks++; if (strcmp((got), (want))) { failed++; group_failed++; printf("    FAIL line %d: got \"%s\" want \"%s\"\n", __LINE__, (got), (want)); } } while (0)

static void begin(const char *name) { group = name; group_failed = 0; }
static void end(void) { printf("%s %s\n", group_failed ? "FAIL" : "PASS", group); }

/* ---- printf ---- */
static void fmt_check(const char *want, const char *fmt, ...) {
    char b[256]; va_list ap;
    va_start(ap, fmt); vsnprintf(b, sizeof b, fmt, ap); va_end(ap);
    checks++;
    if (strcmp(b, want)) { failed++; group_failed++; printf("    FAIL printf(\"%s\"): got \"%s\" want \"%s\"\n", fmt, b, want); }
}
static void test_printf(void) {
    begin("printf");
    fmt_check("42", "%d", 42);
    fmt_check("-42", "%d", -42);
    fmt_check("   42|", "%5d|", 42);
    fmt_check("42   |", "%-5d|", 42);
    fmt_check("00042", "%05d", 42);
    fmt_check("+42", "%+d", 42);
    fmt_check(" 42", "% d", 42);
    fmt_check("  042", "%5.3d", 42);
    fmt_check("ff", "%x", 255);
    fmt_check("FF", "%X", 255);
    fmt_check("0xff", "%#x", 255);
    fmt_check("377", "%o", 255);
    fmt_check("0377", "%#o", 255);
    fmt_check("4294967295", "%u", 0xFFFFFFFFu);
    fmt_check("-2147483648", "%d", (int)0x80000000u);
    fmt_check("9223372036854775807", "%lld", 9223372036854775807LL);
    fmt_check("-9223372036854775808", "%lld", (-9223372036854775807LL - 1));
    fmt_check("18446744073709551615", "%llu", 18446744073709551615ULL);
    fmt_check("ffffffffffffffff", "%llx", 18446744073709551615ULL);
    fmt_check("123", "%zu", (size_t)123);
    fmt_check("-1", "%hhd", 255);
    fmt_check("65535", "%hu", 0x1FFFF);
    fmt_check("abc", "%s", "abc");
    fmt_check("  abc", "%5s", "abc");
    fmt_check("abc  |", "%-5s|", "abc");
    fmt_check("ab", "%.2s", "abc");
    fmt_check("  ab", "%*.*s", 4, 2, "abcdef");
    fmt_check("(null)", "%s", (char *)0);
    fmt_check("x", "%c", 'x');
    fmt_check("100%", "%d%%", 100);
    fmt_check("0x1234", "%p", (void *)0x1234);
    fmt_check("3.141593", "%f", 3.14159265358979);
    fmt_check("3.14", "%.2f", 3.14159265358979);
    fmt_check("3", "%.0f", 3.14159);
    fmt_check("2", "%.0f", 2.5);                       /* round half to even */
    fmt_check("4", "%.0f", 3.5);
    fmt_check("0.1000000000000000055511151231257827", "%.34f", 0.1);   /* exact binary expansion */
    fmt_check("-0.500000", "%f", -0.5);
    fmt_check("  1.50", "%6.2f", 1.5);
    fmt_check("001.50", "%06.2f", 1.5);
    fmt_check("1.5e+00", "%.1e", 1.5);
    fmt_check("1.234568e+05", "%e", 123456.789);
    fmt_check("1.000000e-05", "%e", 0.00001);
    fmt_check("1e+100", "%g", 1e100);
    fmt_check("0.0001", "%g", 0.0001);
    fmt_check("1e-05", "%g", 0.00001);
    fmt_check("123457", "%g", 123456.789);
    fmt_check("1.23457e+06", "%g", 1234567.89);
    fmt_check("100", "%g", 100.0);
    fmt_check("1e+06", "%g", 1000000.0);
    fmt_check("0", "%g", 0.0);
    fmt_check("1.79769e+308", "%g", 1.7976931348623157e308);
    fmt_check("1000000000000000000000", "%.0f", 1e21);
    fmt_check("inf", "%f", __builtin_inf());
    fmt_check("-inf", "%f", -__builtin_inf());
    fmt_check("nan", "%f", __builtin_nan(""));
    fmt_check("  inf", "%5.1f", __builtin_inf());
    fmt_check("a=1 b=two c=3.5", "a=%d b=%s c=%.1f", 1, "two", 3.5);
    char small[8]; int n = snprintf(small, sizeof small, "%s", "0123456789");
    CHECK(n == 10); CHECK_STR(small, "0123456");
    CHECK(snprintf(NULL, 0, "%d-%d", 12, 345) == 6);
    end();
}

/* ---- sscanf ---- */
static void test_sscanf(void) {
    begin("sscanf");
    int a = 0, b = 0, n = 0; unsigned u = 0; char s[32], c = 0; double d = 0; long long ll = 0;
    CHECK(sscanf("12 34", "%d %d", &a, &b) == 2 && a == 12 && b == 34);
    CHECK(sscanf("  -7abc", "%d%s", &a, s) == 2 && a == -7 && !strcmp(s, "abc"));
    CHECK(sscanf("ff 0x10 077", "%x %i %i", &u, &a, &b) == 3 && u == 255 && a == 16 && b == 63);
    CHECK(sscanf("755", "%o", &u) == 1 && u == 493);
    CHECK(sscanf("x=5,y=6", "x=%d,y=%d", &a, &b) == 2 && a == 5 && b == 6);
    CHECK(sscanf("x=5,y=6", "x=%d;y=%d", &a, &b) == 1);
    CHECK(sscanf("abc", "%d", &a) == 0);
    CHECK(sscanf("", "%d", &a) == EOF);
    CHECK(sscanf("hello world", "%5s", s) == 1 && !strcmp(s, "hello"));
    CHECK(sscanf("hello", "%2c", s) == 1 && s[0] == 'h' && s[1] == 'e');
    CHECK(sscanf("a b", "%c %c", &c, &s[0]) == 2 && c == 'a' && s[0] == 'b');
    CHECK(sscanf("12345", "%2d%n", &a, &n) == 1 && a == 12 && n == 2);
    CHECK(sscanf("3.25 -1e2", "%lf %lf", &d, &d) == 2 && d == -100.0);
    CHECK(sscanf("2.5", "%lf", &d) == 1 && d == 2.5);
    CHECK(sscanf("99 100", "%*d %d", &a) == 1 && a == 100);
    CHECK(sscanf("123456789012", "%lld", &ll) == 1 && ll == 123456789012LL);
    CHECK(sscanf("key=value;", "%[a-z]=%[^;]", s, s + 16) == 2 && !strcmp(s, "key") && !strcmp(s + 16, "value"));
    CHECK(sscanf("50%", "%d%%", &a) == 1 && a == 50);
    end();
}

/* ---- strtol & friends ---- */
static void test_strtol(void) {
    begin("strtol");
    char *e;
    CHECK(strtol("123", &e, 10) == 123 && *e == 0);
    CHECK(strtol("  -45xyz", &e, 10) == -45 && !strcmp(e, "xyz"));
    CHECK(strtol("0x1F", &e, 0) == 31 && *e == 0);
    CHECK(strtol("0x1F", &e, 16) == 31);
    CHECK(strtol("017", &e, 0) == 15);
    CHECK(strtol("zz", &e, 36) == 35 * 36 + 35);
    CHECK(strtol("101", &e, 2) == 5);
    const char *none = "xyz"; CHECK(strtol(none, &e, 10) == 0 && e == none);
    CHECK(strtoul("4294967295", &e, 10) == 4294967295UL);
    errno = 0; CHECK(strtol("99999999999999999999", &e, 10) == LONG_MAX && errno == ERANGE);
    CHECK(strtoll("-9223372036854775808", &e, 10) == (-9223372036854775807LL - 1));
    CHECK(strtoull("18446744073709551615", &e, 10) == 18446744073709551615ULL);
    CHECK(atoi("  77") == 77 && atoi("-3") == -3 && atoi("") == 0);
    CHECK(atol("1000") == 1000);
    CHECK(fabs(atof("3.5") - 3.5) < 1e-12 && fabs(atof("-1.25e3") + 1250.0) < 1e-9 && fabs(atof(".5") - 0.5) < 1e-12);
    CHECK(strtod("1e-3x", &e) == 0.001 && *e == 'x');
    CHECK(isinf(strtod("inf", &e)) && isnan(strtod("nan", &e)));
    CHECK(abs(-5) == 5 && labs(-5L) == 5);
    end();
}

/* ---- qsort / bsearch ---- */
static int cmp_int(const void *a, const void *b) { int x = *(const int *)a, y = *(const int *)b; return (x > y) - (x < y); }
typedef struct { int key; char tag[12]; } Rec;
static int cmp_rec(const void *a, const void *b) { return ((const Rec *)a)->key - ((const Rec *)b)->key; }
static void test_sort(void) {
    begin("qsort/bsearch");
    enum { N = 2000 };
    static int v[N];
    srand(12345);
    for (int round = 0; round < 4; round++) {
        for (int i = 0; i < N; i++) v[i] = round == 0 ? rand() : round == 1 ? i : round == 2 ? N - i : rand() % 7;
        qsort(v, N, sizeof v[0], cmp_int);
        int ok = 1;
        for (int i = 1; i < N; i++) if (v[i - 1] > v[i]) ok = 0;
        CHECK(ok);
    }
    for (int i = 0; i < N; i++) v[i] = i * 3;
    int k = 300 * 3, *p = bsearch(&k, v, N, sizeof v[0], cmp_int);
    CHECK(p && p - v == 300);
    k = 301; CHECK(bsearch(&k, v, N, sizeof v[0], cmp_int) == NULL);
    Rec r[50];
    for (int i = 0; i < 50; i++) { r[i].key = (i * 37) % 50; snprintf(r[i].tag, sizeof r[i].tag, "t%d", r[i].key); }
    qsort(r, 50, sizeof r[0], cmp_rec);
    int ok = 1;
    for (int i = 0; i < 50; i++) { char t[12]; snprintf(t, sizeof t, "t%d", i); if (r[i].key != i || strcmp(r[i].tag, t)) ok = 0; }
    CHECK(ok);
    qsort(v, 0, sizeof v[0], cmp_int); qsort(v, 1, sizeof v[0], cmp_int);
    end();
}

/* ---- strings & ctype ---- */
static void test_string(void) {
    begin("string/ctype");
    char b[64];
    CHECK(strlen("hello") == 5 && strlen("") == 0);
    strcpy(b, "abc"); strcat(b, "def"); CHECK_STR(b, "abcdef");
    strncpy(b, "xy", 5); CHECK(b[2] == 0 && b[4] == 0 && b[0] == 'x');
    strcpy(b, "ab"); strncat(b, "cdefg", 2); CHECK_STR(b, "abcd");
    CHECK(strcmp("a", "b") < 0 && strcmp("b", "a") > 0 && strcmp("a", "a") == 0 && strcmp("a", "ab") < 0);
    CHECK(strncmp("abcd", "abxx", 2) == 0 && strncmp("abcd", "abxx", 3) < 0);
    CHECK(strcasecmp("HeLLo", "hello") == 0 && strncasecmp("HELP", "helium", 3) == 0);
    CHECK(strchr("hello", 'l') && strchr("hello", 'l') - "hello" == 2);
    CHECK(strrchr("hello", 'l') - "hello" == 3 && strchr("hello", 'z') == NULL && strchr("hello", 0) != NULL);
    CHECK(strstr("hello world", "o w") != NULL && strstr("hello", "xyz") == NULL && strstr("hello", "") != NULL);
    CHECK(strpbrk("hello", "xyl") - "hello" == 2 && strpbrk("hello", "xyz") == NULL);
    CHECK(strspn("aabbcc", "ab") == 4 && strcspn("hello, world", ", ") == 5);
    char t[] = "  one, two,,three ";
    char *w = strtok(t, ", "); CHECK(w && !strcmp(w, "one"));
    w = strtok(NULL, ", "); CHECK(w && !strcmp(w, "two"));
    w = strtok(NULL, ", "); CHECK(w && !strcmp(w, "three"));
    CHECK(strtok(NULL, ", ") == NULL);
    char buf[16]; memset(buf, 'a', sizeof buf); CHECK(buf[0] == 'a' && buf[15] == 'a');
    memcpy(b, "0123456789", 11); memmove(b + 2, b, 8); CHECK_STR(b, "0101234567");
    CHECK(memcmp("abc", "abd", 3) < 0 && memcmp("abc", "abc", 3) == 0);
    { const char *h = "hello"; CHECK((const char *)memchr(h, 'l', 5) - h == 2 && memchr(h, 'z', 5) == NULL); }
    char *d = strdup("copy"); CHECK(d && !strcmp(d, "copy")); free(d);
    char big[1000]; for (int i = 0; i < 999; i++) big[i] = (char)('a' + i % 26);
    big[999] = 0; CHECK(strlen(big) == 999);
    char big2[1000]; memcpy(big2, big, 1000); CHECK(memcmp(big, big2, 1000) == 0);
    for (int off = 0; off < 9; off++) { memset(big2 + off, 'Z', 500); CHECK(big2[off] == 'Z' && big2[off + 499] == 'Z' && big2[off + 500] == big[off + 500]); memcpy(big2, big, 1000); }
    CHECK(isalpha('a') && !isalpha('1') && isdigit('7') && isalnum('z') && isspace('\t') && isupper('A') && islower('a'));
    CHECK(isxdigit('f') && !isxdigit('g') && ispunct('!') && isprint(' ') && !isprint('\n') && iscntrl('\n'));
    CHECK(toupper('a') == 'A' && tolower('Q') == 'q' && toupper('1') == '1');
    end();
}

/* ---- math ---- */
static int near(double a, double b) { double d = fabs(a - b); return d <= 1e-9 * (1 + fabs(b)); }
static void test_math(void) {
    begin("math");
    CHECK(fabs(-2.5) == 2.5 && sqrt(16.0) == 4.0 && floor(-1.5) == -2.0 && ceil(1.2) == 2.0 && trunc(-1.7) == -1.0 && round(2.5) == 3.0);
    CHECK(near(sin(1.0), 0.8414709848078965) && near(cos(1.0), 0.5403023058681398) && near(tan(1.0), 1.5574077246549023));
    CHECK(near(atan(1.0), M_PI / 4) && near(atan2(1.0, -1.0), 3 * M_PI / 4) && near(atan(-0.3), -0.2914567944778671));
    CHECK(near(exp(1.0), M_E) && near(log(M_E), 1.0) && near(log10(1000.0), 3.0) && near(pow(2.0, 10.0), 1024.0) && near(pow(2.0, 0.5), 1.4142135623730951));
    CHECK(near(fmod(10.5, 3.0), 1.5) && near(pow(-2.0, 3.0), -8.0));
    int e; double m = frexp(48.0, &e); CHECK(m == 0.75 && e == 6 && ldexp(0.75, 6) == 48.0);
    end();
}

/* ---- malloc / realloc / free ---- */
static void test_malloc(void) {
    begin("malloc");
    enum { N = 300 };
    static unsigned char *p[N]; static size_t sz[N];
    srand(777);
    int ok = 1;
    for (int i = 0; i < N; i++) {
        sz[i] = (size_t)(rand() % 3000) + 1;
        p[i] = malloc(sz[i]);
        if (!p[i] || ((size_t)p[i] & 15)) { ok = 0; break; }
        memset(p[i], i & 0xff, sz[i]);
    }
    CHECK(ok);
    for (int round = 0; round < 4 && ok; round++) {
        for (int i = 0; i < N; i++) {
            if (!p[i]) continue;
            for (size_t k = 0; k < sz[i]; k++) if (p[i][k] != (i & 0xff)) { ok = 0; break; }
            int action = rand() % 3;
            if (action == 0) { free(p[i]); p[i] = NULL; }
            else if (action == 1) {
                size_t ns = (size_t)(rand() % 5000) + 1;
                unsigned char *q = realloc(p[i], ns);
                if (!q) { ok = 0; break; }
                size_t keep = ns < sz[i] ? ns : sz[i];
                for (size_t k = 0; k < keep; k++) if (q[k] != (i & 0xff)) ok = 0;
                memset(q, i & 0xff, ns); p[i] = q; sz[i] = ns;
            }
        }
        for (int i = 0; i < N; i++) if (!p[i]) { sz[i] = (size_t)(rand() % 100) + 1; p[i] = calloc(1, sz[i]); if (!p[i] || p[i][0]) ok = 0; else memset(p[i], i & 0xff, sz[i]); }
    }
    CHECK(ok);
    for (int i = 0; i < N; i++) free(p[i]);
    void *big = malloc(8 * 1024 * 1024); CHECK(big != NULL); if (big) { memset(big, 1, 8 * 1024 * 1024); free(big); }
    CHECK(realloc(NULL, 10) != NULL);
    free(NULL);
    end();
}

/* ---- files ---- */
static int file_size_of(const char *path) { struct stat st; return stat(path, &st) ? -1 : (int)st.st_size; }
static void test_files(void) {
    begin("files");
    const char *name = "libctest.tmp", *name2 = "libctest2.tmp";
    remove(name); remove(name2);
    errno = 0; CHECK(fopen(name, "r") == NULL && errno == ENOENT);

    FILE *f = fopen(name, "w");
    CHECK(f != NULL);
    if (!f) { printf("    cannot create files here, skipping the rest\n"); end(); return; }
    CHECK(fprintf(f, "line %d\nsecond %s\n", 1, "line") == 19);
    CHECK(fputs("third\n", f) >= 0 && fputc('4', f) == '4' && fputc('\n', f) == '\n');
    static unsigned char blob[10000];
    for (int i = 0; i < (int)sizeof blob; i++) blob[i] = (unsigned char)(i * 7 + (i >> 8));
    CHECK(fwrite(blob, 1, sizeof blob, f) == sizeof blob);
    CHECK(fclose(f) == 0);
    CHECK(file_size_of(name) == 19 + 6 + 2 + 10000);

    f = fopen(name, "r");
    CHECK(f != NULL);
    if (f) {
        char line[64];
        CHECK(fgets(line, sizeof line, f) && !strcmp(line, "line 1\n"));
        CHECK(fgets(line, sizeof line, f) && !strcmp(line, "second line\n"));
        CHECK(ftell(f) == 19);
        CHECK(fgetc(f) == 't'); CHECK(ungetc('T', f) == 'T'); CHECK(fgetc(f) == 'T');
        CHECK(fgets(line, sizeof line, f) && !strcmp(line, "hird\n"));
        CHECK(fgets(line, sizeof line, f) && !strcmp(line, "4\n"));
        long start = ftell(f);
        static unsigned char back[10000];
        CHECK(fread(back, 1, sizeof back, f) == sizeof back && !memcmp(back, blob, sizeof blob));
        CHECK(fgetc(f) == EOF && feof(f));
        CHECK(fseek(f, start + 100, SEEK_SET) == 0 && !feof(f) && fgetc(f) == blob[100]);
        CHECK(fseek(f, 9, SEEK_CUR) == 0 && fgetc(f) == blob[110]);
        CHECK(fseek(f, -10, SEEK_END) == 0 && fgetc(f) == blob[sizeof blob - 10]);
        CHECK(ftell(f) == start + (long)sizeof blob - 9);
        CHECK(fseek(f, 0, SEEK_END) == 0 && ftell(f) == start + (long)sizeof blob);
        rewind(f); CHECK(ftell(f) == 0 && fgetc(f) == 'l');
        CHECK(fwrite("x", 1, 1, f) == 0);                    /* read-only stream */
        fclose(f);
    }

    f = fopen(name, "a"); CHECK(f != NULL);
    if (f) { fputs("appended\n", f); fclose(f); }
    CHECK(file_size_of(name) == 19 + 6 + 2 + 10000 + 9);
    f = fopen(name, "rb"); CHECK(f != NULL);
    if (f) { fseek(f, -9, SEEK_END); char t[16] = { 0 }; CHECK(fread(t, 1, 9, f) == 9 && !memcmp(t, "appended\n", 9)); fclose(f); }

    f = fopen(name, "r+"); CHECK(f != NULL);                  /* overwrite in place */
    if (f) {
        CHECK(fwrite("LINE", 1, 4, f) == 4 && fseek(f, 0, SEEK_SET) == 0);
        char t[8] = { 0 }; CHECK(fread(t, 1, 6, f) == 6 && !strcmp(t, "LINE 1"));
        fclose(f);
    }

    f = fopen(name, "w"); CHECK(f != NULL);                   /* truncation */
    if (f) { fputs("short", f); fclose(f); }
    CHECK(file_size_of(name) == 5);
    f = fopen(name, "w+"); CHECK(f != NULL);
    if (f) { fputs("rw+", f); fseek(f, 0, SEEK_SET); char t[8] = { 0 }; CHECK(fread(t, 1, 7, f) == 3 && !strcmp(t, "rw+") && feof(f)); fclose(f); }

    CHECK(rename(name, name2) == 0);
    CHECK(fopen(name, "r") == NULL && file_size_of(name2) == 3);
    struct stat st; CHECK(stat(name2, &st) == 0 && S_ISREG(st.st_mode) && st.st_size == 3 && st.st_mtime > 1600000000);
    CHECK(access(name2, F_OK) == 0 && access(name, F_OK) != 0);
    CHECK(remove(name2) == 0);
    errno = 0; CHECK(fopen(name2, "r") == NULL && errno == ENOENT);
    CHECK(remove(name2) != 0);

    f = fopen("./libctest.tmp", "w"); CHECK(f != NULL);       /* path forms */
    if (f) { fclose(f); }
    {                                                         /* absolute forms: the current directory + name, with '/' or '\\' */
        char abs[300], bs[300]; getcwd(abs, 280); if (abs[1]) strcat(abs, "/"); strcat(abs, "libctest.tmp");
        strcpy(bs, abs); for (char *c = bs; *c; c++) if (*c == '/') *c = '\\';
        f = fopen(bs, "r"); CHECK(f != NULL);
        if (f) fclose(f);
        f = fopen(abs, "r"); CHECK(f != NULL);
        if (f) fclose(f);
    }
    CHECK(remove("libctest.tmp") == 0);

    CHECK(mkdir("libctest.d", 0755) == 0);
    CHECK(stat("libctest.d", &st) == 0 && S_ISDIR(st.st_mode));
    f = fopen("libctest.d/inner.tmp", "w"); CHECK(f != NULL);
    if (f) { fputs("inner", f); fclose(f); CHECK(file_size_of("libctest.d\\inner.tmp") == 5); CHECK(remove("libctest.d/inner.tmp") == 0); }
    CHECK(remove("libctest.d") == 0);
    CHECK(stat("libctest.d", &st) != 0);
    end();
}

/* ---- time, argv, misc ---- */
static void test_misc(int argc, char **argv) {
    begin("time/argv/misc");
    CHECK(argc >= 1 && argv[0] && argv[argc] == NULL);
    clock_t c0 = clock(); usleep(50000); clock_t c1 = clock();
    CHECK(c1 - c0 >= 40 && c1 - c0 < 1000);
    time_t t = time(NULL); CHECK(t > 1600000000);
    struct tm *tm = gmtime(&t); CHECK(tm && tm->tm_year >= 120 && tm->tm_mon >= 0 && tm->tm_mon < 12 && tm->tm_mday >= 1);
    time_t t2 = 951782400;                                    /* 2000-02-29 00:00:00 UTC */
    tm = gmtime(&t2); CHECK(tm->tm_year == 100 && tm->tm_mon == 1 && tm->tm_mday == 29 && tm->tm_wday == 2 && tm->tm_yday == 59);
    struct tm k = *tm; CHECK(mktime(&k) == t2);
    char b[40]; CHECK(strftime(b, sizeof b, "%Y-%m-%d %H:%M:%S", tm) == 19 && !strcmp(b, "2000-02-29 00:00:00"));
    srand(1); int r1 = rand(); srand(1); CHECK(r1 == rand() && r1 >= 0 && r1 <= RAND_MAX);
    CHECK(getenv("LIBCTEST_SURELY_NOT_SET") == NULL && system("rem") == 0);      /* see posixtest for the shell/environment details */
    end();
}

int main(int argc, char **argv) {
    printf("libctest: Nova C library self-test\n");
    for (int i = 0; i < argc; i++) printf("  argv[%d] = \"%s\"\n", i, argv[i]);
    test_printf();
    test_sscanf();
    test_strtol();
    test_sort();
    test_string();
    test_math();
    test_malloc();
    test_files();
    test_misc(argc, argv);
    printf("\n%d checks, %d failed: %s\n", checks, failed, failed ? "FAIL" : "ALL PASS");
    return failed ? 1 : 0;
}
