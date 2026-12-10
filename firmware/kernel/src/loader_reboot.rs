//! Entering the Rockchip **LOADER** (USB-boot) mode from our own kernel.
//!
//! The book can be put into the loader without a hand: the factory kernel
//! does it with two register writes and a reset
//! (`research/device/LOADER-ENTRY.md` §1.3), and this module reproduces that
//! sequence for **our** kernel — which runs **without an MMU**, so every
//! address here is **physical**.
//!
//! # What went wrong on 2026-11-10, and what this module does about it
//!
//! The first version of this module wrote the boot reason, wrote the boot
//! mode, did the CRU's soft-reset dance and jumped to the reset vector with
//! `mov pc, #0`. On the board that produced a banner and then **forty
//! seconds of silence** — no loader banner, no USB enumeration, no exception
//! message (`research/boot/LOADER-HANDOVER-FAILURE.md`).
//!
//! The diagnosis is in that note, and it is worth repeating here because it
//! is what the whole design follows from:
//!
//! * **physical `0x0000_0000` is not the mask ROM.** It is the **low alias**
//!   of the always-on CPU SRAM, whose physical base is `0x1013_0000`.
//! * the **factory kernel fills that SRAM with its own reset stub at every
//!   boot** (`rk29_sram_init`, factory file `0x005950`): a **0x2600-byte
//!   code block** and a **0x228-byte data block**. The reset routine inside
//!   the code block sits at **block offset `0x1760`**, which the factory
//!   calls at physical **`0x1013_1760`**.
//! * **our kernel never wrote that stub.** The CPU therefore fetched
//!   uninitialised memory. If it was zeros, the first instruction is
//!   `udf #0` — and with the MMU off the exception vector base is *also*
//!   `0x0000_0000`, so the undefined instruction re-entered itself, for
//!   ever, with no output of any kind. That is exactly the observed result.
//!
//! So this module now does what the factory does, in the factory's order:
//!
//! 1. **install the factory's stub** in the CPU SRAM — the code block at
//!    physical `0x0000_0000`, the data block at physical `0x0000_3000`,
//!    with the data cache cleaned first, in the factory's order;
//! 2. write the **boot reason** (physical `0x0000_31CC`) and the **boot
//!    mode** (`GRF + 0xDC` = physical `0x2000_80DC`, value `6`);
//! 3. **measure** — read the reason back through both aliases and print the
//!    words at address zero, so that the owner sees what is really there
//!    *before* anything can hang;
//! 4. do the factory's **clock gating** (28 register-write operations and 3
//!    polls, in the factory's order);
//! 5. **enter the factory's SRAM-resident reset routine** at physical
//!    `0x1013_1760`, which does the cleanup, the soft reset, the timer-0
//!    hand-over and the final `mov pc, #0` — in the always-on domain, with
//!    the MMU off, exactly as the factory does it.
//!
//! # There is no clock gate for the always-on SRAM
//!
//! The always-on CPU SRAM's clock is **not gated** — so there is **nothing to
//! write** to make the SRAM writable, and this module writes no gate.
//! `VERIFIED` (`E-267`):
//!
//! * the CRU's four gate registers (`CLKGATE0..3` at `CRU+0x5C`, `+0x60`,
//!   `+0x64`, `+0x68`) encode **118 gates** (ids `0x00`..`0x75`), and the
//!   factory's clock-init table names **every one** of them — **none** is a
//!   CPU-SRAM / always-on-SRAM clock;
//! * the factory copies into the SRAM **before it configures a single
//!   clock**: `machine_rk29_mapio` calls `rk29_sram_init` (factory file
//!   `0x6410`) *before* `rk29_clock_init2` (`0x6420`) and before `ddr_init`
//!   (`0x6430`). A clock-gated SRAM could not survive that order;
//! * `rk29_sram_init` itself touches **neither the CRU nor the PMU** — its
//!   whole literal pool is the iomap row, the hook table, the SRAM addresses
//!   and two printk formats;
//! * the three decrypted loader blobs never open, close or even read a clock
//!   gate.
//!
//! # The factory's "runtime table" is a cache/MMU hook table
//!
//! The factory calls an entry of the table at `0xC0920328` **before** it
//! copies the stub (`rk29_sram_init`, factory file `0x005978`–`0x005980`) —
//! exactly where the public `arch/arm/mach-rk29/sram.c` has
//! **`flush_cache_all()`**. The table lives in the factory's **BSS**, so its
//! entries cannot be read from the image — but its **purpose** is known: it
//! is a **cache/MMU-maintenance hook table**, whose 34 call sites are
//! `paging_init`, `early_trap_init`, `arm_syscall`, `__flush_dcache_page`,
//! `__flush_anon_page`, `dma_cache_maint`, `__dma_alloc`,
//! `flush_all_zero_pkmaps`, `unmap_area_sections`, `__arm_ioremap_pfn`, …
//! Entry `[0]` is therefore the factory's `flush_cache_all()`, **not** a
//! clock-enable step. `VERIFIED` (`E-267`).
//!
//! This module does the same maintenance itself: [`install_sram_stub`] cleans
//! the data cache **before** the copy, in the factory's order.
//!
//! # The bytes we copy
//!
//! The stub is the factory kernel's **own** bytes, with one change: **74
//! four-byte words translated** from the factory's **virtual** device
//! windows to their **physical** addresses, because the factory wrote this
//! stub for a kernel that runs **with** the MMU on and this kernel runs
//! **without** one (`E-293`). The translation is exact — the factory's iomap
//! is affine with equal window sizes — and the decoded **instruction stream
//! is byte-identical** to the factory's: only the literal pool and the
//! data block's device table change.
//!
//! The factory's own ranges come from
//! `research/device/rkflashtool/kernel-from-device.bin`:
//!
//! | part | factory file offset | length | sha256 of the **factory's** bytes |
//! |---|---|---|---|
//! | the code block | `0x515000` | `0x2600` | `c0561b6f45eed5855a20fa68d958189c933685cb3faf35605bd0f52215e8f4b0` |
//! | the data block | `0x517600` | `0x228` | `ebee32b079fb02c2fe6c20b78a0a6dd0730200309c5dcd3c273355e83fefccb0` |
//!
//! and what is committed here — the patched bytes — is
//!
//! | part | sha256 of the **committed** bytes |
//! |---|---|
//! | the code block | `295bef5e7c81e945f8d04416fd65db5679b80778000942e84283895f114ded9d` |
//! | the data block | `c2f625bbbe7a52938002b1283fcd8ec74809ea114432338102a2b76a6fb253b3` |
//!
//! They are committed as `firmware/kernel/data/factory_sram_stub.bin` and
//! embedded with `include_bytes!` — a core macro, no dependency and **no
//! generator step**, so a clean checkout builds. The full provenance (source
//! file, offsets, hashes, the patch and how to re-derive the binary) is in
//! `firmware/kernel/data/factory_sram_stub.provenance.md`, and the analysis
//! that justifies the patch is in `research/boot/SRAM-STUB-ANALYSIS.md`.
//!
//! **Licence.** The factory kernel is GPL and this firmware is GPLv3
//! (`docs/LICENSE-DECISION.md`, ADR-0013), so the copy is licence-compatible.
//! The attribution is in the provenance file, next to the bytes.
//!
//! # The two ways in
//!
//! There are **two** ways in, and both end in the same hand-over:
//!
//! * the **console**: the owner types
//!
//!   ```text
//!   reboot loader
//!   ```
//!
//!   and the kernel matches it ([`TriggerMatcher`]). The kernel has no
//!   shell, so the matching is a plain byte-stream match over the console's
//!   receive path — see [`poll_uart_trigger`];
//!
//! * the **power key**: the owner holds the key down on a running kernel and
//!   the board drops into the loader by itself — see
//!   [`PowerKeyTrigger`] and [`poll_power_key`].
//!
//! Before the reset the kernel prints [`LOADER_ENTRY_BANNER`] and the
//! diagnostics; on the Mac the board then re-enumerates as a Rockchip device
//! (VID `0x2207`) and `rkflashtool v` answers.
//!
//! # The power key
//!
//! The **power key** of this board is GPIO **199** — port 6, pin 7
//! (`GPIO6_A7`) — and the factory reads it **active low**, so a press is the
//! bit **CLEARED** (`VERIFIED`, `E-247`: the factory's own `gpio-keys` table
//! at file `0x4E5CA0`, its GPIO chip table at `0x4E46BC` and
//! `rk29_gpiolib_get` at `0xC0441470`).
//!
//! The trigger reads the level and **nothing else**: no GRF write, no
//! direction change, no pull. That is deliberate, because the **iomux** of
//! `GPIO6_A7` on this board is **UNKNOWN** — the factory's `mux_config` table
//! was never found in the binary, and our boot path never runs the factory's
//! board init — so the pin may not even be muxed as a GPIO when our kernel
//! runs. The trigger is therefore built to be **safe when it is wrong**:
//!
//! * it **arms** only after the **released** level (the bit SET) has been
//!   observed at least once — a pin that never reads high can never trigger
//!   ([`PowerKeyTrigger`]);
//! * it needs [`POWER_KEY_DEBOUNCE_SAMPLES`] **consecutive** pressed samples
//!   before it fires, so a single noisy sample does nothing.
//!
//! A wrong mux therefore produces **no reboot**, not a random one.
//!
//! # Safety of the MMIO
//!
//! This module never touches a pointer of its own. It describes the
//! sequence as register writes and performs it through the [`Bus`] seam,
//! whose hardware implementation ([`MmioBus`]) is built on
//! `texet_platform_rk29::mmio::MmioWindow` — the crate's only path to device
//! memory.

use core::fmt::{self, Write};

use texet_platform_rk29::bringup;
use texet_platform_rk29::mmio::MmioWindow;

use crate::uart::Uart;

// ---------------------------------------------------------------------------
// The factory's stub — the bytes we copy into the CPU SRAM
// ---------------------------------------------------------------------------

/// The factory's CPU-SRAM stub: the **code block** first, then the **data
/// block**.
///
/// Committed as a binary so that the build depends on nothing but `core`:
/// see `firmware/kernel/data/factory_sram_stub.provenance.md` for the
/// source file, the offsets, the hashes and the licence.
const FACTORY_SRAM_STUB: &[u8] = include_bytes!("../data/factory_sram_stub.bin");

/// The length of the factory's **code block** — `0x2600` bytes.
///
/// `VERIFIED` — the factory's own `memcpy(0xFEF00000, 0xC091D000, 0x2600)`
/// (factory file `0x0059B8`).
pub const SRAM_CODE_LEN: usize = 0x2600;

/// The length of the factory's **data block** — `0x228` bytes.
///
/// `VERIFIED` — the factory's own `memcpy(0xFEF03000, 0xC091F600, 0x228)`
/// (factory file `0x0059F4`).
pub const SRAM_DATA_LEN: usize = 0x228;

/// The factory's **code block** — `0x2600` bytes of 32-bit ARM code.
pub fn sram_code_block() -> &'static [u8] {
    &FACTORY_SRAM_STUB[..SRAM_CODE_LEN]
}

/// The factory's **data block** — `0x228` bytes, with the boot-reason word
/// at its offset `0x1CC`.
pub fn sram_data_block() -> &'static [u8] {
    &FACTORY_SRAM_STUB[SRAM_CODE_LEN..SRAM_CODE_LEN + SRAM_DATA_LEN]
}

/// The sha256 of the factory's **code block**, as copied.
///
/// `295bef5e7c81e945f8d04416fd65db5679b80778000942e84283895f114ded9d` —
/// the sha256 of the **patched** code block (the factory's file
/// `0x515000 .. 0x517600` with its 67 virtual literals translated). The host
/// test recomputes it over the bytes this module embeds.
pub const SRAM_CODE_SHA256: &str =
    "295bef5e7c81e945f8d04416fd65db5679b80778000942e84283895f114ded9d";

/// The sha256 of the **data block**, as copied.
///
/// `c2f625bbbe7a52938002b1283fcd8ec74809ea114432338102a2b76a6fb253b3` —
/// the sha256 of the factory's file `0x517600 .. 0x517828` with the seven
/// device-base words of its table translated.
pub const SRAM_DATA_SHA256: &str =
    "c2f625bbbe7a52938002b1283fcd8ec74809ea114432338102a2b76a6fb253b3";

