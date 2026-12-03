#ifndef NOVA_MATH_H
#define NOVA_MATH_H
#ifdef __cplusplus
extern "C" {
#endif
/* double only (long double == double on this target); software versions, accurate to a few ulp. */
#define M_PI   3.14159265358979323846
#define M_PI_2 1.57079632679489661923
#define M_E    2.71828182845904523536
#define HUGE_VAL (__builtin_huge_val())
#define INFINITY (__builtin_inff())
#define NAN      (__builtin_nanf(""))
double fabs(double x);
double sqrt(double x);
double floor(double x);
double ceil(double x);
double trunc(double x);
double round(double x);
double fmod(double x, double y);
double atan(double x);
double atan2(double y, double x);
double sin(double x);
double cos(double x);
double tan(double x);
double exp(double x);
double log(double x);
double log10(double x);
double pow(double x, double y);
double ldexp(double x, int e);
double frexp(double x, int *e);
double modf(double x, double *ip);
/* fpclassify() values */
#define FP_NAN       0
#define FP_INFINITE  1
#define FP_ZERO      2
#define FP_SUBNORMAL 3
#define FP_NORMAL    4
/* float versions: the exact ones in hardware, the rest through the double functions */
float fabsf(float x);
float sqrtf(float x);
float floorf(float x);
float ceilf(float x);
float truncf(float x);
float roundf(float x);
float fmodf(float x, float y);
float sinf(float x);
float cosf(float x);
float powf(float x, float y);
double nextafter(double x, double y);
float nextafterf(float x, float y);
int isnan(double x);
int isinf(double x);
#ifdef __cplusplus
}
#endif
#endif
