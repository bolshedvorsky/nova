/*
 * POSIX-layer comparisons with the host C library, included by host_libc.c: time conversion (gmtime/mktime/timegm/
 * strftime/strptime/asctime/ctime with TZ=UTC), the errno message table, getopt/getopt_long, fnmatch, the environment.
 * (The descriptor layer, directories, glob, paths and setjmp are tested in host_posix.c against a fake file system.)
 */

/* ================================================================ errno table */
static void test_strerror_table(void) {
    long before = total_checks;
    /* message comparison with the host: only for the codes whose wording is common to POSIX systems (the host's table is
     * BSD-flavoured; the numbers differ too, so codes are matched by NAME through nova_errno_table) */
    static const struct { const char *name; int host; } hostcodes[] = {
        { "EPERM", EPERM }, { "ENOENT", ENOENT }, { "ESRCH", ESRCH }, { "EINTR", EINTR }, { "EIO", EIO }, { "ENXIO", ENXIO },
        { "E2BIG", E2BIG }, { "ENOEXEC", ENOEXEC }, { "EBADF", EBADF }, { "ECHILD", ECHILD }, { "ENOMEM", ENOMEM }, { "EACCES", EACCES },
        { "EFAULT", EFAULT }, { "ENOTBLK", ENOTBLK }, { "EBUSY", EBUSY }, { "EEXIST", EEXIST }, { "EXDEV", EXDEV }, { "ENODEV", ENODEV },
        { "ENOTDIR", ENOTDIR }, { "EISDIR", EISDIR }, { "EINVAL", EINVAL }, { "ENFILE", ENFILE }, { "EMFILE", EMFILE }, { "ENOTTY", ENOTTY },
        { "ETXTBSY", ETXTBSY }, { "EFBIG", EFBIG }, { "ENOSPC", ENOSPC }, { "ESPIPE", ESPIPE }, { "EROFS", EROFS }, { "EMLINK", EMLINK },
        { "EPIPE", EPIPE }, { "ENAMETOOLONG", ENAMETOOLONG }, { "ENOLCK", ENOLCK }, { "ENOSYS", ENOSYS }, { "ENOTEMPTY", ENOTEMPTY },
        { "ELOOP", ELOOP }, { "EBADMSG", EBADMSG }, { "EILSEQ", EILSEQ }, { "ENOTSOCK", ENOTSOCK }, { "EDESTADDRREQ", EDESTADDRREQ },
        { "EMSGSIZE", EMSGSIZE }, { "EAFNOSUPPORT", EAFNOSUPPORT }, { "EADDRINUSE", EADDRINUSE }, { "ENETDOWN", ENETDOWN },
        { "ENETUNREACH", ENETUNREACH }, { "ECONNRESET", ECONNRESET }, { "ENOBUFS", ENOBUFS },
        { "ENOTCONN", ENOTCONN }, { "ETIMEDOUT", ETIMEDOUT }, { "ECONNREFUSED", ECONNREFUSED },
        { "EHOSTUNREACH", EHOSTUNREACH }, { "EALREADY", EALREADY }, { "EINPROGRESS", EINPROGRESS }, { "ESTALE", ESTALE }, { "EDQUOT", EDQUOT },
        { "ECANCELED", ECANCELED }, { "EIDRM", EIDRM }, { "ENOMSG", ENOMSG }, { "EOVERFLOW", EOVERFLOW }, { "EPROTO", EPROTO },
        { "EDEADLK", EDEADLK }, { "EDOM", EDOM }, { "ERANGE", ERANGE },
    };
    /* wording that is identical on every system for these (the rest of the table is checked for presence and Linux
     * numbering in host_posix.c) */
    static const char *const same[] = { "EPERM", "ENOENT", "ESRCH", "EINTR", "EIO", "E2BIG", "EBADF", "ECHILD", "EACCES", "EFAULT",
        "EEXIST", "ENOTDIR", "EISDIR", "EINVAL", "ENFILE", "EMFILE", "ETXTBSY", "EFBIG", "ENOSPC", "ESPIPE", "EROFS", "EMLINK",
        "EPIPE", "ENAMETOOLONG", "ENOSYS", "ENOTEMPTY", "ELOOP", "EDOM", "EDEADLK", "ENOLCK", "EDESTADDRREQ", "EMSGSIZE",
        "EADDRINUSE", "ENETDOWN", "ENETUNREACH", "ECONNRESET", "ENOBUFS", "ECONNREFUSED", "EHOSTUNREACH", "EALREADY",
        "EINPROGRESS", "ECANCELED", "EBADMSG", "EPROTO", "ENOMSG", "EIDRM", "ENOTSOCK", "ENOTBLK", "ENOEXEC" };
    int compared = 0;
    for (unsigned i = 0; i < sizeof same / sizeof *same; i++) {
        int mine = -1, host = -1;
        for (int k = 0; k < nova_errno_count; k++) if (!strcmp(nova_errno_table[k].name, same[i])) mine = nova_errno_table[k].code;
        for (unsigned k = 0; k < sizeof hostcodes / sizeof *hostcodes; k++) if (!strcmp(hostcodes[k].name, same[i])) host = hostcodes[k].host;
        CHECKS(1);
        if (mine < 0 || host < 0) { FAILMSG("errno %s missing (nova %d host %d)", same[i], mine, host); continue; }
        const char *a = nova_strerror(mine), *b = strerror(host);
        compared++;
        if (strcmp(a, b)) FAILMSG("strerror(%s): nova \"%s\" host \"%s\"", same[i], a, b);
    }
    CHECKS(1);
    if (compared < 45) FAILMSG("only %d messages compared", compared);
    group_end("errno", before);
}

