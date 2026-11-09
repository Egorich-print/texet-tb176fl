//! The board's **handover contract**, in Vivanta's shape.
//!
//! ADR 0013 (phase 1) asks for exactly this: *"the memory map, the MMIO
//! regions and the interrupt controller of this board, each entry citing the
//! evidence ID it was measured from. That table is the source of truth for
//! both repositories: Vivanta's `platform-*` crates consume it, and this
//! repository keeps the measurements behind it."*
//!
//! This module **is** that table. The types below repeat Vivanta's contract
//! field for field, so the table can be handed to Vivanta as it stands; the
//! values are this board's, and every one of them says where it came from.
//!
//! # Where the form comes from
//!
//! Vivanta, `vivanta-boot/boot-info/src/lib.rs` (with `mmap.rs`, `mmio.rs`
//! and `interrupts.rs` beside it), at revision
//! **`9fa670329793de30ca066f842c542971cbe232fe`** — *"feat(boot): the portable
//! base is a supported ARMv7-A build target (ADR-036)"*. Vivanta's
//! `boot_common` re-exports the same types, so the contract is the same
//! object under two names.
//!
//! The one addition to Vivanta's shape is [`MemoryMap::from_regions`]: a
//! board's table is a **compile-time constant**, and Vivanta builds its map
//! at run time from a device tree, so it never needed a const constructor.
//! Every field name, every enum variant and every accessor name is
//! Vivanta's own.
//!
//! # What the labels mean
//!
//! Every entry below carries the **evidence ID** it was measured from and
//! the **confidence** label that ID carries in `research/EVIDENCE-INDEX.md`:
//! `VERIFIED`, `CORROBORATED`, `INFERRED`, `UNKNOWN`, `BLOCKED_HARDWARE`.
//! The same table, in prose, is `docs/board/HANDOVER-TABLE.md`.
//!
//! # The one thing this board does not have
//!
//! **The interrupt controller is not described here, because it was never
//! measured.** The board plainly has one — the live IRQ table names its
//! peripherals' interrupts (`E-181`) and the boot log prints `NR_IRQS:388`
//! (`E-178`) — but no measurement on this board ever produced the GIC's
//! distributor base. ADR 0009 (*"refuse to fabricate RK2918 MMIO
//! addresses"*) forbids inventing one, so [`HANDOVER`] carries
//! `interrupt_controller: None` and says so. The tree's figure is recorded
//! in `docs/board/HANDOVER-TABLE.md` §3 as **tree-only** and is deliberately
//! **not** in the table.
//!
//! # Addresses are physical
//!
//! Every address here is the **physical** address the board itself reports.
//! The RK29 SDK has **no device tree** (`E-144`; the magic `0xD00DFEED`
//! occurs zero times in the 162 MB package), so the board's wiring is
//! compiled into the factory kernel, and the running kernel's own
//! `/proc/iomem` is the board's statement of where its windows are. The
//! *virtual* aliases the SDK tree uses for the same blocks (`0xFED08000`
//! for the GRF, `0xFEA12E00` for the GIC distributor) are **not** in this
//! table: they are aliases, not addresses, and only one of the two is
//! even from the RK2918 tree, which `E-002b` has already downgraded to
//! *"RK2918-flavoured evidence"* for a board that is really an RK2906.

/// The maximum number of memory regions a [`MemoryMap`] holds — Vivanta's
/// own limit (`vivanta-boot/boot-info/src/mmap.rs:1`).
pub const MAX_REGIONS: usize = 16;

// ---------------------------------------------------------------------------
// The contract types — Vivanta's form, field for field
// ---------------------------------------------------------------------------

/// What a memory region is for — Vivanta's enum, variant for variant
/// (`vivanta-boot/boot-info/src/mmap.rs:4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryRegionKind {
    /// Memory the kernel may use.
    Usable,
    /// Memory that is claimed but not usable.
    Reserved,
    /// The kernel's own image.
    KernelImage,
    /// Memory the bootloader gave up.
    BootloaderReclaimable,
    /// Memory owned by a device.
    DeviceMemory,
    /// A framebuffer window.
    Framebuffer,
    /// A memory-mapped I/O window.
    Mmio,
}

impl MemoryRegionKind {
    /// Whether the region is free for the kernel to use.
    pub fn is_usable(self) -> bool {
        matches!(self, MemoryRegionKind::Usable)
    }
}

