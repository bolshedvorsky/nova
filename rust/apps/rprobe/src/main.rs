//! rprobe: reports the graphics mode, the USB interfaces the firmware enumerated, raw HID reports of a non-boot tablet
//! (the VirtualBox USB tablet), and which pointer devices the firmware exposes, before and after "connect all".
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use nova_rt::devices::*;
use nova_rt::{nova_main, print, println};
use nova_sys::{NOT_READY, TIMEOUT};
use rdiag_core::{report_line, report_shown, tablet_header, usb_line};

fn list_usb() {
    let n = usb_handle_count();
    if n == 0 { println!("usb: no USB IO handles"); return; }
    println!("usb: {} interface(s):", n);
    for u in usb_interfaces() { let i = u.info; println!("{}", usb_line(i.vid, i.pid, i.class, i.subclass, i.protocol)); }
}

/// Raw HID reports straight from a non-boot HID device (class 3, protocol 0) through EFI_USB_IO_PROTOCOL, for 8 s.
fn read_tablet() {
    for u in usb_interfaces() {
        if u.info.class != 3 || u.info.protocol != 0 { continue; }
        let Some(ep) = u.interrupt_in() else { println!("tablet: no interrupt IN endpoint"); continue; };
        println!("{}", tablet_header(ep.address, ep.max_packet, ep.interval));
        let (mut got, mut tmo, mut other) = (0usize, 0, 0);
        for _ in 0..4000 {
            let mut st = 0u32;
            match u.read_report(&ep, 2, &mut st) {
                Ok(b) if !b.is_empty() => { got += 1; if report_shown(got) { println!("{}", report_line(got, &b)); } }
                Ok(_) => {}
                Err(TIMEOUT) => tmo += 1,
                Err(e) => { if other == 0 { println!("  transfer status 0x{:x} usb 0x{:x}", e, st); } other += 1; }
            }
        }
        println!("tablet: {} reports, {} timeouts, {} other errors", got, tmo, other);
    }
}

fn counts(label: &str) -> (alloc::vec::Vec<AbsDevice>, alloc::vec::Vec<RelDevice>) {
    let (a, r) = (absolute_pointers(), simple_pointers());
    println!("{} absolute pointer devices {}, simple pointer devices {}", label, a.len(), r.len());
    (a, r)
}

fn main(_args: &[String]) -> usize {
    print!("probe: ");
    match gop_summary() { Some(g) => println!("GOP {}x{} fmt {}", g.hres, g.vres, g.format), None => println!("no GOP") }
    list_usb();
    read_tablet();
    counts("before connect:");
    println!("connecting all {} handles...", connect_all());
    let (abs, rel) = counts("after connect: ");
    for (i, a) in abs.iter().enumerate() {
        match a.range() {
            Some((x0, x1, y0, y1, at)) => println!("  abs[{}] range x {}..{} y {}..{} attr {}", i, x0, x1, y0, y1, at),
            None => println!("  abs[{}] has no Mode", i),
        }
    }
    if abs.len() + rel.len() == 0 { return 0; }
    println!("move the mouse AND click for 10 seconds...");
    // per device: ok, not-ready, errors, last error, last/total position
    let mut ad = alloc::vec![(0u64, 0u64, 0u64, 0usize, 0u64, 0u64); abs.len()];
    let mut rd = alloc::vec![(0u64, 0u64, 0u64, 0usize, 0i64, 0i64); rel.len()];
    for _ in 0..500 {
        for (i, d) in abs.iter().enumerate() {
            match d.state() {
                Ok(s) => { ad[i].0 += 1; ad[i].4 = s.x; ad[i].5 = s.y; if ad[i].0 < 4 { println!("  abs[{}] x={} y={} buttons={}", i, s.x, s.y, s.active_buttons); } }
                Err(NOT_READY) => ad[i].1 += 1,
                Err(e) => { ad[i].2 += 1; ad[i].3 = e; }
            }
        }
        for (i, d) in rel.iter().enumerate() {
            match d.state() {
                Ok(s) => { rd[i].0 += 1; rd[i].4 += s.rel_x as i64; rd[i].5 += s.rel_y as i64; if rd[i].0 < 4 { println!("  rel[{}] dx={} dy={} L={} R={}", i, s.rel_x, s.rel_y, s.left, s.right); } }
                Err(NOT_READY) => rd[i].1 += 1,
                Err(e) => { rd[i].2 += 1; rd[i].3 = e; }
            }
        }
        stall(20000);
    }
    for (i, a) in ad.iter().enumerate() {
        println!("abs[{}]: events {}, not-ready {}, errors {} (last 0x{:x}), last pos {},{}", i, a.0, a.1, a.2, a.3, a.4, a.5);
    }
    for (i, r) in rd.iter().enumerate() {
        println!("rel[{}]: events {}, not-ready {}, errors {} (last 0x{:x}), total move {},{}", i, r.0, r.1, r.2, r.3, r.4, r.5);
    }
    0
}

nova_main!(main);
