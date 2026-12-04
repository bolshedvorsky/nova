// modules, use, paths, constants of any shape, function pointer types, packed structs
#![no_main]
#![allow(warnings)]
include!("common.rs");

pub mod shapes {
    pub const NONE: i32 = 7;
    pub mod ev {
        pub const NONE: i32 = 0;
        pub const KEY: i32 = super::NONE + 1;
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Guid { pub a: u32, pub b: u16, pub d: [u8; 4] }
    pub const ID: Guid = Guid { a: 0x1234, b: 5, d: [1, 2, 3, 4] };
    pub static GRID: [[u8; 3]; 2] = [[1, 2, 3], [4, 5, 6]];
    pub type Op = unsafe extern "C" fn(x: i64, y: i64) -> i64;
    #[repr(C)]
    pub struct Table { pub ops: *mut Later, pub run: Option<Done> }
    pub type Done = unsafe extern "C" fn(u32);
    #[repr(C)]
    pub struct Later { pub n: u32 }
    #[repr(C, packed)]
    pub struct Packed { pub a: u8, pub b: u8, pub w: u16, pub tail: u8 }
    pub enum Colour { Red, Green }
    impl Guid {
        pub const ZERO: Guid = Guid { a: 0, b: 0, d: [0; 4] };
        pub fn sum(&self) -> u32 { self.a + self.b as u32 + self.d[3] as u32 + Self::ZERO.a }
    }
    pub fn twice(x: i32) -> i32 { x * NONE }

    #[cfg(test)]
    mod tests {
        fn broken() { nowhere(missing) }
    }
}

use shapes::{ev, Colour, Guid};
use shapes::ev::KEY as KEYPRESS;

const NONE: i32 = 100;

// a local and a parameter may have the name of an item
fn shadow(NOPE: i32) -> i32 {
    let twice = NOPE + 1;
    twice
}

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    show(b"root\0".as_ptr(), NONE as i64);
    show(b"module\0".as_ptr(), shapes::NONE as i64);
    show(b"nested\0".as_ptr(), ev::NONE as i64);
    show(b"super\0".as_ptr(), shapes::ev::KEY as i64);
    show(b"renamed\0".as_ptr(), KEYPRESS as i64);
    let g: Guid = shapes::ID;
    show(b"const struct\0".as_ptr(), g.sum() as i64);
    show(b"through ref\0".as_ptr(), (&shapes::ID).b as i64);
    show(b"nested static\0".as_ptr(), shapes::GRID[1][2] as i64);
    show(b"call\0".as_ptr(), shapes::twice(3) as i64);
    show(b"shadow\0".as_ptr(), shadow(4) as i64);
    show(b"packed\0".as_ptr(), core::mem::size_of::<shapes::Packed>() as i64);
    show(b"table\0".as_ptr(), core::mem::size_of::<shapes::Table>() as i64);
    show(b"bits\0".as_ptr(), (usize::BITS - 1) as i64);
    let c = Colour::Green;
    match c {
        Colour::Red => show(b"red\0".as_ptr(), 0),
        Colour::Green => show(b"green\0".as_ptr(), 1),
    }
    0
}
