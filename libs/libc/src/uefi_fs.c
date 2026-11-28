/*
 * The real backend of the POSIX layer (posix.h): the firmware's simple file system protocol for files and
 * directories (first FAT volume, '/'-separated absolute paths, UTF-8 <-> UCS-2), and the text console for fds 0/1/2.
 * Limits of UEFI show through: no permissions, no links, one timestamp, truncation by SetInfo(FileSize), rename by
 * SetInfo(FileName) (needs firmware support).
 */
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>
#include <termios.h>
#include <unistd.h>
#include <nova/uefi.h>
#include "internal.h"
#include "posix.h"

#define WMAX 262                        /* UCS-2 path buffer: up to 260 characters */
#define E(n) (0x8000000000000000ULL | (n))

static EFI_FILE *root;

static int map_error(EFI_STATUS s) {
    switch (s) {
    case 1: return EACCES;              /* WARN_DELETE_FAILURE */
    case E(2): return EINVAL;           /* INVALID_PARAMETER */
    case E(3): return ENOSYS;           /* UNSUPPORTED */
    case E(5): return ERANGE;           /* BUFFER_TOO_SMALL */
    case E(6): return EAGAIN;           /* NOT_READY */
    case E(8): return EROFS;            /* WRITE_PROTECTED */
    case E(9): return ENOMEM;           /* OUT_OF_RESOURCES */
    case E(11): return ENOSPC;          /* VOLUME_FULL */
    case E(12): return ENODEV;          /* NO_MEDIA */
    case E(14): return ENOENT;          /* NOT_FOUND */
    case E(15): return EACCES;          /* ACCESS_DENIED */
    case E(18): return ETIMEDOUT;       /* TIMEOUT */
    case E(26): return EACCES;          /* SECURITY_VIOLATION */
    default: return EIO;
    }
}

static EFI_FILE *volume(void) {
    if (!root) {
        EFI_SFS *sfs = NULL;
        if (((EFI_STATUS (*)(const EFI_GUID *, void *, void **))nova_st->bs->fn[BS_LOCATE_PROTOCOL])(&NOVA_SFS_GUID, NULL, (void **)&sfs) || !sfs
            || sfs->OpenVolume(sfs, &root)) root = NULL;
    }
    return root;
}

/* "/a/b" (UTF-8) -> L"a\\b" ; the root is L"\\". Returns the length, or -1 if it does not fit. */
static int make_path(const char *path, u16 *w) {
    int i = 0;
    while (*path == '/') path++;
    for (const unsigned char *p = (const unsigned char *)path; *p; ) {
        if (i >= WMAX - 2) return -1;
        unsigned c = *p++;
        if (c < 0x80) w[i++] = c == '/' ? '\\' : (u16)c;
        else if (c >= 0xE0 && p[0] && p[1]) { w[i++] = (u16)(((c & 15) << 12) | ((p[0] & 63) << 6) | (p[1] & 63)); p += 2; }
        else if (c >= 0xC0 && p[0]) { w[i++] = (u16)(((c & 31) << 6) | (p[0] & 63)); p++; }
        else w[i++] = '?';
    }
    if (i == 0) w[i++] = '\\';
    w[i] = 0;
    return i;
}
static void to_utf8(const u16 *w, char *out, size_t max) {
    size_t n = 0;
    for (; *w; w++) {
        u16 c = *w;
        if (c < 0x80) { if (n + 1 >= max) break; out[n++] = (char)c; }
        else if (c < 0x800) { if (n + 2 >= max) break; out[n++] = (char)(0xC0 | c >> 6); out[n++] = (char)(0x80 | (c & 63)); }
        else { if (n + 3 >= max) break; out[n++] = (char)(0xE0 | c >> 12); out[n++] = (char)(0x80 | ((c >> 6) & 63)); out[n++] = (char)(0x80 | (c & 63)); }
    }
    out[n] = 0;
}

