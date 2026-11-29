/*
 * The file side of logging: the /nova.log sink and the nova.ini keys.
 *
 * Entries are appended to /nova.log at safe flush points (after every shell command, when a program exits, on an error or
 * critical entry, at `log save`, before leaving the desktop) - never from a firmware callback and never once per message:
 * one flush opens the file once, formats every pending entry at or above the file threshold into a 4 KiB buffer and writes
 * the buffer in as few calls as possible. At boot the previous log is copied to /nova.log.1 and a fresh one is started;
 * when the file grows past LOG_MAX it is rotated the same way. A write error switches the file sink off (one error entry
 * says so) until `log save` tries again, so a full or read-only disk can never make logging loop.
 * The /nova.log file is written through the firmware's file protocol directly (like disk.c), not through the RAM store;
 * disk_rescan() picks it up so `type nova.log` works.
 */
#include "os.h"
#include "fs.h"
#include "klog.h"
#include "efi_file.h"
#include "logfile.h"

#define LOG_MAX  200000                        /* rotate beyond this many bytes (fits the RAM store's file limit) */
#define LOG_NAME "nova.log"
#define LOG_OLD  "nova.log.1"
#define INI      "nova.ini"

static u64  file_cursor;                       /* next sequence number to consider */
static UINTN file_bytes;                       /* size of /nova.log as far as we know */
static int  failed;                            /* file sink off after a write error */
static int  active;                            /* logfile_init() ran */
static int  last_written;                      /* entries written by the latest flush */
static char obuf[4096];
static UINTN on;

static EFI_FILE *open_name(const char *name, u64 mode) {
    CHAR16 w[PATHMAX + 2]; EFI_FILE *h = NULL, *r = disk_root();
    if (!r || !disk_widen(name, w) || r->Open(r, &h, w, mode, 0)) return NULL;
    return h;
}

static void remove_file(const char *name) { EFI_FILE *h = open_name(name, FILE_READ | FILE_WRITE); if (h) h->Delete(h); }

/* Copy the current log to LOG_OLD and delete it (the firmware's file protocol has no rename in our minimal table). */
static void rotate(void) {
    EFI_FILE *in = open_name(LOG_NAME, FILE_READ);
    if (!in) { file_bytes = 0; return; }
    remove_file(LOG_OLD);
    EFI_FILE *out = open_name(LOG_OLD, FILE_READ | FILE_WRITE | FILE_CREATE);
    int ok = out != NULL;
    static char chunk[4096];
    while (ok) {
        UINTN n = sizeof chunk;
        if (in->Read(in, &n, chunk) || n == 0) break;
        UINTN w = n;
        if (out->Write(out, &w, chunk) || w != n) ok = 0;
    }
    if (out) out->Close(out);
    in->Close(in);
    if (ok) { remove_file(LOG_NAME); file_bytes = 0; klog_info(KF_DISK, "previous log moved to /%s", LOG_OLD); }
    else klog_warn(KF_DISK, "could not rotate /%s: appending to it", LOG_NAME);
}

static u64 added_end;                          /* entries up to this sequence number are in obuf or already written */
static u64 durable;                            /* entries up to this sequence number are safely on the disk */

static int write_out(EFI_FILE *h) {
    if (!on) return 1;
    UINTN n = on, want = on;
    on = 0;
    if (h->Write(h, &n, obuf) || n != want) return 0;
    file_bytes += n;
    durable = added_end;
    return 1;
}

/* Add one complete line; the buffer is written first when the line would not fit, so a write never splits an entry. */
static void add_line(EFI_FILE *h, const char *s, int len, u64 end_seq, int *ok) {
    if (!*ok) return;
    if (on + (UINTN)len > sizeof obuf) *ok = write_out(h);
    if (!*ok) return;
    for (int i = 0; i < len; i++) obuf[on++] = s[i];
    added_end = end_seq;
}

/* Append every pending entry at or above the file threshold. Runs only at a safe point (klog_flush). On a write error the
 * cursor goes back to what is really on the disk, so a later `log save` loses and duplicates nothing. */
static void sink_flush(void) {
    KLogEntry e[8]; char line[KLOG_TEXT + 40];
    int ok = 1, written = 0; u64 total = klog_total();
    last_written = 0;
    if (!active || failed || !disk_root() || file_cursor >= total) return;
    if (file_bytes > LOG_MAX) rotate();
    EFI_FILE *h = open_name(LOG_NAME, FILE_READ | FILE_WRITE | FILE_CREATE);
    if (!h) { failed = 1; klog_err(KF_DISK, "cannot open /%s: file logging off (log save retries)", LOG_NAME); return; }
    h->SetPosition(h, ~(u64)0);                                      /* end of file */
    on = 0; durable = added_end = file_cursor;
    if (klog_oldest() > file_cursor) {                               /* entries were overwritten before they reached the disk */
        int n = klog_fmt(line, sizeof line, "-- %u log entries lost before they were written --\n", (unsigned)(klog_oldest() - file_cursor));
        file_cursor = klog_oldest();
        add_line(h, line, n, file_cursor, &ok);
    }
    int lim = klog_get_level(KLOG_FILE);
    while (ok && file_cursor < total) {
        u64 from = file_cursor;
        int got = klog_read(from, e, 8, &file_cursor);
        for (int i = 0; i < got && ok; i++) {
            if (e[i].lvl > lim) { added_end = e[i].seq + 1; continue; }
            int n = klog_format_line(&e[i], line, sizeof line - 1);
            line[n++] = '\n';
            add_line(h, line, n, e[i].seq + 1, &ok);
            written++;
        }
        if (ok) added_end = file_cursor;                             /* skipped (overwritten) slots count as handled */
    }
    if (ok) ok = write_out(h);
    h->Close(h);
    if (!ok) {
        file_cursor = durable; failed = 1;
        klog_err(KF_DISK, "write to /%s failed: file logging off (log save retries)", LOG_NAME);
        return;
    }
    last_written = written;
}

/* ---- nova.ini ---- */
static void load_config(void) {
    File *f = fs_find(INI);
    if (f && !f->isdir && !f->big) klog_config_apply(f->data, f->len);
}

int logfile_save_config(void) {
    static char out[2048];
    File *old = fs_find(INI);
    UINTN n = klog_config_rewrite(old && !old->isdir && !old->big ? old->data : "", old && !old->isdir && !old->big ? old->len : 0, out, sizeof out);
    File *f = fs_create(INI);
    if (!f || f->big || !fs_reserve(f, n)) return 0;
    for (UINTN i = 0; i < n; i++) f->data[i] = out[i];
    f->len = n; f->data[n] = 0;
    return disk_save(f);
}

/* Boot: read the settings, move the previous log aside, install the sink and write what boot already logged. */
void logfile_init(void) {
    load_config();
    active = 1; failed = 0; file_cursor = 0; file_bytes = 0;
    klog_set_sink(sink_flush);
    rotate();
    klog_flush();
}

int logfile_save(void) {
    if (!active) return -1;
    failed = 0; last_written = 0;
    klog_flush();
    return failed ? -1 : last_written;
}

int logfile_failed(void) { return failed; }
