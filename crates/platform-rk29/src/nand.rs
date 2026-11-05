//! The verified NAND facts of this board — the controller's window, its pins,
//! and the flash table the factory driver matches a chip against.
//!
//! Nothing here writes to hardware. These are **facts**, read out of the
//! factory kernel's own data (the kernel this book actually runs — see
//! `E-144`), and every one of them cites where it came from:
//! `research/kernel/FACTORY-KERNEL-RECOVERY.md`, evidence `E-159`…`E-162`.
//!
//! The controller's *command set* is deliberately absent: that layer is
//! reached through the driver's function-pointer table, its symbols are not
//! exported, and its code has not been read from this firmware — so it stays
//! `INFERRED` from the public RK29 SDK tree. ADR 0009 (no unverified MMIO
//! writes) outranks completeness.

/// A Rockchip GPIO pin: a port (0–4) and the pin's index inside it (0–31).
///
/// The kernel names its pins `gpio<port><bank><pin>`, where the banks A, B, C
/// and D cover pins 0–7, 8–15, 16–23 and 24–31 of the port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pin {
    /// The GPIO port (0–4 on this SoC).
    pub port: u8,
    /// The pin's index inside the port (0–31).
    pub pin: u8,
}

impl Pin {
    /// A pin given by its port and its index inside the port.
    pub const fn new(port: u8, pin: u8) -> Self {
        Self { port, pin }
    }

    /// The kernel's name for this pin, e.g. `"gpio4b0"`.
    ///
    /// The bank letter is the pin index divided by eight.
    pub const fn kernel_name(self) -> &'static str {
        match (self.port, self.pin / 8, self.pin % 8) {
            (0, 0, 0) => "gpio0a0",
            (0, 0, 1) => "gpio0a1",
            (0, 0, 2) => "gpio0a2",
            (0, 0, 3) => "gpio0a3",
            (0, 0, 4) => "gpio0a4",
            (0, 0, 5) => "gpio0a5",
            (0, 1, 0) => "gpio0b0",
            (0, 1, 1) => "gpio0b1",
            (0, 1, 2) => "gpio0b2",
            (0, 1, 3) => "gpio0b3",
            (0, 1, 4) => "gpio0b4",
            (0, 1, 5) => "gpio0b5",
            (0, 1, 6) => "gpio0b6",
            (0, 1, 7) => "gpio0b7",
            (0, 2, 0) => "gpio0c0",
            (0, 2, 1) => "gpio0c1",
            (0, 2, 2) => "gpio0c2",
            (0, 2, 3) => "gpio0c3",
            (0, 2, 4) => "gpio0c4",
            (0, 2, 5) => "gpio0c5",
            (0, 2, 6) => "gpio0c6",
            (0, 2, 7) => "gpio0c7",
            (0, 3, 0) => "gpio0d0",
            (0, 3, 1) => "gpio0d1",
            (0, 3, 2) => "gpio0d2",
            (0, 3, 3) => "gpio0d3",
            (0, 3, 4) => "gpio0d4",
            (0, 3, 5) => "gpio0d5",
            (0, 3, 6) => "gpio0d6",
            (0, 3, 7) => "gpio0d7",
            (1, 0, 0) => "gpio1a0",
            (4, 1, 0) => "gpio4b0",
            (4, 1, 1) => "gpio4b1",
            (4, 1, 2) => "gpio4b2",
            (4, 1, 3) => "gpio4b3",
            (4, 1, 4) => "gpio4b4",
            (4, 1, 5) => "gpio4b5",
            (4, 1, 6) => "gpio4b6",
            (4, 1, 7) => "gpio4b7",
            _ => "gpio?",
        }
    }
}

/// The NAND controller's register window — the factory kernel's own
/// `IORESOURCE_MEM` entry at `0x10500000`–`0x10503FFF` (16 KiB, unnamed).
///
/// The public RK29 SDK's `RK29_NANDC_PHYS` names the same address and size,
/// so the window is now the board's own statement and not only a tree value.
/// Evidence: factory kernel resource list (`E-160`), tree
/// (`arch/arm/mach-rk29/include/mach/rk29_iomap.h`).
pub const NANDC_BASE: u32 = 0x1050_0000;

/// The NAND controller register window's size (16 KiB) — the resource's
/// extent. Evidence: factory (`E-160`).
pub const NANDC_SIZE: u32 = 0x0000_4000;

