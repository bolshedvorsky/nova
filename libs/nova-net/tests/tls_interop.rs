//! The TLS client against a real server: `openssl s_server` (OpenSSL 3 or 4, in /opt/homebrew/bin and the like). The
//! test is skipped, with a note, when there is no such server.
use nova_net::tls::{ServerProof, Tls, TlsError, Transport};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};

struct Tcp(TcpStream);
/// A connection that gives up after a while: a test that waits for ever tells nothing.
fn dial(port: u16) -> Tcp {
    let s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
    Tcp(s)
}
impl Transport for Tcp {
    fn send(&mut self, data: &[u8]) -> Result<(), TlsError> { self.0.write_all(data).map_err(|_| TlsError::Transport) }
    fn recv(&mut self, buf: &mut [u8]) -> Result<usize, TlsError> { self.0.read(buf).map_err(|_| TlsError::Transport) }
}

fn openssl() -> Option<String> {
    for p in ["/opt/homebrew/bin/openssl", "/usr/local/bin/openssl", "/usr/bin/openssl"] {
        if let Ok(o) = Command::new(p).arg("version").output() { let v = String::from_utf8_lossy(&o.stdout).into_owned(); if v.starts_with("OpenSSL 3") || v.starts_with("OpenSSL 4") { return Some(p.to_string()); } }
    }
    None
}

fn random(b: &mut [u8]) { let mut f = std::fs::File::open("/dev/urandom").unwrap(); f.read_exact(b).unwrap(); }

struct Server { child: Child, port: u16, _dir: std::path::PathBuf }
impl Drop for Server { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }

fn start(openssl: &str, port: u16, extra: &[&str]) -> Server {
    let dir = std::env::temp_dir().join(format!("nova-tls-{}-{}", std::process::id(), port));
    std::fs::create_dir_all(&dir).unwrap();
    let (key, cert) = (dir.join("key.pem"), dir.join("cert.pem"));
    let ok = Command::new(openssl).args(["req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes", "-keyout", key.to_str().unwrap(), "-out", cert.to_str().unwrap(),
                                          "-days", "2", "-subj", "/CN=localhost"]).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap().success();
    assert!(ok, "could not make a certificate");
    // -www answers a GET with a page about the connection; -ciphersuites limits the server to what the client offers
    let child = Command::new(openssl).args(["s_server", "-accept", &port.to_string(), "-cert", cert.to_str().unwrap(), "-key", key.to_str().unwrap(), "-tls1_3",
                                            "-ciphersuites", "TLS_AES_128_GCM_SHA256", "-www"]).args(extra).stdout(Stdio::null()).stderr(Stdio::null()).stdin(Stdio::piped()).spawn().unwrap();
    for _ in 0..50 { if TcpStream::connect(("127.0.0.1", port)).is_ok() { break; } std::thread::sleep(std::time::Duration::from_millis(100)); }
    Server { child, port, _dir: dir }
}

#[test]
fn a_real_tls_13_server_answers_a_request_over_our_client() {
    let Some(o) = openssl() else { eprintln!("skipped: no OpenSSL s_server"); return };
    let s = start(&o, 24433, &[]);
    let mut seen = None;
    let mut tls = Tls::connect(dial(s.port), "localhost", &mut random, &mut |p: &ServerProof| {
        seen = Some((p.certs.len(), p.scheme, p.signature.len(), p.signed.len(), p.host.to_string()));
        Ok(())
    }).expect("the handshake");
    let (certs, scheme, siglen, signed, host) = seen.unwrap();
    assert_eq!((certs, host.as_str()), (1, "localhost"));
    assert_eq!(scheme, 0x0403, "an ECDSA P-256 certificate");
    assert!(siglen > 60 && signed == 64 + 33 + 1 + 32);
    tls.write(b"GET / HTTP/1.0\r\n\r\n").unwrap();
    let mut got = Vec::new();
    let mut buf = [0u8; 2048];
    loop { match tls.read(&mut buf).unwrap() { 0 => break, n => got.extend_from_slice(&buf[..n]) } }
    let text = String::from_utf8_lossy(&got);
    assert!(text.starts_with("HTTP/1.0 200 ok"), "{}", text);
    assert!(text.contains("TLSv1.3") && text.contains("TLS_AES_128_GCM_SHA256"), "{}", text);
}

