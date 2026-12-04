// lexer.rs - source text to tokens. include!("f.rs") splices another file's tokens in place;
// include_bytes!("f") becomes a byte-string token holding the file.

unsafe fn is_alpha(c: u8) -> bool {
    (c >= 97 && c <= 122) || (c >= 65 && c <= 90) || c == 95
}
unsafe fn is_digit(c: u8) -> bool {
    c >= 48 && c <= 57
}
unsafe fn hex_val(c: u8) -> i32 {
    if c >= 48 && c <= 57 {
        return (c - 48) as i32;
    }
    if c >= 97 && c <= 102 {
        return (c - 97) as i32 + 10;
    }
    if c >= 65 && c <= 70 {
        return (c - 65) as i32 + 10;
    }
    -1
}

unsafe fn add_token(kind: i32, line: i32) -> *mut Token {
    if NTOKS >= 400000 {
        fail(b"too many tokens\0".as_ptr(), line);
    }
    let t = TOKS.add(NTOKS as usize);
    NTOKS += 1;
    (*t).kind = kind;
    (*t).line = line;
    t
}

// reads one escape after a backslash at s[*i]; returns the byte value, advances *i past it
unsafe fn read_escape(s: *const u8, i: *mut usize, line: i32) -> i32 {
    let c = *s.add(*i);
    *i += 1;
    if c == 110 {
        return 10;
    }
    if c == 114 {
        return 13;
    }
    if c == 116 {
        return 9;
    }
    if c == 48 {
        return 0;
    }
    if c == 92 || c == 39 || c == 34 {
        return c as i32;
    }
    if c == 120 {
        let h = hex_val(*s.add(*i)) * 16 + hex_val(*s.add(*i + 1));
        *i += 2;
        return h;
    }
    fail(b"bad escape\0".as_ptr(), line);
    0
}

// parses a "quoted" path at s[*i] (after optional spaces); returns it as a new string
unsafe fn quoted(s: *const u8, i: *mut usize, line: i32) -> *mut u8 {
    while *s.add(*i) == 32 {
        *i += 1;
    }
    if *s.add(*i) != 34 {
        fail(b"expected a string\0".as_ptr(), line);
    }
    *i += 1;
    let st = *i;
    while *s.add(*i) != 34 && *s.add(*i) != 0 {
        *i += 1;
    }
    let r = str_dup_n(s.add(st), *i - st);
    *i += 1;
    r
}

// skips spaces and one expected character; fails otherwise
unsafe fn expect_ch(s: *const u8, i: *mut usize, c: u8, line: i32) {
    while *s.add(*i) == 32 {
        *i += 1;
    }
    if *s.add(*i) != c {
        fail(b"malformed include\0".as_ptr(), line);
    }
    *i += 1;
}

unsafe fn int_suffix(t: *mut Token, s: *const u8, i: *mut usize) {
    // optional type suffix: u8 i32 usize ...
    if !is_alpha(*s.add(*i)) {
        return;
    }
    let st = *i;
    while is_alpha(*s.add(*i)) || is_digit(*s.add(*i)) {
        *i += 1;
    }
    let w = str_dup_n(s.add(st), *i - st);
    (*t).ty = find_type_name(w);
    if (*t).ty as usize == 0 {
        fail2(b"bad literal suffix\0".as_ptr(), w, (*t).line);
    }
}

