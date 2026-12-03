/* Private declarations shared by the library's translation units. */
#ifndef NOVA_LIBC_INTERNAL_H
#define NOVA_LIBC_INTERNAL_H
#include <stddef.h>
#include <stdarg.h>
#include <stdint.h>

/* printf engine (printf.c): formats into chunks handed to `out`; returns the total length produced. */
typedef void (*nova_out_fn)(void *ctx, const char *s, size_t n);
int __nova_vformat(nova_out_fn out, void *ctx, const char *fmt, va_list ap);

/* scanf engine (scanf.c): reads one character at a time from a source; `unget` pushes the last one back. */
typedef struct { int (*get)(void *ctx); void (*unget)(void *ctx, int c); void *ctx; } nova_in;
int __nova_vscan(nova_in *in, const char *fmt, va_list ap);

/* strconv.c */
unsigned long long __nova_strtoull(const char *s, char **end, int base, int *neg, int *overflow);

/* console.c */
void __nova_console_write(const char *s, size_t n);   /* '\n' becomes "\r\n"; bytes are code points 0-255 */
int  __nova_console_getline(char *buf, int max);
int  __nova_console_ready(void);                      /* a key is waiting */
int  __nova_console_getkey(char *out, int block);    /* one raw key as 1-3 bytes; 0 if none and !block */
extern unsigned __nova_tty_lflag;                     /* uefi_fs.c: ICANON/ECHO as set by tcsetattr */      /* echoing line editor; returns the length incl. '\n', 0 on Ctrl-D */

/* time.c: seconds since 1970 for an EFI_TIME (treated as UTC) */
long long __nova_efi_time(const void *efi_time);
unsigned long long __nova_t0(void);                   /* nova_ticks_ms() at program start */

/* svc.c */
void __nova_start_context(void);                     /* crt0: cwd and environment from the kernel */

/* exit.c */
void __nova_fclose_all(void);                         /* file.c: flush and close every open stream */
void __nova_run_exit(void);                           /* atexit handlers + flush files */
void __nova_stdin_piped(char *data, __SIZE_TYPE__ n);   /* fd.c */
#endif
