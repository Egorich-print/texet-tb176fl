//! Entering the Rockchip **LOADER** (USB-boot) mode from our own kernel.
//!
//! The book can be put into the loader without a hand: the factory kernel
//! does it with two register writes and a reset
//! (`research/device/LOADER-ENTRY.md` §1.3), and this module reproduces that
//! sequence for **our** kernel — which runs **without an MMU**, so every
//! address here is **physical**.
//!
//! # The three things that have to happen
//!
//! | # | what | where |
//! |---|------|-------|
//! | 1 | the **boot reason** — "reboot into the loader" | the always-on CPU SRAM |
//! | 2 | the **boot mode** — `6` = "boot from USB" | `GRF + 0xDC` (`GRF_OS_REG3`) |
//! | 3 | a **reset** of the SoC | the CRU's soft-reset registers |
//!
//! The ROM reads the boot-mode register when it starts, and starts the
//! loader's USB function instead of the NAND. The boot reason is the
//! information the *next* boot reads back ("why did we restart?"); the
//! factory parks it in timer 0 on its way down.
//!
//! # Where the addresses come from
//!
//! Every constant below is cited. Nothing here is a guess, and each one
//! carries its confidence in its own doc comment:
//!
//! * **the CRU is at physical `0x2000_0000`** and the **GRF at
//!   `0x2000_8000`** — the loader's own literals (`E-223`, `E-241`); the
//!   factory kernel writes the CRU through exactly `0x2000_0000`
//!   (`mov r3, #0x20000000` @ `0xC091E7C4`);
//! * **the boot-mode register is `GRF + 0xDC`**, not `CRU + 0xDC` — the
//!   factory's store is `str r3, [r2, #-0xf23]` with `r2 = 0xFED08FFF`
//!   (`0xC0442020`), which is `0xFED080DC` = `RK29_GRF_BASE + 0xDC`, and the
//!   tree's own `arch/arm/mach-rk29/reset.c` says so in as many words:
//!   `writel(boot_mode, RK29_GRF_BASE + 0xdc); // GRF_OS_REG3`;
//! * **the boot-reason word** — the factory kernel writes it at *virtual*
//!   `0xFEF031CC` (its literal pool @ `0xC04422BC`), and its own page map
//!   (`sram_code_iomap`, factory file `0x01EA94`) puts virtual
//!   `0xFEF00000` at **PFN 0** — so the word is at physical
//!   **`0x0000_31CC`**;
//! * the factory's SRAM-resident reset routine reads the very same word back
//!   at physical **`0x1013_31CC`** (`ldr r1, [r2, r3]` @ `0xC091E768`, with
//!   `r2 = 0xFEF031CC` and `r3 = 0x11230000` — the tree's
//!   `__raw_readl((u32)&reboot_reason - SRAM_CODE_OFFSET + 0x10130000)`).
//!   The two addresses are the same word seen through the always-on SRAM's
//!   two aliases, and this module **writes one and reads the other**, exactly
//!   as the factory does.
//!
//! # The reset
//!
//! The factory resets the SoC with the CRU's **soft-reset** registers
//! (`CRU_SOFTRST0/1/2_CON`, offsets `0x6C`/`0x70`/`0x74`) and then jumps to
//! the reset vector (`mov pc, #0` @ `0xC091E888`), which is the ROM's entry
//! point. The tree's `reset.c` is the source of the sequence and the
//! factory's own copy is the proof that it runs on **this** board.
//!
//! The CRU has **no** global-reset register: the tree's `mach/cru.h` ends at
//! `CRU_SOFTRST2_CON = 0x74`, and the soft-reset bits are **per block**
//! (`SOFT_RST_ARM_CORE = 0` is the ARM core, not the SoC). A watchdog reset
//! was considered and **rejected**: its base (`RK29_WDT_PHYS = 0x2004C000`)
//! is a plain tree value that nothing on this board corroborates, and it is
//! not known whether a watchdog reset would preserve the boot-mode flag.
//!
//! # What the caller must do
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
//! Before the reset the kernel should print [`LOADER_ENTRY_BANNER`]; on the
//! Mac the board then re-enumerates as a Rockchip device (VID `0x2207`) and
//! `rkflashtool v` answers.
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
//!   (`PowerKeyTrigger`);
//! * it needs [`POWER_KEY_DEBOUNCE_SAMPLES`] **consecutive** pressed samples
//!   before it fires, so a single noisy sample does nothing.
//!
//! A wrong mux therefore produces **no reboot**, not a random one.
//!
//! # Safety of the MMIO
//!
//! This module never touches a pointer. It describes the sequence as
//! register writes and performs it through the [`Bus`] seam, whose hardware
//! implementation ([`MmioBus`]) is built on
//! `texet_platform_rk29::mmio::MmioWindow` — the crate's only path to device
//! memory.

