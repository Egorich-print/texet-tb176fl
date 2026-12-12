//! Hardware-independent E-Ink engine for the teXet TB-176FL.
//!
//! This crate models what an E-Ink panel *is*, not what a specific controller
//! does with it:
//!
//! * a framebuffer with a known pixel format,
//! * the **last desired image** — what the device last asked the glass to
//!   show, which is what a refresh plan is computed against (the glass
//!   itself cannot be read back, `E-310`),
//! * the set of pixels that changed since the last accepted refresh,
//! * a scheduler that decides *how* to refresh (full / partial / fast mono)
//!   given an intent and the panel's history.
//!
//! Nothing here talks to a controller. The concrete controller driver lives
//! behind the [`PanelBackend`] trait in `texet-eink-compositor`; the host
//! simulator implements the same trait. That separation is what lets the UI,
//! the document renderer and the streaming client be developed and tested long
//! before the physical device is available.
//!
//! # Status
//!
//! Everything in this crate is `host-tested`. No behaviour here has been
//! validated against the real teXet panel — the refresh-mode names below are
//! the generic vocabulary of this panel class, not a claim that the teXet
//! controller implements each of them.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use texet_common::{Dimensions, Gray, Point, Rect};

/// The panel's **calibration pattern** — the image the residual measurement
/// is taken from.
pub mod pattern;

/// Pixel layout of a framebuffer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelFormat {
    /// 1 bit per pixel, packed 8 pixels per byte, 0 = black, 1 = white.
    Mono1,
    /// 4 bits per pixel, packed 2 pixels per byte.
    Gray4,
    /// 8 bits per pixel.
    Gray8,
}

impl PixelFormat {
    pub const fn bits_per_pixel(self) -> u32 {
        match self {
            PixelFormat::Mono1 => 1,
            PixelFormat::Gray4 => 4,
            PixelFormat::Gray8 => 8,
        }
    }

    pub const fn bytes_per_row(self, width: u32) -> usize {
        let bits = width as usize * self.bits_per_pixel() as usize;
        bits.div_ceil(8)
    }

    pub const fn framebuffer_size(self, dims: Dimensions) -> usize {
        self.bytes_per_row(dims.width) * dims.height as usize
    }
}

/// An immutable-by-convention framebuffer.
///
/// The compositor treats frames as values: it produces a new frame and hands it
/// to the scheduler, which compares it against the **panel state** — the
/// picture the driver believes the panel holds. ⚠ That is deliberately **not**
/// the glass: the device cannot read the glass back, so its plan is a
/// difference between two *desired* images
/// (`research/simulator/SIMULATOR-REVIEW.md`, item 2 — and the addendum that
/// says why planning against the glass was refused).
#[derive(Clone, PartialEq, Eq)]
pub struct Frame {
    dims: Dimensions,
    format: PixelFormat,
    data: Vec<u8>,
}

impl fmt::Debug for Frame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Frame")
            .field("dims", &self.dims)
            .field("format", &self.format)
            .field("len", &self.data.len())
            .finish()
    }
}

impl Frame {
    pub fn new(dims: Dimensions, format: PixelFormat) -> Self {
        let data = vec![0; format.framebuffer_size(dims)];
        Frame { dims, format, data }
    }

    pub fn dims(&self) -> Dimensions {
        self.dims
    }

    pub fn format(&self) -> PixelFormat {
        self.format
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    /// Copies another frame's content into this one, **in place**.
    ///
    /// The frame keeps its own buffer: a buffer that is allocated once can
    /// be filled again and again, and the kernel's heap **never frees**
    /// (`firmware/kernel/src/heap.rs`) — so a frame that is replaced by a
    /// clone costs its memory for good, every time.
    ///
    /// Returns `false` when the two frames are not the same picture: the
    /// geometry and the format have to match, or the copy would be a lie.
    pub fn copy_from(&mut self, src: &Frame) -> bool {
        if src.dims != self.dims || src.format != self.format {
            return false;
        }
        self.data.copy_from_slice(&src.data);
        true
    }

    /// Fills the whole frame with a single tone.
    pub fn fill(&mut self, value: Gray) {
        match self.format {
            PixelFormat::Mono1 => {
                let byte = if value.is_black() { 0x00 } else { 0xFF };
                self.data.fill(byte);
            }
            PixelFormat::Gray4 => {
                let byte = value.0 & 0x0F;
                self.data.fill(byte | (byte << 4));
            }
            PixelFormat::Gray8 => {
                self.data.fill(value.to_u8());
            }
        }
    }

    /// Reads one pixel as a 4-bit grayscale sample.
    pub fn get(&self, p: Point) -> Option<Gray> {
        if p.x >= self.dims.width || p.y >= self.dims.height {
            return None;
        }
        let row = p.y as usize * self.format.bytes_per_row(self.dims.width);
        let idx = row + p.x as usize * self.format.bits_per_pixel() as usize / 8;
        let byte = *self.data.get(idx)?;
        Some(match self.format {
            PixelFormat::Mono1 => {
                let bit = (byte >> (7 - (p.x % 8))) & 1;
                if bit == 1 { Gray::WHITE } else { Gray::BLACK }
            }
            PixelFormat::Gray4 => {
                if p.x.is_multiple_of(2) {
                    Gray(byte & 0x0F)
                } else {
                    Gray(byte >> 4)
                }
            }
            PixelFormat::Gray8 => Gray::from_u8(byte),
        })
    }

    /// Writes one pixel.
    pub fn set(&mut self, p: Point, value: Gray) {
        if p.x >= self.dims.width || p.y >= self.dims.height {
            return;
        }
        let row = p.y as usize * self.format.bytes_per_row(self.dims.width);
        let idx = row + p.x as usize * self.format.bits_per_pixel() as usize / 8;
        match self.format {
            PixelFormat::Mono1 => {
                let bit = 1u8 << (7 - (p.x % 8));
                if value.is_black() {
                    self.data[idx] &= !bit;
                } else {
                    self.data[idx] |= bit;
                }
            }
            PixelFormat::Gray4 => {
                if p.x.is_multiple_of(2) {
                    self.data[idx] = (self.data[idx] & 0xF0) | (value.0 & 0x0F);
                } else {
                    self.data[idx] = (self.data[idx] & 0x0F) | ((value.0 & 0x0F) << 4);
                }
            }
            PixelFormat::Gray8 => {
                self.data[idx] = value.to_u8();
            }
        }
    }

    /// Fills a rectangle with a tone.
    pub fn fill_rect(&mut self, r: Rect, value: Gray) {
        let r = r.clip_to(self.dims.width, self.dims.height);
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                self.set(Point::new(x, y), value);
            }
        }
    }

    /// Copies `src` into this frame at `(x, y)`, clipping to the destination.
    pub fn blit(&mut self, src: &Frame, x: i64, y: i64) {
        for sy in 0..src.dims.height {
            for sx in 0..src.dims.width {
                let Some(v) = src.get(Point::new(sx, sy)) else {
                    continue;
                };
                let dx = x + sx as i64;
                let dy = y + sy as i64;
                if dx < 0 || dy < 0 {
                    continue;
                }
                self.set(Point::new(dx as u32, dy as u32), v);
            }
        }
    }

    /// Converts to a 1-bit frame using ordered (Bayer) dithering.
    ///
    /// Dithering is what lets a grayscale document stay legible on a truly
    /// monochrome panel without a grayscale waveform.
    pub fn to_mono_dithered(&self) -> Frame {
        let mut out = Frame::new(self.dims, PixelFormat::Mono1);
        for y in 0..self.dims.height {
            for x in 0..self.dims.width {
                let Some(v) = self.get(Point::new(x, y)) else {
                    continue;
                };
                let threshold = bayer_threshold(x, y);
                // v is 0..15 (0=black). Higher threshold => more likely white.
                let level = v.0 as u32 * 17; // scale 0..15 -> 0..255
                // Ordered dithering compares the level against the cell's
                // threshold: a pixel is white when it is *brighter* than the
                // threshold. The thresholds span 2..=254 (BAYER*4+2), so black
                // (level 0) stays black everywhere and white (level 255) stays
                // white everywhere.
                let white = level > threshold;
                out.set(
                    Point::new(x, y),
                    if white { Gray::WHITE } else { Gray::BLACK },
                );
            }
        }
        out
    }

    /// Converts to a 1-bit frame with a hard threshold (no dithering).
    pub fn to_mono_threshold(&self, threshold: Gray) -> Frame {
        let mut out = Frame::new(self.dims, PixelFormat::Mono1);
        for y in 0..self.dims.height {
            for x in 0..self.dims.width {
                let Some(v) = self.get(Point::new(x, y)) else {
                    continue;
                };
                out.set(
                    Point::new(x, y),
                    if v >= threshold {
                        Gray::WHITE
                    } else {
                        Gray::BLACK
                    },
                );
            }
        }
        out
    }
}

