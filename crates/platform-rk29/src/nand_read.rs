//! A **read-only** driver for the board's NAND controller (NANDC).
//!
//! This module models the controller the way the factory's own driver uses
//! it, and nothing more. It is the second half of `Q-002`: the controller's
//! window was already known (`E-160`, `E-165`), but its *command set* was not
//! — and the reason turned out to be worth recording:
//!
//! * The **base and the window are `VERIFIED` from the factory kernel's own
//!   iomap table** — row 19 of `rk29_io_desc` (file `0x1EA38`) maps virtual
//!   `0xFEC00000` to physical **`0x10500000`**, size `0x4000`. The row
//!   encoding is confirmed by row 7 (file `0x1E978`), which maps virtual
//!   `0xFED60000` to physical `0x20060000` — the board's **UART1**, the
//!   console (`E-223`). See `research/unknown-aspects-wave2/NAND-CONTROLLER.md`
//!   §1.
//! * The **command set is `VERIFIED` in the Rockchip USB loader's driver**,
//!   which drives the same controller in the same window from a different
//!   binary (`E-165`, `E-166`, `E-173`). It is **not** in the factory kernel:
//!   the low-level NAND driver is a *loadable module* (`rk29xxnand_ko`), so
//!   the kernel image holds only the MTD shim.
//! * The **ECC step is not established** — the code that performs it is in
//!   that same module, which we do not hold. This driver therefore returns
//!   the **raw page** and says so.
//!
//! # What the controller actually takes
//!
//! The single most important fact about this controller, and the one that
//! makes it unlike a plain NAND controller: **the command byte never reaches
//! a register**. The driver keeps it in *its own* structure
//! (`strb r0, [r1, #0x12]`, loader file `0x2118`) and hands the hardware a
//! **flags word** at `NANDC+0x00C` that it composes *from* that byte
//! (loader file `0x2120`…`0x21B0`). So the "command" this module models is
//! a [`NandCommand`] — a byte in the driver's space — plus the resulting
//! **flags word** in the controller's space.
//!
//! # Scope: reads only
//!
//! ADR 0009 forbids a write to an unverified MMIO address. The *erase* and
//! *program* command codes exist in the factory's set and are modelled here
//! for the record ([`NandCommand::ErasePhase1`], [`NandCommand::ErasePhase2`]),
//! but **no function in this module can issue them**: the command-issuing
//! step is private to [`NandReader::read_page`], which only ever issues the
//! row and column commands of a read.
//!
//! # The address layout
//!
//! Not a standard NAND row/column split. The factory packs the address into
//! **two 16-bit latches** (`+0x130` and `+0x150`); the column is the low
//! byte of the column value **shifted left by one** and OR'd into a flags
//! base, and the row is a **16-bit** value in its own latch (loader
//! `FlashBoot` file `0x8540`…`0x85B8`).

extern crate alloc;

use alloc::vec::Vec;

/// The controller's register offsets, as the factory's driver uses them.
///
/// `VERIFIED` for the loader's driver (`E-173`); the same window is
/// `VERIFIED` for this board from the factory kernel's own iomap row
/// (§1 of the research note).
pub mod regs {
    /// The control word: bits [7:0] a one-hot chip select (`1 << N`), bits
    /// [15:8] a separate field preserved across a low-byte write, bit 12 a
    /// chip-type flag (clear = 8-bit bus, which is this board's).
    ///
    /// This is **not** the command register (loader files `0x6138`, `0x6150`,
    /// `0x6264`).
    pub const CONTROL: u16 = 0x000;

    /// The FMWAIT / timing register — `"AccessTime = %d ns , CycleTiming =
    /// %d ns FMWAIT @0x%x"` (loader file `0x20BC`).
    ///
    /// The factory writes it from its timing builder (`0x30C0`), whose value
    /// depends on the detected geometry; this module does **not** write it.
    pub const FMWAIT: u16 = 0x004;

    /// The issue register — written with `1` when a command is issued
    /// (loader file `0x2114`).
    pub const ISSUE: u16 = 0x008;

