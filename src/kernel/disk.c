/*
 * The kernel's disk code: the RAM file store (fs.c) is mirrored to the root of the boot FAT volume. disk_save/mkdir/delete
 * write through; disk_load reads the whole volume at boot; disk_rescan resyncs the store after native programs changed the
 * disk behind the kernel's back (they use the UEFI file protocol directly). Host-tested with a fake volume
 * (tests/host_dos.c --services).
 */
#include "os.h"
#include "fs.h"
#include "efi_file.h"
#include "klog.h"

static EFI_FILE *root;                                 /* the volume's root directory */
void disk_set_root(EFI_FILE *r) { root = r; }
EFI_FILE *disk_root(void) { return root; }

int disk_widen(const char *n, CHAR16 *w) {          /* "a/b" -> L"a\b" */
    UINTN i = 0;
    for (; n[i]; i++) { if (i >= PATHMAX + 1) return 0; w[i] = n[i] == '/' ? '\\' : (u8)n[i]; }
    w[i] = 0; return 1;
}

int disk_save(File *f) {
    CHAR16 w[PATHMAX + 2]; EFI_FILE *h;
    if (f->big) return 0;                                 /* never overwrite a big file with its empty stub */
    if (!root || !disk_widen(f->name, w)) return 0;
    if (root->Open(root, &h, w, FILE_READ | FILE_WRITE, 0) == 0) h->Delete(h);  /* start from empty */
    if (root->Open(root, &h, w, FILE_READ | FILE_WRITE | FILE_CREATE, 0)) { klog_err(KF_DISK, "cannot create /%s on the disk", f->name); return 0; }
    UINTN n = f->len;
    int ok = h->Write(h, &n, f->data) == 0 && n == f->len;
    h->Close(h);
    if (ok) { f->mtime = 1; klog_debug(KF_DISK, "saved /%s (%u bytes)", f->name, (unsigned)f->len); }
    else klog_err(KF_DISK, "write of /%s failed (%u bytes): kept in RAM only", f->name, (unsigned)f->len);
    return ok;
}

int disk_mkdir(const char *abs) {
    CHAR16 w[PATHMAX + 2]; EFI_FILE *h;
    if (!root || !disk_widen(abs, w)) return 0;
    if (root->Open(root, &h, w, FILE_READ | FILE_WRITE | FILE_CREATE, ATTR_DIR)) { klog_err(KF_DISK, "cannot create directory /%s on the disk", abs); return 0; }
    h->Close(h);
    klog_debug(KF_DISK, "created directory /%s", abs);
    { File *d = fs_find_abs(abs); if (d) d->mtime = 1; }
    return 1;
}

void disk_delete(const char *abs) {                    /* file or empty directory */
    CHAR16 w[PATHMAX + 2]; EFI_FILE *h;
    if (!root || !disk_widen(abs, w)) return;
    if (root->Open(root, &h, w, FILE_READ | FILE_WRITE, 0) == 0) { h->Delete(h); klog_debug(KF_DISK, "deleted /%s", abs); }
    else klog_warn(KF_DISK, "cannot delete /%s: not on the disk", abs);
}

static int pathcat(char *out, const char *prefix, const char *name) {
    int n = 0;
    for (; prefix[n]; n++) out[n] = prefix[n];
    if (n) out[n++] = '/';
    for (int k = 0; name[k]; k++) { if (n >= PATHMAX - 1) return 0; out[n++] = name[k]; }
    out[n] = 0; return 1;
}

static u64 time_key(const EFI_TIME *t) {            /* fingerprint of a modification time (not a real timestamp) */
    return ((((((u64)t->Year * 13 + t->Month) * 32 + t->Day) * 24 + t->Hour) * 60 + t->Minute) * 60 + t->Second) + 2;
}
static int  rescan;                                  /* load_dir mode: 1 = bring an existing store up to date */
static u8   seen[MAXFILES];                          /* rescan: entries found on the disk */
static int  n_loaded;                                /* entries (re)read by the current load or rescan */

/* Recursively mirror the boot volume into the RAM store. The firmware's own "EFI" directory is skipped.
 * In rescan mode only new or changed entries are (re)loaded and every entry found is marked in seen[]. */