/// 8x8 ordered (Bayer) dithering matrix, normalised to 0..255.
fn bayer_threshold(x: u32, y: u32) -> u32 {
    const BAYER: [u32; 64] = [
        0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38,
        60, 28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57,
        25, 15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21,
    ];
    let idx = ((y % 8) * 8 + (x % 8)) as usize;
    (BAYER[idx] * 4) + 2
}

/// A set of dirty rectangles, kept merged to avoid overlapping updates.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DirtyRegions {
    rects: Vec<Rect>,
}

impl DirtyRegions {
    pub fn new() -> Self {
        DirtyRegions { rects: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.rects.is_empty()
    }

    /// Empties the set **in place**, keeping the vector's storage.
    ///
    /// A compositor that is reused for a second experiment must not carry
    /// the first one's dirty rectangles into the second plan. Dropping the
    /// whole set would give the storage back to an allocator that never
    /// frees it; clearing keeps the memory and forgets the regions.
    pub fn clear(&mut self) {
        self.rects.clear();
    }

    pub fn len(&self) -> usize {
        self.rects.len()
    }

    pub fn rects(&self) -> &[Rect] {
        &self.rects
    }

    /// Adds a rectangle, merging it with any overlapping existing rectangle.
    ///
    /// Merging is deliberate: the panel receives one waveform application over
    /// a region, and overlapping rectangles would cause the controller to apply
    /// the waveform twice in the overlap.
    ///
    /// The merge happens **in place**. It used to build a fresh vector for
    /// every insert, which made the set quadratic in *memory* as well as in
    /// time: inserting `n` rectangles allocated `n` vectors of growing size,
    /// so the last insert alone wanted `n` rectangles' worth of memory and
    /// the whole sequence wanted the sum of them. On the host that is
    /// merely wasteful; on the kernel's bump allocator — where nothing is
    /// ever freed — it is fatal, and a 600×800 screen with a user interface
    /// on it is enough to exhaust a sixteen-megabyte heap.
    pub fn add(&mut self, r: Rect) {
        if r.is_empty() {
            return;
        }
        let mut merged = r;
        // The rectangles that do not intersect `merged` keep their place and
        // their order; the ones that do are folded into `merged`, which is
        // then appended. This is the same result the copy-and-rebuild
        // produced, without the copy.
        let mut kept = 0usize;
        for index in 0..self.rects.len() {
            let existing = self.rects[index];
            if existing.intersects(&merged) {
                merged = merged.union(&existing);
            } else {
                self.rects[kept] = existing;
                kept += 1;
            }
        }
        self.rects.truncate(kept);
        self.rects.push(merged);
    }

    pub fn union_with(&mut self, other: &DirtyRegions) {
        for r in &other.rects {
            self.add(*r);
        }
    }

    /// The bounding box of all regions.
    pub fn bounds(&self) -> Rect {
        let mut acc = Rect::EMPTY;
        for r in &self.rects {
            acc = acc.union(r);
        }
        acc
    }

    /// Total number of pixels covered (regions are disjoint after merging).
    pub fn area(&self) -> u64 {
        self.rects.iter().map(|r| r.area()).sum()
    }

    /// Removes regions fully contained in `other`.
    pub fn subtract(&mut self, other: &DirtyRegions) {
        let mut out = Vec::with_capacity(self.rects.len());
        for r in &self.rects {
            let mut remaining = *r;
            for o in &other.rects {
                if remaining.is_empty() {
                    break;
                }
                let inter = remaining.intersection(o);
                if inter.is_empty() {
                    continue;
                }
                // Only handle the common case: the overlap covers a band, so we
                // split the remainder into up to four rectangles.
                remaining = subtract_rect(remaining, inter);
            }
            if !remaining.is_empty() {
                out.push(remaining);
            }
        }
        self.rects = out;
    }
}

/// Subtracts `hole` from `r`, returning up to four disjoint rectangles.
fn subtract_rect(r: Rect, hole: Rect) -> Rect {
    // We only ever subtract a hole that is aligned to the same grid, and we
    // conservatively return the largest remaining band. If the hole splits the
    // rectangle in a complex way we fall back to the full rectangle minus the
    // hole's vertical span, which is still correct (never over-covers).
    if hole.right() <= r.x || hole.x >= r.right() || hole.bottom() <= r.y || hole.y >= r.bottom() {
        return r;
    }
    let top = r.y;
    let bottom = r.bottom();
    let left = r.x;
    let right = r.right();
    if hole.y <= top && hole.bottom() >= bottom {
        // Hole spans the full height: keep the left or right band.
        if hole.x <= left {
            return Rect::from_edges(hole.right(), top, right, bottom);
        }
        if hole.right() >= right {
            return Rect::from_edges(left, top, hole.x, bottom);
        }
        return r; // hole is strictly inside: cannot split into one rect
    }
    if hole.x <= left && hole.right() >= right {
        return Rect::from_edges(left, hole.bottom(), right, bottom);
    }
    r
}

/// What the application wants from a refresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshIntent {
    /// Latency-critical: cursor movement, menu flashes.
    Interactive,
    /// Balanced: scrolling text.
    Fast,
    /// Quality matters more than latency: page turns, diagrams.
    Quality,
    /// Force a full-panel refresh and reset the residual image.
    Full,
}

/// The physical update mechanism that will be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshMode {
    /// Full-panel update with a full waveform. Clears residual images.
    Full,
    /// Partial update over a region with a partial waveform. Fast, but leaves
    /// ghosting that accumulates.
    Partial,
    /// Two-level update. Fastest, lowest contrast, most ghosting.
    FastMono,
}

/// Which of the controller's two update mechanisms runs — the distinction
/// the RK2918 datasheet draws for its EPD block (direct mode vs LUT mode).
/// `INFERRED` per refresh mode (which mode uses which is not yet recovered
/// from the factory driver); the axes themselves are datasheet facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaveformClass {
    /// The controller reads precomputed drive polarity straight from the
    /// image buffer (fast, low-colour-count paths).
    Direct,
    /// The controller computes drive polarity through the programmable
    /// waveform LUT (grey-level paths).
    Lut,
}

/// Full-panel rewrite vs differential update — the datasheet's second
/// distinction (all-update mode vs diff-update mode).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateKind {
    /// Every pixel of the region is driven.
    Full,
    /// Only pixels that changed are driven.
    Differential,
}

/// The hardware mechanism a refresh plan will actually engage.
///
/// This is the *mechanism* half of the policy/mechanism split: the scheduler
/// decides *whether* to refresh fully, and this structure names what the
/// panel will physically run. `phases` is the waveform's phase count — the
/// recovered factory driver decomposes every waveform record into
/// `phases × 16 grey levels × u32`, so the phase count is the physical
/// length of an update; per-mode phase counts arrive with the waveform blob
/// and are `BLOCKED_HARDWARE` until then (the defaults below are the
/// structural minimums, see `MechanismProfile::for_refresh_mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MechanismProfile {
    pub class: WaveformClass,
    pub kind: UpdateKind,
    /// How many phases the refresh drives the panel through.
    pub phases: u8,
    /// Whether `phases` is the panel's **measured** count (the real waveform
    /// says so) or the structural estimate of [`PhaseCounts::STRUCTURAL`].
    pub measured: bool,
}

impl MechanismProfile {
    /// Grey levels the panel's LUT addresses (RK2918 EPD: up to 16).
    pub const LEVELS: u8 = 16;

    /// The default mechanism for each generic refresh mode. The phase
    /// counts are structural: the fast mono path is a single-phase direct
    /// drive (two levels need no LUT), the partial path is the shortest
    /// multi-phase differential waveform (2), and the full waveform
    /// traverses all 16 grey levels.
    pub const fn for_refresh_mode(mode: RefreshMode) -> Self {
        match mode {
            RefreshMode::Full => MechanismProfile {
                class: WaveformClass::Lut,
                kind: UpdateKind::Full,
                phases: Self::LEVELS,
                measured: false,
            },
            RefreshMode::Partial => MechanismProfile {
                class: WaveformClass::Lut,
                kind: UpdateKind::Differential,
                phases: 2,
                measured: false,
            },
            RefreshMode::FastMono => MechanismProfile {
                class: WaveformClass::Direct,
                kind: UpdateKind::Differential,
                phases: 1,
                measured: false,
            },
        }
    }

