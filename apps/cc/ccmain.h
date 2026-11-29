#ifndef CCMAIN_H
#define CCMAIN_H
/* The MiniC programs (ccmain.c). /apps/cc.efi and /apps/run.efi are one-line mains around it; the host tests call it
 * directly. argv[1] = the source file (".c" is optional); more arguments are accepted and ignored (main() takes none). */
int cc_main(int argc, char **argv, int do_run);   /* do_run 0: compile only ("cc"), 1: compile and run ("run") */
#endif
