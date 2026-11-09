//! The handover contract as an **external consumer** sees it.
//!
//! `crates/platform-rk29/src/handover.rs` carries the table and the module's
//! own unit tests; this file is the contract seen from outside the crate —
//! the way Vivanta's `platform-tb176fl` crate will see it, and the way this
//! repository's own `firmware/kernel` will see it once the firmware is built
//! on Vivanta's base (ADR 0013, phase 1).
//!
//! The shapes are checked here against Vivanta's own
//! `vivanta-boot/boot-info` (`BootInfo`, `MemoryMap`, `MemoryRegion`,
//! `MemoryRegionKind`, `MmioRegion`, `MmioKind`, `InterruptControllerInfo`)
//! at revision `9fa670329793de30ca066f842c542971cbe232fe`.

use texet_platform_rk29::handover::{
    HANDOVER, MAX_REGIONS, MEMORY_MAP, MMIO_REGIONS, MemoryRegion, MemoryRegionKind, MmioKind,
    mmio_containing, region_containing,
};
use texet_platform_rk29::{board, regs};

/// The free ranges Vivanta's `boot_common::memory_discovery::discover`
/// would hand to the memory manager: the usable regions of the map minus
/// every region that is not usable, with the reserved intervals merged.
///
/// The algorithm is Vivanta's (`vivanta-boot/boot_common/src/memory_discovery.rs:47`),
/// reduced to what this table needs: it is here to prove that the table
/// means what it says when a consumer acts on it.
fn usable_ranges(map: &[MemoryRegion]) -> Vec<(u64, u64)> {
    let mut reserved: Vec<(u64, u64)> = map
        .iter()
        .filter(|r| !r.kind.is_usable() && r.size != 0)
        .map(|r| (r.start, r.start + r.size))
        .collect();
    reserved.sort_unstable();

    let mut merged: Vec<(u64, u64)> = Vec::new();
    for (start, end) in reserved {
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }

    let mut free = Vec::new();
    for r in map.iter().filter(|r| r.kind.is_usable()) {
        let mut cursor = r.start;
        let end = r.start + r.size;
        for (rs, re) in &merged {
            if *rs >= end {
                break;
            }
            if *re <= cursor {
                continue;
            }
            if *rs > cursor {
                free.push((cursor, *rs));
            }
            cursor = cursor.max(*re);
        }
        if cursor < end {
            free.push((cursor, end));
        }
    }
    free
}

fn contains(ranges: &[(u64, u64)], address: u64) -> bool {
    ranges.iter().any(|(s, e)| address >= *s && address < *e)
}

#[test]
fn the_memory_map_is_the_boards_own_windows() {
    let regions = MEMORY_MAP.regions();
    assert_eq!(regions.len(), 8);
    assert!(
        regions.len() <= MAX_REGIONS,
        "the map must fit Vivanta's limit"
    );

    // System RAM — 190 MiB, the window the board's own kernel was given.
    assert_eq!(regions[0].start, 0x6000_0000);
    assert_eq!(regions[0].size, 190 * 1024 * 1024);
    assert_eq!(regions[0].kind, MemoryRegionKind::Usable);

    // The kernel image the bootloader loads, at the handover address.
    let image = regions
        .iter()
        .find(|r| r.kind == MemoryRegionKind::KernelImage && r.start == 0x6040_8000)
        .expect("the kernel image");
    assert_eq!(image.size, 0x517_828);

    // The kernel's own text and data.
    let text = region_containing(&MEMORY_MAP, 0x6043_0000).expect("kernel text");
    assert_eq!(text.start, 0x6043_0000);
    assert_eq!(text.size, 0x48_E000);
    let data = region_containing(&MEMORY_MAP, 0x608E_2000).expect("kernel data");
    assert_eq!(data.start, 0x608E_2000);
    assert_eq!(data.size, 0x91_5644);

    // The EBC window and the framebuffer window.
    let ebc = region_containing(&MEMORY_MAP, 0x6BE0_0000).expect("the EBC window");
    assert_eq!(ebc.start, 0x6BE0_0000);
    assert_eq!(ebc.size, 0x10_0000);
    let win1 = region_containing(&MEMORY_MAP, 0x6BF0_0000).expect("the framebuffer window");
    assert_eq!(win1.kind, MemoryRegionKind::Framebuffer);
    assert_eq!(win1.size, 0x90_0000);

    // The 56 MiB above the kernel's window is claimed by nothing and is
    // therefore **not** usable.
    let unclaimed = region_containing(&MEMORY_MAP, 0x6C80_0000).expect("the unclaimed 56 MiB");
    assert_eq!(unclaimed.size, 56 * 1024 * 1024);
    assert!(!unclaimed.kind.is_usable());

    // `gpu_mem` is a zero-length resource, and the table says so rather
    // than rounding it up to a page.
    let gpu = region_containing(&MEMORY_MAP, 0x7000_0000);
    assert!(gpu.is_none(), "a zero-length region contains nothing");
    let gpu_entry = MEMORY_MAP
        .regions()
        .iter()
        .find(|r| r.start == 0x7000_0000)
        .expect("the gpu_mem entry");
    assert_eq!(gpu_entry.size, 0);
    assert_eq!(gpu_entry.kind, MemoryRegionKind::DeviceMemory);
}