/// One memory region — Vivanta's struct (`vivanta-boot/boot-info/src/mmap.rs:15`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryRegion {
    /// The first byte of the region.
    pub start: u64,
    /// The region's length in bytes.
    pub size: u64,
    /// What the region is for.
    pub kind: MemoryRegionKind,
}

/// The board's memory map — Vivanta's struct (`vivanta-boot/boot-info/src/mmap.rs:28`).
#[derive(Debug, Clone)]
pub struct MemoryMap {
    regions: [MemoryRegion; MAX_REGIONS],
    count: usize,
}

impl MemoryMap {
    /// An empty map.
    pub const fn new() -> Self {
        const EMPTY: MemoryRegion = MemoryRegion {
            start: 0,
            size: 0,
            kind: MemoryRegionKind::Reserved,
        };
        MemoryMap {
            regions: [EMPTY; MAX_REGIONS],
            count: 0,
        }
    }

    /// A map holding the first `MAX_REGIONS` entries of `regions`.
    ///
    /// **The one addition to Vivanta's shape.** A board's table is a
    /// compile-time constant, so it has to be constructible inside a `static`
    /// initializer; Vivanta builds its map at run time from a device tree
    /// and never needed this. Entries past [`MAX_REGIONS`] are dropped, the
    /// same way [`MemoryMap::push`] drops them.
    pub const fn from_regions(regions: &[MemoryRegion]) -> Self {
        let mut map = MemoryMap::new();
        let mut i = 0;
        while i < regions.len() && map.count < MAX_REGIONS {
            map.regions[i] = regions[i];
            map.count += 1;
            i += 1;
        }
        map
    }

    /// Append one region, if there is room for it.
    pub fn push(&mut self, r: MemoryRegion) {
        if self.count < MAX_REGIONS {
            self.regions[self.count] = r;
            self.count += 1;
        }
    }

    /// The regions, in the order they were added.
    pub fn regions(&self) -> &[MemoryRegion] {
        &self.regions[..self.count]
    }
}

impl Default for MemoryMap {
    fn default() -> Self {
        MemoryMap::new()
    }
}

/// Vivanta's alias for [`MemoryRegionKind`] (`vivanta-boot/boot-info/src/mmap.rs:58`).
pub type RegionType = MemoryRegionKind;

/// Who may touch an MMIO window — Vivanta's enum
/// (`vivanta-boot/boot-info/src/mmio.rs:2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MmioKind {
    /// Kernel-only.
    Device,
    /// Reachable from user space.
    UserDevice,
}

impl MmioKind {
    /// Whether user space may touch the window.
    pub fn is_user_accessible(self) -> bool {
        matches!(self, MmioKind::UserDevice)
    }
}

/// One MMIO window — Vivanta's struct (`vivanta-boot/boot-info/src/mmio.rs:14`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MmioRegion {
    /// The window's first byte.
    pub base: u64,
    /// The window's length in bytes.
    pub size: u64,
    /// Who may touch it.
    pub kind: MmioKind,
}

/// The interrupt controller — Vivanta's struct
/// (`vivanta-boot/boot-info/src/interrupts.rs:2`).
///
/// **This board has no measured instance of it**; see the module docs. The
/// type is here because the contract has the field, not because the board
/// can fill it in.
#[derive(Debug, Clone, Copy)]
pub struct InterruptControllerInfo {
    /// The `compatible` string the controller answers to.
    pub compatible: &'static str,
    /// The distributor's base address.
    pub distributor_base: u64,
    /// The distributor's length.
    pub distributor_size: u64,
    /// The redistributor's base address, if the controller has one.
    pub redistributor_base: Option<u64>,
    /// The redistributor's length, if the controller has one.
    pub redistributor_size: Option<u64>,
}

/// What a bootloader hands a kernel — Vivanta's struct
/// (`vivanta-boot/boot-info/src/lib.rs:12`).
#[derive(Debug)]
#[repr(C)]
pub struct BootInfo {
    /// The memory map.
    pub memory_map: &'static MemoryMap,
    /// The MMIO windows.
    pub mmio_regions: &'static [MmioRegion],
    /// The interrupt controller, if it was measured.
    pub interrupt_controller: Option<InterruptControllerInfo>,
    /// How many CPUs the board has.
    pub cpu_count: usize,
    /// The device tree's address, if the board has one.
    pub dtb: Option<usize>,
}

