//! Hardware-independent primitives shared across the firmware, the host
//! simulator and the desktop companion.
//!
//! Nothing in this crate knows about Allwinner, Rockchip, E-Ink controllers or
//! the host operating system. It is pure geometry and colour algebra so that
//! the exact same code can run on the bare-metal target and on a workstation.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

use core::fmt;

/// A point in panel space, measured in pixels from the top-left corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Point {
    pub x: u32,
    pub y: u32,
}

impl Point {
    pub const ORIGIN: Point = Point { x: 0, y: 0 };

    pub const fn new(x: u32, y: u32) -> Self {
        Point { x, y }
    }
}

/// An axis-aligned rectangle in panel space.
///
/// The rectangle is always normalised so that `x + width <= bounds.width` and
/// `y + height <= bounds.height` for the surface it belongs to. `Rect` is used
/// for both dirty regions and clipping, so it deliberately has no notion of
/// "empty" — empty regions are represented by `Rect::EMPTY` and checked with
/// [`Rect::is_empty`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Rect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    /// A rectangle with no area.
    pub const EMPTY: Rect = Rect {
        x: 0,
        y: 0,
        width: 0,
        height: 0,
    };

    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    /// Builds a rectangle from inclusive-exclusive edges.
    pub fn from_edges(left: u32, top: u32, right: u32, bottom: u32) -> Self {
        Rect {
            x: left,
            y: top,
            width: right.saturating_sub(left),
            height: bottom.saturating_sub(top),
        }
    }

    pub const fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    pub const fn area(&self) -> u64 {
        self.width as u64 * self.height as u64
    }

    /// The surface dimensions this rectangle spans.
    pub const fn dims(&self) -> Dimensions {
        Dimensions::new(self.width, self.height)
    }

    pub const fn right(&self) -> u32 {
        self.x + self.width
    }

    pub const fn bottom(&self) -> u32 {
        self.y + self.height
    }

    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x < self.right() && p.y >= self.y && p.y < self.bottom()
    }

    pub fn intersects(&self, other: &Rect) -> bool {
        !self.is_empty()
            && !other.is_empty()
            && self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    pub fn intersection(&self, other: &Rect) -> Rect {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        Rect::from_edges(left, top, right, bottom)
    }

    pub fn union(&self, other: &Rect) -> Rect {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        Rect::from_edges(
            self.x.min(other.x),
            self.y.min(other.y),
            self.right().max(other.right()),
            self.bottom().max(other.bottom()),
        )
    }

    /// Grows the rectangle by `margin` pixels on every side.
    pub fn inflate(&self, margin: u32) -> Rect {
        if self.is_empty() {
            return *self;
        }
        Rect::new(
            self.x.saturating_sub(margin),
            self.y.saturating_sub(margin),
            self.width.saturating_add(margin * 2),
            self.height.saturating_add(margin * 2),
        )
    }

    /// Clips the rectangle to a `width` x `height` surface.
    pub fn clip_to(&self, width: u32, height: u32) -> Rect {
        self.intersection(&Rect::new(0, 0, width, height))
    }

    /// True when `other` lies entirely inside `self`.
    pub fn contains_rect(&self, other: &Rect) -> bool {
        if other.is_empty() {
            return true;
        }
        other.x >= self.x
            && other.y >= self.y
            && other.right() <= self.right()
            && other.bottom() <= self.bottom()
    }
}

impl fmt::Display for Rect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{}+{}+{}", self.width, self.height, self.x, self.y)
    }
}

/// Surface geometry of a display panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dimensions {
    pub width: u32,
    pub height: u32,
}

impl Dimensions {
    pub const fn new(width: u32, height: u32) -> Self {
        Dimensions { width, height }
    }

    pub const fn area(&self) -> u64 {
        self.width as u64 * self.height as u64
    }

    pub const fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }
}

/// A 4-bit grayscale sample. `0` is black, `15` is white.
///
/// E-Ink panels in this class are monochrome with a small number of
/// intermediate tones; 4 bits per pixel is the working format used across the
/// compositor and the rasteriser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[repr(transparent)]
pub struct Gray(pub u8);

impl Gray {
    pub const BLACK: Gray = Gray(0);
    pub const WHITE: Gray = Gray(15);
    pub const MID: Gray = Gray(8);

    pub const fn new(value: u8) -> Self {
        Gray(value & 0x0F)
    }

    /// Quantises an 8-bit luminance to 4 bits.
    pub const fn from_u8(value: u8) -> Self {
        Gray(value >> 4)
    }

    pub const fn to_u8(self) -> u8 {
        self.0 << 4
    }

    pub const fn is_black(self) -> bool {
        self.0 == 0
    }

    pub const fn is_white(self) -> bool {
        self.0 == 15
    }
}

/// Errors produced by geometry helpers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeometryError {
    OutOfBounds { requested: Rect, bounds: Rect },
    Overflow,
}

impl fmt::Display for GeometryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GeometryError::OutOfBounds { requested, bounds } => {
                write!(f, "rectangle {requested} is outside bounds {bounds}")
            }
            GeometryError::Overflow => write!(f, "geometry arithmetic overflowed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn union_and_intersection() {
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(5, 5, 10, 10);
        assert!(a.intersects(&b));
        assert_eq!(a.intersection(&b), Rect::new(5, 5, 5, 5));
        assert_eq!(a.union(&b), Rect::new(0, 0, 15, 15));
    }

    #[test]
    fn empty_rect_is_neutral() {
        let a = Rect::new(3, 4, 5, 6);
        assert_eq!(a.union(&Rect::EMPTY), a);
        assert_eq!(Rect::EMPTY.union(&a), a);
        assert!(!a.intersects(&Rect::EMPTY));
    }

    #[test]
    fn clip_to_bounds() {
        let r = Rect::new(90, 90, 100, 100).clip_to(100, 100);
        assert_eq!(r, Rect::new(90, 90, 10, 10));
    }

    #[test]
    fn inflate_saturates() {
        let r = Rect::new(0, 0, 4, 4).inflate(10);
        assert_eq!(r, Rect::new(0, 0, 24, 24));
    }

    #[test]
    fn gray_quantisation() {
        assert_eq!(Gray::from_u8(0), Gray::BLACK);
        assert_eq!(Gray::from_u8(255), Gray::WHITE);
        assert_eq!(Gray::from_u8(0x88), Gray(8));
    }
}
