//! What differs between machines: the privilege level the firmware runs us at, and how to reach PSCI.
//!
//! A virtual machine usually starts Nova at EL1; real hardware usually at EL2. At EL2 without the "host extensions"
//! (`HCR_EL2.E2H` = 0) the exception and translation registers have their own `_el2` names; with them, the `_el1` names
//! reach the EL2 registers, so the EL1 code serves as it is.
//!
//! Power control (reset, shutdown, starting cores) is PSCI, called with `hvc` or `smc` depending on the machine. The
//! firmware says which in the ACPI FADT. Using the wrong one is a fault, so without a table Nova goes by its level.
//!
//! The cores are listed in the ACPI MADT by their affinity numbers (MPIDR), which need not be 0, 1, 2: a chip with
//! clusters, or one core per "level 1" group, numbers them 0x000, 0x100, 0x200 and so on.

use alloc::vec::Vec;

/// The bits of MPIDR that name a core (affinity levels 0 to 3).
pub const AFFINITY: u64 = 0xff_00ff_ffff;

/// How PSCI is reached.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Conduit { Hvc, Smc, None }

/// The conduit an ACPI FADT names (its ARM boot flags, ACPI 5.1 and later); `Option::None` when the table is too short
/// to say.
pub fn fadt_conduit(fadt: &[u8]) -> Option<Conduit> {
    if fadt.get(..4) != Some(b"FACP") { return Option::None; }
    let flags = *fadt.get(129)?;
    Some(if flags & 1 == 0 { Conduit::None } else if flags & 2 != 0 { Conduit::Hvc } else { Conduit::Smc })
}

/// The affinity numbers of the cores an ACPI MADT lists as enabled (its GIC CPU interface entries), in its order.
/// Empty when the table lists none.
pub fn madt_cores(madt: &[u8]) -> Vec<u64> {
    let mut cores = Vec::new();
    if madt.get(..4) != Some(b"APIC") { return cores; }
    let mut at = 44;                                          // header, local interrupt controller address, flags
    while let Some(&[kind, len]) = madt.get(at..at + 2) {
        let Some(entry) = madt.get(at..at + len as usize).filter(|e| e.len() >= 2) else { break };
        if kind == 0x0b && entry.len() >= 76 && entry[12] & 1 != 0 {
            let mut m = [0u8; 8];
            m.copy_from_slice(&entry[68..76]);
            let affinity = u64::from_le_bytes(m) & AFFINITY;
            if !cores.contains(&affinity) { cores.push(affinity); }
        }
        at += len as usize;
    }
    cores
}

#[cfg(target_os = "uefi")]
pub use imp::*;

#[cfg(target_os = "uefi")]
mod imp {
    use super::*;
    use crate::klog::Fac;
    use crate::{klog_info, klog_warn};
    use core::sync::atomic::{AtomicU8, Ordering::Relaxed};
    use nova_sys::Guid;

    const ACPI_GUID: Guid = Guid { a: 0x8868e871, b: 0xe4f1, c: 0x11d3, d: [0xbc, 0x22, 0x00, 0x80, 0xc7, 0x3c, 0x88, 0x81] };

    /// 1 when the registers to use are the `_el2` ones. Read by assembly too.
    pub static EL2_PLAIN: AtomicU8 = AtomicU8::new(0);
    static CONDUIT: AtomicU8 = AtomicU8::new(0);          // 0 none, 1 hvc, 2 smc

    /// The current exception level (1 or 2 for us).
    pub fn el() -> u64 {
        let v: u64;
        // SAFETY: CurrentEL is always readable.
        unsafe { core::arch::asm!("mrs {0}, CurrentEL", out(reg) v, options(nomem, nostack)) }
        v >> 2 & 3
    }

    /// HCR_EL2, or 0 below EL2.
    pub fn hcr() -> u64 {
        if el() != 2 { return 0; }
        let v: u64;
        // SAFETY: readable at EL2.
        unsafe { core::arch::asm!("mrs {0}, hcr_el2", out(reg) v, options(nomem, nostack)) }
        v
    }

