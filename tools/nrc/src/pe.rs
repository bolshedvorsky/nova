// pe.rs - PE32+ writer for an aarch64 UEFI application (same conventions as lld-link /subsystem:efi_application /base:0):
// image base 0, section alignment 0x1000, file alignment 0x200, machine 0xAA64, subsystem 10.
// Sections: .text (code, RX) and .data (initialised data with the bss as its zero tail, RW).

static mut PE: *mut u8 = 0 as *mut u8;

unsafe fn pw(off: i64, v: i64, n: i64) {
    let mut i: i64 = 0;
    while i < n {
        *PE.add((off + i) as usize) = ((v >> (8 * i)) & 255) as u8;
        i += 1;
    }
}

unsafe fn pe_write(path: *const u8, entry: i64) {
    let text_raw = align_up(CODE_LEN, 512);
    let data_init = align_up(DATA_LEN, 16);
    let data_vsize = data_init + BSS_LEN;
    let data_raw = align_up(DATA_LEN, 512);
    let has_data = data_vsize > 0;
    let nsec: i64 = if has_data { 2 } else { 1 };
    let hdr = align_up(0x78 + 4 + 20 + 240 + 40 * nsec, 512);
    let total = hdr + text_raw + data_raw;
    let image_end = if has_data { DATA_RVA + data_vsize } else { TEXT_RVA + CODE_LEN };
    PE = zalloc(total as usize + 16);
    *PE.add(0) = 77; // M
    *PE.add(1) = 90; // Z
    pw(2, 120, 2);
    pw(4, 1, 2);
    pw(8, 4, 2);
    pw(24, 64, 2);
    pw(60, 120, 4);
    *PE.add(120) = 80; // P
    *PE.add(121) = 69; // E
    pw(124, 0xAA64, 2); // machine: ARM64
    pw(126, nsec, 2);
    pw(140, 240, 2); // size of optional header
    pw(142, 0x22, 2); // executable, large address aware
    pw(144, 0x20B, 2); // PE32+
    pw(146, 14, 1);
    pw(148, text_raw, 4); // size of code
    pw(152, data_raw, 4); // size of initialised data
    pw(160, entry, 4); // entry point RVA
    pw(164, TEXT_RVA, 4); // base of code
    pw(168, 0, 8); // image base
    pw(176, 4096, 4);
    pw(180, 512, 4);
    pw(184, 6, 2);
    pw(192, 6, 2);
    pw(200, align_up(image_end, 4096), 4); // size of image
    pw(204, hdr, 4);
    pw(212, 10, 2); // subsystem: EFI application
    pw(214, 0x8160, 2); // dll characteristics
    pw(216, 0x100000, 8);
    pw(224, 0x1000, 8);
    pw(232, 0x100000, 8);
    pw(240, 0x1000, 8);
    pw(252, 16, 4); // data directories
    // section headers at 384
    let h = 384;
    memcpy(PE.add(h as usize), b".text\0".as_ptr(), 6);
    pw(h + 8, CODE_LEN, 4);
    pw(h + 12, TEXT_RVA, 4);
    pw(h + 16, text_raw, 4);
    pw(h + 20, hdr, 4);
    pw(h + 36, 0x60000020, 4);
    memcpy(PE.add(hdr as usize), CODE, CODE_LEN as usize);
    if has_data {
        let h2 = 384 + 40;
        memcpy(PE.add(h2 as usize), b".data\0".as_ptr(), 6);
        pw(h2 + 8, data_vsize, 4);
        pw(h2 + 12, DATA_RVA, 4);
        pw(h2 + 16, data_raw, 4);
        pw(h2 + 20, hdr + text_raw, 4);
        pw(h2 + 36, 0xC0000040, 4);
        memcpy(PE.add((hdr + text_raw) as usize), DATA, DATA_LEN as usize);
    }
    write_file(path, PE, total as usize);
}
