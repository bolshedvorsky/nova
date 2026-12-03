/* A test run on the Mac: input comes from a script, the last picture is written as a PPM file.
 *   civ --data DIR [--seed N] [--script WORDS] [--shot FILE]
 * Script words, comma separated: up down left right ul ur dl dr enter esc tab space c build city research log buy
 * click:X:Y */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "civ.h"
#include "platform.h"

static const char *datadir = "ports/freeciv/src/data", *script = "", *shot;
static unsigned seed = 1;
static const unsigned *last;

int plat_init(int argc, char **argv) {
    for (int i = 1; i + 1 < argc; i += 2) {
        if (!strcmp(argv[i], "--data")) datadir = argv[i + 1];
        else if (!strcmp(argv[i], "--seed")) seed = (unsigned)atoi(argv[i + 1]);
        else if (!strcmp(argv[i], "--script")) script = argv[i + 1];
        else if (!strcmp(argv[i], "--shot")) shot = argv[i + 1];
    }
    return 0;
}
void plat_present(const unsigned *pixels) { last = pixels; }
int plat_input(int *x, int *y) {
    static const char *names[] = { "up", "down", "left", "right", "ul", "ur", "dl", "dr", "enter", "esc", "tab", "space", "c", "build", "city", "research", "log", "buy" };
    char word[32];
    int n = 0;
    if (!*script) return K_END;
    while (script[n] && script[n] != ',' && n < 31) { word[n] = script[n]; n++; }
    word[n] = 0;
    script += n + (script[n] == ',');
    if (sscanf(word, "click:%d:%d", x, y) == 2) return K_CLICK;
    for (int i = 0; i < 18; i++) if (!strcmp(word, names[i])) return K_UP + i;
    fprintf(stderr, "civ: unknown script word %s\n", word);
    exit(2);
}
void plat_pointer(int *x, int *y) { *x = *y = -1; }
void plat_sleep(int ms) { (void)ms; }
void plat_close(void) {
    FILE *f = shot && last ? fopen(shot, "wb") : NULL;
    if (!f) return;
    fprintf(f, "P6\n%d %d\n255\n", VIEW_W, VIEW_H);
    for (int i = 0; i < VIEW_W * VIEW_H; i++) { unsigned c = last[i]; fputc(c >> 16 & 255, f); fputc(c >> 8 & 255, f); fputc(c & 255, f); }
    fclose(f);
}
const char *plat_datadir(void) { return datadir; }
unsigned plat_seed(void) { return seed; }