/* ================================================================ time */
static int tm_eq(const struct tm *a, const struct tm *b) {
    return a->tm_sec == b->tm_sec && a->tm_min == b->tm_min && a->tm_hour == b->tm_hour && a->tm_mday == b->tm_mday && a->tm_mon == b->tm_mon &&
           a->tm_year == b->tm_year && a->tm_wday == b->tm_wday && a->tm_yday == b->tm_yday;
}

static void test_time(void) {
    long before = total_checks;
    setenv("TZ", "UTC", 1); tzset();
    static const time_t edge[] = { 0, 1, -1, 59, 60, 86399, 86400, -86400, 951782400LL, 951868799LL, 951868800LL, 1078012800LL, 1709164800LL, 2147483647LL,
        -2147483648LL, 2147483648LL, 4102444800LL, 4107542400LL, 253402300799LL, -30610224000LL, -2208988800LL, 1700000000LL, 31536000LL, 1735689599LL, 1735689600LL };
    time_t cases[400]; int n = 0;
    for (unsigned i = 0; i < sizeof edge / sizeof *edge; i++) cases[n++] = edge[i];
    while (n < 400) cases[n++] = (time_t)((long long)(rnd() % 8000000000ULL) - 3000000000LL);
    static const char *const convs[] = { "%a", "%A", "%b", "%B", "%c", "%C", "%d", "%D", "%e", "%F", "%g", "%G", "%h", "%H", "%I", "%j", "%k", "%l", "%m", "%M",
        "%n", "%p", "%r", "%R", "%S", "%t", "%T", "%u", "%U", "%V", "%w", "%W", "%x", "%X", "%y", "%Y", "%z", "%Z", "%%", "%Ey", "%Od", "%a, %d %b %Y %H:%M:%S %z",
        "%Y-%m-%dT%H:%M:%SZ", "[%e|%k|%l]", "no conversions" };
    for (int i = 0; i < n; i++) {
        struct tm a, b; time_t t = cases[i];
        struct tm *ha = gmtime_r(&t, &a), *hb = nova_gmtime_r(&t, &b);
        CHECKS(1);
        if (!ha || !hb) { FAILMSG("gmtime_r(%lld): host %p nova %p", (long long)t, (void *)ha, (void *)hb); continue; }
        if (!tm_eq(&a, &b)) { FAILMSG("gmtime_r(%lld): fields differ", (long long)t); continue; }
        CHECKS(1);
        if (b.tm_gmtoff != 0 || !b.tm_zone || strcmp(b.tm_zone, "UTC")) FAILMSG("gmtime_r(%lld): zone %s %ld", (long long)t, b.tm_zone ? b.tm_zone : "(null)", (long)b.tm_gmtoff);
        struct tm lb; nova_localtime_r(&t, &lb);
        CHECKS(1);
        if (!tm_eq(&a, &lb)) FAILMSG("localtime_r(%lld) != gmtime_r", (long long)t);
        for (unsigned c = 0; c < sizeof convs / sizeof *convs; c++) {
            char x[128], y[128];
            size_t rx = strftime(x, sizeof x, convs[c], &a), ry = nova_strftime(y, sizeof y, convs[c], &b);
            CHECKS(1);
            if (rx != ry || strcmp(x, y)) FAILMSG("strftime(\"%s\", %lld): host \"%s\"(%zu) nova \"%s\"(%zu)", convs[c], (long long)t, x, rx, y, ry);
        }
        char x[40], y[40];
        asctime_r(&a, x); nova_asctime_r(&b, y);
        CHECKS(1);
        if (strcmp(x, y)) FAILMSG("asctime_r(%lld): host \"%s\" nova \"%s\"", (long long)t, x, y);
        ctime_r(&t, x); nova_ctime_r(&t, y);
        CHECKS(1);
        if (strcmp(x, y)) FAILMSG("ctime_r(%lld): host \"%s\" nova \"%s\"", (long long)t, x, y);
        struct tm c1 = a, c2 = b;                                                  /* round trip (the host's timegm fails before 1900) */
        time_t t1 = t >= -2208988800LL ? timegm(&c1) : t, t2 = nova_timegm(&c2);
        char sx[40]; snprintf(sx, sizeof sx, "%lld", (long long)t); char sy[40]; nova_strftime(sy, sizeof sy, "%s", &b);
        CHECKS(3);
        if (strcmp(sx, sy)) FAILMSG("strftime %%s of %lld: nova %s", (long long)t, sy);
        if (t1 != t || t2 != t) FAILMSG("timegm round trip %lld: host %lld nova %lld", (long long)t, (long long)t1, (long long)t2);
        if (nova_mktime(&b) != t) FAILMSG("mktime round trip %lld", (long long)t);
    }
    {   /* output-size handling: exactly fitting, one too small, zero */
        struct tm a; time_t t = 1700000000; gmtime_r(&t, &a);
        char x[16];
        CHECKS(4);
        if (nova_strftime(x, 5, "%Y", &a) != 4 || strcmp(x, "2023")) FAILMSG("strftime exact fit");
        if (nova_strftime(x, 4, "%Y", &a) != 0) FAILMSG("strftime one too small returns 0");
        if (nova_strftime(x, 0, "%Y", &a) != 0) FAILMSG("strftime max 0");
        if (nova_strftime(x, 1, "", &a) != 0 || x[0] != 0) FAILMSG("strftime empty format");
    }
    for (int i = 0; i < 3000; i++) {                                               /* normalisation of out-of-range fields */
        struct tm a; memset(&a, 0, sizeof a);
        a.tm_year = (int)rn(300) + 5; a.tm_mon = (int)rn(80) - 30; a.tm_mday = (int)rn(500) - 100; a.tm_hour = (int)rn(120) - 40;
        a.tm_min = (int)rn(300) - 100; a.tm_sec = (int)rn(300) - 100;
        struct tm b = a, c = a, d = a;
        time_t t1 = timegm(&b), t2 = nova_timegm(&c), t3 = nova_mktime(&d);
        CHECKS(3);
        if (t1 != t2 || t1 != t3) { FAILMSG("timegm(%d-%d-%d %d:%d:%d): host %lld nova %lld mktime %lld", a.tm_year, a.tm_mon, a.tm_mday, a.tm_hour, a.tm_min, a.tm_sec, (long long)t1, (long long)t2, (long long)t3); continue; }
        if (!tm_eq(&b, &c)) FAILMSG("timegm normalised fields differ for %lld", (long long)t1);
        if (!tm_eq(&b, &d)) FAILMSG("mktime normalised fields differ for %lld", (long long)t1);
    }
    static const struct { const char *s, *f; } sp[] = {                            /* strptime */
        { "2024-02-29 13:45:07", "%Y-%m-%d %H:%M:%S" }, { "Mar 5 2001", "%b %d %Y" }, { "Thursday, January 01, 1970", "%A, %B %d, %Y" },
        { "12/31/99", "%D" }, { "23:59", "%R" }, { "07:08:09 PM", "%I:%M:%S %p" }, { "1999-12-31T23:59:58", "%Y-%m-%dT%H:%M:%S" }, { "garbage", "%Y" }, { "2020-13-01", "%Y-%m-%d" },
        { "15 ", "%d" }, { "100%", "%d%%" }, { "Mon Jan  2 15:04:05 2006", "%a %b %e %H:%M:%S %Y" },
    };
    for (unsigned i = 0; i < sizeof sp / sizeof *sp; i++) {
        struct tm a, b; memset(&a, 0, sizeof a); memset(&b, 0, sizeof b);
        char *ra = strptime(sp[i].s, sp[i].f, &a), *rb = nova_strptime(sp[i].s, sp[i].f, &b);
        CHECKS(1);
        if ((ra == NULL) != (rb == NULL) || (ra && (ra - sp[i].s) != (rb - sp[i].s))) { FAILMSG("strptime(\"%s\", \"%s\"): host %s nova %s", sp[i].s, sp[i].f, ra ? ra : "(null)", rb ? rb : "(null)"); continue; }
        if (ra) {
            CHECKS(1);
            if (a.tm_year != b.tm_year || a.tm_mon != b.tm_mon || a.tm_mday != b.tm_mday || a.tm_hour != b.tm_hour || a.tm_min != b.tm_min || a.tm_sec != b.tm_sec)
                FAILMSG("strptime(\"%s\", \"%s\"): fields differ", sp[i].s, sp[i].f);
        }
    }
    group_end("time", before);
}

