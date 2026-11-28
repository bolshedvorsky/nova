/*
 * Quine runtime for Nova (UEFI, aarch64). Compiled together with every program by qcc.
 * Written in Quine's own C subset: UEFI services are reached with the intrinsic
 * __call(fn, a0..a5) (indirect AAPCS64 call) and variadic functions read their arguments
 * with __vargs() (address of the caller's stack-passed variadic slots).
 *
 *   efi_main(image, systab)   entry point: builds argc/argv from the load options, calls main
 *   console                   printf puts putchar fprintf(stdout/stderr) getchar
 *   memory                    malloc calloc realloc free (size classes over UEFI pool chunks)
 *   strings                   str* mem* atoi abs ...
 *   files                     fopen fread fwrite fseek ftell fclose remove (UEFI file protocol)
 *   process                   exit
 *
 * UEFI layouts used: SystemTable ConIn@0x30 ConOut@0x40 BootServices@0x60;
 * BootServices function slots start at byte 24 (AllocatePool 5, FreePool 6, HandleProtocol 16,
 * Exit 24, LocateProtocol 37); file protocol Open@8 Close@16 Delete@24 Read@32 Write@40
 * GetPosition@48 SetPosition@56.
 */

long rt_image;
long rt_st;
long rt_bs;
long rt_con;
long rt_cin;
long rt_root;
void *__stdoutp = 1;
void *__stderrp = 2;

void *malloc(long n);
void free(void *p);
void *memcpy(void *d, void *s, long n);
void *memset(void *d, int c, long n);
long strlen(char *s);
void exit(int code);
int main(int argc, char **argv);

/* ---- raw memory access ---- */

long ld64(long a) {
  return *(long *)a;
}

long ld32(long a) {
  return *(int *)a;
}

void st64(long a, long v) {
  *(long *)a = v;
}

long bs_fn(int slot) {
  return ld64(rt_bs + 24 + 8 * slot);
}

/* ---- strings and memory ---- */

long strlen(char *s) {
  long n = 0;
  while (s[n]) n++;
  return n;
}

void *memcpy(void *d, void *s, long n) {
  char *a = d;
  char *b = s;
  long i = 0;
  if (((long)a & 7) == 0 && ((long)b & 7) == 0) {
    while (i + 8 <= n) {
      *(long *)(a + i) = *(long *)(b + i);
      i += 8;
    }
  }
  while (i < n) {
    a[i] = b[i];
    i++;
  }
  return d;
}

void *memmove(void *d, void *s, long n) {
  char *a = d;
  char *b = s;
  long i;
  if (a < b) {
    i = 0;
    while (i < n) {
      a[i] = b[i];
      i++;
    }
  } else {
    i = n;
    while (i > 0) {
      i--;
      a[i] = b[i];
    }
  }
  return d;
}

void *memset(void *d, int c, long n) {
  char *a = d;
  long i = 0;
  if (c == 0 && ((long)a & 7) == 0) {
    while (i + 8 <= n) {
      *(long *)(a + i) = 0;
      i += 8;
    }
  }
  while (i < n) {
    a[i] = c;
    i++;
  }
  return d;
}

int memcmp(void *x, void *y, long n) {
  char *a = x;
  char *b = y;
  long i = 0;
  while (i < n) {
    if (a[i] != b[i]) return (a[i] & 255) - (b[i] & 255);
    i++;
  }
  return 0;
}

int strcmp(char *a, char *b) {
  while (*a && *a == *b) {
    a++;
    b++;
  }
  return (*a & 255) - (*b & 255);
}

int strncmp(char *a, char *b, long n) {
  while (n > 0) {
    if (*a != *b) return (*a & 255) - (*b & 255);
    if (!*a) return 0;
    a++;
    b++;
    n--;
  }
  return 0;
}

char *strcpy(char *d, char *s) {
  long i = 0;
  while (s[i]) {
    d[i] = s[i];
    i++;
  }
  d[i] = 0;
  return d;
}

char *strncpy(char *d, char *s, long n) {
  long i = 0;
  while (i < n && s[i]) {
    d[i] = s[i];
    i++;
  }
  while (i < n) {
    d[i] = 0;
    i++;
  }
  return d;
}

char *strcat(char *d, char *s) {
  strcpy(d + strlen(d), s);
  return d;
}

