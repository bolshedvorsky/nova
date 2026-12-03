//! Heap safety net shared by the allocators: freed memory is poisoned, and a debug build (`make DEBUG=1`) also puts red
//! zones around every block and checks them when it is freed. Pure pointer code, so it is tested on the host.

/// What freed memory is filled with.
pub const POISON: u8 = 0xCC;
/// What the red zones are filled with.
pub const ZONE: u8 = 0xFD;
/// Bytes in each red zone.
pub const ZONE_LEN: usize = 16;
/// Room in front of a guarded block: {raw pointer, size} and the front zone.
const FRONT: usize = 2 * ZONE_LEN;

/// Fill a block that is about to be freed.
///
/// # Safety
/// `p` must be valid for writes of `size` bytes.
pub unsafe fn poison(p: *mut u8, size: usize) { core::ptr::write_bytes(p, POISON, size) }

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Fault { Underrun, Overrun }

/// Bytes to ask the underlying (8-byte aligned) allocator for.
pub fn total(size: usize, align: usize) -> usize { FRONT + align.max(8) + size + ZONE_LEN }

/// Lay out a guarded block inside `raw` and return the caller's pointer.
///
/// # Safety
/// `raw` must be 8-byte aligned and valid for `total(size, align)` bytes; `align` a power of two.
pub unsafe fn wrap(raw: *mut u8, size: usize, align: usize) -> *mut u8 {
    let a = align.max(8);
    let skip = ((raw as usize + FRONT + a - 1) & !(a - 1)) - raw as usize;
    let user = raw.add(skip);
    (user.sub(FRONT) as *mut usize).write(raw as usize);
    (user.sub(FRONT) as *mut usize).add(1).write(size);
    core::ptr::write_bytes(user.sub(ZONE_LEN), ZONE, ZONE_LEN);
    core::ptr::write_bytes(user.add(size), ZONE, ZONE_LEN);
    user
}

/// Check both zones of a block of `size` bytes; the raw pointer to hand back when they are intact.
///
/// # Safety
/// `user` must come from `wrap` and not have been freed.
pub unsafe fn unwrap(user: *mut u8, size: usize) -> Result<*mut u8, Fault> {
    let intact = |p: *const u8| core::slice::from_raw_parts(p, ZONE_LEN).iter().all(|&b| b == ZONE);
    if !intact(user.sub(ZONE_LEN)) || (user.sub(FRONT) as *const usize).add(1).read() != size { return Err(Fault::Underrun); }
    if !intact(user.add(size)) { return Err(Fault::Overrun); }
    Ok((user.sub(FRONT) as *const usize).read() as *mut u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn poison_fills_exactly_the_block() {
        let mut b = [1u8; 12];
        unsafe { poison(b.as_mut_ptr().add(2), 8) };
        assert_eq!(b, [1, 1, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 0xCC, 1, 1]);
    }

    #[test]
    fn red_zones_catch_writes_on_either_side() {
        let mut arena = [0u64; 64];
        let raw = arena.as_mut_ptr() as *mut u8;
        for align in [1, 8, 16, 64] {
            assert!(total(24, align) <= 512);
            unsafe {
                let p = wrap(raw, 24, align);
                assert_eq!(p as usize % align, 0);
                assert!(p.add(24 + ZONE_LEN) as usize <= raw as usize + total(24, align));
                core::ptr::write_bytes(p, 7, 24);
                assert_eq!(unwrap(p, 24), Ok(raw));
                *p.add(24) = 0;
                assert_eq!(unwrap(p, 24), Err(Fault::Overrun));
                *p.add(24) = ZONE;
                *p.sub(1) = 0;
                assert_eq!(unwrap(p, 24), Err(Fault::Underrun));
            }
        }
    }
}
