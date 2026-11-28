/*
 * Files on the firmware's simple file system (FAT). Paths use '/' or '\\' and are relative to the root of the
 * first volume ("./" and leading slashes are dropped). Streams are buffered (one BUFSIZ buffer shared by
 * reads and writes); fclose/fflush/exit flush them. Modes: r w a, optionally with + and/or b.
 *   r  read an existing file       w  create or truncate        a  create or append
 * Truncation deletes and re-creates the file (the file protocol has no truncate call).
 */
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <limits.h>
#include <unistd.h>
#include <sys/stat.h>
#include "file.h"
#include "internal.h"

#define WMAX 262                       /* UCS-2 path buffer: up to 260 characters */
#define E(n) (0x8000000000000000ULL | (n))
#define NAME_TOO_LONG 0x7fff0001ULL         /* private marker, not a firmware code */

static EFI_FILE *root;
static FILE *open_list;

static int map_error(EFI_STATUS s) {
    if (s == E(14)) return ENOENT;     /* NOT_FOUND */
    if (s == E(8)) return EROFS;       /* WRITE_PROTECTED */
    if (s == E(10)) return ENOSPC;     /* VOLUME_FULL */
    if (s == E(15)) return EACCES;     /* ACCESS_DENIED */
    if (s == E(9)) return ENOMEM;      /* OUT_OF_RESOURCES */
    if (s == E(2)) return EINVAL;      /* INVALID_PARAMETER */
    return EIO;
}

static EFI_FILE *volume(void) {
    if (!root) {
        EFI_SFS *sfs = NULL;
        if (((EFI_STATUS (*)(const EFI_GUID *, void *, void **))nova_st->bs->fn[BS_LOCATE_PROTOCOL])(&NOVA_SFS_GUID, NULL, (void **)&sfs) || !sfs
            || sfs->OpenVolume(sfs, &root)) root = NULL;
    }
    return root;
}

/* "./a/b" -> L"a\\b" ; returns the length or -1 if it does not fit */
static int make_path(const char *path, u16 *w) {
    while (path[0] == '.' && (path[1] == '/' || path[1] == '\\')) path += 2;
    while (*path == '/' || *path == '\\') path++;
    int i = 0;
    for (; path[i]; i++) {
        if (i >= WMAX - 2) return -1;
        w[i] = path[i] == '/' ? '\\' : (u8)path[i];
    }
    if (i == 0) w[i++] = '\\';                                    /* the root itself */
    w[i] = 0;
    return i;
}

static EFI_STATUS open_path(const char *path, u64 mode, u64 attr, EFI_FILE **h) {
    u16 w[WMAX];
    EFI_FILE *r = volume();
    if (!r) return E(14);
    if (make_path(path, w) < 0) return NAME_TOO_LONG;               /* marker: name too long */
    *h = NULL;
    return r->Open(r, h, w, mode, attr);
}
static int set_open_errno(EFI_STATUS s) { errno = s == NAME_TOO_LONG ? ENAMETOOLONG : map_error(s); return -1; }

/* GetInfo into a caller buffer (u64-aligned, 768 bytes) */
static EFI_FILE_INFO *get_info(EFI_FILE *h, u64 *buf) {
    u64 sz = 768;
    return h->GetInfo(h, &NOVA_FILE_INFO_GUID, &sz, buf) ? NULL : (EFI_FILE_INFO *)buf;
}

