/* <wchar.h>, lldiv and the float functions. The library's wchar_t is 16 bits (the host's is 32), so its functions are
 * declared here with uint16_t. */
typedef struct { unsigned char buf[4]; unsigned char n; } nova_mbstate;
typedef struct { long long quot, rem; } nova_lldiv_t;
size_t nova_wcslen(const uint16_t *);
int nova_wcscmp(const uint16_t *, const uint16_t *);
uint16_t *nova_wcsstr(const uint16_t *, const uint16_t *);
uint16_t *nova_wcsrchr(const uint16_t *, uint16_t);
uint16_t *nova_wcstok(uint16_t *, const uint16_t *, uint16_t **);
size_t nova_mbrtowc(uint16_t *, const char *, size_t, nova_mbstate *);
size_t nova_wcrtomb(char *, uint16_t, nova_mbstate *);
size_t nova_mbsrtowcs(uint16_t *, const char **, size_t, nova_mbstate *);
size_t nova_wcsrtombs(char *, const uint16_t **, size_t, nova_mbstate *);
long long nova_wcstoll(const uint16_t *, uint16_t **, int);
double nova_wcstod(const uint16_t *, uint16_t **);
int nova_swprintf(uint16_t *, size_t, const uint16_t *, ...);
nova_lldiv_t nova_lldiv(long long, long long);
float nova_sqrtf(float), nova_floorf(float), nova_nextafterf(float, float);
double nova_nextafter(double, double);

