#include "os.h"
#include "fs.h"

File files[MAXFILES];

static UINTN len_(const char *s) { UINTN n = 0; while (s[n]) n++; return n; }
static int   eq_(const char *a, const char *b) { while (*a && *a == *b) a++, b++; return *a == *b; }

File *fs_find(const char *name) {
    for (int i = 0; i < MAXFILES; i++) if (files[i].used && eq_(files[i].name, name)) return &files[i];
    return NULL;
}

File *fs_create(const char *name) {
    File *f = fs_find(name);
    if (f) return f;
    if (!name[0] || len_(name) >= sizeof files[0].name) return NULL;
    for (int i = 0; i < MAXFILES; i++) if (!files[i].used) {
        f = &files[i]; f->used = 1; f->len = 0; f->data[0] = 0;
        for (UINTN k = 0; (f->name[k] = name[k]); k++) {}
        return f;
    }
    return NULL;
}

void fs_put(File *f, const char *text) {
    UINTN n = len_(text);
    if (f->len + n > FILESZ) { puts_("file full\n"); return; }
    for (UINTN i = 0; i < n; i++) f->data[f->len + i] = text[i];
    f->len += n; f->data[f->len] = 0;
}

void fs_remove(File *f) {
    char n[24]; UINTN k = 0;
    for (; f->name[k] && k < 23; k++) n[k] = f->name[k];
    n[k] = 0;
    f->used = 0;
    disk_delete(n);
}
