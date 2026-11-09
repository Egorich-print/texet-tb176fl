//! Remote rendering: the pair that actually moves tiles.
//!
//! The `network-core` and `streaming-protocol` crates hold the pieces — a
//! network device, the wire format, the display capabilities and the tiling —
//! but nothing yet *used* them together. This crate is that missing pair:
//!
//! * [`TileSender`] takes a frame, splits it into the rectangles the device
//!   can accept, and pushes them as rectangle updates over a
//!   [`NetworkDevice`];
//! * [`TileReceiver`] takes the bytes back off the wire, parses the updates
//!   and assembles them back into a frame.
//!
//! # The wire format of a tile
//!
//! A rectangle update's payload is
//!
//! ```text
//! rect          8 bytes   (x, y, w, h — the protocol's own encoding)
//! rows          the tile's pixels, row by row, in the frame's own format
//! ```
//!
//! The rows are *not* contiguous in the frame — a rectangle's pixels are
//! row segments — so the payload carries them back to back, which is what a
//! receiver needs to put them back.
//!
//! This is the transport half of the remote-rendering plan: the browser
//! runs elsewhere and the device receives finished tiles. It moves tiles; it
//! does not decide *what* to draw.

#![cfg_attr(not(test), no_std)]
extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;

use streaming_protocol::{
    Frame as ProtocolFrame, HEADER_SIZE, MAX_PAYLOAD, MsgType, PROTOCOL_VERSION, ProtocolError,
    Rect as ProtocolRect, decode_rect, encode_rect,
};
use texet_common::Dimensions;
use texet_eink_core::{Frame, PixelFormat};
use texet_network_core::{DisplayCapabilities, MAX_FRAME, NetError, NetworkDevice};

/// Everything that can go wrong on the way.
#[derive(Debug)]
pub enum RemoteError {
    /// The network device refused the frame.
    Net(NetError),
    /// The wire format was not understood.
    Protocol(ProtocolError),
    /// The tile does not fit into the payload budget.
    TileTooLarge {
        /// How many bytes the tile needs.
        needed: usize,
        /// How many bytes were allowed.
        limit: usize,
    },
    /// The tile is not inside the frame it claims to belong to.
    TileOutOfBounds,
    /// The receiver does not have enough tiles to build a frame.
    Incomplete,
}

impl core::fmt::Display for RemoteError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            RemoteError::Net(e) => write!(f, "network: {e:?}"),
            RemoteError::Protocol(e) => write!(f, "protocol: {e:?}"),
            RemoteError::TileTooLarge { needed, limit } => {
                write!(f, "tile needs {needed} bytes, the limit is {limit}")
            }
            RemoteError::TileOutOfBounds => write!(f, "the tile is outside the frame"),
            RemoteError::Incomplete => write!(f, "the tiles do not cover the frame"),
        }
    }
}

impl From<NetError> for RemoteError {
    fn from(e: NetError) -> Self {
        RemoteError::Net(e)
    }
}

impl From<ProtocolError> for RemoteError {
    fn from(e: ProtocolError) -> Self {
        RemoteError::Protocol(e)
    }
}

/// Converts the compositor's rectangle (u32) into the wire's (u16).
///
/// The wire format carries 16-bit coordinates — a panel is at most 65535
/// pixels wide — and the compositor works in u32. A rectangle that does not
/// fit is refused rather than truncated.
fn to_wire(rect: &texet_common::Rect) -> Result<ProtocolRect, RemoteError> {
    let fits = rect.x <= u16::MAX as u32
        && rect.y <= u16::MAX as u32
        && rect.width <= u16::MAX as u32
        && rect.height <= u16::MAX as u32;
    if !fits {
        return Err(RemoteError::TileOutOfBounds);
    }
    Ok(ProtocolRect {
        x: rect.x as u16,
        y: rect.y as u16,
        w: rect.width as u16,
        h: rect.height as u16,
    })
}

