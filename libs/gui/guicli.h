#ifndef GUICLI_H
#define GUICLI_H
/* Client side of the GUI service for native programs: finds the service tables and offers a few helpers. */
#include <nova/services.h>
#include <nova/gui.h>

NovaServices *gui_services(void);       /* the kernel's services protocol, NULL if absent */
NovaGui      *gui_get(void);            /* the GUI service table, NULL if the kernel has none */
int           gui_wallclock(int *y, int *mo, int *d, int *h, int *mi, int *s);   /* RTC date and time; 1 on success */
#endif