use core::fmt::Write;

use texet_platform_rk29::bringup::{self, GpioPin};
use texet_platform_rk29::mmio::MmioWindow;

use crate::uart::Uart;

// ---------------------------------------------------------------------------
// The register blocks
// ---------------------------------------------------------------------------

/// The register blocks this module touches.
///
/// The bases are **physical** — this kernel runs without an MMU, so a
/// virtual address would be a write into nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Block {
    /// The **clock and reset unit** — physical `0x2000_0000`.
    ///
    /// `VERIFIED` for this board: the factory kernel addresses the CRU
    /// through exactly this base (`mov r3, #0x20000000` @ `0xC091E7C4`), and
    /// the loader carries the same literal (`E-241`).
    Cru,
    /// The **global register file** — physical `0x2000_8000`.
    ///
    /// `VERIFIED` for this board: the loader's own literal (`E-223`,
    /// `E-241`). `GRF_OS_REG3` — the boot-mode register — lives here.
    Grf,
    /// **Timer 0** — physical `0x2003_8000`.
    ///
    /// `VERIFIED`: the factory kernel parks the reboot reason here
    /// (`ldr r2, [pc, #0x44]` @ `0xC091E854` loads `0x20038000`), and the
    /// tree's `RK29_TIMER0_PHYS` is the same value.
    Timer0,
    /// The always-on CPU SRAM, **high alias** — physical `0x1013_0000`.
    ///
    /// This is the address the factory's SRAM-resident reset routine uses
    /// when it reads the boot reason back with the MMU off.
    /// `VERIFIED` (factory file `0x516890`/`0x516894`, instruction
    /// `0xC091E768`).
    Sram,
    /// The same always-on CPU SRAM, **low alias** — physical `0x0000_0000`.
    ///
    /// This is where the factory kernel's *write* lands: its page map puts
    /// virtual `0xFEF00000` at PFN 0 (`sram_code_iomap`, factory file
    /// `0x01EA94`), so virtual `0xFEF031CC` is physical `0x0000_31CC`.
    /// `VERIFIED` (the board's own factory kernel binary).
    SramLow,
    /// **GPIO port 6** — physical `0x2003_E000`.
    ///
    /// The power key lives here: GPIO 199 = port 6, pin 7 (`GPIO6_A7`).
    /// The base is **not** restated in this module — it is the platform
    /// crate's own declaration
    /// ([`texet_platform_rk29::bringup::Block::Gpio6`]), so the address is
    /// written down once in the tree. `VERIFIED` (the factory's `gpio6` chip
    /// record at file `0x4E48CC` gives the virtual `0xFED3E000`; the
    /// physical twin is the factory iomap row `0x1EA28`).
    ///
    /// This block is **read only** here: the power key's level is sampled,
    /// nothing is ever written to it.
    Gpio6,
}

impl Block {
    /// The block's **physical** base address.
    pub const fn base(self) -> u32 {
        match self {
            Block::Cru => 0x2000_0000,
            Block::Grf => 0x2000_8000,
            Block::Timer0 => 0x2003_8000,
            Block::Sram => 0x1013_0000,
            Block::SramLow => 0x0000_0000,
            Block::Gpio6 => bringup::Block::Gpio6.base(),
        }
    }