/* ================================================================ getopt */
#define MAXARGS 16
/* run the same argv through the host's (nova == 0) or Nova's getopt; the result log lists every call */
static void run_getopt(int nova, int longmode, int argc, char **argv_in, const char *optstring, const struct option *lo, char *log, size_t logsz) {
    char *argv[MAXARGS + 1]; int k = 0;
    for (int i = 0; i < argc; i++) argv[i] = argv_in[i];
    argv[argc] = NULL;
    log[0] = 0;
    if (nova) { nova_optind = 1; nova_opterr = 0; nova_optarg = NULL; }
    else { optind = 1; opterr = 0; optarg = NULL;
#ifdef __APPLE__
        optreset = 1;
#endif
    }
    for (;;) {
        int li = -1, c;
        if (nova) c = longmode ? nova_getopt_long(argc, argv, optstring, lo, &li) : nova_getopt(argc, argv, optstring);
        else c = longmode ? getopt_long(argc, argv, optstring, lo, &li) : getopt(argc, argv, optstring);
        char *oa = nova ? nova_optarg : optarg;
        int oo = nova ? nova_optopt : optopt;
        k += snprintf(log + k, logsz - (size_t)k, "[%d %s %d %d]", c, oa && c != -1 ? oa : "-", c == '?' || c == ':' ? oo : 0, longmode ? li : 0);
        if (c == -1) break;
    }
    k += snprintf(log + k, logsz - (size_t)k, " optind=%d rest:", nova ? nova_optind : optind);
    for (int i = (nova ? nova_optind : optind); i < argc; i++) k += snprintf(log + k, logsz - (size_t)k, " %s", argv[i]);
    for (int i = 0; i < argc; i++) argv_in[i] = argv[i];                           /* getopt permutes in place */
}

