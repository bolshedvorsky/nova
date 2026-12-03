/* SDL on Nova: draws through an 8-bit palette surface (as Diablo does), follows the mouse and shows input. Space
 * cycles the palette, a mouse button leaves a mark, Esc quits and prints what was seen. */
#include <stdio.h>
#include "SDL.h"

static void set_palette(SDL_Surface *s, int shift)
{
    SDL_Color c[256];
    int i;
    for (i = 0; i < 256; i++) {
        Uint8 v[3] = { (Uint8)i, (Uint8)(255 - i), 128 };
        c[i].r = v[shift % 3]; c[i].g = v[(shift + 1) % 3]; c[i].b = v[(shift + 2) % 3]; c[i].a = 255;
    }
    c[0].r = c[0].g = c[0].b = 0;
    c[255].r = c[255].g = c[255].b = 255;
    SDL_SetPaletteColors(s->format->palette, c, 0, 256);
}

static void box(SDL_Surface *s, int x, int y, int w, int h, Uint8 colour)
{
    SDL_Rect r = { x, y, w, h };
    SDL_FillRect(s, &r, colour);
}

int main(int argc, char **argv)
{
    SDL_Window *window;
    SDL_Surface *screen, *art;
    SDL_Event e;
    int keys = 0, clicks = 0, moves = 0, frames = 0, shift = 0, mx = 320, my = 240, i, running = 1;
    char typed[41] = { 0 };
    Uint32 start;
    (void)argc; (void)argv;

    if (SDL_Init(SDL_INIT_VIDEO) != 0) { printf("SDL_Init: %s\n", SDL_GetError()); return 1; }
    window = SDL_CreateWindow("sdltest", 0, 0, 640, 480, 0);
    screen = window ? SDL_GetWindowSurface(window) : NULL;
    art = SDL_CreateRGBSurfaceWithFormat(0, 640, 480, 8, SDL_PIXELFORMAT_INDEX8);
    if (!screen || !art) { printf("window: %s\n", SDL_GetError()); SDL_Quit(); return 1; }
    set_palette(art, 0);
    for (i = 0; i < 254; i++) box(art, 65 + i * 2, 40, 2, 80, (Uint8)(i + 1));
    start = SDL_GetTicks();
    while (running) {
        while (SDL_PollEvent(&e)) {
            if (e.type == SDL_KEYDOWN && !e.key.repeat) {
                keys++;
                if (e.key.keysym.sym == SDLK_ESCAPE) running = 0;
                if (e.key.keysym.sym == SDLK_SPACE) set_palette(art, ++shift);
            } else if (e.type == SDL_TEXTINPUT) {
                if (SDL_strlen(typed) + 1 < sizeof typed) SDL_strlcat(typed, e.text.text, sizeof typed);
            } else if (e.type == SDL_MOUSEMOTION) {
                moves++; mx = e.motion.x; my = e.motion.y;
            } else if (e.type == SDL_MOUSEBUTTONDOWN) {
                clicks++;
                box(art, e.button.x - 6, e.button.y - 6, 12, 12, e.button.button == SDL_BUTTON_LEFT ? 200 : 40);
            } else if (e.type == SDL_QUIT) {
                running = 0;
            }
        }
        box(art, 0, 440, 640, 40, 0);
        box(art, (int)(SDL_GetTicks() / 4 % 620), 450, 20, 20, 255);           /* moves while the timer runs */
        for (i = 0; i < keys && i < 60; i++) box(art, 20 + i * 10, 140, 7, 20, 255);
        SDL_BlitSurface(art, NULL, screen, NULL);
        box(screen, mx - 8, my, 17, 1, 255);                                  /* the pointer: a cross */
        {
            SDL_Rect h = { mx - 8, my - 1, 17, 3 }, v = { mx - 1, my - 8, 3, 17 };
            SDL_FillRect(screen, &h, SDL_MapRGB(screen->format, 255, 255, 0));
            SDL_FillRect(screen, &v, SDL_MapRGB(screen->format, 255, 255, 0));
        }
        SDL_UpdateWindowSurface(window);
        frames++;
        SDL_Delay(10);
    }
    i = (int)(SDL_GetTicks() - start);
    printf("driver %s, %d frames in %d ms\n", SDL_GetCurrentVideoDriver(), frames, i);
    SDL_Quit();
    printf("keys %d, text '%s', mouse moves %d, clicks %d, last at %d,%d\n", keys, typed, moves, clicks, mx, my);
    return 0;
}
