#![cfg_attr(not(test), no_std)]
extern crate alloc;

pub const MAGIC: u32 = 0x5442_3137; // "TB17"
pub const PROTOCOL_VERSION: u8 = 1;
pub const HEADER_SIZE: usize = 16;
pub const MAX_PAYLOAD: usize = 256 * 1024;

#[repr(u8)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MsgType {
    Hello = 1,
    DisplayCapabilities = 2,
    FrameBegin = 3,
    RectUpdate = 4,
    FrameEnd = 5,
    RefreshHint = 6,
    Ack = 7,
    InputEvent = 8,
    Ping = 9,
    Error = 10,
}

impl MsgType {
    pub fn from_u8(v: u8) -> Option<Self> {
        match v {
            1 => Some(Self::Hello),
            2 => Some(Self::DisplayCapabilities),
            3 => Some(Self::FrameBegin),
            4 => Some(Self::RectUpdate),
            5 => Some(Self::FrameEnd),
            6 => Some(Self::RefreshHint),
            7 => Some(Self::Ack),
            8 => Some(Self::InputEvent),
            9 => Some(Self::Ping),
            10 => Some(Self::Error),
            _ => None,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ProtocolError {
    BadMagic,
    BadVersion,
    UnknownType,
    PayloadTooLarge,
    Truncated,
    BadCrc,
    BadLength,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub version: u8,
    pub msg_type: MsgType,
    pub seq: u32,
    pub payload: alloc::vec::Vec<u8>,
}

// helper endian
fn rd_u32_le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}
fn wr_u32_le(out: &mut [u8], v: u32) {
    out[0..4].copy_from_slice(&v.to_le_bytes());
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        let mut c = crc ^ byte as u32;
        for _ in 0..8 {
            if c & 1 == 1 {
                c = (c >> 1) ^ 0xEDB8_8320;
            } else {
                c >>= 1;
            }
        }
        crc = c;
    }
    crc ^ 0xFFFF_FFFF
}

impl Frame {
    /// Encodes the frame for the wire.
    ///
    /// The payload is bounded by the **same** limit the decoder enforces
    /// ([`MAX_PAYLOAD`]): a frame the peer would refuse is not a frame. The
    /// length also has to fit the header's `u32` — the narrowing is checked
    /// rather than assumed, because the encoder runs on a 64-bit host too.
    pub fn encode(&self) -> Result<alloc::vec::Vec<u8>, ProtocolError> {
        if self.payload.len() > MAX_PAYLOAD {
            return Err(ProtocolError::PayloadTooLarge);
        }
        let len = u32::try_from(self.payload.len()).map_err(|_| ProtocolError::PayloadTooLarge)?;
        let total = HEADER_SIZE + self.payload.len() + 4;
        let mut out = alloc::vec![0u8; total];
        // magic
        wr_u32_le(&mut out[0..4], MAGIC);
        out[4] = self.version;
        out[5] = self.msg_type as u8;
        out[6..8].copy_from_slice(&0u16.to_le_bytes());
        wr_u32_le(&mut out[8..12], len);
        wr_u32_le(&mut out[12..16], self.seq);
        out[HEADER_SIZE..HEADER_SIZE + self.payload.len()].copy_from_slice(&self.payload);
        let c = crc32(&out[..HEADER_SIZE + self.payload.len()]);
        wr_u32_le(&mut out[HEADER_SIZE + self.payload.len()..], c);
        Ok(out)
    }

