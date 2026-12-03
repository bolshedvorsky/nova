#ifndef NOVA_LIBGEN_H
#define NOVA_LIBGEN_H
#ifdef __cplusplus
extern "C" {
#endif
char *basename(char *path);    /* POSIX version: may modify its argument */
char *dirname(char *path);
#ifdef __cplusplus
}
#endif
#endif