/// The NAND's **8-bit data bus**: `GPIO4B0`…`GPIO4B7`, named
/// `flashdata8`…`flashdata15` by the kernel.
pub const NAND_DATA_PINS: [Pin; 8] = [
    Pin::new(4, 8),
    Pin::new(4, 9),
    Pin::new(4, 10),
    Pin::new(4, 11),
    Pin::new(4, 12),
    Pin::new(4, 13),
    Pin::new(4, 14),
    Pin::new(4, 15),
];

/// The NAND's **chip selects**: `GPIO0D2`…`GPIO0D7` (`flashcsn1`…`flashcsn6`)
/// and `GPIO1A0` (`flashcs7_mddrtq`, shared with the SDRAM's data strobe).
///
/// Seven chip selects are named, the same number the public driver claims
/// (`FMCTL` chip-select bits 0–7). Evidence: factory kernel pin names
/// (`E-161`).
pub const NAND_CHIP_SELECT_PINS: [Pin; 7] = [
    Pin::new(0, 26),
    Pin::new(0, 27),
    Pin::new(0, 28),
    Pin::new(0, 29),
    Pin::new(0, 30),
    Pin::new(0, 31),
    Pin::new(1, 0),
];

/// The NAND's data strobe pin — `GPIO0A5`, named `flashdqs` by the kernel.
pub const NAND_DQS_PIN: Pin = Pin::new(0, 5);

/// One entry of the factory driver's flash table.
///
/// The driver is Rockchip's `rknand_base.c version: 4.40 20120824`, and the
/// table is its own (not the generic Linux `nand_ids.c`): 44 entries, each
/// `{char *label; u32 id; u32 page; u32 capacity_mib; u32 erase; u32 flags;}`.
///
/// * `id` — the chip id the driver matches. These are the parts' **own** id
///   bytes (the Micron family contributes `0xDA`, `0xA2`, `0xA1`, `0xAA`,
///   `0xAC`, `0xA3`, `0xA5`), so the id is a *fact about the chip*, not an
///   encoding of voltage and width — the voltage and the bus width are what
///   the label and the flags word say.
/// * `page` — the page size in bytes, or **0** when the driver *detects* the
///   geometry at runtime (the large parts).
/// * `capacity_mib` — the capacity the label prints, in MiB.
/// * `erase` — the erase block size in bytes, or **0** when detected.
/// * `flags` — bit `0x2` marks a 16-bit bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlashEntry {
    /// The driver's own label, e.g. `"NAND 512MiB 3,3V 8-bit"`.
    pub label: &'static str,
    /// The chip id byte.
    pub id: u8,
    /// Page size in bytes, or 0 when detected at runtime.
    pub page: u32,
    /// The capacity the label prints, in MiB.
    pub capacity_mib: u32,
    /// Erase block size in bytes, or 0 when detected at runtime.
    pub erase: u32,
    /// The driver's flags word; bit `0x2` marks a 16-bit bus.
    pub flags: u32,
}

impl FlashEntry {
    /// Whether this entry describes a 16-bit bus.
    pub const fn is_16_bit(&self) -> bool {
        self.flags & 0x2 != 0
    }

    /// Whether the driver detects this part's geometry at runtime.
    pub const fn is_detected(&self) -> bool {
        self.page == 0
    }
}