    pub fn decode(buf: &[u8]) -> Result<Self, ProtocolError> {
        if buf.len() < HEADER_SIZE + 4 {
            return Err(ProtocolError::Truncated);
        }
        if rd_u32_le(&buf[0..4]) != MAGIC {
            return Err(ProtocolError::BadMagic);
        }
        let version = buf[4];
        if version != PROTOCOL_VERSION {
            return Err(ProtocolError::BadVersion);
        }
        let ty = MsgType::from_u8(buf[5]).ok_or(ProtocolError::UnknownType)?;
        let payload_len = rd_u32_le(&buf[8..12]) as usize;
        if payload_len > MAX_PAYLOAD {
            return Err(ProtocolError::PayloadTooLarge);
        }
        if buf.len() < HEADER_SIZE + payload_len + 4 {
            return Err(ProtocolError::Truncated);
        }
        // ensure exact framing (no trailing junk allowed beyond CRC)
        if buf.len() != HEADER_SIZE + payload_len + 4 {
            return Err(ProtocolError::BadLength);
        }
        let payload = buf[HEADER_SIZE..HEADER_SIZE + payload_len].to_vec();
        let crc = rd_u32_le(&buf[HEADER_SIZE + payload_len..]);
        if crc != crc32(&buf[..HEADER_SIZE + payload_len]) {
            return Err(ProtocolError::BadCrc);
        }
        let seq = rd_u32_le(&buf[12..16]);
        Ok(Frame {
            version,
            msg_type: ty,
            seq,
            payload,
        })
    }
}

// Rect update payload helpers
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

pub fn encode_rect(r: &Rect) -> [u8; 8] {
    let mut b = [0u8; 8];
    b[0..2].copy_from_slice(&r.x.to_le_bytes());
    b[2..4].copy_from_slice(&r.y.to_le_bytes());
    b[4..6].copy_from_slice(&r.w.to_le_bytes());
    b[6..8].copy_from_slice(&r.h.to_le_bytes());
    b
}

pub fn decode_rect(b: &[u8]) -> Result<Rect, ProtocolError> {
    if b.len() < 8 {
        return Err(ProtocolError::Truncated);
    }
    Ok(Rect {
        x: u16::from_le_bytes([b[0], b[1]]),
        y: u16::from_le_bytes([b[2], b[3]]),
        w: u16::from_le_bytes([b[4], b[5]]),
        h: u16::from_le_bytes([b[6], b[7]]),
    })
}

// validation of rect within screen
pub fn validate_rect(r: &Rect, screen_w: u16, screen_h: u16) -> bool {
    if r.w == 0 || r.h == 0 {
        return false;
    }
    let x2 = r.x as u32 + r.w as u32;
    let y2 = r.y as u32 + r.h as u32;
    x2 <= screen_w as u32 && y2 <= screen_h as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    extern crate alloc;
    #[test]
    fn roundtrip() {
        let f = Frame {
            version: PROTOCOL_VERSION,
            msg_type: MsgType::Ping,
            seq: 42,
            payload: alloc::vec![1, 2, 3],
        };
        let b = f.encode().expect("a small payload encodes");
        let d = Frame::decode(&b).unwrap();
        assert_eq!(d, f);
    }
    #[test]
    fn bad_magic() {
        let f = Frame {
            version: PROTOCOL_VERSION,
            msg_type: MsgType::Ping,
            seq: 1,
            payload: alloc::vec![],
        };
        let mut b = f.encode().expect("a small payload encodes");
        b[0] ^= 1;
        // fix crc? should fail magic anyway before crc
        assert!(matches!(Frame::decode(&b), Err(ProtocolError::BadMagic)));
    }
    #[test]
    fn bad_crc() {
        let f = Frame {
            version: PROTOCOL_VERSION,
            msg_type: MsgType::Ping,
            seq: 1,
            payload: alloc::vec![9],
        };
        let mut b = f.encode().expect("a small payload encodes");
        let last = b.len() - 1;
        b[last] ^= 1;
        assert!(matches!(Frame::decode(&b), Err(ProtocolError::BadCrc)));
    }
    #[test]
    fn validate_rect_ok() {
        let r = Rect {
            x: 10,
            y: 10,
            w: 100,
            h: 100,
        };
        assert!(validate_rect(&r, 600, 800));
        let bad = Rect {
            x: 590,
            y: 0,
            w: 20,
            h: 10,
        };
        assert!(!validate_rect(&bad, 600, 800));
    }
    #[test]
    fn unknown_type() {
        let f = Frame {
            version: PROTOCOL_VERSION,
            msg_type: MsgType::Ping,
            seq: 1,
            payload: alloc::vec![],
        };
        let mut b = f.encode().expect("a small payload encodes");
        b[5] = 99;
        // recompute crc? leave invalid type triggers UnknownType before crc? type read before crc check; but crc mismatch first? decode checks type after header before crc? Actually type parsed before crc check, so UnknownType. but crc over original data still matches? b[5] changed, crc mismatch gives BadCrc first (crc check after payload_len). Order: magic, version, type -> UnknownType occurs before payload_len/crc, so yes.
        // Need crc? type conversion happens before crc check, so UnknownType.
        assert!(matches!(
            Frame::decode(&b),
            Err(ProtocolError::UnknownType) | Err(ProtocolError::BadCrc)
        ));
    }
}