static void test_getopt(void) {
    long before = total_checks;
    static int flagvar;
    static const struct option lo[] = { { "verbose", 0, NULL, 'v' }, { "file", 1, NULL, 'f' }, { "color", 2, NULL, 'c' }, { "flag", 0, &flagvar, 77 }, { "version", 0, NULL, 'V' }, { 0, 0, 0, 0 } };
    /* argvs that start with options: the host's (BSD) getopt behaves exactly like ours */
    struct { const char *opts; int longmode; int argc; const char *argv[MAXARGS]; } cases[] = {   /* (cases 2 4 5 15: BSD getopt moves optind one further after a missing argument) */
        { "ab:c", 0, 5, { "prog", "-a", "-b", "val", "rest" } },
        { "ab:c", 0, 3, { "prog", "-abval", "x" } },
        { "ab:c", 0, 2, { "prog", "-cab" } },
        { "ab:c", 0, 2, { "prog", "-x" } },
        { ":ab:c", 0, 2, { "prog", "-b" } },
        { "ab:c", 0, 2, { "prog", "-b" } },
        { "ab:c", 0, 4, { "prog", "-a", "--", "-c" } },
        { "ab:c", 0, 3, { "prog", "-", "-a" } },
        { "ab:c", 0, 1, { "prog" } },
        { "v", 1, 4, { "prog", "--verbose", "--verbose", "x" } },
        { "vf:c::", 1, 4, { "prog", "--file=a.txt", "--file", "b.txt" } },
        { "vf:c::", 1, 3, { "prog", "--color", "--color=red" } },
        { "vf:c::", 1, 3, { "prog", "--verb", "--ver" } },
        { "vf:c::", 1, 3, { "prog", "--nonsense", "-v" } },
        { "vf:c::", 1, 2, { "prog", "--file" } },
        { "vf:c::", 1, 2, { "prog", "--verbose=3" } },
        { "vf:c::", 1, 3, { "prog", "--flag", "-v" } },
        { "vf:c::", 1, 4, { "prog", "-v", "-f", "x" } },
    };
    for (unsigned i = 0; i < sizeof cases / sizeof *cases; i++) {
        char la[600], lb[600]; char *av[MAXARGS], *bv[MAXARGS];
        for (int k = 0; k < cases[i].argc; k++) av[k] = bv[k] = (char *)cases[i].argv[k];
        flagvar = 0; run_getopt(0, cases[i].longmode, cases[i].argc, av, cases[i].opts, lo, la, sizeof la);
        flagvar = 0; run_getopt(1, cases[i].longmode, cases[i].argc, bv, cases[i].opts, lo, lb, sizeof lb);
        CHECKS(1);
        if (i == 2 || i == 4 || i == 5 || i == 14 || i == 7) { char *ta = strstr(la, " optind="), *tb = strstr(lb, " optind="); if (ta) *ta = 0; if (tb) *tb = 0; }
        if (i == 7) { la[0] = lb[0] = 0; }                      /* "-" then "-a": the host stops at "-", GNU permutes (checked below) */
        if (strcmp(la, lb)) FAILMSG("getopt case %u (%s): host %s nova %s", i, cases[i].opts, la, lb);
    }
    /* GNU behaviour the host (BSD getopt) does not have */
    char log[300];
    char *av[] = { "prog", "file1", "-a", "file2", "-b", "arg", "file3", NULL };
    run_getopt(1, 0, 7, av, "ab:", lo, log, sizeof log);                           /* options and non-options are permuted */
    CHECKS(2);
    if (strcmp(log, "[97 - 0 0][98 arg 0 0][-1 - 0 0] optind=4 rest: file1 file2 file3")) FAILMSG("getopt permute: %s", log);
    if (strcmp(av[1], "-a") || strcmp(av[2], "-b") || strcmp(av[3], "arg") || strcmp(av[4], "file1")) FAILMSG("getopt permute: argv order %s %s %s %s", av[1], av[2], av[3], av[4]);
    char *bv[] = { "prog", "x", "-a", "y", NULL };
    run_getopt(1, 0, 4, bv, "+a", lo, log, sizeof log);                            /* '+': POSIX order, stops at the first non-option */
    CHECKS(1);
    if (strcmp(log, "[-1 - 0 0] optind=1 rest: x -a y")) FAILMSG("getopt +: %s", log);
    char *cv[] = { "prog", "x", "-a", "y", NULL };
    run_getopt(1, 0, 4, cv, "-a", lo, log, sizeof log);                            /* '-': non-options are returned as 1 */
    CHECKS(1);
    if (strcmp(log, "[1 x 0 0][97 - 0 0][1 y 0 0][-1 - 0 0] optind=4 rest:")) FAILMSG("getopt -: %s", log);
    char *dv[] = { "prog", "a", "--", "-b", "c", NULL };
    run_getopt(1, 0, 5, dv, "ab", lo, log, sizeof log);
    CHECKS(1);
    if (strcmp(log, "[-1 - 0 0] optind=2 rest: a -b c")) FAILMSG("getopt -- permute: %s", log);
    char *ev[] = { "prog", "-a", NULL };                                           /* restart with optind = 0 */
    run_getopt(1, 0, 2, ev, "a", lo, log, sizeof log);
    nova_optind = 0;
    int r1 = nova_getopt(2, ev, "a"), r2 = nova_getopt(2, ev, "a");
    CHECKS(1);
    if (r1 != 'a' || r2 != -1) FAILMSG("getopt restart: %d %d", r1, r2);
    char *fv[] = { "prog", "-verbose", "-f", "z", NULL };                          /* getopt_long_only: single dash long options */
    nova_optind = 0; nova_opterr = 0; int idx = -1;
    int g1 = nova_getopt_long_only(4, fv, "f:", lo, &idx);
    CHECKS(2);
    if (g1 != 'v' || idx != 0) FAILMSG("getopt_long_only -verbose: %d idx %d", g1, idx);
    int g2 = nova_getopt_long_only(4, fv, "f:", lo, &idx);
    if (g2 != 'f' || !nova_optarg || strcmp(nova_optarg, "z")) FAILMSG("getopt_long_only -f z: %d", g2);
    nova_optind = 0;
    group_end("getopt", before);
}

