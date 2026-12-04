// extern: view=../../libs/nova-game/src/view.rs
// Nova's own picture placement code (nova-game), compiled by nrc: the same numbers as rustc's.
#![no_main]
#![allow(warnings)]
include!("common.rs");

use view::{place, scale_into};

unsafe fn pos(label: *const u8, p: (i32, i32)) {
    show(label, p.0 as i64 * 100000 + p.1 as i64);
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    let p = place(1920, 1200, 640, 400);
    show(b"scale\0".as_ptr(), p.scale as i64);
    let q = place(1024, 768, 640, 400);
    show(b"origin\0".as_ptr(), (q.org_x * 1000 + q.org_y) as i64);
    show(b"tiny\0".as_ptr(), place(320, 200, 640, 400).org_x as i64);
    pos(b"tablet\0".as_ptr(), q.from_tablet(0x4000, 0x4000));
    pos(b"left\0".as_ptr(), q.from_tablet(0, 0));
    match q.from_absolute(0x7fff, 0x7fff, 0, 0, 0xffff, 0xffff) {
        Some(at) => pos(b"absolute\0".as_ptr(), at),
        None => show(b"absolute\0".as_ptr(), -1),
    }
    show(b"degenerate\0".as_ptr(), q.from_absolute(1, 1, 0, 0, 0xffff_ffff_ffff_ffff, 0xffff_ffff_ffff_ffff).is_none() as i64);
    let src = [1u32, 2, 3, 4];
    let mut dst = [0u32; 16];
    scale_into(&src, 2, 2, 2, false, &mut dst);
    for i in 0..16 {
        show(b"px\0".as_ptr(), dst[i] as i64);
    }
    let one = [0x112233u32];
    let mut out = [0u32; 1];
    scale_into(&one, 1, 1, 1, true, &mut out);
    show(b"swapped\0".as_ptr(), out[0] as i64);
    0
}
