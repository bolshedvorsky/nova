//! Random bytes. A ChaCha20 generator (RFC 8439 block function) that replaces its key after every request, so earlier
//! output cannot be recomputed from its state. It is seeded from the processor's RNDR register or the firmware's random
//! number protocol when there is one; otherwise only from timer jitter and the clock, which is NOT good enough for
//! secrets (it is fine for sequence numbers and ids on a hobby network). `strong` says which it was.
//!
//! A machine without a random source (VirtualBox on ARM) gets one from outside: `scripts/make-disk.sh` writes bytes of
//! the host's /dev/urandom to /var/random-seed. Each boot mixes the file in and replaces it with fresh output before
//! anybody can ask for numbers, so the same seed is not used twice. Whoever can read the disk image can predict the
//! numbers of the next boot (as with any seed file).
use crate::global::Global;

fn quarter(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    s[a] = s[a].wrapping_add(s[b]); s[d] = (s[d] ^ s[a]).rotate_left(16);
    s[c] = s[c].wrapping_add(s[d]); s[b] = (s[b] ^ s[c]).rotate_left(12);
    s[a] = s[a].wrapping_add(s[b]); s[d] = (s[d] ^ s[a]).rotate_left(8);
    s[c] = s[c].wrapping_add(s[d]); s[b] = (s[b] ^ s[c]).rotate_left(7);
}

pub fn chacha_block(key: &[u32; 8], counter: u32, nonce: &[u32; 3]) -> [u32; 16] {
    let mut s = [0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574, key[0], key[1], key[2], key[3], key[4], key[5], key[6], key[7],
                 counter, nonce[0], nonce[1], nonce[2]];
    let start = s;
    for _ in 0..10 {
        quarter(&mut s, 0, 4, 8, 12); quarter(&mut s, 1, 5, 9, 13); quarter(&mut s, 2, 6, 10, 14); quarter(&mut s, 3, 7, 11, 15);
        quarter(&mut s, 0, 5, 10, 15); quarter(&mut s, 1, 6, 11, 12); quarter(&mut s, 2, 7, 8, 13); quarter(&mut s, 3, 4, 9, 14);
    }
    for (w, a) in s.iter_mut().zip(start) { *w = w.wrapping_add(a); }
    s
}

pub struct Generator { key: [u32; 8], pub strong: bool }

impl Generator {
    pub const fn new() -> Generator { Generator { key: [0; 8], strong: false } }
    /// Stir more material into the key.
    pub fn mix(&mut self, material: &[u8]) {
        for chunk in material.chunks(32) {
            for (i, b) in chunk.iter().enumerate() { self.key[i / 4] ^= (*b as u32) << (8 * (i % 4)); }
            let out = chacha_block(&self.key, chunk.len() as u32, &[0; 3]);
            self.key.copy_from_slice(&out[..8]);
        }
    }
    pub fn fill(&mut self, out: &mut [u8]) {
        for (n, chunk) in out.chunks_mut(32).enumerate() {
            let block = chacha_block(&self.key, n as u32, &[1, 0, 0]);
            for (i, b) in chunk.iter_mut().enumerate() { *b = (block[8 + i / 4] >> (8 * (i % 4))) as u8; }
            if n as u32 == u32::MAX { break; }
        }
        let next = chacha_block(&self.key, u32::MAX, &[2, 0, 0]);
        self.key.copy_from_slice(&next[..8]);
    }
}

static GENERATOR: Global<Generator> = Global::new(Generator::new());

pub const SEED_FILE: &str = "var/random-seed";
pub const SEED_LEN: usize = 32;

impl Generator {
    /// Mix in the seed file's bytes and return what to replace them with. A seed of full length makes the generator strong.
    pub fn reseed(&mut self, saved: &[u8]) -> [u8; SEED_LEN] {
        self.mix(saved);
        if saved.len() >= SEED_LEN { self.strong = true; }
        let mut next = [0u8; SEED_LEN];
        self.fill(&mut next);
        next
    }
}

/// Fill `out`; true when the generator was seeded from a hardware source.
pub fn fill(out: &mut [u8]) -> bool {
    #[cfg(target_os = "uefi")]
    imp::stir();
    GENERATOR.with(|g| { g.fill(out); g.strong })
}

#[cfg(target_os = "uefi")]
pub use imp::{install, stir};

#[cfg(target_os = "uefi")]
mod imp {
    use super::*;
    use crate::klog::Fac;
    use crate::{klog_info, platform};
    use core::ffi::c_void;
    use core::ptr::null_mut;
    use nova_sys::*;

    const RNG_GUID: Guid = Guid { a: 0x3152bca5, b: 0xeade, c: 0x433d, d: [0x86, 0x2e, 0xc0, 0x1c, 0xdc, 0x29, 0x1f, 0x44] };
    #[repr(C)]
    struct Rng { get_info: *mut c_void, get_rng: unsafe extern "efiapi" fn(*mut Rng, *const Guid, usize, *mut u8) -> Status }

    fn ticks() -> u64 { let v; unsafe { core::arch::asm!("mrs {0}, cntvct_el0", out(reg) v) }; v }

