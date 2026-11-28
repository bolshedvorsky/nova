#ifndef NOVA_LIMITS_H
#define NOVA_LIMITS_H
/* <limits.h>: language limits come from the compiler (this target is LLP64: long is 32 bits), the POSIX ones are Nova's. */
#define CHAR_BIT 8
#define SCHAR_MIN (-128)
#define SCHAR_MAX 127
#define UCHAR_MAX 255
#ifdef __CHAR_UNSIGNED__
#define CHAR_MIN 0
#define CHAR_MAX UCHAR_MAX
#else
#define CHAR_MIN SCHAR_MIN
#define CHAR_MAX SCHAR_MAX
#endif
#define SHRT_MIN (-32767 - 1)
#define SHRT_MAX 32767
#define USHRT_MAX 65535
#define INT_MIN (-2147483647 - 1)
#define INT_MAX 2147483647
#define UINT_MAX 4294967295U
#define LONG_MAX __LONG_MAX__
#define LONG_MIN (-LONG_MAX - 1L)
#define ULONG_MAX (LONG_MAX * 2UL + 1UL)
#define LLONG_MAX __LONG_LONG_MAX__
#define LLONG_MIN (-LLONG_MAX - 1LL)
#define ULLONG_MAX (LLONG_MAX * 2ULL + 1ULL)
#define MB_LEN_MAX 4
#define WORD_BIT 32
#define LONG_BIT (__SIZEOF_LONG__ * 8)
#define SSIZE_MAX LLONG_MAX

/* POSIX runtime limits */
#define PATH_MAX 260              /* the firmware's limit for a path on the FAT volume */
#define NAME_MAX 255
#define PIPE_BUF 4096
#define OPEN_MAX 64               /* file descriptors per program */
#define FOPEN_MAX 64
#define TMP_MAX 238328
#define ARG_MAX 2048              /* the command line is UCS-2 load options, split by crt0 */
#define LINE_MAX 2048
#define HOST_NAME_MAX 64
#define LOGIN_NAME_MAX 32
#define TTY_NAME_MAX 32
#define NGROUPS_MAX 1
#define SYMLINK_MAX 0
#define SYMLOOP_MAX 0
#define IOV_MAX 16
#define CHILD_MAX 32              /* children remembered for wait() */
#define ATEXIT_MAX 32
#define NZERO 20
#define PTHREAD_STACK_MIN 16384
#define _POSIX_ARG_MAX 4096
#define _POSIX_CHILD_MAX 25
#define _POSIX_LINK_MAX 8
#define _POSIX_MAX_CANON 255
#define _POSIX_MAX_INPUT 255
#define _POSIX_NAME_MAX 14
#define _POSIX_NGROUPS_MAX 8
#define _POSIX_OPEN_MAX 20
#define _POSIX_PATH_MAX 256
#define _POSIX_PIPE_BUF 512
#define _POSIX_SSIZE_MAX 32767
#define _POSIX_STREAM_MAX 8
#define _POSIX_TZNAME_MAX 6
#define _POSIX_SYMLINK_MAX 255
#define _POSIX_HOST_NAME_MAX 255
#define _POSIX_LOGIN_NAME_MAX 9
#define _POSIX_TTY_NAME_MAX 9
#endif
