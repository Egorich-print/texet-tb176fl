//! Volatile MMIO access — the only module in this crate that touches raw
//! pointers.
//!
//! # Invariants (this module's contract)
//!
//! 1. A [`MmioWindow`] is constructed from a caller-supplied physical base
//!    address; the caller is responsible for the address actually being the
//!    peripheral it claims. In this crate only [`crate::regs::EBC_BASE`] is
//!    an acceptable argument on real hardware — anything else is an
//!    unverified MMIO address (ADR 0009).
//! 2. Every access is a full 32-bit volatile read or write at
//!    `base + offset`, with `offset < EBC_SIZE`. No byte/halfword access is
//!    provided because the factory driver only ever performs word accesses
//!    (`str`/`ldr` with word immediates).
//! 3. No ordering guarantees beyond `volatile`: the EBC register window on
//!    this SoC is a normal device memory region for the driver's usage
//!    pattern (the factory driver issues no barriers around it); if a
//!    future revision needs barriers, they belong here, not at call sites.
//!
//! The simulator backend in [`crate::backend`] exists precisely so that no
//! test ever needs this module.

/// A 32-bit MMIO window over a device register block.
#[derive(Debug)]
pub struct MmioWindow {
    base: u32,
}

impl MmioWindow {
    /// # Safety
    ///
    /// `base` must be the physical base of a real, mapped 32-bit register
    /// block of at least [`crate::regs::EBC_SIZE`] bytes. On the TB-176FL
    /// the only verified argument is [`crate::regs::EBC_BASE`].
    #[allow(unsafe_code)]
    pub const unsafe fn new(base: u32) -> Self {
        MmioWindow { base }
    }

    /// Reads the 32-bit register at `base + offset` (volatile).
    ///
    /// # Panics
    ///
    /// Panics if `offset` is outside the verified block. The bounds are part
    /// of this module's safety contract, not a runtime nicety.
    #[allow(unsafe_code)]
    pub fn read32(&self, offset: u16) -> u32 {
        assert!(
            (offset as u32) < crate::regs::EBC_SIZE && offset.is_multiple_of(4),
            "MMIO read outside the verified EBC block"
        );
        // SAFETY: base is a mapped device window per the constructor
        // contract; offset is bounds-checked above; the access is volatile.
        unsafe { core::ptr::read_volatile((self.base + offset as u32) as *const u32) }
    }

    /// Writes the 32-bit register at `base + offset` (volatile).
    ///
    /// # Panics
    ///
    /// Panics if `offset` is outside the verified block.
    #[allow(unsafe_code)]
    pub fn write32(&self, offset: u16, value: u32) {
        assert!(
            (offset as u32) < crate::regs::EBC_SIZE && offset.is_multiple_of(4),
            "MMIO write outside the verified EBC block"
        );
        // SAFETY: base is a mapped device window per the constructor
        // contract; offset is bounds-checked above; the access is volatile.
        unsafe { core::ptr::write_volatile((self.base + offset as u32) as *mut u32, value) }
    }
}