    /// The mechanism of a mode whose **real** phase count the panel
    /// reported — the count the vendor waveform carries in its records.
    pub const fn with_measured_phases(mode: RefreshMode, phases: u8) -> Self {
        match mode {
            RefreshMode::Full => MechanismProfile {
                class: WaveformClass::Lut,
                kind: UpdateKind::Full,
                phases,
                measured: true,
            },
            RefreshMode::Partial => MechanismProfile {
                class: WaveformClass::Lut,
                kind: UpdateKind::Differential,
                phases,
                measured: true,
            },
            RefreshMode::FastMono => MechanismProfile {
                class: WaveformClass::Direct,
                kind: UpdateKind::Differential,
                phases,
                measured: true,
            },
        }
    }
}

/// How many phases the panel is driven through, per refresh mode.
///
/// These are **facts about the panel**, not guesses: the vendor waveform
/// carries the count in every record (`ldrb r6, [r3, r2]` @`0xC05A0960`) and
/// the driver scales it by 64 into the final LUT buffer. The counts depend
/// on the panel temperature, so they are supplied per refresh the same way
/// the battery and temperature are (see [`PanelState::set_conditions`] and
/// [`PanelState::set_phase_counts`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhaseCounts {
    /// Phases a full refresh runs.
    pub full: u8,
    /// Phases a partial (differential) refresh runs.
    pub partial: u8,
    /// Phases the fast monochrome pass runs.
    pub fast_mono: u8,
}

impl PhaseCounts {
    /// The structural estimate, used when the panel's real counts are
    /// unknown: a full refresh traverses all 16 grey levels, a partial one
    /// is the shortest multi-phase differential waveform, and the fast mono
    /// path is a single-phase direct drive.
    pub const STRUCTURAL: Self = Self {
        full: MechanismProfile::LEVELS,
        partial: 2,
        fast_mono: 1,
    };

    /// The count for one refresh mode.
    pub const fn for_mode(self, mode: RefreshMode) -> u8 {
        match mode {
            RefreshMode::Full => self.full,
            RefreshMode::Partial => self.partial,
            RefreshMode::FastMono => self.fast_mono,
        }
    }
}

/// The waveform table that a controller would apply for a given mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaveformProfile {
    /// Full update waveform (the panel is driven through all its levels).
    Full,
    /// Partial/du waveform that only pushes the pixels that changed.
    Partial,
    /// Fast two-level waveform.
    Fast,
}

/// Which waveforms the panel actually has.
///
/// The mission forbids enabling a fast mode without a correct waveform: a
/// refresh driven by the wrong waveform bakes the wrong levels into the
/// glass and there is no way back. The scheduler therefore has to be told what
/// the panel has, and degrades to the slowest available mode otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaveformAvailability {
    /// The full-panel waveform (16 grey levels).
    pub full: bool,
    /// The partial / differential waveform.
    pub partial: bool,
    /// The fast two-level monochrome waveform.
    pub fast: bool,
}

impl WaveformAvailability {
    /// Everything available — the *model* panel (host simulator, companion
    /// preview) has all three by construction.
    pub const ALL: Self = Self {
        full: true,
        partial: true,
        fast: true,
    };

    /// Nothing available: no refresh may be driven. This is the honest
    /// default for a real panel whose waveform table has not been read yet.
    pub const NONE: Self = Self {
        full: false,
        partial: false,
        fast: false,
    };

    /// Whether the given waveform profile can be driven.
    pub const fn has(self, profile: WaveformProfile) -> bool {
        match profile {
            WaveformProfile::Full => self.full,
            WaveformProfile::Partial => self.partial,
            WaveformProfile::Fast => self.fast,
        }
    }
}

/// The **last desired image** — what the device last asked the glass to show.
///
/// The scheduler needs this to decide whether a partial update is safe: a
/// panel that has only ever seen partial updates accumulates ghosting, and at
/// some point a full update is required regardless of what the application
/// asked for.
///
/// ⇒ **this is not what the glass shows.** The device cannot read the glass
/// back, so the plan is a difference between two *desired* images, never a
/// comparison against the glass's residual (`E-310`). The residual — the
/// ghost — belongs in the *picture*, and the compositor's backend models it
/// there.
#[derive(Clone, PartialEq, Eq)]
pub struct PanelState {
    dims: Dimensions,
    /// The **last desired image** — the tones the device last asked the glass
    /// to show. Not what the glass shows: the glass cannot be read back
    /// (`E-310`).
    pixels: Vec<Gray>,
    /// Milliseconds since boot when the last full refresh happened.
    last_full_refresh_ms: u64,
    /// Number of partial refreshes since the last full refresh.
    partial_refreshes_since_full: u32,
    /// Refresh counter handed to the controller.
    refresh_counter: u32,
    /// Consecutive failed refreshes. Reset by every successful refresh.
    consecutive_failures: u32,
    /// Whether the battery is high enough for a refresh. The caller supplies
    /// this: the factory driver checks it through the SoC's ADC
    /// (`rk29_adc_ebc_battery_check`), because an E-Ink refresh is long and
    /// draws real current, and one that starts at a low battery and finishes
    /// flat can leave permanent artefacts in the glass.
    battery_ok: bool,
    /// The panel temperature in degrees Celsius. The vendor's waveform tables
    /// are indexed over 0..=49 °C (`epd_lut_data_get` clamps the range), so
    /// outside it the correct waveform does not exist.
    temperature_c: i32,
    /// How many phases each refresh mode drives the panel through. Filled in
    /// by the caller from the panel's real waveform; the structural estimate
    /// until then.
    phase_counts: PhaseCounts,
    /// Whether the panel has been declared faulted and must not be driven
    /// again until something clears it. See [`RefreshScheduler::report_failure`].
    safe_state: bool,
}

impl fmt::Debug for PanelState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PanelState")
            .field("dims", &self.dims)
            .field("last_full_refresh_ms", &self.last_full_refresh_ms)
            .field(
                "partial_refreshes_since_full",
                &self.partial_refreshes_since_full,
            )
            .field("refresh_counter", &self.refresh_counter)
            .field("consecutive_failures", &self.consecutive_failures)
            .field("safe_state", &self.safe_state)
            .field("battery_ok", &self.battery_ok)
            .field("temperature_c", &self.temperature_c)
            .field("phase_counts", &self.phase_counts)
            .finish()
    }
}

impl PanelState {
    pub fn new(dims: Dimensions) -> Self {
        let mut pixels = Vec::new();
        pixels.resize(dims.area() as usize, Gray::WHITE);
        PanelState {
            dims,
            consecutive_failures: 0,
            safe_state: false,
            battery_ok: true,
            // The project's nominal panel temperature. The number itself does
            // not change any decision here — the range check is 0…49 °C — but
            // it is the **same** number the kernel plans with and the
            // simulator models with, so nobody has to wonder which one this
            // is (`E-300`).
            temperature_c: 22,
            phase_counts: PhaseCounts::STRUCTURAL,
            pixels,
            last_full_refresh_ms: 0,
            partial_refreshes_since_full: 0,
            refresh_counter: 0,
        }
    }

    pub fn dims(&self) -> Dimensions {
        self.dims
    }

    /// Returns the panel state to a **fresh boot's**: white, no history, no
    /// fault.
    ///
    /// The pixels are filled in place — the buffer is a whole frame and the
    /// kernel's heap never frees it. The counters are cleared with it: a
    /// second experiment that inherited `safe_state` or
    /// `consecutive_failures` from the first would refuse its frame for a
    /// reason that no longer exists, and one that inherited the previous
    /// picture would plan against a glass it is not looking at.
    pub fn reset_for_new_experiment(&mut self) {
        self.pixels.fill(Gray::WHITE);
        self.last_full_refresh_ms = 0;
        self.partial_refreshes_since_full = 0;
        self.refresh_counter = 0;
        self.consecutive_failures = 0;
        self.safe_state = false;
    }

    /// The device's memory of what it last asked the glass to show.
    ///
    /// This is the **last desired image**, not the glass's residual: the
    /// device cannot read the glass back, so the plan is computed against the
    /// desired images and never against the ghost (`E-310`). Setting it
    /// wholesale is what a completed refresh does, and what a caller needs
    /// when it is setting up a state to measure against.
    pub fn set_image(&mut self, desired: &Frame) {
        for y in 0..desired.dims().height {
            for x in 0..desired.dims().width {
                let p = Point::new(x, y);
                if let Some(g) = desired.get(p) {
                    self.set_pixel(p, g);
                }
            }
        }
    }