// ---------------------------------------------------------------------------
// The memory map — this board's RAM windows
// ---------------------------------------------------------------------------

/// The board's **System RAM** — 190 MiB, `0x60000000..0x6BDFFFFF`.
///
/// Evidence `E-181` (the live `/proc/iomem`), `E-182` (the kernel's own
/// window) and `E-029d`/`E-029e` (the arithmetic: `0xBE00000` bytes).
/// Confidence: **VERIFIED**.
pub const SYSTEM_RAM: MemoryRegion = MemoryRegion {
    start: 0x6000_0000,
    size: 0x0BE0_0000,
    kind: MemoryRegionKind::Usable,
};

/// The **kernel image** the bootloader loads — `0x60408000`, 5 339 176 bytes.
///
/// The load address is the device's own parameter block (`KERNEL_IMG`,
/// evidence `E-023`) and the factory boot-image header (`E-144`); the size
/// is the header's `kernel_size` (`E-144`, `E-228`). The image ends at
/// `0x6091F827` — inside the running kernel's *data* region, because that
/// region also covers the zeroed BSS.
///
/// Confidence: **VERIFIED**.
pub const KERNEL_IMAGE: MemoryRegion = MemoryRegion {
    start: 0x6040_8000,
    size: 0x0051_7828,
    kind: MemoryRegionKind::KernelImage,
};

/// The running kernel's **text** — `0x60430000..0x608BDFFF`, 4 775 936 bytes.
///
/// Evidence `E-181` (the live `/proc/iomem`'s own `Kernel text` line).
/// Confidence: **VERIFIED**.
pub const KERNEL_TEXT: MemoryRegion = MemoryRegion {
    start: 0x6043_0000,
    size: 0x0048_E000,
    kind: MemoryRegionKind::KernelImage,
};

/// The running kernel's **data** — `0x608E2000..0x611F7643`, 9 524 804 bytes.
///
/// Evidence `E-181`. The region runs past the end of the image *file*
/// (`0x6091F827`), because it also covers the BSS the kernel zeroes at
/// start-up.
///
/// Confidence: **VERIFIED**.
pub const KERNEL_DATA: MemoryRegion = MemoryRegion {
    start: 0x608E_2000,
    size: 0x0091_5644,
    kind: MemoryRegionKind::KernelImage,
};

/// The **EBC window** — `0x6BE00000..0x6BEFFFFF`, 1 MiB.
///
/// The loader stages the waveform container here before the jump (`E-024`,
/// `E-210`, `E-213`) and the kernel's E-Ink driver reads it out of the very
/// same window. It sits **above** the kernel's RAM, so it is reserved, not
/// usable.
///
/// Evidence `E-181` (the live map), `E-024` (`WAV_ADDR`), `E-210` (the
/// container measured in it at run time). Confidence: **VERIFIED**.
pub const EBC_BUFFER: MemoryRegion = MemoryRegion {
    start: 0x6BE0_0000,
    size: 0x0010_0000,
    kind: MemoryRegionKind::Reserved,
};

/// The **panel framebuffer window** — `0x6BF00000..0x6C7FFFFF`, 9 MiB.
///
/// The EBC's image address points here, and the `rk29-fb` driver refuses a
/// frame that does not fit in it. The same 9 MiB window is the factory
/// kernel's `win1 buf` platform resource.
///
/// Evidence `E-181`, `E-029d`. Confidence: **VERIFIED**.
pub const WIN1_BUFFER: MemoryRegion = MemoryRegion {
    start: 0x6BF0_0000,
    size: 0x0090_0000,
    kind: MemoryRegionKind::Framebuffer,
};

/// The **56 MiB above the kernel's window** — `0x6C800000..0x6FFFFFFF`.
///
/// Inside the 256 MiB DDR *part*, above the 190 MiB the kernel was given,
/// and claimed by nothing: the live kernel's map names no resource there.
/// What reserves it is **not known** — the live map's silence is a fact, not
/// an answer.
///
/// Evidence `E-029d`/`E-029e` (the arithmetic) and `E-181` (the map's
/// silence). Confidence: **UNKNOWN** — the one entry in this table that is
/// not a measurement of a resource.
pub const UNCLAIMED_RAM: MemoryRegion = MemoryRegion {
    start: 0x6C80_0000,
    size: 0x0380_0000,
    kind: MemoryRegionKind::Reserved,
};