static void load_dir(EFI_FILE *dir, const char *prefix, int depth) {
    u64 info[96];                                       /* one EFI_FILE_INFO, 8-byte aligned */
    dir->SetPosition(dir, 0);                           /* the root handle is reused: start at the first entry every time */
    for (;;) {
        UINTN sz = sizeof info;
        if (dir->Read(dir, &sz, info) || sz == 0) break;
        EFI_FILE_INFO *fi = (EFI_FILE_INFO *)info;
        if (fi->FileName[0] == '.') continue;
        char name[PATHMAX]; UINTN k = 0; int ok = 1;
        for (; fi->FileName[k]; k++) { if (k >= PATHMAX - 6 || fi->FileName[k] > 127) { ok = 0; break; } name[k] = (char)fi->FileName[k]; }
        name[k] = 0;
        if (!ok) continue;
        if (depth == 0 && (name[0] | 32) == 'e' && (name[1] | 32) == 'f' && (name[2] | 32) == 'i' && !name[3]) continue;
        char path[PATHMAX]; CHAR16 w[PATHMAX + 2]; EFI_FILE *h;
        if (!pathcat(path, prefix, name)) continue;
        int isd = (fi->Attribute & ATTR_DIR) != 0;
        u64 key = time_key(&fi->Modify);
        File *old = rescan ? fs_find_abs(path) : NULL;
        if (old && old->isdir != isd) { fs_drop(old); old = NULL; }          /* a file became a directory or vice versa */
        if (old && !isd && old->big != (fi->FileSize > FILESZ)) { fs_drop(old); old = NULL; }    /* crossed the RAM store size limit */
        if (old) {
            seen[old - files] = 1;
            if (!isd && old->mtime == key && (old->big ? old->disksize : old->len) == (UINTN)fi->FileSize) continue;   /* unchanged */
        }
        if (!disk_widen(path, w) || root->Open(root, &h, w, FILE_READ, 0)) continue;
        if (isd) {
            File *d = fs_create_abs(path, 1);
            if (d) { d->mtime = 1; seen[d - files] = 1; }
            if (d && depth < 12) load_dir(h, path, depth + 1);
        } else {
            if (fi->FileSize > FILESZ) {          /* too big for the RAM store: list it, but never load (or rewrite) it */
                File *b = fs_create_big(path, (UINTN)fi->FileSize);
                if (b) { b->mtime = key; seen[b - files] = 1; klog_debug(KF_DISK, "listed big file /%s (%u bytes, not loaded)", path, (unsigned)fi->FileSize); }
                h->Close(h); continue;
            }
            UINTN want = (UINTN)fi->FileSize;
            File *f = fs_create_abs(path, 0);
            if (f) seen[f - files] = 1;
            if (f && fs_reserve(f, want)) {
                UINTN n = want;
                if (h->Read(h, &n, f->data) == 0) { f->len = n; f->data[n] = 0; f->mtime = key; n_loaded++; klog_debug(KF_DISK, "%s /%s (%u bytes)", old ? "reloaded" : "loaded", path, (unsigned)n); }
                else klog_err(KF_DISK, "read of /%s failed", path);
            }
            else if (f) { klog_warn(KF_DISK, "out of memory loading /%s (%u bytes)", path, (unsigned)want); os_color(0x0E); puts_("note: out of memory loading "); puts_(path); putc16('\n'); os_reset_color(); }
        }
        h->Close(h);
    }
}
void disk_load(void) { if (root) load_dir(root, "", 0); }

/* Resync the RAM store with the disk after programs wrote files directly through UEFI: add what is new on the disk,
 * reload what changed (size or modification time), forget what vanished. Entries that were never on the disk
 * (mtime == 0, RAM-only) are left alone. */
void disk_rescan(void) {
    if (!root || rescan) return;
    for (int i = 0; i < MAXFILES; i++) seen[i] = 0;
    n_loaded = 0;
    rescan = 1;
    load_dir(root, "", 0);
    rescan = 0;
    int any = 0;
    for (int i = 0; i < MAXFILES; i++) if (seen[i]) any = 1;
    int gone = 0;
    if (any) {                                              /* a scan that found nothing is a failed scan: forget nothing */
        for (int i = 0; i < MAXFILES; i++)
            if (files[i].used && !seen[i] && files[i].mtime) { klog_debug(KF_DISK, "forgot /%s (gone from the disk)", files[i].name); fs_drop(&files[i]); gone++; }
    } else klog_warn(KF_DISK, "rescan found nothing on the volume: keeping the file store as it is");
    if (n_loaded || gone) klog_info(KF_DISK, "rescan: %d files read or updated, %d gone", n_loaded, gone);
    else klog_debug(KF_DISK, "rescan: no changes");
    if (fs_cwd()[0] && !fs_find_abs(fs_cwd())) fs_setcwd_abs("");          /* the current directory was removed */
}

