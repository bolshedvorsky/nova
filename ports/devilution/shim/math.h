#pragma once
#include_next <math.h>
#ifndef FP_NAN
#define FP_NAN 0
#define FP_INFINITE 1
#define FP_ZERO 2
#define FP_SUBNORMAL 3
#define FP_NORMAL 4
#endif
#ifdef __cplusplus
extern "C" {
#endif
float sqrtf(float); double nextafter(double, double); float nextafterf(float, float);
#ifdef __cplusplus
}
#endif
