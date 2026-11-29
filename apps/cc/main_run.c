/* run.efi: compile and run a C file (Ctrl-C/Esc stops). */
#include "ccmain.h"
int main(int argc, char **argv) { return cc_main(argc, argv, 1); }
