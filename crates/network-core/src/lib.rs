//! Network abstractions for the bare-metal runtime.
//!
//! The runtime does not own a TCP stack yet. What it owns is the *seam*: a
//! [`NetworkDevice`] trait that a Wi-Fi or USB driver implements, and a small
//! socket-shaped API above it that the streaming client can be written
//! against and tested against a loopback implementation.
//!
//! # Status
//!
//! `host-tested`. The concrete transport (which Wi-Fi part, which TCP stack)
//! is not decided — see `research/network/NETWORK-STACK-RECOMMENDATION.md`
//! for the evaluation and `research/network/WIFI-HARDWARE-OPTIONS.md` for the
//! hardware blocker.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use texet_common::{Dimensions, Rect};

/// Errors from the network layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetError {
    /// The link is down or not associated.
    NoLink,
    /// The device does not implement the requested operation.
    Unsupported,
    /// A packet was malformed.
    Malformed(&'static str),
    /// A configured limit was exceeded.
    LimitExceeded { what: &'static str, limit: u64 },
    /// The peer closed the connection.
    Closed,
    /// Transport-level failure.
    Transport(String),
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NetError::NoLink => write!(f, "network link is down"),
            NetError::Unsupported => write!(f, "operation not supported by this device"),
            NetError::Malformed(s) => write!(f, "malformed packet: {s}"),
            NetError::LimitExceeded { what, limit } => {
                write!(f, "limit exceeded for {what} (max {limit})")
            }
            NetError::Closed => write!(f, "connection closed by peer"),
            NetError::Transport(s) => write!(f, "transport error: {s}"),
        }
    }
}

/// Link-layer address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct MacAddr(pub [u8; 6]);

impl fmt::Display for MacAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, b) in self.0.iter().enumerate() {
            if i > 0 {
                write!(f, ":")?;
            }
            write!(f, "{b:02X}")?;
        }
        Ok(())
    }
}

/// IPv4 address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Ipv4Addr(pub [u8; 4]);

impl fmt::Display for Ipv4Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}.{}", self.0[0], self.0[1], self.0[2], self.0[3])
    }
}

/// State of a network device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LinkState {
    #[default]
    Down,
    Up,
    /// Associated with an access point but without an IP address.
    Associated(MacAddr),
    /// Fully up with an address.
    Ready(Ipv4Addr),
}

/// Maximum size of a frame the device will accept.
pub const MAX_FRAME: usize = 2048;

/// A network device the runtime can send and receive frames on.
pub trait NetworkDevice {
    /// A name for diagnostics.
    fn name(&self) -> &str;
    /// The device's hardware address.
    fn mac(&self) -> MacAddr;
    /// Current link state.
    fn state(&self) -> LinkState;
    /// Sends one frame.
    fn send(&mut self, frame: &[u8]) -> Result<usize, NetError>;
    /// Receives one frame, if one is pending.
    fn recv(&mut self, buf: &mut [u8]) -> Result<usize, NetError>;
}

/// A loopback device, used by the host tools and by tests.
///
/// It echoes what is sent back out of the receive queue, which makes it
/// possible to exercise the whole streaming stack with no radio.
#[derive(Debug, Default)]
pub struct LoopbackDevice {
    pub state: LinkState,
    queue: Vec<Vec<u8>>,
    pub sent_frames: u32,
    pub received_frames: u32,
}

impl LoopbackDevice {
    pub fn new() -> Self {
        LoopbackDevice {
            state: LinkState::Ready(Ipv4Addr([127, 0, 0, 1])),
            queue: Vec::new(),
            sent_frames: 0,
            received_frames: 0,
        }
    }

    /// Pushes a frame into the receive queue.
    pub fn push_incoming(&mut self, frame: Vec<u8>) {
        self.queue.push(frame);
    }
}

impl NetworkDevice for LoopbackDevice {
    fn name(&self) -> &str {
        "loopback"
    }

    fn mac(&self) -> MacAddr {
        MacAddr([0x02, 0, 0, 0, 0, 1])
    }

    fn state(&self) -> LinkState {
        self.state
    }

    fn send(&mut self, frame: &[u8]) -> Result<usize, NetError> {
        if frame.len() > MAX_FRAME {
            return Err(NetError::LimitExceeded {
                what: "frame size",
                limit: MAX_FRAME as u64,
            });
        }
        self.sent_frames += 1;
        self.queue.push(frame.to_vec());
        Ok(frame.len())
    }

    fn recv(&mut self, buf: &mut [u8]) -> Result<usize, NetError> {
        if self.queue.is_empty() {
            return Err(NetError::NoLink);
        }
        let frame = self.queue.remove(0);
        if frame.len() > buf.len() {
            self.queue.insert(0, frame);
            return Err(NetError::LimitExceeded {
                what: "receive buffer",
                limit: buf.len() as u64,
            });
        }
        buf[..frame.len()].copy_from_slice(&frame);
        self.received_frames += 1;
        Ok(frame.len())
    }
}

