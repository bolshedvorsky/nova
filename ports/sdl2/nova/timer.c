/* SDL timer for Nova, in place of SDL's dummy one: the ARM generic timer, and the firmware's Stall to wait. */
#include "SDL_internal.h"
#include "SDL_timer.h"
#include <nova/uefi.h>

typedef EFI_STATUS (*StallFn)(u64);
static Uint64 start;

Uint64 SDL_GetPerformanceCounter(void)
{
    Uint64 c;
    __asm__ volatile("mrs %0, cntvct_el0" : "=r"(c));
    return c;
}
Uint64 SDL_GetPerformanceFrequency(void)
{
    Uint64 f;
    __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(f));
    return f;
}
void SDL_TicksInit(void)
{
    if (!start) start = SDL_GetPerformanceCounter();
}
void SDL_TicksQuit(void) { start = 0; }
Uint64 SDL_GetTicks64(void)
{
    Uint64 f = SDL_GetPerformanceFrequency(), c;
    SDL_TicksInit();
    c = SDL_GetPerformanceCounter() - start;
    return (c / f) * 1000 + (c % f) * 1000 / f;
}
void SDL_Delay(Uint32 ms)
{
    ((StallFn)nova_st->bs->fn[BS_STALL])((u64)ms * 1000);
}