// ---------------------------------------------------------------------------
// The addresses
// ---------------------------------------------------------------------------

/// The always-on CPU SRAM — its **low alias**, physical `0x0000_0000`.
///
/// `VERIFIED` — the factory's own `rk29_sram_init` memsets and copies there
/// through the iomap window whose row puts virtual `0xFEF0_0000` at **PFN 0**
/// (factory file `0x01EA94`).
pub const CPU_SRAM_LOW_BASE: u32 = 0x0000_0000;

/// The always-on CPU SRAM — its **high alias**, physical `0x1013_0000`.
///
/// `VERIFIED` — the factory calls its reset routine at `0x1013_1760`
/// (= this base + the routine's offset `0x1760`, factory file `0x03A2A0`),
/// and the tree's own `&reboot_reason - SRAM_CODE_OFFSET + 0x10130000`
/// constant (`0x11230000`) names the same base.
pub const CPU_SRAM_HIGH_BASE: u32 = 0x1013_0000;

/// The CPU SRAM's size — 16 KiB.
///
/// `VERIFIED` — the factory's own page map covers one 1 MiB window at PFN 0
/// and the tree's IO-map comment says "FEF00000 0 16K SRAM".
pub const CPU_SRAM_SIZE: u32 = 0x0000_4000;

/// Where the **data block** goes inside the SRAM — offset `0x3000`.
///
/// `VERIFIED` — the factory's `memcpy(0xFEF03000, 0xC091F600, 0x228)`.
pub const SRAM_DATA_OFFSET: u32 = 0x3000;

/// The **reset routine's** offset inside the code block — `0x1760`.
///
/// `VERIFIED` — the routine starts at factory file `0x516760`, and the code
/// block starts at factory file `0x515000`: `0x516760 − 0x515000 = 0x1760`.
pub const SRAM_RESET_ROUTINE_OFFSET: u32 = 0x1760;

/// Where the factory's reset routine is **entered** — physical `0x1013_1760`.
///
/// The factory's own call site: `ldr r3, [pc, #0x44]` (factory file
/// `0x03A29C`, literal pool `0x03A2E8` = `0x10131760`) followed by
/// `blx r3` (`0x03A2A0`). `VERIFIED`.
///
/// It is the routine's physical address through the CPU SRAM's **high**
/// alias: `0x1013_0000 + 0x1760`.
pub const SRAM_RESET_ROUTINE_ADDRESS: u32 = CPU_SRAM_HIGH_BASE + SRAM_RESET_ROUTINE_OFFSET;

/// The **boot reason**'s offset inside the CPU SRAM — `0x31CC`.
///
/// `VERIFIED` — the factory's `reboot_reason` sits at virtual `0xFEF031CC`,
/// i.e. `0x1CC` past the SRAM's data window start (`0xFEF03000`, the tree's
/// `SRAM_DATA_OFFSET`).
pub const BOOT_REASON_OFFSET: u32 = 0x31CC;

/// The boot reason's address through the SRAM's **low** alias —
/// physical `0x0000_31CC`.
///
/// `VERIFIED` — the factory's own store (`str r1, [r2]` @ `0x039FE0`, with
/// `r2 = 0xFEF031CC` from the literal pool at `0x03A2BC`).
pub const BOOT_REASON_LOW_ADDRESS: u32 = CPU_SRAM_LOW_BASE + BOOT_REASON_OFFSET;

/// The boot reason's address through the SRAM's **high** alias —
/// physical `0x1013_31CC`.
///
/// `VERIFIED` — the factory's SRAM-resident routine reads it back with
/// `ldr r1, [r2, r3]` (`0x516768`), `r2 = 0xFEF031CC` and `r3 = 0x11230000`,
/// whose sum is `0x101331CC`.
pub const BOOT_REASON_HIGH_ADDRESS: u32 = CPU_SRAM_HIGH_BASE + BOOT_REASON_OFFSET;

/// The **boot mode** register — `GRF + 0xDC` — physical `0x2000_80DC`.
///
/// The factory's store is `str r3, [r2, #-0xf23]` with `r2 = 0xFED08FFF`
/// (`0xC0442020`), which is `0xFED080DC` = the GRF's virtual base
/// `0xFED08000` plus `0xDC`; the factory's iomap row (`0x01EA94` area, row
/// at file `0x01E908`) puts virtual `0xFED08000` at physical `0x20008000`.
/// `VERIFIED`.
///
/// The tree's own `reset.c` says the same: `writel(boot_mode, RK29_GRF_BASE
/// + 0xdc); // GRF_OS_REG3`.
pub const BOOT_MODE_ADDRESS: u32 = 0x2000_80DC;

/// Offset of `GRF_OS_REG3` — the **boot-mode** register — inside the GRF.
///
/// Kept for the callers that speak in GRF offsets.
pub const BOOT_MODE_OFFSET: u16 = 0xDC;

/// The boot mode that means **"boot from USB"** — the loader.
///
/// The factory kernel's USB-boot branch loads it into `r3` (`mov r3, #6` @
/// `0xC0441FB4`) and stores it at `BOOT_MODE_ADDRESS`. `VERIFIED`.
pub const BOOT_MODE_USB: u32 = 6;

/// The **boot reason** written for the loader: `0x1888AAFF`.
///
/// The factory kernel's literal pool holds it at `0xC04422B0` and its
/// USB-boot branch loads it (`ldr r1, [pc, #0x2f0]` @ `0xC0441FB8`) and
/// stores it (`str r1, [r2]` @ `0xC0441FE0`). `VERIFIED`.
///
/// The loader compares the word it finds in timer 0 with exactly this value
/// (`cmp r0, r1` @ loader file `0x18D28`, literal `0x18E54`) and prints
/// "Loader flag is ture" when they are equal.
pub const BOOT_REASON_MAGIC: u32 = 0x1888_AAFF;

/// The **clock and reset unit** — physical `0x2000_0000`.
///
/// `VERIFIED` for this board: the factory kernel addresses the CRU through
/// exactly this base (`mov r3, #0x20000000` @ `0xC091E7C4`), and the
/// loader carries the same literal (`E-241`).
pub const CRU_BASE: u32 = 0x2000_0000;

/// The CRU's **clock-gate block** — physical `0x2000_4000`.
///
/// The factory's iomap row: virtual `0xFED04000` → physical `0x20004000`.
/// The factory writes `+0x10` in it and polls `+0x1C`
/// (factory file `0x03A148`–`0x03A160`). `VERIFIED`.
pub const CRU_CLOCK_GATE_BASE: u32 = 0x2000_4000;

/// The **global register file** — physical `0x2000_8000`.
///
/// `VERIFIED` for this board: the loader's own literal (`E-223`, `E-241`).
/// `GRF_OS_REG3` — the boot-mode register — lives here.
pub const GRF_BASE: u32 = 0x2000_8000;

/// The factory's delay-loop calibration: **13** iterations per microsecond.
///
/// `LOOPS_PER_USEC 13` — the public RK29 tree's `mach/cru.h:306`, and the
/// factory's own delays use it. `VERIFIED` for the factory's loop,
/// `INFERRED` for that it holds on this SoC — the CPU clock was never
/// measured.
const LOOPS_PER_USEC: u32 = 13;

/// The factory's **short** delay — `13` iterations.
///
/// The factory's `mov r3, #0xd` before a register write
/// (factory file `0x03A040` and its siblings). `VERIFIED`.
pub const DELAY_SHORT: u32 = 13;

/// The factory's **long** delay — `0x1D4C0` = 120 000 iterations.
///
/// The factory's `movw r3, #0x1d4c0` after each of the three clock-gate
/// polls (factory files `0x03A164`, `0x03A194`, `0x03A1C4`).
/// `VERIFIED`.
pub const DELAY_LONG: u32 = 0x0001_D4C0;

/// How many times a clock-gate poll may run before the module gives up.
///
/// The factory polls for ever (`tst r2, #0x10` ; `bne`, factory file
/// `0x03A158`). A poll that never ends is a **hang with no output** — the
/// exact failure this module exists to remove — so the poll is bounded and
/// a timeout is reported on the console. `VERIFIED` for the factory's
/// behaviour, this bound is this module's own safety rail.
pub const POLL_LIMIT: u32 = 100_000;

/// The line the kernel prints on the console before it resets.
///
/// It is the last thing the owner sees of our kernel, and it says what the
/// next thing on the Mac should be.
pub const LOADER_ENTRY_BANNER: &str = "loader-reboot: entering the Rockchip loader (USB boot) ...";

// ---------------------------------------------------------------------------
// The register bus
// ---------------------------------------------------------------------------

/// The register bus the loader entry writes through.
///
/// The seam exists so that the **sequence and the values** can be checked on
/// the host; the hardware implementation is [`MmioBus`].
///
/// The addresses are **physical**: this kernel runs without an MMU, so a
/// virtual address would be a write into nothing.
pub trait Bus {
    /// Writes the 32-bit word at the **physical** address `address`.
    fn write32(&mut self, address: u32, value: u32);

    /// Reads the 32-bit word at the **physical** address `address`.
    fn read32(&mut self, address: u32) -> u32;

    /// Writes `bytes` at the **physical** address `address`.
    ///
    /// `address` is 4-byte aligned and `bytes.len()` is a multiple of 4 —
    /// the factory's two blocks are.
    fn write_bytes(&mut self, address: u32, bytes: &[u8]);
}

/// One mapped window: a physical base and its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Window {
    base: u32,
    size: u32,
}

/// The windows the loader entry touches, in the order the [`MmioWindow`]s of
/// [`MmioBus`] are built.
///
/// Every base is the **physical** address the factory kernel uses — read
/// out of its own iomap table (factory file `0x01E908`, 24 rows of
/// `{vaddr, phys_pfn, size, section}`; the physical base is
/// `phys_pfn << 12`).
const WINDOWS: [Window; 12] = [
    // The CPU SRAM's low alias — the factory's stub goes here.
    Window {
        base: CPU_SRAM_LOW_BASE,
        size: CPU_SRAM_SIZE,
    },
    // The AXI-1 register the factory clears (`0x1000_0000`). The factory
    // reaches it by the 32-bit wrap `0x1500_0000 + 0xFB00_0000`; the
    // addresses here are the wrapped result, as the CPU computes them.
    //
    // ⚠ It is **not** `0x1010_0000`: that is this SoC's **BootROM**
    // window, read-only, and a write there is a precise data abort — the
    // defect that made `reboot loader` crash (`E-406`, §140).
    Window {
        base: 0x1000_0000,
        size: 0x0000_1000,
    },
    // The **eMMC** controller the factory shuts down (`0x1021C00C`, reached
    // with `+ 0x0021_C000` after the wrap). ⚠ It is **not**
    // `0x1012_1C00`: that is the GPU window.
    Window {
        base: 0x1021_C000,
        size: 0x0000_1000,
    },
    // The CPU SRAM's high alias — where the reset routine is entered.
    Window {
        base: CPU_SRAM_HIGH_BASE,
        size: CPU_SRAM_SIZE,
    },
    // The always-on region the factory clears (`0x15000000`).
    Window {
        base: 0x1500_0000,
        size: 0x0000_1000,
    },
    // The CRU.
    Window {
        base: CRU_BASE,
        size: 0x0000_1000,
    },
    // The CRU's clock-gate block.
    Window {
        base: CRU_CLOCK_GATE_BASE,
        size: 0x0000_1000,
    },
    // The GRF.
    Window {
        base: GRF_BASE,
        size: 0x0000_4000,
    },
    // Timer 0 — where the reason crosses the reset.
    Window {
        base: 0x2003_8000,
        size: 0x0000_2000,
    },
    // GPIO port 6 — the power key.
    Window {
        base: bringup::Block::Gpio6.base(),
        size: bringup::Block::Gpio6.size(),
    },
    // The block the factory zeroes 0x40 bytes of.
    Window {
        base: 0x2005_0000,
        size: 0x0000_1000,
    },
    // The block the factory clears one bit of.
    Window {
        base: 0x2008_4000,
        size: 0x0000_1000,
    },
];

