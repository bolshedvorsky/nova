/*
 * SDL video and input for Nova, in place of SDL's dummy driver (hence the DUMMY_bootstrap name).
 *   screen   : UEFI Graphics Output Protocol; the window's surface is integer-scaled and centred
 *   keyboard : the text console. UEFI reports presses (and auto-repeat) but no releases and no bare modifiers, so a
 *              release is synthesised shortly after the last repeat, and Shift is inferred from the character.
 *   mouse    : the pointer the kernel reads from the tablet (nova/pointer.h)
 */
#include "SDL_internal.h"
#include "SDL_video.h"
#include "SDL_timer.h"
#include "SDL_sysvideo.h"
#include "events/SDL_events_c.h"
#include "events/SDL_mouse_c.h"
#include <nova/uefi.h>
#include <nova/pointer.h>

typedef EFI_STATUS (*LocFn)(const EFI_GUID *, void *, void **);
#define FIRST_MS 280
#define REPEAT_MS 110
#define HELD 8

static EFI_GOP *gop;
static SDL_Window *win;
static SDL_Surface *frame;
static Uint32 *scaled;
static int scale, org_x, org_y, buttons;
static struct { SDL_Scancode code; Uint32 until; } held[HELD];

static void destroy_framebuffer(_THIS, SDL_Window *window)
{
    (void)_this; (void)window;
    SDL_FreeSurface(frame);
    SDL_free(scaled);
    frame = NULL;
    scaled = NULL;
}

static int create_framebuffer(_THIS, SDL_Window *window, Uint32 *format, void **pixels, int *pitch)
{
    int w, h, sx, sy;
    destroy_framebuffer(_this, window);
    SDL_GetWindowSizeInPixels(window, &w, &h);
    if (w > (int)gop->Mode->Info->HRes || h > (int)gop->Mode->Info->VRes) {
        return SDL_SetError("a %dx%d window does not fit the screen", w, h);
    }
    sx = (int)gop->Mode->Info->HRes / w;
    sy = (int)gop->Mode->Info->VRes / h;
    scale = sx < sy ? sx : sy;
    org_x = ((int)gop->Mode->Info->HRes - w * scale) / 2;
    org_y = ((int)gop->Mode->Info->VRes - h * scale) / 2;
    frame = SDL_CreateRGBSurfaceWithFormat(0, w, h, 32, SDL_PIXELFORMAT_RGB888);
    if (!frame) {
        return -1;
    }
    if (scale > 1) {
        scaled = (Uint32 *)SDL_malloc((size_t)w * scale * h * scale * 4);
        if (!scaled) {
            return SDL_OutOfMemory();
        }
    }
    nova_st->cout->ClearScreen(nova_st->cout);
    win = window;
    *format = SDL_PIXELFORMAT_RGB888;
    *pixels = frame->pixels;
    *pitch = frame->pitch;
    return 0;
}

static int update_framebuffer(_THIS, SDL_Window *window, const SDL_Rect *rects, int numrects)
{
    int x, y, k, w2;
    (void)_this; (void)window; (void)rects; (void)numrects;     /* always the whole picture */
    if (!frame) {
        return SDL_SetError("no framebuffer");
    }
    if (scale == 1) {
        gop->Blt(gop, (unsigned *)frame->pixels, BLT_BUFFER_TO_VIDEO, 0, 0, org_x, org_y, frame->w, frame->h, 0);
        return 0;
    }
    w2 = frame->w * scale;
    for (y = 0; y < frame->h; y++) {
        const Uint32 *src = (const Uint32 *)((const Uint8 *)frame->pixels + (size_t)y * frame->pitch);
        Uint32 *row = scaled + (size_t)y * scale * w2;
        for (x = 0; x < frame->w; x++) {
            for (k = 0; k < scale; k++) {
                row[x * scale + k] = src[x];
            }
        }
        for (k = 1; k < scale; k++) {
            SDL_memcpy(row + (size_t)k * w2, row, (size_t)w2 * 4);
        }
    }
    gop->Blt(gop, (unsigned *)scaled, BLT_BUFFER_TO_VIDEO, 0, 0, org_x, org_y, w2, (u64)frame->h * scale, 0);
    return 0;
}

static SDL_Scancode special_key(u16 scan, u16 uni)
{
    static const SDL_Scancode by_scan[] = {
        SDL_SCANCODE_UNKNOWN, SDL_SCANCODE_UP, SDL_SCANCODE_DOWN, SDL_SCANCODE_RIGHT, SDL_SCANCODE_LEFT,
        SDL_SCANCODE_HOME, SDL_SCANCODE_END, SDL_SCANCODE_INSERT, SDL_SCANCODE_DELETE, SDL_SCANCODE_PAGEUP,
        SDL_SCANCODE_PAGEDOWN
    };
    if (scan >= 1 && scan < SDL_arraysize(by_scan)) return by_scan[scan];
    if (scan >= 0x0B && scan <= 0x16) return (SDL_Scancode)(SDL_SCANCODE_F1 + (scan - 0x0B));
    if (scan == 0x17) return SDL_SCANCODE_ESCAPE;
    if (uni == 13) return SDL_SCANCODE_RETURN;
    if (uni == 9) return SDL_SCANCODE_TAB;
    if (uni == 8) return SDL_SCANCODE_BACKSPACE;
    return SDL_SCANCODE_UNKNOWN;
}

