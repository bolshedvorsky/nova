#ifndef LOGFILE_H
#define LOGFILE_H
/* The /nova.log file sink and the nova.ini log keys (logfile.c). */
void logfile_init(void);          /* boot: apply nova.ini, rotate the previous log, install the sink, write the boot entries */
int  logfile_save(void);          /* `log save`: flush now (retrying after an error); entries written, or -1 on failure */
int  logfile_save_config(void);   /* `log save-config`: write the current thresholds into nova.ini; 1 on success */
int  logfile_failed(void);        /* the file sink is off after a write error */
#endif
