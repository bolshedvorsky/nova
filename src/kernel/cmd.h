#ifndef CMD_H
#define CMD_H
/*
 * Command registry + module list: the extension point of Nova.
 *
 * A module is a unit of functionality with an init() function. init() registers
 * the commands it provides. To add a module: write foo.c with `void foo_init(void)`
 * that calls cmd_register_all(table), then add one line to modules.c.
 */
typedef void (*cmd_fn)(const char *args);

typedef struct {
    const char *name;      /* lower-case command word                           */
    const char *group;     /* heading in `help`; NULL = hidden alias            */
    const char *usage;     /* e.g. "dir [/w] [pattern]"                         */
    const char *help;      /* one-line description                              */
    cmd_fn      fn;
    const char *module;    /* filled in by the registry                         */
} Command;

typedef struct { const char *name; const char *desc; void (*init)(void); } Module;

void           cmd_register(const Command *c);        /* later registrations replace earlier ones */
void           cmd_register_all(const Command *table); /* table ends with a { 0 } entry */
const Command *cmd_find(const char *name);
int            cmd_count(void);
const Command *cmd_at(int i);
void           cmd_set_module(const char *name);      /* used by modules_init() */

extern const Module modules[];
extern const int    n_modules;
void modules_init(void);

/* module init functions */
void kernel_init(void);
void dos_init(void);
void cc_cmds_init(void);
void nc_init(void);
void edit_init(void);
void display_init(void);
void exec_init(void);
void gui_init(void);
#endif
