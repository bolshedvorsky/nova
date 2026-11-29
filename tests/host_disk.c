/*
 * Host test of the kernel's disk code (src/kernel/disk.c): load the volume, then resync after a program changed the disk
 * behind the kernel's back. The fake volume behaves like UEFI where it matters: a directory handle keeps its read
 * position (only a new Open, or SetPosition(0), starts at the first entry), directories list "." and ".." (not the
 * root), names are UCS-2 with backslashes. Exit status 0 = all checks passed.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "os.h"
#include "fs.h"
#include "efi_file.h"

/* ---- what disk.c / fs.c need from the rest of the kernel ---- */
void *os_alloc(UINTN n) { return malloc((size_t)n); }
void  os_free(void *p) { free(p); }
void  puts_(const char *s) { printf("%s", s); }
void  putc16(CHAR16 c) { putchar((int)c); }
void  os_color(UINTN a) { (void)a; }
void  os_reset_color(void) {}

/* ---- the fake volume ---- */
#define NN 64
typedef struct { int used, isdir, parent; char name[40]; char *data; size_t len; int sec; } Node;
static Node nodes[NN];                         /* node 0 is the root */
typedef struct { EFI_FILE f; int node; u64 pos; } H;
static int deletes, fail_reads;
static H *new_handle(int node);

static int fn_find(int parent, const char *name) {
    for (int i = 1; i < NN; i++) if (nodes[i].used && nodes[i].parent == parent && !strcasecmp(nodes[i].name, name)) return i;
    return -1;
}
static int fn_add(int parent, const char *name, int isdir, const char *text) {
    for (int i = 1; i < NN; i++) if (!nodes[i].used) {
        Node *n = &nodes[i]; memset(n, 0, sizeof *n);
        n->used = 1; n->isdir = isdir; n->parent = parent; strncpy(n->name, name, 39); n->sec = i;
        if (text) { n->len = strlen(text); n->data = malloc(n->len + 1); memcpy(n->data, text, n->len + 1); }
        return i;
    }
    return -1;
}
static int fn_path(const char *path) {          /* "a/b" from the root: node or -1 */
    char t[128]; strncpy(t, path, 127); t[127] = 0;
    int cur = 0;
    for (char *p = strtok(t, "/"); p; p = strtok(NULL, "/")) { cur = fn_find(cur, p); if (cur < 0) return -1; }
    return cur;
}
static void fn_put(const char *path, const char *text) {      /* create or replace behind the kernel's back */
    char t[128]; strcpy(t, path);
    char *sl = strrchr(t, '/'); int par = 0;
    if (sl) { *sl = 0; par = fn_path(t); sl++; } else sl = t;
    int n = fn_find(par, sl);
    if (n < 0) n = fn_add(par, sl, text == NULL, text);
    else if (text) { free(nodes[n].data); nodes[n].len = strlen(text); nodes[n].data = strdup(text); nodes[n].sec += 100; }
}

static EFI_STATUS Close(EFI_FILE *f) { free(f); return 0; }
static EFI_STATUS Delete(EFI_FILE *f) { H *h = (H *)f; deletes++; nodes[h->node].used = 0; free(f); return 0; }
static EFI_STATUS Read(EFI_FILE *f, UINTN *sz, void *buf) {
    H *h = (H *)f; Node *n = &nodes[h->node];
    if (fail_reads && n->isdir) { *sz = 0; return 0; }
    if (!n->isdir) {
        size_t c = n->len > h->pos ? n->len - (size_t)h->pos : 0; if (c > *sz) c = *sz;
        memcpy(buf, n->data + h->pos, c); h->pos += c; *sz = c; return 0;
    }
    int skip = h->node == 0 ? 0 : 2, idx = 0;
    for (int i = -skip; i < NN; i++) {
        const char *name = NULL; int isdir = 1, len = 0, sec = 0;
        if (i < 0) name = i == -2 ? "." : "..";
        else if (i > 0 && nodes[i].used && nodes[i].parent == h->node) { name = nodes[i].name; isdir = nodes[i].isdir; len = (int)nodes[i].len; sec = nodes[i].sec; }
        if (!name) continue;
        if ((u64)idx++ < h->pos) continue;
        EFI_FILE_INFO *fi = buf; memset(fi, 0, sizeof *fi);
        fi->FileSize = (u64)len; fi->Attribute = isdir ? ATTR_DIR : 0; fi->Modify.Year = 2026; fi->Modify.Second = (u8)(sec % 60);
        size_t k = 0; for (; name[k]; k++) fi->FileName[k] = (u8)name[k]; fi->FileName[k] = 0;
        h->pos++; *sz = 80; return 0;
    }
    *sz = 0; return 0;                                      /* end of the directory */
}
static EFI_STATUS Write(EFI_FILE *f, UINTN *sz, void *buf) { (void)f; (void)sz; (void)buf; return 1; }
static EFI_STATUS GetPosition(EFI_FILE *f, u64 *p) { *p = ((H *)f)->pos; return 0; }
static EFI_STATUS SetPosition(EFI_FILE *f, u64 p) { ((H *)f)->pos = p; return 0; }
static EFI_STATUS Open(EFI_FILE *f, EFI_FILE **out, CHAR16 *w, u64 mode, u64 attrs) {
    (void)f; (void)mode; (void)attrs;
    char p[128]; int k = 0;
    for (; w[k] && k < 126; k++) p[k] = w[k] == '\\' ? '/' : (char)w[k];
    p[k] = 0;
    int n = fn_path(p);
    if (n < 0) return 0x8000000000000000ULL | 14;
    *out = (EFI_FILE *)new_handle(n);
    return 0;
}
static H *new_handle(int node) {
    H *h = calloc(1, sizeof *h);
    h->f.Open = Open; h->f.Close = Close; h->f.Delete = Delete; h->f.Read = Read; h->f.Write = Write; h->f.GetPosition = GetPosition; h->f.SetPosition = SetPosition;
    h->node = node;
    return h;
}

