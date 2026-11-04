//! The verified EBC register map.
//!
//! Every constant here was recovered from the factory kernel and is cited to
//! its evidence. The two evidence classes are:
//!
//! * **factory** — the teXet factory kernel's own board data / disassembled
//!   EBC driver (see `research/eink/EPD-ABI-AND-MODES.md`);
//! * **tree** — the public RK2918 Linux 3.0.8 tree, commit
//!   `39c3d4980d3a7451d5d7e0d7f64feb03f5516d72` (see
//!   `research/rk29-reference/RK2918-PERIPHERAL-MAP.md`).
//!
//! Offsets the factory driver never touches are deliberately absent: an
//! address that is not verified does not appear (ADR 0009).

/// EBC register block base — `"ebc reg"` platform resource in the factory
/// kernel's board data (start `0x10114000`, end `0x10117FFF`, single
/// occurrence in the image). Agrees with the tree's `RK29_EBC_PHYS`
/// (`arch/arm/mach-rk29/include/mach/rk29_iomap.h:60`). Evidence: factory +
/// tree.
pub const EBC_BASE: u32 = 0x1011_4000;

/// EBC register block size — `"ebc reg"` resource extent (16 KiB), same
/// sources as [`EBC_BASE`]. Evidence: factory + tree (`SZ_16K`).
pub const EBC_SIZE: u32 = 0x0000_4000;

/// EBC interrupt number — `"ebc irq"` platform resource (start = end = 47).
/// Agrees with the tree's `IRQ_EBC = RK29XX_IRQ(15)` = 47
/// (`arch/arm/mach-rk29/include/mach/irqs.h`). Evidence: factory + tree.
pub const EBC_IRQ: u16 = 47;

/// Waveform buffer window base — `"ebc buf"` platform resource
/// (`0x6BE00000..0x6BEFFFFF`, 1 MiB, IORESOURCE_MEM). This is the same
/// address the parameter block calls `WAV_ADDR`; the bootloader populates it
/// from NAND. Evidence: factory.
pub const WAVEFORM_WINDOW_BASE: u32 = 0x6BE0_0000;

/// Waveform buffer window size (1 MiB) — `"ebc buf"` resource extent.
/// Evidence: factory.
pub const WAVEFORM_WINDOW_SIZE: u32 = 0x0010_0000;

/// Panel framebuffer window base — the `win1 buf` platform resource in the
/// factory kernel's board data (`0x6BF00000`, 9 MiB). The EBC's image
/// address points here, and the `rk29-fb` driver refuses a frame that does
/// not fit in it ("win1 buf is not enough"). Evidence: factory (board data).
pub const FRAMEBUFFER_WINDOW_BASE: u32 = 0x6BF0_0000;

/// Panel framebuffer window size — the `win1 buf` resource extent (9 MiB).
/// Evidence: factory (board data).
pub const FRAMEBUFFER_WINDOW_SIZE: u32 = 0x0090_0000;

/// Register offset `0x04` — scan/timing control. The factory driver
/// (`ebc_power_set`) writes `(((info[0x94] + 3) >> 2) + info[0x9C] + 5)
/// << 16 | 0x6400 | 3` — on this board the 800 panel dimension and a
/// `0x14` timing constant. Evidence: factory disassembly.
pub const SCAN_CTRL: u16 = 0x04;

/// Register offset `0x08` — DSP control. Written by `ebc_dsp_ctl_set` as
/// `0xC000_0000 | 0x3_0000 | r2 | r3`. Evidence: factory disassembly.
pub const DSP_CTRL: u16 = 0x08;

/// Register offset `0x0C` — first panel-scan/window parameter written by
/// `ebc_panel_scan_set` / `ebc_win_dsp_set`. The driver writes the whole
/// block `0x0C..=0x38` from mode/window data; the per-field semantics below
/// `INFERRED` from the ioctl window plumbing.
pub const SCAN_PARAM_FIRST: u16 = 0x0C;

/// Last offset of the scan/window parameter block (`0x38` inclusive).
pub const SCAN_PARAM_LAST: u16 = 0x38;

/// Register offset `0x20` — window/DSP control. `ebc_win_dsp_set` writes
/// `arg | 0x10400 | 0x3C0` here (`orr r1, r1, #0x10400` /
/// `orr r1, r1, #0x3c0` @`0xC05A1D24`/`0xC05A1D28`). Evidence: factory
/// disassembly.
pub const WIN_DSP: u16 = 0x20;

