//! RSA signature checks (RFC 8017): PKCS#1 v1.5 and PSS, with SHA-256, SHA-384 and SHA-512.
use crate::bignum::*;
use crate::crypto::{sha256, sha384, sha512};
use alloc::vec;
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hash { Sha256, Sha384, Sha512 }

impl Hash {
    pub fn len(self) -> usize { match self { Hash::Sha256 => 32, Hash::Sha384 => 48, Hash::Sha512 => 64 } }
    pub fn is_empty(self) -> bool { false }
    pub fn digest(self, data: &[u8]) -> Vec<u8> { match self { Hash::Sha256 => sha256(data).to_vec(), Hash::Sha384 => sha384(data), Hash::Sha512 => sha512(data) } }
    fn prefix(self) -> &'static [u8] {
        match self {
            Hash::Sha256 => &[0x30, 0x31, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01, 0x05, 0x00, 0x04, 0x20],
            Hash::Sha384 => &[0x30, 0x41, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x02, 0x05, 0x00, 0x04, 0x30],
            Hash::Sha512 => &[0x30, 0x51, 0x30, 0x0d, 0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03, 0x05, 0x00, 0x04, 0x40],
        }
    }
}

/// sig^e mod n as `k` bytes (k = the modulus length), None when the signature is out of range.
fn public_op(n: &[u8], e: &[u8], sig: &[u8]) -> Option<(Vec<u8>, usize)> {
    let n_l = from_be(n);
    let bits = bit_len(&n_l);
    if bits < 1024 || n.first() == Some(&0) && n.len() > 1 && n[1] & 0x80 == 0 { return None; }
    let k = bits.div_ceil(8);
    if sig.len() != k { return None; }
    let m = Mont::new(&n_l);
    let s = from_be(sig);
    if cmp(&s, m.modulus()) != core::cmp::Ordering::Less { return None; }
    let e_trim: &[u8] = { let mut i = 0; while i + 1 < e.len() && e[i] == 0 { i += 1; } &e[i..] };
    let r = m.pow(&s, e_trim);
    Some((to_be(&r, k)?, bits))
}

/// RSASSA-PKCS1-v1_5: `digest` is the hash of the message.
pub fn verify_pkcs1(n: &[u8], e: &[u8], hash: Hash, digest: &[u8], sig: &[u8]) -> bool {
    let Some((em, _)) = public_op(n, e, sig) else { return false };
    if digest.len() != hash.len() { return false; }
    let t: Vec<u8> = hash.prefix().iter().chain(digest.iter()).copied().collect();
    if em.len() < t.len() + 11 { return false; }
    let mut want = vec![0u8, 1];
    want.extend(core::iter::repeat(0xff).take(em.len() - t.len() - 3));
    want.push(0);
    want.extend_from_slice(&t);
    em == want
}

fn mgf1(hash: Hash, seed: &[u8], len: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut counter = 0u32;
    while out.len() < len {
        let mut input = seed.to_vec();
        input.extend_from_slice(&counter.to_be_bytes());
        out.extend_from_slice(&hash.digest(&input));
        counter += 1;
    }
    out.truncate(len);
    out
}

/// RSASSA-PSS with MGF1 of the same hash; any salt length.
pub fn verify_pss(n: &[u8], e: &[u8], hash: Hash, digest: &[u8], sig: &[u8]) -> bool {
    let Some((full, bits)) = public_op(n, e, sig) else { return false };
    if digest.len() != hash.len() { return false; }
    let em_bits = bits - 1;
    let em_len = em_bits.div_ceil(8);
    let em = &full[full.len() - em_len..];
    if full[..full.len() - em_len].iter().any(|&b| b != 0) { return false; }
    let h_len = hash.len();
    if em_len < h_len + 2 || em[em_len - 1] != 0xbc { return false; }
    let (masked, rest) = em.split_at(em_len - h_len - 1);
    let h = &rest[..h_len];
    let extra = 8 * em_len - em_bits;
    if extra > 0 && masked[0] >> (8 - extra) != 0 { return false; }
    let mask = mgf1(hash, h, masked.len());
    let mut db: Vec<u8> = masked.iter().zip(mask).map(|(a, b)| a ^ b).collect();
    if extra > 0 { db[0] &= 0xff >> extra; }
    let Some(i) = db.iter().position(|&b| b != 0) else { return false };
    if db[i] != 1 { return false; }
    let salt = &db[i + 1..];
    let mut m = vec![0u8; 8];
    m.extend_from_slice(digest);
    m.extend_from_slice(salt);
    hash.digest(&m) == h
}