/// The real-hardware bus: one [`MmioWindow`] per mapped window.
#[derive(Debug)]
pub struct MmioBus {
    windows: [MmioWindow; 12],
}

impl MmioBus {
    /// # Safety
    ///
    /// The caller must be running on the TB-176FL, with the windows of
    /// [`WINDOWS`] mapped — the address space this firmware runs in (no
    /// MMU) — and must not touch these blocks from anywhere else.
    ///
    /// The bases are the factory kernel's own: the CRU at `0x2000_0000`
    /// (`0xC091E7C4`), the GRF at `0x2000_8000` (the loader's literal),
    /// the CPU SRAM at `0x0000_0000` and `0x1013_0000` (the factory's
    /// `rk29_sram_init` and its call at `0x10131760`). The window at
    /// `0x2003_E000` is GPIO port 6 — the platform crate's own block — and
    /// it is only ever **read** (the power key's level).
    #[allow(unsafe_code)]
    pub const unsafe fn new() -> Self {
        MmioBus {
            windows: [
                // SAFETY: the caller upholds the mapping precondition above;
                // the bases are the factory's own physical addresses.
                unsafe { MmioWindow::with_size(CPU_SRAM_LOW_BASE, CPU_SRAM_SIZE) },
                unsafe { MmioWindow::with_size(0x1000_0000, 0x0000_1000) },
                unsafe { MmioWindow::with_size(0x1021_C000, 0x0000_1000) },
                unsafe { MmioWindow::with_size(CPU_SRAM_HIGH_BASE, CPU_SRAM_SIZE) },
                unsafe { MmioWindow::with_size(0x1500_0000, 0x0000_1000) },
                unsafe { MmioWindow::with_size(CRU_BASE, 0x0000_1000) },
                unsafe { MmioWindow::with_size(CRU_CLOCK_GATE_BASE, 0x0000_1000) },
                unsafe { MmioWindow::with_size(GRF_BASE, 0x0000_4000) },
                unsafe { MmioWindow::with_size(0x2003_8000, 0x0000_2000) },
                unsafe {
                    MmioWindow::with_size(
                        bringup::Block::Gpio6.base(),
                        bringup::Block::Gpio6.size(),
                    )
                },
                unsafe { MmioWindow::with_size(0x2005_0000, 0x0000_1000) },
                unsafe { MmioWindow::with_size(0x2008_4000, 0x0000_1000) },
            ],
        }
    }
}

/// Finds the window that holds `address` and the offset inside it.
fn locate(address: u32) -> (usize, u16) {
    for (index, window) in WINDOWS.iter().enumerate() {
        if address >= window.base && address < window.base + window.size {
            return (index, (address - window.base) as u16);
        }
    }
    panic!("MMIO access outside every mapped window");
}

impl Bus for MmioBus {
    fn write32(&mut self, address: u32, value: u32) {
        let (index, offset) = locate(address);
        self.windows[index].write32(offset, value);
    }

    fn read32(&mut self, address: u32) -> u32 {
        let (index, offset) = locate(address);
        self.windows[index].read32(offset)
    }

    fn write_bytes(&mut self, address: u32, bytes: &[u8]) {
        assert!(
            bytes.len().is_multiple_of(4) && address.is_multiple_of(4),
            "a byte run must be word-aligned"
        );
        let (chunks, _) = bytes.as_chunks::<4>();
        for (index, chunk) in chunks.iter().enumerate() {
            let word = u32::from_le_bytes(*chunk);
            self.write32(address + 4 * index as u32, word);
        }
    }
}

// ---------------------------------------------------------------------------
// The trigger
// ---------------------------------------------------------------------------

/// The console line that asks the kernel to enter the loader.
///
/// Typed on the UART console (the CH341A is already on the `TX`/`RX` pads)
/// while the book is running our kernel:
///
/// ```text
/// reboot loader
/// ```
///
/// The match is **case-insensitive** and has to be a **whole word**: the
/// byte after it may not be a letter, a digit or an underscore.
/// `VERIFIED` that the console is the way in; the token itself is this
/// module's choice.
pub const UART_TRIGGER: &[u8] = b"reboot loader";

/// The longest command the console's matcher accepts.
///
/// The window is this long, so a command longer than it can never be
/// matched — the matcher would slide the word out of the window before the
/// confirming byte arrives.
pub const MAX_COMMAND_LEN: usize = 24;

/// Matches one command in a byte stream.
///
/// The matcher keeps the last [`MAX_COMMAND_LEN`] bytes and compares the tail
/// of them with its command, so it costs no allocation and can be fed one
/// byte at a time.
///
/// The command must be a **whole word**: the byte that follows it may not be
/// a word character (a letter, a digit or an underscore). `reboot loader`
/// matches; `reboot loaderx` does not. The byte that confirms the match is
/// the one *after* the word — the console's newline, usually — so a caller
/// that feeds a whole line at once gets its answer when the line ends.
///
/// The matcher is **not** bound to the loader's command: [`for_command`]
/// makes one for any word, which is how the console carries more than one
/// command (`vcom hold`, `vcom release`).
#[derive(Debug)]
pub struct TriggerMatcher {
    /// The word this matcher looks for.
    command: &'static [u8],
    window: [u8; MAX_COMMAND_LEN],
    filled: usize,
    /// Whether the window currently holds the trigger and is waiting for the
    /// byte that confirms it.
    candidate: bool,
}

/// Whether a byte may sit inside a word.
fn is_word_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

impl TriggerMatcher {
    /// A matcher for the **loader's** command that has seen nothing yet.
    pub const fn new() -> Self {
        Self::for_command(UART_TRIGGER)
    }

    /// A matcher for any command, which has seen nothing yet.
    ///
    /// The command is stored as it is given, so it has to be **lower case**
    /// — the matcher lower-cases every byte it reads, and a command with an
    /// upper-case letter would never match.
    pub const fn for_command(command: &'static [u8]) -> Self {
        TriggerMatcher {
            command,
            window: [0; MAX_COMMAND_LEN],
            filled: 0,
            candidate: false,
        }
    }

    /// The command this matcher watches.
    pub const fn command(&self) -> &'static [u8] {
        self.command
    }

    /// Feeds one byte; `true` when the trigger has just been confirmed.
    ///
    /// A match is confirmed by the byte that *follows* the word, so the
    /// answer for a word at the very end of the stream comes from
    /// [`TriggerMatcher::finish`].
    pub fn push(&mut self, byte: u8) -> bool {
        // The byte that arrives now ends the previous candidate.
        let confirmed = self.candidate && !is_word_byte(byte);

        self.window.rotate_left(1);
        self.window[MAX_COMMAND_LEN - 1] = byte.to_ascii_lowercase();
        if self.filled < MAX_COMMAND_LEN {
            self.filled += 1;
        }
        self.candidate = self.holds_command();

        confirmed
    }

    /// Whether the window's tail is the command.
    fn holds_command(&self) -> bool {
        let len = self.command.len();
        if len == 0 || len > MAX_COMMAND_LEN || self.filled < len {
            return false;
        }
        self.window[MAX_COMMAND_LEN - len..] == self.command[..]
    }

    /// Feeds a slice; `true` when the trigger has been matched in it.
    ///
    /// The end of the slice counts as the end of the word, so a whole line
    /// fed in one go is matched by this call.
    pub fn feed(&mut self, bytes: &[u8]) -> bool {
        let mut hit = false;
        for &byte in bytes {
            if self.push(byte) {
                hit = true;
                break;
            }
        }
        if !hit && self.candidate {
            hit = true;
        }
        hit
    }

    /// Ends the line; `true` when the trigger is the word just seen.
    ///
    /// This is what a caller that reads one byte at a time uses when it
    /// knows that no more bytes are coming.
    pub fn finish(&mut self) -> bool {
        let hit = self.candidate;
        self.candidate = false;
        hit
    }

    /// Forgets everything seen so far.
    pub fn clear(&mut self) {
        self.window = [0; MAX_COMMAND_LEN];
        self.filled = 0;
        self.candidate = false;
    }
}

impl Default for TriggerMatcher {
    fn default() -> Self {
        Self::new()
    }
}

/// How many bytes one [`poll_uart_trigger`] call consumes at most.
///
/// The console may be silent, and it may be *very* talkative; either way the
/// call must return so that the boot path is never held up.
pub const UART_POLL_LIMIT: usize = 64;

/// Reads whatever the console has and reports whether the trigger arrived.
///
/// Non-blocking: it reads only the bytes that are already there (at most
/// [`UART_POLL_LIMIT`] of them) and returns.
///
/// ⚠ The board console's **receive-ready bit is UNKNOWN** — the loader has
/// no receive path at all, so nothing proves which bit of the status
/// register says "a byte is waiting" (`E-223`). The kernel's UART driver
/// guesses bit 0. The first live test of this trigger must therefore also
/// answer that question: if nothing is ever matched, read the status
/// register by hand before assuming the trigger is broken.
pub fn poll_uart_trigger(uart: &mut impl Uart, matcher: &mut TriggerMatcher) -> bool {
    for _ in 0..UART_POLL_LIMIT {
        let Some(byte) = uart.read_byte() else {
            return false;
        };
        if matcher.push(byte) {
            return true;
        }
    }
    false
}

/// What the console's bytes asked for.
///
/// The console carries **one line at a time**, and each line is one command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleCommand {
    /// `reboot loader` — hand the board over to the Rockchip loader.
    Loader,
    /// `vcom hold` — bring the VCOM rail up and **keep** it up.
    VcomHold,
    /// `vcom release` — take the rail back down.
    VcomRelease,
}

/// Reads the console once and reports **which** command arrived.
///
/// The bytes are read **once** and fed to every matcher, so a line can
/// never be split between two of them: each matcher sees the whole stream,
/// and the first one to confirm a word wins.
///
/// The matchers are the caller's — the loader's, the VCOM's hold and the
/// VCOM's release — so the console's state lives in one place and the
/// command's *handler* can go on using the same matchers (the hold needs to
/// watch for the release **while** it holds).
pub fn poll_console_command(
    uart: &mut impl Uart,
    loader: &mut TriggerMatcher,
    vcom_hold: &mut TriggerMatcher,
    vcom_release: &mut TriggerMatcher,
) -> Option<ConsoleCommand> {
    for _ in 0..UART_POLL_LIMIT {
        let byte = uart.read_byte()?;
        if loader.push(byte) {
            return Some(ConsoleCommand::Loader);
        }
        if vcom_hold.push(byte) {
            return Some(ConsoleCommand::VcomHold);
        }
        if vcom_release.push(byte) {
            return Some(ConsoleCommand::VcomRelease);
        }
    }
    None
}

/// Whether the command line asks for the loader.
///
/// The token is `reboot=loader`, and it has to be the **first token** of the
/// command line.
///
/// # ⚠ The command line does not reach us from our own image
///
/// The loader builds the `ATAG_CMDLINE` tag from the **`parameter`
/// partition's** `CMDLINE:` key — not from the command line field of the
/// image we write (`E-231`, and the live boot of 2026-11-09: the kernel
/// received the parameter block's line, with the loader's three edits: the
/// `mtdparts` string re-rendered without its `@offset` parts, the `initrd=`
/// size rewritten, and `bootver=`/`firmware_ver=` appended).
///
/// A `reboot=loader` token in **our** image therefore never reaches this
/// function. It would only take effect if the `parameter` partition's
/// `CMDLINE:` carried it — a different partition, and a change to the
/// device's own parameters.
///
/// This function is kept because the token is unambiguous and costs nothing;
/// the **console trigger** ([`TriggerMatcher`]) is the way in.
pub fn should_enter_loader_mode(cmdline: &str) -> bool {
    cmdline
        .split_ascii_whitespace()
        .next()
        .is_some_and(|token| token == CMDLINE_TOKEN)
}

/// The command-line token that asks for the loader.
///
/// `reboot=loader` — it cannot be confused with the tokens the board
/// already uses (`console=`, `init=`, `initrd=`, `mtdparts=`).
pub const CMDLINE_TOKEN: &str = "reboot=loader";

// ---------------------------------------------------------------------------
// The power key — the second way in
// ---------------------------------------------------------------------------

