//! rgopmodes: list the firmware's graphics modes and optionally switch.
//!   rgopmodes        list modes (current one marked)
//!   rgopmodes <n>    switch to mode n (the text console follows; run `cls` afterwards)
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_rt::devices::{gop_modes, gop_set_mode, gop_summary};
use nova_rt::{nova_main, println};
use rdiag_core::{atoi, gop_header, gop_mode_line, set_mode_line};

fn main(args: &[String]) -> usize {
    let Some(s) = gop_summary() else { println!("no graphics output"); return 1; };
    if let Some(a) = args.get(1) {
        let n = atoi(a);
        if n < 0 || n >= s.max as i64 { println!("mode {} does not exist (0..{})", n, s.max.saturating_sub(1)); return 1; }
        let st = gop_set_mode(n as u32);
        let now = gop_summary().unwrap_or(s);
        println!("{}", set_mode_line(n as u32, st as u64, now.hres, now.vres));
        return (st != 0) as usize;
    }
    println!("{}", gop_header(s.max, s.current, s.hres, s.vres, s.framebuffer_kb));
    for m in gop_modes() { println!("{}", gop_mode_line(m.index, m.hres, m.vres, m.format, m.index == s.current)); }
    0
}

nova_main!(main);
