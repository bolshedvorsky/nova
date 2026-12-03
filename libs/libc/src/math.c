/*
 * <math.h>: double only. floor/ceil/trunc/round/sqrt/fabs are exact (hardware or bit tricks); the transcendental
 * functions are small series with argument reduction, accurate to a few ulp. sin/cos/tan lose accuracy for
 * |x| beyond about 1e5 (no Payne-Hanek reduction).
 */
#include <math.h>
#include <stdint.h>

typedef union { double d; uint64_t u; } bits_t;

int isnan(double x) { return x != x; }
int isinf(double x) { return x == __builtin_inf() || x == -__builtin_inf(); }
double fabs(double x) { bits_t b = { x }; b.u &= ~(1ULL << 63); return b.d; }
/* Not __builtin_sqrt: built with -fno-builtin (and math-errno) clang lowers it to a call to sqrt() itself,
 * i.e. an infinite recursion on the target. */
double sqrt(double x) {
#if defined(__aarch64__)
    double r; __asm__("fsqrt %d0, %d1" : "=w"(r) : "w"(x)); return r;
#else
    return __builtin_sqrt(x);
#endif
}
double floor(double x) { return __builtin_floor(x); }
double ceil(double x) { return __builtin_ceil(x); }
double trunc(double x) { return __builtin_trunc(x); }
double round(double x) { return __builtin_round(x); }

double frexp(double x, int *e) {
    bits_t b = { x };
    int ex = (int)((b.u >> 52) & 0x7ff);
    *e = 0;
    if (x == 0 || ex == 0x7ff) return x;
    if (ex == 0) { b.d = x * 18014398509481984.0; ex = (int)((b.u >> 52) & 0x7ff) - 54; }   /* subnormal: scale by 2^54 */
    *e = ex - 1022;
    b.u = (b.u & ~(0x7ffULL << 52)) | (1022ULL << 52);
    return b.d;
}
double ldexp(double x, int e) {
    if (x == 0 || x != x || isinf(x)) return x;
    while (e > 1000) { x *= 0x1p1000; e -= 1000; if (isinf(x)) return x; }
    while (e < -1000) { x *= 0x1p-1000; e += 1000; if (x == 0) return x; }
    bits_t s = { 1.0 }; s.u = (uint64_t)(e + 1023) << 52;
    return x * s.d;
}
double modf(double x, double *ip) {
    if (isinf(x)) { *ip = x; return 0.0 * x; }
    double t = trunc(x); *ip = t;
    return x - t;
}
double fmod(double x, double y) {
    if (y == 0 || x != x || y != y || isinf(x)) return __builtin_nan("");
    if (isinf(y)) return x;
    double ax = fabs(x), ay = fabs(y);
    while (ax >= ay) { double t = ay; while (t * 2 <= ax) t *= 2; ax -= t; }
    return x < 0 ? -ax : ax;
}

static const double LN2_HI = 6.93147180369123816490e-01, LN2_LO = 1.90821492927058770002e-10, LN2 = 0.693147180559945309417;
static const double PIO2_1 = 1.57079632673412561417e+00, PIO2_2 = 6.07710050630396597660e-11, PIO2_2T = 2.02226624879595063154e-21;

double exp(double x) {
    if (x != x) return x;
    if (x > 709.782712893384) return __builtin_inf();
    if (x < -745.2) return 0.0;
    double kd = floor(x / LN2 + 0.5);
    int k = (int)kd;
    double r = (x - kd * LN2_HI) - kd * LN2_LO;
    double term = 1, sum = 1;
    for (int i = 1; i < 20; i++) { term *= r / i; sum += term; }
    return ldexp(sum, k);
}

double log(double x) {
    if (x != x || x < 0) return __builtin_nan("");
    if (x == 0) return -__builtin_inf();
    if (isinf(x)) return x;
    int e; double m = frexp(x, &e);                          /* x = m * 2^e, m in [0.5, 1) */
    if (m < 0.70710678118654752) { m *= 2; e--; }
    double s = (m - 1) / (m + 1), s2 = s * s, term = s, sum = 0;
    for (int i = 1; i < 60; i += 2) { sum += term / i; term *= s2; if (term < 1e-20 * sum && term > -1e-20 * sum) break; }
    return 2 * sum + e * LN2_HI + e * LN2_LO;
}
double log10(double x) {
    double r = log(x) * 0.43429448190325182765;
    double n = floor(r + 0.5);
    if (n != 0 && n > -300 && n < 300 && fabs(r - n) < 1e-12) {          /* exact powers of ten give exact answers */
        double p = 1; int k = (int)(n < 0 ? -n : n);
        for (int i = 0; i < k; i++) p *= 10;
        if (n < 0 ? (x * p == 1.0) : (p == x)) return n;
    }
    return r;
}