/// Extracts a rectangle's pixels from a frame, row by row.
///
/// The result is the rectangle's row segments back to back, which is what a
/// receiver needs to put the pixels back.
pub fn tile_rows(frame: &Frame, rect: ProtocolRect) -> Result<Vec<u8>, RemoteError> {
    let dims = frame.dims();
    if u32::from(rect.x) + u32::from(rect.w) > dims.width
        || u32::from(rect.y) + u32::from(rect.h) > dims.height
    {
        return Err(RemoteError::TileOutOfBounds);
    }
    let stride = frame.format().bytes_per_row(dims.width);
    let data = frame.data();
    let mut out =
        Vec::with_capacity(stride * rect.h as usize * frame.format().bits_per_pixel() as usize / 8);
    for row in 0..u32::from(rect.h) {
        let start = (u32::from(rect.y) + row) as usize * stride
            + (u32::from(rect.x) as usize * frame.format().bits_per_pixel() as usize) / 8;
        let bytes =
            (u32::from(rect.w) as usize * frame.format().bits_per_pixel() as usize).div_ceil(8);
        out.extend_from_slice(&data[start..start + bytes]);
    }
    Ok(out)
}

/// Puts a rectangle's pixels back into a frame.
pub fn place_rows(frame: &mut Frame, rect: ProtocolRect, rows: &[u8]) -> Result<(), RemoteError> {
    let dims = frame.dims();
    if u32::from(rect.x) + u32::from(rect.w) > dims.width
        || u32::from(rect.y) + u32::from(rect.h) > dims.height
    {
        return Err(RemoteError::TileOutOfBounds);
    }
    let format = frame.format();
    let stride = format.bytes_per_row(dims.width);
    let bytes = (u32::from(rect.w) as usize * format.bits_per_pixel() as usize).div_ceil(8);
    if rows.len() != bytes * u32::from(rect.h) as usize {
        return Err(RemoteError::Incomplete);
    }
    let data = frame.data_mut();
    for row in 0..u32::from(rect.h) {
        let start = (u32::from(rect.y) + row) as usize * stride
            + (u32::from(rect.x) as usize * format.bits_per_pixel() as usize) / 8;
        let src = row as usize * bytes;
        data[start..start + bytes].copy_from_slice(&rows[src..src + bytes]);
    }
    Ok(())
}

/// The sender: tiles a frame and pushes it over a network device.
///
/// The sequence numbers increase with every message, so a receiver can tell
/// a lost tile from a reordered one.
#[derive(Debug)]
pub struct TileSender<D: NetworkDevice> {
    device: D,
    seq: u32,
    max_payload: usize,
}

impl<D: NetworkDevice> TileSender<D> {
    /// Creates a sender that will not put more than `max_payload` bytes into
    /// one message.
    ///
    /// The budget is clamped to what a device frame can carry at all: the
    /// protocol's own header and checksum take `HEADER_SIZE + 4` bytes, and
    /// a device frame has a hard maximum ([`MAX_FRAME`]). A tile that cannot
    /// fit is refused rather than truncated.
    pub fn new(device: D, max_payload: usize) -> Self {
        TileSender {
            device,
            seq: 0,
            max_payload: max_payload
                .min(MAX_PAYLOAD)
                .min(MAX_FRAME - HEADER_SIZE - 4),
        }
    }

    /// Sends one frame as a sequence of rectangle updates.
    ///
    /// Returns how many messages went out. The rectangles are the ones
    /// [`DisplayCapabilities::tile_rect`] produces, so the device's own
    /// budget decides the tiling.
    pub fn send_frame(
        &mut self,
        frame: &Frame,
        caps: &DisplayCapabilities,
    ) -> Result<usize, RemoteError> {
        let dims = frame.dims();
        let tiles = caps.tile_rect(0, 0, dims.width, dims.height);
        let mut sent = 0usize;
        for tile in tiles {
            let tile = to_wire(&tile)?;
            let rows = tile_rows(frame, tile)?;
            let mut payload = Vec::with_capacity(8 + rows.len());
            payload.extend_from_slice(&encode_rect(&tile));
            payload.extend_from_slice(&rows);
            if payload.len() > self.max_payload {
                return Err(RemoteError::TileTooLarge {
                    needed: payload.len(),
                    limit: self.max_payload,
                });
            }
            let message = ProtocolFrame {
                version: PROTOCOL_VERSION,
                msg_type: MsgType::RectUpdate,
                seq: self.seq,
                payload,
            };
            self.seq = self.seq.wrapping_add(1);
            // The encoder refuses a payload over the protocol's budget, so
            // the device is never handed a frame its own peer would reject.
            let bytes = message.encode()?;
            self.device.send(&bytes)?;
            sent += 1;
        }
        Ok(sent)
    }

    /// The device the sender writes to.
    pub fn device(&self) -> &D {
        &self.device
    }