static void test_wchar(void) {
    long before = total_checks;
    /* every code point, as UTF-8 -> UTF-16 -> UTF-8 */
    for (uint32_t v = 1; v <= 0x10FFFF; v++) {
        if (v >= 0xD800 && v <= 0xDFFF) continue;
        char u8[5] = { 0 }, back[8];
        if (v < 0x80) u8[0] = v;
        else if (v < 0x800) { u8[0] = 0xC0 | v >> 6; u8[1] = 0x80 | (v & 63); }
        else if (v < 0x10000) { u8[0] = 0xE0 | v >> 12; u8[1] = 0x80 | (v >> 6 & 63); u8[2] = 0x80 | (v & 63); }
        else { u8[0] = 0xF0 | v >> 18; u8[1] = 0x80 | (v >> 12 & 63); u8[2] = 0x80 | (v >> 6 & 63); u8[3] = 0x80 | (v & 63); }
        uint16_t w[4];
        const char *s = u8; const uint16_t *ws = w;
        size_t units = nova_mbsrtowcs(w, &s, 4, NULL), bytes = nova_wcsrtombs(back, &ws, sizeof back, NULL);
        int ok = units == (v > 0xFFFF ? 2u : 1u) && !s && !ws && bytes == strlen(u8) && !strcmp(back, u8);
        if (ok && v <= 0xFFFF) ok = w[0] == v && nova_wcrtomb(back, w[0], NULL) == strlen(u8) && !memcmp(back, u8, strlen(u8));
        CHECKS(1);
        if (!ok) FAILMSG("utf round trip U+%04X", v);
    }
    static const char *bad[] = { "\x80", "\xC0\xAF", "\xE0\x80\x80", "\xED\xA0\x80", "\xF4\x90\x80\x80", "\xF5\x80", "\xC3(", "\xE2\x82" };
    for (unsigned i = 0; i < sizeof bad / sizeof *bad; i++) {
        const char *s = bad[i]; uint16_t w[8];
        CHECKS(1);
        if (nova_mbsrtowcs(w, &s, 8, NULL) != (size_t)-1 || nova_errno != 84 /* Nova's EILSEQ */) FAILMSG("bad utf-8 #%u accepted", i);
    }
    /* a character arriving one byte at a time; a surrogate pair does not fit mbrtowc */
    nova_mbstate st = { { 0 }, 0 }; uint16_t c = 0;
    CHECKS(4);
    if (nova_mbrtowc(&c, "\xE2", 1, &st) != (size_t)-2 || nova_mbrtowc(&c, "\x82", 1, &st) != (size_t)-2 ||
        nova_mbrtowc(&c, "\xAC", 1, &st) != 1 || c != 0x20AC) FAILMSG("mbrtowc in pieces");
    if (nova_mbrtowc(&c, "\xF0\x9F\x98\x80", 4, &st) != (size_t)-1) FAILMSG("mbrtowc outside the BMP");
    if (nova_mbrtowc(&c, "", 1, &st) != 0 || c != 0) FAILMSG("mbrtowc NUL");
    if (nova_wcrtomb((char[4]){ 0 }, 0xD800, NULL) != (size_t)-1) FAILMSG("wcrtomb lone surrogate");
    /* a short output buffer stops at a whole character */
    static const uint16_t euro[] = { 'a', 0x20AC, 0 };
    const uint16_t *ws = euro; char out[3];
    CHECKS(1); if (nova_wcsrtombs(out, &ws, 3, NULL) != 1 || ws != euro + 1) FAILMSG("wcsrtombs short buffer");
    static const uint16_t hay[] = { 'a', 'b', 'a', 'b', 'c', 0 }, abc[] = { 'a', 'b', 'c', 0 }, none[] = { 0 }, hi[] = { 0xFFFF, 0 };
    CHECKS(5);
    if (nova_wcslen(hay) != 5 || nova_wcsstr(hay, abc) != hay + 2 || nova_wcsstr(hay, none) != hay) FAILMSG("wcslen/wcsstr");
    if (nova_wcsrchr(hay, 'a') != hay + 2 || nova_wcsrchr(hay, 0) != hay + 5) FAILMSG("wcsrchr");
    if (nova_wcscmp(hi, abc) != 1 || nova_wcscmp(abc, abc)) FAILMSG("wcscmp order");
    uint16_t line[] = { ' ', 'x', ' ', 'y', 0 }, sp[] = { ' ', 0 }, *save;
    uint16_t *a = nova_wcstok(line, sp, &save), *b = nova_wcstok(NULL, sp, &save);
    if (a != line + 1 || b != line + 3 || nova_wcstok(NULL, sp, &save)) FAILMSG("wcstok");
    static const uint16_t num[] = { ' ', '-', '1', '2', '3', 0x20AC, 0 }, real[] = { '2', '.', '5', 'x', 0 };
    uint16_t *stop;
    CHECKS(2);
    if (nova_wcstoll(num, &stop, 10) != -123 || stop != num + 5) FAILMSG("wcstoll");
    if (nova_wcstod(real, &stop) != 2.5 || stop != real + 3) FAILMSG("wcstod");
    static const uint16_t fmt[] = { '%', 'd', 0x20AC, '%', 's', 0 };
    uint16_t made[8];
    CHECKS(2);
    if (nova_swprintf(made, 8, fmt, 42, "ok") != 5 || made[1] != '2' || made[2] != 0x20AC || made[4] != 'k' || made[5]) FAILMSG("swprintf");
    if (nova_swprintf(made, 3, fmt, 42, "ok") != -1) FAILMSG("swprintf overflow");
    group_end("wchar", before);
}

static void test_float_extras(void) {
    long before = total_checks;
    for (int k = 0; k < 20000; k++) {
        uint64_t bits = rnd(); double d; memcpy(&d, &bits, 8);
        uint32_t fbits = (uint32_t)rnd(); float f, g; memcpy(&f, &fbits, 4); fbits = (uint32_t)rnd(); memcpy(&g, &fbits, 4);
        double e = (k & 1) ? 0.0 : -d;
        CHECKS(2);
        double x = nova_nextafter(d, e), y = nextafter(d, e);
        if (memcmp(&x, &y, 8) && !(isnan(x) && isnan(y))) FAILMSG("nextafter(%a, %a)", d, e);
        float p = nova_nextafterf(f, g), q = nextafterf(f, g);
        if (memcmp(&p, &q, 4) && !(isnan(p) && isnan(q))) FAILMSG("nextafterf(%a, %a)", f, g);
        if (f > 0 && !isinf(f)) { CHECKS(2); if (nova_sqrtf(f) != sqrtf(f) || nova_floorf(f) != floorf(f)) FAILMSG("sqrtf/floorf(%a)", f); }
        long long n = (long long)rnd(), m = (long long)(rnd() % 1000) + 1;
        CHECKS(1); nova_lldiv_t r = nova_lldiv(n, m);
        if (r.quot != n / m || r.rem != n % m) FAILMSG("lldiv");
    }
    group_end("float+", before);
}