    pub fn last_full_refresh_ms(&self) -> u64 {
        self.last_full_refresh_ms
    }

    pub fn partial_refreshes_since_full(&self) -> u32 {
        self.partial_refreshes_since_full
    }

    /// Consecutive failed refreshes since the last success.
    pub fn consecutive_failures(&self) -> u32 {
        self.consecutive_failures
    }

    /// The temperature band the vendor's waveform tables cover (0..=49 °C).
    pub const TEMPERATURE_RANGE_C: (i32, i32) = (0, 49);

    /// Sets the conditions the caller knows about: battery health and panel
    /// temperature. Both are preconditions for a refresh.
    pub fn set_conditions(&mut self, battery_ok: bool, temperature_c: i32) {
        self.battery_ok = battery_ok;
        self.temperature_c = temperature_c;
    }

    /// Whether the battery is high enough for a refresh.
    pub fn battery_ok(&self) -> bool {
        self.battery_ok
    }

    /// The panel temperature in degrees Celsius.
    pub fn temperature_c(&self) -> i32 {
        self.temperature_c
    }

    /// Whether the temperature is inside the band the waveform covers.
    pub fn temperature_in_range(&self) -> bool {
        let (lo, hi) = Self::TEMPERATURE_RANGE_C;
        (lo..=hi).contains(&self.temperature_c)
    }

    /// Sets the panel's **measured** phase counts — how many phases each
    /// refresh mode drives the panel through.
    ///
    /// The vendor waveform carries the count in every record, and the count
    /// depends on the panel temperature, so the caller refreshes it together
    /// with [`PanelState::set_conditions`]. Until it does, the structural
    /// estimate ([`PhaseCounts::STRUCTURAL`]) is used.
    pub fn set_phase_counts(&mut self, counts: PhaseCounts) {
        self.phase_counts = counts;
    }

    /// The phase counts the panel reported.
    pub fn phase_counts(&self) -> PhaseCounts {
        self.phase_counts
    }

    /// Whether the panel is in the **safe state**: it must not be driven again
    /// until the fault is cleared. The panel's residual image is then unknown,
    /// which is exactly why no further update may be attempted.
    pub fn in_safe_state(&self) -> bool {
        self.safe_state
    }

    pub fn refresh_counter(&self) -> u32 {
        self.refresh_counter
    }

    /// Tone of a panel pixel.
    pub fn pixel(&self, p: Point) -> Option<Gray> {
        if p.x >= self.dims.width || p.y >= self.dims.height {
            return None;
        }
        self.pixels
            .get(p.y as usize * self.dims.width as usize + p.x as usize)
            .copied()
    }

    fn set_pixel(&mut self, p: Point, g: Gray) {
        if p.x >= self.dims.width || p.y >= self.dims.height {
            return;
        }
        let idx = p.y as usize * self.dims.width as usize + p.x as usize;
        if let Some(slot) = self.pixels.get_mut(idx) {
            *slot = g;
        }
    }
}

/// The result of scheduling a refresh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshPlan {
    pub mode: RefreshMode,
    pub waveform: WaveformProfile,
    /// The hardware mechanism this plan engages (policy → mechanism
    /// mapping). Backends that understand the controller's real vocabulary
    /// consume this instead of guessing from [`RefreshMode`].
    pub mechanism: MechanismProfile,
    /// Region the panel should be driven over.
    pub region: Rect,
    /// Number of pixels that actually differ from the panel's last committed
    /// picture — the **device's** diff, not a diff against the glass.
    pub changed_pixels: u64,
    /// Number of pixels the panel will be driven over.
    pub driven_pixels: u64,
    /// Estimated physical refresh time in milliseconds.
    pub estimated_ms: u32,
    /// Whether the plan escalates to a full refresh against the application's
    /// intent (because ghosting accumulated or the request asked for it).
    pub escalated_to_full: bool,
    /// Whether the panel may be driven at all.
    ///
    /// `false` means the panel has no usable waveform for this plan: the
    /// scheduler could not produce a valid update and the panel must not be
    /// touched. See [`RefreshScheduler::plan`].
    pub update_possible: bool,
}

/// Scheduling policy for the E-Ink refresh scheduler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchedulerPolicy {
    /// Maximum number of partial refreshes before a full refresh is forced.
    pub max_partials_before_full: u32,
    /// Maximum age of the residual image before a full refresh is forced.
    ///
    /// ⚠ **Inert until something ticks the clock.** The age is measured
    /// against the scheduler's own `now_ms`, which only moves when the
    /// caller calls [`texet_eink_compositor::Compositor::tick`] — and
    /// **nothing does**: the host CLI is a one-shot preview, the
    /// benchmark suite is deliberately clock-free, and the device has **no
    /// tick source yet** (`Milestone::TimerReady` is still pending). The
    /// escalation by *count* ([`SchedulerPolicy::max_partials_before_full`])
    /// is the one that fires.
    pub max_residual_age_ms: u64,
    /// Above this number of changed pixels a partial update stops paying off.
    pub partial_update_pixel_threshold: u64,
    /// The **anchor** of the placeholder duration: one full-panel refresh,
    /// in milliseconds.
    ///
    /// Every other mode's estimate is this one **shaped by the phase counts
    /// the plan actually runs** — and that is not a detail. On this board the
    /// full and the partial refresh read the **same** waveform row (`0xD1`,
    /// 54 phases at 22 °C, `E-280`, `E-298`), so they cost the **same**, and
    /// the fast monochrome pass runs **ten** phases of the same price. The
    /// three placeholders this replaced — 1200, 180 and 90 — said that a
    /// partial refresh is six times faster than a full one: true of E Ink
    /// panels in general, and **false of this board**, where nothing at the
    /// controller distinguishes the two and only what the driver carries
    /// does.
    ///
    /// ⚠ **It is a placeholder, not a measurement.** The price of one phase
    /// is what the board has to say ([`measured_phase_ms`]), and that number
    /// does not exist yet.
    pub full_refresh_ms: u32,
    /// The **measured** cost of one phase, in milliseconds — `None` when the
    /// panel has never been measured.
    ///
    /// This is what turns the refresh's duration from a **constant** into a
    /// **cost model**: the estimate becomes the phase count times the price
    /// of a phase. The price is measured on the board, between the `GO` word
    /// and the frame-done bit (`E-295`).
    ///
    /// Until it exists, the estimate is [`full_refresh_ms`] shaped by the
    /// same phase counts — the shape is the board's, the absolute is a
    /// placeholder. When a measurement exists it wins, and it is applied
    /// **only** when the phase count is the panel's own: the measured price
    /// is the price of one phase of *that* table, and multiplying it by a
    /// structural phase count would compare two different things.
    pub measured_phase_ms: Option<u32>,
    /// The panel's **declared** frame rate, in hertz — the rate its own
    /// datasheet states (`E-306`) — or `None` when it is not known.
    ///
    /// This is the **prediction** that stands in for the measurement until the
    /// board has been measured: the waveform's phases are applied at the
    /// panel's declared rate, so a refresh of `n` phases takes `n / rate`
    /// seconds. It is a *published* number rather than a typed-in one, and it
    /// is **falsifiable** — the board's own measurement either agrees with it
    /// or refutes it, and the measurement wins.
    ///
    /// It is used **only** when the phase count is the panel's own: the
    /// declared rate describes the panel's waveform, and multiplying it by a
    /// structural phase count would compare two different things.
    pub declared_refresh_hz: Option<u32>,
    /// Consecutive failed refreshes after which the panel is put into the
    /// **safe state** and must not be driven again.
    ///
    /// The mission requires a safe state on a failed update: a panel whose
    /// state is unknown must not be driven blindly, because a partial refresh
    /// against an unknown residual image can leave permanent artefacts.
    pub max_consecutive_failures: u32,
    /// Which waveforms the panel actually has.
    ///
    /// `Default` is [`WaveformAvailability::ALL`], which describes a *model*
    /// panel (the host simulator and the companion preview). On real hardware
    /// this must be set from the device's own waveform table before anything is
    /// driven — the fallback in [`RefreshScheduler::plan`] then guarantees that
    /// a fast mode is never used without a waveform.
    pub available_waveforms: WaveformAvailability,
}

impl Default for SchedulerPolicy {
    fn default() -> Self {
        SchedulerPolicy {
            max_partials_before_full: 12,
            max_residual_age_ms: 30_000,
            partial_update_pixel_threshold: 120_000,
            full_refresh_ms: 1_200,
            measured_phase_ms: None,
            declared_refresh_hz: None,
            max_consecutive_failures: 3,
            available_waveforms: WaveformAvailability::ALL,
        }
    }
}

