//! The NIST curves P-256 and P-384: ECDSA signature checks (FIPS 186-4) for certificates and TLS, and the key exchange on them.
use crate::bignum::*;
use alloc::vec::Vec;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Curve { P256, P384 }

struct Params { p: Mont, b: Limbs, gx: Limbs, gy: Limbs, n: Mont, bytes: usize }

fn hex(s: &str) -> Limbs { let b: Vec<u8> = (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect(); from_be(&b) }

impl Curve {
    fn params(self) -> Params {
        match self {
            Curve::P256 => Params {
                p: Mont::new(&hex("ffffffff00000001000000000000000000000000ffffffffffffffffffffffff")),
                b: hex("5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604b"),
                gx: hex("6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296"),
                gy: hex("4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5"),
                n: Mont::new(&hex("ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551")),
                bytes: 32,
            },
            Curve::P384 => Params {
                p: Mont::new(&hex("fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffeffffffff0000000000000000ffffffff")),
                b: hex("b3312fa7e23ee7e4988e056be3f82d19181d9c6efe8141120314088f5013875ac656398d8a2ed19d2a85c8edd3ec2aef"),
                gx: hex("aa87ca22be8b05378eb1c71ef320ad746e1d3b628ba79b9859f741e082542a385502f25dbf55296c3a545e3872760ab7"),
                gy: hex("3617de4a96262c6f5d9e98bf9292dc29f8f41dbd289a147ce9da3113b5f0b8c00a60b1ce1d7e819d7a431d7c90ea0e5f"),
                n: Mont::new(&hex("ffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973")),
                bytes: 48,
            },
        }
    }
    pub fn bytes(self) -> usize { match self { Curve::P256 => 32, Curve::P384 => 48 } }
}

/// A point in Jacobian coordinates, field elements in the Montgomery domain; z = 0 is the point at infinity.
#[derive(Clone)]
struct Pt { x: Limbs, y: Limbs, z: Limbs }

struct Ctx<'a> { c: &'a Params }

impl<'a> Ctx<'a> {
    fn f(&self) -> &Mont { &self.c.p }
    fn inf(&self) -> Pt { let z = alloc::vec![0u32; self.f().len()]; Pt { x: self.f().one(), y: self.f().one(), z } }
    fn is_inf(&self, p: &Pt) -> bool { is_zero(&p.z) }
    fn affine(&self, x: &[u32], y: &[u32]) -> Pt { Pt { x: self.f().to(x), y: self.f().to(y), z: self.f().one() } }

    fn double(&self, p: &Pt) -> Pt {
        let f = self.f();
        if self.is_inf(p) || is_zero(&p.y) { return self.inf(); }
        // a = -3: dbl-2001-b
        let delta = f.mul(&p.z, &p.z);
        let gamma = f.mul(&p.y, &p.y);
        let beta = f.mul(&p.x, &gamma);
        let t = f.mul(&f.sub(&p.x, &delta), &f.add(&p.x, &delta));
        let alpha = f.add(&f.add(&t, &t), &t);
        let beta4 = { let b2 = f.add(&beta, &beta); f.add(&b2, &b2) };
        let beta8 = f.add(&beta4, &beta4);
        let x3 = f.sub(&f.mul(&alpha, &alpha), &beta8);
        let yz = f.add(&p.y, &p.z);
        let z3 = f.sub(&f.sub(&f.mul(&yz, &yz), &gamma), &delta);
        let g2 = f.mul(&gamma, &gamma);
        let g8 = { let a = f.add(&g2, &g2); let b = f.add(&a, &a); f.add(&b, &b) };
        let y3 = f.sub(&f.mul(&alpha, &f.sub(&beta4, &x3)), &g8);
        Pt { x: x3, y: y3, z: z3 }
    }

