void dump_strings() {
  struct StrLit *s = strs;
  printf("\t.section __TEXT,__const\n");
  while (s) {
    int i = 0;
    printf("Ls%d:\n\t.ascii \"", s->id);
    while (i < s->len) {
      int c = s->s[i];
      if (c < 0) c += 256;
      if (c >= 32 && c < 127 && c != '"' && c != '\\') putchar(c);
      else printf("\\%03o", c);
      i++;
    }
    printf("\"\n\t.byte 0\n");
    s = s->next;
  }
}

