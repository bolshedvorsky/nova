/*
 * Force-included when libs/libc/src modules are compiled natively for the host test: every public function and
 * variable the modules define becomes nova_<name>, so the test can call both the library under test and the host's
 * own C library and compare them. (malloc/free and the compiler's memcpy/memset calls are not renamed: the host's are
 * used.) The list of names is generated from the modules' own symbol tables (Makefile rule for rename_gen.h), so a new
 * function can never silently collide with the host's.
 */
#ifndef LIBC_RENAME_H
#define LIBC_RENAME_H
#define errno nova_errno
#define sigprocmask nova_sigprocmask     /* setjmp.c calls it; signal.c is not part of the host test, a stub is */
#define stderr nova_stderr               /* getopt.c reports errors on stderr; stdio.c is not part of the host test: stubs */
#define fprintf nova_fprintf
#include "rename_gen.h"
#endif
