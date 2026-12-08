//! X.509 certificates (RFC 5280), as much as checking a TLS server needs: DER parsing, the fields that matter, the host
//! name, the validity period, and a chain from the server's certificate to a root the caller trusts. Every signature on
//! the way is checked with `ecdsa` or `rsa`.
use crate::ecdsa::{self, Curve};
use crate::rsa::{self, Hash};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// One DER element: its tag, its content, and the whole element including the header.
#[derive(Clone, Copy)]
pub struct Der<'a> { pub tag: u8, pub body: &'a [u8], pub whole: &'a [u8] }

/// The element at the start of `b` and what follows it.
pub fn der(b: &[u8]) -> Option<(Der<'_>, &[u8])> {
    let tag = *b.first()?;
    let first = *b.get(1)?;
    let (len, hdr) = if first < 0x80 { (first as usize, 2) } else {
        let n = (first & 0x7f) as usize;
        if n == 0 || n > 3 { return None; }
        (b.get(2..2 + n)?.iter().fold(0usize, |a, &x| (a << 8) | x as usize), 2 + n)
    };
    let body = b.get(hdr..hdr + len)?;
    Some((Der { tag, body, whole: &b[..hdr + len] }, &b[hdr + len..]))
}

/// The children of a constructed element.
fn children(d: Der) -> Option<Vec<Der>> {
    let mut v = Vec::new();
    let mut rest = d.body;
    while !rest.is_empty() { let (c, r) = der(rest)?; v.push(c); rest = r; }
    Some(v)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key { Ec(Curve, Vec<u8>), Rsa { n: Vec<u8>, e: Vec<u8> } }

#[derive(Clone, Debug)]
pub struct Cert {
    pub tbs: Vec<u8>,
    pub issuer: Vec<u8>,
    pub subject: Vec<u8>,
    pub not_before: i64,
    pub not_after: i64,
    pub key: Key,
    pub sig_alg: Vec<u8>,
    pub signature: Vec<u8>,
    pub dns_names: Vec<String>,
    pub is_ca: bool,
    /// keyUsage present, and whether it allows signing certificates
    pub key_cert_sign: Option<bool>,
}

const OID_EC: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
const OID_P256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
const OID_P384: &[u8] = &[0x2b, 0x81, 0x04, 0x00, 0x22];
const OID_RSA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
const OID_SAN: &[u8] = &[0x55, 0x1d, 0x11];
const OID_BASIC: &[u8] = &[0x55, 0x1d, 0x13];
const OID_KEYUSAGE: &[u8] = &[0x55, 0x1d, 0x0f];

/// Seconds since 1970 for a calendar time (UTC).
pub fn unix_time(year: i64, mo: i64, d: i64, h: i64, mi: i64, se: i64) -> i64 {
    // days from civil (Howard Hinnant)
    let y = if mo <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (mo + if mo > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146097 + doe - 719468) * 86400 + h * 3600 + mi * 60 + se
}

/// Seconds since 1970 for a UTCTime or GeneralizedTime.
fn time(d: Der) -> Option<i64> {
    let s = core::str::from_utf8(d.body).ok()?;
    let (year, rest) = match d.tag { 0x17 => { let y: i64 = s.get(..2)?.parse().ok()?; (if y >= 50 { 1900 + y } else { 2000 + y }, s.get(2..)?) } 0x18 => (s.get(..4)?.parse().ok()?, s.get(4..)?), _ => return None };
    let n = |i: usize| -> Option<i64> { rest.get(i..i + 2)?.parse().ok() };
    let (mo, d_, h, mi, se) = (n(0)?, n(2)?, n(4)?, n(6)?, n(8)?);
    if !rest.ends_with('Z') || !(1..=12).contains(&mo) || !(1..=31).contains(&d_) { return None; }
    Some(unix_time(year, mo, d_, h, mi, se))
}

pub fn parse(cert: &[u8]) -> Option<Cert> {
    let (top, rest) = der(cert)?;
    if top.tag != 0x30 || !rest.is_empty() { return None; }
    let parts = children(top)?;
    if parts.len() != 3 { return None; }
    let tbs = parts[0];
    let sig_alg = children(parts[1])?.first()?.body.to_vec();
    let sig_bits = parts[2];
    if sig_bits.tag != 0x03 || sig_bits.body.first() != Some(&0) { return None; }
    let f = children(tbs)?;
    let mut i = 0;
    if f.get(i)?.tag == 0xa0 { i += 1; }                      // version
    let (_serial, _alg, issuer, validity, subject, spki) = (f.get(i)?, f.get(i + 1)?, f.get(i + 2)?, f.get(i + 3)?, f.get(i + 4)?, f.get(i + 5)?);
    let v = children(*validity)?;
    let (not_before, not_after) = (time(*v.first()?)?, time(*v.get(1)?)?);
    let k = children(*spki)?;
    let alg = children(*k.first()?)?;
    let bits = k.get(1)?;
    if bits.tag != 0x03 || bits.body.first() != Some(&0) { return None; }
    let keybytes = &bits.body[1..];
    let key = match alg.first()?.body {
        o if o == OID_EC => {
            let curve = match alg.get(1)?.body { c if c == OID_P256 => Curve::P256, c if c == OID_P384 => Curve::P384, _ => return None };
            Key::Ec(curve, keybytes.to_vec())
        }
        o if o == OID_RSA => {
            let (seq, _) = der(keybytes)?;
            let nums = children(seq)?;
            let strip = |d: &Der| { let mut b = d.body; while b.len() > 1 && b[0] == 0 { b = &b[1..]; } b.to_vec() };
            Key::Rsa { n: strip(nums.first()?), e: strip(nums.get(1)?) }
        }
        _ => return None,
    };
    let (mut dns_names, mut is_ca, mut key_cert_sign) = (Vec::new(), false, None);
    for e in &f[i + 6..] {
        if e.tag != 0xa3 { continue; }
        let (list, _) = der(e.body)?;
        for ext in children(list)? {
            let p = children(ext)?;
            let oid = p.first()?.body;
            let value = p.last()?;                            // an OCTET STRING (after an optional `critical` BOOLEAN)
            let (inner, _) = der(value.body)?;
            if oid == OID_SAN {
                for n in children(inner)? { if n.tag == 0x82 { dns_names.push(String::from_utf8_lossy(n.body).to_ascii_lowercase()); } }
            } else if oid == OID_BASIC {
                is_ca = children(inner)?.first().is_some_and(|b| b.tag == 0x01 && b.body.first().is_some_and(|&x| x != 0));
            } else if oid == OID_KEYUSAGE {
                // BIT STRING: unused bits, then flags; keyCertSign is bit 5 (0x04 of the first flag byte)
                key_cert_sign = Some(inner.body.get(1).is_some_and(|b| b & 0x04 != 0));
            }
        }
    }
    Some(Cert { tbs: tbs.whole.to_vec(), issuer: issuer.whole.to_vec(), subject: subject.whole.to_vec(), not_before, not_after, key, sig_alg,
                signature: sig_bits.body[1..].to_vec(), dns_names, is_ca, key_cert_sign })
}

/// Does `name` (a host name, lower case) match a certificate name (which may start with `*.`)?
pub fn name_matches(pattern: &str, name: &str) -> bool {
    let (p, n) = (pattern.to_ascii_lowercase(), name.to_ascii_lowercase());
    if let Some(rest) = p.strip_prefix("*.") {
        // one whole label only, and the rest must have at least two labels (no "*.com")
        return rest.contains('.') && n.split_once('.').is_some_and(|(first, tail)| !first.is_empty() && tail == rest);
    }
    p == n
}

/// A signature of `data` by `key`, as the signature algorithm OID (certificates) says.
fn check_cert_signature(key: &Key, alg: &[u8], data: &[u8], sig: &[u8]) -> bool {
    const ECDSA_SHA256: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02];
    const ECDSA_SHA384: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x03];
    const RSA_SHA256: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b];
    const RSA_SHA384: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0c];
    const RSA_SHA512: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0d];
    match (key, alg) {
        (Key::Ec(c, point), a) if a == ECDSA_SHA256 => ecdsa::verify(*c, point, &Hash::Sha256.digest(data), sig),
        (Key::Ec(c, point), a) if a == ECDSA_SHA384 => ecdsa::verify(*c, point, &Hash::Sha384.digest(data), sig),
        (Key::Rsa { n, e }, a) if a == RSA_SHA256 => rsa::verify_pkcs1(n, e, Hash::Sha256, &Hash::Sha256.digest(data), sig),
        (Key::Rsa { n, e }, a) if a == RSA_SHA384 => rsa::verify_pkcs1(n, e, Hash::Sha384, &Hash::Sha384.digest(data), sig),
        (Key::Rsa { n, e }, a) if a == RSA_SHA512 => rsa::verify_pkcs1(n, e, Hash::Sha512, &Hash::Sha512.digest(data), sig),
        _ => false,
    }
}