    /// The **flags word** the driver composes from the command byte
    /// (loader files `0x2120` and `0x21B0`).
    pub const FLAGS: u16 = 0x00C;

    /// The status register read for a chip whose type is **not** 2:
    /// bit 0 = done, bit 2 = error (loader file `0x36C8`).
    pub const STATUS_TYPE3: u16 = 0x020;

    /// The status register read for a chip of **type 2**
    /// (loader file `0x36C4`).
    pub const STATUS_TYPE2: u16 = 0x0D0;

    /// The **column** address latch (loader files `0x6198`, `0x7058`).
    pub const COLUMN_LATCH: u16 = 0x130;

    /// The **row** address latch (loader files `0x619C`, `0x705C`).
    pub const ROW_LATCH: u16 = 0x150;

    /// The version / retry-counter field (loader file `0x6274`).
    pub const VERSION: u16 = 0x160;
}

/// The value the factory writes to [`regs::ISSUE`] to issue a command.
///
/// `VERIFIED`: the dispatch builds the word `0 | 1` and stores it at
/// `NANDC+0x08` (loader files `0x20F4`…`0x2114`).
pub const ISSUE_TRIGGER: u32 = 1;

/// The controller's **command codes**.
///
/// These are the **controller's** codes, **not** raw NAND opcodes: the driver
/// never speaks NAND directly, the controller generates the NAND-level
/// sequence itself. `0x00`/`0x10` coincide with standard NAND READ/PROGRAM,
/// but `0x08`, `0x0E`, `0x18`, `0x28` and `0x3C` do not, and **no
/// translation table exists in any binary we hold** (`E-167`).
///
/// `VERIFIED` from the Rockchip loader's dispatch (loader files
/// `0x20F0`…`0x21B4`, `0x273C`…`0x27C0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NandCommand {
    /// `0x00` — the dispatch's default entry. The factory does not issue
    /// this as a NAND command; it is what an unrecognised code falls back to.
    Default,
    /// `0x08` — the **column** address command for a chip of *type 2*.
    ColumnType2,
    /// `0x0E` — the **row** address command for a chip of *type 2*.
    RowType2,
    /// `0x10` — the **column** address command for a chip of the default
    /// type.
    Column,
    /// `0x18` — the **row** address command for a chip of the default type.
    Row,
    /// `0x28` — erase, phase 1.
    ///
    /// **Modelled, never issued**: this module has no write path.
    ErasePhase1,
    /// `0x3C` — erase, phase 2.
    ///
    /// **Modelled, never issued**: this module has no write path.
    ErasePhase2,
}

impl NandCommand {
    /// The command byte the driver stores in its own structure.
    pub const fn code(self) -> u8 {
        match self {
            Self::Default => 0x00,
            Self::ColumnType2 => 0x08,
            Self::RowType2 => 0x0E,
            Self::Column => 0x10,
            Self::Row => 0x18,
            Self::ErasePhase1 => 0x28,
            Self::ErasePhase2 => 0x3C,
        }
    }
}

/// The chip type the factory's driver selects its command pair by.
///
/// `chip->status == 2` picks the **type-2** pair (`0x0E` row, `0x08`
/// column); anything else picks the default pair (`0x18` row, `0x10`
/// column). The value is a **runtime-detected** property of the chip
/// (`E-168`), so which pair *this* board's Micron part uses is `UNKNOWN`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChipType {
    /// Type 2 — row `0x0E`, column `0x08`.
    Type2,
    /// The default type — row `0x18`, column `0x10`.
    Default,
}

impl ChipType {
    /// The **row** address command for this chip type.
    pub const fn row_command(self) -> NandCommand {
        match self {
            Self::Type2 => NandCommand::RowType2,
            Self::Default => NandCommand::Row,
        }
    }

    /// The **column** address command for this chip type.
    pub const fn column_command(self) -> NandCommand {
        match self {
            Self::Type2 => NandCommand::ColumnType2,
            Self::Default => NandCommand::Column,
        }
    }