/// Decides how a frame should be pushed to the panel.
#[derive(Debug, Clone, Copy)]
pub struct RefreshScheduler {
    policy: SchedulerPolicy,
}

impl Default for RefreshScheduler {
    fn default() -> Self {
        RefreshScheduler::new(SchedulerPolicy::default())
    }
}

impl RefreshScheduler {
    pub fn new(policy: SchedulerPolicy) -> Self {
        RefreshScheduler { policy }
    }

    pub fn policy(&self) -> &SchedulerPolicy {
        &self.policy
    }

    /// Reports that a refresh failed.
    ///
    /// After [`SchedulerPolicy::max_consecutive_failures`] consecutive failures
    /// the panel is put into the **safe state**: its residual image is unknown,
    /// so no further update may be driven until the fault is cleared. The panel
    /// keeps showing whatever it was showing; the failure is surfaced, not
    /// papered over.
    pub fn report_failure(&self, panel: &mut PanelState) {
        panel.consecutive_failures = panel.consecutive_failures.saturating_add(1);
        if panel.consecutive_failures >= self.policy.max_consecutive_failures {
            panel.safe_state = true;
        }
    }

    /// Reports that a refresh succeeded: the failure counter is cleared and the
    /// safe state is lifted.
    pub fn report_success(&self, panel: &mut PanelState) {
        panel.consecutive_failures = 0;
        panel.safe_state = false;
    }

    /// Whether the panel is currently in the safe state.
    pub fn in_safe_state(&self, panel: &PanelState) -> bool {
        panel.safe_state
    }

    /// Clears the safe state without a successful refresh. This is an explicit,
    /// deliberate act: it re-enables driving a panel whose state is unknown.
    pub fn clear_safe_state(&self, panel: &mut PanelState) {
        panel.safe_state = false;
        panel.consecutive_failures = 0;
    }

    /// Compares `desired` against the panel's **last desired image** and
    /// produces a refresh plan.
    ///
    /// The plan is the **device's** plan: the glass cannot be read back, so
    /// the difference is between two *desired* images — never between a
    /// desired image and the glass's residual (`E-310`). The residual belongs
    /// in the *picture*, and the compositor's backend models it there.
    ///
    /// `now_ms` is a monotonic millisecond counter supplied by the caller; the
    /// scheduler never reads a clock itself, which keeps it testable and
    /// free of platform dependencies.
    pub fn plan(
        &self,
        panel: &PanelState,
        desired: &Frame,
        intent: RefreshIntent,
        now_ms: u64,
    ) -> RefreshPlan {
        let diff = diff_regions(panel, desired);
        let bounds = desired.dims().bounds();
        let changed_pixels = diff.area();

        let residual_age = now_ms.saturating_sub(panel.last_full_refresh_ms);
        let ghosting_pressure = panel.partial_refreshes_since_full
            >= self.policy.max_partials_before_full
            || residual_age >= self.policy.max_residual_age_ms;

        let (mut mode, mut waveform) = match intent {
            RefreshIntent::Full => (RefreshMode::Full, WaveformProfile::Full),
            RefreshIntent::Interactive => (RefreshMode::FastMono, WaveformProfile::Fast),
            RefreshIntent::Fast => (RefreshMode::Partial, WaveformProfile::Partial),
            RefreshIntent::Quality => (RefreshMode::Full, WaveformProfile::Full),
        };

        let mut escalated_to_full = false;

        // Escalation to a full refresh.
        //
        // `Quality` already maps to a full refresh above, so only the
        // pressure-based escalations remain here.
        if mode != RefreshMode::Full {
            if ghosting_pressure {
                mode = RefreshMode::Full;
                waveform = WaveformProfile::Full;
                escalated_to_full = true;
            } else if changed_pixels > self.policy.partial_update_pixel_threshold {
                // Too much changed to bother with a partial waveform.
                mode = RefreshMode::Full;
                waveform = WaveformProfile::Full;
                escalated_to_full = true;
            }
        }

        // Waveform availability.
        //
        // A mode whose waveform the panel does not have must not be driven:
        // the mission forbids running a fast mode without a correct waveform.
        // Degrade to the slowest mode the panel actually has; if it has none,
        // no update may be driven at all.
        let mut update_possible = self.policy.available_waveforms.has(waveform);
        // Preconditions the vendor driver checks before touching the panel: a
        // low battery and an out-of-range temperature both mean "do not
        // refresh" (the waveform for that temperature does not exist, and a
        // refresh that runs flat on the battery leaves permanent artefacts).
        if !panel.battery_ok() || !panel.temperature_in_range() {
            update_possible = false;
        }
        if !update_possible && panel.battery_ok() && panel.temperature_in_range() {
            if mode != RefreshMode::Full && self.policy.available_waveforms.full {
                mode = RefreshMode::Full;
                waveform = WaveformProfile::Full;
                escalated_to_full = true;
                update_possible = true;
            } else if mode == RefreshMode::Partial && self.policy.available_waveforms.fast {
                mode = RefreshMode::FastMono;
                waveform = WaveformProfile::Fast;
                update_possible = true;
            }
        }

        let region = match mode {
            RefreshMode::Full => bounds,
            _ => diff.bounds(),
        };

        let driven_pixels = match mode {
            RefreshMode::Full => bounds.area(),
            _ => region.area(),
        };

        // The refresh's own duration.
        //
        // Three sources, in this order:
        //
        // 1. the **measured** price of a phase (`E-295`) — the board's own
        //    number, between the `GO` word and the frame-done bit;
        // 2. the panel's **declared** rate (`E-306`) — the rate its own
        //    datasheet states, which turns the phase count into a duration
        //    without inventing anything;
        // 3. the **placeholder** anchor, shaped by the same phase counts, so
        //    even the relation between the modes is the board's and not a
        //    guess: on this board the full and the partial refresh read the
        //    same waveform row and cost the same, and the fast monochrome
        //    pass costs its ten phases (`E-280`, `E-298`).
        //
        // The measured and the declared prices are used **only** when the
        // phase count is the panel's **own**: both describe this panel's
        // waveform, and multiplying either by a structural phase count would
        // compare two different things.
        let phase_counts = panel.phase_counts();
        // The panel's **bus traffic** is the window the driver programs, not
        // the whole panel: the EBC is given one x/y/w/h window (`E-174`), so a
        // region-limited drive moves the data of that region only. The price
        // of a phase therefore scales with the **driven area** (`INFERRED`).
        let total_pixels = u64::from(desired.dims().width) * u64::from(desired.dims().height);
        let area_permille = driven_pixels
            .saturating_mul(1_000)
            .checked_div(total_pixels)
            .unwrap_or(1_000)
            .clamp(1, 1_000);
        let estimated_ms = match self.policy.measured_phase_ms {
            Some(per_phase) if phase_counts != PhaseCounts::STRUCTURAL => {
                let phases = u64::from(phase_counts.for_mode(mode));
                (phases * u64::from(per_phase) * area_permille / 1_000) as u32
            }
            _ => match self.policy.declared_refresh_hz {
                Some(hz) if hz > 0 && phase_counts != PhaseCounts::STRUCTURAL => {
                    let phases = u64::from(phase_counts.for_mode(mode));
                    (phases * 1_000 / u64::from(hz) * area_permille / 1_000) as u32
                }
                _ => {
                    let full_phases = u64::from(phase_counts.full.max(1));
                    let phases = u64::from(phase_counts.for_mode(mode));
                    (u64::from(self.policy.full_refresh_ms) * phases / full_phases) as u32
                }
            },
        };

        RefreshPlan {
            mode,
            waveform,
            mechanism: if panel.phase_counts() == PhaseCounts::STRUCTURAL {
                MechanismProfile::for_refresh_mode(mode)
            } else {
                MechanismProfile::with_measured_phases(mode, panel.phase_counts().for_mode(mode))
            },
            region,
            changed_pixels,
            driven_pixels,
            estimated_ms,
            escalated_to_full,
            update_possible,
        }
    }

    /// Applies a completed refresh to the panel state.
    pub fn commit(&self, panel: &mut PanelState, desired: &Frame, plan: &RefreshPlan, now_ms: u64) {
        match plan.mode {
            RefreshMode::Full => {
                panel.last_full_refresh_ms = now_ms;
                panel.partial_refreshes_since_full = 0;
            }
            _ => {
                panel.partial_refreshes_since_full =
                    panel.partial_refreshes_since_full.saturating_add(1);
            }
        }
        panel.refresh_counter = panel.refresh_counter.wrapping_add(1);
        panel.set_image(desired);
    }
}