#[test]
fn a_large_request_and_answer_cross_record_boundaries() {
    let Some(o) = openssl() else { eprintln!("skipped: no OpenSSL s_server"); return };
    let s = start(&o, 24434, &[]);
    let mut tls = Tls::connect(dial(s.port), "localhost", &mut random, &mut |_| Ok(())).unwrap();
    // a GET whose path is longer than one TLS record (the server answers 4xx or the page, either way the stream stays intact)
    let mut req = b"GET /".to_vec();
    req.extend(std::iter::repeat(b'a').take(20_000));
    req.extend_from_slice(b" HTTP/1.0\r\n\r\n");
    tls.write(&req).unwrap();
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    loop { match tls.read(&mut buf) { Ok(0) => break, Ok(n) => got.extend_from_slice(&buf[..n]), Err(e) => panic!("{:?} after {} bytes", e, got.len()) } }
    assert!(got.starts_with(b"HTTP/1.0 "), "{}", String::from_utf8_lossy(&got[..got.len().min(80)]));
}

#[test]
fn the_callers_refusal_stops_the_handshake_and_a_wrong_peer_is_not_tls() {
    let Some(o) = openssl() else { eprintln!("skipped: no OpenSSL s_server"); return };
    let s = start(&o, 24435, &[]);
    let r = Tls::connect(dial(s.port), "localhost", &mut random, &mut |_| Err("not trusted"));
    assert!(matches!(r, Err(TlsError::Certificate("not trusted"))));
    // a plain HTTP server is not TLS
    let l = std::net::TcpListener::bind("127.0.0.1:24436").unwrap();
    std::thread::spawn(move || { let (mut c, _) = l.accept().unwrap(); let mut b = [0u8; 600]; let _ = c.read(&mut b); let _ = c.write_all(b"HTTP/1.0 400 Bad Request\r\n\r\n"); });
    let r = Tls::connect(dial(24436), "localhost", &mut random, &mut |_| Ok(()));
    assert!(r.is_err());
}