    /// The status register this chip type's status is read from.
    ///
    /// `VERIFIED`: the driver reads `+0x0D0` for type 2 and `+0x020`
    /// otherwise (loader file `0x36C4`/`0x36C8`).
    pub const fn status_reg(self) -> u16 {
        match self {
            Self::Type2 => regs::STATUS_TYPE2,
            Self::Default => regs::STATUS_TYPE3,
        }
    }
}

/// The chip's **status word** — the first word of the factory's per-chip
/// descriptor — and everything the driver derives from it.
///
/// The factory branches on this word in three different places, and each
/// branch selects something different:
///
/// | status | command pair | status register | column latch | flags word |
/// |---|---|---|---|---|
/// | `0`, `1` | default | `+0x020` | `+0x150` | written back **untouched** |
/// | `2` | type 2 (`0x0E`/`0x08`) | `+0x0D0` | `+0x150` | composed, bit 13 only |
/// | `3` | default | `+0x020` | **`+0x130`** | composed, default rules |
/// | `>= 4` | default | `+0x020` | `+0x150` | composed, default rules |
///
/// The value itself is a **runtime-detected** property of the chip, so which
/// class the fitted Micron part belongs to is `UNKNOWN` (`E-168`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChipProfile {
    status: u32,
}

impl ChipProfile {
    /// The profile of a chip whose status word is `status`.
    pub const fn new(status: u32) -> Self {
        Self { status }
    }

    /// The chip's status word, as the factory reads it.
    pub const fn status(self) -> u32 {
        self.status
    }

    /// The command pair this chip uses.
    ///
    /// `VERIFIED`: `chip->status == 2` selects the type-2 pair, anything
    /// else the default one (loader file `0x212C`, `E-167`).
    pub const fn chip_type(self) -> ChipType {
        if self.status == 2 {
            ChipType::Type2
        } else {
            ChipType::Default
        }
    }

    /// The **row** address command for this chip.
    pub const fn row_command(self) -> NandCommand {
        self.chip_type().row_command()
    }

    /// The **column** address command for this chip.
    pub const fn column_command(self) -> NandCommand {
        self.chip_type().column_command()
    }

    /// The status register this chip's status is read from.
    pub const fn status_reg(self) -> u16 {
        self.chip_type().status_reg()
    }

    /// The latch the **column** address is written to.
    ///
    /// `VERIFIED`: the factory writes the column word to `+0x130` when the
    /// chip's status word is `3`, and to `+0x150` otherwise
    /// (loader `FlashBoot` file `0x85B0`/`0x85B4`).
    pub const fn column_latch(self) -> u16 {
        if self.status == 3 {
            regs::COLUMN_LATCH
        } else {
            regs::ROW_LATCH
        }
    }

    /// Whether the factory composes the flags word at all.
    ///
    /// `VERIFIED`: for a chip whose status word is below `3` the dispatch
    /// skips the whole composition and writes the word back exactly as it
    /// read it — bit 0 included (loader file `0x2134`, `blo 0x21AC`).
    pub const fn composes_flags(self) -> bool {
        self.status >= 2
    }

    /// The access time the factory's dispatch pairs with `command`, in
    /// nanoseconds (`E-166`).
    ///
    /// `VERIFIED` from the access-time dispatch (loader file
    /// `0x273C`…`0x27C0`): the two **row** commands share one constant that
    /// depends on the chip — `1076` ns for a chip of type 2, `1070` ns
    /// otherwise.
    pub const fn access_time_ns(self, command: NandCommand) -> u32 {
        match command {
            NandCommand::Default => 1028,
            NandCommand::ColumnType2 => 1056,
            NandCommand::RowType2 => self.row_access_time_ns(),
            NandCommand::Column => 1056,
            NandCommand::Row => self.row_access_time_ns(),
            NandCommand::ErasePhase1 => 1098,
            NandCommand::ErasePhase2 => 1133,
        }
    }