    /// The block's size in bytes.
    ///
    /// `VERIFIED`: the CRU and the GRF sizes are the tree's
    /// (`RK29_CRU_SIZE = SZ_4K`, `RK29_GRF_SIZE = SZ_16K`); the always-on
    /// SRAM is 16 KiB (the tree's IO-map comment, "FEF00000 0 16K SRAM").
    pub const fn size(self) -> u32 {
        match self {
            Block::Cru => 0x0000_1000,
            Block::Grf => 0x0000_4000,
            Block::Timer0 => 0x0000_2000,
            Block::Sram | Block::SramLow => 0x0000_4000,
            Block::Gpio6 => bringup::Block::Gpio6.size(),
        }
    }
}

/// The window array of [`MmioBus`] is indexed by the block's discriminant.
///
/// This keeps the two in step: a block added in the middle of the enum
/// would otherwise silently address the wrong window.
const _: () = {
    assert!(Block::Cru as usize == 0);
    assert!(Block::Grf as usize == 1);
    assert!(Block::Timer0 as usize == 2);
    assert!(Block::Sram as usize == 3);
    assert!(Block::SramLow as usize == 4);
    assert!(Block::Gpio6 as usize == 5);
};

/// The register bus the loader entry writes through.
///
/// The seam exists so that the **sequence and the values** can be checked on
/// the host; the hardware implementation is [`MmioBus`].
pub trait Bus {
    /// Writes the 32-bit register at `block + offset`.
    fn write32(&mut self, block: Block, offset: u16, value: u32);

    /// Reads the 32-bit register at `block + offset`.
    fn read32(&mut self, block: Block, offset: u16) -> u32;
}

/// The real-hardware bus: one [`MmioWindow`] per block.
///
/// This is the module's only path to device memory.
#[derive(Debug)]
pub struct MmioBus {
    windows: [MmioWindow; 6],
}

impl MmioBus {
    /// # Safety
    ///
    /// The caller must be running on the TB-176FL with the APB window
    /// (physical `0x2000_0000`) and the always-on SRAM mapped — the address
    /// space this firmware runs in (no MMU) — and must not touch these
    /// blocks from anywhere else.
    ///
    /// The bases are the factory kernel's own: the CRU at `0x2000_0000`
    /// (`0xC091E7C4`), the GRF at `0x2000_8000` (the loader's literal) and
    /// timer 0 at `0x2003_8000` (`0xC091E854`). The sixth window is GPIO
    /// port 6 — the platform crate's own block, at `0x2003_E000` — and it is
    /// only ever **read** (the power key's level).
    #[allow(unsafe_code)]
    pub const unsafe fn new() -> Self {
        MmioBus {
            windows: [
                // SAFETY: the caller upholds the mapping precondition above;
                // the bases are the factory's own physical addresses.
                unsafe { MmioWindow::with_size(Block::Cru.base(), Block::Cru.size()) },
                unsafe { MmioWindow::with_size(Block::Grf.base(), Block::Grf.size()) },
                unsafe { MmioWindow::with_size(Block::Timer0.base(), Block::Timer0.size()) },
                unsafe { MmioWindow::with_size(Block::Sram.base(), Block::Sram.size()) },
                unsafe { MmioWindow::with_size(Block::SramLow.base(), Block::SramLow.size()) },
                unsafe { MmioWindow::with_size(Block::Gpio6.base(), Block::Gpio6.size()) },
            ],
        }
    }
}

impl Bus for MmioBus {
    fn write32(&mut self, block: Block, offset: u16, value: u32) {
        self.windows[block as usize].write32(offset, value);
    }

    fn read32(&mut self, block: Block, offset: u16) -> u32 {
        self.windows[block as usize].read32(offset)
    }
}

// ---------------------------------------------------------------------------
// The values
// ---------------------------------------------------------------------------

