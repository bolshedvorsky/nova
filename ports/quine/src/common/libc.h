/* ---- libc ---- */
int printf(char *fmt, ...);
int fprintf(void *f, char *fmt, ...);
int putchar(int c);
void *calloc(long n, long m);
void exit(int code);
int strcmp(char *a, char *b);
int strncmp(char *a, char *b, long n);
long strlen(char *s);
void *memcpy(void *d, void *s, long n);
void *fopen(char *path, char *mode);
long fread(void *p, long size, long n, void *f);
int fseek(void *f, long off, int whence);
long ftell(void *f);
int fclose(void *f);
long fwrite(void *p, long size, long n, void *f);
void *memset(void *d, int c, long n);
extern void *__stderrp;

