//! Big numbers for signature checks: unsigned integers as little-endian 32-bit limbs and arithmetic modulo an odd number
//! with Montgomery multiplication. Only public values pass through here (keys, signatures, hashes), so nothing is done in
//! constant time. Slow (allocating) but small, and fast enough to check a certificate chain.
use alloc::vec;
use alloc::vec::Vec;

pub type Limbs = Vec<u32>;

/// Big-endian bytes to limbs (no leading zero limbs beyond one).
pub fn from_be(b: &[u8]) -> Limbs {
    let mut v = vec![0u32; b.len().div_ceil(4).max(1)];
    for (i, byte) in b.iter().rev().enumerate() { v[i / 4] |= (*byte as u32) << (8 * (i % 4)); }
    v
}

/// Limbs to exactly `len` big-endian bytes (None if the number does not fit).
pub fn to_be(a: &[u32], len: usize) -> Option<Vec<u8>> {
    let mut out = vec![0u8; len];
    for (i, limb) in a.iter().enumerate() {
        for k in 0..4 {
            let byte = (limb >> (8 * k)) as u8;
            let pos = i * 4 + k;
            if pos < len { out[len - 1 - pos] = byte; } else if byte != 0 { return None; }
        }
    }
    Some(out)
}

fn trim(a: &[u32]) -> &[u32] { let mut n = a.len(); while n > 1 && a[n - 1] == 0 { n -= 1; } &a[..n] }

/// Compare as numbers (limb counts may differ).
pub fn cmp(a: &[u32], b: &[u32]) -> core::cmp::Ordering {
    let (a, b) = (trim(a), trim(b));
    if a.len() != b.len() { return a.len().cmp(&b.len()); }
    for i in (0..a.len()).rev() { if a[i] != b[i] { return a[i].cmp(&b[i]); } }
    core::cmp::Ordering::Equal
}

pub fn is_zero(a: &[u32]) -> bool { a.iter().all(|&x| x == 0) }
pub fn bit_len(a: &[u32]) -> usize { let a = trim(a); if a.len() == 1 && a[0] == 0 { 0 } else { a.len() * 32 - a[a.len() - 1].leading_zeros() as usize } }
pub fn bit(a: &[u32], i: usize) -> bool { a.get(i / 32).is_some_and(|l| (l >> (i % 32)) & 1 == 1) }

/// a - b in place (a >= b), the same limb count.
fn sub_in(a: &mut [u32], b: &[u32]) {
    let mut borrow = 0i64;
    for i in 0..a.len() {
        let d = a[i] as i64 - *b.get(i).unwrap_or(&0) as i64 - borrow;
        a[i] = d as u32;
        borrow = (d < 0) as i64;
    }
}
fn add_in(a: &mut [u32], b: &[u32]) -> u32 {
    let mut carry = 0u64;
    for i in 0..a.len() {
        let s = a[i] as u64 + *b.get(i).unwrap_or(&0) as u64 + carry;
        a[i] = s as u32;
        carry = s >> 32;
    }
    carry as u32
}

/// Arithmetic modulo an odd number `n`.
#[derive(Clone)]
pub struct Mont { n: Limbs, ninv: u32, r2: Limbs }

impl Mont {
    pub fn new(n: &[u32]) -> Mont {
        let mut n = trim(n).to_vec();
        if n.len() < 2 { n.push(0); }
        // ninv = -n^-1 mod 2^32 by Newton iteration
        let mut inv = 1u32;
        for _ in 0..5 { inv = inv.wrapping_mul(2u32.wrapping_sub(n[0].wrapping_mul(inv))); }
        let ninv = inv.wrapping_neg();
        let len = n.len();
        // r2 = 2^(64 len) mod n, by doubling 1
        let mut x = vec![0u32; len];
        x[0] = 1;
        for _ in 0..64 * len {
            let carry = x.iter_mut().fold(0u32, |c, l| { let nc = *l >> 31; *l = (*l << 1) | c; nc });
            if carry == 1 || cmp(&x, &n) != core::cmp::Ordering::Less { sub_in(&mut x, &n); }
        }
        Mont { n, ninv, r2: x }
    }
    pub fn modulus(&self) -> &[u32] { &self.n }
    pub fn len(&self) -> usize { self.n.len() }
    pub fn is_empty(&self) -> bool { false }