/// Computes the regions in which `desired` differs from `panel`.
///
/// The result covers **exactly** the pixels that differ: the union of the
/// rectangles is the set of changed pixels, pixel for pixel, so
/// [`DirtyRegions::area`] is the number of changed pixels.
///
/// # How the rectangles are built
///
/// The obvious implementation finds the runs of changed pixels on each
/// scanline and adds each run to the region set as it goes. That is
/// quadratic twice over: the set is rescanned for every run, and the merge
/// had to rebuild the set to insert into it. A 600×800 screen with a user
/// interface on it has a few thousand runs — enough that the insert path
/// alone wanted tens of megabytes, which is fatal on the kernel's bump
/// allocator, where nothing is ever freed.
///
/// So the runs are banded instead. A run that continues onto the next
/// scanline **with the same span** becomes one taller rectangle; anything
/// else starts a new band. The banding is exact — a band covers the same
/// pixels the runs did, and nothing else — so the changed-pixel count is
/// the same, while the number of rectangles falls by orders of magnitude.
pub fn diff_regions(panel: &PanelState, desired: &Frame) -> DirtyRegions {
    let dims = desired.dims();
    // The bands that are still open: the runs of the previous scanline, each
    // with the rectangle it has grown into.
    let mut open: Vec<Band> = Vec::new();
    let mut next: Vec<Band> = Vec::new();
    let mut closed: Vec<Rect> = Vec::new();
    // The runs of the scanline being looked at. The buffer is reused, so a
    // screen of any size costs one allocation, not one per scanline.
    let mut runs: Vec<(u32, u32)> = Vec::new();

    for y in 0..dims.height {
        runs.clear();
        let mut run_start: Option<u32> = None;
        for x in 0..dims.width {
            let p = Point::new(x, y);
            let a = panel.pixel(p).unwrap_or(Gray::WHITE);
            let b = desired.get(p).unwrap_or(Gray::WHITE);
            match (run_start, a != b) {
                (None, true) => run_start = Some(x),
                (Some(s), false) => {
                    runs.push((s, x));
                    run_start = None;
                }
                _ => {}
            }
        }
        if let Some(s) = run_start {
            runs.push((s, dims.width));
        }

        // Continue the bands the runs belong to, and open new ones for the
        // runs that start here.
        next.clear();
        for &(run_start, run_end) in runs.iter() {
            let mut continued = false;
            for band in open.iter_mut() {
                if band.start == run_start && band.end == run_end {
                    band.rect.height += 1;
                    next.push(*band);
                    continued = true;
                    break;
                }
            }
            if !continued {
                next.push(Band {
                    start: run_start,
                    end: run_end,
                    rect: Rect::from_edges(run_start, y, run_end, y + 1),
                });
            }
        }
        // A band that did not continue is finished.
        for band in open.iter() {
            if !next
                .iter()
                .any(|b| b.start == band.start && b.end == band.end)
            {
                closed.push(band.rect);
            }
        }
        core::mem::swap(&mut open, &mut next);
    }
    for band in open.iter() {
        closed.push(band.rect);
    }

    // The bands are disjoint by construction: two runs on one scanline are
    // separated by at least one pixel, and runs on different scanlines are
    // on different rows. So the set needs no merging.
    DirtyRegions { rects: closed }
}

/// A run of changed pixels on one scanline, and the rectangle it has grown
/// into as it continues onto the scanlines below.
#[derive(Debug, Clone, Copy)]
struct Band {
    /// The run's first column.
    start: u32,
    /// The run's first column *after* it — one past the last.
    end: u32,
    /// The rectangle the band covers so far.
    rect: Rect,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel() -> PanelState {
        PanelState::new(Dimensions::new(600, 800))
    }

    #[test]
    fn frame_roundtrip() {
        let mut f = Frame::new(Dimensions::new(4, 4), PixelFormat::Gray4);
        f.set(Point::new(0, 0), Gray::BLACK);
        f.set(Point::new(3, 3), Gray::MID);
        assert_eq!(f.get(Point::new(0, 0)), Some(Gray::BLACK));
        assert_eq!(f.get(Point::new(3, 3)), Some(Gray::MID));
        assert_eq!(f.get(Point::new(9, 9)), None);
    }

    #[test]
    fn mono1_packing_is_correct() {
        let mut f = Frame::new(Dimensions::new(9, 1), PixelFormat::Mono1);
        // A fresh framebuffer is black; fill it white so the packed bits can
        // be checked unambiguously.
        f.fill(Gray::WHITE);
        f.set(Point::new(0, 0), Gray::BLACK);
        assert_eq!(f.get(Point::new(0, 0)), Some(Gray::BLACK));
        assert_eq!(f.get(Point::new(1, 0)), Some(Gray::WHITE));
        // 9 pixels -> 2 bytes; the 9th pixel lives in the second byte.
        assert_eq!(f.data().len(), 2);
        assert_eq!(f.get(Point::new(8, 0)), Some(Gray::WHITE));
        f.set(Point::new(8, 0), Gray::BLACK);
        assert_eq!(f.get(Point::new(8, 0)), Some(Gray::BLACK));
        assert_eq!(f.get(Point::new(7, 0)), Some(Gray::WHITE));
    }

    /// Ordered (Bayer) dithering must keep the extremes intact and spread the
    /// middle. The mission's host-test list names dithering explicitly, and
    /// this is the only place it is exercised.
    #[test]
    fn ordered_dithering_keeps_extremes_and_spreads_the_middle() {
        let dims = Dimensions::new(64, 64);

        // A fully black frame must dither to fully black.
        let mut black = Frame::new(dims, PixelFormat::Gray4);
        black.fill(Gray::BLACK);
        let dithered_black = black.to_mono_dithered();
        let whites = (0..dims.width)
            .flat_map(|x| (0..dims.height).map(move |y| (x, y)))
            .filter(|&(x, y)| dithered_black.get(Point::new(x, y)) == Some(Gray::WHITE))
            .count();
        assert_eq!(
            whites,
            0,
            "black must stay black: {whites} of {} pixels came out white",
            dims.width * dims.height
        );

        // A fully white frame must dither to fully white.
        let mut white = Frame::new(dims, PixelFormat::Gray4);
        white.fill(Gray::WHITE);
        let dithered_white = white.to_mono_dithered();
        let blacks = (0..dims.width)
            .flat_map(|x| (0..dims.height).map(move |y| (x, y)))
            .filter(|&(x, y)| dithered_white.get(Point::new(x, y)) == Some(Gray::BLACK))
            .count();
        assert_eq!(
            blacks,
            0,
            "white must stay white: {blacks} of {} pixels came out black",
            dims.width * dims.height
        );

        // A middle grey must come out roughly half white - and the pattern
        // must be the Bayer checker, not a flat field.
        let mut mid = Frame::new(dims, PixelFormat::Gray4);
        mid.fill(Gray::MID);
        let dithered_mid = mid.to_mono_dithered();
        let mid_white = (0..dims.width)
            .flat_map(|x| (0..dims.height).map(move |y| (x, y)))
            .filter(|&(x, y)| dithered_mid.get(Point::new(x, y)) == Some(Gray::WHITE))
            .count();
        let total = dims.width * dims.height;
        let ratio = mid_white as f64 / total as f64;
        assert!(
            (0.35..0.65).contains(&ratio),
            "a middle grey must dither to roughly half white, got {ratio:.3}"
        );

        // The dithered result must differ from a hard threshold on the same
        // input - otherwise there is no dithering at all.
        let thresholded = mid.to_mono_threshold(Gray::MID);
        assert_ne!(dithered_mid.data(), thresholded.data());

        // And the pattern must repeat every 8 pixels in both axes.
        for &(x, y) in &[(0u32, 0u32), (3, 5), (17, 42)] {
            assert_eq!(
                dithered_mid.get(Point::new(x, y)),
                dithered_mid.get(Point::new(x + 8, y + 8)),
                "the Bayer tile must repeat every 8 pixels"
            );
        }
    }