/// Offset of `GRF_OS_REG3` — the **boot-mode** register — inside the GRF.
///
/// The factory kernel writes the USB-boot mode here: `str r3, [r2, #-0xf23]`
/// with `r2 = 0xFED08FFF` (`0xC0442020`) — that is `0xFED080DC` = the GRF's
/// virtual base `0xFED08000` plus `0xDC`. The tree's `reset.c` names it:
/// `writel(boot_mode, RK29_GRF_BASE + 0xdc); // GRF_OS_REG3`.
/// `VERIFIED` (both sources agree, and the address is the GRF's, not the
/// CRU's).
pub const BOOT_MODE_OFFSET: u16 = 0xDC;

/// The boot mode that means **"boot from USB"** — the loader.
///
/// The factory kernel's USB-boot branch loads it into `r3` (`mov r3, #6` @
/// `0xC0441FB4`) and stores it at `BOOT_MODE_OFFSET`. `VERIFIED`.
pub const BOOT_MODE_USB: u32 = 6;

/// The **boot reason** written for the loader: `0x1888AAFF`.
///
/// The factory kernel's literal pool holds it at `0xC04422B0` and its
/// USB-boot branch stores it (`str r1, [r2]` @ `0xC0441FE0` with
/// `r2 = 0xFEF031CC`). `VERIFIED`.
pub const BOOT_REASON_MAGIC: u32 = 0x1888_AAFF;

/// Offset of the boot-reason word inside the always-on CPU SRAM.
///
/// `0x31CC` — the factory kernel's `reboot_reason` sits at virtual
/// `0xFEF031CC`, i.e. `0x1CC` past the SRAM's data window start
/// (`0xFEF03000`, tree `SRAM_DATA_OFFSET`). `VERIFIED`.
pub const BOOT_REASON_OFFSET: u16 = 0x31CC;

/// Offset of `CRU_SOFTRST0_CON` inside the CRU.
///
/// `VERIFIED`: the tree's `mach/cru.h` (`CRU_SOFTRST0_CON 0x6c`) and the
/// factory's own store (`str r2, [r3, #0x6c]` @ `0xC091E7F4`).
pub const CRU_SOFTRST0_OFFSET: u16 = 0x6C;

/// Offset of `CRU_SOFTRST1_CON` inside the CRU. `VERIFIED` (tree + factory).
pub const CRU_SOFTRST1_OFFSET: u16 = 0x70;

/// Offset of `CRU_SOFTRST2_CON` inside the CRU. `VERIFIED` (tree + factory).
pub const CRU_SOFTRST2_OFFSET: u16 = 0x74;

/// The value the factory writes into `CRU_SOFTRST2_CON` first.
///
/// `0x00019A00` — the factory's literal (`ldr r2, [pc, #0xd0]` @
/// `0xC091E7C0`). `VERIFIED`.
pub const CRU_SOFTRST2_FIRST: u32 = 0x0001_9A00;

/// The value the factory writes into `CRU_SOFTRST0_CON` to assert the reset.
///
/// `0xD9FDFDC0` — the factory's literal (`ldr r2, [pc, #0xa4]` @
/// `0xC091E7F0`). `VERIFIED`.
pub const CRU_SOFTRST0_ASSERT: u32 = 0xD9FD_FDC0;

/// The value that asserts **every** soft-reset bit of a register.
pub const CRU_SOFTRST_ALL: u32 = 0xFFFF_FFFF;

/// Offset of timer 0's **counter** register.
///
/// The factory parks the reboot reason there
/// (`str r1, [r2]` @ `0xC091E85C`). `VERIFIED`.
pub const TIMER0_COUNTER_OFFSET: u16 = 0x00;

/// Offset of timer 0's **clear** register.
///
/// The factory clears the counter through it before reloading it
/// (`str r3, [r2, #8]` @ `0xC091E858`). `VERIFIED`.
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

/// The delay the factory leaves between the reset steps, in loop iterations.
///
/// The factory's `LOOP(n * LOOPS_PER_USEC)` with `LOOPS_PER_USEC = 13`
/// compiles to a plain decrement loop: `mov r3, #0x82` (130 = 10 µs) and
/// `movw r3, #0x514` (1300 = 100 µs). `VERIFIED` (the immediates in the
/// factory's own code).
pub const DELAY_SHORT: u32 = 130;