    fn add(&self, p: &Pt, q: &Pt) -> Pt {
        let f = self.f();
        if self.is_inf(p) { return q.clone(); }
        if self.is_inf(q) { return p.clone(); }
        let z1z1 = f.mul(&p.z, &p.z);
        let z2z2 = f.mul(&q.z, &q.z);
        let u1 = f.mul(&p.x, &z2z2);
        let u2 = f.mul(&q.x, &z1z1);
        let s1 = f.mul(&f.mul(&p.y, &q.z), &z2z2);
        let s2 = f.mul(&f.mul(&q.y, &p.z), &z1z1);
        if cmp(&u1, &u2) == core::cmp::Ordering::Equal {
            return if cmp(&s1, &s2) == core::cmp::Ordering::Equal { self.double(p) } else { self.inf() };
        }
        let h = f.sub(&u2, &u1);
        let h2 = f.add(&h, &h);
        let i = f.mul(&h2, &h2);
        let j = f.mul(&h, &i);
        let r = { let d = f.sub(&s2, &s1); f.add(&d, &d) };
        let v = f.mul(&u1, &i);
        let x3 = f.sub(&f.sub(&f.mul(&r, &r), &j), &f.add(&v, &v));
        let s1j = f.mul(&s1, &j);
        let y3 = f.sub(&f.mul(&r, &f.sub(&v, &x3)), &f.add(&s1j, &s1j));
        let zz = f.add(&p.z, &q.z);
        let z3 = f.mul(&f.sub(&f.sub(&f.mul(&zz, &zz), &z1z1), &z2z2), &h);
        Pt { x: x3, y: y3, z: z3 }
    }

    fn mul_scalar(&self, p: &Pt, k: &[u32]) -> Pt {
        let mut acc = self.inf();
        for i in (0..bit_len(k)).rev() {
            acc = self.double(&acc);
            if bit(k, i) { acc = self.add(&acc, p); }
        }
        acc
    }

    /// The affine x coordinate (plain) of a point that is not at infinity.
    fn x_of(&self, p: &Pt) -> Limbs {
        let f = self.f();
        let zi = f.inv_prime(&f.from(&p.z));                 // z as a plain number, inverted (plain)
        let zi = f.to(&zi);
        let zi2 = f.mul(&zi, &zi);
        f.from(&f.mul(&p.x, &zi2))
    }

    fn on_curve(&self, x: &[u32], y: &[u32]) -> bool {
        let f = self.f();
        if cmp(x, f.modulus()) != core::cmp::Ordering::Less || cmp(y, f.modulus()) != core::cmp::Ordering::Less { return false; }
        let (xm, ym) = (f.to(x), f.to(y));
        let x2 = f.mul(&xm, &xm);
        let x3 = f.mul(&x2, &xm);
        let three_x = f.add(&f.add(&xm, &xm), &xm);
        let rhs = f.add(&f.sub(&x3, &three_x), &f.to(&self.c.b));
        cmp(&f.mul(&ym, &ym), &rhs) == core::cmp::Ordering::Equal
    }
}

/// DER SEQUENCE { INTEGER r, INTEGER s } into the two numbers.
fn parse_sig(der: &[u8]) -> Option<(Limbs, Limbs)> {
    fn len(b: &[u8]) -> Option<(usize, usize)> {
        let first = *b.first()?;
        if first < 0x80 { Some((first as usize, 1)) }
        else { let n = (first & 0x7f) as usize; if n == 0 || n > 2 || b.len() < 1 + n { return None; } Some((b[1..1 + n].iter().fold(0usize, |a, &x| (a << 8) | x as usize), 1 + n)) }
    }
    if *der.first()? != 0x30 { return None; }
    let (l, used) = len(&der[1..])?;
    let body = der.get(1 + used..1 + used + l)?;
    if 1 + used + l != der.len() { return None; }
    let mut parts = Vec::new();
    let mut i = 0;
    while i < body.len() {
        if body[i] != 0x02 { return None; }
        let (n, u) = len(&body[i + 1..])?;
        let v = body.get(i + 1 + u..i + 1 + u + n)?;
        parts.push(from_be(v));
        i += 1 + u + n;
    }
    if parts.len() != 2 { return None; }
    let s = parts.pop()?; let r = parts.pop()?;
    Some((r, s))
}