    /// The refresh's duration: a **measured** price per phase turns the
    /// placeholder into a cost model — and it is applied only when the phase
    /// count is the panel's own.
    ///
    /// The measurement is the price of one phase of the board's own GC16
    /// table (`E-295`), so multiplying it by the *structural* estimate would
    /// compare two different things: the placeholder stays in that case.
    #[test]
    fn the_refresh_duration_is_the_phase_count_times_the_measured_phase() {
        let dims = Dimensions::new(64, 64);
        let mut panel = PanelState::new(dims);
        let desired = {
            let mut f = Frame::new(dims, PixelFormat::Gray4);
            f.fill(Gray::BLACK);
            f
        };

        // The board's own phase counts: the full refresh runs 54 phases at
        // 22 °C (`E-280`).
        let policy = SchedulerPolicy {
            measured_phase_ms: Some(25),
            ..SchedulerPolicy::default()
        };
        let scheduler = RefreshScheduler::new(policy);
        panel.set_phase_counts(PhaseCounts {
            full: 54,
            partial: 54,
            fast_mono: 10,
        });
        let plan = scheduler.plan(&panel, &desired, RefreshIntent::Full, 100);
        assert_eq!(plan.mechanism.phases, 54);
        assert_eq!(
            plan.estimated_ms,
            54 * 25,
            "the duration must be the phase count times the measured price"
        );

        // The same measurement, but the phase count is the **structural**
        // estimate: the placeholder stays, because the measurement is not
        // about that table. A fresh panel carries the structural counts.
        let structural = PanelState::new(dims);
        let scheduler = RefreshScheduler::new(SchedulerPolicy {
            measured_phase_ms: Some(25),
            ..SchedulerPolicy::default()
        });
        let plan = scheduler.plan(&structural, &desired, RefreshIntent::Full, 100);
        assert_eq!(
            plan.estimated_ms,
            SchedulerPolicy::default().full_refresh_ms,
            "a structural phase count must not be priced with a measured phase"
        );

        // And with no measurement at all, the placeholder is what is
        // reported.
        let scheduler = RefreshScheduler::new(SchedulerPolicy::default());
        let plan = scheduler.plan(&panel, &desired, RefreshIntent::Full, 100);
        assert_eq!(
            plan.estimated_ms,
            SchedulerPolicy::default().full_refresh_ms
        );
    }

    /// The panel's **declared** rate prices a refresh before the board has
    /// been measured — and a region-limited drive costs the **driven area**'s
    /// share of it (`E-306`).
    ///
    /// The rate is a published number (the panel's own datasheet), so the
    /// estimate is a *prediction* and not a measurement — and the board's own
    /// measurement will confirm or refute it.
    #[test]
    fn the_declared_rate_prices_a_refresh_and_the_driven_area_scales_it() {
        let dims = Dimensions::new(64, 64);
        let mut panel = PanelState::new(dims);
        panel.set_phase_counts(PhaseCounts {
            full: 54,
            partial: 54,
            fast_mono: 10,
        });
        let scheduler = RefreshScheduler::new(SchedulerPolicy {
            declared_refresh_hz: Some(85),
            ..SchedulerPolicy::default()
        });

        // A full refresh drives **every** pixel, so the whole panel's pass
        // counts: 54 phases at the panel's declared 85 Hz.
        let mut desired = Frame::new(dims, PixelFormat::Gray4);
        desired.fill(Gray::WHITE);
        let plan = scheduler.plan(&panel, &desired, RefreshIntent::Full, 0);
        assert_eq!(plan.driven_pixels, 64 * 64);
        assert_eq!(plan.estimated_ms, 54 * 1000 / 85);
        assert_eq!(plan.estimated_ms, 635, "the panel's own rate and phases");

        // A partial refresh drives a **region**: the same 54 phases over a
        // quarter of the panel cost a quarter of the time — the EBC is given
        // one x/y/w/h window, so that is how much data crosses the panel bus.
        let mut desired = Frame::new(dims, PixelFormat::Gray4);
        desired.fill(Gray::WHITE);
        desired.fill_rect(Rect::new(0, 0, 32, 32), Gray::BLACK);
        let plan = scheduler.plan(&panel, &desired, RefreshIntent::Fast, 0);
        assert_eq!(plan.mode, RefreshMode::Partial);
        assert_eq!(plan.driven_pixels, 32 * 32);
        assert_eq!(plan.estimated_ms, 635 * 250 / 1_000);
    }

    /// The placeholder's **shape** is the panel's own, even before the price
    /// of a phase is measured.
    ///
    /// The placeholders this replaced were three separate numbers (1200,
    /// 180, 90) that said a partial refresh is six times faster than a full
    /// one. On this board that is false: the full and the partial refresh
    /// read the **same** waveform row (`0xD1`, 54 phases at 22 °C), so they
    /// run the same number of phases and cost the same; the fast monochrome
    /// pass reads the default row and runs **ten** phases (`E-280`,
    /// `E-298`).
    #[test]
    fn the_placeholder_follows_the_panels_own_phase_counts() {
        let dims = Dimensions::new(64, 64);
        let mut panel = PanelState::new(dims);
        let desired = {
            let mut f = Frame::new(dims, PixelFormat::Gray4);
            f.fill(Gray::BLACK);
            f
        };
        panel.set_phase_counts(PhaseCounts {
            full: 54,
            partial: 54,
            fast_mono: 10,
        });
        let anchor = SchedulerPolicy::default().full_refresh_ms;
        let scheduler = RefreshScheduler::new(SchedulerPolicy::default());

        let full = scheduler.plan(&panel, &desired, RefreshIntent::Full, 100);
        assert_eq!(full.mode, RefreshMode::Full);
        assert_eq!(full.estimated_ms, anchor, "the full refresh is the anchor");

        let partial = scheduler.plan(&panel, &desired, RefreshIntent::Fast, 100);
        assert_eq!(partial.mode, RefreshMode::Partial);
        assert_eq!(
            partial.estimated_ms, anchor,
            "the partial refresh reads the same waveform row on this board, \
             so it costs the same"
        );

        let fast = scheduler.plan(&panel, &desired, RefreshIntent::Interactive, 100);
        assert_eq!(fast.mode, RefreshMode::FastMono);
        assert_eq!(
            fast.estimated_ms,
            anchor * 10 / 54,
            "the fast pass runs ten of the same phases"
        );

        // And the structural counts keep the anchor exact: a panel whose
        // phase counts are unknown is priced as one full refresh.
        let structural = PanelState::new(dims);
        let plan = scheduler.plan(&structural, &desired, RefreshIntent::Full, 100);
        assert_eq!(plan.estimated_ms, anchor);
    }

    /// A mode whose waveform the panel does not have must not be driven: the
    /// mission forbids running a fast mode without a correct waveform. The
    /// scheduler degrades to the slowest available mode, and refuses to drive
    /// at all when the panel has none.
    #[test]
    fn a_mode_without_a_waveform_degrades_or_refuses() {
        let dims = Dimensions::new(64, 64);
        let panel = PanelState::new(dims);
        let desired = {
            let mut f = Frame::new(dims, PixelFormat::Gray4);
            f.fill(Gray::BLACK);
            f
        };

        // Only the full waveform is present: an interactive (fast) request must
        // fall back to the full refresh.
        let policy = SchedulerPolicy {
            available_waveforms: WaveformAvailability {
                full: true,
                partial: false,
                fast: false,
            },
            ..SchedulerPolicy::default()
        };
        let scheduler = RefreshScheduler::new(policy);
        let plan = scheduler.plan(&panel, &desired, RefreshIntent::Interactive, 100);
        assert_eq!(plan.mode, RefreshMode::Full);
        assert!(plan.update_possible);
        assert!(plan.escalated_to_full);

        // The full waveform is present but the partial one is not: a partial
        // request must not be scheduled as a partial update.
        let policy = SchedulerPolicy {
            available_waveforms: WaveformAvailability {
                full: true,
                partial: false,
                fast: true,
            },
            ..SchedulerPolicy::default()
        };
        let scheduler = RefreshScheduler::new(policy);
        let plan = scheduler.plan(&panel, &desired, RefreshIntent::Fast, 100);
        assert_ne!(plan.mode, RefreshMode::Partial);
        assert!(plan.update_possible);

        // No waveform at all: nothing may be driven.
        let policy = SchedulerPolicy {
            available_waveforms: WaveformAvailability::NONE,
            ..SchedulerPolicy::default()
        };
        let scheduler = RefreshScheduler::new(policy);
        let plan = scheduler.plan(&panel, &desired, RefreshIntent::Full, 100);
        assert!(!plan.update_possible, "no waveform means no update");
    }