static void press(SDL_Scancode code, Uint32 now)
{
    int i, slot = -1;
    for (i = 0; i < HELD; i++) {
        if (held[i].code == code) {                     /* auto-repeat: still held */
            held[i].until = now + REPEAT_MS;
            SDL_SendKeyboardKey(SDL_PRESSED, code);
            return;
        }
        if (!held[i].code && slot < 0) slot = i;
    }
    if (slot >= 0) {
        held[slot].code = code;
        held[slot].until = now + FIRST_MS;
        SDL_SendKeyboardKey(SDL_PRESSED, code);
    }
}

static void pump_events(_THIS)
{
    EFI_INPUT_KEY key;
    unsigned tx, ty, b;
    Uint32 now = SDL_GetTicks();
    int i;
    (void)_this;

    while (nova_st->cin->ReadKeyStroke(nova_st->cin, &key) == 0) {
        SDL_Scancode code = special_key(key.ScanCode, key.Unicode);
        char text[4] = { 0 };
        if (code == SDL_SCANCODE_UNKNOWN && key.Unicode >= 32 && key.Unicode < 127) {
            int c = key.Unicode;
            text[0] = (char)c;
            if (c >= 'A' && c <= 'Z') c += 'a' - 'A';
            code = SDL_GetScancodeFromKey((SDL_Keycode)c);
        }
        if (code != SDL_SCANCODE_UNKNOWN) press(code, now);
        if (text[0]) SDL_SendKeyboardText(text);
    }
    for (i = 0; i < HELD; i++) {
        if (held[i].code && SDL_TICKS_PASSED(now, held[i].until)) {
            SDL_SendKeyboardKey(SDL_RELEASED, held[i].code);
            held[i].code = SDL_SCANCODE_UNKNOWN;
        }
    }
    if (win && scale && nova_tablet(nova_st->bs->fn[BS_LOCATE_PROTOCOL], &tx, &ty, &b)) {
        static const struct { unsigned bit; Uint8 button; } map[] = {
            { 1, SDL_BUTTON_LEFT }, { 2, SDL_BUTTON_RIGHT }, { 4, SDL_BUTTON_MIDDLE }
        };
        int x = ((int)((Uint64)tx * gop->Mode->Info->HRes / 32768) - org_x) / scale;
        int y = ((int)((Uint64)ty * gop->Mode->Info->VRes / 32768) - org_y) / scale;
        SDL_SendMouseMotion(win, 0, 0, x, y);                /* SDL clips to the window and drops repeats */
        for (i = 0; i < 3; i++) {
            if ((b ^ (unsigned)buttons) & map[i].bit) {
                SDL_SendMouseButton(win, 0, (b & map[i].bit) ? SDL_PRESSED : SDL_RELEASED, map[i].button);
            }
        }
        buttons = (int)b;
    }
}

static void show_window(_THIS, SDL_Window *window)
{
    (void)_this;
    SDL_SetKeyboardFocus(window);
    SDL_SetMouseFocus(window);
}

/* There is no cursor drawn by the system. Without this SDL pretends to create one, and a program that relies on it (a
 * "hardware cursor") shows no pointer at all; refusing makes it draw its own. */
static SDL_Cursor *no_cursor(SDL_Surface *surface, int hot_x, int hot_y)
{
    (void)surface; (void)hot_x; (void)hot_y;
    SDL_Unsupported();
    return NULL;
}

static int video_init(_THIS)
{
    SDL_DisplayMode mode;
    if (((LocFn)nova_st->bs->fn[BS_LOCATE_PROTOCOL])(&NOVA_GOP_GUID, NULL, (void **)&gop) || !gop) {
        return SDL_SetError("no graphics output");
    }
    SDL_zero(mode);
    mode.format = SDL_PIXELFORMAT_RGB888;
    mode.w = (int)gop->Mode->Info->HRes;
    mode.h = (int)gop->Mode->Info->VRes;
    mode.refresh_rate = 60;
    if (SDL_AddBasicVideoDisplay(&mode) < 0) {
        return -1;
    }
    SDL_AddDisplayMode(&_this->displays[0], &mode);
    SDL_GetMouse()->CreateCursor = no_cursor;
    nova_st->cout->EnableCursor(nova_st->cout, 0);
    return 0;
}

static void video_quit(_THIS)
{
    (void)_this;
    win = NULL;
    nova_st->cout->ClearScreen(nova_st->cout);
    nova_st->cout->EnableCursor(nova_st->cout, 1);
}

static void delete_device(SDL_VideoDevice *device) { SDL_free(device); }

static SDL_VideoDevice *create_device(void)
{
    SDL_VideoDevice *device = (SDL_VideoDevice *)SDL_calloc(1, sizeof(SDL_VideoDevice));
    if (!device) {
        SDL_OutOfMemory();
        return NULL;
    }
    device->VideoInit = video_init;
    device->VideoQuit = video_quit;
    device->PumpEvents = pump_events;
    device->ShowWindow = show_window;
    device->CreateWindowFramebuffer = create_framebuffer;
    device->UpdateWindowFramebuffer = update_framebuffer;
    device->DestroyWindowFramebuffer = destroy_framebuffer;
    device->free = delete_device;
    return device;
}

VideoBootStrap DUMMY_bootstrap = { "nova", "Nova GOP video driver", create_device, NULL };