/// The **power key**'s GPIO number — **199**.
///
/// `VERIFIED` (`E-247`): the factory kernel's own `gpio-keys` table (file
/// `0x4E5CA0`, vaddr `0xC08EDCA0`) holds two 32-byte
/// `struct rk29_keys_button` records; the first is the **power** key:
/// `code = 116` (`KEY_POWER`), `code_long_press = 0`, **`gpio = 199`**,
/// `adc_value = 0`, `adc_state = 0`, **`active_low = 1`, `desc = "Power"`,
/// `wakeup = 1`. The second record is the **back** key (`gpio = 70`).
pub const POWER_KEY_GPIO_NUMBER: u16 = 199;

/// The **port** the power key is on — **6**.
///
/// The factory numbers a pin `port * 32 + pin` (`VERIFIED`), so
/// `199 = 6 * 32 + 7`.
pub const POWER_KEY_GPIO_PORT: u8 = 6;

/// The **pin inside the port** — **7** (`GPIO6_A7`).
pub const POWER_KEY_GPIO_PIN: u8 = 7;

/// The power key as the platform crate describes a pin.
///
/// The **block** comes from the platform crate, so the address of GPIO 6 is
/// stated once in the tree and not twice.
const POWER_KEY_PIN: bringup::GpioPin = bringup::GpioPin {
    number: POWER_KEY_GPIO_NUMBER as u8,
    block: bringup::Block::Gpio6,
    pin: POWER_KEY_GPIO_PIN,
};

/// The number really is `port * 32 + pin` — the factory's own numbering.
const _: () = assert!(
    POWER_KEY_GPIO_NUMBER as u32 == POWER_KEY_GPIO_PORT as u32 * 32 + POWER_KEY_GPIO_PIN as u32
);

/// The mask of the power key's bit inside the port's level register — `0x80`.
///
/// `VERIFIED`: the factory masks the pin number with `0x1F` and shifts the
/// level word by it — `and r1, r1, #0x1f` @ `0xC0441488` and
/// `ands r2, r3, r2, lsl r1` @ `0xC0441490` (`rk29_gpiolib_get`, factory
/// vaddr `0xC0441470`) — so the bit of pin 7 is `1 << 7`.
pub const POWER_KEY_MASK: u32 = 1 << POWER_KEY_PIN.pin;

/// Offset of a GPIO port's **external port** register (`EXT_PORT`) — the
/// register that holds the **level** of the port's pins.
///
/// `VERIFIED`: the factory's `rk29_gpiolib_get` (`0xC0441470`) reads the
/// level with `ldr r3, [r3, #0x50]` @ `0xC0441484` — the word at the port's
/// base plus `0x50`.
pub const GPIO_EXT_PORT_OFFSET: u16 = 0x50;

/// The **physical** address of the power key's level register —
/// **`0x2003_E050`**.
///
/// GPIO 6's base is `0x2003_E000` (the platform crate's
/// [`bringup::Block::Gpio6`]; `VERIFIED` — the factory's `gpio6` chip
/// record at file `0x4E48CC` gives the virtual `0xFED3E000`, and the
/// physical twin is the factory iomap row `0x1EA28`), and `EXT_PORT` is
/// `0x50` into it.
pub const POWER_KEY_LEVEL_ADDRESS: u32 = bringup::Block::Gpio6.base() + GPIO_EXT_PORT_OFFSET as u32;

/// How many **consecutive** samples of the pressed level the trigger needs
/// before it fires: **50**.
///
/// With the nominal sample interval of [`POWER_KEY_SAMPLE_INTERVAL_US`] that
/// is ≈0.5 s of holding the key down — long enough that a single noisy
/// sample (or a key that bounces) does nothing, short enough that the owner
/// does not have to hold the key for a minute.
///
/// What is fixed is the **number of samples**, not a duration: the length of
/// the sample interval on this SoC is **UNKNOWN** (the CPU clock was never
/// measured, and the factory's `LOOPS_PER_USEC = 13` calibration comes from
/// the public RK29 SDK, not from a measurement on this board), so the window
/// in wall-clock terms is `INFERRED` — see [`POWER_KEY_SAMPLE_INTERVAL_US`].
pub const POWER_KEY_DEBOUNCE_SAMPLES: u32 = 50;

/// The nominal interval between two samples of the power key: **10 ms**.
///
/// The wait is a **spin loop** calibrated from the factory's own
/// `LOOPS_PER_USEC = 13` (`mach/cru.h`, and the factory's delays: `mov r3,
/// #0xd` = 13, `movw r3, #0x514` = 1300 = 100 µs). `VERIFIED` for the
/// factory's loop; `INFERRED` for this one, because this kernel's delay
/// uses `core::hint::spin_loop()` and the SoC's clock was never measured —
/// so the real interval is somewhere around the nominal value, not exactly
/// it.
///
/// The interval exists so that the debounce window is a window in **time**
/// and not in "loop iterations": the watch loop is otherwise a tight spin,
/// and a count of samples taken in a tight spin is not a debounce at all.
pub const POWER_KEY_SAMPLE_INTERVAL_US: u32 = 10_000;

/// The trigger of the **power key** — a pure state machine.
///
/// It consumes **sampled levels** and nothing else: no register, no clock,
/// no allocation. That is what makes it checkable on the host
/// (`firmware/kernel/tests/loader_reboot.rs`).
///
/// # The fail-safe rule
///
/// The trigger **arms** only after the **released** level (the bit SET) has
/// been observed at least once. A pin that never reads high — a pin that is
/// not muxed as a GPIO, a pin that is stuck low, a pin that is not wired —
/// therefore **cannot** trigger: the worst a wrong pin can do is *nothing*.
///
/// # The debounce
///
/// A press has to be seen [`POWER_KEY_DEBOUNCE_SAMPLES`] times **in a row**
/// before the trigger fires. One noisy sample does nothing, and a key that
/// bounces (pressed, released, pressed …) never reaches the window either,
/// because every release restarts the count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PowerKeyTrigger {
    /// Whether the **released** level has been seen at least once.
    armed: bool,
    /// How many **consecutive** pressed samples have been seen.
    pressed: u32,
    /// Whether the trigger has fired and is now waiting for a release.
    fired: bool,
}

impl PowerKeyTrigger {
    /// A trigger that has seen nothing yet — **not armed**.
    pub const fn new() -> Self {
        PowerKeyTrigger {
            armed: false,
            pressed: 0,
            fired: false,
        }
    }

    /// Feeds one sample; `true` when the trigger fires.
    ///
    /// `pressed` is the **pressed** level of the key (the bit CLEAR — see
    /// [`read_power_key_pressed`]).
    ///
    /// * a **released** sample arms the trigger and restarts the count;
    /// * a **pressed** sample counts, but only fires when the trigger is
    ///   armed and the count reaches [`POWER_KEY_DEBOUNCE_SAMPLES`];
    /// * a press that fires latches until the key is released again, so one
    ///   press fires **once**.
    pub fn sample(&mut self, pressed: bool) -> bool {
        if !pressed {
            // The released level: the pin is alive, and the count restarts.
            self.armed = true;
            self.pressed = 0;
            self.fired = false;
            return false;
        }
        if self.fired || !self.armed {
            // Either the trigger has already fired and waits for a release,
            // or the pin has never been seen released — and a pin that
            // never reads high must never fire.
            return false;
        }
        self.pressed = self.pressed.saturating_add(1);
        if self.pressed >= POWER_KEY_DEBOUNCE_SAMPLES {
            self.pressed = 0;
            self.fired = true;
            true
        } else {
            false
        }
    }

    /// Whether the trigger has seen the **released** level at least once.
    ///
    /// `false` means the pin has never read high: the trigger can never
    /// fire, and the most likely reason is that the pin is not muxed as a
    /// GPIO on this board.
    pub const fn is_armed(&self) -> bool {
        self.armed
    }

    /// How many **consecutive** pressed samples have been seen so far.
    pub const fn pressed_samples(&self) -> u32 {
        self.pressed
    }
}

/// Reads the power key's level out of GPIO 6's `EXT_PORT`.
///
/// `true` = **pressed**.
///
/// The key is **active low** — the factory's key table says `active_low = 1`
/// — so a press is the bit **CLEARED** and a release is the bit SET.
///
/// The read is **read-only**: nothing is written to the GPIO block, no
/// direction is changed and no pull is touched. The **iomux** of `GPIO6_A7`
/// on this board is `UNKNOWN`, so a pin that is not muxed as a GPIO reads
/// whatever its pad happens to read — which is why the trigger only arms
/// after it has seen the released level once.
pub fn read_power_key_pressed(bus: &mut impl Bus) -> bool {
    let level = bus.read32(POWER_KEY_LEVEL_ADDRESS);
    level & POWER_KEY_MASK == 0
}

/// Samples the power key and reports whether the hand-over should start.
///
/// The sample comes from [`read_power_key_pressed`] and is fed to the
/// [`PowerKeyTrigger`] state machine; `true` means the trigger fired.
///
/// The call **paces itself**: it waits [`POWER_KEY_SAMPLE_INTERVAL_US`]
/// microseconds before it returns, so that the debounce window is a window
/// in time. The wait happens **after** the sample, so the first sample is
/// taken at once.
pub fn poll_power_key(bus: &mut impl Bus, trigger: &mut PowerKeyTrigger) -> bool {
    let pressed = read_power_key_pressed(bus);
    let fired = trigger.sample(pressed);
    delay_microseconds(POWER_KEY_SAMPLE_INTERVAL_US);
    fired
}

/// Waits for roughly `microseconds` microseconds.
///
/// The wait is the factory's own delay loop — a plain decrement loop — with
/// the factory's own calibration of 13 iterations per microsecond. `INFERRED`
/// in its duration: the calibration comes from the public RK29 SDK and this
/// SoC's clock was never measured.
fn delay_microseconds(microseconds: u32) {
    delay(microseconds.saturating_mul(LOOPS_PER_USEC));
}

// ---------------------------------------------------------------------------
// The factory's hand-over, step by step
// ---------------------------------------------------------------------------

/// One step of the factory's hand-over.
///
/// The steps are the factory's own writes, read out of its instructions:
/// `rk29_arch_reset`, factory file `0x039F80`–`0x03A2A0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Write `value` to `address`.
    Write {
        /// The physical address.
        address: u32,
        /// The value written.
        value: u32,
    },
    /// `address &= !mask` — the factory's read-modify-write.
    Clear {
        /// The physical address.
        address: u32,
        /// The bits cleared.
        mask: u32,
    },
    /// `address = (address & !clear) | set` — the factory's other
    /// read-modify-write.
    Modify {
        /// The physical address.
        address: u32,
        /// The bits cleared.
        clear: u32,
        /// The bits set.
        set: u32,
    },
    /// Poll `address` until `mask` reads as zero.
    Poll {
        /// The physical address.
        address: u32,
        /// The bits waited for.
        mask: u32,
    },
    /// Zero `len` bytes at `address` — the factory's `memset`.
    Zero {
        /// The physical address.
        address: u32,
        /// How many bytes are zeroed.
        len: u32,
    },
}

impl Step {
    /// The **physical address** this step reads or writes.
    ///
    /// One place to answer "which block does this step touch", so the
    /// console's own print can stop before the first power-down request
    /// and the host tests can guard the BootROM window without repeating
    /// the match.
    pub fn address(&self) -> u32 {
        match *self {
            Step::Write { address, .. }
            | Step::Clear { address, .. }
            | Step::Modify { address, .. }
            | Step::Poll { address, .. }
            | Step::Zero { address, .. } => address,
        }
    }
}

/// One entry of the factory's hand-over: **what** it does, **where**, and
/// **where the value came from**.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepRecord {
    /// What the step does, in words.
    pub label: &'static str,
    /// The factory file offset the value was read from.
    pub evidence: &'static str,
    /// The step itself.
    pub step: Step,
}

