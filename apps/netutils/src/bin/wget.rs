//! wget [-k] [-c cafile] [-O file] url: fetch over HTTP or HTTPS. `-O -` prints it. HTTPS checks the server's
//! certificate chain against /etc/ssl/cacert.pem (or `-c file`); `-k` goes on without checking.
#![no_std]
#![no_main]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use netutils::*;
use nova_fs::{Fs, OpenMode};
use nova_net::http;
use nova_net::tls::{verify_server, Tls, TlsError, Transport};
use nova_net::x509;
use nova_rt::println;

/// Largest download: it is kept in memory and written at the end.
const MAX: usize = 32 << 20;

/// A TCP connection as the stream under TLS.
struct Wire(Tcp);
impl Transport for Wire {
    fn send(&mut self, data: &[u8]) -> Result<(), TlsError> { self.0.send_all(data).map_err(|_| TlsError::Transport) }
    fn recv(&mut self, buf: &mut [u8]) -> Result<usize, TlsError> { self.0.recv(buf, 15_000).map_err(|_| TlsError::Transport) }
}

/// The connection, plain or secured.
enum Stream { Plain(Tcp), Secure(Tls<Wire>) }
impl Stream {
    fn write(&mut self, data: &[u8]) -> Result<(), String> {
        match self { Stream::Plain(c) => c.send_all(data).map_err(|e| String::from(err_text(e))), Stream::Secure(t) => t.write(data).map_err(|e| tls_text(&e)) }
    }
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        match self { Stream::Plain(c) => c.recv(buf, 15_000).map_err(|e| String::from(err_text(e))), Stream::Secure(t) => t.read(buf).map_err(|e| tls_text(&e)) }
    }
}

fn tls_text(e: &TlsError) -> String {
    match e {
        TlsError::Transport => String::from("the connection broke during the TLS exchange"),
        TlsError::Protocol(m) => alloc::format!("TLS: {}", m),
        TlsError::Unsupported(m) => alloc::format!("TLS: not supported: {}", m),
        TlsError::Alert(a) => alloc::format!("TLS alert {}", a),
        TlsError::BadMac => String::from("TLS: a message did not authenticate"),
        TlsError::Certificate(m) => alloc::format!("certificate: {}", m),
    }
}

fn main(args: &[String]) -> usize {
    let (mut out, mut url, mut insecure, mut cafile) = (None, None, false, String::from("/etc/ssl/cacert.pem"));
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        if a == "-O" { out = it.next().cloned(); }
        else if a == "-k" { insecure = true; }
        else if a == "-c" { if let Some(f) = it.next() { cafile = f.clone(); } }
        else { url = Some(a.clone()); }
    }
    let Some(mut address) = url else { println!("usage: wget [-k] [-c cafile] [-O file] http[s]://host[:port]/path"); return 2 };
    let Some(s) = online("wget") else { return 1 };
    for _ in 0..5 {
        let Some(u) = http::url(&address) else { println!("wget: {}: not an http:// or https:// address", address); return 1 };
        let ip = match resolve(s, &u.host) { Ok(a) => a[0], Err(e) => { println!("wget: {}: {}", u.host, e); return 1 } };
        // HTTPS: the trusted roots and the time, before anything is sent
        let mut roots: Vec<x509::Cert> = Vec::new();
        let mut now = 0i64;
        if u.https && !insecure {
            let mut fs = nova_rt::fs::UefiFs::new();
            let Ok(pem) = nova_fs::read_file(&mut fs, &cafile, 4 << 20) else {
                println!("wget: cannot read the trusted certificates ({}): install them (scripts/make-disk.sh does) or use -c file, or -k to go on without checking", cafile);
                return 1;
            };
            roots = x509::pem_certs(&String::from_utf8_lossy(&pem)).iter().filter_map(|c| x509::parse(c)).collect();
            if roots.is_empty() { println!("wget: {} holds no certificates I understand", cafile); return 1; }
            let Some(t) = unix_now() else { println!("wget: the clock is not set, so certificate dates cannot be checked (-k goes on without checking)"); return 1 };
            now = t;
        }
        println!("connecting to {} ({}) port {}", u.host, ip, u.port);
        let c = match Tcp::connect(s, ip, u.port) { Ok(c) => c, Err(e) => { println!("wget: connecting: {}", err_text(e)); return 1 } };
        let mut c = if u.https {
            if insecure { println!("TLS 1.3, certificate NOT checked (-k)"); }
            match nova_rt::svc::entropy(&mut [0u8; 1]) {
                None => { println!("wget: the kernel has no random number service: TLS needs one"); return 1 }
                Some(false) => println!("warning: this machine has no hardware random numbers; the key exchange is seeded from timing only"),
                Some(true) => {}
            }
            let mut random = |b: &mut [u8]| { let _ = nova_rt::svc::entropy(b); };
            let mut check = |p: &nova_net::tls::ServerProof| if insecure { Ok(()) } else { verify_server(p, now, &roots) };
            match Tls::connect(Wire(c), &u.host, &mut random, &mut check) {
                Ok(t) => { if !insecure { println!("TLS 1.3, certificate checked ({} trusted roots)", roots.len()); } Stream::Secure(t) }
                Err(e) => { println!("wget: {}", tls_text(&e)); return 1 }
            }
        } else { Stream::Plain(c) };
        if let Err(e) = c.write(u.request().as_bytes()) { println!("wget: sending the request: {}", e); return 1; }
        let mut data = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            match c.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => data.extend_from_slice(&buf[..n]),
                Err(e) => { println!("wget: receiving, after {} bytes: {}", data.len(), e); return 1; }
            }
            if data.len() > MAX { println!("wget: larger than {} MB", MAX >> 20); return 1; }
        }
        let Some(head) = http::head(&data) else { println!("wget: not an HTTP answer"); return 1 };
        if let (301 | 302 | 303 | 307 | 308, Some(to)) = (head.status, &head.location) {
            println!("{} moved to {}", head.status, to);
            address = if to.starts_with('/') { alloc::format!("http://{}:{}{}", u.host, u.port, to) } else { to.clone() };
            continue;
        }
        if head.status != 200 { println!("wget: server answered {}", head.status); return 1; }
        let body = &data[head.body_at..];
        if head.length.is_some_and(|l| (body.len() as u64) < l) { println!("wget: the connection closed early"); return 1; }
        let name = out.unwrap_or_else(|| String::from(u.file_name()));
        if name == "-" { nova_rt::print!("{}", String::from_utf8_lossy(body)); return 0; }
        let mut fs = nova_rt::fs::UefiFs::new();
        let written = (|| {
            let fd = fs.open(&name, OpenMode::Truncate)?;
            let mut left = body;
            while !left.is_empty() { let n = fs.write(fd, left)?; if n == 0 { return Err(nova_fs::FsError::NoSpace); } left = &left[n..]; }
            fs.close(fd)
        })();
        fs.rescan();
        return match written {
            Ok(()) => { println!("saved {} ({} bytes)", name, body.len()); nova_rt::log::write("app", 3, &alloc::format!("wget: {} bytes to {}", body.len(), name)); 0 }
            Err(e) => { println!("wget: cannot write {}: {:?}", name, e); 1 }
        };
    }
    println!("wget: too many redirections");
    1
}

netutils::tool!(main);
