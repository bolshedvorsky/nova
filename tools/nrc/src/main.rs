// nrc - the Nova Rust compiler: a compiler for a small Rust subset (see docs/NRC.md), written in that subset.
// `nrc prog.rs -o prog.efi` compiles a program together with the runtime (rt/rt.rs) to a Nova (UEFI aarch64) image.
#![no_main]
#![allow(dead_code, unused_variables, unused_assignments, unused_mut, non_upper_case_globals, static_mut_refs, unused_unsafe, unused_parens)]

include!("util.rs");
include!("defs.rs");
include!("lexer.rs");
include!("types.rs");
include!("modules.rs");
include!("generics.rs");
include!("drop.rs");
include!("format.rs");
include!("iter.rs");
include!("parser.rs");
include!("arm64.rs");
include!("gen.rs");
include!("pe.rs");

unsafe fn rt_source() -> *mut u8 {
    let n = include_bytes!("../rt/rt.rs").len();
    let b = zalloc(n);
    memcpy(b, include_bytes!("../rt/rt.rs").as_ptr(), n);
    b
}

unsafe fn usage() {
    out_str(b"usage: nrc [--no-rt] [-r rt.rs] [--extern name=lib.rs] prog.rs [-o out.efi]\n\0".as_ptr());
    exit(1);
}

#[no_mangle]
pub unsafe extern "C" fn main(argc: i32, argv: *mut *mut u8) -> i32 {
    let mut input = 0 as *const u8;
    let mut output = b"a.efi\0".as_ptr();
    let mut rt_path = 0 as *const u8;
    let mut no_rt = false;
    let externs = zalloc(8 * 16) as *mut *mut u8;
    let mut nexterns: usize = 0;
    let mut i = 1;
    while i < argc {
        let a = *argv.add(i as usize) as *const u8;
        if streq(a, b"--no-rt\0".as_ptr()) {
            no_rt = true;
        } else if streq(a, b"--extern\0".as_ptr()) {
            i += 1;
            if i >= argc || nexterns >= 16 {
                usage();
            }
            *externs.add(nexterns) = *argv.add(i as usize);
            nexterns += 1;
        } else if streq(a, b"-o\0".as_ptr()) {
            i += 1;
            if i >= argc {
                usage();
            }
            output = *argv.add(i as usize) as *const u8;
        } else if streq(a, b"-r\0".as_ptr()) {
            i += 1;
            if i >= argc {
                usage();
            }
            rt_path = *argv.add(i as usize) as *const u8;
        } else if *a == 45 {
            usage();
        } else {
            input = a;
        }
        i += 1;
    }
    if input as usize == 0 {
        usage();
    }
    TOKS = zalloc(core::mem::size_of::<Token>() * 400000) as *mut Token;
    init_types();
    if !no_rt {
        CUR_FILE = b"rt.rs\0".as_ptr();
        if rt_path as usize != 0 {
            CUR_FILE = rt_path;
            tokenize(read_file(rt_path), dir_of(rt_path));
        } else {
            tokenize(rt_source(), b"\0".as_ptr());
        }
    }
    init_modules();
    let mut x: usize = 0;
    while x < nexterns {
        // --extern name=path: the file is the root of crate `name`
        let spec = *externs.add(x);
        let mut k: usize = 0;
        while *spec.add(k) != 0 && *spec.add(k) != 61 {
            k += 1;
        }
        if *spec.add(k) == 0 {
            usage();
        }
        tokenize_module(str_dup_n(spec, k), 0 as *mut u8, spec.add(k + 1));
        x += 1;
    }
    CUR_FILE = input;
    tokenize(read_file(input), dir_of(input));
    load_modules();
    add_token(T_EOF, 0);
    parse_program();
    gen_program();
    let entry = sym_find(b"efi_main\0".as_ptr());
    if entry as usize == 0 || (*entry).code_off < 0 {
        fail(b"no efi_main (is the runtime linked?)\0".as_ptr(), 0);
    }
    pe_write(output, TEXT_RVA + (*entry).code_off);
    0
}
