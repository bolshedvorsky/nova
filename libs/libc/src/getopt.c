/*
 * getopt / getopt_long / getopt_long_only with GNU behaviour: arguments are permuted so that options come first
 * (unless optstring starts with '+' or POSIXLY_CORRECT is set); optstring '-' returns non-options as 1; a leading ':'
 * silences messages and reports a missing argument as ':'. Restart by setting optind = 0 (or 1 for a fresh argv).
 */
#include <getopt.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

char *optarg;
int optind = 1, opterr = 1, optopt = '?';

static char *nextchar;                         /* the rest of the short-option cluster being parsed */
static int first_nonopt, last_nonopt;          /* the block of skipped non-options [first, last) */

static void reverse(char **v, int a, int b) { for (; a < b; a++, b--) { char *t = v[a]; v[a] = v[b]; v[b] = t; } }
static void exchange(char **argv) {            /* swap [first,last) with [last,optind): non-options move behind the options */
    reverse(argv, first_nonopt, last_nonopt - 1);
    reverse(argv, last_nonopt, optind - 1);
    reverse(argv, first_nonopt, optind - 1);
    first_nonopt += optind - last_nonopt;
    last_nonopt = optind;
}

#define NONOPTION(a) ((a)[0] != '-' || (a)[1] == 0)

static int getopt_internal(int argc, char *const av[], const char *optstring, const struct option *lo, int *li, int only) {
    char **argv = (char **)av;
    int mode = 0;                              /* 0 permute, 1 posix ('+'), 2 return non-options ('-') */
    if (optstring[0] == '-') { mode = 2; optstring++; }
    else if (optstring[0] == '+') { mode = 1; optstring++; }
    else if (getenv("POSIXLY_CORRECT")) mode = 1;
    int colon = optstring[0] == ':';
    if (colon) optstring++;
    optarg = NULL;
    if (optind == 0) { optind = 1; nextchar = NULL; first_nonopt = last_nonopt = 1; }
    if (!nextchar || !*nextchar) {
        if (last_nonopt > optind) last_nonopt = optind;
        if (first_nonopt > optind) first_nonopt = optind;
        if (mode == 0) {
            if (first_nonopt != last_nonopt && last_nonopt != optind) exchange(argv);
            else if (last_nonopt != optind) first_nonopt = optind;
            while (optind < argc && NONOPTION(argv[optind])) optind++;
            last_nonopt = optind;
        }
        if (optind != argc && !strcmp(argv[optind], "--")) {
            optind++;
            if (first_nonopt != last_nonopt && last_nonopt != optind) exchange(argv);
            else if (first_nonopt == last_nonopt) first_nonopt = optind;
            last_nonopt = argc; optind = argc;
        }
        if (optind == argc) {
            if (first_nonopt != last_nonopt) optind = first_nonopt;
            first_nonopt = last_nonopt = optind;
            return -1;
        }
        if (NONOPTION(argv[optind])) {
            if (mode != 2) return -1;
            optarg = argv[optind++];
            return 1;
        }
        nextchar = argv[optind] + 1;
        int is_long = 0;
        if (lo && nextchar[0] == '-') { nextchar++; is_long = 1; }                 /* "--name" */
        else if (lo && only) {                                                      /* "-name": a long option if one matches */
            size_t nl = strcspn(nextchar, "=");
            int exact = 0;
            for (const struct option *o = lo; o->name; o++) if (!strncmp(o->name, nextchar, nl)) { is_long = 1; if (strlen(o->name) == nl) exact = 1; }
            if (is_long && !exact && nl == 1 && strchr(optstring, nextchar[0])) is_long = 0;      /* "-f" is the short option f, not an abbreviation */
        }
        if (!is_long) goto short_opt;
        /* ---- a long option ---- */
        {
            size_t nl = strcspn(nextchar, "=");
            const struct option *hit = NULL; int idx = -1, ambig = 0, i = 0;
            for (const struct option *o = lo; o->name; o++, i++) {
                if (strncmp(o->name, nextchar, nl)) continue;
                if (strlen(o->name) == nl) { hit = o; idx = i; ambig = 0; break; }       /* exact match wins */
                if (!hit) { hit = o; idx = i; }
                else if (hit->has_arg != o->has_arg || hit->flag != o->flag || hit->val != o->val) ambig = 1;
            }
            if (ambig || !hit) {
                if (opterr && !colon) fprintf(stderr, "%s: %s '%s%s'\n", argv[0], ambig ? "option is ambiguous:" : "unrecognized option",
                                              argv[optind][1] == '-' ? "--" : "-", nextchar);
                nextchar = NULL; optind++; optopt = 0;
                return '?';
            }
            optind++;
            if (nextchar[nl] == '=') {
                if (hit->has_arg) optarg = nextchar + nl + 1;
                else {
                    if (opterr && !colon) fprintf(stderr, "%s: option '--%s' doesn't allow an argument\n", argv[0], hit->name);
                    nextchar = NULL; optopt = hit->val;
                    return '?';
                }
            } else if (hit->has_arg == required_argument) {
                if (optind < argc) optarg = argv[optind++];
                else {
                    if (opterr && !colon) fprintf(stderr, "%s: option '--%s' requires an argument\n", argv[0], hit->name);
                    nextchar = NULL; optopt = hit->val;
                    return colon ? ':' : '?';
                }
            }
            nextchar = NULL;
            if (li) *li = idx;
            if (hit->flag) { *hit->flag = hit->val; return 0; }
            return hit->val;
        }
    }
short_opt:
    {
        char c = *nextchar++;
        const char *p = strchr(optstring, c);
        if (!*nextchar) optind++;
        if (!p || c == ':' || c == ';') {
            if (opterr && !colon) fprintf(stderr, "%s: invalid option -- '%c'\n", argv[0], c);
            optopt = c;
            return '?';
        }
        if (p[1] == ':') {
            if (*nextchar) { optarg = nextchar; optind++; }          /* -ofile */
            else if (p[2] == ':') optarg = NULL;                     /* optional argument, none given */
            else if (optind >= argc) {
                if (opterr && !colon) fprintf(stderr, "%s: option requires an argument -- '%c'\n", argv[0], c);
                optopt = c;
                nextchar = NULL;
                return colon ? ':' : '?';
            } else optarg = argv[optind++];                          /* -o file */
            nextchar = NULL;
        }
        return c;
    }
}

int getopt(int argc, char *const argv[], const char *optstring) { return getopt_internal(argc, argv, optstring, NULL, NULL, 0); }
int getopt_long(int argc, char *const argv[], const char *s, const struct option *lo, int *li) { return getopt_internal(argc, argv, s, lo, li, 0); }
int getopt_long_only(int argc, char *const argv[], const char *s, const struct option *lo, int *li) { return getopt_internal(argc, argv, s, lo, li, 1); }
