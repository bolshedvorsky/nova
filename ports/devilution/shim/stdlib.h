#pragma once
#include_next <stdlib.h>
typedef struct { long long quot, rem; } lldiv_t;
#ifdef __cplusplus
extern "C" {
#endif
lldiv_t lldiv(long long, long long);
#ifdef __cplusplus
}
#endif
