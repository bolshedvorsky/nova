//! The cryptography TLS 1.3 needs, written for Nova (no third-party code): SHA-256, HMAC, HKDF, AES-128-GCM and X25519.
//! Every piece is checked against the published test vectors (`tests/crypto.rs`). Not written to resist timing attacks on
//! the cache (AES uses a table, GHASH a loop over bits): fine for a hobby OS fetching a web page, not for secrets that
//! live for long.
use alloc::vec::Vec;

// ------------------------------------------------------------------ SHA-256 (FIPS 180-4)
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
    0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
    0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

#[derive(Clone)]
pub struct Sha256 { h: [u32; 8], buf: [u8; 64], used: usize, total: u64 }

impl Default for Sha256 { fn default() -> Self { Self::new() } }

impl Sha256 {
    pub fn new() -> Sha256 {
        Sha256 { h: [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19], buf: [0; 64], used: 0, total: 0 }
    }
    fn block(h: &mut [u32; 8], b: &[u8]) {
        let mut w = [0u32; 64];
        for i in 0..16 { w[i] = u32::from_be_bytes([b[4 * i], b[4 * i + 1], b[4 * i + 2], b[4 * i + 3]]); }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b_, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
        for i in 0..64 {
            let t1 = hh.wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25)).wrapping_add((e & f) ^ (!e & g)).wrapping_add(K[i]).wrapping_add(w[i]);
            let t2 = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22)).wrapping_add((a & b_) ^ (a & c) ^ (b_ & c));
            hh = g; g = f; f = e; e = d.wrapping_add(t1); d = c; c = b_; b_ = a; a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b_, c, d, e, f, g, hh]) { *x = x.wrapping_add(y); }
    }
    pub fn update(&mut self, mut data: &[u8]) {
        self.total += data.len() as u64;
        if self.used > 0 {
            let n = (64 - self.used).min(data.len());
            self.buf[self.used..self.used + n].copy_from_slice(&data[..n]);
            self.used += n; data = &data[n..];
            if self.used == 64 { let b = self.buf; Self::block(&mut self.h, &b); self.used = 0; }
        }
        while data.len() >= 64 { Self::block(&mut self.h, &data[..64]); data = &data[64..]; }
        if !data.is_empty() { self.buf[..data.len()].copy_from_slice(data); self.used = data.len(); }
    }
    pub fn finish(mut self) -> [u8; 32] {
        let bits = self.total * 8;
        let mut pad = [0u8; 72];
        pad[0] = 0x80;
        let padlen = if self.used < 56 { 56 - self.used } else { 120 - self.used };
        pad[padlen..padlen + 8].copy_from_slice(&bits.to_be_bytes());
        let total = self.total;
        self.update(&pad[..padlen + 8]);
        self.total = total;
        let mut out = [0u8; 32];
        for (i, x) in self.h.iter().enumerate() { out[4 * i..4 * i + 4].copy_from_slice(&x.to_be_bytes()); }
        out
    }
}

pub fn sha256(data: &[u8]) -> [u8; 32] { let mut s = Sha256::new(); s.update(data); s.finish() }

// ------------------------------------------------------------------ HMAC and HKDF (RFC 2104, RFC 5869)
pub fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 { k[..32].copy_from_slice(&sha256(key)); } else { k[..key.len()].copy_from_slice(key); }
    let mut inner = Sha256::new();
    inner.update(&k.map(|b| b ^ 0x36));
    for p in parts { inner.update(p); }
    let mut outer = Sha256::new();
    outer.update(&k.map(|b| b ^ 0x5c));
    outer.update(&inner.finish());
    outer.finish()
}

pub fn hkdf_extract(salt: &[u8], ikm: &[u8]) -> [u8; 32] { hmac_sha256(if salt.is_empty() { &[0u8; 32] } else { salt }, &[ikm]) }

pub fn hkdf_expand(prk: &[u8], info: &[u8], len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len);
    let mut t: Vec<u8> = Vec::new();
    let mut i = 1u8;
    while out.len() < len {
        let block = hmac_sha256(prk, &[&t, info, &[i]]);
        t = block.to_vec();
        out.extend_from_slice(&t);
        i += 1;
    }
    out.truncate(len);
    out
}