static int fails;
#define CHECK(c) do { if (!(c)) { fails++; printf("FAIL line %d: %s\n", __LINE__, #c); } } while (0)
static int count_used(void) { int n = 0; for (int i = 0; i < MAXFILES; i++) n += files[i].used; return n; }
static int has(const char *p) { File *f = fs_find_abs(p); return f != NULL; }

int main(void) {
    nodes[0].used = 1; nodes[0].isdir = 1;
    fn_add(0, "apps", 1, NULL); fn_put("apps/hello.efi", "MZhello"); fn_put("apps/probe.efi", "MZprobe");
    fn_put("a.txt", "alpha"); fn_add(0, "sub", 1, NULL); fn_put("sub/x.txt", "xx"); fn_add(0, "EFI", 1, NULL); fn_put("EFI/boot.efi", "boot");
    H *root = new_handle(0);
    disk_set_root((EFI_FILE *)root);
    disk_load();                                         /* boot: reads the root handle to its end */
    CHECK(has("apps") && has("apps/hello.efi") && has("a.txt") && has("sub/x.txt") && !has("EFI"));
    int base = count_used();
    CHECK(base == 6);
    disk_rescan(); disk_rescan();                         /* twice in a row, straight after the boot load: nothing may change */
    CHECK(count_used() == base && has("apps/hello.efi") && has("a.txt") && has("sub/x.txt"));
    CHECK(deletes == 0);
    File *a = fs_find_abs("a.txt"); CHECK(a && a->len == 5 && !memcmp(a->data, "alpha", 5));

    /* a program creates a directory with a file, rewrites a file and deletes another, behind the kernel's back */
    fn_add(0, "ptest_d", 1, NULL); fn_put("ptest_d/new.txt", "fresh"); fn_put("a.txt", "alpha-beta");
    nodes[fn_path("sub/x.txt")].used = 0;
    disk_rescan();
    CHECK(has("ptest_d") && fs_find_abs("ptest_d")->isdir && has("ptest_d/new.txt"));
    a = fs_find_abs("a.txt"); CHECK(a && a->len == 10 && !memcmp(a->data, "alpha-beta", 10));
    CHECK(!has("sub/x.txt") && has("sub") && has("apps/hello.efi") && has("apps/probe.efi"));
    CHECK(fs_create("ptest_d/sys.txt") != NULL);          /* the redirect target `echo x > ptest_d/sys.txt` can now be created */
    CHECK(deletes == 0);

    /* same size, other modification time: reloaded too */
    fn_put("a.txt", "ALPHA-BETA"); nodes[fn_path("a.txt")].sec += 1;
    disk_rescan();
    a = fs_find_abs("a.txt"); CHECK(a && !memcmp(a->data, "ALPHA-BETA", 10));

    /* RAM-only entries survive; a vanished directory takes its content with it */
    File *ram = fs_create("ram.txt"); CHECK(ram && ram->mtime == 0);
    nodes[fn_path("ptest_d/new.txt")].used = 0; nodes[fn_path("ptest_d")].used = 0;
    disk_rescan();
    CHECK(has("ram.txt") && !has("ptest_d") && !has("ptest_d/new.txt"));

    /* a scan that reads nothing (failed enumeration) must not wipe the store */
    int before = count_used();
    fail_reads = 1; disk_rescan(); fail_reads = 0;
    CHECK(count_used() == before && has("apps/hello.efi"));
    CHECK(deletes == 0);
    printf("disk: %s\n", fails ? "FAILED" : "OK");
    return fails != 0;
}
