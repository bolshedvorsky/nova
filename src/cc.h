#ifndef CC_H
#define CC_H
/* Compile NUL-terminated C-subset source. Prints errors itself. Returns 0 on success. */
int cc_compile(const char *src);
/* Run the last successfully compiled program. Returns main()'s result. */
long long cc_run(void);
int cc_code_size(void);
#endif
