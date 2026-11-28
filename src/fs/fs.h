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
#define MAXFILES 512
#define FILESZ   (256 * 1024)   /* max bytes per file */
#define PATHMAX  96             /* max path length is PATHMAX-1 */
/* data is heap-allocated for files (NULL for directories) and always NUL-terminated: data[len] == 0. */
/* Files bigger than FILESZ are "big": listed (disksize = real size) but never loaded: len == 0 and data points to a
 * 1-byte stub, so content commands see an empty file. They can be deleted and executed (exec), nothing else. */
/* mtime: 0 = exists only in RAM; otherwise it is on the disk, and the value is a fingerprint of its modification time
 * (1 = "written by the kernel, time unknown") used by disk_rescan() to notice files changed behind the kernel's back. */
typedef struct { char name[PATHMAX]; char *data; UINTN len, cap; int used; int isdir; int big; UINTN disksize; u64 mtime; } File;
#define fs_size(f) ((f)->big ? (f)->disksize : (f)->len)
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
File *fs_create_big(const char *abs, UINTN size);     /* a disk-only entry for a file too big to load */
File *fs_mkdir(const char *name);                    /* also creates it on disk */
void  fs_put(File *f, const char *text);             /* append text */
int   fs_reserve(File *f, UINTN need);               /* make room for `need` bytes (+NUL); 0 if too big / out of memory */

/* delete / copy / move (files and whole directory trees; all mirrored to disk) */
void  fs_drop(File *f);                              /* forget an entry WITHOUT touching the disk (it is already gone there) */
void  fs_remove(File *f);                            /* a file, or an EMPTY directory */
int   fs_rmdir(File *f);                             /* 1 if removed (must be an empty directory) */
int   fs_copy(const char *srcabs, const char *dstabs);
int   fs_move(const char *srcabs, const char *dstabs);

/* implemented by the kernel's disk driver (stubs in the host tests) */
int   disk_save(File *f);                            /* write a file; 1 on success */
int   disk_mkdir(const char *abs);
void  disk_delete(const char *abs);                  /* file or empty directory */
#endif
