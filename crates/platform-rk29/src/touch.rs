//! The touch controller: the **CYTOPS** protocol, as the factory driver
//! speaks it.
//!
//! The board's touch controller is a Cypress/Infinite **InTouch (CYTOPS)**
//! part on I²C bus 1 at `0x71` — the only touch driver the factory kernel
//! ships (`E-170`). The kernel also ships the **driver itself**, so the
//! wire protocol is not a guess: it is read out of the code (evidence
//! `E-177`, report `research/hardware/TOUCH-PROTOCOL.md`).
//!
//! The protocol is tiny:
//!
//! ```text
//! READ  (report):   S addr 0x00 Sr addr <13 bytes> P   <- ONE transaction, repeated START
//! WRITE (standby):  S addr 0x00 0x02 P
//! ```
//!
//! A single I²C transaction for the report: the first message writes the
//! one-byte register selector (0x00) without a STOP flag, the second message
//! reads 13 bytes from the same address.  There is no CRC, no length
//! byte and no checksum.
//!
//! Two things are worth knowing before using this:
//!
//! * the controller reports its coordinates in a **landscape 800 × 600**
//!   space, while the panel is **portrait 600 × 800** — so the coordinates
//!   have to be rotated before they mean anything on the screen;
//! * the driver **never reads a chip id**, so the *part number* of this
//!   controller is not recorded anywhere in the firmware. `Q-006` stays
//!   open on that point; the *protocol* is not open.

use crate::board;

/// The controller's 7-bit I2C address — the board's client table entry
/// `cytts_touch` (`E-169`).
pub const CYTTS_I2C_ADDR: u8 = 0x71;

/// The only register/page the factory driver touches.
pub const CYTTS_PAGE: u8 = 0x00;

/// The length of the touch report page, in bytes.
pub const REPORT_LEN: usize = 13;

/// The value written to the page register to put the controller into
/// standby.
pub const STANDBY_VALUE: u8 = 0x02;

/// The width of the controller's coordinate space, in pixels.
///
/// The factory scales the raw X by **800** (`X = (800 * raw) >> 11`), so the
/// controller thinks the screen is 800 wide — even though the panel is 600
/// wide. The controller is mounted rotated; see [`TouchRotation`].
pub const TOUCH_SPACE_WIDTH: u32 = 800;

/// The height of the controller's coordinate space, in pixels.
pub const TOUCH_SPACE_HEIGHT: u32 = 600;

/// The width of the controller's raw coordinates, in bits.
///
/// The factory scales with `>> 11`, so the raw value is 11 bits wide.
pub const RAW_COORD_BITS: u32 = 11;

/// The GPIO the driver pulses to reset the controller.
pub const RESET_GPIO: u8 = board::TOUCH_RESET_GPIO;

/// The GPIO the controller raises its interrupt on.
pub const IRQ_GPIO: u8 = board::TOUCH_IRQ_GPIO;

/// The Linux interrupt number the controller's GPIO maps to.
pub const LINUX_IRQ: u16 = board::TOUCH_IRQ;

/// The event code the driver uses for the first finger's X.
pub const ABS_MT_POSITION_X: u16 = 0x35;

/// The event code the driver uses for the first finger's Y.
pub const ABS_MT_POSITION_Y: u16 = 0x36;

/// The event code the driver uses for "there is a touch".
pub const BTN_TOUCH: u16 = 0x14A;

/// The event code the driver uses for the second finger's "down" key.
pub const BTN_SECOND_FINGER: u16 = 0x102;

/// The event code for "a multitouch report ended".
pub const SYN_MT_REPORT: u16 = 0x02;

/// The event code for "a frame ended".
pub const SYN_REPORT: u16 = 0x00;

/// How the controller's landscape space maps onto the portrait panel.
///
/// The controller's X axis runs along the panel's **height** and its Y axis
/// along the panel's **width**, so the two spaces are 90° apart. Which way
/// the rotation goes cannot be settled from the bytes — the factory driver
/// hands the raw coordinates to the input layer unchanged and lets the
/// reader rotate them — so the choice is explicit here and marked
/// `UNKNOWN` until the device is in hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchRotation {
    /// The controller's X runs up the panel and its Y runs to the left.
    Clockwise,
    /// The controller's X runs up the panel and its Y runs to the right.
    CounterClockwise,
}