    pub fn el2_plain() -> bool { EL2_PLAIN.load(Relaxed) != 0 }

    macro_rules! read {
        ($($name:literal),+) => {{
            let v: u64;
            // SAFETY: a system register of the level we run at.
            unsafe { core::arch::asm!(concat!("mrs {0}, ", $($name),+), out(reg) v) }
            v
        }};
    }
    /// A register that exists as `x_el1` and `x_el2`: the one in use.
    macro_rules! banked {
        ($base:literal) => { if el2_plain() { read!($base, "_el2") } else { read!($base, "_el1") } };
    }

    pub fn vbar() -> u64 { banked!("vbar") }
    pub fn mair() -> u64 { banked!("mair") }
    pub fn tcr() -> u64 { banked!("tcr") }
    pub fn ttbr0() -> u64 { banked!("ttbr0") }
    pub fn sctlr() -> u64 { banked!("sctlr") }
    pub fn esr() -> u64 { banked!("esr") }
    /// (return address, saved processor state) of the exception being handled.
    pub fn exception_return() -> (u64, u64) { (banked!("elr"), banked!("spsr")) }
    /// The floating point / SIMD access register.
    pub fn fp_access() -> u64 { if el2_plain() { read!("cptr_el2") } else { read!("cpacr_el1") } }

    /// Change where the exception being handled returns to.
    ///
    /// # Safety
    /// Only inside an exception, with interrupts masked, and `pc` must be code that can take over.
    pub unsafe fn set_exception_return(pc: u64, spsr: u64) {
        if el2_plain() { core::arch::asm!("msr elr_el2, {0}", "msr spsr_el2, {1}", in(reg) pc, in(reg) spsr) }
        else { core::arch::asm!("msr elr_el1, {0}", "msr spsr_el1, {1}", in(reg) pc, in(reg) spsr) }
    }

    /// # Safety
    /// `table` must be a vector table that handles everything the one before did.
    pub unsafe fn set_vbar(table: u64) {
        if el2_plain() { core::arch::asm!("msr daifset, #2", "msr vbar_el2, {0}", "isb", "msr daifclr, #2", in(reg) table) }
        else { core::arch::asm!("msr daifset, #2", "msr vbar_el1, {0}", "isb", "msr daifclr, #2", in(reg) table) }
    }

    /// A PSCI call (SMC calling convention); -1 (not supported) when the machine has none.
    pub fn psci(function: u64, a: u64, b: u64, c: u64) -> i64 {
        macro_rules! call {
            ($insn:literal) => {{
                let r: u64;
                // SAFETY: an SMCCC call through the conduit the firmware named; x0..x17 may be changed by it.
                unsafe {
                    core::arch::asm!($insn, inlateout("x0") function => r, inlateout("x1") a => _, inlateout("x2") b => _,
                        inlateout("x3") c => _, lateout("x4") _, lateout("x5") _, lateout("x6") _, lateout("x7") _, lateout("x8") _,
                        lateout("x9") _, lateout("x10") _, lateout("x11") _, lateout("x12") _, lateout("x13") _, lateout("x14") _,
                        lateout("x15") _, lateout("x16") _, lateout("x17") _, options(nostack));
                }
                r as i64
            }};
        }
        match CONDUIT.load(Relaxed) { 1 => call!("hvc #0"), 2 => call!("smc #0"), _ => -1 }
    }