static int open_path(const char *path, u64 mode, u64 attr, EFI_FILE **h, int *err) {
    u16 w[WMAX];
    EFI_FILE *r = volume();
    *h = NULL;
    if (!r) { *err = ENODEV; return -1; }
    if (make_path(path, w) < 0) { *err = ENAMETOOLONG; return -1; }
    EFI_STATUS s = r->Open(r, h, w, mode, attr);
    if (s || !*h) { *err = map_error(s); return -1; }
    return 0;
}
static EFI_FILE_INFO *get_info(EFI_FILE *h, u64 *buf) {         /* buf: 96 u64 = 768 bytes */
    u64 sz = 768;
    return h->GetInfo(h, &NOVA_FILE_INFO_GUID, &sz, buf) ? NULL : (EFI_FILE_INFO *)buf;
}

/* ------------------------------------------------------------------ backend: files */
static int u_truncate(void *h, long long len);
static int u_open(const char *path, int oflags, void **hp, int *isdir) {
    EFI_FILE *h; int err = 0; u64 info[96];
    int acc = oflags & O_ACCMODE;
    u64 mode = EFI_FILE_MODE_READ | (acc != O_RDONLY ? EFI_FILE_MODE_WRITE : 0);
    if (open_path(path, mode, 0, &h, &err) < 0) {
        if (err == EACCES && acc != O_RDONLY && open_path(path, EFI_FILE_MODE_READ, 0, &h, &err) == 0) {   /* a directory? */
            EFI_FILE_INFO *fi = get_info(h, info);
            int d = fi && (fi->Attribute & EFI_FILE_DIRECTORY);
            h->Close(h);
            return d ? -EISDIR : -EACCES;
        }
        if (err != ENOENT || !(oflags & O_CREAT)) return -err;
        if (open_path(path, EFI_FILE_MODE_READ | EFI_FILE_MODE_WRITE | EFI_FILE_MODE_CREATE, 0, &h, &err) < 0) return -err;
        *hp = h; *isdir = 0;
        return 0;
    }
    if ((oflags & O_CREAT) && (oflags & O_EXCL)) { h->Close(h); return -EEXIST; }
    EFI_FILE_INFO *fi = get_info(h, info);
    *isdir = fi && (fi->Attribute & EFI_FILE_DIRECTORY) != 0;
    if ((oflags & O_TRUNC) && acc != O_RDONLY && !*isdir && fi && fi->FileSize && u_truncate(h, 0) < 0) {
        /* the firmware cannot shrink a file through SetInfo: delete it and create it afresh (as the old fopen("w") did) */
        if (h->Delete(h)) return -EACCES;
        if (open_path(path, EFI_FILE_MODE_READ | EFI_FILE_MODE_WRITE | EFI_FILE_MODE_CREATE, 0, &h, &err) < 0) return -err;
    }
    *hp = h;
    return 0;
}
static int u_close(void *h) { EFI_FILE *f = h; f->Close(f); return 0; }
static long long u_read(void *h, void *buf, size_t n) {
    EFI_FILE *f = h; u64 got = n;
    if (f->Read(f, &got, buf)) return -EIO;
    return (long long)got;
}
static long long u_write(void *h, const void *buf, size_t n) {
    EFI_FILE *f = h; u64 w = n;
    EFI_STATUS s = f->Write(f, &w, (void *)buf);
    if (s) return -map_error(s);
    return w < n && w == 0 ? -ENOSPC : (long long)w;
}
static long long u_seek(void *h, long long off, int whence) {
    EFI_FILE *f = h; u64 pos = 0, end = 0;
    if (whence == SEEK_CUR) f->GetPosition(f, &pos);
    else if (whence == SEEK_END) { f->SetPosition(f, ~0ULL); f->GetPosition(f, &end); pos = end; }
    long long t = (long long)pos + off;
    if (t < 0) return -EINVAL;
    if (f->SetPosition(f, (u64)t)) return -EIO;
    return t;
}
static int u_sync(void *h) { EFI_FILE *f = h; f->Flush(f); return 0; }
static int u_truncate(void *h, long long len) {
    EFI_FILE *f = h; u64 info[96];
    EFI_FILE_INFO *fi = get_info(f, info);
    if (!fi) return -EIO;
    u64 pos = 0; f->GetPosition(f, &pos);
    u64 old = fi->FileSize;
    if ((u64)len == old) return 0;
    fi->FileSize = (u64)len;
    EFI_STATUS s = f->SetInfo(f, &NOVA_FILE_INFO_GUID, fi->Size, fi);
    if (s && (u64)len > old) {                                   /* firmware without size changes in SetInfo: extend by writing zeros */
        static const u8 zeros[512];
        f->SetPosition(f, ~0ULL);
        for (u64 left = (u64)len - old; left; ) {
            u64 n = left < sizeof zeros ? left : sizeof zeros;
            if (f->Write(f, &n, (void *)zeros) || !n) { s = E(11); break; }
            left -= n; s = 0;
        }
    }
    if (s) return -map_error(s);
    f->SetPosition(f, pos);
    return 0;
}
static void fill(const EFI_FILE_INFO *fi, struct nova_fsstat *st) {
    st->isdir = (fi->Attribute & EFI_FILE_DIRECTORY) != 0;
    st->size = fi->FileSize;
    st->mtime = __nova_efi_time(&fi->Modify);
}
static int u_fstat(void *h, struct nova_fsstat *st) {
    u64 info[96]; EFI_FILE_INFO *fi = get_info(h, info);
    if (!fi) return -EIO;
    fill(fi, st);
    return 0;
}
static int u_stat(const char *path, struct nova_fsstat *st) {
    EFI_FILE *h; int err = 0;
    if (open_path(path, EFI_FILE_MODE_READ, 0, &h, &err) < 0) return -err;
    int rc = u_fstat(h, st);
    h->Close(h);
    return rc;
}
static int u_mkdir(const char *path) {
    EFI_FILE *h; int err = 0;
    if (open_path(path, EFI_FILE_MODE_READ, 0, &h, &err) == 0) { h->Close(h); return -EEXIST; }
    if (err != ENOENT) return -err;
    char par[PATH_MAX]; size_t l = strlen(path);                  /* the parent must exist: ENOENT otherwise (the firmware would say so too) */
    if (l >= sizeof par) return -ENAMETOOLONG;
    memcpy(par, path, l + 1);
    char *sl = strrchr(par, '/');
    if (sl && sl != par) {
        *sl = 0;
        if (open_path(par, EFI_FILE_MODE_READ, 0, &h, &err) < 0) return -err;
        u64 info[96]; EFI_FILE_INFO *fi = get_info(h, info);
        int isd = fi && (fi->Attribute & EFI_FILE_DIRECTORY);
        h->Close(h);
        if (!isd) return -ENOTDIR;
    }
    if (open_path(path, EFI_FILE_MODE_READ | EFI_FILE_MODE_WRITE | EFI_FILE_MODE_CREATE, EFI_FILE_DIRECTORY, &h, &err) < 0) return -err;
    h->Close(h);
    return 0;
}
static int delete_path(const char *path, int want_dir) {
    EFI_FILE *h; int err = 0; u64 info[96];
    if (open_path(path, EFI_FILE_MODE_READ | EFI_FILE_MODE_WRITE, 0, &h, &err) < 0) {
        if (err == EACCES && open_path(path, EFI_FILE_MODE_READ, 0, &h, &err) == 0) {       /* read-only volume or a directory */
            EFI_FILE_INFO *fi = get_info(h, info);
            int d = fi && (fi->Attribute & EFI_FILE_DIRECTORY);
            h->Close(h);
            return want_dir ? (d ? -EACCES : -ENOTDIR) : (d ? -EISDIR : -EACCES);
        }
        return -err;
    }
    EFI_FILE_INFO *fi = get_info(h, info);
    int isd = fi && (fi->Attribute & EFI_FILE_DIRECTORY);
    if (isd != want_dir) { h->Close(h); return want_dir ? -ENOTDIR : -EISDIR; }
    if (isd) {                                                                               /* must be empty */
        for (;;) {
            u64 buf[96]; u64 sz = sizeof buf;
            if (h->Read(h, &sz, buf) || sz == 0) break;
            EFI_FILE_INFO *e = (EFI_FILE_INFO *)buf;
            if ((e->FileName[0] == '.' && !e->FileName[1]) || (e->FileName[0] == '.' && e->FileName[1] == '.' && !e->FileName[2])) continue;
            h->Close(h);
            return -ENOTEMPTY;
        }
    }
    if (h->Delete(h)) return -EACCES;                                                        /* (Delete closes the handle) */
    return 0;
}
static int u_unlink(const char *path) { return delete_path(path, 0); }
static int u_rmdir(const char *path) { return delete_path(path, 1); }

