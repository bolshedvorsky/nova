#ifndef NOVA_SYS_IOCTL_H
#define NOVA_SYS_IOCTL_H
#ifdef __cplusplus
extern "C" {
#endif
#define TIOCGWINSZ 0x5413
struct winsize { unsigned short ws_row, ws_col, ws_xpixel, ws_ypixel; };
#define FIONREAD 0x541B
/* only TIOCGWINSZ (the firmware console size) and FIONREAD (0/1) work; everything else is ENOTTY */
int ioctl(int fd, unsigned long request, ...);
#ifdef __cplusplus
}
#endif
#endif