unsafe fn tokenize(src: *const u8, dir: *const u8) {
    let s = src;
    let mut i: usize = 0;
    let mut line: i32 = first_line(CUR_FILE);
    loop {
        let c = *s.add(i);
        if c == 0 {
            break;
        }
        if c == 10 {
            line += 1;
            i += 1;
            continue;
        }
        if c == 32 || c == 9 || c == 13 {
            i += 1;
            continue;
        }
        if c == 47 && *s.add(i + 1) == 47 {
            while *s.add(i) != 10 && *s.add(i) != 0 {
                i += 1;
            }
            continue;
        }
        if c == 47 && *s.add(i + 1) == 42 {
            let mut depth = 1;
            i += 2;
            while depth > 0 && *s.add(i) != 0 {
                if *s.add(i) == 10 {
                    line += 1;
                }
                if *s.add(i) == 47 && *s.add(i + 1) == 42 {
                    depth += 1;
                    i += 2;
                } else if *s.add(i) == 42 && *s.add(i + 1) == 47 {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        // byte literal and byte string: b'x' b"..."
        if c == 98 && *s.add(i + 1) == 39 {
            let t = add_token(T_INT, line);
            i += 2;
            let mut v = *s.add(i) as i32;
            i += 1;
            if v == 92 {
                v = read_escape(s, &mut i, line);
            }
            if *s.add(i) != 39 {
                fail(b"bad byte literal\0".as_ptr(), line);
            }
            i += 1;
            (*t).val = v as i64;
            (*t).ty = TY_U8;
            continue;
        }
        if (c == 98 && *s.add(i + 1) == 34) || c == 34 {
            let t = add_token(T_STR, line);
            (*t).val = (c == 34) as i64; // "..." is a &str, b"..." bytes
            i += if c == 98 { 2 } else { 1 };
            let buf = zalloc(1024);
            let mut cap: usize = 1024;
            let mut n: usize = 0;
            let mut b = buf;
            while *s.add(i) != 34 {
                if *s.add(i) == 0 {
                    fail(b"unterminated string\0".as_ptr(), line);
                }
                if n + 2 >= cap {
                    let nb = zalloc(cap * 2);
                    memcpy(nb, b, n);
                    b = nb;
                    cap = cap * 2;
                }
                let mut v = *s.add(i) as i32;
                i += 1;
                if v == 92 {
                    v = read_escape(s, &mut i, line);
                } else if v == 10 {
                    line += 1;
                }
                *b.add(n) = v as u8;
                n += 1;
            }
            i += 1;
            (*t).s = b;
            (*t).len = n as i64;
            continue;
        }
        if is_alpha(c) {
            let st = i;
            while is_alpha(*s.add(i)) || is_digit(*s.add(i)) {
                i += 1;
            }
            let w = str_dup_n(s.add(st), i - st);
            if streq(w, b"include\0".as_ptr()) && *s.add(i) == 33 {
                i += 1;
                expect_ch(s, &mut i, 40, line);
                let p = quoted(s, &mut i, line);
                expect_ch(s, &mut i, 41, line);
                expect_ch(s, &mut i, 59, line);
                let full = str_cat(dir, p);
                let save = CUR_FILE;
                CUR_FILE = full;
                let text = read_file(full);
                let d2 = dir_of(full);
                tokenize(text, d2);
                CUR_FILE = save;
                continue;
            }
            if streq(w, b"include_bytes\0".as_ptr()) && *s.add(i) == 33 {
                i += 1;
                expect_ch(s, &mut i, 40, line);
                let p = quoted(s, &mut i, line);
                expect_ch(s, &mut i, 41, line);
                let t = add_token(T_STR, line);
                (*t).s = read_file(str_cat(dir, p));
                (*t).len = READ_LEN;
                continue;
            }
            let t = add_token(T_ID, line);
            (*t).s = w;
            if streq(w, b"mod\0".as_ptr()) {
                (*t).val = dir as usize as i64; // where `mod x;` looks for x.rs
            }
            continue;
        }
        if is_digit(c) {
            let t = add_token(T_INT, line);
            let mut v: i64 = 0;
            if c == 48 && (*s.add(i + 1) == 120 || *s.add(i + 1) == 98 || *s.add(i + 1) == 111) {
                let base: i64 = if *s.add(i + 1) == 120 { 16 } else if *s.add(i + 1) == 98 { 2 } else { 8 };
                i += 2;
                loop {
                    let ch = *s.add(i);
                    if ch == 95 {
                        i += 1;
                        continue;
                    }
                    let h = hex_val(ch);
                    if h < 0 || h as i64 >= base {
                        break;
                    }
                    v = v * base + h as i64;
                    i += 1;
                }
            } else {
                loop {
                    let ch = *s.add(i);
                    if ch == 95 {
                        i += 1;
                        continue;
                    }
                    if !is_digit(ch) {
                        break;
                    }
                    v = v * 10 + (ch - 48) as i64;
                    i += 1;
                }
            }
            (*t).val = v;
            int_suffix(t, s, &mut i);
            continue;
        }
        if c == 39 && (is_alpha(*s.add(i + 1)) || *s.add(i + 1) == 95) && *s.add(i + 2) != 39 {
            // a lifetime ('a, 'static): nrc does not check them
            i += 1;
            while is_alpha(*s.add(i)) || is_digit(*s.add(i)) || *s.add(i) == 95 {
                i += 1;
            }
            continue;
        }
        if c == 39 {
            // character literal: a u8 value
            let t = add_token(T_INT, line);
            i += 1;
            let mut v = *s.add(i) as i32;
            i += 1;
            if v == 92 {
                v = read_escape(s, &mut i, line);
            }
            if *s.add(i) != 39 {
                fail(b"bad character literal\0".as_ptr(), line);
            }
            i += 1;
            (*t).val = v as i64;
            (*t).ty = TY_CHAR;
            continue;
        }
        // punctuation
        let c1 = *s.add(i + 1);
        let c2 = *s.add(i + 2);
        let mut kind: i32 = c as i32;
        let mut n = 1;
        if c == 61 && c1 == 61 {
            kind = T_EQ2;
            n = 2;
        } else if c == 33 && c1 == 61 {
            kind = T_NE;
            n = 2;
        } else if c == 60 && c1 == 61 {
            kind = T_LE;
            n = 2;
        } else if c == 62 && c1 == 61 {
            kind = T_GE;
            n = 2;
        } else if c == 38 && c1 == 38 {
            kind = T_AND2;
            n = 2;
        } else if c == 124 && c1 == 124 {
            kind = T_OR2;
            n = 2;
        } else if c == 60 && c1 == 60 && c2 == 61 {
            kind = T_SHLEQ;
            n = 3;
        } else if c == 62 && c1 == 62 && c2 == 61 {
            kind = T_SHREQ;
            n = 3;
        } else if c == 60 && c1 == 60 {
            kind = T_SHL;
            n = 2;
        } else if c == 62 && c1 == 62 {
            kind = T_SHR;
            n = 2;
        } else if c == 45 && c1 == 62 {
            kind = T_ARROW;
            n = 2;
        } else if c == 61 && c1 == 62 {
            kind = T_FAT;
            n = 2;
        } else if c == 58 && c1 == 58 {
            kind = T_COL2;
            n = 2;
        } else if c == 46 && c1 == 46 && c2 == 61 {
            kind = T_DOTEQ;
            n = 3;
        } else if c == 46 && c1 == 46 {
            kind = T_DOT2;
            n = 2;
        } else if c1 == 61 && c == 43 {
            kind = T_PLUSEQ;
            n = 2;
        } else if c1 == 61 && c == 45 {
            kind = T_MINUSEQ;
            n = 2;
        } else if c1 == 61 && c == 42 {
            kind = T_STAREQ;
            n = 2;
        } else if c1 == 61 && c == 47 {
            kind = T_SLASHEQ;
            n = 2;
        } else if c1 == 61 && c == 37 {
            kind = T_PERCEQ;
            n = 2;
        } else if c1 == 61 && c == 38 {
            kind = T_ANDEQ;
            n = 2;
        } else if c1 == 61 && c == 124 {
            kind = T_OREQ;
            n = 2;
        } else if c1 == 61 && c == 94 {
            kind = T_XOREQ;
            n = 2;
        }
        add_token(kind, line);
        i += n;
    }
}