static int u_rename(const char *from, const char *to) {
    EFI_FILE *h; int err = 0; u64 info[96]; u16 w[WMAX];
    if (open_path(from, EFI_FILE_MODE_READ | EFI_FILE_MODE_WRITE, 0, &h, &err) < 0) return -err;
    EFI_FILE_INFO *fi = get_info(h, info);
    int n = make_path(to, w);
    if (!fi || n < 0) { h->Close(h); return n < 0 ? -ENAMETOOLONG : -EIO; }
    u16 *name = fi->FileName;                                   /* new name: absolute path from the volume root */
    int k = 0; name[k++] = '\\';
    if (!(n == 1 && w[0] == '\\')) for (int i = 0; i < n; i++) name[k++] = w[i];
    name[k] = 0;
    fi->Size = (u64)((char *)&fi->FileName[k + 1] - (char *)fi);
    EFI_STATUS s = h->SetInfo(h, &NOVA_FILE_INFO_GUID, fi->Size, fi);
    h->Close(h);
    return s ? -map_error(s) : 0;
}

static int u_readdir(void *h, char *name, size_t max, int *isdir) {
    EFI_FILE *d = h;
    for (;;) {
        u64 buf[96]; u64 sz = sizeof buf;
        EFI_STATUS s = d->Read(d, &sz, buf);
        if (s) return -map_error(s);
        if (sz == 0) return 0;
        EFI_FILE_INFO *e = (EFI_FILE_INFO *)buf;
        if (e->FileName[0] == '.' && (!e->FileName[1] || (e->FileName[1] == '.' && !e->FileName[2]))) continue;
        to_utf8(e->FileName, name, max);
        *isdir = (e->Attribute & EFI_FILE_DIRECTORY) != 0;
        return 1;
    }
}
static int u_rewinddir(void *h) { EFI_FILE *d = h; d->SetPosition(d, 0); return 0; }

