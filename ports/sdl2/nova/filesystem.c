/* SDL's standard folders on Nova: programs' data under /usr/share/games, settings and saves in the home directory. */
#include "SDL_internal.h"
#include "SDL_filesystem.h"
#include "SDL_stdinc.h"
#include "SDL_error.h"
#include <sys/stat.h>

char *SDL_GetBasePath(void)
{
    return SDL_strdup("/usr/share/games/diablo/");     /* the one SDL program with data so far */
}
char *SDL_GetPrefPath(const char *org, const char *app)
{
    char path[256];
    (void)org;
    if (!app || !*app) {
        SDL_InvalidParamError("app");
        return NULL;
    }
    SDL_snprintf(path, sizeof path, "/root/.%s", app);
    mkdir(path, 0755);                                      /* fails harmlessly if it exists */
    SDL_strlcat(path, "/", sizeof path);
    return SDL_strdup(path);
}