    /// The access time of the two row commands, which is the only one the
    /// factory makes chip-dependent.
    const fn row_access_time_ns(self) -> u32 {
        match self.chip_type() {
            ChipType::Type2 => 1076,
            ChipType::Default => 1070,
        }
    }
}

/// Bit 0 of the flags word — set on every command the factory issues
/// (loader file `0x21A4`).
pub const FLAG_ISSUE: u32 = 0x0001;

/// Bit 4 of the flags word — the **phase** bit.
///
/// **Set** for `0x18` and `0x3C`, **cleared** for `0x10` and `0x28`
/// (loader files `0x2150`, `0x2160`, `0x2170`, `0x2180`). For `0x00`,
/// `0x08` and `0x0E` it is **not modified** and so inherits the register's
/// previous value — `UNKNOWN`, and this module never relies on it.
pub const FLAG_PHASE: u32 = 0x0010;

/// Bit 13 of the flags word (`0x2000`) — the driver clears it for the
/// type-2 column command `0x08` and sets it otherwise
/// (loader files `0x2194`, `0x2198`).
pub const FLAG_COLUMN: u32 = 0x2000;

/// Bit 18 of the flags word (`0x40000`) — set for the erase commands
/// `0x28`/`0x3C` (loader files `0x2140`, `0x21C0`).
pub const FLAG_ERASE: u32 = 0x4_0000;

/// The flags base the factory ORs into the **column** address word.
///
/// `VERIFIED`: the address writer loads the literal `0x000AED4` from its
/// pool (loader `FlashBoot` file `0x92CC`, read at `0x8588`) and ORs it
/// with the shifted column (`0x85AC`). It contains bit 13 — the same bit
/// the flags word calls "column" — so the constant and the flags word share
/// a bit layout.
pub const COLUMN_FLAGS_BASE: u32 = 0x0000_AED4;

/// The status bit that means **done** (loader file `0x36E0`).
pub const STATUS_DONE: u32 = 0x0001;

/// The status bit that means **error** (loader file `0x36E8`).
pub const STATUS_ERROR: u32 = 0x0004;

/// The chip select mask for the controller's control word: bit 0 set.
///
/// `VERIFIED` from the reference tree's `FMCTL` (`FMCTL |= 0x1 << chip`) and
/// from the loader's chip-select writer. The board uses **one** chip
/// (`nand_scan(mtd, 1)` in the public tree).
pub const CHIP_SELECT_0: u32 = 0x0001;

/// The address of one page in the NAND's own space.
///
/// The factory addresses the chip by a **row** (a 16-bit value, loader
/// `FlashBoot` file `0x8554`) and a **column** (its low byte, shifted left
/// by one, file `0x85A0`). Both are packed by the driver, so this type
/// carries the driver's *inputs*, not a standard NAND row/column split.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageAddress {
    /// The row value — 16 bits, as the factory writes it.
    pub row: u16,
    /// The column value — the factory uses its low byte only.
    pub column: u8,
}

impl PageAddress {
    /// The address of the page at `row` and `column`.
    pub const fn new(row: u16, column: u8) -> Self {
        Self { row, column }
    }
}

/// A raw page read out of the chip, **before** any ECC correction.
///
/// The ECC step is **not implemented** here: the code that performs it lives
/// in the loadable module `rk29xxnand_ko`, which is not in the recovered
/// kernel image and not in any capture we hold
/// (`research/unknown-aspects-wave2/NAND-CONTROLLER.md` §6). The live kernel
/// reports `EccBits = 18` (`E-187`) while the loader's table says 24
/// (`E-146`); the kernel is what programs the chip, so 18 is the board's
/// operating point, but the scheme itself is `UNKNOWN`.
///
/// What the controller hands back is therefore the **raw** bytes, and a
/// caller must not treat them as corrected data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawPage {
    /// The bytes the controller returned.
    pub data: Vec<u8>,
    /// The status word the controller reported for the transfer.
    pub status: u32,
}

