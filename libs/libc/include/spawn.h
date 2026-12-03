#ifndef NOVA_SPAWN_H
#define NOVA_SPAWN_H
#include <sys/types.h>
#include <signal.h>
#ifdef __cplusplus
extern "C" {
#endif
/*
 * posix_spawn runs a native program synchronously (there is one process): the call returns after the program has
 * exited, with its status ready for waitpid(). File actions on fds 1 and 2 (dup2/open onto them) are honoured by
 * capturing the program's console output and writing it to that descriptor; actions on fd 0 are accepted but a native
 * program always reads the keyboard.
 */
#define POSIX_SPAWN_SETPGROUP    1
#define POSIX_SPAWN_SETSIGDEF    4
#define POSIX_SPAWN_SETSIGMASK   8
#define POSIX_SPAWN_SETSCHEDPARAM 16
#define POSIX_SPAWN_SETSCHEDULER 32
#define POSIX_SPAWN_USEVFORK     64
#define NOVA_SPAWN_MAXACT 16
typedef struct {
    int n;
    struct { int op; int fd, newfd; int oflag; char path[96]; } a[NOVA_SPAWN_MAXACT];   /* op: 0 close, 1 dup2, 2 open */
} posix_spawn_file_actions_t;
typedef struct { int flags; } posix_spawnattr_t;

int posix_spawn_file_actions_init(posix_spawn_file_actions_t *fa);
int posix_spawn_file_actions_destroy(posix_spawn_file_actions_t *fa);
int posix_spawn_file_actions_addclose(posix_spawn_file_actions_t *fa, int fd);
int posix_spawn_file_actions_adddup2(posix_spawn_file_actions_t *fa, int fd, int newfd);
int posix_spawn_file_actions_addopen(posix_spawn_file_actions_t *fa, int fd, const char *path, int oflag, mode_t mode);
int posix_spawnattr_init(posix_spawnattr_t *a);
int posix_spawnattr_destroy(posix_spawnattr_t *a);
int posix_spawnattr_setflags(posix_spawnattr_t *a, short flags);
int posix_spawnattr_getflags(const posix_spawnattr_t *a, short *flags);
int posix_spawnattr_setsigmask(posix_spawnattr_t *a, const sigset_t *m);
int posix_spawnattr_setsigdefault(posix_spawnattr_t *a, const sigset_t *m);
int posix_spawnattr_setpgroup(posix_spawnattr_t *a, pid_t p);
int posix_spawn(pid_t *pid, const char *path, const posix_spawn_file_actions_t *fa, const posix_spawnattr_t *attr,
                char *const argv[], char *const envp[]);
int posix_spawnp(pid_t *pid, const char *file, const posix_spawn_file_actions_t *fa, const posix_spawnattr_t *attr,
                 char *const argv[], char *const envp[]);
#ifdef __cplusplus
}
#endif
#endif
