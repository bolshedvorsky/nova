/* ---- assembly output buffer ----
   The code generator never calls printf: it appends to an in-memory buffer through
   out0..out3 (a tiny formatter: %s %d %ld %o %c, optional zero-pad width). Callers pass
   strings as (long). The buffer is then printed (quine) or handed to the assembler (qcc). */

char *obuf;
long olen;
long ocap;

void out_char(int c) {
  if (olen + 2 > ocap) {
    long ncap = ocap * 2;
    char *nb;
    if (ncap < 65536) ncap = 65536;
    nb = calloc(1, ncap);
    if (olen > 0) memcpy(nb, obuf, olen);
    obuf = nb;
    ocap = ncap;
  }
  obuf[olen] = c;
  olen++;
  obuf[olen] = 0;
}

void out_str(char *s) {
  while (*s) {
    out_char(*s);
    s++;
  }
}

void out_num(long v, int base, int width) {
  char tmp[24];
  int n = 0;
  int neg = 0;
  if (v < 0 && base == 10) {
    neg = 1;
    v = -v;
  }
  if (v == 0) {
    tmp[n] = '0';
    n++;
  }
  while (v > 0) {
    int d = v % base;
    tmp[n] = '0' + d;
    n++;
    v = v / base;
  }
  if (neg) {
    tmp[n] = '-';
    n++;
  }
  while (n < width) {
    tmp[n] = '0';
    n++;
  }
  while (n > 0) {
    n--;
    out_char(tmp[n]);
  }
}

void outf(char *f, long a, long b, long c) {
  long args[3];
  int ai = 0;
  args[0] = a;
  args[1] = b;
  args[2] = c;
  while (*f) {
    if (*f != '%') {
      out_char(*f);
      f++;
      continue;
    }
    f++;
    {
      int width = 0;
      long v;
      while (*f >= '0' && *f <= '9') {
        width = width * 10 + (*f - '0');
        f++;
      }
      if (*f == 'l') f++;
      v = args[ai];
      ai++;
      if (*f == 's') out_str((char *)v);
      else if (*f == 'd') out_num(v, 10, 0);
      else if (*f == 'o') out_num(v, 8, width);
      else if (*f == 'c') out_char(v);
      else fail("bad output format");
      f++;
    }
  }
}

void out0(char *f) { outf(f, 0, 0, 0); }
void out1(char *f, long a) { outf(f, a, 0, 0); }
void out2(char *f, long a, long b) { outf(f, a, b, 0); }
void out3(char *f, long a, long b, long c) { outf(f, a, b, c); }