/// The factory's hand-over writes, **in the factory's order**.
///
/// Every entry carries the factory file offset its value was read from, so
/// that a reader can check any of them against the factory kernel's own
/// bytes. The order is `rk29_arch_reset`'s own
/// (factory file `0x039F80`–`0x03A284`), and the addresses are **physical**:
/// the factory's virtual addresses were translated through its own iomap
/// table (factory file `0x01E908`).
///
/// The factory's two **hook-table** calls (factory file `0x03A290` and
/// `0x03A298`) are **not** in this table: the table itself lives in the
/// factory's **BSS** (`0xC0920328`), which is not in the image, so its
/// entries cannot be read and cannot be called. It is the factory's
/// **cache/MMU-maintenance** hook table — **not** a clock table — so those
/// two calls are cache maintenance, which this module does itself
/// (`flush_data_cache()`). See the note in [`clock_gating`].
pub fn phase1_steps() -> &'static [StepRecord] {
    &[
        StepRecord {
            label: "CRU+0x10: clear the bits 0 and 1",
            evidence: "factory file 0x03A034 (bic r2, r2, #3)",
            step: Step::Clear {
                address: CRU_BASE + 0x10,
                mask: 0x3,
            },
        },
        StepRecord {
            label: "GRF+0x58: clear the pin-mux bits 6 and 7",
            evidence: "factory file 0x03A064 (bic ip, ip, #0xc0)",
            step: Step::Clear {
                address: GRF_BASE + 0x58,
                mask: 0xC0,
            },
        },
        StepRecord {
            label: "0x20084004: clear the bit 3",
            evidence: "factory file 0x03A070 (bic r2, r2, #8)",
            step: Step::Clear {
                address: 0x2008_4004,
                mask: 0x8,
            },
        },
        StepRecord {
            label: "0x20050000: zero 0x40 bytes",
            evidence: "factory file 0x03A078 (memset(0xFED50000, 0, 0x40))",
            step: Step::Zero {
                address: 0x2005_0000,
                len: 0x40,
            },
        },
        StepRecord {
            label: "CRU+0x10: clear the bits 2 and 3",
            evidence: "factory file 0x03A084 (bic r2, r2, #0xc)",
            step: Step::Clear {
                address: CRU_BASE + 0x10,
                mask: 0xC,
            },
        },
        StepRecord {
            label: "CRU+0x10: clear the bits 4 and 5",
            evidence: "factory file 0x03A0A8 (bic r2, r2, #0x30)",
            step: Step::Clear {
                address: CRU_BASE + 0x10,
                mask: 0x30,
            },
        },
        StepRecord {
            label: "CRU+0x5C: zero",
            evidence: "factory file 0x03A0C8 (str r3, [r2, #0x5c])",
            step: Step::Write {
                address: CRU_BASE + 0x5C,
                value: 0,
            },
        },
        StepRecord {
            label: "CRU+0x60: zero",
            evidence: "factory file 0x03A0D0 (str r3, [r2, #0x60])",
            step: Step::Write {
                address: CRU_BASE + 0x60,
                value: 0,
            },
        },
        StepRecord {
            label: "CRU+0x64: zero",
            evidence: "factory file 0x03A0D8 (str r3, [r2, #0x64])",
            step: Step::Write {
                address: CRU_BASE + 0x64,
                value: 0,
            },
        },
        StepRecord {
            label: "CRU+0x68: zero",
            evidence: "factory file 0x03A0E0 (str r3, [r2, #0x68])",
            step: Step::Write {
                address: CRU_BASE + 0x68,
                value: 0,
            },
        },
        StepRecord {
            label: "CRU+0x6C: zero",
            evidence: "factory file 0x03A0FC (str r3, [r2, #0x6c])",
            step: Step::Write {
                address: CRU_BASE + 0x6C,
                value: 0,
            },
        },
        StepRecord {
            label: "CRU+0x70: zero",
            evidence: "factory file 0x03A104 (str r3, [r2, #0x70])",
            step: Step::Write {
                address: CRU_BASE + 0x70,
                value: 0,
            },
        },
        StepRecord {
            label: "CRU+0x74: zero",
            evidence: "factory file 0x03A10C (str r3, [r2, #0x74])",
            step: Step::Write {
                address: CRU_BASE + 0x74,
                value: 0,
            },
        },
        StepRecord {
            label: "CRU+0x68: 0x00012802",
            evidence: "factory file 0x03A12C (str r2, [r3, #0x68], literal 0x03A2D8)",
            step: Step::Write {
                address: CRU_BASE + 0x68,
                value: 0x0001_2802,
            },
        },
        StepRecord {
            label: "0x20004010: clear the bit 4",
            evidence: "factory file 0x03A14C (bic r2, r2, #0x10)",
            step: Step::Clear {
                address: CRU_CLOCK_GATE_BASE + 0x10,
                mask: 0x10,
            },
        },
        StepRecord {
            label: "0x2000401C: wait for the bit 4 to read 0",
            evidence: "factory file 0x03A15C (tst r2, #0x10)",
            step: Step::Poll {
                address: CRU_CLOCK_GATE_BASE + 0x1C,
                mask: 0x10,
            },
        },
        StepRecord {
            label: "0x20004010: clear the bit 5",
            evidence: "factory file 0x03A17C (bic r2, r2, #0x20)",
            step: Step::Clear {
                address: CRU_CLOCK_GATE_BASE + 0x10,
                mask: 0x20,
            },
        },
        StepRecord {
            label: "0x2000401C: wait for the bit 5 to read 0",
            evidence: "factory file 0x03A18C (tst r2, #0x20)",
            step: Step::Poll {
                address: CRU_CLOCK_GATE_BASE + 0x1C,
                mask: 0x20,
            },
        },
        StepRecord {
            label: "0x20004010: clear the bit 6",
            evidence: "factory file 0x03A1AC (bic r2, r2, #0x40)",
            step: Step::Clear {
                address: CRU_CLOCK_GATE_BASE + 0x10,
                mask: 0x40,
            },
        },
        StepRecord {
            label: "0x2000401C: wait for the bit 6 to read 0",
            evidence: "factory file 0x03A1BC (tst r2, #0x40)",
            step: Step::Poll {
                address: CRU_CLOCK_GATE_BASE + 0x1C,
                mask: 0x40,
            },
        },
        StepRecord {
            label: "CRU+0x68: zero again",
            evidence: "factory file 0x03A1D8 (str r3, [r2, #0x68])",
            step: Step::Write {
                address: CRU_BASE + 0x68,
                value: 0,
            },
        },
        StepRecord {
            label: "CRU+0x2C: set the bits 0x1C",
            evidence: "factory file 0x03A204 (bic #0x1fc; bic #3; orr #0x1c)",
            step: Step::Modify {
                address: CRU_BASE + 0x2C,
                clear: 0x1FF,
                set: 0x1C,
            },
        },
        StepRecord {
            label: "CRU+0x30: set the bits 0x5C0000",
            evidence: "factory file 0x03A21C (bic #0xfc0000; bic #3; orr #0x5c0000)",
            step: Step::Modify {
                address: CRU_BASE + 0x30,
                clear: 0xFC0_003,
                set: 0x5C_0000,
            },
        },
        StepRecord {
            label: "CRU+0x34: set the bit 0x200000",
            evidence: "factory file 0x03A234 (bic #0x3fc000; bic #7; orr #0x200000)",
            step: Step::Modify {
                address: CRU_BASE + 0x34,
                clear: 0x3FC_007,
                set: 0x20_0000,
            },
        },
        StepRecord {
            label: "GRF+0xC0: clear the bit 0x200000",
            evidence: "factory file 0x03A244 (bic r1, r1, #0x200000)",
            step: Step::Clear {
                address: GRF_BASE + 0xC0,
                mask: 0x20_0000,
            },
        },
        StepRecord {
            label: "GRF+0xBC: clear the bit 0x200",
            evidence: "factory file 0x03A250 (bic r1, r1, #0x200)",
            step: Step::Clear {
                address: GRF_BASE + 0xBC,
                mask: 0x200,
            },
        },
        StepRecord {
            label: "0x15000000: zero",
            evidence: "factory file 0x03A260 (str r3, [r2])",
            step: Step::Write {
                address: 0x1500_0000,
                value: 0,
            },
        },
        StepRecord {
            label: "0x10000000: zero",
            evidence: "factory file 0x03A268: 0x15000000 + 0xFB000000 = 0x10000000 (32-bit wrap), str r3, [r2]",
            step: Step::Write {
                address: 0x1000_0000,
                value: 0,
            },
        },
        StepRecord {
            label: "0x1021C00C: zero",
            evidence: "factory file 0x03A274: 0x10000000 + 0x0021C000 = 0x1021C000 (eMMC), str r3, [r2, #0xc]",
            step: Step::Write {
                address: 0x1021_C00C,
                value: 0,
            },
        },
        StepRecord {
            label: "0x1021C018: zero",
            evidence: "factory file 0x03A278 (str r3, [r2, #0x18])",
            step: Step::Write {
                address: 0x1021_C018,
                value: 0,
            },
        },
        StepRecord {
            label: "0x1021C01C: 0x200",
            evidence: "factory file 0x03A280 (str r3, [r2, #0x1c])",
            step: Step::Write {
                address: 0x1021_C01C,
                value: 0x200,
            },
        },
    ]
}

/// The factory's writes to the **timer 0** — the reason's way across the
/// reset.
///
/// The factory's SRAM-resident routine parks the reason there
/// (`strne r3, [r2, #8]` and `strne r1, [r2]`, factory file `0x516858` and
/// `0x51685C`), and the loader reads it back (`ldr r0, [r0]` @ loader file
/// `0x00C70`). This module does **not** write timer 0 itself: the routine we
/// enter does it, in the right order and at the right moment.
pub const TIMER0_BASE: u32 = 0x2003_8000;

/// Offset of timer 0's **counter** register.
pub const TIMER0_COUNTER_OFFSET: u16 = 0x00;

/// Offset of timer 0's **clear** register.
pub const TIMER0_CLEAR_OFFSET: u16 = 0x08;

/// Offset of `GRF_MEM_CON` inside the GRF.
///
/// The tree's later revision of `reset.c` clears it right before the reset:
/// `writel(0, RK29_GRF_PHYS + 0xac); /* reset GRF_MEM_CON, else bootloader
/// usb function may not work properly */`. The factory kernel's own copy of
/// the routine does **not** have this write — and the factory reaches the
/// loader's USB mode without it — so this module does not write it either;
/// it is recorded here for the next reader.
pub const GRF_MEM_CON_OFFSET: u16 = 0xAC;

// ---------------------------------------------------------------------------
// Installing the factory's stub
// ---------------------------------------------------------------------------

/// 4 KiB of zeros — the buffer the factory's `memset`s are done with.
///
/// A static, so that the kernel's stack is never asked for 12 KiB.
static ZEROS: [u8; 4096] = [0; 4096];

/// Zeroes `len` bytes at `address`, in 4 KiB runs.
fn zero_region(bus: &mut impl Bus, address: u32, len: usize) {
    let mut written = 0;
    while written < len {
        let run = core::cmp::min(4096, len - written);
        bus.write_bytes(address + written as u32, &ZEROS[..run]);
        written += run;
    }
}

