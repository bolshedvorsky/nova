/* Included ahead of the engine's g_game.c only. G_DoSaveGame writes a temporary file, then removes the old save and renames
   the new one over it without looking whether the writing worked: on a full disk the good save was lost. */
#include <stdio.h>
#include <stdlib.h>

int nova_save_close(FILE *f);
int nova_save_remove(const char *path);
int nova_save_rename(const char *from, const char *to);

#define fclose nova_save_close
#define remove nova_save_remove
#define rename nova_save_rename
