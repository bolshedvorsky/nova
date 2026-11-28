/*
 * platform_host.c - host (macOS/Linux) implementation of platform.h for tests: scripted input, deterministic clock,
 * and a minimal PNG writer (stored-deflate blocks + CRC32 + Adler32), optionally scaled up.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "app.h"
#include "host.h"

static unsigned now_ms;
static Input cur;

unsigned plat_ms(void) { return now_ms; }
unsigned plat_seed(void) { return 12345u; }
void plat_sleep_ms(unsigned ms) { now_ms += ms; }
void host_set_time(unsigned ms) { now_ms = ms; }
void host_advance(unsigned ms) { now_ms += ms; }
void host_mouse(int x, int y, int b) { cur.mx = x; cur.my = y; cur.buttons = b; }
void host_key(int k) { if (cur.nkeys < MAXKEYS) cur.keys[cur.nkeys++] = k; }
void plat_poll(Input *in) { *in = cur; cur.nkeys = 0; }
void plat_present(const unsigned *fb) { (void)fb; }

static unsigned crc_table[256];
static unsigned crc32(const unsigned char *p, size_t n) {
    if (!crc_table[1]) for (unsigned i = 0; i < 256; i++) { unsigned v = i; for (int k = 0; k < 8; k++) v = v & 1 ? 0xEDB88320u ^ (v >> 1) : v >> 1; crc_table[i] = v; }
    unsigned c = ~0u; while (n--) c = crc_table[(c ^ *p++) & 255] ^ (c >> 8); return ~c;
}
static void be32(unsigned char *p, unsigned v) { p[0] = (unsigned char)(v >> 24); p[1] = (unsigned char)(v >> 16); p[2] = (unsigned char)(v >> 8); p[3] = (unsigned char)v; }
static void chunk(FILE *f, const char *type, const unsigned char *data, unsigned n) {
    unsigned char h[8]; be32(h, n); memcpy(h + 4, type, 4); fwrite(h, 1, 8, f);
    if (n) fwrite(data, 1, n, f);
    unsigned char *buf = malloc(n + 4); memcpy(buf, type, 4); if (n) memcpy(buf + 4, data, n);
    unsigned char t[4]; be32(t, crc32(buf, n + 4)); free(buf); fwrite(t, 1, 4, f);
}

int host_png(const char *path, int sc) {
    int w = SCR_W * sc, h = SCR_H * sc;
    size_t rowlen = (size_t)w * 3 + 1, rawlen = rowlen * (size_t)h;
    unsigned char *raw = malloc(rawlen); if (!raw) return -1;
    for (int y = 0; y < h; y++) {
        unsigned char *r = raw + rowlen * (size_t)y; *r++ = 0;
        for (int x = 0; x < w; x++) { unsigned c = R_fb[(y / sc) * SCR_W + x / sc]; *r++ = (unsigned char)(c >> 16); *r++ = (unsigned char)(c >> 8); *r++ = (unsigned char)c; }
    }
    size_t nblocks = (rawlen + 65534) / 65535, zlen = 2 + rawlen + nblocks * 5 + 4;
    unsigned char *z = malloc(zlen); size_t o = 0; z[o++] = 0x78; z[o++] = 0x01;
    unsigned a = 1, b = 0;
    for (size_t i = 0; i < rawlen; i++) { a = (a + raw[i]) % 65521; b = (b + a) % 65521; }
    for (size_t pos = 0; pos < rawlen; pos += 65535) {
        size_t n = rawlen - pos > 65535 ? 65535 : rawlen - pos;
        z[o++] = pos + n >= rawlen; z[o++] = (unsigned char)n; z[o++] = (unsigned char)(n >> 8); z[o++] = (unsigned char)~n; z[o++] = (unsigned char)(~n >> 8);
        memcpy(z + o, raw + pos, n); o += n;
    }
    be32(z + o, b << 16 | a); o += 4;
    FILE *f = fopen(path, "wb"); if (!f) { free(raw); free(z); return -1; }
    static const unsigned char sig[8] = { 137, 80, 78, 71, 13, 10, 26, 10 }; fwrite(sig, 1, 8, f);
    unsigned char ihdr[13]; be32(ihdr, (unsigned)w); be32(ihdr + 4, (unsigned)h); ihdr[8] = 8; ihdr[9] = 2; ihdr[10] = ihdr[11] = ihdr[12] = 0;
    chunk(f, "IHDR", ihdr, 13); chunk(f, "IDAT", z, (unsigned)o); chunk(f, "IEND", 0, 0);
    fclose(f); free(raw); free(z); return 0;
}