/// Installs the factory's **reset stub** in the always-on CPU SRAM.
///
/// This is the factory's `rk29_sram_init` (factory file `0x005950`–`0x005A14`)
///
/// 0. `flush_cache_all()` — the factory's own cache maintenance, called
///    **before** the copy (factory file `0x005978`–`0x005980`: the call into
///    the BSS hook table's entry `[0]`, which sits exactly where the public
///    `arch/arm/mach-rk29/sram.c` has `flush_cache_all()`). This module does
///    the same maintenance itself — see `flush_data_cache()`;
/// 1. `memset(0xFEF00000, 0, 0x3000)` — 12 KiB of zeros at the SRAM base;
/// 2. `memcpy(0xFEF00000, 0xC091D000, 0x2600)` — the **code block**;
/// 3. `memset(0xFEF03000, 0, 0x1000)` — 4 KiB of zeros at the data window;
/// 4. `memcpy(0xFEF03000, 0xC091F600, 0x228)` — the **data block**.
///
/// The factory's virtual addresses are translated through its own iomap
/// table (factory file `0x01EA94`, virtual `0xFEF00000` at **PFN 0**), so
/// the destinations are physical `0x0000_0000` and `0x0000_3000`.
///
/// **Nothing is written outside the SRAM.** There is **no** CPU-SRAM clock
/// gate to open — the always-on SRAM's clock is not gated at all, and the
/// factory copies into it *before* it configures a single clock (`VERIFIED`,
/// `E-267`). The correct value for "enable the SRAM's clock" is therefore
/// **nothing to write**.
///
/// **Why this matters.** The factory fills the SRAM with this stub at
/// **every** boot, and the factory's own reset ends with `mov pc, #0` —
/// address zero. Our kernel used to write nothing there, so the CPU fetched
/// uninitialised memory after the reset — and, with the MMU off, the
/// exception vector base is the same address, so an undefined instruction
/// re-entered itself for ever, with no output at all
/// (`research/boot/LOADER-HANDOVER-FAILURE.md`).
pub fn install_sram_stub(bus: &mut impl Bus) {
    // 0. The factory's own cache maintenance, before the copy.
    flush_data_cache();
    // 1. 12 KiB of zeros at the SRAM base.
    zero_region(bus, CPU_SRAM_LOW_BASE, 0x3000);
    // 2. The code block.
    bus.write_bytes(CPU_SRAM_LOW_BASE, sram_code_block());
    // 3. 4 KiB of zeros at the data window.
    zero_region(bus, CPU_SRAM_LOW_BASE + SRAM_DATA_OFFSET, 0x1000);
    // 4. The data block.
    bus.write_bytes(CPU_SRAM_LOW_BASE + SRAM_DATA_OFFSET, sram_data_block());
    // 5. The cache maintenance **again**, after the copy.
    //
    // The copy must be in **memory** before the CPU fetches it, and it is
    // written through the SRAM's **low** alias while the CPU fetches it
    // through its **high** one — a virtually tagged cache would hold the
    // dirty line under the low alias's tag, and the fetch through the high
    // alias would miss it.
    //
    // In this kernel's normal state the data cache is **off** (`sctlr` bit 2
    // clear — see [`flush_data_cache`]), every store has already reached
    // memory, and this call returns at once. It is kept because it is the
    // one thing that makes the copy visible **whatever** the cache state is
    // — and the factory's own routine turns the caches off only *after* it
    // has been entered (`E-291`).
    flush_data_cache();
}

// ---------------------------------------------------------------------------
// The measurement
// ---------------------------------------------------------------------------

/// What the hand-over measured before it went on.
///
/// The numbers are the ones the owner needs on the console: they say whether
/// the CPU SRAM is reachable, whether the two aliases are the same word, and
/// whether the factory's block really is where the CPU will fetch it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Diagnostics {
    /// The boot reason read back through the **high** alias
    /// (`0x1013_31CC`).
    ///
    /// This is the word the factory's reset routine reads (`ldr r1, [r2, r3]`
    /// @ factory file `0x516768`), so it is the one that decides the
    /// hand-over.
    pub reason_high: u32,
    /// The boot reason read back through the **low** alias (`0x0000_31CC`).
    ///
    /// `None` when the high alias did not come back sane — the low alias is
    /// only read after that, so that a hang is impossible in the common
    /// case.
    pub reason_low: Option<u32>,
    /// The **eight words at address zero** — physical `0x0000_0000`, where
    /// the factory's code block goes.
    ///
    /// `None` when the high alias did not come back sane.
    pub zero_words: Option<[u32; 8]>,
    /// The **eight words at the SRAM's high alias** — physical
    /// `0x1013_0000`, where the factory's code block **is** when the two
    /// aliases are the same memory.
    ///
    /// This is the jump target: the reset routine is entered at
    /// `0x1013_1760`, eight words into this block's neighbourhood. If these
    /// words are not the factory's, the hand-over is refused.
    pub sram_words: Option<[u32; 8]>,
}

/// How many words of the block the measurement looks at.
const DIAGNOSTIC_WORDS: usize = 8;

/// Reads the measurement.
///
/// The order is the safe one:
///
/// 1. the **high** alias of the reason (`0x1013_31CC`) — the always-on
///    window, the one address on this board that is known to be readable;
/// 2. and only if that came back **sane** (the magic), the **low** alias
///    (`0x0000_31CC`) and the eight words at address zero and at the SRAM's
///    high alias.
///
/// A read of an address that is not mapped can hang the board; the high
/// alias is the one address whose reachability the factory itself depends
/// on, so it is the one that is read first.
pub fn collect_diagnostics(bus: &mut impl Bus) -> Diagnostics {
    let reason_high = bus.read32(BOOT_REASON_HIGH_ADDRESS);
    let sane = reason_high == BOOT_REASON_MAGIC;

    let (reason_low, zero_words, sram_words) = if sane {
        (
            Some(bus.read32(BOOT_REASON_LOW_ADDRESS)),
            Some(read_words(bus, CPU_SRAM_LOW_BASE)),
            Some(read_words(bus, CPU_SRAM_HIGH_BASE)),
        )
    } else {
        (None, None, None)
    };

    Diagnostics {
        reason_high,
        reason_low,
        zero_words,
        sram_words,
    }
}

/// Reads [`DIAGNOSTIC_WORDS`] words from `address`.
fn read_words(bus: &mut impl Bus, address: u32) -> [u32; DIAGNOSTIC_WORDS] {
    let mut words = [0u32; DIAGNOSTIC_WORDS];
    for (index, word) in words.iter_mut().enumerate() {
        *word = bus.read32(address + 4 * index as u32);
    }
    words
}

/// Writes the measurement to a console.
///
/// The format is one line per fact, so that the owner can read it off a
/// serial log without a parser.
pub fn write_diagnostics(w: &mut impl Write, phase: &str, d: &Diagnostics) -> core::fmt::Result {
    writeln!(
        w,
        "loader-reboot: sram [{phase}]: 0x101331cc = 0x{:08x} (the high alias)",
        d.reason_high
    )?;
    match d.reason_low {
        Some(value) => writeln!(
            w,
            "loader-reboot: sram [{phase}]: 0x000031cc = 0x{value:08x} (the low alias)"
        )?,
        None => writeln!(
            w,
            "loader-reboot: sram [{phase}]: 0x000031cc = not read (the high alias did not come back sane)"
        )?,
    }
    write_words(w, phase, CPU_SRAM_LOW_BASE, d.zero_words)?;
    write_words(w, phase, CPU_SRAM_HIGH_BASE, d.sram_words)?;
    Ok(())
}

/// Writes the eight words of one address, when they were read.
fn write_words(
    w: &mut impl Write,
    phase: &str,
    address: u32,
    words: Option<[u32; DIAGNOSTIC_WORDS]>,
) -> core::fmt::Result {
    let Some(words) = words else {
        return writeln!(
            w,
            "loader-reboot: sram [{phase}]: 0x{address:08x} = not read (the high alias did not come back sane)"
        );
    };
    write!(w, "loader-reboot: sram [{phase}]: 0x{address:08x} =")?;
    for word in words {
        write!(w, " {word:08x}")?;
    }
    writeln!(w)
}

/// Whether the words at the SRAM's high alias are the factory's block.
///
/// The reset routine is entered at `0x1013_1760`, which is *inside* the
/// block — so if the block is not there, the CPU would fetch whatever is
/// there and the board would die in silence. This is the check that keeps
/// the hand-over from becoming the failure it is meant to fix.
pub fn jump_target_is_the_factory_block(d: &Diagnostics) -> bool {
    let Some(words) = d.sram_words else {
        return false;
    };
    let expected = factory_block_head();
    words == expected
}

/// The factory block's first eight words — what the measurement expects to
/// find at the SRAM's high alias.
///
/// They are the block's first instructions: `cmp r1, #0` and the clock
/// helper that follows it (`0xE3510000`, `0x13A0C001`, …).
pub fn factory_block_head() -> [u32; DIAGNOSTIC_WORDS] {
    let mut words = [0u32; DIAGNOSTIC_WORDS];
    for (index, word) in words.iter_mut().enumerate() {
        let offset = 4 * index;
        *word = u32::from_le_bytes([
            sram_code_block()[offset],
            sram_code_block()[offset + 1],
            sram_code_block()[offset + 2],
            sram_code_block()[offset + 3],
        ]);
    }
    words
}

// ---------------------------------------------------------------------------
// The hand-over
// ---------------------------------------------------------------------------

/// What the preparation decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handover {
    /// Everything checked out: the board may be handed over.
    ///
    /// The two values are what the stub's **entry function** gets in `r0`
    /// and `r1` — see [`choose_gate_control`].
    Ready {
        /// The clock-gate **bit** the entry function touches (`r0`).
        gate_bit: u32,
        /// The **state** it puts that gate into (`r1`): `0` closes it, any
        /// other value opens it.
        gate_state: u32,
    },
    /// The measurement says the jump target does not hold the factory's
    /// block, so the hand-over is **refused** and the board stays in this
    /// kernel. Executing unverified bytes would hang the board with no
    /// output at all — the failure this fix exists to remove — and a board
    /// that is alive with a message on the console is worth more than one
    /// that is silent. The owner's power cycle recovers it either way.
    Refused,
}

/// The clock-gate **control** register — physical `0x2000_4010`.
///
/// The stub's entry function (block offset `0x0000`) sets or clears **one
/// bit** of this register and then polls the **status** register at
/// `0x2000_401C` until that bit reads the wanted state. `VERIFIED` — the
/// disassembly, `research/boot/SRAM-STUB-ANALYSIS.md` §2.2.
pub const CLOCK_GATE_CONTROL_ADDRESS: u32 = CRU_CLOCK_GATE_BASE + 0x10;

/// The clock-gate **status** register — physical `0x2000_401C`.
pub const CLOCK_GATE_STATUS_ADDRESS: u32 = CRU_CLOCK_GATE_BASE + 0x1C;

/// Chooses the bit and the state the stub's entry function gets.
///
/// The entry function's behaviour depends on the register state at the
/// moment the reset routine reaches its `mov pc, #0`: `r0` is a **bit index**
/// in the clock-gate control register and `r1` is the **wanted state** —
/// `0` closes that gate, any other value opens it. The factory's own values
/// are `UNKNOWN` (`E-293`).
///
/// The choice here is the one that **changes nothing**: a bit that is
/// already set is set again, and if every bit is clear then a clear bit is
/// cleared again. The register therefore ends the hand-over exactly as it
/// was, whatever the polarity of the bit means.
///
/// More important than the state is the **poll**: the entry function waits
/// for the gate's *status* to reach the wanted state, and a gate that never
/// gets there would spin **for ever**, with no output — the exact failure
/// this whole exercise exists to remove. A bit that is already in the wanted
/// state is one whose status is already there, so the poll ends at once.
pub fn choose_gate_control(control: u32) -> (u32, u32) {
    // A set bit is set again — no change.
    for bit in 0..32 {
        if control & (1 << bit) != 0 {
            return (bit, 0);
        }
    }
    // Every bit is clear: clear one of them again — no change.
    (0, 1)
}

/// Writes the boot reason — the "reboot into the loader" marker.
///
/// The factory kernel writes `BOOT_REASON_MAGIC` to the `reboot_reason`
/// variable in the always-on SRAM (virtual `0xFEF031CC`; physical
/// `0x0000_31CC` through the factory's own page map). Its SRAM-resident
/// reset routine reads the word back at physical `0x1013_31CC` and parks it
/// in timer 0, so that the **next** boot can say why it restarted.
///
/// This module does exactly that: it writes the low alias and reads the
/// high one. If the two are the same word — which is what the factory's
/// design requires — the value read back is the one just written.
pub fn write_boot_reason(bus: &mut impl Bus) {
    bus.write32(BOOT_REASON_LOW_ADDRESS, BOOT_REASON_MAGIC);
}

/// Writes the boot mode — `6`, "boot from USB".
///
/// The factory kernel stores it at `GRF + 0xDC` (`0xC0442020`), the register
/// the ROM reads when it starts.
pub fn write_boot_mode(bus: &mut impl Bus) {
    bus.write32(BOOT_MODE_ADDRESS, BOOT_MODE_USB);
}