/// The **GPU memory window** — `0x70000000`, **zero length**.
///
/// The factory kernel's board data declares `gpu_mem` as a zero-length
/// resource, and the live map prints it as the single-address range
/// `70000000-70000000`. The GPU is a Vivante GC800
/// (`research/device/TEARDOWN-EVIDENCE.md` §2.1, `E-002b`).
///
/// Evidence `E-181`. Confidence: **VERIFIED** — as a *zero-length*
/// resource, which is what it is.
pub const GPU_MEMORY: MemoryRegion = MemoryRegion {
    start: 0x7000_0000,
    size: 0,
    kind: MemoryRegionKind::DeviceMemory,
};

/// The board's memory map, in ascending address order.
pub static MEMORY_REGIONS: [MemoryRegion; 8] = [
    SYSTEM_RAM,
    KERNEL_IMAGE,
    KERNEL_TEXT,
    KERNEL_DATA,
    EBC_BUFFER,
    WIN1_BUFFER,
    UNCLAIMED_RAM,
    GPU_MEMORY,
];

/// [`MEMORY_REGIONS`] as a map.
pub static MEMORY_MAP: MemoryMap = MemoryMap::from_regions(&MEMORY_REGIONS);

// ---------------------------------------------------------------------------
// The MMIO windows — this board's peripherals
// ---------------------------------------------------------------------------

/// The **HX280 video encoder** — `0x10104000`, 384 bytes.
///
/// Evidence `E-181` (the live map's `10104000-1010417f`).
/// Confidence: **VERIFIED**.
pub const HX280ENC: MmioRegion = MmioRegion {
    base: 0x1010_4000,
    size: 0x0000_0180,
    kind: MmioKind::Device,
};

/// The **VDP I/O** window — `0x10104200`, 404 bytes.
///
/// Evidence `E-181` (the live map's `10104200-10104393`).
/// Confidence: **VERIFIED**.
pub const VDP_IO: MmioRegion = MmioRegion {
    base: 0x1010_4200,
    size: 0x0000_0194,
    kind: MmioKind::Device,
};

/// The **LCDC / framebuffer** register window — `0x1010C000`, 4 KiB.
///
/// The live map nests the running kernel's `rk29-fb` inside this window.
/// Evidence `E-181`. Confidence: **VERIFIED**.
pub const LCDC_REG: MmioRegion = MmioRegion {
    base: 0x1010_C000,
    size: 0x0000_1000,
    kind: MmioKind::Device,
};

/// The **EBC** (E-Ink controller) register window — `0x10114000`, 16 KiB.
///
/// The same window the factory kernel's board data declares as `ebc reg`
/// and this crate's `regs::EBC_BASE` / `regs::EBC_SIZE` name. The board
/// maps its own `rk29-ebc` driver into it, and the controller's interrupt
/// is **IRQ 47**.
///
/// Evidence `E-181` (the live map), `E-174` (the factory's board data),
/// `regs::EBC_BASE`. Confidence: **VERIFIED**.
pub const EBC_REG: MmioRegion = MmioRegion {
    base: 0x1011_4000,
    size: 0x0000_4000,
    kind: MmioKind::Device,
};

/// The **GPU** register window — `0x10120000`, 16 KiB.
///
/// The live map nests `galcore register region` here — the Vivante GC800 of
/// this board (`E-002b`).
///
/// Evidence `E-181`. Confidence: **VERIFIED**.
pub const GPU_BASE: MmioRegion = MmioRegion {
    base: 0x1012_0000,
    size: 0x0000_4000,
    kind: MmioKind::Device,
};

/// The **USB 2.0 OTG** controller — `0x10180000`, 256 KiB.
///
/// Evidence `E-181` (the live map's `10180000-101bffff`).
/// Confidence: **VERIFIED**.
pub const USB20_OTG: MmioRegion = MmioRegion {
    base: 0x1018_0000,
    size: 0x0004_0000,
    kind: MmioKind::Device,
};

/// The **USB 2.0 host** controller — `0x101C0000`, 256 KiB.
///
/// Evidence `E-181` (the live map's `101c0000-101fffff`).
/// Confidence: **VERIFIED**.
pub const USB20_HOST: MmioRegion = MmioRegion {
    base: 0x101C_0000,
    size: 0x0004_0000,
    kind: MmioKind::Device,
};

