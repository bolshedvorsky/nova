//! httpd [-p port] [directory]: a small web server. Serves the files below the directory (default: the current one) on a
//! port (default 8080), one connection at a time, HTTP/1.0, GET and HEAD. A directory shows its index.html, or a listing.
//! Ctrl-C stops it.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use netutils::*;
use nova_fs::{path, Fs};
use nova_net::http;
use nova_rt::println;

/// Largest file served (it is read into memory).
const MAX_FILE: usize = 16 << 20;

fn reply(c: &Tcp, head_only: bool, status: u16, mime: &str, body: &[u8]) {
    let _ = c.send_all(http::response_head(status, mime, body.len()).as_bytes());
    if !head_only { let _ = c.send_all(body); }
}

fn listing(dir_url: &str, entries: &[nova_fs::DirEntry]) -> String {
    let mut h = format!("<html><head><title>Index of {0}</title></head><body><h1>Index of {0}</h1><ul>\n", http::escape(dir_url));
    if dir_url != "/" { h.push_str("<li><a href=\"..\">..</a></li>\n"); }
    for e in entries {
        let slash = if e.is_dir { "/" } else { "" };
        h.push_str(&format!("<li><a href=\"{0}{1}\">{0}{1}</a> {2}</li>\n", http::escape(&e.name), slash, if e.is_dir { String::new() } else { format!("{} bytes", e.size) }));
    }
    h.push_str("</ul><hr>nova-httpd</body></html>\n");
    h
}

fn serve(c: &Tcp, root: &str, fs: &mut nova_rt::fs::UefiFs) {
    let mut req = Vec::new();
    let mut buf = [0u8; 1024];
    let line = loop {
        if let Some(l) = http::request_line(&req) { break l; }
        if req.len() > 8192 { reply(c, false, 400, "text/plain", b"request too large\n"); return; }
        match c.recv(&mut buf, 5000) { Ok(n) if n > 0 => req.extend_from_slice(&buf[..n]), _ => return }
    };
    let (method, url) = line;
    let head_only = method == "HEAD";
    if method != "GET" && !head_only { println!("{} {} -> 405", method, url); reply(c, false, 405, "text/plain", b"only GET and HEAD\n"); return; }
    let Some(parts) = http::safe_path(&url) else { println!("{} {} -> 403", method, url); reply(c, head_only, 403, "text/plain", b"forbidden\n"); return };
    let mut file = String::from(root);
    for p in &parts { file = path::join(&file, p); }
    let (status, mime, body): (u16, String, Vec<u8>) = match fs.stat(&file) {
        Err(_) => (404, String::from("text/plain"), b"not found\n".to_vec()),
        Ok(st) if st.is_dir => {
            let index = path::join(&file, "index.html");
            match nova_fs::read_file(fs, &index, MAX_FILE) {
                Ok(b) => (200, String::from("text/html"), b),
                Err(_) => {
                    let shown = if parts.is_empty() { String::from("/") } else { format!("/{}/", parts.join("/")) };
                    let entries = fs.list(&file, 500).unwrap_or_default();
                    (200, String::from("text/html"), listing(&shown, &entries).into_bytes())
                }
            }
        }
        Ok(st) if st.size as usize > MAX_FILE => (403, String::from("text/plain"), b"too large\n".to_vec()),
        Ok(_) => match nova_fs::read_file(fs, &file, MAX_FILE) {
            Ok(b) => (200, String::from(http::mime(parts.last().map(|s| s.as_str()).unwrap_or(""))), b),
            Err(_) => (404, String::from("text/plain"), b"not found\n".to_vec()),
        },
    };
    println!("{} {} -> {} ({} bytes)", method, url, status, body.len());
    reply(c, head_only, status, &mime, &body);
}

fn main(args: &[String]) -> usize {
    let (mut port, mut dir) = (8080u16, String::from("."));
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        if a == "-p" { match it.next().and_then(|p| p.parse().ok()) { Some(p) => port = p, None => { println!("usage: httpd [-p port] [directory]"); return 2 } } }
        else { dir = a.clone(); }
    }
    let mut fs = nova_rt::fs::UefiFs::new();
    let root = if dir.starts_with('/') { dir.clone() } else { path::join(&fs.cwd(), &dir) };
    if !fs.stat(&root).is_ok_and(|s| s.is_dir) { println!("httpd: {}: not a directory", dir); return 1; }
    let Some(s) = online("httpd") else { return 1 };
    let l = match Listener::bind(s, port) { Ok(l) => l, Err(e) => { println!("httpd: port {}: {}", port, err_text(e)); return 1 } };
    println!("serving {} on http://{}:{}/ (Ctrl-C stops)", root, nova_net::Ip(status(s).ip), port);
    nova_rt::log::write("app", 3, &format!("httpd: serving {} on port {}", root, port));
    loop {
        if let Some(c) = l.accept(1000) { serve(&c, &root, &mut fs); }
        nova_rt::svc::checkpoint();
    }
}

netutils::tool!(main);
