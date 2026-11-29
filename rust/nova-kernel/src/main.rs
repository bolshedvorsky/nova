//! `nova-kernel.efi`: the entry point of the Rust kernel. All logic is in the library (`src/lib.rs`, docs/KERNEL.md).
#![cfg_attr(target_os = "uefi", no_std)]
#![cfg_attr(target_os = "uefi", no_main)]

#[cfg(target_os = "uefi")]
mod entry {
    extern crate alloc;
    use alloc::string::String;

    fn kmain(_args: &[String]) -> usize { nova_kernel::boot::run(nova_rt::image()) }
    nova_rt::nova_main!(kmain);
}

/// On the host this binary does nothing (the kernel only runs as a UEFI program).
#[cfg(not(target_os = "uefi"))]
fn main() { println!("nova-kernel is a UEFI program: build with `make rust` (target aarch64-unknown-uefi)"); }
