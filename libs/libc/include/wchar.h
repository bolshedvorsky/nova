#ifndef NOVA_WCHAR_H
#define NOVA_WCHAR_H
/*
 * <wchar.h>: wchar_t is 16 bits (UTF-16 code units), the multibyte encoding is always UTF-8. The one-character
 * functions (mbrtowc, wcrtomb) only handle the Basic Multilingual Plane; the string conversions also handle surrogate
 * pairs. There is no wide stdio and no wcsto* number parsing.
 */
#include <stddef.h>
#include <bits/types/mbstate_t.h>
typedef __WINT_TYPE__ wint_t;
#define WEOF ((wint_t)-1)
typedef struct NOVA_FILE FILE;       /* the same type as in <stdio.h>; C++ libraries expect it here */
struct tm;

size_t wcslen(const wchar_t *s);
wchar_t *wcscpy(wchar_t *d, const wchar_t *s);
wchar_t *wcsncpy(wchar_t *d, const wchar_t *s, size_t n);
wchar_t *wcscat(wchar_t *d, const wchar_t *s);
wchar_t *wcsncat(wchar_t *d, const wchar_t *s, size_t n);
int wcscmp(const wchar_t *a, const wchar_t *b);
int wcsncmp(const wchar_t *a, const wchar_t *b, size_t n);
int wcscoll(const wchar_t *a, const wchar_t *b);
size_t wcsxfrm(wchar_t *d, const wchar_t *s, size_t n);
wchar_t *wcschr(const wchar_t *s, wchar_t c);
wchar_t *wcsrchr(const wchar_t *s, wchar_t c);
wchar_t *wcsstr(const wchar_t *s, const wchar_t *what);
wchar_t *wcspbrk(const wchar_t *s, const wchar_t *set);
size_t wcsspn(const wchar_t *s, const wchar_t *set);
size_t wcscspn(const wchar_t *s, const wchar_t *set);
wchar_t *wcstok(wchar_t *s, const wchar_t *delim, wchar_t **save);

wchar_t *wmemchr(const wchar_t *s, wchar_t c, size_t n);
int wmemcmp(const wchar_t *a, const wchar_t *b, size_t n);
wchar_t *wmemcpy(wchar_t *d, const wchar_t *s, size_t n);
wchar_t *wmemmove(wchar_t *d, const wchar_t *s, size_t n);
wchar_t *wmemset(wchar_t *d, wchar_t c, size_t n);

wint_t btowc(int c);
int wctob(wint_t c);
int mbsinit(const mbstate_t *st);
size_t mbrtowc(wchar_t *pwc, const char *s, size_t n, mbstate_t *st);
size_t mbrlen(const char *s, size_t n, mbstate_t *st);
size_t wcrtomb(char *s, wchar_t c, mbstate_t *st);
size_t mbsrtowcs(wchar_t *d, const char **src, size_t len, mbstate_t *st);
size_t wcsrtombs(char *d, const wchar_t **src, size_t len, mbstate_t *st);
#endif
