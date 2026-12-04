// extern: guard=../../libs/nova-sys/src/guard.rs
// Nova's heap guard zones (nova-sys), compiled by nrc: closures, iterators, Result and pointer arithmetic
#![no_main]
#![allow(warnings)]

extern "C" {
    fn putchar(c: i32) -> i32;
}

use guard::{total, unwrap, wrap, Fault};

#[no_mangle]
pub unsafe extern "C" fn main(_argc: i32, _argv: *mut *mut u8) -> i32 {
    let mut memory = [0u64; 64];
    let raw = memory.as_mut_ptr() as *mut u8;
    println!("total {} {}", total(24, 8), total(24, 64));
    let user = wrap(raw, 24, 8);
    println!("offset {}", user as usize - raw as usize);
    println!("intact {}", unwrap(user, 24) == Ok(raw));
    *user.add(24) = 0;
    println!("{:?}", match unwrap(user, 24) { Err(f) => Some(f), Ok(_) => None });
    *user.add(24) = guard::ZONE;
    *user.sub(1) = 0;
    println!("{}", unwrap(user, 24) == Err(Fault::Underrun));
    guard::poison(user, 4);
    println!("{} {}", *user, *user.add(3) == guard::POISON);
    0
}
