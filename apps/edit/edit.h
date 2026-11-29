#ifndef EDIT_H
#define EDIT_H
/* The editor core (edit.c). edit.efi and nano.efi are two tiny mains around it; the host tests call it directly. */
int edit_main(int argc, char **argv, int style_nano);   /* argv[1] = file name; 0 ok, 1 could not start */
#endif