/// The 44 entries of the factory driver's flash table, in the driver's order.
///
/// Evidence: factory kernel (`E-161`), reproduced by
/// `tools/kernel-recover/recover_factory_kernel.py`.
pub const FLASH_TABLE: [FlashEntry; 44] = [
    FlashEntry {
        label: "NAND 16MiB 1,8V 8-bit",
        id: 0x33,
        page: 512,
        capacity_mib: 16,
        erase: 16384,
        flags: 0,
    },
    FlashEntry {
        label: "NAND 16MiB 3,3V 8-bit",
        id: 0x73,
        page: 512,
        capacity_mib: 16,
        erase: 16384,
        flags: 0,
    },
    FlashEntry {
        label: "NAND 16MiB 1,8V 16-bit",
        id: 0x43,
        page: 512,
        capacity_mib: 16,
        erase: 16384,
        flags: 2,
    },
    FlashEntry {
        label: "NAND 16MiB 3,3V 16-bit",
        id: 0x53,
        page: 512,
        capacity_mib: 16,
        erase: 16384,
        flags: 2,
    },
    FlashEntry {
        label: "NAND 32MiB 1,8V 8-bit",
        id: 0x35,
        page: 512,
        capacity_mib: 32,
        erase: 16384,
        flags: 0,
    },
    FlashEntry {
        label: "NAND 32MiB 3,3V 8-bit",
        id: 0x75,
        page: 512,
        capacity_mib: 32,
        erase: 16384,
        flags: 0,
    },
    FlashEntry {
        label: "NAND 32MiB 1,8V 16-bit",
        id: 0x45,
        page: 512,
        capacity_mib: 32,
        erase: 16384,
        flags: 2,
    },
    FlashEntry {
        label: "NAND 32MiB 3,3V 16-bit",
        id: 0x55,
        page: 512,
        capacity_mib: 32,
        erase: 16384,
        flags: 2,
    },
    FlashEntry {
        label: "NAND 64MiB 1,8V 8-bit",
        id: 0x36,
        page: 512,
        capacity_mib: 64,
        erase: 16384,
        flags: 0,
    },
    FlashEntry {
        label: "NAND 64MiB 3,3V 8-bit",
        id: 0x76,
        page: 512,
        capacity_mib: 64,
        erase: 16384,
        flags: 0,
    },
    FlashEntry {
        label: "NAND 64MiB 1,8V 16-bit",
        id: 0x46,
        page: 512,
        capacity_mib: 64,
        erase: 16384,
        flags: 2,
    },
    FlashEntry {
        label: "NAND 64MiB 3,3V 16-bit",
        id: 0x56,
        page: 512,
        capacity_mib: 64,
        erase: 16384,
        flags: 2,
    },
    FlashEntry {
        label: "NAND 128MiB 1,8V 8-bit",
        id: 0x78,
        page: 512,
        capacity_mib: 128,
        erase: 16384,
        flags: 0,
    },
    FlashEntry {
        label: "NAND 128MiB 1,8V 8-bit",
        id: 0x39,
        page: 512,
        capacity_mib: 128,
        erase: 16384,
        flags: 0,
    },
    FlashEntry {
        label: "NAND 128MiB 3,3V 8-bit",
        id: 0x79,
        page: 512,
        capacity_mib: 128,
        erase: 16384,
        flags: 0,
    },
    FlashEntry {
        label: "NAND 128MiB 1,8V 16-bit",
        id: 0x72,
        page: 512,
        capacity_mib: 128,
        erase: 16384,
        flags: 2,
    },
    FlashEntry {
        label: "NAND 128MiB 1,8V 16-bit",
        id: 0x49,
        page: 512,
        capacity_mib: 128,
        erase: 16384,
        flags: 2,
    },
    FlashEntry {
        label: "NAND 128MiB 3,3V 16-bit",
        id: 0x74,
        page: 512,
        capacity_mib: 128,
        erase: 16384,
        flags: 2,
    },
    FlashEntry {
        label: "NAND 128MiB 3,3V 16-bit",
        id: 0x59,
        page: 512,
        capacity_mib: 128,
        erase: 16384,
        flags: 2,
    },
    FlashEntry {
        label: "NAND 256MiB 3,3V 8-bit",
        id: 0x71,
        page: 512,
        capacity_mib: 256,
        erase: 16384,
        flags: 0,
    },
    FlashEntry {
        label: "NAND 64MiB 1,8V 8-bit",
        id: 0xa2,
        page: 0,
        capacity_mib: 64,
        erase: 0,
        flags: 285,
    },
    FlashEntry {
        label: "NAND 64MiB 3,3V 8-bit",
        id: 0xf2,
        page: 0,
        capacity_mib: 64,
        erase: 0,
        flags: 285,
    },
    FlashEntry {
        label: "NAND 64MiB 1,8V 16-bit",
        id: 0xb2,
        page: 0,
        capacity_mib: 64,
        erase: 0,
        flags: 287,
    },
    FlashEntry {
        label: "NAND 64MiB 3,3V 16-bit",
        id: 0xc2,
        page: 0,
        capacity_mib: 64,
        erase: 0,
        flags: 287,
    },
    FlashEntry {
        label: "NAND 128MiB 1,8V 8-bit",
        id: 0xa1,
        page: 0,
        capacity_mib: 128,
        erase: 0,
        flags: 285,
    },
    FlashEntry {
        label: "NAND 128MiB 3,3V 8-bit",
        id: 0xf1,
        page: 0,
        capacity_mib: 128,
        erase: 0,
        flags: 285,
    },
    FlashEntry {
        label: "NAND 128MiB 1,8V 16-bit",
        id: 0xb1,
        page: 0,
        capacity_mib: 128,
        erase: 0,
        flags: 287,
    },
    FlashEntry {
        label: "NAND 128MiB 3,3V 16-bit",
        id: 0xc1,
        page: 0,
        capacity_mib: 128,
        erase: 0,
        flags: 287,
    },
    FlashEntry {
        label: "NAND 256MiB 1,8V 8-bit",
        id: 0xaa,
        page: 0,
        capacity_mib: 256,
        erase: 0,
        flags: 285,
    },
    FlashEntry {
        label: "NAND 256MiB 3,3V 8-bit",
        id: 0xda,
        page: 0,
        capacity_mib: 256,
        erase: 0,
        flags: 285,
    },
    FlashEntry {
        label: "NAND 256MiB 1,8V 16-bit",
        id: 0xba,
        page: 0,
        capacity_mib: 256,
        erase: 0,
        flags: 287,
    },
    FlashEntry {
        label: "NAND 256MiB 3,3V 16-bit",
        id: 0xca,
        page: 0,
        capacity_mib: 256,
        erase: 0,
        flags: 287,
    },
    FlashEntry {
        label: "NAND 512MiB 1,8V 8-bit",
        id: 0xac,
        page: 0,
        capacity_mib: 512,
        erase: 0,
        flags: 285,
    },
    FlashEntry {
        label: "NAND 512MiB 3,3V 8-bit",
        id: 0xdc,
        page: 0,
        capacity_mib: 512,
        erase: 0,
        flags: 285,
    },
    FlashEntry {
        label: "NAND 512MiB 1,8V 16-bit",
        id: 0xbc,
        page: 0,
        capacity_mib: 512,
        erase: 0,
        flags: 287,
    },
    FlashEntry {
        label: "NAND 512MiB 3,3V 16-bit",
        id: 0xcc,
        page: 0,
        capacity_mib: 512,
        erase: 0,
        flags: 287,
    },
    FlashEntry {
        label: "NAND 1GiB 1,8V 8-bit",
        id: 0xa3,
        page: 0,
        capacity_mib: 1024,
        erase: 0,
        flags: 285,
    },
    FlashEntry {
        label: "NAND 1GiB 3,3V 8-bit",
        id: 0xd3,
        page: 0,
        capacity_mib: 1024,
        erase: 0,
        flags: 285,
    },
    FlashEntry {
        label: "NAND 1GiB 1,8V 16-bit",
        id: 0xb3,
        page: 0,
        capacity_mib: 1024,
        erase: 0,
        flags: 287,
    },
    FlashEntry {
        label: "NAND 1GiB 3,3V 16-bit",
        id: 0xc3,
        page: 0,
        capacity_mib: 1024,
        erase: 0,
        flags: 287,
    },
    FlashEntry {
        label: "NAND 2GiB 1,8V 8-bit",
        id: 0xa5,
        page: 0,
        capacity_mib: 2048,
        erase: 0,
        flags: 285,
    },
    FlashEntry {
        label: "NAND 2GiB 3,3V 8-bit",
        id: 0xd5,
        page: 0,
        capacity_mib: 2048,
        erase: 0,
        flags: 285,
    },
    FlashEntry {
        label: "NAND 2GiB 1,8V 16-bit",
        id: 0xb5,
        page: 0,
        capacity_mib: 2048,
        erase: 0,
        flags: 287,
    },
    FlashEntry {
        label: "NAND 2GiB 3,3V 16-bit",
        id: 0xc5,
        page: 0,
        capacity_mib: 2048,
        erase: 0,
        flags: 287,
    },
];

