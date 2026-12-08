/* See safesave.h. `failed` is about the last file closed, which in G_DoSaveGame is the new save. */
#include <stdio.h>

static int failed;

int nova_save_close(FILE *f) {
    int bad = ferror(f);
    int rc = fclose(f);
    failed = bad || rc;
    return rc;
}

int nova_save_remove(const char *path) { return failed ? 0 : remove(path); }

int nova_save_rename(const char *from, const char *to) {
    if (!failed) return rename(from, to);
    printf("doom: could not write the saved game (disk full?); %s is unchanged\n", to);
    remove(from);
    return -1;
}