/// The TLS 1.2 key derivation function with SHA-256 (RFC 5246 5).
pub fn prf_sha256(secret: &[u8], label: &str, seed: &[&[u8]], len: usize) -> Vec<u8> {
    let mut s = label.as_bytes().to_vec();
    for p in seed { s.extend_from_slice(p); }
    let mut a = hmac_sha256(secret, &[&s]);
    let mut out = Vec::with_capacity(len + 32);
    while out.len() < len {
        out.extend_from_slice(&hmac_sha256(secret, &[&a, &s]));
        a = hmac_sha256(secret, &[&a]);
    }
    out.truncate(len);
    out
}

/// TLS 1.3 HKDF-Expand-Label (RFC 8446 7.1).
pub fn expand_label(secret: &[u8], label: &str, context: &[u8], len: usize) -> Vec<u8> {
    let mut info = Vec::new();
    info.extend_from_slice(&(len as u16).to_be_bytes());
    info.push((6 + label.len()) as u8);
    info.extend_from_slice(b"tls13 ");
    info.extend_from_slice(label.as_bytes());
    info.push(context.len() as u8);
    info.extend_from_slice(context);
    hkdf_expand(secret, &info, len)
}

// ------------------------------------------------------------------ AES-128 and GCM (FIPS 197, SP 800-38D)
const fn xtime(a: u8) -> u8 { (a << 1) ^ (if a & 0x80 != 0 { 0x1b } else { 0 }) }
const fn gmul(mut a: u8, mut b: u8) -> u8 {
    let mut p = 0;
    let mut i = 0;
    while i < 8 { if b & 1 != 0 { p ^= a; } a = xtime(a); b >>= 1; i += 1; }
    p
}
const fn make_sbox() -> [u8; 256] {
    let mut s = [0u8; 256];
    let mut x = 0usize;
    while x < 256 {
        // the inverse is x^254
        let mut inv = 1u8; let mut base = x as u8; let mut e = 254u32;
        if x == 0 { inv = 0; } else {
            while e > 0 { if e & 1 != 0 { inv = gmul(inv, base); } base = gmul(base, base); e >>= 1; }
        }
        let b = inv;
        s[x] = b ^ b.rotate_left(1) ^ b.rotate_left(2) ^ b.rotate_left(3) ^ b.rotate_left(4) ^ 0x63;
        x += 1;
    }
    s
}
static SBOX: [u8; 256] = make_sbox();

#[derive(Clone)]
pub struct Aes128 { rk: [[u8; 16]; 11] }

impl Aes128 {
    pub fn new(key: &[u8; 16]) -> Aes128 {
        let mut w = [[0u8; 4]; 44];
        for i in 0..4 { w[i].copy_from_slice(&key[4 * i..4 * i + 4]); }
        let mut rcon = 1u8;
        for i in 4..44 {
            let mut t = w[i - 1];
            if i % 4 == 0 {
                t = [SBOX[t[1] as usize] ^ rcon, SBOX[t[2] as usize], SBOX[t[3] as usize], SBOX[t[0] as usize]];
                rcon = xtime(rcon);
            }
            for j in 0..4 { w[i][j] = w[i - 4][j] ^ t[j]; }
        }
        let mut rk = [[0u8; 16]; 11];
        for r in 0..11 { for c in 0..4 { rk[r][4 * c..4 * c + 4].copy_from_slice(&w[4 * r + c]); } }
        Aes128 { rk }
    }
    pub fn encrypt_block(&self, block: &mut [u8; 16]) {
        for i in 0..16 { block[i] ^= self.rk[0][i]; }
        for round in 1..=10 {
            let mut t = [0u8; 16];
            for i in 0..16 { t[i] = SBOX[block[i] as usize]; }
            // ShiftRows: byte (row r, column c) moves to column c - r
            let mut s = [0u8; 16];
            for c in 0..4 { for r in 0..4 { s[4 * c + r] = t[4 * ((c + r) % 4) + r]; } }
            if round < 10 {
                for c in 0..4 {
                    let col = [s[4 * c], s[4 * c + 1], s[4 * c + 2], s[4 * c + 3]];
                    let all = col[0] ^ col[1] ^ col[2] ^ col[3];
                    for r in 0..4 { s[4 * c + r] = col[r] ^ all ^ xtime(col[r] ^ col[(r + 1) % 4]); }
                }
            }
            for i in 0..16 { block[i] = s[i] ^ self.rk[round][i]; }
        }
    }
}

fn ghash_mul(x: u128, h: u128) -> u128 {
    let mut z = 0u128;
    let mut v = h;
    for i in 0..128 {
        if (x >> (127 - i)) & 1 == 1 { z ^= v; }
        v = if v & 1 == 1 { (v >> 1) ^ (0xe1u128 << 120) } else { v >> 1 };
    }
    z
}

