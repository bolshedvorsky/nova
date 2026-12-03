/* SDL's audio subsystem is not built (no sound on Nova); programs may still ask which devices there are: none. */
#include "SDL_internal.h"
#include "SDL_audio.h"

int SDL_GetNumAudioDevices(int iscapture)
{
    (void)iscapture;
    return 0;
}
const char *SDL_GetAudioDeviceName(int index, int iscapture)
{
    (void)index; (void)iscapture;
    SDL_SetError("no sound on Nova");
    return NULL;
}
