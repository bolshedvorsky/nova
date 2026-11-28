/* Host test for the display module: a fake firmware with four graphics modes. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "os.h"
#include "fs.h"
#include "cmd.h"

static const int MW[4] = { 640, 1280, 1920, 2560 }, MH[4] = { 480, 800, 1200, 1600 };
static int cur = 1;

void putc16(CHAR16 c) { putchar((int)c); }
void puts_(const char *s) { fputs(s, stdout); }
void putnum(u64 n) { printf("%llu", n); }
void *os_alloc(UINTN n) { return malloc((size_t)n); }
void os_free(void *p) { free(p); }
int  disk_save(File *f) { printf("[disk_save %s: %.*s]\n", f->name, (int)(f->len ? f->len - 1 : 0), f->data); return 1; }
int  disk_mkdir(const char *n) { (void)n; return 1; }
void disk_delete(const char *n) { (void)n; }
int  os_display_modes(void) { return 4; }
int  os_display_current(void) { return cur; }
int  os_display_info(int i, int *w, int *h) { if (i < 0 || i > 3) return 0; *w = MW[i]; *h = MH[i]; return 1; }
int  os_display_set(int i) { if (i < 0 || i > 3) return 0; cur = i; printf("[firmware: SetMode(%d) -> %dx%d]\n", i, MW[i], MH[i]); return 1; }

static void run(const char *line) {
    printf("> %s\n", line);
    const char *sp = strchr(line, ' ');
    cmd_find("mode")->fn(sp ? sp + 1 : "");
}

int main(void) {
    cmd_set_module("display"); display_init();
    run("mode");
    run("mode 2");
    run("mode 2560x1600");
    run("mode 1234x567");
    run("mode 9");
    run("mode banana");
    run("mode 1280X800");
    printf("-- boot: saved resolution applied when different --\n");
    cur = 0; display_apply_saved();
    printf("current mode now %d\n", cur);
    run("mode default");
    cur = 0; display_apply_saved();
    printf("after default, current mode stays %d\n", cur);
    File *f = fs_create("nova.ini"); fs_put(f, "theme=blue\nresolution=1920x1200\nsound=off\n");
    printf("-- existing ini keeps other keys --\n");
    run("mode 1280x800");
    printf("ini now: [%s]\n", fs_find("nova.ini")->data);
    return 0;
}