/// Does `sig` (DER) sign `digest` (the hash of the message) under the public key `point` (04 || X || Y)?
pub fn verify(curve: Curve, point: &[u8], digest: &[u8], sig: &[u8]) -> bool {
    let c = curve.params();
    let ctx = Ctx { c: &c };
    let nb = c.bytes;
    if point.len() != 1 + 2 * nb || point[0] != 4 { return false; }
    let (qx, qy) = (from_be(&point[1..1 + nb]), from_be(&point[1 + nb..]));
    if !ctx.on_curve(&qx, &qy) { return false; }
    let Some((r, s)) = parse_sig(sig) else { return false };
    let n = c.n.modulus();
    if is_zero(&r) || is_zero(&s) || cmp(&r, n) != core::cmp::Ordering::Less || cmp(&s, n) != core::cmp::Ordering::Less { return false; }
    // the leftmost bits of the digest, as many as the order has
    let e_bytes = &digest[..digest.len().min(nb)];
    let e = c.n.reduce(&from_be(e_bytes));
    let w = c.n.inv_prime(&s);
    let u1 = c.n.from(&c.n.mul(&c.n.to(&e), &c.n.to(&w)));
    let u2 = c.n.from(&c.n.mul(&c.n.to(&r), &c.n.to(&w)));
    let g = ctx.affine(&c.gx, &c.gy);
    let q = ctx.affine(&qx, &qy);
    let sum = ctx.add(&ctx.mul_scalar(&g, &u1), &ctx.mul_scalar(&q, &u2));
    if ctx.is_inf(&sum) { return false; }
    let x = c.n.reduce(&ctx.x_of(&sum));
    cmp(&x, &r) == core::cmp::Ordering::Equal
}

/// The point scalar * (x, y), as 04 || X || Y; None for the point at infinity.
fn point_mul(scalar: &[u8], x: &[u32], y: &[u32], c: &Params) -> Option<Vec<u8>> {
    let ctx = Ctx { c };
    let k = c.n.reduce(&from_be(scalar));
    let p = ctx.mul_scalar(&ctx.affine(x, y), &k);
    if ctx.is_inf(&p) { return None; }
    let f = ctx.f();
    let zi = f.to(&f.inv_prime(&f.from(&p.z)));
    let zi2 = f.mul(&zi, &zi);
    let (ax, ay) = (f.from(&f.mul(&p.x, &zi2)), f.from(&f.mul(&p.y, &f.mul(&zi2, &zi))));
    let mut out = alloc::vec![4u8];
    out.extend_from_slice(&to_be(&ax, c.bytes)?);
    out.extend_from_slice(&to_be(&ay, c.bytes)?);
    Some(out)
}

/// The public key of a private key of `curve.bytes()` bytes (not constant-time: for one-time keys).
pub fn public(curve: Curve, private: &[u8]) -> Option<Vec<u8>> {
    let c = curve.params();
    point_mul(private, &c.gx, &c.gy, &c)
}

/// The secret shared with the owner of `peer` (04 || X || Y, checked to be on the curve): the x coordinate.
pub fn shared(curve: Curve, private: &[u8], peer: &[u8]) -> Option<Vec<u8>> {
    let c = curve.params();
    if peer.len() != 1 + 2 * c.bytes || peer[0] != 4 { return None; }
    let (x, y) = (from_be(&peer[1..1 + c.bytes]), from_be(&peer[1 + c.bytes..]));
    if !(Ctx { c: &c }).on_curve(&x, &y) { return None; }
    point_mul(private, &x, &y, &c).map(|p| p[1..1 + c.bytes].to_vec())
}

/// Self-check of the constants: the generator is on the curve and n times it is the point at infinity.
pub fn self_check(curve: Curve) -> bool {
    let c = curve.params();
    let ctx = Ctx { c: &c };
    if !ctx.on_curve(&c.gx, &c.gy) { return false; }
    let g = ctx.affine(&c.gx, &c.gy);
    ctx.is_inf(&ctx.mul_scalar(&g, c.n.modulus()))
}