double pow(double x, double y) {
    if (y == 0 || x == 1) return 1;
    if (x != x || y != y) return __builtin_nan("");
    if (x == 0) return y < 0 ? __builtin_inf() : 0;
    double ay = fabs(y);
    int yint = ay < 9007199254740992.0 && ay == floor(ay);
    int yodd = yint && ay < 4503599627370496.0 && fmod(ay, 2) == 1;
    if (x < 0 && !yint) return __builtin_nan("");
    if (isinf(y)) { double ax = fabs(x); if (ax == 1) return 1; return (ax > 1) == (y > 0) ? __builtin_inf() : 0; }
    double r;
    if (yint && ay <= 2147483647.0) {                         /* repeated squaring */
        unsigned n = (unsigned)ay; double b = x, acc = 1;
        for (; n; n >>= 1, b *= b) if (n & 1) acc *= b;
        r = y < 0 ? 1 / acc : acc;
        return r;
    }
    r = exp(y * log(fabs(x)));
    return (x < 0 && yodd) ? -r : r;
}

/* ---- trigonometry ---- */
static double sin_k(double r) {                              /* |r| <= pi/4 */
    double r2 = r * r, term = r, sum = r;
    for (int i = 1; i < 14; i++) { term *= -r2 / ((2 * i) * (2 * i + 1)); sum += term; }
    return sum;
}
static double cos_k(double r) {
    double r2 = r * r, term = 1, sum = 1;
    for (int i = 1; i < 14; i++) { term *= -r2 / ((2 * i - 1) * (2 * i)); sum += term; }
    return sum;
}
static double reduce(double x, int *quad) {                  /* x = k*pi/2 + r */
    double kd = floor(x * 0.63661977236758134308 + 0.5);
    *quad = (int)fmod(kd, 4) & 3;
    return ((x - kd * PIO2_1) - kd * PIO2_2) - kd * PIO2_2T;
}
double sin(double x) {
    if (x != x || isinf(x)) return __builtin_nan("");
    int q; double r = reduce(x, &q);
    switch (q) { case 0: return sin_k(r); case 1: return cos_k(r); case 2: return -sin_k(r); default: return -cos_k(r); }
}
double cos(double x) {
    if (x != x || isinf(x)) return __builtin_nan("");
    int q; double r = reduce(x, &q);
    switch (q) { case 0: return cos_k(r); case 1: return -sin_k(r); case 2: return -cos_k(r); default: return sin_k(r); }
}
double tan(double x) { return sin(x) / cos(x); }

double atan(double x) {
    if (x != x) return x;
    int neg = x < 0; if (neg) x = -x;
    double r;
    if (isinf(x)) r = M_PI_2;
    else {
        int inv = x > 1; if (inv) x = 1 / x;
        double add = 0;
        if (x > 0.2679491924311227) { x = (x * 1.7320508075688772 - 1) / (1.7320508075688772 + x); add = 0.52359877559829887308; }   /* atan(x) = pi/6 + atan(...) */
        double x2 = x * x, term = x, sum = 0;
        for (int i = 1; i < 60; i += 2) { sum += term / i; term *= -x2; if (term < 1e-20 && term > -1e-20) break; }
        r = add + sum;
        if (inv) r = M_PI_2 - r;
    }
    return neg ? -r : r;
}
double atan2(double y, double x) {
    if (x != x || y != y) return __builtin_nan("");
    if (x == 0) return y > 0 ? M_PI_2 : y < 0 ? -M_PI_2 : 0;
    double a = atan(y / x);
    if (x > 0) return a;
    return y >= 0 ? a + M_PI : a - M_PI;
}

float fabsf(float x) { return __builtin_fabsf(x); }
float sqrtf(float x) {
#if defined(__aarch64__)
    float r; __asm__("fsqrt %s0, %s1" : "=w"(r) : "w"(x)); return r;
#else
    return __builtin_sqrtf(x);
#endif
}
float floorf(float x) { return __builtin_floorf(x); }
float ceilf(float x) { return __builtin_ceilf(x); }
float truncf(float x) { return __builtin_truncf(x); }
float roundf(float x) { return __builtin_roundf(x); }
float fmodf(float x, float y) { return (float)fmod(x, y); }
float sinf(float x) { return (float)sin(x); }
float cosf(float x) { return (float)cos(x); }
float powf(float x, float y) { return (float)pow(x, y); }

/* The next representable value after x towards y: one step of the bit pattern, away from or towards zero. */
double nextafter(double x, double y) {
    if (x != x || y != y) return x + y;
    if (x == y) return y;
    bits_t b = { x };
    if (x == 0) { b.u = 1; return y > 0 ? b.d : -b.d; }
    if ((y > x) == (x > 0)) b.u++; else b.u--;
    return b.d;
}
float nextafterf(float x, float y) {
    if (x != x || y != y) return x + y;
    if (x == y) return y;
    union { float f; uint32_t u; } b = { x };
    if (x == 0) { b.u = 1; return y > 0 ? b.f : -b.f; }
    if ((y > x) == (x > 0)) b.u++; else b.u--;
    return b.f;
}
