#ifndef NOVA_MBSTATE_T_H
#define NOVA_MBSTATE_T_H
/* The bytes of a UTF-8 sequence read so far. All zero is the initial state. libc++ looks for this header by name. */
typedef struct { unsigned char buf[4]; unsigned char n; } mbstate_t;
#endif