/// The factory's **clock gating**, in the factory's order.
///
/// The factory performs 28 register-write operations — 27 single words and
/// one 0x40-byte memset — and polls three registers, before it takes the
/// SoC down (`rk29_arch_reset`, factory file `0x03A030`–`0x03A284`). This
/// module does the same, from [`phase1_steps`].
///
/// # What could break if a value were wrong
///
/// The gating turns clocks **off**. The risk that matters is the
/// **console**: it could stop talking — which is why every diagnostic is
/// printed *before* the gating starts.
///
/// The **always-on SRAM's clock is not one of them**: there is **no**
/// CPU-SRAM clock gate in the CRU at all (`VERIFIED`, `E-267`), so nothing
/// here can take the SRAM's clock away, and there is **nothing to write**
/// before the copy. The factory says the same by its order: it copies into
/// the SRAM *before* it configures a single clock (`rk29_sram_init` at
/// factory file `0x6410`, before `rk29_clock_init2` at `0x6420`).
///
/// # What is missing
///
/// The factory calls two entries of the **hook table** at `0xC0920328`
/// (`0x03A290`, `0x03A298`) right before it enters the SRAM-resident
/// routine. The table lives in the factory's **BSS**, not in its image, so
/// its contents cannot be read and its entries cannot be called. It is the
/// factory's **cache/MMU-maintenance** hook table — its 34 call sites are
/// `paging_init`, `early_trap_init`, `arm_syscall`, `__flush_dcache_page`,
/// `__flush_anon_page`, `dma_cache_maint`, … — so those two calls are cache
/// maintenance, **not** clock enabling, and this module does the equivalent
/// maintenance itself (`flush_data_cache()`).
pub fn clock_gating(bus: &mut impl Bus) -> u32 {
    let mut timed_out = 0;
    // The console is trusted only until the **first power-down request**.
    // `0x20004010`'s bits 4–6 ask three domains to go down, and
    // `Rk2918Uart::write_byte` waits without a bound for its status bit: a
    // print after that request does not fail, it hangs. So the label of that
    // first request prints (the console is still up when it starts), and
    // every later label is suppressed. On the host none of this prints.
    let mut console_alive = true;
    for record in phase1_steps() {
        // **The step's name, before it runs.** If one of these accesses
        // faults, the last label on the console is the faulting step — the
        // one thing the 2026-12-10 crash could not say. On the host this is
        // a no-op.
        if console_alive {
            print_on_console(format_args!("loader-reboot: step: {}", record.label));
        }
        match record.step {
            Step::Write { address, value } => {
                bus.write32(address, value);
                data_sync_barrier();
                delay(DELAY_SHORT);
            }
            Step::Clear { address, mask } => {
                let old = bus.read32(address);
                bus.write32(address, old & !mask);
                data_sync_barrier();
                delay(DELAY_SHORT);
            }
            Step::Modify {
                address,
                clear,
                set,
            } => {
                let old = bus.read32(address);
                bus.write32(address, (old & !clear) | set);
                data_sync_barrier();
                delay(DELAY_SHORT);
            }
            Step::Poll { address, mask } => {
                let mut spins = 0;
                while bus.read32(address) & mask != 0 {
                    spins += 1;
                    if spins >= POLL_LIMIT {
                        timed_out += 1;
                        break;
                    }
                }
                // The factory's long delay follows each of the three polls.
                delay(DELAY_LONG);
            }
            Step::Zero { address, len } => {
                zero_region(bus, address, len as usize);
                data_sync_barrier();
                delay(DELAY_SHORT);
            }
        }
        // **The first power-down request.** From here on the UART may be
        // gated, and its write waits without a bound; no label may print.
        if record.step.address() == CRU_CLOCK_GATE_BASE + 0x10 {
            console_alive = false;
        }
    }
    timed_out
}

/// Everything the loader entry does, **except** the final jump.
///
/// The order is the factory's:
///
/// 1. the boot reason — "reboot into the loader";
/// 2. the **measurement** of what is really in the SRAM;
/// 3. the factory's **stub** — the code block at address zero, the data
///    block at `0x3000`, with the data cache cleaned first, exactly as the
///    factory's `rk29_sram_init` does;
/// 4. the boot reason **again** — the data block's copy of the word at
///    `0x31CC` overwrites it, exactly as it does in the factory, where the
///    reason is written *after* `rk29_sram_init`;
/// 5. the boot mode — `6`, "boot from USB";
/// 6. the **measurement** again — now it shows whether the copy landed;
/// 7. the interrupts off, so nothing of ours runs while the SoC goes down;
/// 8. the factory's **clock gating**.
///
/// Split out from [`enter_loader_mode`] so that the host can check the
/// **sequence and the values** without the jump — the jump never returns, so
/// a test cannot run past it.
pub fn prepare_loader_entry(bus: &mut impl Bus) -> Handover {
    // 1. The reason, and the measurement of the SRAM as it is now.
    write_boot_reason(bus);
    let before = collect_diagnostics(bus);
    print_diagnostics_on_console(&before, "before the copy");

    // 2. The factory's stub.
    install_sram_stub(bus);
    print_on_console(format_args!(
        "loader-reboot: sram: the factory's stub installed: 0x{SRAM_CODE_LEN:x} bytes -> 0x{CPU_SRAM_LOW_BASE:08x}, 0x{SRAM_DATA_LEN:x} bytes -> 0x{:08x}",
        CPU_SRAM_LOW_BASE + SRAM_DATA_OFFSET
    ));

    // 3. The reason again: the data block's word at 0x31CC was just
    //    overwritten with the factory's initial value.
    write_boot_reason(bus);

    // 4. The boot mode.
    write_boot_mode(bus);

    // 5. The measurement again — now it says whether the copy landed.
    let after = collect_diagnostics(bus);
    print_diagnostics_on_console(&after, "after the copy");

    // 6. The jump target must be the factory's block. If it is not, the
    //    CPU would fetch unverified bytes and the board would die in
    //    silence — so the hand-over is refused, loudly, and the board
    //    stays in this kernel.
    if !jump_target_is_the_factory_block(&after) {
        print_on_console(format_args!(
            "loader-reboot: REFUSING the hand-over: 0x{CPU_SRAM_HIGH_BASE:08x} does not hold the factory's block"
        ));
        print_on_console(format_args!(
            "loader-reboot: the copy did not land, or the two aliases are not the same memory"
        ));
        return Handover::Refused;
    }

    // 7. The stub's own gate choice — read and printed **before** the
    //    gating.
    //
    //    The entry function (block offset `0x0000`) sets or clears one bit of
    //    the clock-gate control register and then **polls** the status
    //    register until that bit reads the wanted state. The bit index is
    //    `r0` and the state is `r1` — the factory's own values are
    //    `UNKNOWN` (`E-293`), so this module chooses them: a bit already in
    //    the wanted state, which changes nothing.
    //
    //    **Why before the gating.** The factory's last three gating steps
    //    request power domains down (`0x20004010` bits 4–6). After them the
    //    UART may be gone, and `Rk2918Uart::write_byte` waits **without a
    //    bound** for a status bit — a print then would not fail, it would
    //    hang. So nothing prints after the first of those requests: not the
    //    gate line, not the banner, not a poll warning.
    let control = bus.read32(CLOCK_GATE_CONTROL_ADDRESS);
    let (gate_bit, gate_state) = choose_gate_control(control);
    print_on_console(format_args!(
        "loader-reboot: the stub's gate: bit {gate_bit} -> state {gate_state} (control 0x{control:08x})"
    ));

    print_on_console(format_args!(
        "loader-reboot: sram: entering the factory's reset routine at 0x{SRAM_RESET_ROUTINE_ADDRESS:08x}"
    ));

    // 8. Nothing of ours may run while the SoC goes down.
    disable_interrupts();

    // 9. The factory's clock gating, and then **no console write at all**:
    //    its last three steps take the power domains down, and the UART's
    //    wait is unbounded. The poll timeouts are still counted, but they
    //    cannot be reported after the fact.
    let _timed_out = clock_gating(bus);

    Handover::Ready {
        gate_bit,
        gate_state,
    }
}

/// Puts the book into the Rockchip **LOADER** mode.
///
/// [`prepare_loader_entry`] and then the entry into the factory's
/// SRAM-resident reset routine, which does the cleanup, the soft reset, the
/// timer-0 hand-over and the final `mov pc, #0` — in the always-on domain,
/// with the MMU off, exactly as the factory does it.
///
/// **This function does not return.** On the host (where the tests run) the
/// jump has no meaning and panics; that is why the sequence itself lives in
/// [`prepare_loader_entry`].
///
/// # Safety of the call
///
/// The caller must be on the TB-176FL, with the CRU, the GRF, the always-on
/// SRAM and the blocks of [`WINDOWS`] mapped (they always are — this
/// firmware runs without an MMU). The reset ends the kernel: nothing after
/// this call runs.
pub fn enter_loader_mode(bus: &mut impl Bus) -> ! {
    match prepare_loader_entry(bus) {
        Handover::Ready {
            gate_bit,
            gate_state,
        } => jump_to_sram_reset_routine(gate_bit, gate_state),
        Handover::Refused => refuse_to_hand_over(),
    }
}

/// Keeps the board in this kernel after a refused hand-over.
///
/// The owner sees the refusal on the console and power-cycles the book; a
/// power cycle always recovers the board, and nothing here has written a
/// single byte of flash.
fn refuse_to_hand_over() -> ! {
    loop {
        delay(DELAY_SHORT);
    }
}

/// Prints the line the console should show before the reset.
///
/// The owner should see this **before** the board disappears, so that a
/// silent console is not mistaken for a hang.
pub fn write_banner(w: &mut impl Write) -> core::fmt::Result {
    writeln!(w, "{LOADER_ENTRY_BANNER}")
}

// ---------------------------------------------------------------------------
// The two things that are not register writes
// ---------------------------------------------------------------------------

/// Disables the IRQ and the FIQ.
///
/// The factory does it right after the two register writes
/// (`cpsid i` / `cpsid f` @ `0xC0442024`/`0xC0442028`) and before it starts
/// taking the SoC down, so that nothing of the old kernel can run while the
/// reset happens.
pub fn disable_interrupts() {
    #[cfg(target_arch = "arm")]
    // SAFETY: `cpsid` only changes the interrupt-enable bits of the current
    // mode's control register; it touches no memory and cannot fault.
    unsafe {
        core::arch::asm!("cpsid i", options(nostack, preserves_flags));
        core::arch::asm!("cpsid f", options(nostack, preserves_flags));
    }
    #[cfg(not(target_arch = "arm"))]
    {
        // The host has nothing to disable; the tests only look at the
        // register writes.
    }
}