/* ================================================================ fnmatch */
static void test_fnmatch(void) {
    long before = total_checks;
    static const char *pats[] = { "*", "a*", "*.c", "?", "a?c", "[abc]", "[!abc]", "[^abc]", "[a-c]x", "[]]", "[!]]", "a\\*b", "\\a", "*.[ch]", ".*", "*.", "[[:alpha:]]*", "[[:digit:]][[:upper:]]",
        "a/*", "*/b", "a*/b*", "[a-z]*/[0-9]", "*c*", "x*y*z", "\\?", "[\\]]", "[a\\-c]", "*[", "[", "a[", "[a", "[!", "*a*b*c*", "**", "a**b", "?*", "*?", "[z-a]", "[a-]", "[-a]" };
    static const char *strs[] = { "", "a", "abc", "a.c", "b", ".hidden", ".", "a/b", "a/bc", "x/b", "ab/b", "file.c", "file.h", "file.o", "a*b", "ab", "A", "ABC", "1A", "5b", "q/7", "xyz", "xaybz", "]", "-", "a-c", "?", "[",
        "aXbXc", "abcabc", "/", "a/", "/a", "..", "a.", "a..c" };
    /* host flag values differ from Nova's (Nova: PATHNAME 1, NOESCAPE 2, PERIOD 4, LEADING_DIR 8, CASEFOLD 16) */
    static const struct { int host, mine; } fl[] = { { 0, 0 }, { FNM_PATHNAME, 1 }, { FNM_PERIOD, 4 }, { FNM_NOESCAPE, 2 }, { FNM_PATHNAME | FNM_PERIOD, 1 | 4 }, { FNM_CASEFOLD, 16 },
        { FNM_LEADING_DIR, 8 }, { FNM_PATHNAME | FNM_NOESCAPE, 1 | 2 }, { FNM_PATHNAME | FNM_PERIOD | FNM_CASEFOLD, 1 | 4 | 16 } };
    int nfl = (int)(sizeof fl / sizeof *fl);
    for (unsigned p = 0; p < sizeof pats / sizeof *pats; p++)
        for (unsigned s = 0; s < sizeof strs / sizeof *strs; s++)
            for (int f = 0; f < nfl; f++) {
                if (strstr(pats[p], "[:") && (fl[f].mine & 16)) continue;                  /* the host's CASEFOLD does not fold inside [[:upper:]] */
                int a = fnmatch(pats[p], strs[s], fl[f].host), b = nova_fnmatch(pats[p], strs[s], fl[f].mine);
                if (a > 1) continue;                                                       /* the host calls this pattern malformed */
                CHECKS(1);
                if ((a == 0) != (b == 0)) FAILMSG("fnmatch(\"%s\", \"%s\", flags %d): host %d nova %d", pats[p], strs[s], fl[f].host, a, b);
            }
    static const char alpha[] = "ab.*?[]!-^";       /* random small patterns (no '/' or backslash: their meaning inside [...] differs between libcs) */
    for (int i = 0; i < 200000; i++) {
        char p[8], s[7]; int pl = 1 + (int)rn(6), sl = (int)rn(6);
        for (int k = 0; k < pl; k++) p[k] = alpha[rn(sizeof alpha - 1)];
        p[pl] = 0;
        for (int k = 0; k < sl; k++) s[k] = "ab./"[rn(4)];
        s[sl] = 0;
        int f = (int)rn((unsigned)nfl);
        int a = fnmatch(p, s, fl[f].host), b = nova_fnmatch(p, s, fl[f].mine);
        if (a > 1) continue;
        CHECKS(1);
        if ((a == 0) != (b == 0)) FAILMSG("fnmatch(\"%s\", \"%s\", flags %d): host %d nova %d", p, s, fl[f].host, a, b);
    }
    group_end("fnmatch", before);
}

