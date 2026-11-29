#ifndef NC_H
#define NC_H
/* Nova Commander (nc.c). /apps/nc.efi is a one-line main around it; the host tests call it directly. */
int nc_main(int argc, char **argv);   /* argv[1] (optional) = the directory both panels start in */
#endif