/// A TLS 1.3 signature scheme (RFC 8446 4.2.3) over `data` by `key`.
pub fn check_tls_signature(key: &Key, scheme: u16, data: &[u8], sig: &[u8]) -> bool {
    match (key, scheme) {
        (Key::Ec(Curve::P256, p), 0x0403) => ecdsa::verify(Curve::P256, p, &Hash::Sha256.digest(data), sig),
        (Key::Ec(Curve::P384, p), 0x0503) => ecdsa::verify(Curve::P384, p, &Hash::Sha384.digest(data), sig),
        (Key::Rsa { n, e }, 0x0804) => rsa::verify_pss(n, e, Hash::Sha256, &Hash::Sha256.digest(data), sig),
        (Key::Rsa { n, e }, 0x0805) => rsa::verify_pss(n, e, Hash::Sha384, &Hash::Sha384.digest(data), sig),
        (Key::Rsa { n, e }, 0x0806) => rsa::verify_pss(n, e, Hash::Sha512, &Hash::Sha512.digest(data), sig),
        _ => false,
    }
}

/// The same for a TLS 1.2 ServerKeyExchange: there the number names a hash and a kind of key, not a curve, and the older
/// RSA padding is allowed.
pub fn check_tls12_signature(key: &Key, scheme: u16, data: &[u8], sig: &[u8]) -> bool {
    let hash = match scheme { 0x0401 | 0x0403 => Hash::Sha256, 0x0501 | 0x0503 => Hash::Sha384, 0x0601 | 0x0603 => Hash::Sha512,
                              _ => return check_tls_signature(key, scheme, data, sig) };
    match (key, scheme & 0xff) {
        (Key::Ec(curve, p), 3) => ecdsa::verify(*curve, p, &hash.digest(data), sig),
        (Key::Rsa { n, e }, 1) => rsa::verify_pkcs1(n, e, hash, &hash.digest(data), sig),
        _ => false,
    }
}