/// The **SD/MMC** controller — `0x10214000`, 16 KiB.
///
/// Evidence `E-181` (the live map's `10214000-10217fff`).
/// Confidence: **VERIFIED**.
pub const SDMMC0: MmioRegion = MmioRegion {
    base: 0x1021_4000,
    size: 0x0000_4000,
    kind: MmioKind::Device,
};

/// The **NAND** controller — `0x10500000`, 16 KiB.
///
/// The window the loader and the kernel both read the flash through; the
/// factory's own driver inventory covers every register in it
/// (`research/kernel/NAND-CONFIG.md`, `E-173`).
///
/// Evidence `E-181`, `E-173`. Confidence: **VERIFIED**.
pub const NAND_CONTROLLER: MmioRegion = MmioRegion {
    base: 0x1050_0000,
    size: 0x0000_4000,
    kind: MmioKind::Device,
};

/// The **GRF** (global register file) — `0x20008000`, 16 KiB.
///
/// The board's pin-mux and power-control block. The factory kernel muxes
/// the EBC's bus through one register of it (`GRF[0xC0]`, this crate's
/// `board::GRF_EBC_MUX_OFFSET`), and the loader itself computes the
/// console UART's address as `GRF (0x20008000) + 0x58000` — which is how
/// the base below was measured.
///
/// Evidence `E-223` (the loader's own code — the base) and the public
/// RK2918 tree's `RK29_GRF_PHYS / SIZE = 0x20008000 / SZ_16K`
/// (`research/rk29-reference/RK2918-PERIPHERAL-MAP.md:116` — the **size**).
/// Confidence: **CORROBORATED** — the base is `VERIFIED` (two sources
/// agree), the 16 KiB extent is `INFERRED` (the tree alone).
///
/// **The virtual alias `0xFED08000` is deliberately absent.** It is the
/// SDK's mapping of the same block, not a different address, and it is not
/// a physical one; this crate's `board::GRF_BASE` names it because the
/// factory *kernel* addresses it that way.
pub const GRF: MmioRegion = MmioRegion {
    base: 0x2000_8000,
    size: 0x0000_4000,
    kind: MmioKind::Device,
};

/// The **first PL330 DMA** controller — `0x20018000`, 16 KiB.
///
/// Evidence `E-181`. Confidence: **VERIFIED**.
pub const PL330_0: MmioRegion = MmioRegion {
    base: 0x2001_8000,
    size: 0x0000_4000,
    kind: MmioKind::Device,
};

/// The **first I²C** controller — `0x2002C000`, 4 KiB.
///
/// The board's RTC and the E-Ink power/VCOM chip are on this bus
/// (`E-169`, `E-171`). Evidence `E-181`. Confidence: **VERIFIED**.
pub const I2C_0: MmioRegion = MmioRegion {
    base: 0x2002_C000,
    size: 0x0000_1000,
    kind: MmioKind::Device,
};

/// The **second I²C** controller — `0x20054000`, 4 KiB.
///
/// Evidence `E-181`. Confidence: **VERIFIED**.
pub const I2C_1: MmioRegion = MmioRegion {
    base: 0x2005_4000,
    size: 0x0000_1000,
    kind: MmioKind::Device,
};

/// The **third I²C** controller — `0x20058000`, 4 KiB.
///
/// The touch controller (CYTOPS) is on this bus in the kernel's own
/// numbering (`E-170`). Evidence `E-181`. Confidence: **VERIFIED**.
pub const I2C_2: MmioRegion = MmioRegion {
    base: 0x2005_8000,
    size: 0x0000_1000,
    kind: MmioKind::Device,
};

/// The **fourth I²C** controller — `0x2005C000`, 4 KiB.
///
/// The charger/PMIC (ACT8931) is on this bus (`E-171`).
/// Evidence `E-181`. Confidence: **VERIFIED**.
pub const I2C_3: MmioRegion = MmioRegion {
    base: 0x2005_C000,
    size: 0x0000_1000,
    kind: MmioKind::Device,
};

