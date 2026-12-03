#ifndef NOVA_SYS_WAIT_H
#define NOVA_SYS_WAIT_H
#include <sys/types.h>
#ifdef __cplusplus
extern "C" {
#endif
/* wait status encoding as on Linux: exited: code << 8; killed by signal: signal number in the low 7 bits */
#define WNOHANG    1
#define WUNTRACED  2
#define WCONTINUED 8
#define WEXITSTATUS(s)   (((s) >> 8) & 0xff)
#define WTERMSIG(s)      ((s) & 0x7f)
#define WSTOPSIG(s)      WEXITSTATUS(s)
#define WIFEXITED(s)     (WTERMSIG(s) == 0)
#define WIFSIGNALED(s)   (((signed char)(((s) & 0x7f) + 1) >> 1) > 0)
#define WIFSTOPPED(s)    (((s) & 0xff) == 0x7f)
#define WIFCONTINUED(s)  ((s) == 0xffff)
#define WCOREDUMP(s)     ((s) & 0x80)
pid_t wait(int *status);
pid_t waitpid(pid_t pid, int *status, int options); /* children are the programs run by vfork+exec, posix_spawn, system, popen */
#ifdef __cplusplus
}
#endif
#endif
