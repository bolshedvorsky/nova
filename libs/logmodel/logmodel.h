/*
 * libs/logmodel - what the two log viewers (apps/logview text mode, apps/logwin desktop window) share: a local copy of the
 * kernel log fetched through the services protocol (nova_log_read), the level / facility / search filters, and the text of a
 * line. The viewers only add their own drawing and keys.
 */
#ifndef LOGMODEL_H
#define LOGMODEL_H
#include <nova/log.h>

#define LM_CAP 4096                         /* entries kept locally (the kernel ring holds 1024) */

typedef struct {
    NovaLogEntry *e; int n;                 /* every entry fetched so far, oldest first */
    int *vis; int nvis;                     /* indices into e of the entries that pass the filters */
    unsigned long long cursor;              /* next sequence number to ask the kernel for */
    int maxlvl;                             /* show entries with level <= maxlvl (5 = everything) */
    int fac;                                /* only this facility id, -1 = all */
    char search[48];                        /* text to find (case-insensitive); "" = none */
    int nfac;                               /* number of facilities the kernel knows */
    int lost;                               /* entries the kernel overwrote before we fetched them */
} LogModel;

int         lm_init(LogModel *m);           /* 0 on success; allocates, reads the facility list, fetches everything */
void        lm_free(LogModel *m);
int         lm_poll(LogModel *m);           /* fetch new entries; returns how many were added (filters updated) */
void        lm_refilter(LogModel *m);       /* after changing maxlvl / fac */
const char *lm_fac_name(const LogModel *m, int fac);       /* "kernel" .. "app"; "?" if unknown */
int         lm_line(const LogModel *m, const NovaLogEntry *e, char *out, int max);   /* "[   12.345] I disk     text" */
int         lm_match(const LogModel *m, const NovaLogEntry *e);   /* does the entry contain the search text? */
int         lm_find(const LogModel *m, int from, int dir);        /* next visible entry (index into vis) that matches, from `from` exclusive, dir +1 / -1; -1 if none */
void        lm_clear(LogModel *m);          /* ask the kernel to forget everything, and drop our copy */
#endif
