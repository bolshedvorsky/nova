#ifndef EDIT_H
#define EDIT_H
#include "fs.h"
/* Full-screen text editor. Edits `f` in a private buffer; returns 1 if the file was saved. */
int edit_file(File *f);
int edit_file_nano(File *f, int is_new);       /* same editor with nano's keys and key bar */
#endif