#[test]
fn a_consumer_never_gets_the_kernel_the_waveform_or_the_framebuffer() {
    let free = usable_ranges(MEMORY_MAP.regions());

    // The kernel's image is not free.
    assert!(!contains(&free, 0x6040_8000));
    assert!(!contains(&free, 0x6050_0000));
    // The waveform window is not free — it is the loader's staging area.
    assert!(!contains(&free, 0x6BE0_0000));
    // The framebuffer window is not free.
    assert!(!contains(&free, 0x6BF0_0000));
    // The unclaimed 56 MiB is not free either: nothing says it is usable.
    assert!(!contains(&free, 0x6C80_0000));

    // What *is* free: the space below the handover address (which the
    // ATAG block and the factory kernel's own tags occupy — not ours), and
    // the space above the kernel's data.
    assert_eq!(free.len(), 2);
    assert_eq!(free[0], (0x6000_0000, 0x6040_8000));
    assert_eq!(free[1], (0x611F_7644, 0x6BE0_0000));
}

#[test]
fn the_mmio_table_carries_the_peripherals_the_board_names() {
    // The windows ADR 0013's handover contract has to carry, each at the
    // address the board's own /proc/iomem gives (E-181).
    let expected: &[(&str, u64, u64)] = &[
        ("ebc reg", 0x1011_4000, 0x4000),
        ("rk29_serial.1", 0x2006_0000, 0x1000),
        ("lcdc reg", 0x1010_C000, 0x1000),
        ("gpu_base", 0x1012_0000, 0x4000),
        ("rk29_i2c.0", 0x2002_C000, 0x1000),
        ("rk29_i2c.1", 0x2005_4000, 0x1000),
        ("rk29_i2c.2", 0x2005_8000, 0x1000),
        ("rk29_i2c.3", 0x2005_C000, 0x1000),
        ("rk29-pl330.0", 0x2001_8000, 0x4000),
        ("rk29-pl330.1", 0x2007_8000, 0x4000),
        ("rk29xxnand", 0x1050_0000, 0x4000),
        ("rk29_sdmmc.0", 0x1021_4000, 0x4000),
        ("usb20_otg", 0x1018_0000, 0x4_0000),
        ("usb20_host", 0x101C_0000, 0x4_0000),
        ("rk29-adc", 0x2006_C000, 0x4000),
        ("rk29xx_spim.0", 0x2007_0000, 0x4000),
        ("rk29xx_spim.1", 0x2007_4000, 0x4000),
    ];

    for (name, base, size) in expected {
        let found = MMIO_REGIONS
            .iter()
            .find(|r| r.base == *base)
            .unwrap_or_else(|| panic!("{name} at 0x{base:08x} is missing"));
        assert_eq!(found.size, *size, "{name} has the wrong extent");
        assert_eq!(found.kind, MmioKind::Device, "{name} is kernel-only");
    }
}

#[test]
fn the_mmio_table_is_sorted_and_free_of_overlaps() {
    for pair in MMIO_REGIONS.windows(2) {
        assert!(
            pair[0].base < pair[1].base,
            "0x{:08x} is not below 0x{:08x}",
            pair[0].base,
            pair[1].base
        );
        assert!(
            pair[0].base + pair[0].size <= pair[1].base,
            "0x{:08x} runs into 0x{:08x}",
            pair[0].base,
            pair[1].base
        );
    }
}

#[test]
fn the_handover_leaves_the_interrupt_controller_and_the_dtb_empty() {
    // The GIC's addresses were never measured on this board, and ADR 0009
    // forbids inventing them: the field is `None`, not a guess.
    assert!(HANDOVER.interrupt_controller.is_none());
    // The RK29 SDK has no device tree at all (E-144).
    assert!(HANDOVER.dtb.is_none());
    // One CPU — the live /proc/cpuinfo's single Processor block.
    assert_eq!(HANDOVER.cpu_count, 1);
    // The rest of the contract is filled in.
    assert_eq!(HANDOVER.memory_map.regions().len(), 8);
    assert_eq!(HANDOVER.mmio_regions.len(), 20);
}

#[test]
fn the_handover_agrees_with_the_crates_own_register_map() {
    // One board, one set of numbers: the handover table and the crate's
    // verified constant map must not drift apart.
    let ebc = mmio_containing(regs::EBC_BASE as u64).expect("the EBC window");
    assert_eq!(ebc.base, regs::EBC_BASE as u64);
    assert_eq!(ebc.size, regs::EBC_SIZE as u64);
    // The EBC's interrupt is 47 (E-181, E-174).
    assert_eq!(regs::EBC_IRQ, 47);

    // The waveform window and the framebuffer window: the same numbers the
    // EBC driver programs.
    assert_eq!(
        region_containing(&MEMORY_MAP, regs::WAVEFORM_WINDOW_BASE as u64)
            .expect("the EBC window")
            .start,
        regs::WAVEFORM_WINDOW_BASE as u64
    );
    assert_eq!(
        region_containing(&MEMORY_MAP, regs::FRAMEBUFFER_WINDOW_BASE as u64)
            .expect("the framebuffer window")
            .start,
        regs::FRAMEBUFFER_WINDOW_BASE as u64
    );

    // The GRF: the crate's `board::GRF_BASE` is the SDK's **virtual**
    // alias, and the handover table carries the physical one. They must not
    // be confused with each other.
    assert_eq!(board::GRF_BASE, 0xFED0_8000);
    let grf = mmio_containing(0x2000_8000).expect("the GRF window");
    assert_eq!(grf.base, 0x2000_8000);
    assert_ne!(grf.base, board::GRF_BASE as u64);
}

#[test]
fn a_lookup_finds_the_window_that_holds_an_address() {
    assert_eq!(
        *mmio_containing(0x1011_4000).expect("the EBC window"),
        MMIO_REGIONS[3]
    );
    assert_eq!(
        *mmio_containing(0x2006_0000).expect("the console UART"),
        MMIO_REGIONS[15]
    );
    // Nothing is mapped here.
    assert!(mmio_containing(0xDEAD_0000).is_none());
    // Nor here — the board's SoC SRAM is not in the map.
    assert!(mmio_containing(0xFEF0_3000).is_none());
}