/// Check the chain the server sent: `chain` is in DER, the server's certificate first; `roots` are the certificates the
/// caller trusts; `now` is the time (seconds since 1970). Also checks the host name against the first certificate.
pub fn verify_chain(chain: &[Vec<u8>], host: &str, now: i64, roots: &[Cert]) -> Result<Cert, &'static str> {
    let mut certs = Vec::new();
    for c in chain { certs.push(parse(c).ok_or("a certificate in the chain is not understood")?); }
    let leaf = certs.first().ok_or("the server sent no certificate")?.clone();
    if !leaf.dns_names.iter().any(|n| name_matches(n, host)) { return Err("the certificate is not for this host name"); }
    let mut current = leaf.clone();
    for depth in 0..8 {
        if now < current.not_before { return Err("a certificate is not valid yet (check the clock)"); }
        if now > current.not_after { return Err("a certificate has expired (or the clock is wrong)"); }
        // a root that issued it
        if let Some(root) = roots.iter().find(|r| r.subject == current.issuer && check_cert_signature(&r.key, &current.sig_alg, &current.tbs, &current.signature)) {
            if now < root.not_before || now > root.not_after { return Err("the root certificate is outside its validity period"); }
            return Ok(leaf);
        }
        // else an intermediate the server sent
        let issuer = certs.iter().skip(1).find(|c| c.subject == current.issuer && check_cert_signature(&c.key, &current.sig_alg, &current.tbs, &current.signature));
        let Some(issuer) = issuer else { return Err(if depth == 0 { "the certificate's issuer is not trusted" } else { "the chain does not lead to a trusted root" }) };
        if !issuer.is_ca || issuer.key_cert_sign == Some(false) { return Err("an issuing certificate is not a CA"); }
        current = issuer.clone();
    }
    Err("the chain is too long")
}

/// The PEM blocks of a text as DER certificates.
pub fn pem_certs(text: &str) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut inside = false;
    let mut b64 = String::new();
    for line in text.lines() {
        let l = line.trim();
        if l.starts_with("-----BEGIN CERTIFICATE-----") { inside = true; b64.clear(); }
        else if l.starts_with("-----END CERTIFICATE-----") { inside = false; if let Some(d) = base64(&b64) { out.push(d); } }
        else if inside { b64.push_str(l); }
    }
    out
}

pub fn base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes() {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, b'=' => break, b' ' | b'\n' | b'\r' => continue, _ => return None };
        acc = (acc << 6) | v as u32; bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); acc &= (1 << bits) - 1; }
    }
    Some(out)
}

impl core::fmt::Display for Cert {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result { write!(f, "{}", self.dns_names.first().map(|s| s.as_str()).unwrap_or("(no name)").to_string()) }
}