/// The seam the driver runs against.
///
/// The same shape as the EBC seam in the `ebc` module and the aperture port
/// in the `dspram` module: the driver core owns the *sequence*, the
/// implementor owns the *bus*, so the exact register traffic can be asserted
/// on the host against a fake controller.
pub trait NandHal {
    /// The error the port reports.
    type Error;

    /// Reads the 32-bit register at `offset` (from [`regs`]).
    fn read_reg(&mut self, offset: u16) -> Result<u32, Self::Error>;

    /// Writes the 32-bit register at `offset` (from [`regs`]).
    fn write_reg(&mut self, offset: u16, value: u32) -> Result<(), Self::Error>;

    /// Reads `len` bytes of page data that the controller has made
    /// available.
    ///
    /// The controller's own buffer is where the data lands; the factory's
    /// driver copies it out from there (loader file `0x3C9C`). The exact
    /// buffer layout is a property of the *driver*, not something this
    /// module can quote as the controller's register map, so it is the port's
    /// business where the bytes come from.
    fn read_data(&mut self, len: usize) -> Result<Vec<u8>, Self::Error>;
}

/// The read-only driver core.
///
/// Programs the controller exactly as the factory's driver does, through
/// [`NandHal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NandReader {
    profile: ChipProfile,
}

impl NandReader {
    /// Creates a reader for a chip with the given profile.
    pub const fn new(profile: ChipProfile) -> Self {
        Self { profile }
    }

    /// The chip profile this reader is configured for.
    pub const fn chip_profile(&self) -> ChipProfile {
        self.profile
    }

    /// The **row** address command this reader issues.
    pub const fn row_command(&self) -> NandCommand {
        self.profile.row_command()
    }

    /// The **column** address command this reader issues.
    pub const fn column_command(&self) -> NandCommand {
        self.profile.column_command()
    }

    /// The **flags word** the factory's driver composes for `command` from
    /// the current contents of the flags register.
    ///
    /// This is the heart of the controller's protocol: the command byte
    /// never reaches a register, only the bits it implies do
    /// (loader file `0x2120`…`0x21B0`).
    ///
    /// * a chip whose status word is below `2` gets the word back
    ///   **untouched** — the factory skips the composition entirely;
    /// * bit 0 is set on every command the factory composes;
    /// * bit 4 (the phase bit) is **set** for `0x18`/`0x3C` and **cleared**
    ///   for `0x10`/`0x28`;
    /// * bit 13 is **cleared** for the type-2 column command `0x08`;
    /// * bit 18 is **set** for the erase commands `0x28`/`0x3C`.
    ///
    /// For `0x00`, `0x08` and `0x0E` the phase bit is left **as it was** —
    /// the factory does not touch it, and this function preserves it too.
    pub fn compose_flags(&self, current: u32, command: NandCommand) -> u32 {
        if !self.profile.composes_flags() {
            return current;
        }
        let mut flags = current;
        match self.profile.chip_type() {
            ChipType::Type2 => {
                // The type-2 path is a different branch of the factory's
                // dispatch (loader file `0x218C`): it only touches bit 13.
                if command == NandCommand::ColumnType2 {
                    flags &= !FLAG_COLUMN;
                } else {
                    flags |= FLAG_COLUMN;
                }
            }
            ChipType::Default => {
                flags &= !FLAG_ERASE;
                match command {
                    NandCommand::Column => flags &= !FLAG_PHASE,
                    NandCommand::Row => flags |= FLAG_PHASE,
                    NandCommand::ErasePhase1 => {
                        flags &= !FLAG_PHASE;
                        flags |= FLAG_ERASE;
                    }
                    NandCommand::ErasePhase2 => {
                        flags |= FLAG_PHASE;
                        flags |= FLAG_ERASE;
                    }
                    _ => {}
                }
            }
        }
        flags | FLAG_ISSUE
    }

