use super::regs;

/// Checks the recorded writes against the driver's expected sequence.
///
/// The driver *prepares* the panel (the five scan parameters, the line
/// count, the scan control, the window/DSP geometry, the line count again)
/// and then *updates* it (the DSP word, the image address pair, the address
/// of the frame's buffer, and the control words that end the frame).
///
/// The **order** of the preparation writes is this project's own (the
/// factory writes the scan/window block at probe time and `REG 0x04` at
/// power-up, not per frame); the **ending** — five writes — and the
/// **acknowledge** — five more — are the factory's own, byte for byte
/// (`E-269`, `research/eink/EBC-FRAME-ENDING.md`; `E-270`,
/// `research/eink/wave3/EBC-IRQ.md`), and so are the values: the image
/// address is the buffer's **physical** address (`E-239`).
///
/// The factory does **not** clear the border registers: its
/// `ebc_border_set` is never called, so neither does this driver.
/// What the frame's address pair should hold.
///
/// Every mode but 3 goes through the host transform: the single image address,
/// then a zero, then the frame-start address. Mode 3 is the factory's **image**
/// path: the previous payload and the current one, once, with no zero after
/// them (report §15).
pub(super) enum ImageAddresses {
    /// The transform's path: one address, a zero, then the frame start.
    Single(u32),
    /// Mode 3: previous, current — written exactly once.
    Pair(u32, u32),
}

/// The factory's sequence with the ten scan/window writes left out.
///
/// Accepted **only** for a frame that took the one-shot geometry grant — the
/// full form stays the judge of every other frame, so a driver that quietly
/// stopped writing the geometry could never pass as factory-correct.
pub(super) fn is_factory_sequence_reusing_geometry(
    writes: &[(u16, u32)],
    expected: ImageAddresses,
) -> bool {
    // 19, not the 31 of the full form: the ten scan/window writes are gone,
    // and mode 3's pair is written **once** (the single-address path is the
    // one that writes an address, a zero and then the frame start).
    const REUSED: [u16; 19] = [
        regs::LINE_COUNT,
        regs::SCAN_CTRL,
        regs::LINE_COUNT,
        regs::DSP_CTRL,
        regs::LINE_COUNT,
        regs::IMAGE_ADDR,
        regs::IMAGE_ADDR_2,
        regs::LINE_COUNT,
        regs::IRQ_STATUS,
        regs::DSP_CTRL,
        regs::TOP_CTRL,
        regs::LINE_COUNT,
        regs::TOP_CTRL,
        regs::IRQ_STATUS,
        regs::IRQ_STATUS,
        regs::IRQ_STATUS,
        regs::IRQ_STATUS,
        regs::IRQ_STATUS,
        regs::LINE_COUNT,
    ];
    if writes.len() < REUSED.len() {
        return false;
    }
    for (index, offset) in REUSED.iter().enumerate() {
        if writes[index].0 != *offset {
            return false;
        }
    }
    // The addresses the frame was pointed at are still the ones it got.
    match expected {
        ImageAddresses::Single(address) => writes
            .iter()
            .any(|(offset, value)| *offset == regs::IMAGE_ADDR && *value == address),
        ImageAddresses::Pair(previous, current) => {
            writes
                .iter()
                .any(|(offset, value)| *offset == regs::IMAGE_ADDR && *value == previous)
                && writes
                    .iter()
                    .any(|(offset, value)| *offset == regs::IMAGE_ADDR_2 && *value == current)
        }
    }
}

pub(super) fn is_factory_sequence(writes: &[(u16, u32)], expected: ImageAddresses) -> bool {
    const EXPECTED_OFFSETS: [u16; 31] = [
        // prepare
        regs::SCAN_PARAM_1,
        regs::SCAN_PARAM_2,
        regs::SCAN_PARAM_3,
        regs::SCAN_PARAM_4,
        regs::SCAN_PARAM_5,
        regs::LINE_COUNT,
        regs::SCAN_CTRL,
        regs::WIN_DSP,
        regs::WIN_DSP_2,
        regs::WIN_DSP_3,
        regs::WIN_DSP_4,
        regs::WIN_DSP_5,
        regs::LINE_COUNT,
        // update
        regs::DSP_CTRL,
        regs::LINE_COUNT,
        regs::IMAGE_ADDR,
        regs::IMAGE_ADDR_2,
        regs::LINE_COUNT,
        regs::IMAGE_ADDR,
        regs::IMAGE_ADDR_2,
        // the factory's ending: the control word, the DSP word, the top
        // control word (bit 0 clear), the line count, the top control word
        // again (bit 0 set)
        regs::IRQ_STATUS,
        regs::DSP_CTRL,
        regs::TOP_CTRL,
        regs::LINE_COUNT,
        regs::TOP_CTRL,
        // the factory's acknowledge: five writes to REG 0x3C
        regs::IRQ_STATUS,
        regs::IRQ_STATUS,
        regs::IRQ_STATUS,
        regs::IRQ_STATUS,
        regs::IRQ_STATUS,
        // the completion write
        regs::LINE_COUNT,
    ];
    match expected {
        ImageAddresses::Single(address) => {
            if writes.len() < EXPECTED_OFFSETS.len() {
                return false;
            }
            for (index, offset) in EXPECTED_OFFSETS.iter().enumerate() {
                if writes[index].0 != *offset {
                    return false;
                }
            }
            // The image address is the frame buffer's **physical** address —
            // this kernel has no virtual layer, and the factory's
            // `+0xA0000000` is its own address translation, not a flag
            // (E-239). The second word is zero on this path.
            if writes[18].1 != address || writes[19].1 != 0 {
                return false;
            }
            // The completion write asks for every line.
            writes[30].1 == regs::LINE_COUNT_ALL
        }
        ImageAddresses::Pair(previous, current) => {
            // Mode 3 has **one** address pair and no frame-start write: the
            // frame starts with the ending's last control word.
            const PAIR_OFFSETS: [u16; 29] = [
                regs::SCAN_PARAM_1,
                regs::SCAN_PARAM_2,
                regs::SCAN_PARAM_3,
                regs::SCAN_PARAM_4,
                regs::SCAN_PARAM_5,
                regs::LINE_COUNT,
                regs::SCAN_CTRL,
                regs::WIN_DSP,
                regs::WIN_DSP_2,
                regs::WIN_DSP_3,
                regs::WIN_DSP_4,
                regs::WIN_DSP_5,
                regs::LINE_COUNT,
                regs::DSP_CTRL,
                regs::LINE_COUNT,
                regs::IMAGE_ADDR,
                regs::IMAGE_ADDR_2,
                regs::LINE_COUNT,
                regs::IRQ_STATUS,
                regs::DSP_CTRL,
                regs::TOP_CTRL,
                regs::LINE_COUNT,
                regs::TOP_CTRL,
                regs::IRQ_STATUS,
                regs::IRQ_STATUS,
                regs::IRQ_STATUS,
                regs::IRQ_STATUS,
                regs::IRQ_STATUS,
                regs::LINE_COUNT,
            ];
            if writes.len() < PAIR_OFFSETS.len() {
                return false;
            }
            for (index, offset) in PAIR_OFFSETS.iter().enumerate() {
                if writes[index].0 != *offset {
                    return false;
                }
            }
            writes[15].1 == previous
                && writes[16].1 == current
                && writes[28].1 == regs::LINE_COUNT_ALL
        }
    }
}
