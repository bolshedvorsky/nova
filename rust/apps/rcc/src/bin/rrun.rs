//! rrun.efi: compile and run a MiniC file (Ctrl-C / Esc stops it; the exit status is main's result).
#![no_std]
#![no_main]
extern crate alloc;
use alloc::string::String;
use nova_rt::nova_main;

fn main(args: &[String]) -> usize { rcc_app::main(args, true) }
nova_main!(main);