    /// Montgomery product: a*b/R mod n (inputs already below n).
    pub fn mul(&self, a: &[u32], b: &[u32]) -> Limbs {
        let n = self.len();
        let mut t = vec![0u32; n + 2];
        for i in 0..n {
            let ai = *a.get(i).unwrap_or(&0) as u64;
            let mut carry = 0u64;
            for j in 0..n {
                let v = t[j] as u64 + ai * *b.get(j).unwrap_or(&0) as u64 + carry;
                t[j] = v as u32; carry = v >> 32;
            }
            let v = t[n] as u64 + carry;
            t[n] = v as u32; t[n + 1] = (v >> 32) as u32;
            let m = t[0].wrapping_mul(self.ninv) as u64;
            let mut carry = (t[0] as u64 + m * self.n[0] as u64) >> 32;
            for j in 1..n {
                let v = t[j] as u64 + m * self.n[j] as u64 + carry;
                t[j - 1] = v as u32; carry = v >> 32;
            }
            let v = t[n] as u64 + carry;
            t[n - 1] = v as u32;
            let v2 = t[n + 1] as u64 + (v >> 32);
            t[n] = v2 as u32; t[n + 1] = 0;
        }
        let mut r = t[..n].to_vec();
        if t[n] != 0 || cmp(&r, &self.n) != core::cmp::Ordering::Less { sub_in(&mut r, &self.n); }
        r
    }
    /// Reduce any number below n^2-ish into the Montgomery domain: a*R mod n. `a` must be below n.
    pub fn to(&self, a: &[u32]) -> Limbs { self.mul(a, &self.r2) }
    pub fn from(&self, a: &[u32]) -> Limbs { self.mul(a, &[1]) }
    pub fn one(&self) -> Limbs { self.to(&[1]) }
    pub fn add(&self, a: &[u32], b: &[u32]) -> Limbs {
        let mut r = a.to_vec(); r.resize(self.len(), 0);
        let c = add_in(&mut r, b);
        if c == 1 || cmp(&r, &self.n) != core::cmp::Ordering::Less { sub_in(&mut r, &self.n); }
        r
    }
    pub fn sub(&self, a: &[u32], b: &[u32]) -> Limbs {
        let mut r = a.to_vec(); r.resize(self.len(), 0);
        if cmp(&r, b) == core::cmp::Ordering::Less { add_in(&mut r, &self.n); }
        sub_in(&mut r, b);
        r
    }
    /// A number reduced below n (any size): by shift-and-subtract, slow but only used for hashes and small inputs.
    pub fn reduce(&self, a: &[u32]) -> Limbs {
        let mut r = vec![0u32; self.len() + 1];
        for i in (0..a.len() * 32).rev() {
            let carry = r.iter_mut().fold(0u32, |c, l| { let nc = *l >> 31; *l = (*l << 1) | c; nc });
            debug_assert_eq!(carry, 0);
            r[0] |= bit(a, i) as u32;
            if cmp(&r, &self.n) != core::cmp::Ordering::Less { sub_in(&mut r, &self.n); }
        }
        r.truncate(self.len());
        r
    }
    /// base^exp mod n for `base` below n (plain, not Montgomery, both in and out); `exp` big-endian bytes.
    pub fn pow(&self, base: &[u32], exp: &[u8]) -> Limbs {
        let b = self.to(base);
        let mut acc = self.one();
        for byte in exp { for k in (0..8).rev() { acc = self.mul(&acc, &acc); if (byte >> k) & 1 == 1 { acc = self.mul(&acc, &b); } } }
        self.from(&acc)
    }
    /// The inverse of `a` modulo a prime n (Fermat).
    pub fn inv_prime(&self, a: &[u32]) -> Limbs {
        let mut e = self.n.clone();
        let mut two = vec![0u32; e.len()]; two[0] = 2;
        sub_in(&mut e, &two);
        self.pow(a, &to_be(&e, self.len() * 4).unwrap())
    }
}