    /// The firmware's ACPI table with this signature.
    fn acpi_table(signature: &[u8; 4]) -> Option<&'static [u8]> {
        let st = nova_rt::system_table();
        // SAFETY: the configuration table has `number_of_table_entries` entries of a GUID and a pointer; the ACPI
        // structures it leads to are laid out as the ACPI specification says and stay mapped.
        unsafe {
            let entries = st.configuration_table as *const (Guid, *const u8);
            let rsdp = (0..st.number_of_table_entries).map(|i| &*entries.add(i)).find(|e| e.0 == ACPI_GUID)?.1;
            let word = |p: *const u8| (p as *const u32).read_unaligned() as usize;
            let long = |p: *const u8| (p as *const u64).read_unaligned() as *const u8;
            let xsdt = long(rsdp.add(24));
            if xsdt.is_null() { return Option::None; }
            for i in 0..word(xsdt.add(4)).saturating_sub(36) / 8 {
                let table = long(xsdt.add(36 + 8 * i));
                if core::slice::from_raw_parts(table, 4) == signature {
                    return Some(core::slice::from_raw_parts(table, word(table.add(4))));
                }
            }
        }
        Option::None
    }

    /// The cores the firmware lists (empty without a table).
    pub fn acpi_cores() -> Vec<u64> { acpi_table(b"APIC").map_or(Vec::new(), madt_cores) }

    /// The affinity number of the core this runs on.
    pub fn affinity() -> u64 { read!("mpidr_el1") & AFFINITY }

    /// Find out what we run on (boot step, before anything that resets, preempts or starts cores).
    pub fn install() {
        let level = el();
        let plain = level == 2 && hcr() & (1 << 34) == 0;
        EL2_PLAIN.store(plain as u8, Relaxed);
        let (conduit, source) = match acpi_table(b"FACP").and_then(fadt_conduit) {
            Some(c) => (c, "ACPI"),
            Option::None => (if level == 2 { Conduit::Smc } else { Conduit::Hvc }, "assumed from the level"),
        };
        CONDUIT.store(match conduit { Conduit::Hvc => 1, Conduit::Smc => 2, Conduit::None => 0 }, Relaxed);
        klog_info!(Fac::Kernel, "processor: EL{}{}, PSCI by {:?} ({})", level, if level == 2 && !plain { " with host extensions" } else { "" }, conduit, source);
        if conduit == Conduit::None { klog_warn!(Fac::Kernel, "no PSCI: one core, power control through the firmware only"); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    #[test]
    fn cores_from_the_madt() {
        let gicc = |affinity: u64, flags: u8, len: usize| {
            let mut e = vec![0u8; len];
            (e[0], e[1], e[12]) = (0x0b, len as u8, flags);
            e[68..76].copy_from_slice(&affinity.to_le_bytes());
            e
        };
        let mut t = vec![0u8; 44];
        t[..4].copy_from_slice(b"APIC");
        assert!(madt_cores(&t).is_empty());
        t.extend(gicc(0x100, 1, 80));
        t.extend([0x0c, 24]);                                   // another kind of entry (the distributor)
        t.extend([0u8; 22]);
        t.extend(gicc(0, 1, 76));                               // the shorter, older form
        t.extend(gicc(0x200, 0, 80));                           // disabled
        t.extend(gicc(0x1_8000_0300, 1, 80));                   // level 3 kept, the other high bits dropped
        t.extend(gicc(0x100, 1, 80));                           // listed twice
        assert_eq!(madt_cores(&t), [0x100, 0, 0x1_0000_0300]);
        t.extend([0x0b, 0]);                                    // a broken length ends the walk
        assert_eq!(madt_cores(&t).len(), 3);
        assert_eq!(madt_cores(&t[..100]), Vec::<u64>::new());    // cut inside the first entry
    }

    #[test]
    fn conduit_from_the_fadt() {
        let mut t = vec![0u8; 276];
        t[..4].copy_from_slice(b"FACP");
        assert_eq!(fadt_conduit(&t), Some(Conduit::None));
        t[129] = 1;
        assert_eq!(fadt_conduit(&t), Some(Conduit::Smc));
        t[129] = 3;
        assert_eq!(fadt_conduit(&t), Some(Conduit::Hvc));
        assert_eq!(fadt_conduit(&t[..100]), Option::None);
        assert_eq!(fadt_conduit(b"APIC"), Option::None);
    }
}
