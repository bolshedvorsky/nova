/* ---- PE32+ writer for an aarch64 UEFI application ----
   Same conventions as `lld-link /subsystem:efi_application /base:0 /filealign:512`:
   image base 0, section alignment 0x1000, file alignment 0x200, machine 0xAA64, subsystem 10,
   no checksum. Sections: .text (RX), .rdata (R), .data (RW, with the bss as its zero tail) and
   .reloc (DIR64 base relocations, only when the program contains absolute addresses). */

char *pe_buf;

void pe_w(long off, long v, int n) {
  int i = 0;
  while (i < n) {
    pe_buf[off + i] = v >> (8 * i);
    i++;
  }
}

long pe_align(long n, long a) {
  return (n + a - 1) / a * a;
}

/* builds the .reloc section body; returns its size (0 if no relocations) */
long build_reloc(char **out) {
  char *r;
  long size = 0;
  long i = 0;
  if (nreloc == 0) return 0;
  r = calloc(1, nreloc * 2 + (nreloc / 1 + 1) * 8 + 64);
  while (i < nreloc) {
    long page = reloc_rva[i] / 4096 * 4096;
    long start = size;
    long cnt = 0;
    size += 8;
    while (i < nreloc && reloc_rva[i] / 4096 * 4096 == page) {
      long e = (10 << 12) | (reloc_rva[i] - page);
      r[size] = e;
      r[size + 1] = e >> 8;
      size += 2;
      cnt++;
      i++;
    }
    if (cnt % 2 == 1) size += 2;           /* pad the block to 4 bytes (an ABSOLUTE entry) */
    r[start] = page;
    r[start + 1] = page >> 8;
    r[start + 2] = page >> 16;
    r[start + 3] = page >> 24;
    r[start + 4] = (size - start);
    r[start + 5] = (size - start) >> 8;
    r[start + 6] = (size - start) >> 16;
    r[start + 7] = (size - start) >> 24;
  }
  *out = r;
  return size;
}