#[derive(Clone)]
pub struct AesGcm { aes: Aes128, h: u128 }

impl AesGcm {
    pub fn new(key: &[u8; 16]) -> AesGcm {
        let aes = Aes128::new(key);
        let mut z = [0u8; 16];
        aes.encrypt_block(&mut z);
        AesGcm { aes, h: u128::from_be_bytes(z) }
    }
    fn ghash(&self, aad: &[u8], ct: &[u8]) -> u128 {
        let mut y = 0u128;
        for part in [aad, ct] {
            for chunk in part.chunks(16) {
                let mut b = [0u8; 16];
                b[..chunk.len()].copy_from_slice(chunk);
                y = ghash_mul(y ^ u128::from_be_bytes(b), self.h);
            }
        }
        let lens = ((aad.len() as u128 * 8) << 64) | (ct.len() as u128 * 8);
        ghash_mul(y ^ lens, self.h)
    }
    fn ctr(&self, iv: &[u8; 12], data: &mut [u8]) {
        let mut counter = 2u32;
        for chunk in data.chunks_mut(16) {
            let mut block = [0u8; 16];
            block[..12].copy_from_slice(iv);
            block[12..].copy_from_slice(&counter.to_be_bytes());
            self.aes.encrypt_block(&mut block);
            for (d, k) in chunk.iter_mut().zip(block) { *d ^= k; }
            counter = counter.wrapping_add(1);
        }
    }
    fn tag(&self, iv: &[u8; 12], aad: &[u8], ct: &[u8]) -> [u8; 16] {
        let mut j0 = [0u8; 16];
        j0[..12].copy_from_slice(iv);
        j0[15] = 1;
        self.aes.encrypt_block(&mut j0);
        (self.ghash(aad, ct) ^ u128::from_be_bytes(j0)).to_be_bytes()
    }
    /// Encrypt `data` in place; the 16-byte tag.
    pub fn seal(&self, iv: &[u8; 12], aad: &[u8], data: &mut [u8]) -> [u8; 16] {
        self.ctr(iv, data);
        self.tag(iv, aad, data)
    }
    /// Decrypt in place after checking the tag; false (data untouched) when it does not match.
    pub fn open(&self, iv: &[u8; 12], aad: &[u8], data: &mut [u8], tag: &[u8]) -> bool {
        let want = self.tag(iv, aad, data);
        let mut diff = 0u8;
        for (a, b) in want.iter().zip(tag) { diff |= a ^ b; }
        if diff != 0 || tag.len() != 16 { return false; }
        self.ctr(iv, data);
        true
    }
}

// ------------------------------------------------------------------ X25519 (RFC 7748), after TweetNaCl
type Gf = [i64; 16];

fn car(o: &mut Gf) {
    for i in 0..16 {
        o[i] += 1 << 16;
        let c = o[i] >> 16;
        if i < 15 { o[i + 1] += c - 1; } else { o[0] += 38 * (c - 1); }
        o[i] -= c << 16;
    }
}
fn sel(p: &mut Gf, q: &mut Gf, b: i64) {
    let c = !(b - 1);
    for i in 0..16 { let t = c & (p[i] ^ q[i]); p[i] ^= t; q[i] ^= t; }
}
fn pack(n: &Gf) -> [u8; 32] {
    let mut t = *n;
    car(&mut t); car(&mut t); car(&mut t);
    for _ in 0..2 {
        let mut m = [0i64; 16];
        m[0] = t[0] - 0xffed;
        for i in 1..15 { m[i] = t[i] - 0xffff - ((m[i - 1] >> 16) & 1); m[i - 1] &= 0xffff; }
        m[15] = t[15] - 0x7fff - ((m[14] >> 16) & 1);
        let b = (m[15] >> 16) & 1;
        m[14] &= 0xffff;
        sel(&mut t, &mut m, 1 - b);
    }
    let mut o = [0u8; 32];
    for i in 0..16 { o[2 * i] = (t[i] & 0xff) as u8; o[2 * i + 1] = (t[i] >> 8) as u8; }
    o
}
fn unpack(n: &[u8; 32]) -> Gf {
    let mut o = [0i64; 16];
    for i in 0..16 { o[i] = n[2 * i] as i64 + ((n[2 * i + 1] as i64) << 8); }
    o[15] &= 0x7fff;
    o
}
fn add(a: &Gf, b: &Gf) -> Gf { let mut o = [0; 16]; for i in 0..16 { o[i] = a[i] + b[i]; } o }
fn sub(a: &Gf, b: &Gf) -> Gf { let mut o = [0; 16]; for i in 0..16 { o[i] = a[i] - b[i]; } o }
fn mul(a: &Gf, b: &Gf) -> Gf {
    let mut t = [0i64; 31];
    for i in 0..16 { for j in 0..16 { t[i + j] += a[i] * b[j]; } }
    for i in 0..15 { t[i] += 38 * t[i + 16]; }
    let mut o = [0i64; 16];
    o.copy_from_slice(&t[..16]);
    car(&mut o); car(&mut o);
    o
}
fn inv(i: &Gf) -> Gf {
    let mut c = *i;
    for a in (0..=253).rev() { c = mul(&c, &c); if a != 2 && a != 4 { c = mul(&c, i); } }
    c
}