/* ------------------------------------------------------------------ buffering */
static int flush_w(FILE *f) {
    int rc = 0;
    if (f->bmode != 2) return 0;
    if (f->bpos) {
        if (f->flags & F_APPEND) f->h->SetPosition(f->h, ~0ULL);
        u64 n = f->bpos;
        if (f->h->Write(f->h, &n, f->buf) || n != f->bpos) { f->flags |= F_ERR; errno = EIO; rc = -1; }
    }
    f->bpos = 0; f->bmode = 0;
    return rc;
}
static void drop_r(FILE *f) {
    if (f->bmode != 1) return;
    size_t unread = f->blen - f->bpos;
    if (unread) { u64 pos = 0; f->h->GetPosition(f->h, &pos); f->h->SetPosition(f->h, pos - unread); }
    f->bpos = f->blen = 0; f->bmode = 0;
}
static u64 logical_pos(FILE *f) {
    u64 pos = 0;
    f->h->GetPosition(f->h, &pos);
    if (f->bmode == 1) pos -= f->blen - f->bpos;
    else if (f->bmode == 2) pos += f->bpos;
    if (f->ungot >= 0 && pos) pos--;
    return pos;
}
static u64 file_size(FILE *f) {
    u64 cur = 0, end = 0;
    f->h->GetPosition(f->h, &cur);
    f->h->SetPosition(f->h, ~0ULL); f->h->GetPosition(f->h, &end);
    f->h->SetPosition(f->h, cur);
    return end;
}

size_t __nova_fread(void *p, size_t n, FILE *f) {
    size_t got = 0; unsigned char *o = p;
    if (f->ungot >= 0 && n) { *o++ = (unsigned char)f->ungot; f->ungot = -1; got++; n--; }
    if (f->kind == K_CONOUT || !(f->flags & F_READ)) { f->flags |= F_ERR; errno = EBADF; return got; }
    if (f->kind == K_CONIN) {
        if (!f->buf && !(f->buf = malloc(BUFSIZ))) { f->flags |= F_ERR; return got; }
        while (n) {
            if (f->bpos >= f->blen) {
                f->bpos = 0; f->blen = (size_t)__nova_console_getline((char *)f->buf, BUFSIZ);
                if (!f->blen) { f->flags |= F_EOF; break; }
            }
            *o++ = f->buf[f->bpos++]; got++; n--;
        }
        return got;
    }
    if (f->bmode == 2) flush_w(f);
    if (!f->buf) f->buf = malloc(BUFSIZ);
    while (n) {
        if (f->bmode == 1 && f->bpos < f->blen) {
            size_t t = f->blen - f->bpos; if (t > n) t = n;
            memcpy(o, f->buf + f->bpos, t);
            f->bpos += t; o += t; got += t; n -= t;
            continue;
        }
        f->bmode = 0; f->bpos = f->blen = 0;
        if (!f->buf || n >= BUFSIZ) {                           /* big request: straight into the caller's memory */
            u64 w = n;
            if (f->h->Read(f->h, &w, o)) { f->flags |= F_ERR; errno = EIO; break; }
            o += w; got += w;
            if (w < n) { f->flags |= F_EOF; break; }
            n = 0;
        } else {
            u64 w = BUFSIZ;
            if (f->h->Read(f->h, &w, f->buf)) { f->flags |= F_ERR; errno = EIO; break; }
            if (!w) { f->flags |= F_EOF; break; }
            f->blen = (size_t)w; f->bpos = 0; f->bmode = 1;
        }
    }
    return got;
}

size_t __nova_fwrite(const void *p, size_t n, FILE *f) {
    if (f->kind == K_CONOUT) { __nova_console_write(p, n); return n; }
    if (f->kind == K_CONIN || !(f->flags & F_WRITE)) { f->flags |= F_ERR; errno = EBADF; return 0; }
    if (f->bmode == 1) drop_r(f);
    f->ungot = -1;
    if (!f->buf) f->buf = malloc(BUFSIZ);
    if (!f->buf || n >= BUFSIZ) {                               /* unbuffered / big write */
        if (flush_w(f)) return 0;
        if (f->flags & F_APPEND) f->h->SetPosition(f->h, ~0ULL);
        u64 w = n;
        if (f->h->Write(f->h, &w, (void *)p) || w != n) { f->flags |= F_ERR; errno = EIO; }
        return (size_t)w;
    }
    if (f->bmode == 2 && f->bpos + n > BUFSIZ && flush_w(f)) return 0;
    memcpy(f->buf + f->bpos, p, n);
    f->bpos += n; f->bmode = 2;
    return n;
}

