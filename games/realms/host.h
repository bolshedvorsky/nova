/* host.h - helpers of the Mac/host platform layer used by the tests: scripted input, fake clock, PNG dumps. */
#ifndef REALMS_HOST_H
#define REALMS_HOST_H
void host_set_time(unsigned ms);
void host_advance(unsigned ms);
void host_mouse(int x, int y, int buttons);
void host_key(int k);
int  host_png(const char *path, int scale);     /* dumps R_fb; returns 0 on success */
#endif