/* ------------------------------------------------------------------ backend: console */
unsigned __nova_tty_lflag = ICANON | ECHO | ISIG;               /* termios.c: what tcsetattr last set */
static char line[LINE_MAX]; static size_t lpos, llen;
static char keybuf[4]; static int kpos, klen;

static long long c_read(void *buf, size_t n) {
    char *o = buf;
    if (!(__nova_tty_lflag & ICANON)) {                         /* raw: whatever key arrives, no line editing */
        if (kpos >= klen) {
            kpos = 0; klen = __nova_console_getkey(keybuf, 1);
            if ((__nova_tty_lflag & ECHO) && klen == 1) __nova_console_write(keybuf, 1);
        }
        size_t c = 0;
        while (c < n && kpos < klen) o[c++] = keybuf[kpos++];
        return (long long)c;
    }
    if (lpos >= llen) {
        llen = (size_t)__nova_console_getline(line, (int)sizeof line); lpos = 0;
        if (!llen) return 0;                                     /* Ctrl-D */
    }
    size_t c = llen - lpos < n ? llen - lpos : n;
    memcpy(o, line + lpos, c);
    lpos += c;
    return (long long)c;
}
static long long c_write(const void *buf, size_t n) { __nova_console_write(buf, n); return (long long)n; }
static int c_ready(void) { return lpos < llen || kpos < klen || __nova_console_ready(); }

static const nova_backend uefi_be = {
    u_open, u_close, u_read, u_write, u_seek, u_sync, u_truncate, u_fstat, u_stat, u_mkdir, u_unlink, u_rmdir, u_rename,
    u_readdir, u_rewinddir, c_read, c_write, c_ready,
};
const nova_backend *__nova_be = &uefi_be;