/// X25519 scalar multiplication: `scalar` times the point with u-coordinate `point`.
pub fn x25519(scalar: &[u8; 32], point: &[u8; 32]) -> [u8; 32] {
    let mut z = *scalar;
    z[31] = (z[31] & 127) | 64;
    z[0] &= 248;
    let x = unpack(point);
    let (mut a, mut b, mut c, mut d) = ([0i64; 16], x, [0i64; 16], [0i64; 16]);
    a[0] = 1; d[0] = 1;
    let k121665: Gf = { let mut g = [0i64; 16]; g[0] = 0xdb41; g[1] = 1; g };
    for i in (0..=254).rev() {
        let r = ((z[i >> 3] >> (i & 7)) & 1) as i64;
        sel(&mut a, &mut b, r); sel(&mut c, &mut d, r);
        let e = add(&a, &c); a = sub(&a, &c);
        c = add(&b, &d); b = sub(&b, &d);
        d = mul(&e, &e);
        let f = mul(&a, &a);
        a = mul(&c, &a);
        c = mul(&b, &e);
        let e = add(&a, &c); a = sub(&a, &c);
        b = mul(&a, &a);
        c = sub(&d, &f);
        a = mul(&c, &k121665);
        a = add(&a, &d);
        c = mul(&c, &a);
        a = mul(&d, &f);
        d = mul(&b, &x);
        b = mul(&e, &e);
        sel(&mut a, &mut b, r); sel(&mut c, &mut d, r);
    }
    let ci = inv(&c);
    pack(&mul(&a, &ci))
}

/// The public key for a private scalar: X25519 with the base point (u = 9).
pub fn x25519_public(scalar: &[u8; 32]) -> [u8; 32] { let mut base = [0u8; 32]; base[0] = 9; x25519(scalar, &base) }

// ------------------------------------------------------------------ SHA-384 and SHA-512 (FIPS 180-4)
const K512: [u64; 80] = [
    0x428a2f98d728ae22, 0x7137449123ef65cd, 0xb5c0fbcfec4d3b2f, 0xe9b5dba58189dbbc, 0x3956c25bf348b538, 0x59f111f1b605d019, 0x923f82a4af194f9b, 0xab1c5ed5da6d8118,
    0xd807aa98a3030242, 0x12835b0145706fbe, 0x243185be4ee4b28c, 0x550c7dc3d5ffb4e2, 0x72be5d74f27b896f, 0x80deb1fe3b1696b1, 0x9bdc06a725c71235, 0xc19bf174cf692694,
    0xe49b69c19ef14ad2, 0xefbe4786384f25e3, 0x0fc19dc68b8cd5b5, 0x240ca1cc77ac9c65, 0x2de92c6f592b0275, 0x4a7484aa6ea6e483, 0x5cb0a9dcbd41fbd4, 0x76f988da831153b5,
    0x983e5152ee66dfab, 0xa831c66d2db43210, 0xb00327c898fb213f, 0xbf597fc7beef0ee4, 0xc6e00bf33da88fc2, 0xd5a79147930aa725, 0x06ca6351e003826f, 0x142929670a0e6e70,
    0x27b70a8546d22ffc, 0x2e1b21385c26c926, 0x4d2c6dfc5ac42aed, 0x53380d139d95b3df, 0x650a73548baf63de, 0x766a0abb3c77b2a8, 0x81c2c92e47edaee6, 0x92722c851482353b,
    0xa2bfe8a14cf10364, 0xa81a664bbc423001, 0xc24b8b70d0f89791, 0xc76c51a30654be30, 0xd192e819d6ef5218, 0xd69906245565a910, 0xf40e35855771202a, 0x106aa07032bbd1b8,
    0x19a4c116b8d2d0c8, 0x1e376c085141ab53, 0x2748774cdf8eeb99, 0x34b0bcb5e19b48a8, 0x391c0cb3c5c95a63, 0x4ed8aa4ae3418acb, 0x5b9cca4f7763e373, 0x682e6ff3d6b2b8a3,
    0x748f82ee5defb2fc, 0x78a5636f43172f60, 0x84c87814a1f0ab72, 0x8cc702081a6439ec, 0x90befffa23631e28, 0xa4506cebde82bde9, 0xbef9a3f7b2c67915, 0xc67178f2e372532b,
    0xca273eceea26619c, 0xd186b8c721c0c207, 0xeada7dd6cde0eb1e, 0xf57d4f7fee6ed178, 0x06f067aa72176fba, 0x0a637dc5a2c898a6, 0x113f9804bef90dae, 0x1b710b35131c471b,
    0x28db77f523047d84, 0x32caab7b40c72493, 0x3c9ebe0a15c9bebc, 0x431d67c49c100d4c, 0x4cc5d4becb3e42b6, 0x597f299cfc657e2a, 0x5fcb6fab3ad6faec, 0x6c44198c4a475817,
];