    /// The vendor driver checks the battery (through the SoC's ADC) and the
    /// temperature before it touches the panel: a refresh that runs flat on the
    /// battery, or at a temperature whose waveform does not exist, must not be
    /// started.
    #[test]
    fn a_low_battery_or_a_cold_panel_blocks_the_refresh() {
        let dims = Dimensions::new(64, 64);
        let mut panel = PanelState::new(dims);
        let desired = {
            let mut f = Frame::new(dims, PixelFormat::Gray4);
            f.fill(Gray::BLACK);
            f
        };
        let scheduler = RefreshScheduler::default();

        // A low battery blocks the refresh, whatever the waveform situation.
        panel.set_conditions(false, 20);
        let plan = scheduler.plan(&panel, &desired, RefreshIntent::Full, 100);
        assert!(
            !plan.update_possible,
            "a low battery must block the refresh"
        );

        // A temperature outside the waveform band blocks it too.
        panel.set_conditions(true, -5);
        let plan = scheduler.plan(&panel, &desired, RefreshIntent::Full, 100);
        assert!(
            !plan.update_possible,
            "an out-of-range temperature must block it"
        );

        panel.set_conditions(true, 60);
        let plan = scheduler.plan(&panel, &desired, RefreshIntent::Full, 100);
        assert!(!plan.update_possible);

        // Inside the band it refreshes again.
        panel.set_conditions(true, 20);
        let plan = scheduler.plan(&panel, &desired, RefreshIntent::Full, 100);
        assert!(plan.update_possible);
        assert!(panel.temperature_in_range());
    }

    /// The mission requires a safe state on a failed update: after repeated
    /// failures the panel must not be driven again, because its residual image
    /// is unknown.
    #[test]
    fn repeated_failures_put_the_panel_into_the_safe_state() {
        let mut panel = PanelState::new(Dimensions::new(64, 64));
        let scheduler = RefreshScheduler::default();
        let desired = {
            let mut f = Frame::new(Dimensions::new(64, 64), PixelFormat::Gray4);
            f.fill(Gray::BLACK);
            f
        };

        assert!(!scheduler.in_safe_state(&panel));

        // One failure is not enough to fault the panel.
        scheduler.report_failure(&mut panel);
        assert_eq!(panel.consecutive_failures(), 1);
        assert!(!scheduler.in_safe_state(&panel));

        // A success in between clears the counter.
        scheduler.report_success(&mut panel);
        assert_eq!(panel.consecutive_failures(), 0);

        // Three consecutive failures fault it.
        scheduler.report_failure(&mut panel);
        scheduler.report_failure(&mut panel);
        scheduler.report_failure(&mut panel);
        assert!(scheduler.in_safe_state(&panel));
        assert!(panel.in_safe_state());

        // The plan must still be computable, but the caller must be able to
        // see that the panel is faulted and must not drive it.
        let plan = scheduler.plan(&panel, &desired, RefreshIntent::Fast, 100);
        assert!(plan.region.area() > 0);

        // Only an explicit act lifts the safe state.
        scheduler.clear_safe_state(&mut panel);
        assert!(!scheduler.in_safe_state(&panel));
        assert_eq!(panel.consecutive_failures(), 0);
    }

    #[test]
    fn dirty_regions_merge_overlaps() {
        let mut d = DirtyRegions::new();
        d.add(Rect::new(0, 0, 10, 10));
        d.add(Rect::new(5, 5, 10, 10));
        assert_eq!(d.len(), 1);
        assert_eq!(d.bounds(), Rect::new(0, 0, 15, 15));
    }

    #[test]
    fn diff_finds_changed_pixels() {
        let p = panel();
        let mut f = Frame::new(Dimensions::new(600, 800), PixelFormat::Gray4);
        f.fill(Gray::WHITE);
        f.fill_rect(Rect::new(10, 10, 5, 5), Gray::BLACK);
        let d = diff_regions(&p, &f);
        assert_eq!(d.area(), 25);
    }

    #[test]
    fn diff_bands_a_run_that_continues_downwards() {
        // The same span on two scanlines is one band, not two rectangles.
        let p = panel();
        let mut f = Frame::new(Dimensions::new(600, 800), PixelFormat::Gray4);
        f.fill(Gray::WHITE);
        f.fill_rect(Rect::new(10, 10, 5, 2), Gray::BLACK);
        let d = diff_regions(&p, &f);
        assert_eq!(d.len(), 1, "the two scanlines are one band");
        assert_eq!(d.area(), 10, "the band's area is the changed pixels");
        assert_eq!(d.bounds(), Rect::new(10, 10, 5, 2));
    }

    #[test]
    fn diff_area_is_exactly_the_number_of_changed_pixels() {
        // A scattered pattern: every kind of run, single pixels, horizontal
        // runs, vertical runs and blocks. The area must be the exact count
        // of the pixels that differ — the banding must not invent any.
        let p = panel();
        let mut f = Frame::new(Dimensions::new(64, 48), PixelFormat::Gray4);
        f.fill(Gray::WHITE);
        let mut seed = 0x1234_5678u32;
        for _ in 0..200 {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let x = seed % 60;
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let y = seed % 44;
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let w = (seed % 5) + 1;
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let h = (seed % 4) + 1;
            f.fill_rect(Rect::new(x, y, w, h), Gray::BLACK);
        }
        // The expected count is the number of *distinct* changed pixels —
        // the rectangles above overlap each other, so the sum of their
        // areas would count some pixels twice.
        let mut expected = 0u64;
        for y in 0..48u32 {
            for x in 0..64u32 {
                if f.get(Point::new(x, y)) != Some(Gray::WHITE) {
                    expected += 1;
                }
            }
        }
        let d = diff_regions(&p, &f);
        assert_eq!(d.area(), expected, "the area is the changed pixels");
        // The regions must not overlap: an overlapping pair would make the
        // area count a pixel twice.
        for (index, a) in d.rects().iter().enumerate() {
            for b in d.rects()[index + 1..].iter() {
                assert!(!a.intersects(b), "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn dirty_regions_add_keeps_the_non_overlapping_order() {
        let mut d = DirtyRegions::new();
        d.add(Rect::new(0, 0, 10, 10));
        d.add(Rect::new(100, 100, 5, 5));
        d.add(Rect::new(5, 5, 10, 10));
        // The two that do not overlap keep their order; the merged one is
        // appended.
        assert_eq!(d.len(), 2);
        assert_eq!(d.rects()[0], Rect::new(100, 100, 5, 5));
        assert_eq!(d.rects()[1], Rect::new(0, 0, 15, 15));
    }

    #[test]
    fn scheduler_plans_partial_for_small_change() {
        let p = panel();
        let mut f = Frame::new(Dimensions::new(600, 800), PixelFormat::Gray4);
        f.fill(Gray::WHITE);
        f.fill_rect(Rect::new(100, 100, 4, 4), Gray::BLACK);
        let s = RefreshScheduler::default();
        let plan = s.plan(&p, &f, RefreshIntent::Fast, 1000);
        assert_eq!(plan.mode, RefreshMode::Partial);
        assert_eq!(plan.changed_pixels, 16);
        assert!(!plan.escalated_to_full);
    }

    #[test]
    fn scheduler_escalates_after_ghosting_pressure() {
        let mut p = panel();
        let mut f = Frame::new(Dimensions::new(600, 800), PixelFormat::Gray4);
        f.fill(Gray::WHITE);
        f.fill_rect(Rect::new(100, 100, 4, 4), Gray::BLACK);
        let s = RefreshScheduler::default();
        // Commit many partial refreshes.
        for i in 0..12 {
            let plan = s.plan(&p, &f, RefreshIntent::Fast, 1000 + i);
            s.commit(&mut p, &f, &plan, 1000 + i);
        }
        assert!(p.partial_refreshes_since_full() >= 12);
        let plan = s.plan(&p, &f, RefreshIntent::Fast, 2000);
        assert_eq!(plan.mode, RefreshMode::Full);
        assert!(plan.escalated_to_full);
    }

    #[test]
    fn quality_intent_forces_full() {
        let p = panel();
        let f = Frame::new(Dimensions::new(600, 800), PixelFormat::Gray4);
        let s = RefreshScheduler::default();
        let plan = s.plan(&p, &f, RefreshIntent::Quality, 0);
        assert_eq!(plan.mode, RefreshMode::Full);
        assert_eq!(plan.waveform, WaveformProfile::Full);
    }

    #[test]
    fn commit_records_the_last_desired_image() {
        let mut p = panel();
        let mut f = Frame::new(Dimensions::new(600, 800), PixelFormat::Gray4);
        f.fill(Gray::WHITE);
        f.fill_rect(Rect::new(5, 5, 2, 2), Gray::BLACK);
        let s = RefreshScheduler::default();
        let plan = s.plan(&p, &f, RefreshIntent::Fast, 0);
        s.commit(&mut p, &f, &plan, 0);
        assert_eq!(p.pixel(Point::new(5, 5)), Some(Gray::BLACK));
        let d = diff_regions(&p, &f);
        assert!(d.is_empty());
    }
}
