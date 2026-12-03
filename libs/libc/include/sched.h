#ifndef NOVA_SCHED_H
#define NOVA_SCHED_H
#ifdef __cplusplus
extern "C" {
#endif
int sched_yield(void);                              /* let the other threads run */
#ifdef __cplusplus
}
#endif
#endif