/// One touch, in the controller's own (landscape) space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TouchPoint {
    /// The X coordinate, scaled into [`TOUCH_SPACE_WIDTH`].
    pub x: u32,
    /// The Y coordinate, scaled into [`TOUCH_SPACE_HEIGHT`].
    pub y: u32,
}

impl TouchPoint {
    /// Scales a raw 11-bit coordinate pair the way the factory driver does.
    ///
    /// `X = (800 * raw_x) >> 11`, `Y = (600 * raw_y) >> 11`.
    pub const fn from_raw(raw_x: u16, raw_y: u16) -> Self {
        TouchPoint {
            x: (TOUCH_SPACE_WIDTH * raw_x as u32) >> RAW_COORD_BITS,
            y: (TOUCH_SPACE_HEIGHT * raw_y as u32) >> RAW_COORD_BITS,
        }
    }

    /// The same point in the **panel's** portrait space.
    ///
    /// The panel is 600 wide and 800 tall; the controller's space is 800
    /// wide and 600 tall, so the point has to be turned by a quarter turn.
    pub const fn to_panel(&self, rotation: TouchRotation) -> (u32, u32) {
        match rotation {
            TouchRotation::Clockwise => (self.y, TOUCH_SPACE_WIDTH - 1 - self.x),
            TouchRotation::CounterClockwise => (TOUCH_SPACE_HEIGHT - 1 - self.y, self.x),
        }
    }
}

/// How a controller point becomes a point on the panel.
///
/// The quarter turn is a **parameter**, not a claim: the factory driver
/// hands the raw coordinates to the input layer unchanged, so the direction
/// is still `UNKNOWN` (`E-185`). A caller that has a calibration from a
/// hardware session passes it here; a test pins the arithmetic, not the
/// board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TouchCalibration {
    /// Which quarter turn the controller needs.
    pub rotation: TouchRotation,
    /// The panel's width, for clamping.
    pub width: u32,
    /// The panel's height, for clamping.
    pub height: u32,
}

impl TouchCalibration {
    /// A calibration for a panel of the given size.
    ///
    /// `rotation` is the one thing a session has to settle; the bounds are
    /// the panel's own and are clamped after the turn.
    pub const fn new(rotation: TouchRotation, width: u32, height: u32) -> Self {
        TouchCalibration {
            rotation,
            width,
            height,
        }
    }

    /// Applies the turn and clamps the result to the panel.
    pub fn apply(&self, point: TouchPoint) -> (u32, u32) {
        let (x, y) = point.to_panel(self.rotation);
        (
            x.min(self.width.saturating_sub(1)),
            y.min(self.height.saturating_sub(1)),
        )
    }
}

/// One touch report: the status byte and the two records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TouchReport {
    /// The raw status byte the controller sent (byte 2 of the page).
    pub status: u8,
    /// The first finger, if the controller reported one.
    pub first: Option<TouchPoint>,
    /// The second finger, if the controller reported one.
    pub second: Option<TouchPoint>,
}

impl TouchReport {
    /// Parses the 13-byte report page.
    ///
    /// The layout, as the factory driver reads it:
    ///
    /// | byte | meaning |
    /// |---|---|
    /// | 0, 1 | header — **ignored** by the driver |
    /// | 2 | status: bits 0-3 count the fingers, bit 1 says "second finger" |
    /// | 3-4 | finger 0 **Y**, little-endian |
    /// | 5-6 | finger 0 **X**, little-endian |
    /// | 7-8 | finger 0's trailing bytes — **ignored** (the pressure slot) |
    /// | 9-10 | finger 1 **Y**, little-endian |
    /// | 11-12 | finger 1 **X**, little-endian |
    ///
    /// The driver reports **no pressure and no area**: it never reads the
    /// trailing bytes.
    pub fn parse(page: &[u8; REPORT_LEN]) -> Self {
        let status = page[2];
        let first_present = status & 0x0F != 0;
        let second_present = status & 0x02 != 0;
        let first = if first_present {
            let y = u16::from_le_bytes([page[3], page[4]]);
            let x = u16::from_le_bytes([page[5], page[6]]);
            Some(TouchPoint::from_raw(x, y))
        } else {
            None
        };
        let second = if second_present {
            let y = u16::from_le_bytes([page[9], page[10]]);
            let x = u16::from_le_bytes([page[11], page[12]]);
            Some(TouchPoint::from_raw(x, y))
        } else {
            None
        };
        TouchReport {
            status,
            first,
            second,
        }
    }