/// The manufacturer table the driver carries: id → vendor name.
///
/// The table is the standard one, and it contains **`0x2C` = Micron** — the
/// manufacturer of the part the teardown read off the package
/// (`29F32G08CBACA`). Evidence: factory kernel (`E-161`).
pub const MANUFACTURERS: [(u8, &str); 10] = [
    (0x98, "Toshiba"),
    (0xEC, "Samsung"),
    (0x04, "Fujitsu"),
    (0x8F, "National"),
    (0x07, "Renesas"),
    (0x20, "ST Micro"),
    (0xAD, "Hynix"),
    (0x2C, "Micron"),
    (0x01, "AMD"),
    (0x00, "Unknown"),
];

/// The table entry the driver would match for a chip id.
pub fn chip_by_id(id: u8) -> Option<&'static FlashEntry> {
    FLASH_TABLE.iter().find(|entry| entry.id == id)
}

/// The vendor name the driver would print for a manufacturer id.
pub fn manufacturer(id: u8) -> Option<&'static str> {
    MANUFACTURERS
        .iter()
        .find(|(manuf, _)| *manuf == id)
        .map(|(_, name)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;
    // The crate is `no_std` outside tests, so the formatting macro has to be
    // named explicitly here.
    use std::format;

    #[test]
    fn the_table_has_the_forty_four_entries_the_kernel_has() {
        assert_eq!(FLASH_TABLE.len(), 44);
        assert_eq!(MANUFACTURERS.len(), 10);
    }

    #[test]
    fn every_label_agrees_with_its_own_fields() {
        for entry in &FLASH_TABLE {
            assert!(entry.label.starts_with("NAND "), "{}", entry.label);
            // The label prints the capacity in MiB; the field must agree.
            let capacity = if entry.label.contains("GiB") {
                entry.capacity_mib / 1024
            } else {
                entry.capacity_mib
            };
            assert!(
                entry.label.contains(&format!("{}MiB", capacity))
                    || entry.label.contains(&format!("{}GiB", capacity)),
                "{} does not agree with {}",
                entry.label,
                entry.capacity_mib
            );
        }
    }

    #[test]
    fn the_bus_width_is_encoded_in_the_flags_word() {
        // The flags word's bit 0x2 marks the 16-bit entries — in every one of
        // the 44 entries, in both halves of the table (0/2 and 285/287).
        for entry in &FLASH_TABLE {
            assert_eq!(
                entry.is_16_bit(),
                entry.label.contains("16-bit"),
                "{}",
                entry.label
            );
        }
    }

    #[test]
    fn the_small_parts_fix_their_geometry_and_the_large_ones_do_not() {
        for entry in &FLASH_TABLE {
            if entry.is_detected() {
                assert_eq!(entry.erase, 0, "{}", entry.label);
            } else {
                assert_eq!(entry.page, 512, "{}", entry.label);
                assert_eq!(entry.erase, 16384, "{}", entry.label);
            }
        }
        assert_eq!(FLASH_TABLE.iter().filter(|e| e.is_detected()).count(), 24);
        assert_eq!(FLASH_TABLE.iter().filter(|e| !e.is_detected()).count(), 20);
    }

    #[test]
    fn the_fitted_part_family_is_in_the_table() {
        // The teardown read `29F32G08CBACA` off the package; its device id is
        // 0xDA, and the table's 3.3 V 8-bit entry for it is runtime-detected.
        let entry = chip_by_id(0xDA).expect("the fitted part's id is in the table");
        assert!(entry.label.contains("3,3V"));
        assert!(!entry.is_16_bit());
        assert!(entry.is_detected());
        assert_eq!(manufacturer(0x2C), Some("Micron"));
    }

    #[test]
    fn the_data_bus_is_eight_pins_and_the_selects_are_seven() {
        assert_eq!(NAND_DATA_PINS.len(), 8);
        assert_eq!(NAND_CHIP_SELECT_PINS.len(), 7);
        assert_eq!(NAND_DATA_PINS[0].kernel_name(), "gpio4b0");
        assert_eq!(NAND_DATA_PINS[7].kernel_name(), "gpio4b7");
        assert_eq!(NAND_CHIP_SELECT_PINS[0].kernel_name(), "gpio0d2");
        assert_eq!(NAND_CHIP_SELECT_PINS[6].kernel_name(), "gpio1a0");
        assert_eq!(NAND_DQS_PIN.kernel_name(), "gpio0a5");
    }

    #[test]
    fn the_controller_window_is_sixteen_kibibytes_at_the_verified_base() {
        assert_eq!(NANDC_BASE, 0x1050_0000);
        assert_eq!(NANDC_SIZE, 0x4000);
        assert_eq!(NANDC_BASE + NANDC_SIZE - 1, 0x1050_3FFF);
    }
}
