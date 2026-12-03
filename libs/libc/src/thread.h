/* What thread.c needs from the rest of the library, and what it offers the other waiting calls. */
#ifndef NOVA_THREAD_H
#define NOVA_THREAD_H
unsigned long long nova_ticks_ms(void);                 /* time.c */
void __nova_stall_us(unsigned long long us);            /* time.c: really wait, nobody else runs */
int __nova_sleep_us(unsigned long long us);             /* wait while the other threads run; -1 EINTR on SIGALRM */
int __nova_wait_signal(void);                           /* pause() */
int __nova_threads_alive(void);                         /* threads that have not ended, the caller included */
#endif
