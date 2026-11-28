int printf(char *fmt, ...);
void *fopen(char *path, char *mode);
long fread(void *p, long size, long n, void *f);
long fwrite(void *p, long size, long n, void *f);
int fseek(void *f, long off, int whence);
long ftell(void *f);
int fclose(void *f);
int main() {
  void *f = fopen("qtest.tmp", "w");
  char buf[32];
  long n; long size;
  if (!f) { printf("cannot create\n"); return 1; }
  fwrite("line one\nline two\n", 1, 18, f);
  fclose(f);
  f = fopen("qtest.tmp", "r");
  if (!f) { printf("cannot open\n"); return 2; }
  fseek(f, 0, 2); size = ftell(f); fseek(f, 5, 0);
  n = fread(buf, 1, 3, f); buf[n] = 0;
  printf("size=%ld read=%ld '%s' pos=%ld\n", size, n, buf, ftell(f));
  fclose(f);
  if (fopen("does-not-exist.xyz", "r")) { printf("unexpected\n"); return 3; }
  printf("ok\n");
  return 0;
}
