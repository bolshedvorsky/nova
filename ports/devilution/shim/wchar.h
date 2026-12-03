#pragma once
#include <stddef.h>
#include <stdarg.h>
#include <stdio.h>
#include <bits/types/mbstate_t.h>
typedef unsigned int wint_t;
#define WEOF ((wint_t)-1)
#define W wchar_t
#define C const wchar_t
struct tm;
#ifdef __cplusplus
extern "C" {
#endif
size_t wcslen(C*); W*wcscpy(W*,C*); W*wcsncpy(W*,C*,size_t); W*wcscat(W*,C*); W*wcsncat(W*,C*,size_t);
int wcscmp(C*,C*); int wcsncmp(C*,C*,size_t); int wcscoll(C*,C*); size_t wcsxfrm(W*,C*,size_t);
W*wcschr(C*,W); W*wcsrchr(C*,W); W*wcsstr(C*,C*); W*wcspbrk(C*,C*); size_t wcscspn(C*,C*); size_t wcsspn(C*,C*); W*wcstok(W*,C*,W**);
W*wmemchr(C*,W,size_t); int wmemcmp(C*,C*,size_t); W*wmemcpy(W*,C*,size_t); W*wmemmove(W*,C*,size_t); W*wmemset(W*,W,size_t);
long wcstol(C*,W**,int); unsigned long wcstoul(C*,W**,int); long long wcstoll(C*,W**,int); unsigned long long wcstoull(C*,W**,int);
double wcstod(C*,W**); float wcstof(C*,W**); long double wcstold(C*,W**);
wint_t btowc(int); int wctob(wint_t); int mbsinit(const mbstate_t*); size_t mbrlen(const char*,size_t,mbstate_t*);
size_t mbrtowc(W*,const char*,size_t,mbstate_t*); size_t wcrtomb(char*,W,mbstate_t*);
size_t mbsrtowcs(W*,const char**,size_t,mbstate_t*); size_t wcsrtombs(char*,C**,size_t,mbstate_t*);
wint_t fgetwc(FILE*); W*fgetws(W*,int,FILE*); wint_t fputwc(W,FILE*); int fputws(C*,FILE*); int fwide(FILE*,int);
wint_t getwc(FILE*); wint_t getwchar(void); wint_t putwc(W,FILE*); wint_t putwchar(W); wint_t ungetwc(wint_t,FILE*);
int fwprintf(FILE*,C*,...); int fwscanf(FILE*,C*,...); int swprintf(W*,size_t,C*,...); int swscanf(C*,C*,...); int wprintf(C*,...); int wscanf(C*,...);
int vfwprintf(FILE*,C*,va_list); int vfwscanf(FILE*,C*,va_list); int vswprintf(W*,size_t,C*,va_list); int vswscanf(C*,C*,va_list); int vwprintf(C*,va_list); int vwscanf(C*,va_list);
size_t wcsftime(W*,size_t,C*,const struct tm*);
#ifdef __cplusplus
}
#endif
#undef W
#undef C
