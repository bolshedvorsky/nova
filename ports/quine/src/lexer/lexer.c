/* ---- lexer ---- */

int is_alpha(int c) {
  return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_';
}

int is_digit(int c) {
  return c >= '0' && c <= '9';
}

int is_alnum(int c) {
  return is_alpha(c) || is_digit(c);
}

int hex_val(int c) {
  if (c >= '0' && c <= '9') return c - '0';
  if (c >= 'a' && c <= 'f') return c - 'a' + 10;
  if (c >= 'A' && c <= 'F') return c - 'A' + 10;
  return -1;
}

struct Token *new_token(int kind, char *str, int line) {
  struct Token *t = calloc(1, sizeof(struct Token));
  t->kind = kind;
  t->str = str;
  t->line = line;
  return t;
}

/* Reads one (possibly escaped) character; advances *pp. */
int read_char(char **pp) {
  char *p = *pp;
  int c = *p;
  int v;
  p++;
  if (c != '\\') {
    *pp = p;
    return c;
  }
  c = *p;
  p++;
  if (c == 'n') v = 10;
  else if (c == 't') v = 9;
  else if (c == 'r') v = 13;
  else if (c == 'a') v = 7;
  else if (c == 'b') v = 8;
  else if (c == 'f') v = 12;
  else if (c == 'v') v = 11;
  else if (c == 'e') v = 27;
  else if (c >= '0' && c <= '7') {
    int k = 0;
    v = c - '0';
    while (k < 2 && *p >= '0' && *p <= '7') {
      v = v * 8 + (*p - '0');
      p++;
      k++;
    }
  } else if (c == 'x') {
    v = 0;
    while (hex_val(*p) >= 0) {
      v = v * 16 + hex_val(*p);
      p++;
    }
  } else v = c;
  *pp = p;
  return v;
}

/* Tokenizes text p, appending to the list ending at cur. Returns the new last token.
   dir is the directory of the file being read; used to resolve #include "...". */
struct Token *tokenize_into(char *p, char *dir, struct Token *cur) {
  int line = 1;
  while (*p) {
    if (*p == '\n') { line++; p++; continue; }
    if (*p == ' ' || *p == '\t' || *p == '\r') { p++; continue; }
    if (p[0] == '/' && p[1] == '/') {
      while (*p && *p != '\n') p++;
      continue;
    }
    if (p[0] == '/' && p[1] == '*') {
      p += 2;
      while (*p && !(p[0] == '*' && p[1] == '/')) {
        if (*p == '\n') line++;
        p++;
      }
      if (*p) p += 2;
      continue;
    }
    if (*p == '#') {
      if (strncmp(p, "#include", 8) == 0) {
        char *q = p + 8;
        while (*q == ' ') q++;
        if (*q == '"') {
          char *start = q + 1;
          char *path;
          q++;
          while (*q && *q != '"') q++;
          path = join_path(dir, copy_str(start, q - start));
          cur = tokenize_into(read_file(path), dir_of(path), cur);
        }
      }
      while (*p && *p != '\n') p++;
      continue;
    }
    if (is_digit(*p)) {
      long v = 0;
      if (p[0] == '0' && (p[1] == 'x' || p[1] == 'X')) {
        p += 2;
        while (hex_val(*p) >= 0) {
          v = v * 16 + hex_val(*p);
          p++;
        }
      } else {
        while (is_digit(*p)) {
          v = v * 10 + (*p - '0');
          p++;
        }
      }
      while (*p == 'L' || *p == 'l' || *p == 'U' || *p == 'u') p++;
      cur->next = new_token(TK_NUM, 0, line);
      cur = cur->next;
      cur->val = v;
      continue;
    }
    if (*p == '\'') {
      p++;
      cur->next = new_token(TK_NUM, 0, line);
      cur = cur->next;
      cur->val = read_char(&p);
      if (*p != '\'') fail("unterminated character literal");
      p++;
      continue;
    }
    if (*p == '"') {
      char *q = p + 1;
      char *buf;
      int n = 0;
      while (*q != '"') {
        if (*q == 0) fail("unterminated string literal");
        if (*q == '\\') q++;
        q++;
      }
      buf = calloc(1, q - p + 1);
      p++;
      while (*p != '"') {
        buf[n] = read_char(&p);
        n++;
      }
      p++;
      cur->next = new_token(TK_STR, buf, line);
      cur = cur->next;
      cur->len = n;
      continue;
    }
    if (is_alpha(*p)) {
      char *q = p;
      while (is_alnum(*p)) p++;
      cur->next = new_token(TK_IDENT, copy_str(q, p - q), line);
      cur = cur->next;
      continue;
    }
    {
      char *two = "->++--<<>><=>===!=&&||+=-=*=/=%=&=|=^=";
      int n = 0;
      int i = 0;
      if (strncmp(p, "<<=", 3) == 0 || strncmp(p, ">>=", 3) == 0 || strncmp(p, "...", 3) == 0) {
        n = 3;
      } else {
        while (two[i]) {
          if (strncmp(p, two + i, 2) == 0) { n = 2; break; }
          i += 2;
        }
      }
      if (n == 0) n = 1;
      cur->next = new_token(TK_PUNCT, copy_str(p, n), line);
      cur = cur->next;
      p += n;
    }
  }
  return cur;
}

struct Token *tokenize_file(char *path) {
  struct Token head;
  struct Token *last;
  head.next = 0;
  last = tokenize_into(read_file(path), dir_of(path), &head);
  last->next = new_token(TK_EOF, "<eof>", 0);
  return head.next;
}