/// The **console UART** — `0x20060000`, 4 KiB.
///
/// UART1, 115200 8N1, `console=ttyS1,115200n8n` (`E-027`); the live IRQ
/// table gives it **IRQ 67** (`E-181`); the loader's own console writer
/// reads its transmit-ready bit at `+0x7c` (`E-223`).
///
/// Evidence `E-181`, `E-027`, `E-223`. Confidence: **VERIFIED**.
pub const UART1: MmioRegion = MmioRegion {
    base: 0x2006_0000,
    size: 0x0000_1000,
    kind: MmioKind::Device,
};

/// The **ADC** — `0x2006C000`, 16 KiB.
///
/// The board's battery gauge reads it. Evidence `E-181`. Confidence: **VERIFIED**.
pub const ADC: MmioRegion = MmioRegion {
    base: 0x2006_C000,
    size: 0x0000_4000,
    kind: MmioKind::Device,
};

/// The **first SPI master** — `0x20070000`, 16 KiB.
///
/// Evidence `E-181`. Confidence: **VERIFIED**.
pub const SPIM_0: MmioRegion = MmioRegion {
    base: 0x2007_0000,
    size: 0x0000_4000,
    kind: MmioKind::Device,
};

/// The **second SPI master** — `0x20074000`, 16 KiB.
///
/// Evidence `E-181`. Confidence: **VERIFIED**.
pub const SPIM_1: MmioRegion = MmioRegion {
    base: 0x2007_4000,
    size: 0x0000_4000,
    kind: MmioKind::Device,
};

/// The **second PL330 DMA** controller — `0x20078000`, 16 KiB.
///
/// Evidence `E-181`. Confidence: **VERIFIED**.
pub const PL330_1: MmioRegion = MmioRegion {
    base: 0x2007_8000,
    size: 0x0000_4000,
    kind: MmioKind::Device,
};

/// The board's MMIO windows, in ascending address order.
pub static MMIO_REGIONS: [MmioRegion; 20] = [
    HX280ENC,
    VDP_IO,
    LCDC_REG,
    EBC_REG,
    GPU_BASE,
    USB20_OTG,
    USB20_HOST,
    SDMMC0,
    NAND_CONTROLLER,
    GRF,
    PL330_0,
    I2C_0,
    I2C_1,
    I2C_2,
    I2C_3,
    UART1,
    ADC,
    SPIM_0,
    SPIM_1,
    PL330_1,
];

// ---------------------------------------------------------------------------
// The handover itself
// ---------------------------------------------------------------------------

/// How many CPUs the board has — **one**.
///
/// The live `/proc/cpuinfo` carries a **single** `Processor` block
/// (`research/device/uart/live/root-shell-20261108-batch2.txt:38-45`), and
/// the SoC is a single-core Cortex-A8 r3p2 (`E-183`, `E-002b`).
///
/// Evidence `E-183` (the live capture), corroborated by the tree's
/// single-core Cortex-A8 statement
/// (`research/device/RK2906-SOFTWARE-RECON.md` §1.2).
/// Confidence: **VERIFIED** — the count is the device's own `/proc/cpuinfo`,
/// not an inference from the tree.
pub const CPU_COUNT: usize = 1;

/// The board's handover contract.
///
/// * `interrupt_controller` is **`None`** — the GIC's addresses were never
///   measured on this board, and ADR 0009 forbids inventing them;
/// * `dtb` is **`None`** — the RK29 SDK has no device tree at all
///   (`E-144`).
pub static HANDOVER: BootInfo = BootInfo {
    memory_map: &MEMORY_MAP,
    mmio_regions: &MMIO_REGIONS,
    interrupt_controller: None,
    cpu_count: CPU_COUNT,
    dtb: None,
};

/// Find the region that contains `address`, if any.
///
/// The map **nests and overlaps**, the way the board's own `/proc/iomem`
/// does: the kernel's text and data sit *inside* System RAM, and the image
/// **file** spans both of them (its data section starts inside the file and
/// runs past its end, because that region also covers the zeroed BSS).
///
/// The rule is therefore *"the most recently declared window that covers
/// the address"* — the one with the greatest start, which is the last match
/// in the table's ascending order. For `0x608E_2000` that is the kernel's
/// data, not the image file that also contains it.
///
/// A region of zero length (`gpu_mem`) contains nothing, so it is never
/// returned.
pub fn region_containing(map: &MemoryMap, address: u64) -> Option<&MemoryRegion> {
    map.regions()
        .iter()
        .filter(|r| r.size != 0 && address >= r.start && address < r.start + r.size)
        .max_by_key(|r| r.start)
}

