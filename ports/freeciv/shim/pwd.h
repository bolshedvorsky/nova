/* Freeciv port: just enough of the BSD network headers for the unmodified source; fcnet.c implements them in memory. */
#pragma once
struct passwd { char *pw_name, *pw_dir; };
struct passwd *getpwuid(int uid);
