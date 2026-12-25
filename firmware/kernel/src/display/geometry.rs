use super::{EbcHal, regs};

/// The ten EBC words a completed reset leaves programmed.
///
/// They are the scan block (0x0C...0x1C) and the window/DSP block (0x20,
/// 0x2C...0x38) -- exactly the two writes prepare_frame makes, so a hit here
/// is a hit on the whole geometry and on nothing else.
pub(super) const GEOMETRY_WORDS: [u16; 10] = [
    regs::SCAN_PARAM_1,
    regs::SCAN_PARAM_2,
    regs::SCAN_PARAM_3,
    regs::SCAN_PARAM_4,
    regs::SCAN_PARAM_5,
    regs::WIN_DSP,
    regs::WIN_DSP_2,
    regs::WIN_DSP_3,
    regs::WIN_DSP_4,
    regs::WIN_DSP_5,
];

/// What the board's own constants say those ten words must hold.
fn geometry_expected() -> [u32; 10] {
    let scan = texet_platform_rk29::ebc::PanelScan::tb176fl().registers();
    let window = texet_platform_rk29::ebc::WinDsp::tb176fl().registers();
    [
        scan[0].1,
        scan[1].1,
        scan[2].1,
        scan[3].1,
        scan[4].1,
        window[0].1,
        window[1].1,
        window[2].1,
        window[3].1,
        window[4].1,
    ]
}

/// The result of reading the geometry back -- three outcomes that must never be
/// collapsed into two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeometryCheck {
    /// All ten words equal the board's own constants.
    Equal,
    /// At least one word holds a value the board does not programme.
    Mismatch {
        offset: u16,
        expected: u32,
        actual: u32,
    },
    /// The block answered with zeros, so it was not observable. A gated block
    /// reads as zeros rather than erroring -- measured on this board's factory
    /// boot. This is **not** a mismatch: the observation did not happen, so the
    /// ordinary Home runs and the ten writes stay.
    Unmeasured,
    /// The bus refused the read. That is a fault of its own, not a value and not
    /// an unobservable block, so it stops Home the way a wrong word does.
    ReadFailed,
}

impl GeometryCheck {
    /// One word for the console.
    pub fn label(self) -> &'static str {
        match self {
            GeometryCheck::Equal => "equal",
            GeometryCheck::Mismatch { .. } => "mismatch",
            GeometryCheck::Unmeasured => "not-measured",
            GeometryCheck::ReadFailed => "read-failed",
        }
    }
}

/// Reads the ten words and classifies them.
pub(super) fn read_geometry<H: EbcHal>(hal: &mut H) -> Result<GeometryCheck, H::Error> {
    let expected = geometry_expected();
    let mut actual = [0u32; 10];
    for (index, offset) in GEOMETRY_WORDS.iter().enumerate() {
        actual[index] = hal.read_reg(*offset)?;
    }
    if actual.iter().all(|word| *word == 0) {
        return Ok(GeometryCheck::Unmeasured);
    }
    for index in 0..GEOMETRY_WORDS.len() {
        if actual[index] != expected[index] {
            return Ok(GeometryCheck::Mismatch {
                offset: GEOMETRY_WORDS[index],
                expected: expected[index],
                actual: actual[index],
            });
        }
    }
    Ok(GeometryCheck::Equal)
}