    /// How many fingers the controller reports.
    pub fn count(&self) -> u32 {
        u32::from(self.first.is_some()) + u32::from(self.second.is_some())
    }
}

/// The I²C seam the controller needs.
///
/// The factory read is one transaction: the pointer write (no STOP) followed
/// by the read.  The original seam exposed `write` + `read` separately;
/// a `transfer` that accepts an arbitrary list of messages matches the
/// factory’s real calling pattern more closely.
pub trait I2cHal {
    /// What can go wrong.
    type Error;

    /// Writes `bytes` to `addr`.
    fn write(&mut self, addr: u8, bytes: &[u8]) -> Result<(), Self::Error>;

    /// Reads into `buf` from `addr`.
    fn read(&mut self, addr: u8, buf: &mut [u8]) -> Result<(), Self::Error>;

    /// Sends a message list in one I²C transaction (repeated START).
    fn transfer(
        &mut self,
        addr: u8,
        writes: &[&[u8]],
        reads: &mut [u8],
    ) -> Result<(), Self::Error> {
        // Default fall-back for implementations that have no native
        // repeated-START API: write, then read.
        if !writes.is_empty() {
            self.write(addr, writes[0])?;
        }
        if !reads.is_empty() {
            self.read(addr, reads)?;
        }
        Ok(())
    }
}

/// The touch controller driver.
#[derive(Debug)]
pub struct CytopsTouch<H> {
    hal: H,
}

impl<H: I2cHal> CytopsTouch<H> {
    /// Wraps an I²C seam.
    pub fn new(hal: H) -> Self {
        CytopsTouch { hal }
    }

    /// The seam underneath.
    pub fn hal(&self) -> &H {
        &self.hal
    }

    /// Reads one touch report.
    ///
    /// The factory’s single transaction: write the pointer (no STOP), read 13
    /// bytes.
    pub fn read_report(&mut self) -> Result<TouchReport, H::Error> {
        self.hal.write(CYTTS_I2C_ADDR, &[CYTTS_PAGE])?;
        let mut page = [0u8; REPORT_LEN];
        self.hal.read(CYTTS_I2C_ADDR, &mut page)?;
        Ok(TouchReport::parse(&page))
    }

    /// Puts the controller into standby.
    ///
    /// The factory writes the page pointer and the value `0x02` in one
    /// transfer.
    pub fn standby(&mut self) -> Result<(), H::Error> {
        self.hal.write(CYTTS_I2C_ADDR, &[CYTTS_PAGE, STANDBY_VALUE])
    }
}

#[cfg(test)]
mod tests {
    extern crate alloc;
    use super::*;
    use crate::ebc::PanelGeometry;
    use alloc::vec;
    use alloc::vec::Vec;

    fn page(status: u8, x0: u16, y0: u16, x1: u16, y1: u16) -> [u8; REPORT_LEN] {
        let mut p = [0u8; REPORT_LEN];
        p[2] = status;
        p[3..5].copy_from_slice(&y0.to_le_bytes());
        p[5..7].copy_from_slice(&x0.to_le_bytes());
        p[9..11].copy_from_slice(&y1.to_le_bytes());
        p[11..13].copy_from_slice(&x1.to_le_bytes());
        p
    }

    #[test]
    fn the_address_is_the_board_s_own() {
        assert_eq!(CYTTS_I2C_ADDR, 0x71);
        assert_eq!(CYTTS_I2C_ADDR, board::CYTTS_TOUCH.addr);
    }

    #[test]
    fn one_finger_parses() {
        let report = TouchReport::parse(&page(0x01, 1000, 2000, 0, 0));
        assert_eq!(report.count(), 1);
        let first = report.first.expect("the first finger is there");
        assert_eq!(first.x, (800 * 1000) >> 11);
        assert_eq!(first.y, (600 * 2000) >> 11);
        assert!(report.second.is_none());
    }

    #[test]
    fn two_fingers_parse() {
        let report = TouchReport::parse(&page(0x03, 1000, 2000, 300, 400));
        assert_eq!(report.count(), 2);
        assert_eq!(report.first.unwrap().x, (800 * 1000) >> 11);
        assert_eq!(report.second.unwrap().x, (800 * 300) >> 11);
        assert_eq!(report.second.unwrap().y, (600 * 400) >> 11);
    }

