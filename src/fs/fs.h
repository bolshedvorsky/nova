#ifndef FS_H
#define FS_H
#include "os.h"
/*
 * RAM file store with directories, mirrored to the boot FAT volume by the
 * disk_* functions (implemented in kernel.c).
 *
 * Every entry stores its full path in `name`: '/'-separated, no leading slash,
 * "" is the root ("src/a.c"). Names given to fs_find()/fs_create()/... are
 * *user* names: they may be relative ("a.c", "../b", "sub/x") or absolute
 * ("/src/a.c", backslashes accepted) and are resolved against the current directory.
 * The *_abs variants take an already-resolved path.
 */
#define MAXFILES 128
#define FILESZ   4096
#define PATHMAX  48
typedef struct { char name[PATHMAX]; char data[FILESZ + 1]; UINTN len; int used; int isdir; } File;
extern File files[MAXFILES];

/* paths */
int         fs_resolve(const char *in, char *out);   /* user name -> absolute path (case matches stored names); 0 if invalid */
int         fs_resolve_raw(const char *in, char *out); /* same, but keeps the case the user typed */
const char *fs_cwd(void);                            /* current directory ("" = root) */
void        fs_setcwd_abs(const char *abs);          /* no validation: caller knows it exists */
int         fs_chdir(const char *path);              /* 1 ok, 0 if not a directory */
const char *fs_base(const char *abs);                /* last path component */
int         fs_parent_is(const File *f, const char *dirabs);
int         fs_dir_empty(const char *dirabs);

/* lookup / create */
File *fs_find(const char *name);
File *fs_find_abs(const char *abs);
File *fs_create(const char *name);                   /* file; existing one if present; NULL if parent missing/full */
File *fs_create_abs(const char *abs, int isdir);
File *fs_mkdir(const char *name);                    /* also creates it on disk */
void  fs_put(File *f, const char *text);             /* append text */

/* delete / copy / move (files and whole directory trees; all mirrored to disk) */
void  fs_remove(File *f);                            /* a file, or an EMPTY directory */
int   fs_rmdir(File *f);                             /* 1 if removed (must be an empty directory) */
int   fs_copy(const char *srcabs, const char *dstabs);
int   fs_move(const char *srcabs, const char *dstabs);

/* implemented by the kernel's disk driver (stubs in the host tests) */
int   disk_save(File *f);                            /* write a file; 1 on success */
int   disk_mkdir(const char *abs);
void  disk_delete(const char *abs);                  /* file or empty directory */
#endif
