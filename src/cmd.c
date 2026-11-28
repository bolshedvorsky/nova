#include "os.h"
#include "cmd.h"

#define MAXCMD 128
static Command table[MAXCMD];
static int ncmd;
static const char *cur_module = "";

static int eq(const char *a, const char *b) { while (*a && *a == *b) a++, b++; return *a == *b; }

void cmd_set_module(const char *name) { cur_module = name; }

void cmd_register(const Command *c) {
    for (int i = 0; i < ncmd; i++) if (eq(table[i].name, c->name)) { table[i] = *c; table[i].module = cur_module; return; }
    if (ncmd >= MAXCMD) { puts_("command table full: "); puts_(c->name); putc16('\n'); return; }
    table[ncmd] = *c; table[ncmd].module = cur_module; ncmd++;
}
void cmd_register_all(const Command *t) { for (; t->name; t++) cmd_register(t); }

const Command *cmd_find(const char *name) {
    for (int i = 0; i < ncmd; i++) if (eq(table[i].name, name)) return &table[i];
    return NULL;
}
int cmd_count(void) { return ncmd; }
const Command *cmd_at(int i) { return &table[i]; }