    /// The device the sender writes to, mutably.
    pub fn device_mut(&mut self) -> &mut D {
        &mut self.device
    }
}

/// One rectangle update, decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileUpdate {
    /// The sequence number of the message it came from.
    pub seq: u32,
    /// The rectangle the pixels belong to.
    pub rect: ProtocolRect,
    /// The rectangle's pixels, row by row.
    pub rows: Vec<u8>,
}

/// The receiver: parses rectangle updates and assembles them into frames.
#[derive(Debug, Default)]
pub struct TileReceiver {
    buf: Vec<u8>,
    tiles: Vec<TileUpdate>,
}

impl TileReceiver {
    /// Creates an empty receiver.
    pub fn new() -> Self {
        TileReceiver {
            buf: Vec::new(),
            tiles: Vec::new(),
        }
    }

    /// Feeds bytes from the wire.
    ///
    /// The stream may arrive in any chunking — a byte at a time or a whole
    /// frame at once — and the receiver makes sense of it either way.
    pub fn feed(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    /// Takes the next complete rectangle update, if the buffer holds one.
    ///
    /// Returns `Ok(None)` when more bytes are needed — that is not an error,
    /// it is the normal case at the end of a chunk.
    pub fn next_update(&mut self) -> Result<Option<TileUpdate>, RemoteError> {
        if self.buf.len() < HEADER_SIZE {
            return Ok(None);
        }
        let payload_len =
            u32::from_le_bytes([self.buf[8], self.buf[9], self.buf[10], self.buf[11]]) as usize;
        if payload_len > MAX_PAYLOAD {
            return Err(RemoteError::Protocol(ProtocolError::PayloadTooLarge));
        }
        let total = HEADER_SIZE + payload_len + 4;
        if self.buf.len() < total {
            return Ok(None);
        }
        let message = ProtocolFrame::decode(&self.buf[..total])?;
        self.buf.drain(..total);
        if message.msg_type != MsgType::RectUpdate {
            return Err(RemoteError::Protocol(ProtocolError::UnknownType));
        }
        if message.payload.len() < 8 {
            return Err(RemoteError::Protocol(ProtocolError::BadLength));
        }
        let rect = decode_rect(&message.payload[..8])?;
        let rows = message.payload[8..].to_vec();
        Ok(Some(TileUpdate {
            seq: message.seq,
            rect,
            rows,
        }))
    }

    /// Drains every complete update the buffer holds into the pending list.
    pub fn drain(&mut self) -> Result<usize, RemoteError> {
        let mut count = 0;
        while let Some(update) = self.next_update()? {
            self.tiles.push(update);
            count += 1;
        }
        Ok(count)
    }

    /// How many tiles are waiting to be assembled.
    pub fn pending(&self) -> usize {
        self.tiles.len()
    }

    /// Assembles the pending tiles into a frame.
    ///
    /// Every pixel of the frame must be covered by a tile; a partial frame is
    /// refused rather than silently half-drawn.
    pub fn assemble(
        &mut self,
        dims: Dimensions,
        format: PixelFormat,
    ) -> Result<Frame, RemoteError> {
        let mut frame = Frame::new(dims, format);
        let tiles = core::mem::take(&mut self.tiles);
        let mut covered = vec![false; (dims.width as usize) * (dims.height as usize)];
        for tile in &tiles {
            place_rows(&mut frame, tile.rect, &tile.rows)?;
            for y in u32::from(tile.rect.y)..u32::from(tile.rect.y) + u32::from(tile.rect.h) {
                for x in u32::from(tile.rect.x)..u32::from(tile.rect.x) + u32::from(tile.rect.w) {
                    covered[y as usize * dims.width as usize + x as usize] = true;
                }
            }
        }
        if covered.iter().any(|c| !*c) {
            // Put the tiles back: the caller may want to retry.
            self.tiles = tiles;
            return Err(RemoteError::Incomplete);
        }
        Ok(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use texet_common::Gray;
    use texet_network_core::LoopbackDevice;

    fn test_frame() -> Frame {
        let dims = Dimensions::new(64, 32);
        let mut frame = Frame::new(dims, PixelFormat::Gray4);
        frame.fill(Gray::WHITE);
        for y in 0..32u32 {
            for x in 0..64u32 {
                if (x + y) % 3 == 0 {
                    frame.set(texet_common::Point::new(x, y), Gray::BLACK);
                }
            }
        }
        frame
    }

    /// A budget that makes the device's 2 KiB frame limit bite.
    fn small_caps(frame: &Frame) -> DisplayCapabilities {
        let mut caps = DisplayCapabilities::new(frame.dims(), 4);
        caps.max_rect_bytes = 512;
        caps
    }

    /// Reads everything the device has queued back out of it.
    fn drain_device<D: NetworkDevice>(device: &mut D) -> Vec<u8> {
        let mut out = Vec::new();
        let mut buf = [0u8; 4096];
        while let Ok(n) = device.recv(&mut buf) {
            out.extend_from_slice(&buf[..n]);
        }
        out
    }

    /// The whole path: a frame goes out over the device and comes back
    /// identical, tile by tile.
    #[test]
    fn a_frame_survives_the_round_trip() {
        let frame = test_frame();
        let caps = small_caps(&frame);
        let mut sender = TileSender::new(LoopbackDevice::new(), 64 * 1024);
        let sent = sender
            .send_frame(&frame, &caps)
            .expect("the frame goes out");
        assert!(sent > 1, "a small budget must split the frame");

        let bytes = drain_device(sender.device_mut());
        let mut receiver = TileReceiver::new();
        receiver.feed(&bytes);
        let count = receiver.drain().expect("the updates parse");
        assert_eq!(count, sent);
        let back = receiver
            .assemble(frame.dims(), frame.format())
            .expect("the tiles assemble");
        assert_eq!(back.data(), frame.data());
    }

    /// The device's own budget decides the tiling, and every tile fits into
    /// a device frame.
    #[test]
    fn every_tile_fits_a_device_frame() {
        let frame = test_frame();
        let caps = small_caps(&frame);
        let mut sender = TileSender::new(LoopbackDevice::new(), 64 * 1024);
        sender
            .send_frame(&frame, &caps)
            .expect("the frame goes out");
        // The loopback refuses a frame over its limit, so receiving them all
        // back is the proof that every tile fitted.
        let bytes = drain_device(sender.device_mut());
        assert!(!bytes.is_empty());
    }

    /// A tile that cannot fit is refused, not truncated.
    #[test]
    fn an_oversized_tile_is_refused() {
        let frame = test_frame();
        let mut caps = DisplayCapabilities::new(frame.dims(), 4);
        caps.max_rect_bytes = 64 * 1024; // one tile for the whole frame
        let mut sender = TileSender::new(LoopbackDevice::new(), 256);
        let error = sender
            .send_frame(&frame, &caps)
            .expect_err("the tile does not fit the budget");
        match error {
            RemoteError::TileTooLarge { needed, limit } => {
                assert!(needed > limit);
            }
            other => panic!("unexpected error: {other:?}"),
        }
    }

    /// A truncated stream is not an error — it is "more bytes needed".
    #[test]
    fn a_partial_message_waits_for_more_bytes() {
        let frame = test_frame();
        let caps = small_caps(&frame);
        let mut sender = TileSender::new(LoopbackDevice::new(), 64 * 1024);
        let sent = sender
            .send_frame(&frame, &caps)
            .expect("the frame goes out");
        let bytes = drain_device(sender.device_mut());

        // The stream holds several messages. Cut the last one in half: the
        // earlier ones must still parse, and the cut one must wait.
        let mut receiver = TileReceiver::new();
        receiver.feed(&bytes[..bytes.len() - 3]);
        let parsed = receiver.drain().expect("the whole messages parse");
        assert_eq!(parsed, sent - 1, "only the cut message is missing");
        assert_eq!(receiver.pending(), sent - 1);
    }

    /// Half a frame is not a frame: the receiver refuses to build one.
    #[test]
    fn an_incomplete_frame_is_refused() {
        let frame = test_frame();
        let caps = small_caps(&frame);
        let mut sender = TileSender::new(LoopbackDevice::new(), 64 * 1024);
        sender
            .send_frame(&frame, &caps)
            .expect("the frame goes out");
        let bytes = drain_device(sender.device_mut());

        let mut receiver = TileReceiver::new();
        receiver.feed(&bytes);
        receiver.drain().expect("the updates parse");
        // Throw one tile away.
        let mut tiles = core::mem::take(&mut receiver.tiles);
        tiles.pop();
        receiver.tiles = tiles;
        let error = receiver
            .assemble(frame.dims(), frame.format())
            .expect_err("a hole in the frame is not a frame");
        assert!(matches!(error, RemoteError::Incomplete));
    }
}
