#ifndef CC_H
#define CC_H
/* MiniC compiler + VM (cc.c). The core knows nothing about the system: the program that links it (apps/cc/ccmain.c,
 * or a test harness) provides the console hooks below. */

/* Compile NUL-terminated C-subset source. Prints errors itself (through the hooks). Returns 0 on success. */
int cc_compile(const char *src);
/* Run the last successfully compiled program. Returns main()'s result (-1 after a runtime error, which is printed). */
long long cc_run(void);
int cc_code_size(void);

/* ---- hooks supplied by the host program ---- */
void cc_putc(int c);                    /* one output character */
void cc_puts(const char *s);
void cc_putnum(unsigned long long n);   /* decimal */
void cc_color(int attr);                /* UEFI text attribute for error text; -1 restores the normal colour */
int  cc_interrupted(void);              /* non-blocking: did the user press Ctrl-C / Esc? */
long long cc_getchar(void);             /* one input key (blocking) */
#endif