void pe_write(char *path, char *entry_sym) {
  char *rbuf = 0;
  long rsize;
  long nsec = 0;
  long hdr;
  long entry;
  long fpos;
  long total;
  long data_vsize;
  long image_end;
  long i;
  long init_size = 0;
  char *names[4];
  long rvas[4];
  long vsizes[4];
  long rawsz[4];
  long rawoff[4];
  long chars[4];
  char *srcs[4];
  long srclen[4];
  void *f;

  entry = sym_addr(sym_get(entry_sym));
  rsize = build_reloc(&rbuf);
  data_vsize = (sec_rva[SEC_BSS] - sec_rva[SEC_DATA]) + slen[SEC_BSS];

  names[nsec] = ".text";
  rvas[nsec] = sec_rva[SEC_TEXT];
  vsizes[nsec] = slen[SEC_TEXT];
  srcs[nsec] = sbuf[SEC_TEXT];
  srclen[nsec] = slen[SEC_TEXT];
  chars[nsec] = 0x60000020;
  nsec++;
  if (slen[SEC_RDATA] > 0) {
    names[nsec] = ".rdata";
    rvas[nsec] = sec_rva[SEC_RDATA];
    vsizes[nsec] = slen[SEC_RDATA];
    srcs[nsec] = sbuf[SEC_RDATA];
    srclen[nsec] = slen[SEC_RDATA];
    chars[nsec] = 0x40000040;
    nsec++;
  }
  if (slen[SEC_DATA] > 0 || slen[SEC_BSS] > 0) {
    names[nsec] = ".data";
    rvas[nsec] = sec_rva[SEC_DATA];
    vsizes[nsec] = data_vsize;
    srcs[nsec] = sbuf[SEC_DATA];
    srclen[nsec] = slen[SEC_DATA];
    chars[nsec] = 0xC0000040;
    nsec++;
  }
  image_end = sec_rva[SEC_BSS] + slen[SEC_BSS];
  if (rsize > 0) {
    long rva = pe_align(image_end, 4096);
    names[nsec] = ".reloc";
    rvas[nsec] = rva;
    vsizes[nsec] = rsize;
    srcs[nsec] = rbuf;
    srclen[nsec] = rsize;
    chars[nsec] = 0x42000040;
    image_end = rva + rsize;
    nsec++;
  }

  hdr = pe_align(0x78 + 4 + 20 + 240 + 40 * nsec, 512);
  fpos = hdr;
  i = 0;
  while (i < nsec) {
    rawsz[i] = pe_align(srclen[i], 512);
    rawoff[i] = fpos;
    if (rawsz[i] == 0) rawoff[i] = 0;
    fpos += rawsz[i];
    if (i > 0) init_size += rawsz[i];
    i++;
  }
  total = fpos;
  pe_buf = calloc(1, total + 16);

  /* DOS header + stub */
  pe_buf[0] = 'M';
  pe_buf[1] = 'Z';
  pe_w(2, 120, 2);          /* bytes in the last page */
  pe_w(4, 1, 2);            /* pages */
  pe_w(8, 4, 2);            /* header paragraphs */
  pe_w(24, 64, 2);          /* relocation table offset */
  pe_w(60, 120, 4);         /* e_lfanew */
  {
    char *stub = "\016\037\272\016\000\264\011\315\041\270\001\114\315\041This program cannot be run in DOS mode.$";
    long n = 14 + 39 + 1;
    i = 0;
    while (i < n) {
      pe_buf[64 + i] = stub[i];
      i++;
    }
  }
  /* PE signature, COFF header */
  pe_buf[120] = 'P';
  pe_buf[121] = 'E';
  pe_w(124, 0xAA64, 2);     /* machine: ARM64 */
  pe_w(126, nsec, 2);
  pe_w(140, 240, 2);        /* size of optional header */
  pe_w(142, 0x22, 2);       /* executable, large address aware */
  /* optional header (PE32+) at 144 */
  pe_w(144, 0x20B, 2);
  pe_w(146, 14, 1);         /* linker version, as lld reports */
  pe_w(148, rawsz[0], 4);   /* size of code */
  pe_w(152, init_size, 4);
  pe_w(156, 0, 4);
  pe_w(160, entry, 4);
  pe_w(164, rvas[0], 4);    /* base of code */
  pe_w(168, 0, 8);          /* image base */
  pe_w(176, 4096, 4);       /* section alignment */
  pe_w(180, 512, 4);        /* file alignment */
  pe_w(184, 6, 2);          /* OS version */
  pe_w(192, 6, 2);          /* subsystem version */
  pe_w(200, pe_align(image_end, 4096), 4);   /* size of image */
  pe_w(204, hdr, 4);        /* size of headers */
  pe_w(208, 0, 4);          /* checksum */
  pe_w(212, 10, 2);         /* subsystem: EFI application */
  pe_w(214, 0x8160, 2);     /* dll characteristics (same as lld-link) */
  pe_w(216, 0x100000, 8);   /* stack reserve */
  pe_w(224, 0x1000, 8);     /* stack commit */
  pe_w(232, 0x100000, 8);   /* heap reserve */
  pe_w(240, 0x1000, 8);     /* heap commit */
  pe_w(252, 16, 4);         /* number of data directories */
  if (rsize > 0) {
    pe_w(144 + 112 + 5 * 8, rvas[nsec - 1], 4);
    pe_w(144 + 112 + 5 * 8 + 4, rsize, 4);
  }
  /* section headers at 384 */
  i = 0;
  while (i < nsec) {
    long h = 384 + 40 * i;
    long k = 0;
    while (names[i][k]) {
      pe_buf[h + k] = names[i][k];
      k++;
    }
    pe_w(h + 8, vsizes[i], 4);
    pe_w(h + 12, rvas[i], 4);
    pe_w(h + 16, rawsz[i], 4);
    pe_w(h + 20, rawoff[i], 4);
    pe_w(h + 36, chars[i], 4);
    if (srclen[i] > 0) memcpy(pe_buf + rawoff[i], srcs[i], srclen[i]);
    i++;
  }
  f = fopen(path, "wb");
  if (!f) fail_s("cannot create", path);
  if (fwrite(pe_buf, 1, total, f) != total) fail_s("write error on", path);
  fclose(f);
}