char *strchr(char *s, int c) {
  while (1) {
    if (*s == c) return s;
    if (!*s) return 0;
    s++;
  }
  return 0;
}

char *strrchr(char *s, int c) {
  char *r = 0;
  while (1) {
    if (*s == c) r = s;
    if (!*s) return r;
    s++;
  }
  return 0;
}

char *strstr(char *h, char *n) {
  long nl = strlen(n);
  if (nl == 0) return h;
  while (*h) {
    if (strncmp(h, n, nl) == 0) return h;
    h++;
  }
  return 0;
}

int abs(int v) {
  if (v < 0) return -v;
  return v;
}

int isdigit(int c) { return c >= '0' && c <= '9'; }
int isalpha(int c) { return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z'); }
int isalnum(int c) { return isdigit(c) || isalpha(c); }
int isspace(int c) { return c == ' ' || (c >= 9 && c <= 13); }
int toupper(int c) { if (c >= 'a' && c <= 'z') return c - 32; return c; }
int tolower(int c) { if (c >= 'A' && c <= 'Z') return c + 32; return c; }

long atol(char *s) {
  long v = 0;
  int neg = 0;
  while (isspace(*s)) s++;
  if (*s == '-') {
    neg = 1;
    s++;
  } else if (*s == '+') s++;
  while (isdigit(*s)) {
    v = v * 10 + (*s - '0');
    s++;
  }
  if (neg) return -v;
  return v;
}

int atoi(char *s) {
  return atol(s);
}

long rt_seed = 1;

void srand(int s) {
  rt_seed = s;
}

int rand() {
  rt_seed = (rt_seed * 1103515245 + 12345) & 0x7fffffff;
  return rt_seed;
}

/* ---- heap: size classes carved from 4 MB UEFI pool chunks; huge blocks go to the pool ---- */

long heap_cur;
long heap_end;
long free_lists[64];

void *malloc(long n) {
  long sz;
  long cls;
  long blk;
  long p;
  if (n < 1) n = 1;
  if (n > 1048576) {
    long got = 0;
    if (__call(bs_fn(5), 2, n + 16, &got) != 0 || got == 0) return 0;
    blk = got;                       /* header (size, -1) in front of the user block */
    st64(blk, n);
    st64(blk + 8, -1);
    return (void *)(blk + 16);
  }
  if (n <= 512) {
    sz = (n + 15) / 16 * 16;
    cls = sz / 16;
  } else {
    sz = 1024;
    cls = 33;
    while (sz < n) {
      sz = sz * 2;
      cls++;
    }
  }
  if (free_lists[cls]) {
    p = free_lists[cls];
    free_lists[cls] = ld64(p);
    return (void *)p;
  }
  if (heap_cur + sz + 16 > heap_end) {
    long chunk = 0;
    if (__call(bs_fn(5), 2, 4194304 + 16, &chunk) != 0 || chunk == 0) return 0;
    heap_cur = (chunk + 15) / 16 * 16;
    heap_end = chunk + 4194304 + 16;
  }
  blk = heap_cur;
  heap_cur += sz + 16;
  st64(blk, sz);
  st64(blk + 8, cls);
  return (void *)(blk + 16);
}

void free(void *p) {
  long blk;
  long cls;
  if (!p) return;
  blk = (long)p - 16;
  cls = ld64(blk + 8);
  if (cls < 0) {
    __call(bs_fn(6), blk);
    return;
  }
  st64((long)p, free_lists[cls]);
  free_lists[cls] = (long)p;
}

void *calloc(long n, long m) {
  long total = n * m;
  void *p = malloc(total);
  if (p) memset(p, 0, total);
  return p;
}

void *realloc(void *p, long n) {
  long old;
  void *q;
  if (!p) return malloc(n);
  old = ld64((long)p - 16);
  if (n <= old) return p;
  q = malloc(n);
  if (!q) return 0;
  memcpy(q, p, old);
  free(p);
  return q;
}

/* ---- console ---- */

void con_write(char *s, long n) {
  char b[512];
  long i = 0;
  long k = 0;
  while (i < n) {
    int c = s[i] & 255;
    if (c == 10) {
      b[k] = 13;
      b[k + 1] = 0;
      k += 2;
    }
    b[k] = c;
    b[k + 1] = 0;
    k += 2;
    i++;
    if (k >= 500) {
      b[k] = 0;
      b[k + 1] = 0;
      __call(ld64(rt_con + 8), rt_con, b);
      k = 0;
    }
  }
  if (k > 0) {
    b[k] = 0;
    b[k + 1] = 0;
    __call(ld64(rt_con + 8), rt_con, b);
  }
}

int putchar(int c) {
  char ch = c;
  con_write(&ch, 1);
  return c;
}

int puts(char *s) {
  con_write(s, strlen(s));
  con_write("\n", 1);
  return 0;
}

int getchar() {
  long key[1];
  while (1) {
    long st = __call(ld64(rt_cin + 8), rt_cin, key);
    if (st == 0) {
      long ch = (key[0] >> 16) & 65535;
      if (ch == 13) ch = 10;
      if (ch != 0) return ch;
    }
  }
  return -1;
}

/* ---- files (UEFI simple file system / file protocol) ---- */

struct File {
  long h;
  long size;
  long mode;
};

long open_root() {
  long g[2];
  long sfs = 0;
  long root = 0;
  if (rt_root) return rt_root;
  g[0] = 0x11D26459964E5B22;
  g[1] = 0x3B7269C9A000398E;
  if (__call(bs_fn(37), g, 0, &sfs) != 0 || sfs == 0) return 0;
  if (__call(ld64(sfs + 8), sfs, &root) != 0) return 0;
  rt_root = root;
  return root;
}

/* opens path (UTF-8 -> UCS-2, '/' -> '\') with the given UEFI mode; returns the handle or 0 */
long efi_open(char *path, long mode) {
  long root = open_root();
  char w[512];
  long h = 0;
  long i = 0;
  if (!root) return 0;
  while (path[0] == '.' && path[1] == '/') path += 2;
  while (path[0] == '/') path++;
  while (path[i] && i < 250) {
    int c = path[i] & 255;
    if (c == '/') c = '\\';
    w[2 * i] = c;
    w[2 * i + 1] = 0;
    i++;
  }
  w[2 * i] = 0;
  w[2 * i + 1] = 0;
  if (__call(ld64(root + 8), root, &h, w, mode, 0) != 0) return 0;
  return h;
}

long file_pos(long h) {
  long pos = 0;
  __call(ld64(h + 48), h, &pos);
  return pos;
}

void *fopen(char *path, char *mode) {
  struct File *f;
  long h;
  long size = 0;
  if (mode[0] == 'r') {
    if (mode[1] == '+') h = efi_open(path, 3);
    else h = efi_open(path, 1);
  } else if (mode[0] == 'w') {
    h = efi_open(path, 3);
    if (h) __call(ld64(h + 24), h);              /* Delete: no truncate in UEFI, so remove and recreate */
    h = efi_open(path, 0x8000000000000003);
  } else if (mode[0] == 'a') {
    h = efi_open(path, 0x8000000000000003);
  } else return 0;
  if (!h) return 0;
  __call(ld64(h + 56), h, -1);                    /* seek to the end to learn the size */
  size = file_pos(h);
  if (mode[0] != 'a') __call(ld64(h + 56), h, 0);
  f = calloc(1, sizeof(struct File));
  f->h = h;
  f->size = size;
  f->mode = mode[0];
  return f;
}

int fclose(void *fp) {
  struct File *f = fp;
  if (!f || (long)f < 4) return 0;
  __call(ld64(f->h + 16), f->h);
  free(f);
  return 0;
}

long fread(void *p, long size, long n, void *fp) {
  struct File *f = fp;
  long want = size * n;
  if (!f || (long)f < 4 || size <= 0) return 0;
  if (__call(ld64(f->h + 32), f->h, &want, p) != 0) return 0;
  return want / size;
}

long fwrite(void *p, long size, long n, void *fp) {
  struct File *f = fp;
  long want = size * n;
  if (!f) return 0;
  if ((long)f < 4) {
    con_write(p, want);
    return n;
  }
  if (__call(ld64(f->h + 40), f->h, &want, p) != 0) return 0;
  if (file_pos(f->h) > f->size) f->size = file_pos(f->h);
  if (size == 0) return 0;
  return want / size;
}

int fseek(void *fp, long off, int whence) {
  struct File *f = fp;
  long pos = off;
  if (!f || (long)f < 4) return -1;
  if (whence == 1) pos = file_pos(f->h) + off;
  else if (whence == 2) pos = f->size + off;
  if (pos < 0) return -1;
  if (__call(ld64(f->h + 56), f->h, pos) != 0) return -1;
  return 0;
}

long ftell(void *fp) {
  struct File *f = fp;
  if (!f || (long)f < 4) return -1;
  return file_pos(f->h);
}

int fflush(void *fp) {
  return 0;
}

int fputs(char *s, void *fp) {
  fwrite(s, 1, strlen(s), fp);
  return 0;
}

int fputc(int c, void *fp) {
  char ch = c;
  fwrite(&ch, 1, 1, fp);
  return c;
}

int fgetc(void *fp) {
  char ch;
  if (fread(&ch, 1, 1, fp) != 1) return -1;
  return ch & 255;
}

int remove(char *path) {
  long h = efi_open(path, 3);
  if (!h) return -1;
  __call(ld64(h + 24), h);
  return 0;
}

/* ---- formatted output ---- */

char *f_dst;
long f_cap;
long f_len;

void f_put(int c) {
  if (f_dst && f_len + 1 < f_cap) f_dst[f_len] = c;
  f_len++;
}

void f_pad(int c, long n) {
  while (n > 0) {
    f_put(c);
    n--;
  }
}

/* v is treated as an unsigned 64-bit pattern */
void f_num(long v, int base, int upper, int neg, long width, int left, int zero, long prec) {
  char t[72];
  int n = 0;
  long len;
  long q;
  while (v != 0) {
    int d;
    if (base == 16) {
      d = v & 15;
      v = (v >> 4) & 0x0FFFFFFFFFFFFFFF;
    } else if (base == 8) {
      d = v & 7;
      v = (v >> 3) & 0x1FFFFFFFFFFFFFFF;
    } else if (v > 0) {
      d = v % 10;
      v = v / 10;
    } else {
      q = ((v >> 1) & 0x7FFFFFFFFFFFFFFF) / 5;
      d = v - q * 10;
      v = q;
    }
    if (d < 10) t[n] = '0' + d;
    else if (upper) t[n] = 'A' + d - 10;
    else t[n] = 'a' + d - 10;
    n++;
  }
  if (n == 0) {
    t[0] = '0';
    n = 1;
  }
  while (n < prec) {
    t[n] = '0';
    n++;
  }
  len = n;
  if (neg) len++;
  if (!left && !zero) f_pad(' ', width - len);
  if (neg) f_put('-');
  if (!left && zero) f_pad('0', width - len);
  while (n > 0) {
    n--;
    f_put(t[n]);
  }
  if (left) f_pad(' ', width - len);
}

long fmt_core(char *dst, long cap, char *f, long *va) {
  long k = 0;
  f_dst = dst;
  f_cap = cap;
  f_len = 0;
  while (*f) {
    int left = 0;
    int zero = 0;
    long width = 0;
    long prec = -1;
    int lng = 0;
    int c;
    long v;
    if (*f != '%') {
      f_put(*f);
      f++;
      continue;
    }
    f++;
    while (*f == '-' || *f == '0' || *f == '+' || *f == ' ' || *f == '#') {
      if (*f == '-') left = 1;
      if (*f == '0') zero = 1;
      f++;
    }
    if (*f == '*') {
      width = va[k];
      k++;
      f++;
      if (width < 0) {
        left = 1;
        width = -width;
      }
    } else {
      while (*f >= '0' && *f <= '9') {
        width = width * 10 + (*f - '0');
        f++;
      }
    }
    if (*f == '.') {
      f++;
      prec = 0;
      if (*f == '*') {
        prec = va[k];
        k++;
        f++;
      } else {
        while (*f >= '0' && *f <= '9') {
          prec = prec * 10 + (*f - '0');
          f++;
        }
      }
    }
    while (*f == 'l' || *f == 'z' || *f == 'h' || *f == 'j' || *f == 't') {
      if (*f != 'h') lng = 1;
      f++;
    }
    c = *f;
    if (!c) break;
    f++;
    if (c == '%') {
      f_put('%');
    } else if (c == 'd' || c == 'i') {
      v = va[k];
      k++;
      if (!lng) v = (int)v;
      if (v < 0) f_num(-v, 10, 0, 1, width, left, zero && prec < 0, prec);
      else f_num(v, 10, 0, 0, width, left, zero && prec < 0, prec);
    } else if (c == 'u' || c == 'x' || c == 'X' || c == 'o' || c == 'p') {
      int base = 10;
      v = va[k];
      k++;
      if (c == 'x' || c == 'X' || c == 'p') base = 16;
      if (c == 'o') base = 8;
      if (!lng && c != 'p') v = v & 0xFFFFFFFF;
      if (c == 'p') {
        f_put('0');
        f_put('x');
        width -= 2;
      }
      f_num(v, base, c == 'X', 0, width, left, zero && prec < 0, prec);
    } else if (c == 'c') {
      v = va[k];
      k++;
      if (!left) f_pad(' ', width - 1);
      f_put(v);
      if (left) f_pad(' ', width - 1);
    } else if (c == 's') {
      char *s = (char *)va[k];
      long n;
      k++;
      if (!s) s = "(null)";
      n = strlen(s);
      if (prec >= 0 && n > prec) n = prec;
      if (!left) f_pad(' ', width - n);
      {
        long i = 0;
        while (i < n) {
          f_put(s[i]);
          i++;
        }
      }
      if (left) f_pad(' ', width - n);
    } else {
      f_put('%');
      f_put(c);
    }
  }
  if (f_dst && f_cap > 0) {
    long e = f_len;
    if (e > f_cap - 1) e = f_cap - 1;
    f_dst[e] = 0;
  }
  return f_len;
}

int vprint_to(void *fp, char *fmt, long *va) {
  long n = fmt_core(0, 0, fmt, va);
  char *buf = malloc(n + 1);
  fmt_core(buf, n + 1, fmt, va);
  fwrite(buf, 1, n, fp);
  free(buf);
  return n;
}

int printf(char *fmt, ...) {
  return vprint_to(__stdoutp, fmt, __vargs());
}

int fprintf(void *fp, char *fmt, ...) {
  return vprint_to(fp, fmt, __vargs());
}

int sprintf(char *buf, char *fmt, ...) {
  return fmt_core(buf, 1073741824, fmt, __vargs());
}

int snprintf(char *buf, long n, char *fmt, ...) {
  return fmt_core(buf, n, fmt, __vargs());
}

/* ---- process ---- */

void exit(int code) {
  __call(bs_fn(24), rt_image, code, 0, 0);
  while (1) {}
}

void abort() {
  con_write("abort()\n", 8);
  exit(1);
}

/* UTF-16 load options -> argc/argv (words split on spaces, "double quotes" group) */
long efi_main(long image, long st) {
  long g[2];
  long li = 0;
  long opts;
  long optsize;
  char *cmd;
  char **argv;
  int argc = 0;
  long i;
  long n = 0;
  rt_image = image;
  rt_st = st;
  rt_cin = ld64(st + 0x30);
  rt_con = ld64(st + 0x40);
  rt_bs = ld64(st + 0x60);
  g[0] = 0x11D295625B1B31A1;
  g[1] = 0x3B7269C9A0003F8E;
  argv = calloc(66, 8);
  cmd = calloc(1, 1024);
  if (__call(bs_fn(16), image, g, &li) == 0 && li != 0) {
    opts = ld64(li + 56);
    optsize = ld32(li + 48);
    if (opts != 0) {
      i = 0;
      while (i < optsize / 2 && i < 1000) {
        long ch = (*(char *)(opts + 2 * i) & 255) | ((*(char *)(opts + 2 * i + 1) & 255) << 8);
        if (ch == 0) break;
        if (ch > 255) ch = '?';
        cmd[n] = ch;
        n++;
        i++;
      }
    }
  }
  cmd[n] = 0;
  i = 0;
  while (cmd[i] && argc < 64) {
    while (cmd[i] == ' ') i++;
    if (!cmd[i]) break;
    if (cmd[i] == '"') {
      i++;
      argv[argc] = cmd + i;
      while (cmd[i] && cmd[i] != '"') i++;
    } else {
      argv[argc] = cmd + i;
      while (cmd[i] && cmd[i] != ' ') i++;
    }
    argc++;
    if (cmd[i]) {
      cmd[i] = 0;
      i++;
    }
  }
  if (argc == 0) {
    argv[0] = "prog";
    argc = 1;
  }
  return main(argc, argv);
}
