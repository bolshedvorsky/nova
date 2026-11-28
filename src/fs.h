#ifndef FS_H
#define FS_H
#include "os.h"
/* Flat RAM file store, mirrored to the boot disk by disk_save()/disk_delete() (kernel.c). */
#define MAXFILES 64
#define FILESZ   4096
typedef struct { char name[24]; char data[FILESZ + 1]; UINTN len; int used; } File;
extern File files[MAXFILES];

File *fs_find(const char *name);
File *fs_create(const char *name);          /* finds or creates; NULL if full / name too long */
void  fs_put(File *f, const char *text);    /* append text */
void  fs_remove(File *f);                   /* delete from RAM and disk */

int   disk_save(File *f);                   /* 1 on success */
void  disk_delete(const char *name);
#endif