/// Register offset `0x2C` — window/DSP geometry, first of the four
/// packed field pairs `ebc_win_dsp_set` writes (`field | field << 16`).
/// Evidence: factory disassembly (`str r1, [r2, #0x2c]` @`0xC05A1D58`).
pub const WIN_DSP_2: u16 = 0x2C;

/// Register offset `0x30` — window/DSP geometry, second packed pair.
/// Evidence: factory disassembly (`str r1, [r2, #0x30]` @`0xC05A1D74`).
pub const WIN_DSP_3: u16 = 0x30;

/// Register offset `0x34` — window/DSP geometry, third packed pair; the
/// driver fills it from the *same* field pair as `0x30`.
/// Evidence: factory disassembly (`str r1, [r2, #0x34]` @`0xC05A1D90`).
pub const WIN_DSP_4: u16 = 0x34;

/// Register offset `0x38` — the last register of the scan/window block:
/// `(f9C + fA0 + 1) | ((fA4 + 4) << 16)`. Evidence: factory disassembly
/// (`str r1, [r2, #0x38]` @`0xC05A1DB8`).
pub const WIN_DSP_5: u16 = 0x38;

/// The fixed flags `ebc_win_dsp_set` ORs into [`WIN_DSP`].
pub const WIN_DSP_FLAGS: u32 = 0x1_0400 | 0x03C0;

/// Register offset `0x24` — image source address, first word of the pair
/// written by `ebc_image_addr_set`. Evidence: factory disassembly.
pub const IMAGE_ADDR: u16 = 0x24;

/// Register offset `0x28` — image source address, second word of the pair.
/// Evidence: factory disassembly.
pub const IMAGE_ADDR_2: u16 = 0x28;

/// Register offset `0x3C` — interrupt status / acknowledge. `rk29_ebc_irq`
/// reads it, then clears individual bits by writing them back:
/// `0x40`, `0x80`, `0x100`, `0x10`. Evidence: factory disassembly. The
/// bit names below are `INFERRED`.
pub const IRQ_STATUS: u16 = 0x3C;

/// IRQ-status bit `0x10` — observed acked first/last around the completion
/// path; the factory IRQ handler acks it around the frame-done branch.
/// `INFERRED` name, `VERIFIED` bit.
pub const IRQ_FRAME_DONE: u32 = 0x010;

/// IRQ-status bit `0x40` — acked by `rk29_ebc_irq`. `INFERRED` name,
/// `VERIFIED` bit.
pub const IRQ_BIT_40: u32 = 0x040;

/// IRQ-status bit `0x80` — acked by `rk29_ebc_irq`. `INFERRED` name,
/// `VERIFIED` bit.
pub const IRQ_BIT_80: u32 = 0x080;

/// IRQ-status bit `0x100` — acked by `rk29_ebc_irq`. `INFERRED` name,
/// `VERIFIED` bit.
pub const IRQ_BIT_100: u32 = 0x100;

/// Register offset `0x40` — border control, first of the four registers
/// `0x40/0x44/0x48/0x4C` that `ebc_border_set` clears to 0. Evidence:
/// factory disassembly.
pub const BORDER: u16 = 0x40;

/// Register offset `0x50` — window line count. The driver writes `0xFFFF`
/// ("all lines") after an update completes and when a full-window update is
/// queued. Evidence: factory disassembly.
pub const LINE_COUNT: u16 = 0x50;

/// The `0xFFFF` value the driver writes to [`LINE_COUNT`].
pub const LINE_COUNT_ALL: u32 = 0xFFFF;

/// Fixed flag word of [`SCAN_CTRL`] (bits `0x6400 | 3`), as written by
/// `ebc_power_set`. Evidence: factory disassembly.
pub const SCAN_CTRL_FLAGS: u32 = 0x6403;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_match_the_recovered_map() {
        assert_eq!(EBC_BASE, 0x1011_4000);
        assert_eq!(EBC_SIZE, 0x4000);
        assert_eq!(EBC_IRQ, 47);
        assert_eq!(WAVEFORM_WINDOW_BASE, 0x6BE0_0000);
        assert_eq!(WAVEFORM_WINDOW_SIZE, 0x10_0000);
        assert_eq!(SCAN_CTRL_FLAGS, 0x6403);
    }
}