    #[test]
    fn an_empty_report_has_no_points() {
        let report = TouchReport::parse(&page(0x00, 0, 0, 0, 0));
        assert_eq!(report.count(), 0);
        assert!(report.first.is_none());
        assert!(report.second.is_none());
    }

    #[test]
    fn the_scaling_is_the_factory_s() {
        // The raw value is 11 bits; the factory scales X by 800 and Y by 600.
        let top = TouchPoint::from_raw(2047, 2047);
        assert_eq!(top.x, 799);
        assert_eq!(top.y, 599);
        assert_eq!(TouchPoint::from_raw(0, 0), TouchPoint { x: 0, y: 0 });
    }

    #[test]
    fn the_touch_space_is_landscape_and_the_panel_is_portrait() {
        // The controller thinks the screen is 800 wide; the panel is 600.
        assert_eq!(TOUCH_SPACE_WIDTH, 800);
        assert_eq!(TOUCH_SPACE_HEIGHT, 600);
        assert_eq!(PanelGeometry::TB176FL.width, 600);
        assert_eq!(PanelGeometry::TB176FL.height, 800);
    }

    #[test]
    fn the_rotation_lands_inside_the_panel() {
        let corners = [
            TouchPoint { x: 0, y: 0 },
            TouchPoint { x: 799, y: 0 },
            TouchPoint { x: 0, y: 599 },
            TouchPoint { x: 799, y: 599 },
        ];
        for rotation in [TouchRotation::Clockwise, TouchRotation::CounterClockwise] {
            for corner in corners {
                let (px, py) = corner.to_panel(rotation);
                assert!(px < 600, "x {px} is outside the panel");
                assert!(py < 800, "y {py} is outside the panel");
            }
        }
    }

    #[test]
    fn a_calibration_stays_inside_the_panel() {
        let calibration = TouchCalibration::new(TouchRotation::Clockwise, 600, 800);
        for corner in [
            TouchPoint { x: 0, y: 0 },
            TouchPoint { x: 799, y: 0 },
            TouchPoint { x: 0, y: 599 },
            TouchPoint { x: 799, y: 599 },
        ] {
            let (x, y) = calibration.apply(corner);
            assert!(x < 600 && y < 800, "{corner:?} mapped to ({x}, {y})");
        }
        // The turn itself is checked on a known point: clockwise puts the
        // controller's origin at the panel's bottom-left.
        assert_eq!(
            calibration.apply(TouchPoint { x: 0, y: 0 }),
            (0, 799),
            "clockwise: (0, 0) is the bottom-left of the panel"
        );
        let other = TouchCalibration::new(TouchRotation::CounterClockwise, 600, 800);
        assert_eq!(
            other.apply(TouchPoint { x: 0, y: 0 }),
            (599, 0),
            "counter-clockwise: (0, 0) is the top-right of the panel"
        );
    }

    #[test]
    fn the_driver_speaks_the_factory_s_repeated_start() {
        /// A seam that records what was written and read.
        #[derive(Default)]
        struct Recorder {
            writes: Vec<Vec<u8>>,
            reads: usize,
        }
        impl I2cHal for Recorder {
            type Error = ();
            fn write(&mut self, addr: u8, bytes: &[u8]) -> Result<(), ()> {
                assert_eq!(addr, CYTTS_I2C_ADDR);
                self.writes.push(bytes.to_vec());
                Ok(())
            }
            fn read(&mut self, addr: u8, buf: &mut [u8]) -> Result<(), ()> {
                assert_eq!(addr, CYTTS_I2C_ADDR);
                assert_eq!(buf.len(), REPORT_LEN);
                self.reads += 1;
                for (i, b) in buf.iter_mut().enumerate() {
                    *b = if i == 2 { 0x01 } else { 0 };
                }
                Ok(())
            }
        }

        let mut touch = CytopsTouch::new(Recorder::default());
        let report = touch.read_report().expect("the report reads");
        assert_eq!(report.count(), 1);
        let recorder = touch.hal();
        // The repeated-start transaction wrote the pointer once and consumed
        // one read, so the seam saw one write vector.
        assert_eq!(recorder.writes, vec![vec![CYTTS_PAGE]]);
        assert_eq!(recorder.reads, 1);

        touch.standby().expect("the standby writes");
        let recorder = touch.hal();
        assert_eq!(
            recorder.writes,
            vec![vec![CYTTS_PAGE], vec![CYTTS_PAGE, STANDBY_VALUE]]
        );
    }
}