/* ------------------------------------------------------------------ stdio file API */
FILE *fopen(const char *path, const char *mode) {
    int plus = 0, m = mode[0];
    for (const char *q = mode + 1; *q; q++) if (*q == '+') plus = 1;
    if (m != 'r' && m != 'w' && m != 'a') { errno = EINVAL; return NULL; }
    EFI_FILE *h = NULL; EFI_STATUS s;
    if (m == 'r') s = open_path(path, plus ? EFI_FILE_MODE_READ | EFI_FILE_MODE_WRITE : EFI_FILE_MODE_READ, 0, &h);
    else if (m == 'a') s = open_path(path, EFI_FILE_MODE_READ | EFI_FILE_MODE_WRITE | EFI_FILE_MODE_CREATE, 0, &h);
    else {
        s = open_path(path, EFI_FILE_MODE_READ | EFI_FILE_MODE_WRITE, 0, &h);
        if (s == 0 && h) {                                      /* exists: remove it, then create it afresh */
            u64 info[96]; EFI_FILE_INFO *fi = get_info(h, info);
            if (fi && (fi->Attribute & EFI_FILE_DIRECTORY)) { h->Close(h); errno = EISDIR; return NULL; }
            if (h->Delete(h)) { errno = EACCES; return NULL; }
        }
        s = open_path(path, EFI_FILE_MODE_READ | EFI_FILE_MODE_WRITE | EFI_FILE_MODE_CREATE, 0, &h);
    }
    if (s || !h) { set_open_errno(s); return NULL; }
    FILE *f = calloc(1, sizeof *f);
    if (!f) { h->Close(h); errno = ENOMEM; return NULL; }
    f->h = h; f->kind = K_FILE; f->ungot = -1;
    f->flags = (m == 'r' ? F_READ : F_WRITE) | (plus ? F_READ | F_WRITE : 0) | (m == 'a' ? F_APPEND : 0);
    if (m == 'a') h->SetPosition(h, ~0ULL);
    f->next = open_list; open_list = f;
    return f;
}

int fflush(FILE *f) {
    int rc = 0;
    if (!f) { for (FILE *p = open_list; p; p = p->next) if (flush_w(p)) rc = -1; return rc; }
    if (f->kind != K_FILE) return 0;
    rc = flush_w(f);
    if (f->flags & F_WRITE) f->h->Flush(f->h);
    return rc;
}

int fclose(FILE *f) {
    if (!f || f->kind != K_FILE) return EOF;
    int rc = flush_w(f);
    f->h->Close(f->h);
    for (FILE **pp = &open_list; *pp; pp = &(*pp)->next) if (*pp == f) { *pp = f->next; break; }
    free(f->buf); free(f);
    return rc ? EOF : 0;
}

void __nova_fclose_all(void) { while (open_list) fclose(open_list); }

size_t fread(void *p, size_t size, size_t n, FILE *f) {
    if (!f || !size || !n) return 0;
    if (n > (size_t)-1 / size) { n = (size_t)-1 / size; }
    return __nova_fread(p, size * n, f) / size;
}
size_t fwrite(const void *p, size_t size, size_t n, FILE *f) {
    if (!f || !size || !n) return 0;
    if (n > (size_t)-1 / size) { n = (size_t)-1 / size; }
    return __nova_fwrite(p, size * n, f) / size;
}