/// The longer of the factory's two delays — 100 µs.
pub const DELAY_LONG: u32 = 1300;

/// The line the kernel prints on the console before it resets.
///
/// It is the last thing the owner sees of our kernel, and it says what the
/// next thing on the Mac should be.
pub const LOADER_ENTRY_BANNER: &str = "loader-reboot: entering the Rockchip loader (USB boot) ...";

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
pub const UART_TRIGGER: &[u8; 13] = b"reboot loader";

/// Matches [`UART_TRIGGER`] in a byte stream.
///
/// The matcher keeps the last [`UART_TRIGGER`] bytes and compares them, so
/// it costs no allocation and can be fed one byte at a time.
///
/// The trigger must be a **whole word**: the byte that follows it may not be
/// a word character (a letter, a digit or an underscore). `reboot loader`
/// matches; `reboot loaderx` does not. The byte that confirms the match is
/// the one *after* the word — the console's newline, usually — so a caller
/// that feeds a whole line at once gets its answer when the line ends.
#[derive(Debug)]
pub struct TriggerMatcher {
    window: [u8; UART_TRIGGER.len()],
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
    /// A matcher that has seen nothing yet.
    pub const fn new() -> Self {
        TriggerMatcher {
            window: [0; UART_TRIGGER.len()],
            filled: 0,
            candidate: false,
        }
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
        self.window[UART_TRIGGER.len() - 1] = byte.to_ascii_lowercase();
        if self.filled < UART_TRIGGER.len() {
            self.filled += 1;
        }
        self.candidate = self.filled == UART_TRIGGER.len() && self.window == *UART_TRIGGER;

        confirmed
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
        self.window = [0; UART_TRIGGER.len()];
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

/// Whether the command line asks for the loader.
///
/// The token is `reboot=loader`, and it has to be the **first** token of the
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
/// `adc_value = 0`, `adc_state = 0`, **`active_low = 1`**, `desc = "Power"`,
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
const POWER_KEY_PIN: GpioPin = GpioPin {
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
/// #0x82` = 130 = 10 µs, `movw r3, #0x514` = 1300 = 100 µs). `VERIFIED` for
/// the factory's loop; `INFERRED` for this one, because this kernel's delay
/// uses `core::hint::spin_loop()` and the SoC's clock was never measured —
/// so the real interval is somewhere around the nominal value, not exactly
/// it.
///
/// The interval exists so that the debounce window is a window in **time**
/// and not in "loop iterations": the watch loop is otherwise a tight spin,
/// and a count of samples taken in a tight spin is not a debounce at all.
pub const POWER_KEY_SAMPLE_INTERVAL_US: u32 = 10_000;

/// The factory's delay-loop calibration: **13** iterations per microsecond.
///
/// `LOOPS_PER_USEC 13` — the public RK29 tree's `mach/cru.h:306`, and the
/// factory's own delays use it. `VERIFIED` (the constant), `INFERRED` (that
/// it holds on this SoC — the CPU clock was never measured).
const LOOPS_PER_USEC: u32 = 13;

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
    let level = bus.read32(Block::Gpio6, GPIO_EXT_PORT_OFFSET);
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
// The sequence
// ---------------------------------------------------------------------------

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
    bus.write32(Block::SramLow, BOOT_REASON_OFFSET, BOOT_REASON_MAGIC);
}

/// Writes the boot mode — `6`, "boot from USB".
///
/// The factory kernel stores it at `GRF + 0xDC` (`0xC0442020`), the register
/// the ROM reads when it starts.
pub fn write_boot_mode(bus: &mut impl Bus) {
    bus.write32(Block::Grf, BOOT_MODE_OFFSET, BOOT_MODE_USB);
}

/// The factory's reset: the CRU's soft-reset registers, then the jump.
///
/// The order is the factory's own (`0xC091E7C0` onwards) and the tree's
/// `reset.c`:
///
/// 1. `CRU_SOFTRST2_CON` ← `0x00019A00` — the first, partial reset;
/// 2. `CRU_SOFTRST2_CON` ← `0xFFFFFFFF`, `CRU_SOFTRST1_CON` ← `0xFFFFFFFF`,
///    `CRU_SOFTRST0_CON` ← `0xD9FDFDC0` — everything asserted at once;
/// 3. `CRU_SOFTRST0_CON` ← `0`, `CRU_SOFTRST1_CON` ← `0`,
///    `CRU_SOFTRST2_CON` ← `0x00019A00`, then `CRU_SOFTRST2_CON` ← `0` —
///    the release;
/// 4. timer 0 carries the boot reason across the reset;
/// 5. the jump to the reset vector, which is the ROM's entry point.
///
/// `VERIFIED` — every write and every value is the factory kernel's own
/// (`0xC091E7C0`–`0xC091E85C`), and the factory's reset is what put the
/// board into the loader on 2026-11-08.
pub fn reset_soc(bus: &mut impl Bus) {
    // The reason is read **before** the reset, exactly as the factory does
    // (`ldr r1, [r2, r3]` @ `0xC091E768`): the always-on SRAM is not one of
    // the blocks the soft reset touches, so it could be read afterwards
    // too — but the factory reads it first, and so do we.
    let reason = bus.read32(Block::Sram, BOOT_REASON_OFFSET);

    // 1. The first, partial reset.
    bus.write32(Block::Cru, CRU_SOFTRST2_OFFSET, CRU_SOFTRST2_FIRST);
    data_sync_barrier();
    delay(DELAY_SHORT);

    // 2. Everything at once.
    bus.write32(Block::Cru, CRU_SOFTRST2_OFFSET, CRU_SOFTRST_ALL);
    bus.write32(Block::Cru, CRU_SOFTRST1_OFFSET, CRU_SOFTRST_ALL);
    bus.write32(Block::Cru, CRU_SOFTRST0_OFFSET, CRU_SOFTRST0_ASSERT);
    data_sync_barrier();
    delay(DELAY_LONG);

    // 3. The release.
    bus.write32(Block::Cru, CRU_SOFTRST0_OFFSET, 0);
    bus.write32(Block::Cru, CRU_SOFTRST1_OFFSET, 0);
    bus.write32(Block::Cru, CRU_SOFTRST2_OFFSET, CRU_SOFTRST2_FIRST);
    data_sync_barrier();
    delay(DELAY_SHORT);
    bus.write32(Block::Cru, CRU_SOFTRST2_OFFSET, 0);
    data_sync_barrier();
    delay(DELAY_SHORT);

    // 4. The boot reason goes across the reset in timer 0 — the factory's
    //    way (`if (reason) { timer0.clear = 0; timer0.counter = reason; }`).
    if reason != 0 {
        bus.write32(Block::Timer0, TIMER0_CLEAR_OFFSET, 0);
        bus.write32(Block::Timer0, TIMER0_COUNTER_OFFSET, reason);
    }
}

/// Everything the loader entry does, **except** the final jump.
///
/// The order is the factory's:
///
/// 1. the boot reason — "reboot into the loader";
/// 2. the boot mode — `6`, "boot from USB";
/// 3. the interrupts off, so nothing of ours runs while the SoC goes down;
/// 4. the reset — the CRU's soft-reset dance.
///
/// Split out from [`enter_loader_mode`] so that the host can check the
/// **sequence and the values** without the jump — the jump never returns, so
/// a test cannot run past it.
pub fn prepare_loader_entry(bus: &mut impl Bus) {
    write_boot_reason(bus);
    write_boot_mode(bus);
    disable_interrupts();
    reset_soc(bus);
}

/// Puts the book into the Rockchip **LOADER** mode.
///
/// [`prepare_loader_entry`] and then the jump to the reset vector, which is
/// the ROM's entry point — the ROM then starts the loader's USB function
/// instead of the NAND.
///
/// **This function does not return.** On the host (where the tests run) the
/// jump has no meaning and panics; that is why the sequence itself lives in
/// [`prepare_loader_entry`].
///
/// # Safety of the call
///
/// The caller must be on the TB-176FL, with the CRU, the GRF and the
/// always-on SRAM mapped (they always are — this firmware runs without an
/// MMU). The reset ends the kernel: nothing after this call runs.
pub fn enter_loader_mode(bus: &mut impl Bus) -> ! {
    prepare_loader_entry(bus);
    jump_to_reset_vector()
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

/// Jumps to the reset vector — the ROM's entry point.
///
/// The factory's last act before the jump (`0xC091E76C`–`0xC091E888`) is
/// this block, instruction for instruction:
///
/// ```text
/// mrc p15, 0, r3, c1, c0, 0    @ read the control register
/// bic r3, r3, #(1 << 0)        @ disable the MMU
/// bic r3, r3, #(1 << 13)       @ set vector to 0x00000000
/// bic r3, r3, #(1 << 12)       @ disable the I-cache
/// bic r3, r3, #(1 << 2)        @ disable the D-cache
/// bic r3, r3, #(1 << 11)       @ disable branch prediction
/// bic r3, r3, #(1 << 28)       @ disable TEX remap
/// mcr p15, 0, r3, c1, c0, 0    @ write it back
/// mcr p15, 0, r0, c8, c7, 0    @ invalidate the whole TLB
/// mcr p15, 0, r0, c7, c5, 6    @ invalidate the BTC
/// mov pc, #0                   @ and go
/// ```
///
/// The MMU bit matters: with the MMU **on**, the vector base is `VBAR`, and
/// a jump to address zero would land in the wrong place. Disabling the MMU
/// puts the vector base back at `0x00000000` on ARMv7-A — the ROM's entry
/// point — whatever this kernel did with `VBAR`.
///
/// This is the one place where the kernel leaves Rust's control flow: it is
/// not a memory access (the CPU fetches the vector itself), and it never
/// returns.
pub fn jump_to_reset_vector() -> ! {
    #[cfg(target_arch = "arm")]
    {
        // Read the control register.
        let mut sctlr: u32;
        // SAFETY: `mrc` only reads CP15; it touches no memory and cannot
        // fault.
        unsafe {
            core::arch::asm!("mrc p15, 0, {0}, c1, c0, 0", out(reg) sctlr);
        }
        // Clear the MMU (bit 0), the vector base (bit 13), the I-cache
        // (bit 12), the D-cache (bit 2), branch prediction (bit 11) and the
        // TEX remap (bit 28) — the factory's bits, one for one.
        sctlr &= !((1 << 0) | (1 << 13) | (1 << 12) | (1 << 2) | (1 << 11) | (1 << 28));
        // SAFETY: `mcr` only writes CP15; it touches no memory and cannot
        // fault.
        unsafe {
            core::arch::asm!("mcr p15, 0, {0}, c1, c0, 0", in(reg) sctlr);
        }

        let zero: u32 = 0;
        // SAFETY: the block invalidates the TLB and the branch target
        // cache, orders the writes, and leaves through the program counter;
        // it reads no memory, it cannot fault, and it never returns.
        unsafe {
            core::arch::asm!(
                "mcr p15, 0, {0}, c8, c7, 0",
                "mcr p15, 0, {0}, c7, c5, 6",
                "dsb",
                "isb",
                "mov pc, #0",
                in(reg) zero,
                options(noreturn, nostack),
            );
        }
    }
    #[cfg(not(target_arch = "arm"))]
    {
        // The host has no reset vector to jump to. The tests call the
        // sequence and look at the writes.
        panic!("jump_to_reset_vector is only meaningful on the board");
    }
}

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
/// (`mov r3, #0x82` / `movw r3, #0x514`; `subs r3, r3, #1`; `bne`).
fn delay(iterations: u32) {
    for _ in 0..iterations {
        core::hint::spin_loop();
    }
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