#[derive(Clone)]
pub struct Sha512 { h: [u64; 8], buf: [u8; 128], used: usize, total: u128, out_len: usize }

impl Sha512 {
    pub fn new() -> Sha512 {
        Sha512 { h: [0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1, 0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179],
                 buf: [0; 128], used: 0, total: 0, out_len: 64 }
    }
    pub fn new384() -> Sha512 {
        Sha512 { h: [0xcbbb9d5dc1059ed8, 0x629a292a367cd507, 0x9159015a3070dd17, 0x152fecd8f70e5939, 0x67332667ffc00b31, 0x8eb44a8768581511, 0xdb0c2e0d64f98fa7, 0x47b5481dbefa4fa4],
                 buf: [0; 128], used: 0, total: 0, out_len: 48 }
    }
    fn block(h: &mut [u64; 8], b: &[u8]) {
        let mut w = [0u64; 80];
        for i in 0..16 { w[i] = u64::from_be_bytes(b[8 * i..8 * i + 8].try_into().unwrap()); }
        for i in 16..80 {
            let s0 = w[i - 15].rotate_right(1) ^ w[i - 15].rotate_right(8) ^ (w[i - 15] >> 7);
            let s1 = w[i - 2].rotate_right(19) ^ w[i - 2].rotate_right(61) ^ (w[i - 2] >> 6);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b_, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
        for i in 0..80 {
            let t1 = hh.wrapping_add(e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41)).wrapping_add((e & f) ^ (!e & g)).wrapping_add(K512[i]).wrapping_add(w[i]);
            let t2 = (a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39)).wrapping_add((a & b_) ^ (a & c) ^ (b_ & c));
            hh = g; g = f; f = e; e = d.wrapping_add(t1); d = c; c = b_; b_ = a; a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b_, c, d, e, f, g, hh]) { *x = x.wrapping_add(y); }
    }
    pub fn update(&mut self, mut data: &[u8]) {
        self.total += data.len() as u128;
        if self.used > 0 {
            let n = (128 - self.used).min(data.len());
            self.buf[self.used..self.used + n].copy_from_slice(&data[..n]);
            self.used += n; data = &data[n..];
            if self.used == 128 { let b = self.buf; Self::block(&mut self.h, &b); self.used = 0; }
        }
        while data.len() >= 128 { Self::block(&mut self.h, &data[..128]); data = &data[128..]; }
        if !data.is_empty() { self.buf[..data.len()].copy_from_slice(data); self.used = data.len(); }
    }
    pub fn finish(mut self) -> Vec<u8> {
        let bits = self.total * 8;
        let mut pad = [0u8; 144];
        pad[0] = 0x80;
        let padlen = if self.used < 112 { 112 - self.used } else { 240 - self.used };
        pad[padlen..padlen + 16].copy_from_slice(&bits.to_be_bytes());
        let total = self.total;
        self.update(&pad[..padlen + 16]);
        self.total = total;
        let mut out = Vec::with_capacity(64);
        for x in self.h.iter() { out.extend_from_slice(&x.to_be_bytes()); }
        out.truncate(self.out_len);
        out
    }
}
impl Default for Sha512 { fn default() -> Self { Self::new() } }

pub fn sha384(data: &[u8]) -> Vec<u8> { let mut s = Sha512::new384(); s.update(data); s.finish() }
pub fn sha512(data: &[u8]) -> Vec<u8> { let mut s = Sha512::new(); s.update(data); s.finish() }