/// Capabilities advertised to a remote renderer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayCapabilities {
    pub width: u32,
    pub height: u32,
    /// Bits per pixel the device prefers (1 or 4).
    pub bits_per_pixel: u8,
    /// Maximum rectangle update size the device accepts, in bytes.
    pub max_rect_bytes: u32,
}

impl DisplayCapabilities {
    pub fn new(dims: Dimensions, bits_per_pixel: u8) -> Self {
        DisplayCapabilities {
            width: dims.width,
            height: dims.height,
            bits_per_pixel,
            max_rect_bytes: 64 * 1024,
        }
    }

    /// Splits a rectangle into tiles that each fit within `max_rect_bytes`.
    ///
    /// A full 600x800 frame at 4 bits per pixel is 240 KiB, which exceeds a
    /// sane per-message payload limit. Tiling is therefore mandatory, not
    /// optional: the protocol sends the frame as a sequence of rectangles.
    pub fn tile_rect(&self, x: u32, y: u32, w: u32, h: u32) -> Vec<Rect> {
        let mut tiles = Vec::new();
        if w == 0 || h == 0 {
            return tiles;
        }
        // Bytes per pixel, rounded up so a 1-pixel-wide tile is not 0.
        let bytes_per_pixel = (self.bits_per_pixel as u64).div_ceil(8);
        let max_bytes = self.max_rect_bytes as u64;
        // Height that still fits in the budget for the given width.
        let tile_h: u32 = (max_bytes / (w as u64 * bytes_per_pixel).max(1))
            .max(1)
            .min(h as u64) as u32;
        let mut ty = y;
        while ty < y + h {
            let th = tile_h.min(y + h - ty);
            tiles.push(Rect::new(x, ty, w, th));
            ty += th;
        }
        tiles
    }

    /// Validates a rectangle against the advertised capabilities.
    pub fn validate_rect(&self, x: u32, y: u32, w: u32, h: u32) -> Result<(), NetError> {
        if x + w > self.width || y + h > self.height {
            return Err(NetError::Malformed("rectangle out of screen bounds"));
        }
        let bytes = w as u64 * h as u64 * self.bits_per_pixel as u64 / 8;
        if bytes > self.max_rect_bytes as u64 {
            return Err(NetError::LimitExceeded {
                what: "rect payload",
                limit: self.max_rect_bytes as u64,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;

    #[test]
    fn loopback_echoes() {
        let mut dev = LoopbackDevice::new();
        dev.send(&[1, 2, 3]).unwrap();
        let mut buf = [0u8; 16];
        assert_eq!(dev.recv(&mut buf).unwrap(), 3);
        assert_eq!(&buf[..3], &[1, 2, 3]);
        assert_eq!(dev.recv(&mut buf), Err(NetError::NoLink));
    }

    #[test]
    fn oversized_frame_is_rejected() {
        let mut dev = LoopbackDevice::new();
        let big = alloc::vec![0u8; MAX_FRAME + 1];
        assert!(matches!(
            dev.send(&big),
            Err(NetError::LimitExceeded { .. })
        ));
    }

    #[test]
    fn capabilities_validate_rectangles() {
        let c = DisplayCapabilities::new(Dimensions::new(600, 800), 4);
        // A full-screen rect at 4bpp is 240 KiB and exceeds the per-message
        // payload limit, so it must be tiled rather than sent in one piece.
        assert!(c.validate_rect(0, 0, 600, 800).is_err());
        // A rect that fits the budget is accepted.
        assert!(c.validate_rect(0, 0, 600, 100).is_ok());
        // Out of bounds is rejected.
        assert!(c.validate_rect(0, 0, 601, 10).is_err());
        assert!(c.validate_rect(0, 0, 600, 2000).is_err());
    }

    #[test]
    fn tiling_covers_the_whole_rect() {
        let c = DisplayCapabilities::new(Dimensions::new(600, 800), 4);
        let tiles = c.tile_rect(0, 0, 600, 800);
        assert!(
            tiles.len() > 1,
            "full screen must be split into several tiles"
        );
        let covered: u64 = tiles.iter().map(|t| t.area()).sum();
        assert_eq!(covered, 600 * 800);
        for t in &tiles {
            assert!(c.validate_rect(t.x, t.y, t.width, t.height).is_ok());
        }
    }

    #[test]
    fn mac_formatting() {
        assert_eq!(
            MacAddr([0xDE, 0xAD, 0xBE, 0xEF, 0, 1]).to_string(),
            "DE:AD:BE:EF:00:01"
        );
    }
}