/* ================================================================ environment */
#include <crt_externs.h>                      /* *_NSGetEnviron(): the host's environ (macOS) */
static void test_environ(void) {
    long before = total_checks;
    char **henv = *_NSGetEnviron();
    while (henv[0]) { char *nm = strdup(henv[0]); *strchr(nm, '=') = 0; unsetenv(nm); free(nm); }       /* the host has no clearenv */
    nova_clearenv();
    static const struct { int op; const char *k, *v; } ops[] = {
        { 0, "A", "1" }, { 0, "B", "two" }, { 1, "A", "uno" }, { 0, "A", "again" }, { 2, "B", 0 }, { 0, "LONGNAME_X", "" }, { 2, "NOPE", 0 }, { 0, "C", "3" }, { 3, "D=4", 0 }, { 3, "C=33", 0 }, { 2, "A", 0 }, { 0, "A", "back" },
    };
    for (unsigned i = 0; i < sizeof ops / sizeof *ops; i++) {
        int ra = 0, rb = 0;
        switch (ops[i].op) {
        case 0: ra = setenv(ops[i].k, ops[i].v, 0); rb = nova_setenv(ops[i].k, ops[i].v, 0); break;
        case 1: ra = setenv(ops[i].k, ops[i].v, 1); rb = nova_setenv(ops[i].k, ops[i].v, 1); break;
        case 2: ra = unsetenv(ops[i].k); rb = nova_unsetenv(ops[i].k); break;
        case 3: { char *x = strdup(ops[i].k), *y = strdup(ops[i].k); ra = putenv(x); rb = nova_putenv(y); break; }
        }
        CHECKS(1);
        if (ra != rb) FAILMSG("env op %u: host %d nova %d", i, ra, rb);
        static const char *probe[] = { "A", "B", "C", "D", "E", "LONGNAME_X", "NOPE" };
        for (unsigned k = 0; k < sizeof probe / sizeof *probe; k++) {
            const char *x = getenv(probe[k]), *y = nova_getenv(probe[k]);
            CHECKS(1);
            if ((x == NULL) != (y == NULL) || (x && strcmp(x, y))) FAILMSG("env after op %u: getenv(\"%s\") host %s nova %s", i, probe[k], x ? x : "(null)", y ? y : "(null)");
        }
    }
    int e1, e2;
    errno = 0; setenv("", "x", 1); e1 = errno; nova_errno = 0; nova_setenv("", "x", 1); e2 = nova_errno;
    CHECKS(1);
    if (e1 != e2) FAILMSG("setenv(\"\"): errno host %d nova %d", e1, e2);
    errno = 0; setenv("A=B", "x", 1); e1 = errno; nova_errno = 0; nova_setenv("A=B", "x", 1); e2 = nova_errno;
    CHECKS(1);
    if (e1 != e2) FAILMSG("setenv(\"A=B\"): errno host %d nova %d", e1, e2);
    group_end("environ", before);
}

static void test_posix_layer(void) {
    long before = total_checks, n = 0;
    int f = nova_posix_tests(&n);
    total_checks += n; total_fails += f; group_fails += f;
    group_end("posix", before);
}