/// Enters the factory's SRAM-resident reset routine.
///
/// The routine sits at **block offset `0x1760`** of the code block — the
/// bytes this module has just copied into the CPU SRAM — and the factory
/// enters it at physical **`0x1013_1760`** (factory file `0x03A29C`:
/// `ldr r3, [pc, #0x44]`, literal `0x10131760`, then `blx r3`).
///
/// The routine does, in the always-on domain:
///
/// * read the boot reason back at `0x1013_31CC`;
/// * turn the MMU, the caches and the branch prediction off, and invalidate
///   the TLB and the branch-target cache;
/// * the CRU's soft-reset dance — assert, release, delay;
/// * park the reason in timer 0, so that the loader finds it;
/// * `dsb sy` ; `isb sy` ; `mov pc, #0`.
///
/// The last instruction jumps to the reset vector at address zero — which is
/// where this module has just put the factory's block.
///
/// `gate_bit` and `gate_state` are what the stub's **entry function** — the
/// code at block offset `0x0000`, which the reset routine reaches with its
/// final `mov pc, #0` — reads in `r0` and `r1`. They are chosen by
/// [`choose_gate_control`], and the choice is printed on the console before
/// the jump.
pub fn jump_to_sram_reset_routine(gate_bit: u32, gate_state: u32) -> ! {
    #[cfg(target_arch = "arm")]
    {
        // The stub was written through the SRAM's **low** alias and is
        // executed through its **high** one. If the data cache were on and
        // write-back, the copy could still be dirty in the cache when the
        // CPU fetches the jump target, and a fetch that missed the cache
        // would read memory that does not have the block yet.
        //
        // This kernel's own state is `sctlr = 0x00c50078` (the board's own
        // boot print): `M = 0` (no MMU), `C = 0` (**the data cache is off**)
        // and `I = 1` (**the instruction cache is ON**). Every store
        // therefore goes straight to memory — but the loader may have left
        // the caches on before it jumped to us, so the SCTLR is checked and
        // the data cache is cleaned when it is.
        //
        // This is **this module's own** second clean. The factory cleans
        // once, **before** the copy (`rk29_sram_init`, factory file
        // `0x005978`–`0x005980` — done by [`install_sram_stub`]), and its
        // copy then went straight to memory, because at the factory's own
        // boot the caches were still off (`INFERRED`: the MMU is enabled
        // later in the factory's start-up). We cannot know what the loader
        // left behind, so the copy is cleaned again here, right before the
        // CPU fetches it.
        flush_data_cache();

        // The **instruction** cache is the other half of the job, and it is
        // the half that was missing. The stub is fetched through the SRAM's
        // high alias, and the CPU's reset vector — physical `0x0000_0000` —
        // is the address it fetches from after the SoC reset. A **stale
        // I-cache line** for that address would be used instead of the bytes
        // this module has just written: the CPU would execute code that is
        // not there, and the fault would be at an address nothing can
        // explain. That is the shape of the 2026-11-11 failure
        // (`pc=0xc025c106` — misaligned, above the SRAM, in no instruction
        // of the factory's block).
        //
        // The opcode is **ICIALLU** (`c7, c5, 0`), not the factory's
        // `c7, c5, 6` (`BPIALL`, the branch predictor). The factory's stub
        // can use `BPIALL` because it has already cleared `SCTLR.I`, so
        // there is no I-cache left to invalidate; ours still has the cache
        // on and needs the I-cache invalidated before the fetch.
        //
        // ⚠ This was `c7, c5, 6` until 2026-12-10: the instruction looked
        // like the factory's, but in this kernel's state it invalidated the
        // wrong unit.
        //
        // SAFETY: `mcr` only writes CP15; it touches no memory and cannot
        // fault. `dsb`/`isb` are barriers.
        unsafe {
            core::arch::asm!(
                "mcr p15, 0, {0}, c7, c5, 0",
                in(reg) 0u32,
                options(nostack, preserves_flags),
            );
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
            core::arch::asm!("isb sy", options(nostack, preserves_flags));
        }

        // **The vector base goes back to the reset value.**
        //
        // `install_vectors` (main.rs) points VBAR at this kernel's table.
        // The factory kernel **never writes VBAR at all** — its own 5.3 MB
        // image contains no VBAR instruction — so the loader that starts
        // after the reset has always seen the architectural reset value,
        // **0**.
        //
        // On 2026-12-10 it saw ours instead: the gating ran clean, the SoC
        // reset, the loader printed `Loader DDR Init` and `Start RockUsb`,
        // and then its first interrupt landed in **this** kernel's IRQ
        // vector and halted the board (`EXCEPTION slot=6`). Writing 0 here
        // restores the factory's state exactly, and the loader gets its own
        // vectors back.
        //
        // SAFETY: `mcr` only writes CP15; it touches no memory and cannot
        // fault. `dsb`/`isb` are barriers.
        unsafe {
            core::arch::asm!(
                "mcr p15, 0, {0}, c12, c0, 0",
                in(reg) 0u32,
                options(nostack, preserves_flags),
            );
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
            core::arch::asm!("isb sy", options(nostack, preserves_flags));
        }

        // The stub's entry function reads `r0` (a clock-gate **bit index**)
        // and `r1` (the **wanted state**) — see [`choose_gate_control`].
        // They are set here, deterministically, because the compiler leaves
        // them undefined and the factory's own values are `UNKNOWN`.
        //
        // The two values go into `r0` and `r1` as **explicit** register
        // operands: the compiler places them there itself, which is the only
        // way to be sure that the second value does not land in the first
        // register. The `dsb` is the barrier the branch that follows wants
        // anyway.
        //
        // SAFETY: `dsb` is a barrier — it touches no memory and cannot
        // fault; the explicit operands only place values in registers.
        unsafe {
            core::arch::asm!(
                "dsb sy",
                in("r0") gate_bit,
                in("r1") gate_state,
                options(nostack, preserves_flags),
            );
        }

        let target = SRAM_RESET_ROUTINE_ADDRESS;
        // SAFETY: the routine never returns — its last instruction is
        // `mov pc, #0` — so the link register it clobbers does not matter.
        // The address is in the always-on SRAM, which this module has just
        // filled with the factory's own block, and it has the ARM bit clear,
        // so `blx` branches to ARM code.
        unsafe {
            core::arch::asm!("blx {0}", in(reg) target, options(noreturn, nostack));
        }
    }
    #[cfg(not(target_arch = "arm"))]
    {
        // The host has no SRAM-resident routine to jump to. The tests call
        // the sequence and look at the writes.
        let _ = (gate_bit, gate_state);
        panic!("the SRAM-resident reset routine only exists on the board");
    }
}

/// Cleans the data cache when it is on.
///
/// This is the factory's own `flush_cache_all()` — the maintenance it does
/// through its BSS hook table **before** it copies the stub into the SRAM
/// (factory file `0x005978`–`0x005980`), sitting exactly where the public
/// `arch/arm/mach-rk29/sram.c` has it. `VERIFIED` (`E-267`).
///
/// The copy of the factory's block must be in **memory** before the CPU
/// fetches it through the other alias of the same memory. With the data
/// cache off — this kernel's normal state — every store has already
/// reached memory and this does nothing.
#[cfg(target_arch = "arm")]
fn flush_data_cache() {
    // SAFETY: `mrc` only reads CP15; it touches no memory and cannot
    // fault.
    let sctlr: u32;
    unsafe {
        core::arch::asm!("mrc p15, 0, {0}, c1, c0, 0", out(reg) sctlr);
    }
    if sctlr & (1 << 2) == 0 {
        // The data cache is off: every store has already reached memory.
        return;
    }

    // Clean and invalidate the **whole** data cache.
    //
    // The whole cache, not just the copied lines, because the copy is
    // written through the SRAM's **low** alias and is executed through its
    // **high** one: if the cache is tagged virtually, the dirty line lives
    // under the low alias's tag and a fetch through the high alias would
    // read memory that does not have the block yet. Cleaning by set and
    // way covers every tag.
    //
    // The set/way form is used deliberately: it touches **no address**, so
    // it cannot take an address translation and cannot fault on a mapping
    // this kernel does not know — unlike the by-address form, which would.
    // The factory's own instruction here was `mcr p15, 0, r0, c7, c10,
    // 5` ("clean D-cache to PoU"); the ARMv7 equivalent of that whole-
    // cache clean is this set/way loop (`c7, c14, 2` — clean **and**
    // invalidate by set and way), which is at least as strong.
    //
    // SAFETY: `mcr`/`mrc` only read CP15, and the cache maintenance
    // operation only maintains cache lines; none of them touches memory
    // and none of them can fault.
    let (sets, ways) = unsafe {
        // Select the level-0 cache — the data (or unified) cache — and
        // read its size and shape.
        core::arch::asm!("mcr p15, 2, {0}, c0, c0, 0", in(reg) 0u32, options(nostack, preserves_flags));
        let ccsidr: u32;
        core::arch::asm!("mrc p15, 1, {0}, c0, c0, 0", out(reg) ccsidr);
        // CCSIDR: bits 30:13 hold "log2(sets) - 1", bits 9:3 hold
        // "ways - 1".
        (((ccsidr >> 13) & 0x7FFF) + 1, ((ccsidr >> 3) & 0x3FF) + 1)
    };

    for way in 0..ways {
        for set in 0..sets {
            // The operand: the way in bits 31:30, the set in bits 11:5.
            let operand = (way << 30) | (set << 5);
            // SAFETY: as above — a cache maintenance operation.
            unsafe {
                core::arch::asm!("mcr p15, 0, {0}, c7, c14, 2", in(reg) operand, options(nostack, preserves_flags));
            }
        }
    }

    data_sync_barrier();
}

/// The same maintenance on the host: there is no cache to clean, so it is a
/// no-op. The tests look at the writes, not at the caches.
#[cfg(not(target_arch = "arm"))]
fn flush_data_cache() {}

/// A `dsb sy` — the data synchronisation barrier the factory puts between
/// the reset steps.
fn data_sync_barrier() {
    #[cfg(target_arch = "arm")]
    // SAFETY: `dsb` only orders memory accesses; it touches no memory and
    // cannot fault.
    unsafe {
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
    }
    #[cfg(not(target_arch = "arm"))]
    {
        // The host needs no barrier.
    }
}

/// The factory's delay loop: a plain decrement loop of `iterations` steps.
///
/// The factory's `LOOP(n * LOOPS_PER_USEC)` compiles to exactly this
/// (`mov r3, #0xd` / `movw r3, #0x1d4c0`; `subs r3, r3, #1`; `bne`).
fn delay(iterations: u32) {
    for _ in 0..iterations {
        core::hint::spin_loop();
    }
}

// ---------------------------------------------------------------------------
// The console
// ---------------------------------------------------------------------------

/// Prints one line on the board's console.
///
/// The kernel's own console handle lives in `main.rs` and this module does
/// not change `main.rs`, so the module opens its **own** handle to the same
/// UART. Nothing is re-initialised: the loader configured the port before
/// it jumped to us, and that configuration is hardware state.
///
/// On the host there is no console at all, and the function does nothing —
/// the host tests call the sequence themselves and look at what it wrote.
fn print_on_console(args: fmt::Arguments<'_>) {
    #[cfg(target_arch = "arm")]
    {
        let mut uart = console_uart();
        let mut w = crate::uart::UartWriter::new(&mut uart);
        let _ = w.write_fmt(args);
        let _ = w.write_str("\n");
    }
    #[cfg(not(target_arch = "arm"))]
    {
        let _ = args;
    }
}

/// Prints the measurement on the board's console.
fn print_diagnostics_on_console(d: &Diagnostics, phase: &str) {
    #[cfg(target_arch = "arm")]
    {
        let mut uart = console_uart();
        let mut w = crate::uart::UartWriter::new(&mut uart);
        let _ = write_diagnostics(&mut w, phase, d);
    }
    #[cfg(not(target_arch = "arm"))]
    {
        let _ = (d, phase);
    }
}

/// The board's console — UART1, the one on the `TX`/`RX` test pads.
///
/// The factory kernel brings its console up as `ttyS1`
/// (`console=ttyS1,115200n8n`), and the loader's own banner arrives on the
/// same port (`E-027`, `E-049`, `E-101`).
#[cfg(all(target_arch = "arm", feature = "rk2918"))]
fn console_uart() -> crate::uart::Rk2918Uart {
    crate::uart::Rk2918Uart::console()
}

/// The model's console — the PL011 of the QEMU board.
#[cfg(all(target_arch = "arm", not(feature = "rk2918")))]
fn console_uart() -> crate::uart::Pl011Uart {
    crate::uart::Pl011Uart::new()
}

// ---------------------------------------------------------------------------
// The host tests
// ---------------------------------------------------------------------------

/// The **host** tests of this module.
///
/// The test file lives in `tests/` — next to the crate's other integration
/// tests — and is pulled in here as a **module**, so that the gate that
/// actually runs (`cargo test --lib`, `scripts/check-kernel-tests.sh`)
/// executes it.
///
/// The reason is mechanical. As a **standalone** integration test the file
/// cannot be built for the host:
///
/// * cargo builds the package's binary targets for an integration test, and
///   `tb176fl-kernel` is ARMv7-A code — it does not compile for
///   `aarch64-apple-darwin`;
/// * and the library, compiled as a *dependency*, installs the bare-metal
///   bump allocator as the global allocator
///   ([`crate::heap`]), whose 16-byte alignment ceiling the host's own
///   allocator cannot live with.
///
/// Inside the library's own test build both problems are gone: `cfg(test)`
/// brings in `std` and leaves the global allocator to the test harness.
/// The file's own header says the same thing from the other side.
#[cfg(test)]
#[path = "../tests/loader_reboot.rs"]
mod loader_reboot_tests;
