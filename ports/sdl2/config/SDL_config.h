/* SDL's build configuration for Nova (replaces include/SDL_config.h in the copied headers). The video, timer and
 * filesystem back ends in ports/sdl2/nova take the places of SDL's "dummy" ones. No sound, threads or joysticks. */
#ifndef SDL_config_h_
#define SDL_config_h_
#include "SDL_platform.h"

#define HAVE_STDARG_H 1
#define HAVE_STDDEF_H 1
#define HAVE_STDINT_H 1
#define HAVE_GCC_ATOMICS 1

/* from libs/libc; everything not listed uses SDL's own implementation */
#define HAVE_LIBC 1
#define HAVE_STDIO_H 1
#define HAVE_STDLIB_H 1
#define HAVE_STRING_H 1
#define HAVE_MALLOC 1
#define HAVE_CALLOC 1
#define HAVE_REALLOC 1
#define HAVE_FREE 1
#define HAVE_MEMSET 1
#define HAVE_MEMCPY 1
#define HAVE_MEMMOVE 1
#define HAVE_MEMCMP 1
#define HAVE_STRLEN 1
#define HAVE_GETENV 1
#define HAVE_SETENV 1
#define HAVE_VSNPRINTF 1

#define SDL_AUDIO_DISABLED 1
#define SDL_JOYSTICK_DUMMY 1
#define SDL_HAPTIC_DISABLED 1
#define SDL_HIDAPI_DISABLED 1
#define SDL_SENSOR_DISABLED 1
#define SDL_POWER_DISABLED 1
#define SDL_LOADSO_DISABLED 1
#define SDL_THREADS_DISABLED 1
#define SDL_TIMERS_DISABLED 1
#define SDL_VIDEO_DRIVER_DUMMY 1
#define SDL_FILESYSTEM_DUMMY 1
#endif
