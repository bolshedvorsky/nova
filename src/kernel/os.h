#ifndef OS_H
#define OS_H
typedef unsigned char      u8;
typedef unsigned short     u16;
typedef unsigned int       u32;
typedef unsigned long long u64;
typedef short              i16;
typedef u64                UINTN;
typedef u16                CHAR16;
#ifndef NULL
#define NULL ((void *)0)
#endif

/* full-screen text console helpers (used by nc.c) */
void   os_size(int *cols, int *rows);
void   os_goto(int col, int row);
void   os_clear(void);
void   os_cursor(int on);
void   os_draw(const CHAR16 *s);      /* raw string output, no newline translation */
CHAR16 os_readkey(u16 *scan);         /* blocking; returns unicode char, scan code in *scan */

/* shell plumbing */
void console_putc(CHAR16 c);                              /* kernel.c: write to the real console */
void dos_exec(const char *line);                          /* dos.c: run a command line (pipes, >, batch) */
void os_reset_color(void);
int   os_exec(const void *image, UINTN size, const char *cmdline, u64 *status);   /* run a native UEFI program from memory */
int   os_display_modes(void);                             /* number of graphics modes (0 if none) */
int   os_display_current(void);
int   os_display_info(int i, int *w, int *h);             /* resolution of mode i; 0 if unavailable */
int   os_display_set(int i);                              /* switch mode (clears the screen); 1 on success */
void  display_apply_saved(void);                          /* display.c: apply the resolution saved in nova.ini */
int   os_exec_file(const char *abs, UINTN size, const char *cmdline, u64 *status);   /* same, reading the program from the disk */
void *os_alloc(UINTN n);                                  /* heap (UEFI pool); NULL on failure */
void  os_free(void *p);                                /* back to the user's chosen base colour */
int  os_time(int *y, int *mo, int *d, int *h, int *mi, int *s);

/* native-program services (src/kernel/services.c, see libs/libc/include/nova/services.h) */
extern int dos_status;                                    /* dos.c: exit status of the last command (127 = not found) */
int  dos_capturing(void);                                 /* dos.c: is the output being captured (pipe, >, popen)? */
void dos_exec_ex(const char *line, const char *in, UINTN inlen, char *out, UINTN outmax, UINTN *outlen);
void dos_capture(void (*fn)(void *), void *arg, char *out, UINTN outmax, UINTN *outlen);
int  dos_env_export(char *buf, UINTN max);                /* "NAME=value\0...\0\0"; size or -1 */
void dos_env_import(const char *block);
int  dos_env_get(const char *name, char *value, UINTN max);
void dos_env_set(const char *name, const char *value);    /* NULL or "" unsets */
void disk_rescan(void);                                   /* kernel.c: resync the RAM file store with the disk */
int  os_install_protocol(const void *guid, void *iface);  /* kernel.c: InstallProtocolInterface on a new handle */
u64  os_ms64(void);
void services_init(void);                                 /* services.c: publish the Nova services protocol */
void services_child_begin(void);                          /* services.c: called before every native program starts */

/* services the kernel provides (also implemented by tests/host_test.c) */
void      putc16(CHAR16 c);
void      puts_(const char *s);
void      putnum(u64 n);
void      os_color(UINTN attr);
int       os_interrupted(void);   /* non-blocking: was Ctrl-C / Esc pressed? */
long long os_getchar(void);       /* blocking key read */

/* full-screen text console helpers (used by nc.c) */
void   os_size(int *cols, int *rows);
void   os_goto(int col, int row);
void   os_clear(void);
void   os_cursor(int on);
void   os_draw(const CHAR16 *s);      /* raw string output, no newline translation */
CHAR16 os_readkey(u16 *scan);         /* blocking; returns unicode char, scan code in *scan */

/* shell plumbing */
void console_putc(CHAR16 c);                              /* kernel.c: write to the real console */
void dos_exec(const char *line);                          /* dos.c: run a command line (pipes, >, batch) */
void os_reset_color(void);                                /* back to the user's chosen base colour */
int  os_time(int *y, int *mo, int *d, int *h, int *mi, int *s);
/* graphics desktop support (kernel.c; stubs in tests/host_gui.c) */
int  os_gfx_open(int *w, int *h);                          /* find GOP + pointers; 0 if no graphics; *w,*h = logical size */
void os_gfx_present(const u32 *px, int w, int h);          /* show a frame, integer-scaled and centred */
void os_gfx_close(void);                                   /* back to the text console */
int  os_tablet(unsigned int *x, unsigned int *y, unsigned int *buttons);   /* kernel-driven USB tablet: 0..32767 over the screen; 0 if none */
int  os_pointer(int *x, int *y, int *buttons, int w, int h); /* 1 if new data; logical pixels; bit0 left, bit1 right */
int  os_key_poll(u16 *scan, CHAR16 *c);                    /* non-blocking key read */
u32  os_ms(void);                                          /* milliseconds, monotonic */
void os_sleep(u32 ms);
#endif