/// Find the MMIO window that contains `address`, if any.
pub fn mmio_containing(address: u64) -> Option<&'static MmioRegion> {
    MMIO_REGIONS
        .iter()
        .find(|r| r.size != 0 && address >= r.base && address < r.base + r.size)
}

/// Whether the MMIO table is sorted by address.
///
/// The table is a static constant, so this is a property of the source
/// rather than of the board — but a table that is not sorted is a table a
/// reader will misread, and the sort is what makes the handover diffable
/// against a future measurement. The windows do not overlap either; the
/// tests check that.
pub fn mmio_table_is_ordered() -> bool {
    MMIO_REGIONS
        .windows(2)
        .all(|pair| pair[0].base < pair[1].base)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_memory_map_holds_the_boards_own_windows() {
        let map = &MEMORY_MAP;
        assert_eq!(map.regions().len(), 8);
        assert_eq!(map.regions()[0], SYSTEM_RAM);
        assert_eq!(map.regions()[0].start, 0x6000_0000);
        assert_eq!(map.regions()[0].size, 0x0BE0_0000);
        assert!(map.regions()[0].kind.is_usable());
    }

    #[test]
    fn the_system_ram_is_190_mib_and_the_ebc_window_starts_where_it_ends() {
        // 190 MiB — the figure the board's own /proc/iomem gives (E-182).
        assert_eq!(SYSTEM_RAM.size, 190 * 1024 * 1024);
        // The top of the kernel's RAM is exactly the loader's wav_addr.
        assert_eq!(SYSTEM_RAM.start + SYSTEM_RAM.size, EBC_BUFFER.start);
        // The EBC window is 1 MiB and the framebuffer window is 9 MiB.
        assert_eq!(EBC_BUFFER.size, 0x0010_0000);
        assert_eq!(WIN1_BUFFER.size, 0x0090_0000);
        // The 56 MiB above the kernel's window reaches the end of the part.
        assert_eq!(UNCLAIMED_RAM.start, WIN1_BUFFER.start + WIN1_BUFFER.size);
        assert_eq!(UNCLAIMED_RAM.start + UNCLAIMED_RAM.size, 0x7000_0000);
    }

    #[test]
    fn the_kernel_image_sits_at_the_handover_address() {
        assert_eq!(KERNEL_IMAGE.start, 0x6040_8000);
        // The image is inside the kernel's RAM window.
        const {
            assert!(KERNEL_IMAGE.start > SYSTEM_RAM.start);
            assert!(KERNEL_IMAGE.start + KERNEL_IMAGE.size <= SYSTEM_RAM.start + SYSTEM_RAM.size);
        }
    }

    #[test]
    fn the_mmio_table_is_sorted_and_does_not_overlap() {
        assert!(mmio_table_is_ordered());
        for pair in MMIO_REGIONS.windows(2) {
            assert!(
                pair[0].base + pair[0].size <= pair[1].base,
                "0x{:08x} runs into 0x{:08x}",
                pair[0].base,
                pair[1].base
            );
        }
    }

    #[test]
    fn the_ebc_window_is_the_one_the_factory_kernel_uses() {
        assert_eq!(EBC_REG.base, 0x1011_4000);
        assert_eq!(EBC_REG.size, 0x0000_4000);
        assert_eq!(EBC_REG.kind, MmioKind::Device);
        assert!(!EBC_REG.kind.is_user_accessible());
    }

    #[test]
    fn the_console_uart_is_where_the_live_irq_table_says() {
        assert_eq!(UART1.base, 0x2006_0000);
        assert_eq!(UART1.size, 0x1000);
    }

    #[test]
    fn a_lookup_finds_the_window_that_holds_an_address() {
        let found = mmio_containing(0x1011_4000).expect("the EBC window");
        assert_eq!(*found, EBC_REG);
        assert!(mmio_containing(0x2006_0000).is_some());
        // Nothing lives at this address.
        assert!(mmio_containing(0xDEAD_0000).is_none());
    }

    #[test]
    fn the_handover_leaves_the_interrupt_controller_empty() {
        // The GIC was never measured on this board (ADR 0009).
        assert!(HANDOVER.interrupt_controller.is_none());
        // And there is no device tree (E-144).
        assert!(HANDOVER.dtb.is_none());
        assert_eq!(HANDOVER.cpu_count, 1);
    }
}
