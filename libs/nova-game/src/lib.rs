//! nova-game: what a full-screen Nova game needs from the machine. The pure parts (key mapping, picture placement and
//! scaling, tablet coordinate mapping) are plain functions with host tests; the firmware calls (GOP Blt, ConIn,
//! pointer protocols, services `pointer`, the ARM timer) are in `uefi` and only exist on the UEFI target.
#![no_std]
extern crate alloc;

pub mod keys;
pub mod view;
#[cfg(target_os = "uefi")]
pub mod uefi;
