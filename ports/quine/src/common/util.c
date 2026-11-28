/* ---- errors & helpers ---- */

void fail(char *msg) {
  int line = 0;
  if (tok) line = tok->line;
  fprintf(__stderrp, "error: line %d: %s\n", line, msg);
  exit(1);
}

void fail_s(char *msg, char *s) {
  int line = 0;
  if (tok) line = tok->line;
  fprintf(__stderrp, "error: line %d: %s '%s'\n", line, msg, s);
  exit(1);
}

int align_to(int n, int a) {
  return (n + a - 1) / a * a;
}

char *copy_str(char *s, int n) {
  char *r = calloc(1, n + 1);
  memcpy(r, s, n);
  r[n] = 0;
  return r;
}

int str_eq(char *a, char *b) {
  return strcmp(a, b) == 0;
}

char *read_file(char *path) {
  void *f = fopen(path, "r");
  long size;
  char *buf;
  if (!f) fail_s("cannot open", path);
  fseek(f, 0, 2);
  size = ftell(f);
  fseek(f, 0, 0);
  buf = calloc(1, size + 2);
  fread(buf, 1, size, f);
  fclose(f);
  return buf;
}


/* "a/b/c.c" -> "a/b/"   (empty string if there is no directory part) */
char *dir_of(char *path) {
  long n = strlen(path);
  while (n > 0 && path[n - 1] != '/') n--;
  return copy_str(path, n);
}

char *join_path(char *dir, char *name) {
  long a = strlen(dir);
  long b = strlen(name);
  char *r = calloc(1, a + b + 1);
  memcpy(r, dir, a);
  memcpy(r + a, name, b);
  return r;
}