int fseek(FILE *f, long off, int whence) {
    if (!f || f->kind != K_FILE) { errno = ESPIPE; return -1; }
    long long target;
    if (whence == SEEK_SET) target = off;
    else if (whence == SEEK_CUR) target = (long long)logical_pos(f) + off;
    else if (whence == SEEK_END) { flush_w(f); target = (long long)file_size(f) + off; }
    else { errno = EINVAL; return -1; }
    if (target < 0) { errno = EINVAL; return -1; }
    flush_w(f);
    f->bpos = f->blen = 0; f->bmode = 0; f->ungot = -1; f->flags &= ~F_EOF;
    if (f->h->SetPosition(f->h, (u64)target)) { errno = EIO; return -1; }
    return 0;
}
long ftell(FILE *f) {
    if (!f || f->kind != K_FILE) { errno = ESPIPE; return -1; }
    u64 pos = logical_pos(f);
    return pos > (u64)LONG_MAX ? -1 : (long)pos;
}
void rewind(FILE *f) { fseek(f, 0, SEEK_SET); if (f) f->flags &= ~F_ERR; }
int feof(FILE *f) { return f && (f->flags & F_EOF) ? 1 : 0; }
int ferror(FILE *f) { return f && (f->flags & F_ERR) ? 1 : 0; }
void clearerr(FILE *f) { if (f) f->flags &= ~(F_EOF | F_ERR); }

/* ------------------------------------------------------------------ path operations */
int remove(const char *path) {
    EFI_FILE *h; EFI_STATUS s = open_path(path, EFI_FILE_MODE_READ | EFI_FILE_MODE_WRITE, 0, &h);
    if (s || !h) return set_open_errno(s);
    if (h->Delete(h)) { errno = EACCES; return -1; }
    return 0;
}
int unlink(const char *path) { return remove(path); }

int rename(const char *from, const char *to) {
    EFI_FILE *h; EFI_STATUS s = open_path(from, EFI_FILE_MODE_READ | EFI_FILE_MODE_WRITE, 0, &h);
    if (s || !h) return set_open_errno(s);
    u64 info[96]; EFI_FILE_INFO *fi = get_info(h, info);
    u16 w[WMAX]; int n = make_path(to, w);
    if (!fi || n < 0) { h->Close(h); errno = n < 0 ? ENAMETOOLONG : EIO; return -1; }
    u16 *name = fi->FileName;                                   /* new name: absolute path from the volume root */
    int k = 0; name[k++] = '\\';
    if (!(n == 1 && w[0] == '\\')) for (int i = 0; i < n; i++) name[k++] = w[i];
    name[k] = 0;
    fi->Size = (u64)((char *)&fi->FileName[k + 1] - (char *)fi);
    s = h->SetInfo(h, &NOVA_FILE_INFO_GUID, fi->Size, fi);
    h->Close(h);
    if (s) { errno = map_error(s); return -1; }
    return 0;
}

int mkdir(const char *path, mode_t mode) {
    (void)mode;
    EFI_FILE *h; EFI_STATUS s = open_path(path, EFI_FILE_MODE_READ, 0, &h);
    if (s == 0 && h) { h->Close(h); errno = EEXIST; return -1; }
    s = open_path(path, EFI_FILE_MODE_READ | EFI_FILE_MODE_WRITE | EFI_FILE_MODE_CREATE, EFI_FILE_DIRECTORY, &h);
    if (s || !h) return set_open_errno(s);
    h->Close(h);
    return 0;
}

int stat(const char *path, struct stat *st) {
    EFI_FILE *h; EFI_STATUS s = open_path(path, EFI_FILE_MODE_READ, 0, &h);
    if (s || !h) return set_open_errno(s);
    u64 info[96]; EFI_FILE_INFO *fi = get_info(h, info);
    if (!fi) { h->Close(h); errno = EIO; return -1; }
    st->st_mode = (fi->Attribute & EFI_FILE_DIRECTORY) ? S_IFDIR | 0755 : S_IFREG | 0644;
    st->st_size = (off_t)fi->FileSize;
    st->st_mtime = (time_t)__nova_efi_time(&fi->Modify);
    h->Close(h);
    return 0;
}

int access(const char *path, int mode) {
    (void)mode;
    EFI_FILE *h; EFI_STATUS s = open_path(path, EFI_FILE_MODE_READ, 0, &h);
    if (s || !h) return set_open_errno(s);
    h->Close(h);
    return 0;
}
char *getcwd(char *buf, size_t n) {
    if (n < 2) { errno = ERANGE; return NULL; }
    buf[0] = '/'; buf[1] = 0;
    return buf;
}
