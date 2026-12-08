//! Signature checks against what OpenSSL makes (skipped, with a note, when no OpenSSL 3 or 4 is installed).
use nova_net::bignum::*;
use nova_net::crypto::*;
use nova_net::ecdsa::{self, Curve};
use std::process::Command;

fn openssl() -> Option<String> {
    for p in ["/opt/homebrew/bin/openssl", "/usr/local/bin/openssl", "/usr/bin/openssl"] {
        if let Ok(o) = Command::new(p).arg("version").output() { let v = String::from_utf8_lossy(&o.stdout).into_owned(); if v.starts_with("OpenSSL 3") || v.starts_with("OpenSSL 4") { return Some(p.to_string()); } }
    }
    None
}

#[test]
fn big_numbers_modular_arithmetic() {
    let m = Mont::new(&from_be(&[0xff, 0xff, 0xff, 0xfb]));                       // 2^32 - 5, prime
    let a = from_be(&[0x12, 0x34, 0x56, 0x78]);
    let sq = m.from(&m.mul(&m.to(&a), &m.to(&a)));
    // 0x12345678^2 mod (2^32 - 5), by u128
    let want = ((0x12345678u128 * 0x12345678u128) % 0xfffffffbu128) as u32;
    assert_eq!(sq[0], want);
    // Fermat: a^(p-1) = 1 and the inverse times a is 1
    assert_eq!(m.pow(&a, &0xfffffffau32.to_be_bytes())[0], 1);
    let inv = m.inv_prime(&a);
    assert_eq!(m.from(&m.mul(&m.to(&inv), &m.to(&a)))[0], 1);
    // a number wider than the modulus is reduced
    assert_eq!(m.reduce(&from_be(&[1, 0, 0, 0, 0, 0, 0, 0, 0]))[0], ((1u128 << 64) % 0xfffffffbu128) as u32);
    assert_eq!(to_be(&from_be(&[0, 0, 7, 9]), 4), Some(vec![0, 0, 7, 9]));
}

#[test]
fn the_curve_constants_are_right() {
    assert!(ecdsa::self_check(Curve::P256), "P-256: the generator is on the curve and has the order n");
    assert!(ecdsa::self_check(Curve::P384), "P-384: the generator is on the curve and has the order n");
}

/// Make a key, sign a message with OpenSSL, and give back (public point, digest, DER signature).
fn openssl_signature(o: &str, curve: &str, hash: &str, msg: &[u8]) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let dir = std::env::temp_dir().join(format!("nova-pki-{}-{}-{}", std::process::id(), curve, hash));
    std::fs::create_dir_all(&dir).unwrap();
    let p = |n: &str| dir.join(n).to_str().unwrap().to_string();
    let run = |args: &[&str]| { let r = Command::new(o).args(args).output().unwrap(); assert!(r.status.success(), "{:?}: {}", args, String::from_utf8_lossy(&r.stderr)); r.stdout };
    run(&["ecparam", "-name", curve, "-genkey", "-noout", "-out", &p("k.pem")]);
    std::fs::write(p("m"), msg).unwrap();
    run(&["dgst", &format!("-{}", hash), "-sign", &p("k.pem"), "-out", &p("sig"), &p("m")]);
    let der = run(&["ec", "-in", &p("k.pem"), "-pubout", "-outform", "DER"]);
    let point = der[der.len() - if curve == "prime256v1" { 65 } else { 97 }..].to_vec();      // the BIT STRING's key at the end
    let digest = if hash == "sha256" { sha256(msg).to_vec() } else { sha384(msg) };
    let sig = std::fs::read(p("sig")).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    (point, digest, sig)
}

#[test]
fn ecdsa_signatures_made_by_openssl_verify() {
    let Some(o) = openssl() else { eprintln!("skipped: no OpenSSL"); return };
    for (curve, c, hash) in [("prime256v1", Curve::P256, "sha256"), ("secp384r1", Curve::P384, "sha384"), ("prime256v1", Curve::P256, "sha384")] {
        let (point, digest, sig) = openssl_signature(&o, curve, hash, b"the message that was signed");
        assert!(ecdsa::verify(c, &point, &digest, &sig), "{} with {}", curve, hash);
        // anything else is refused: another message, a damaged signature, a damaged key, the wrong curve
        let other = if hash == "sha256" { sha256(b"another message").to_vec() } else { sha384(b"another message") };
        assert!(!ecdsa::verify(c, &point, &other, &sig));
        let mut bad = sig.clone(); let k = bad.len() - 3; bad[k] ^= 0x10;
        assert!(!ecdsa::verify(c, &point, &digest, &bad));
        let mut badkey = point.clone(); badkey[10] ^= 1;
        assert!(!ecdsa::verify(c, &badkey, &digest, &sig), "a point off the curve");
        assert!(!ecdsa::verify(c, &point, &digest, &sig[..sig.len() - 1]));
    }
}

// ------------------------------------------------------------------ RSA and certificate chains, made by OpenSSL
use nova_net::rsa::{self, Hash};
use nova_net::x509::{self, Key};
use std::path::PathBuf;

