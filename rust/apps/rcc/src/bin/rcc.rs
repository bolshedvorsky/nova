//! rcc.efi: compile a MiniC file and report errors (`rcc file.c`, the .c is optional).
#![no_std]
#![no_main]
extern crate alloc;
use alloc::string::String;
use nova_rt::nova_main;

fn main(args: &[String]) -> usize { rcc_app::main(args, false) }
nova_main!(main);