#[test]
fn the_server_must_prove_who_it_is_with_a_chain_to_a_trusted_root() {
    use nova_net::{tls::verify_server, x509};
    let Some(o) = openssl() else { eprintln!("skipped: no OpenSSL s_server"); return };
    let dir = std::env::temp_dir().join(format!("nova-tls-pki-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = |n: &str| dir.join(n).to_str().unwrap().to_string();
    let run = |args: &[&str]| { let r = Command::new(&o).args(args).current_dir(&dir).output().unwrap(); assert!(r.status.success(), "{:?}: {}", args, String::from_utf8_lossy(&r.stderr)); };
    run(&["req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes", "-keyout", "ca.key", "-out", "ca.crt", "-days", "30", "-subj", "/CN=Test Root",
          "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign"]);
    std::fs::write(p("int.ext"), "basicConstraints=critical,CA:TRUE,pathlen:0\nkeyUsage=critical,keyCertSign\n").unwrap();
    run(&["req", "-newkey", "rsa:2048", "-nodes", "-keyout", "int.key", "-out", "int.csr", "-subj", "/CN=Test Intermediate"]);
    run(&["x509", "-req", "-in", "int.csr", "-CA", "ca.crt", "-CAkey", "ca.key", "-CAcreateserial", "-out", "int.crt", "-days", "30", "-sha256", "-extfile", "int.ext"]);
    std::fs::write(p("leaf.ext"), "subjectAltName=DNS:localhost\nbasicConstraints=CA:FALSE\n").unwrap();
    // two kinds of server key: ECDSA (CertificateVerify 0x0403) and RSA (rsa_pss_rsae_sha256 0x0804)
    for (name, keyargs) in [("ec", vec!["-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1"]), ("rsa", vec!["-newkey", "rsa:2048"])] {
        let (key, csr, crt) = (format!("{}.key", name), format!("{}.csr", name), format!("{}.crt", name));
        let mut args = vec!["req"]; args.extend(keyargs); args.extend(["-nodes", "-keyout", &key, "-out", &csr, "-subj", "/CN=localhost"]);
        run(&args);
        run(&["x509", "-req", "-in", &csr, "-CA", "int.crt", "-CAkey", "int.key", "-CAcreateserial", "-out", &crt, "-days", "30", "-sha256", "-extfile", "leaf.ext"]);
        let port = if name == "ec" { 24437 } else { 24438 };
        let mut child = Command::new(&o).args(["s_server", "-accept", &port.to_string(), "-cert", &p(&crt), "-key", &p(&key), "-cert_chain", &p("int.crt"), "-tls1_3",
                                               "-ciphersuites", "TLS_AES_128_GCM_SHA256", "-www"]).stdout(Stdio::null()).stderr(Stdio::null()).stdin(Stdio::piped()).spawn().unwrap();
        for _ in 0..50 { if TcpStream::connect(("127.0.0.1", port)).is_ok() { break; } std::thread::sleep(std::time::Duration::from_millis(100)); }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        let root = x509::parse(&x509::pem_certs(&std::fs::read_to_string(p("ca.crt")).unwrap())[0]).unwrap();
        // trusted root: the connection works and carries data
        let mut tls = Tls::connect(dial(port), "localhost", &mut random, &mut |pr: &ServerProof| verify_server(pr, now, &[root.clone()]))
            .unwrap_or_else(|e| panic!("{}: {:?}", name, e));
        tls.write(b"GET / HTTP/1.0\r\n\r\n").unwrap();
        let mut buf = [0u8; 256];
        let n = tls.read(&mut buf).unwrap();
        assert!(buf[..n].starts_with(b"HTTP/1.0 200"), "{}", name);
        drop(tls);                                          // the server takes one connection at a time
        // no trusted root, a wrong host name, a wrong clock: refused
        let r = Tls::connect(dial(port), "localhost", &mut random, &mut |pr: &ServerProof| verify_server(pr, now, &[]));
        assert!(matches!(r, Err(TlsError::Certificate(_))), "{}: no roots", name);
        let r = Tls::connect(dial(port), "example.org", &mut random, &mut |pr: &ServerProof| verify_server(pr, now, &[root.clone()]));
        assert!(matches!(r, Err(TlsError::Certificate("the certificate is not for this host name"))), "{}", name);
        let r = Tls::connect(dial(port), "localhost", &mut random, &mut |pr: &ServerProof| verify_server(pr, now + 90 * 86400, &[root.clone()]));
        assert!(matches!(r, Err(TlsError::Certificate(m)) if m.contains("expired")), "{}", name);
        let _ = child.kill(); let _ = child.wait();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A server that offers only what `extra` says (no version or suite chosen here).
fn serve(o: &str, port: u16, key: &str, extra: &[&str]) -> Server {
    let dir = std::env::temp_dir().join(format!("nova-tls-{}-{}", std::process::id(), port));
    std::fs::create_dir_all(&dir).unwrap();
    let (kp, cp) = (dir.join("key.pem"), dir.join("cert.pem"));
    let kind: &[&str] = match key { "rsa" => &["-newkey", "rsa:2048"], "p384" => &["-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:secp384r1"],
                                    _ => &["-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1"] };
    assert!(Command::new(o).args(["req", "-x509", "-nodes", "-days", "2", "-subj", "/CN=localhost", "-addext", "subjectAltName=DNS:localhost"]).args(kind)
            .args(["-keyout", kp.to_str().unwrap(), "-out", cp.to_str().unwrap()]).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap().success());
    let child = Command::new(o).args(["s_server", "-accept", &port.to_string(), "-cert", cp.to_str().unwrap(), "-key", kp.to_str().unwrap(), "-www"])
        .args(extra).stdout(Stdio::null()).stderr(Stdio::null()).stdin(Stdio::piped()).spawn().unwrap();
    for _ in 0..50 { if TcpStream::connect(("127.0.0.1", port)).is_ok() { break; } std::thread::sleep(std::time::Duration::from_millis(100)); }
    Server { child, port, _dir: dir }
}

/// Connect, check the server's signature against its own certificate, fetch the page; (version, signature scheme, page).
fn fetch(s: &Server, request: &[u8]) -> Result<(&'static str, u16, String), TlsError> {
    let mut scheme = 0;
    let mut tls = Tls::connect(dial(s.port), "localhost", &mut random, &mut |p: &ServerProof| {
        scheme = p.scheme;
        let leaf = nova_net::x509::parse(&p.certs[0]).ok_or("certificate")?;
        let check = if p.legacy { nova_net::x509::check_tls12_signature } else { nova_net::x509::check_tls_signature };
        if check(&leaf.key, p.scheme, p.signed, p.signature) { Ok(()) } else { Err("bad signature") }
    })?;
    tls.write(request)?;
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    loop { match tls.read(&mut buf)? { 0 => break, n => got.extend_from_slice(&buf[..n]) } }
    Ok((tls.version(), scheme, String::from_utf8_lossy(&got).into_owned()))
}

#[test]
fn older_servers_with_tls_12_and_servers_that_only_have_p256() {
    let Some(o) = openssl() else { eprintln!("skipped: no OpenSSL s_server"); return };
    let get: &[u8] = b"GET / HTTP/1.0\r\n\r\n";
    let cases: [(&str, &[&str], &str, u16); 11] = [
        ("ec", &["-tls1_2"], "1.2", 0x0403),
        ("rsa", &["-tls1_2"], "1.2", 0x0804),
        ("rsa", &["-tls1_2", "-sigalgs", "RSA+SHA256"], "1.2", 0x0401),      // the old RSA padding
        ("p384", &["-tls1_2", "-sigalgs", "ECDSA+SHA256"], "1.2", 0x0403),  // in 1.2 the hash does not name the curve
        ("ec", &["-tls1_2", "-groups", "P-256"], "1.2", 0x0403),
        ("ec", &["-tls1_2", "-no_ticket", "-no_renegotiation"], "1.2", 0x0403),
        ("ec", &["-tls1_3", "-groups", "P-256"], "1.3", 0x0403),
        ("rsa", &["-tls1_3", "-groups", "P-256:X25519", "-serverpref"], "1.3", 0x0804),
        ("ec", &["-tls1_2", "-groups", "P-384"], "1.2", 0x0403),
        ("p384", &["-tls1_3", "-groups", "P-384"], "1.3", 0x0503),
        ("ec", &["-tls1_2", "-no_ems"], "1.2", 0x0403),                     // without the extended master secret
    ];
    for (i, (key, extra, version, scheme)) in cases.into_iter().enumerate() {
        let s = serve(&o, 24450 + i as u16, key, extra);
        let (v, got_scheme, page) = fetch(&s, get).unwrap_or_else(|e| panic!("{} {:?}: {:?}", key, extra, e));
        assert_eq!((v, got_scheme), (version, scheme), "{} {:?}", key, extra);
        assert!(page.starts_with("HTTP/1.0 200"), "{} {:?}: {}", key, extra, page);
        if version == "1.2" { assert!(page.contains("ECDHE") && page.contains("AES128-GCM-SHA256"), "{}", page); }
    }
    // more than one record each way
    let s = serve(&o, 24470, "ec", &["-tls1_2"]);
    let mut long = b"GET /".to_vec();
    long.extend(std::iter::repeat(b'a').take(20_000));
    long.extend_from_slice(b" HTTP/1.0\r\n\r\n");
    assert!(fetch(&s, &long).unwrap().2.starts_with("HTTP/1.0 "));
}

#[test]
fn a_tls_12_connection_that_was_tampered_with_is_refused() {
    let Some(o) = openssl() else { eprintln!("skipped: no OpenSSL s_server"); return };
    // In between: changes one byte of what the server sends, `at` bytes from the start.
    struct Meddle { t: Tcp, seen: usize, at: usize }
    impl Transport for Meddle {
        fn send(&mut self, d: &[u8]) -> Result<(), TlsError> { self.t.send(d) }
        fn recv(&mut self, buf: &mut [u8]) -> Result<usize, TlsError> {
            let n = self.t.recv(buf)?;
            if (self.seen..self.seen + n).contains(&self.at) { buf[self.at - self.seen] ^= 1; }
            self.seen += n;
            Ok(n)
        }
    }
    let s = serve(&o, 24471, "ec", &["-tls1_2"]);
    // the server's random value, then somewhere in its certificate: the signature or the Finished no longer fits
    for at in [20, 200] {
        let t = Meddle { t: dial(s.port), seen: 0, at };
        let r = Tls::connect(t, "localhost", &mut random, &mut |p: &ServerProof| {
            let leaf = nova_net::x509::parse(&p.certs[0]).ok_or("certificate")?;
            if nova_net::x509::check_tls12_signature(&leaf.key, p.scheme, p.signed, p.signature) { Ok(()) } else { Err("bad signature") }
        });
        assert!(r.is_err(), "byte {}", at);
    }
    // a hello changed on the way, so that a TLS 1.3 server answers with 1.2: its random value gives it away
    struct Downgrade(Tcp, bool);
    impl Transport for Downgrade {
        fn send(&mut self, d: &[u8]) -> Result<(), TlsError> {
            let mut d = d.to_vec();
            if !self.1 { self.1 = true; let i = d.windows(9).position(|w| w == [0, 43, 0, 5, 4, 3, 4, 3, 3]).unwrap(); d[i + 6] = 3; }
            self.0.send(&d)
        }
        fn recv(&mut self, buf: &mut [u8]) -> Result<usize, TlsError> { self.0.recv(buf) }
    }
    let s = serve(&o, 24472, "ec", &[]);
    let t = Downgrade(dial(s.port), false);
    let r = Tls::connect(t, "localhost", &mut random, &mut |_| Ok(()));
    assert!(matches!(r, Err(TlsError::Protocol(m)) if m.contains("forced down")), "{:?}", r.err());
}

/// The Mac's system root certificates, if this is a Mac.
fn system_roots() -> Option<Vec<nova_net::x509::Cert>> {
    let out = Command::new("security").args(["find-certificate", "-a", "-p", "/System/Library/Keychains/SystemRootCertificates.keychain"]).output().ok()?;
    if !out.status.success() { return None; }
    let roots: Vec<_> = nova_net::x509::pem_certs(&String::from_utf8_lossy(&out.stdout)).iter().filter_map(|c| nova_net::x509::parse(c)).collect();
    (roots.len() > 50).then_some(roots)
}

#[test]
fn real_web_sites_verify_against_the_system_roots() {
    // reaches out to real web sites: only when asked (NOVA_ONLINE_TESTS=1), so that `make test` needs no network
    if std::env::var_os("NOVA_ONLINE_TESTS").is_none() { eprintln!("skipped: set NOVA_ONLINE_TESTS=1 to try real web sites"); return; }
    use nova_net::{tls::verify_server, x509};
    let Some(roots) = system_roots() else { eprintln!("skipped: no system roots"); return };
    eprintln!("{} root certificates understood", roots.len());
    assert!(roots.len() > 100, "the parser understands most roots: {}", roots.len());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let mut worked = 0;
    for host in ["example.com", "www.wikipedia.org", "github.com", "www.google.com", "www.apple.com"] {
        let Ok(addrs) = std::net::ToSocketAddrs::to_socket_addrs(&(host, 443)) else { continue };
        let Some(stream) = addrs.into_iter().find_map(|a| TcpStream::connect_timeout(&a, std::time::Duration::from_secs(5)).ok()) else { eprintln!("{}: no connection", host); continue };
        stream.set_read_timeout(Some(std::time::Duration::from_secs(10))).unwrap();
        let mut kinds = String::new();
        let r = Tls::connect(Tcp(stream), host, &mut random, &mut |p: &ServerProof| {
            kinds = format!("{} certificates, scheme {:#06x}", p.certs.len(), p.scheme);
            verify_server(p, now, &roots)
        });
        match r {
            Ok(mut tls) => {
                tls.write(format!("GET / HTTP/1.0\r\nHost: {}\r\nConnection: close\r\n\r\n", host).as_bytes()).unwrap();
                let mut buf = [0u8; 64];
                let n = tls.read(&mut buf).unwrap();
                assert!(buf[..n].starts_with(b"HTTP/"), "{}: {:?}", host, String::from_utf8_lossy(&buf[..n]));
                eprintln!("{}: verified ({}), {}", host, kinds, String::from_utf8_lossy(&buf[..n.min(15)]));
                worked += 1;
            }
            Err(e) => panic!("{}: {:?} ({})", host, e, kinds),
        }
    }
    let _ = x509::base64("");
    if worked == 0 { eprintln!("skipped: no web site reachable"); }
}