    /// Issues `command`: reads the current flags word, composes the new one
    /// from the command byte, writes it back, and sets the issue register.
    ///
    /// This is the factory's `nand_write_cmd()` (loader file `0x20F0`):
    /// the command byte itself is kept in the *driver's* structure and never
    /// reaches the controller.
    ///
    /// Private on purpose: only the read path may issue a command, so the
    /// erase codes are unreachable from outside this module.
    fn issue<H: NandHal>(&self, hal: &mut H, command: NandCommand) -> Result<(), H::Error> {
        let current = hal.read_reg(regs::FLAGS)?;
        let flags = self.compose_flags(current, command);
        hal.write_reg(regs::FLAGS, flags)?;
        hal.write_reg(regs::ISSUE, ISSUE_TRIGGER)
    }

    /// Programs the **row** address into the row latch.
    ///
    /// The factory writes the row as a **16-bit** value (loader `FlashBoot`
    /// file `0x8554`/`0x8570`), optionally OR'd with `0xC0000000` when its
    /// geometry check passes (`0x8568`) — a condition this module does not
    /// model.
    fn program_row<H: NandHal>(&self, hal: &mut H, row: u16) -> Result<(), H::Error> {
        hal.write_reg(regs::ROW_LATCH, u32::from(row))
    }

    /// Programs the **column** address into the column latch.
    ///
    /// The factory packs the column as `flags | ((column & 0xff) << 1)`
    /// (loader `FlashBoot` file `0x85A0`…`0x85B4`) — the column is shifted
    /// **left by one**, not used as a byte count. The factory masks the low
    /// byte of a wider value (`and r0, r5, #0xff`, file `0x85A0`), which is
    /// why [`PageAddress::column`] is a byte in the first place.
    fn program_column<H: NandHal>(&self, hal: &mut H, column: u8) -> Result<(), H::Error> {
        let word = COLUMN_FLAGS_BASE | (u32::from(column) << 1);
        hal.write_reg(self.profile.column_latch(), word)
    }

    /// Reads the controller's status word for this chip.
    fn read_status<H: NandHal>(&self, hal: &mut H) -> Result<u32, H::Error> {
        hal.read_reg(self.profile.status_reg())
    }

    /// Reads one page out of the chip, **raw** (no ECC correction).
    ///
    /// The sequence is the factory's own (loader file `0x43C8`…`0x4444`):
    ///
    /// 1. the **row** command, chosen by the chip type;
    /// 2. the row address, into the row latch;
    /// 3. the **column** command, chosen by the chip type;
    /// 4. the column address, into the column latch;
    /// 5. the status word;
    /// 6. the data burst, `page_bytes` long.
    ///
    /// (The factory interleaves the controller's cache setup and its ready
    /// wait between these steps; both are the port's business here.)
    ///
    /// Returns `None` when the controller reports an **error** in the status
    /// word. The error bit is the one the factory tests
    /// (loader file `0x36E8`).
    pub fn read_page<H: NandHal>(
        &self,
        hal: &mut H,
        address: PageAddress,
        page_bytes: usize,
    ) -> Result<Option<RawPage>, H::Error> {
        self.issue(hal, self.row_command())?;
        self.program_row(hal, address.row)?;
        self.issue(hal, self.column_command())?;
        self.program_column(hal, address.column)?;

        let status = self.read_status(hal)?;
        if status & STATUS_ERROR != 0 {
            return Ok(None);
        }

        let data = hal.read_data(page_bytes)?;
        Ok(Some(RawPage { data, status }))
    }
}

/// A [`NandHal`] that always fails — for callers that want a driver they
/// cannot accidentally drive.
///
/// Nothing in this crate wires this up to hardware; it exists so that a
/// `NandReader` can be held without a bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NeverAvailable;

/// The error a [`NeverAvailable`] port reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoBus;

impl NandHal for NeverAvailable {
    type Error = NoBus;

    fn read_reg(&mut self, _offset: u16) -> Result<u32, Self::Error> {
        Err(NoBus)
    }

    fn write_reg(&mut self, _offset: u16, _value: u32) -> Result<(), Self::Error> {
        Err(NoBus)
    }

    fn read_data(&mut self, _len: usize) -> Result<Vec<u8>, Self::Error> {
        Err(NoBus)
    }
}
