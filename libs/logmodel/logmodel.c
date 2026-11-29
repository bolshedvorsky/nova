/* The log viewers' shared model: see logmodel.h. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "logmodel.h"

static int lower(int c) { return c >= 'A' && c <= 'Z' ? c + 32 : c; }

/* Case-insensitive substring search. */
static int contains(const char *hay, const char *needle) {
    if (!*needle) return 1;
    for (; *hay; hay++) {
        int k = 0;
        while (needle[k] && hay[k] && lower(hay[k]) == lower(needle[k])) k++;
        if (!needle[k]) return 1;
    }
    return 0;
}

int lm_init(LogModel *m) {
    memset(m, 0, sizeof *m);
    m->e = malloc(sizeof(NovaLogEntry) * LM_CAP);
    m->vis = malloc(sizeof(int) * LM_CAP);
    if (!m->e || !m->vis) { free(m->e); free(m->vis); m->e = NULL; m->vis = NULL; return -1; }
    m->maxlvl = NOVA_LOG_LEVELS - 1; m->fac = -1;
    while (nova_log_facility((unsigned)m->nfac)) m->nfac++;
    lm_poll(m);
    return 0;
}

void lm_free(LogModel *m) { free(m->e); free(m->vis); m->e = NULL; m->vis = NULL; m->n = m->nvis = 0; }

static int passes(const LogModel *m, const NovaLogEntry *e) { return e->level <= m->maxlvl && (m->fac < 0 || e->facility == m->fac); }

void lm_refilter(LogModel *m) {
    m->nvis = 0;
    for (int i = 0; i < m->n; i++) if (passes(m, &m->e[i])) m->vis[m->nvis++] = i;
}

int lm_poll(LogModel *m) {
    int added = 0, trimmed = 0;
    for (;;) {
        NovaLogEntry b[32]; unsigned long long next = m->cursor;
        int got = nova_log_read(m->cursor, b, 32, &next);
        if (got <= 0) { if (got < 0) break; m->cursor = next; break; }
        if (b[0].seq > m->cursor && m->n) m->lost += (int)(b[0].seq - m->cursor);        /* a gap: the kernel dropped entries */
        for (int i = 0; i < got; i++) {
            if (m->n == LM_CAP) { memmove(m->e, m->e + LM_CAP / 4, sizeof *m->e * (LM_CAP - LM_CAP / 4)); m->n -= LM_CAP / 4; trimmed = 1; }
            m->e[m->n++] = b[i];
        }
        added += got;
        if (next == m->cursor) break;
        m->cursor = next;
    }
    if (trimmed) lm_refilter(m);
    else for (int i = m->n - added; i < m->n; i++) if (i >= 0 && passes(m, &m->e[i])) m->vis[m->nvis++] = i;
    return added;
}

const char *lm_fac_name(const LogModel *m, int fac) { (void)m; const char *n = nova_log_facility((unsigned)fac); return n ? n : "?"; }

int lm_line(const LogModel *m, const NovaLogEntry *e, char *out, int max) {
    return snprintf(out, (size_t)max, "[%5u.%03u] %c %-8s %s", e->ms / 1000, e->ms % 1000, nova_log_level_letter(e->level), lm_fac_name(m, e->facility), e->text);
}

int lm_match(const LogModel *m, const NovaLogEntry *e) {
    if (!m->search[0]) return 0;
    return contains(e->text, m->search) || contains(lm_fac_name(m, e->facility), m->search);
}

int lm_find(const LogModel *m, int from, int dir) {
    if (!m->search[0]) return -1;
    for (int i = from + dir; i >= 0 && i < m->nvis; i += dir) if (lm_match(m, &m->e[m->vis[i]])) return i;
    return -1;
}

void lm_clear(LogModel *m) {
    nova_log_clear();                              /* the kernel keeps its sequence numbers: our cursor stays valid */
    m->n = m->nvis = 0; m->lost = 0;
}