    /// A little timer jitter with every request.
    pub fn stir() { let t = ticks().to_le_bytes(); GENERATOR.with(|g| g.mix(&t)); }

    fn rndr() -> Option<[u8; 32]> {
        let isar: u64;
        // SAFETY: reading the feature register is allowed at EL1.
        unsafe { core::arch::asm!("mrs {0}, id_aa64isar0_el1", out(reg) isar) };
        if isar >> 60 == 0 { return None; }
        let mut out = [0u8; 32];
        for chunk in out.chunks_mut(8) {
            let (v, ok): (u64, u64);
            // SAFETY: RNDR exists (checked above); the condition flags say whether it delivered.
            unsafe { core::arch::asm!("mrs {0}, s3_3_c2_c4_0", "cset {1}, ne", out(reg) v, out(reg) ok) };
            if ok == 0 { return None; }
            chunk.copy_from_slice(&v.to_le_bytes());
        }
        Some(out)
    }

    fn firmware() -> Option<[u8; 32]> {
        let mut p: *mut c_void = null_mut();
        let mut out = [0u8; 32];
        // SAFETY: EFI_RNG_PROTOCOL as the specification lays it out; a null algorithm means the default one.
        unsafe {
            if (nova_rt::boot_services().locate_protocol)(&RNG_GUID, null_mut(), &mut p) != SUCCESS || p.is_null() { return None; }
            let r = p as *mut Rng;
            (((*r).get_rng)(r, core::ptr::null(), out.len(), out.as_mut_ptr()) == SUCCESS).then_some(out)
        }
    }

    /// Use the saved seed and replace it. False when there is none, or the new one could not be written (the old one
    /// would then be used again, so it does not count).
    fn seed_file() -> bool {
        crate::store::STORE.with(|s| {
            let Some(i) = s.find(SEED_FILE) else {
                let _ = s.create(SEED_FILE, false).map(|i| { s.get_mut(i).data = GENERATOR.with(|g| g.reseed(&[])).to_vec(); s.save(i) });
                return false;
            };
            let saved = s.get(i).data.clone();
            let was = GENERATOR.with(|g| g.strong);
            let next = GENERATOR.with(|g| g.reseed(&saved));
            s.get_mut(i).data = next.to_vec();
            let written = s.save(i);
            s.sync();
            if !written { GENERATOR.with(|g| g.strong = was); }
            written && saved.len() >= SEED_LEN
        })
    }

    /// Seed the generator (boot step).
    pub fn install() {
        let mut source = "timer jitter only (not for secrets)";
        if let Some(s) = rndr() { source = "the processor (RNDR)"; GENERATOR.with(|g| { g.mix(&s); g.strong = true; }); }
        if let Some(s) = firmware() { source = "the firmware"; GENERATOR.with(|g| { g.mix(&s); g.strong = true; }); }
        // jitter and the calendar in any case
        let mut jitter = [0u8; 256];
        for b in jitter.iter_mut() {
            // SAFETY: Stall only waits.
            unsafe { (nova_rt::boot_services().stall)(1) };
            *b = ticks() as u8;
        }
        let when = platform::now().map(|t| [t.0 as u8, t.1 as u8, t.2 as u8, t.3 as u8, t.4 as u8, t.5 as u8]).unwrap_or_default();
        GENERATOR.with(|g| { g.mix(&jitter); g.mix(&when); });
        if seed_file() && source.starts_with("timer") { source = "the seed file /var/random-seed"; }
        klog_info!(Fac::Kernel, "random numbers seeded from {}", source);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn block_function_of_rfc_8439() {
        let mut key = [0u32; 8];
        for (i, w) in key.iter_mut().enumerate() { let b = (i * 4) as u8; *w = u32::from_le_bytes([b, b + 1, b + 2, b + 3]); }
        let out = chacha_block(&key, 1, &[0x0900_0000, 0x4a00_0000, 0]);
        assert_eq!(out[..4], [0xe4e7_f110, 0x1559_3bd1, 0x1fdd_0f50, 0xc471_20a3]);
        assert_eq!(out[12..], [0xd19c_12b5, 0xb94e_16de, 0xe883_d0cb, 0x4e3c_50a2]);
    }
    #[test]
    fn a_saved_seed_is_replaced() {
        let (mut a, mut b) = (Generator::new(), Generator::new());
        let first = a.reseed(&[7; SEED_LEN]);
        assert!(a.strong && first != [7; SEED_LEN]);
        assert!(a.reseed(&first) != first);
        b.reseed(&[1, 2, 3]);
        assert!(!b.strong);
    }
    #[test]
    fn requests_differ_and_seeds_matter() {
        let (mut a, mut b) = (Generator::new(), Generator::new());
        let (mut x, mut y, mut z) = ([0u8; 80], [0u8; 80], [0u8; 80]);
        a.fill(&mut x); a.fill(&mut y); b.mix(b"seed"); b.fill(&mut z);
        assert!(x != y && x != z && x.iter().any(|&v| v != 0) && x[..32] != x[32..64]);
    }
}