struct Pki { dir: PathBuf, o: String }
impl Pki {
    fn new(o: &str, tag: &str) -> Pki { let dir = std::env::temp_dir().join(format!("nova-pki-{}-{}", std::process::id(), tag)); std::fs::create_dir_all(&dir).unwrap(); Pki { dir, o: o.to_string() } }
    fn p(&self, n: &str) -> String { self.dir.join(n).to_str().unwrap().to_string() }
    fn run(&self, args: &[&str]) -> Vec<u8> { let r = Command::new(&self.o).args(args).current_dir(&self.dir).output().unwrap(); assert!(r.status.success(), "{:?}: {}", args, String::from_utf8_lossy(&r.stderr)); r.stdout }
    fn der(&self, name: &str) -> Vec<u8> { self.run(&["x509", "-in", &self.p(name), "-outform", "DER"]) }
}
impl Drop for Pki { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.dir); } }

/// root (EC P-256) -> intermediate (RSA 2048, signed with SHA-384) -> leaf (EC P-384, signed RSA SHA-256)
fn chain(o: &str, tag: &str) -> Pki {
    let k = Pki::new(o, tag);
    k.run(&["req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes", "-keyout", "ca.key", "-out", "ca.crt", "-days", "30", "-subj", "/CN=Test Root",
            "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign,cRLSign"]);
    std::fs::write(k.p("int.ext"), "basicConstraints=critical,CA:TRUE,pathlen:0\nkeyUsage=critical,keyCertSign\n").unwrap();
    k.run(&["req", "-newkey", "rsa:2048", "-nodes", "-keyout", "int.key", "-out", "int.csr", "-subj", "/CN=Test Intermediate"]);
    k.run(&["x509", "-req", "-in", "int.csr", "-CA", "ca.crt", "-CAkey", "ca.key", "-CAcreateserial", "-out", "int.crt", "-days", "30", "-sha384", "-extfile", "int.ext"]);
    std::fs::write(k.p("leaf.ext"), "subjectAltName=DNS:test.example,DNS:*.wild.example\nbasicConstraints=CA:FALSE\n").unwrap();
    k.run(&["req", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:secp384r1", "-nodes", "-keyout", "leaf.key", "-out", "leaf.csr", "-subj", "/CN=test.example"]);
    k.run(&["x509", "-req", "-in", "leaf.csr", "-CA", "int.crt", "-CAkey", "int.key", "-CAcreateserial", "-out", "leaf.crt", "-days", "30", "-sha256", "-extfile", "leaf.ext"]);
    k
}

fn now() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64 }

#[test]
fn rsa_signatures_made_by_openssl_verify() {
    let Some(o) = openssl() else { eprintln!("skipped: no OpenSSL"); return };
    let k = chain(&o, "rsa");
    // the intermediate's own key (RSA 2048), and a message signed with it in both paddings
    let int = x509::parse(&k.der("int.crt")).unwrap();
    let Key::Rsa { n, e } = &int.key else { panic!("an RSA key") };
    assert_eq!((n.len(), e.as_slice()), (256, &[1, 0, 1][..]));
    std::fs::write(k.p("m"), b"signed with RSA").unwrap();
    for (hash, name) in [(Hash::Sha256, "sha256"), (Hash::Sha384, "sha384"), (Hash::Sha512, "sha512")] {
        k.run(&["dgst", &format!("-{}", name), "-sign", "int.key", "-out", "pkcs1.sig", "m"]);
        let sig = std::fs::read(k.p("pkcs1.sig")).unwrap();
        let digest = hash.digest(b"signed with RSA");
        assert!(rsa::verify_pkcs1(n, e, hash, &digest, &sig), "PKCS#1 {}", name);
        assert!(!rsa::verify_pkcs1(n, e, hash, &hash.digest(b"another"), &sig));
        let mut bad = sig.clone(); bad[100] ^= 1;
        assert!(!rsa::verify_pkcs1(n, e, hash, &digest, &bad));
        assert!(!rsa::verify_pss(n, e, hash, &digest, &sig), "a PKCS#1 signature is not a PSS signature");
        k.run(&["dgst", &format!("-{}", name), "-sign", "int.key", "-sigopt", "rsa_padding_mode:pss", "-sigopt", &format!("rsa_pss_saltlen:{}", hash.len()), "-out", "pss.sig", "m"]);
        let sig = std::fs::read(k.p("pss.sig")).unwrap();
        assert!(rsa::verify_pss(n, e, hash, &digest, &sig), "PSS {}", name);
        assert!(!rsa::verify_pss(n, e, hash, &hash.digest(b"another"), &sig));
        assert!(!rsa::verify_pkcs1(n, e, hash, &digest, &sig));
    }
}

#[test]
fn certificates_are_read_and_a_chain_is_checked() {
    let Some(o) = openssl() else { eprintln!("skipped: no OpenSSL"); return };
    let k = chain(&o, "chain");
    let (ca, int, leaf) = (k.der("ca.crt"), k.der("int.crt"), k.der("leaf.crt"));
    let root = x509::parse(&ca).unwrap();
    assert!(root.is_ca && root.key_cert_sign == Some(true));
    assert_eq!(root.subject, root.issuer, "self-signed");
    let l = x509::parse(&leaf).unwrap();
    assert_eq!(l.dns_names, ["test.example", "*.wild.example"]);
    assert!(!l.is_ca && matches!(l.key, Key::Ec(Curve::P384, _)));
    assert!(l.not_before <= now() && l.not_after > now() + 20 * 86400, "valid for the next 30 days: {} {}", l.not_before, l.not_after);
    let roots = [root.clone()];
    let ok = |chain: &[Vec<u8>], host: &str, t: i64, roots: &[x509::Cert]| x509::verify_chain(chain, host, t, roots);
    assert!(ok(&[leaf.clone(), int.clone()], "test.example", now(), &roots).is_ok());
    assert!(ok(&[leaf.clone(), int.clone()], "TEST.example", now(), &roots).is_ok(), "case does not matter");
    assert!(ok(&[leaf.clone(), int.clone()], "a.wild.example", now(), &roots).is_ok());
    assert!(ok(&[leaf.clone(), int.clone(), ca.clone()], "test.example", now(), &roots).is_ok(), "a root sent along is harmless");
    // refused: wrong names, too many labels for the wildcard, a missing intermediate, no trust, time
    assert_eq!(ok(&[leaf.clone(), int.clone()], "other.example", now(), &roots).unwrap_err(), "the certificate is not for this host name");
    assert!(ok(&[leaf.clone(), int.clone()], "a.b.wild.example", now(), &roots).is_err());
    assert!(ok(&[leaf.clone(), int.clone()], "wild.example", now(), &roots).is_err());
    assert_eq!(ok(&[leaf.clone()], "test.example", now(), &roots).unwrap_err(), "the certificate's issuer is not trusted");
    assert_eq!(ok(&[leaf.clone(), int.clone()], "test.example", now(), &[]).unwrap_err(), "the chain does not lead to a trusted root");
    assert!(ok(&[leaf.clone(), int.clone()], "test.example", now() + 60 * 86400, &roots).unwrap_err().contains("expired"));
    assert!(ok(&[leaf.clone(), int.clone()], "test.example", now() - 86400 * 365, &roots).unwrap_err().contains("not valid yet"));
    // another root with the same name does not vouch for it
    let k2 = chain(&o, "chain2");
    let root2 = x509::parse(&k2.der("ca.crt")).unwrap();
    assert!(ok(&[leaf.clone(), int.clone()], "test.example", now(), &[root2]).is_err());
    // a damaged certificate does not verify
    let mut bad = leaf.clone(); let n = bad.len(); bad[n - 5] ^= 0x40;
    assert!(ok(&[bad, int.clone()], "test.example", now(), &roots).is_err());
    // the leaf is not a CA: it cannot vouch for anything
    let leaf_as_issuer = x509::verify_chain(&[leaf.clone(), leaf.clone()], "test.example", now(), &[]);
    assert!(leaf_as_issuer.is_err());
    // PEM and base64
    let pem = String::from_utf8(k.run(&["x509", "-in", "ca.crt"])).unwrap();
    assert_eq!(x509::pem_certs(&format!("junk\n{}\nmore junk\n{}", pem, pem)), [ca.clone(), ca]);
}

#[test]
fn name_matching_rules() {
    assert!(x509::name_matches("example.com", "Example.COM"));
    assert!(x509::name_matches("*.example.com", "www.example.com"));
    assert!(!x509::name_matches("*.example.com", "example.com"));
    assert!(!x509::name_matches("*.example.com", "a.b.example.com"));
    assert!(!x509::name_matches("*.com", "example.com"));
    assert!(!x509::name_matches("*.example.com", ".example.com"));
    assert!(!x509::name_matches("a*.example.com", "ab.example.com"));
}

#[test]
fn a_tls_signature_of_the_server_checks_out() {
    let Some(o) = openssl() else { eprintln!("skipped: no OpenSSL"); return };
    let k = chain(&o, "tlssig");
    let leaf = x509::parse(&k.der("leaf.crt")).unwrap();
    std::fs::write(k.p("m"), b"handshake transcript").unwrap();
    k.run(&["dgst", "-sha384", "-sign", "leaf.key", "-out", "s", "m"]);
    let sig = std::fs::read(k.p("s")).unwrap();
    assert!(x509::check_tls_signature(&leaf.key, 0x0503, b"handshake transcript", &sig));
    assert!(!x509::check_tls_signature(&leaf.key, 0x0503, b"another transcript", &sig));
    assert!(!x509::check_tls_signature(&leaf.key, 0x0403, b"handshake transcript", &sig), "the scheme must fit the key");
    assert!(!x509::check_tls_signature(&leaf.key, 0x0804, b"handshake transcript", &sig));
}

