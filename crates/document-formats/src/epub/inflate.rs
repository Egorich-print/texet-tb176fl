//! A bounded raw-DEFLATE decompressor (RFC 1951) — the decompression side of
//! the EPUB ZIP container.
//!
//! Deliberately minimal: a fixed 32 KiB sliding window, output appended to
//! the caller's buffer, a hard per-call output ceiling so a hostile stream
//! cannot exhaust memory. Huffman decoding follows the canonical
//! construction (the `puff.c` shape) — no tables, no unsafe, no
//! dependencies.

use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

/// Decompression failure reasons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InflateError {
    UnexpectedEof,
    BadBlockType,
    BadLengthCode,
    BadDistance,
    BadCodeLengthRepeat,
    InvalidHuffmanCode,
    OutputCeiling(usize),
}

impl fmt::Display for InflateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InflateError::UnexpectedEof => write!(f, "deflate stream ended unexpectedly"),
            InflateError::BadBlockType => write!(f, "reserved or corrupt deflate block"),
            InflateError::BadLengthCode => write!(f, "invalid length code"),
            InflateError::BadDistance => write!(f, "distance beyond window"),
            InflateError::BadCodeLengthRepeat => write!(f, "invalid code-length repeat"),
            InflateError::InvalidHuffmanCode => write!(f, "invalid huffman code"),
            InflateError::OutputCeiling(n) => write!(f, "decompressed output exceeds {n} bytes"),
        }
    }
}

struct BitReader<'a> {
    data: &'a [u8],
    pos: usize,
    /// 64-bit accumulator: loads never shift by >= 32, so `need` can top up
    /// multiple bytes at once without overflow.
    bitbuf: u64,
    bitcnt: u32,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        BitReader {
            data,
            pos: 0,
            bitbuf: 0,
            bitcnt: 0,
        }
    }

    fn need(&mut self, n: u32) -> Result<(), InflateError> {
        debug_assert!(n <= 32);
        while self.bitcnt < n {
            let byte = *self.data.get(self.pos).ok_or(InflateError::UnexpectedEof)? as u64;
            self.pos += 1;
            self.bitbuf |= byte << self.bitcnt;
            self.bitcnt += 8;
        }
        Ok(())
    }

    fn bits(&mut self, n: u32) -> Result<u32, InflateError> {
        if n == 0 {
            return Ok(0);
        }
        self.need(n)?;
        let v = (self.bitbuf & ((1u64 << n) - 1)) as u32;
        self.bitbuf >>= n;
        self.bitcnt -= n;
        Ok(v)
    }

    /// Discards bits up to the next byte boundary (stored-block headers).
    fn align_byte(&mut self) {
        let drop = self.bitcnt % 8;
        self.bitbuf >>= drop;
        self.bitcnt -= drop;
    }
}

/// Canonical Huffman decoding table (counts per length + sorted symbols).
struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    /// Builds a table from code lengths; rejects over-subscribed codes
    /// (Kraft inequality). Incomplete codes are tolerated — DEFLATE allows
    /// them for single-symbol distance trees.
    fn build(lengths: &[u8]) -> Result<Self, InflateError> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            counts[l as usize] += 1;
        }
        counts[0] = 0;
        let mut left: i32 = 1;
        for count in counts.iter().take(16).skip(1) {
            left <<= 1;
            left -= *count as i32;
            if left < 0 {
                return Err(InflateError::InvalidHuffmanCode);
            }
        }
        let mut offs = [0u16; 16];
        for len in 1..15 {
            offs[len + 1] = offs[len] + counts[len];
        }
        let mut symbols = vec![0u16; lengths.iter().filter(|&&l| l != 0).count()];
        for (sym, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbols[offs[l as usize] as usize] = sym as u16;
                offs[l as usize] += 1;
            }
        }
        Ok(Huffman { counts, symbols })
    }

    /// Decodes one symbol, one bit at a time (canonical-Huffman search).
    fn decode(&self, br: &mut BitReader) -> Result<u16, InflateError> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..16 {
            code |= br.bits(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                let idx = (index + (code - first)) as usize;
                return self
                    .symbols
                    .get(idx)
                    .copied()
                    .ok_or(InflateError::InvalidHuffmanCode);
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err(InflateError::InvalidHuffmanCode)
    }
}

const LENGTH_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const CLEN_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

const WINDOW: usize = 32 * 1024;

/// Inflates a raw DEFLATE stream, appending at most `ceiling` bytes to
/// `out`.
pub fn inflate(data: &[u8], out: &mut Vec<u8>, ceiling: usize) -> Result<(), InflateError> {
    let start_len = out.len();
    let mut window = vec![0u8; WINDOW];
    let mut window_len = 0usize;
    let mut br = BitReader::new(data);

    loop {
        let last = br.bits(1)?;
        match br.bits(2)? {
            0 => {
                br.align_byte();
                let len = br.bits(16)? as usize;
                let nlen = br.bits(16)? as usize;
                if len != (!nlen & 0xFFFF) {
                    return Err(InflateError::BadBlockType);
                }
                if out.len() - start_len + len > ceiling {
                    return Err(InflateError::OutputCeiling(ceiling));
                }
                let mut st = BlockState {
                    out,
                    window: &mut window,
                    window_len,
                    ceiling,
                    start_len,
                };
                for _ in 0..len {
                    let b = br.bits(8)? as u8;
                    st.push(b)?;
                }
                window_len = st.window_len;
            }
            1 => {
                let mut lengths = [0u8; 288];
                for (i, l) in lengths.iter_mut().enumerate() {
                    *l = if i < 144 {
                        8
                    } else if i < 256 {
                        9
                    } else if i < 280 {
                        7
                    } else {
                        8
                    };
                }
                let lit = Huffman::build(&lengths)?;
                let dist = Huffman::build(&[5u8; 30])?;
                let mut st = BlockState {
                    out,
                    window: &mut window,
                    window_len,
                    ceiling,
                    start_len,
                };
                inflate_huffman_block(&mut br, &mut st, &lit, &dist)?;
            }
            2 => {
                let (lit, dist) = dynamic_trees(&mut br)?;
                let mut st = BlockState {
                    out,
                    window: &mut window,
                    window_len,
                    ceiling,
                    start_len,
                };
                inflate_huffman_block(&mut br, &mut st, &lit, &dist)?;
            }
            _ => return Err(InflateError::BadBlockType),
        }
        if last == 1 {
            break;
        }
    }
    if out.len() - start_len > ceiling {
        return Err(InflateError::OutputCeiling(ceiling));
    }
    Ok(())
}

/// Reads the dynamic-Huffman code descriptions (HLIT/HDIST/HCLEN and the
/// code-length alphabet's run-length coding), returning the literal and
/// distance trees.
fn dynamic_trees(br: &mut BitReader) -> Result<(Huffman, Huffman), InflateError> {
    let hlit = br.bits(5)? as usize + 257;
    let hdist = br.bits(5)? as usize + 1;
    let hclen = br.bits(4)? as usize + 4;
    let mut clen = [0u8; 19];
    for &ord in CLEN_ORDER.iter().take(hclen) {
        clen[ord] = br.bits(3)? as u8;
    }
    let clen_tree = Huffman::build(&clen)?;

    let total = hlit + hdist;
    let mut lengths = vec![0u8; total];
    let mut i = 0usize;
    while i < total {
        match clen_tree.decode(br)? {
            sym @ 0..=15 => {
                // A literal code length.
                lengths[i] = sym as u8;
                i += 1;
            }
            16 => {
                // Copy the previous length 3..=6 times.
                if i == 0 {
                    return Err(InflateError::BadCodeLengthRepeat);
                }
                let prev = lengths[i - 1];
                let rep = 3 + br.bits(2)? as usize;
                if i + rep > total {
                    return Err(InflateError::BadCodeLengthRepeat);
                }
                for _ in 0..rep {
                    lengths[i] = prev;
                    i += 1;
                }
            }
            17 => {
                // 3..=10 zeros.
                let rep = 3 + br.bits(3)? as usize;
                if i + rep > total {
                    return Err(InflateError::BadCodeLengthRepeat);
                }
                i += rep;
            }
            18 => {
                // 11..=138 zeros.
                let rep = 11 + br.bits(7)? as usize;
                if i + rep > total {
                    return Err(InflateError::BadCodeLengthRepeat);
                }
                i += rep;
            }
            _ => return Err(InflateError::BadCodeLengthRepeat),
        }
    }
    Ok((
        Huffman::build(&lengths[..hlit])?,
        Huffman::build(&lengths[hlit..])?,
    ))
}

/// Shared state of one inflate call, threaded through block decoding.
struct BlockState<'w> {
    out: &'w mut Vec<u8>,
    window: &'w mut [u8],
    window_len: usize,
    ceiling: usize,
    start_len: usize,
}

impl BlockState<'_> {
    fn produced(&self) -> usize {
        self.out.len() - self.start_len
    }

    fn push(&mut self, b: u8) -> Result<(), InflateError> {
        if self.produced() >= self.ceiling {
            return Err(InflateError::OutputCeiling(self.ceiling));
        }
        self.out.push(b);
        self.window[self.window_len % WINDOW] = b;
        self.window_len += 1;
        Ok(())
    }

    fn copy_match(&mut self, distance: usize, len: usize) -> Result<(), InflateError> {
        if self.produced() + len > self.ceiling {
            return Err(InflateError::OutputCeiling(self.ceiling));
        }
        for _ in 0..len {
            let src = (self.window_len - distance) % WINDOW;
            let b = self.window[src];
            self.out.push(b);
            self.window[self.window_len % WINDOW] = b;
            self.window_len += 1;
        }
        Ok(())
    }
}

/// Decodes literals and length/distance pairs until end-of-block.
fn inflate_huffman_block(
    br: &mut BitReader,
    st: &mut BlockState,
    lit: &Huffman,
    dist: &Huffman,
) -> Result<(), InflateError> {
    loop {
        let sym = lit.decode(br)?;
        match sym {
            0..=255 => st.push(sym as u8)?,
            256 => return Ok(()),
            257..=285 => {
                let li = (sym - 257) as usize;
                let len = LENGTH_BASE[li] as usize + br.bits(LENGTH_EXTRA[li] as u32)? as usize;
                let dsym = dist.decode(br)? as usize;
                if dsym >= DIST_BASE.len() {
                    return Err(InflateError::BadDistance);
                }
                let distance =
                    DIST_BASE[dsym] as usize + br.bits(DIST_EXTRA[dsym] as u32)? as usize;
                if distance > st.window_len {
                    return Err(InflateError::BadDistance);
                }
                st.copy_match(distance, len)?;
            }
            _ => return Err(InflateError::BadLengthCode),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::String;

    /// Builds a stored-block deflate stream (type 00) from `payload`.
    fn stored_stream(payload: &[u8]) -> Vec<u8> {
        let mut out = vec![0x01]; // BFINAL=1, BTYPE=00
        out.extend_from_slice(&(payload.len() as u16).to_le_bytes());
        out.extend_from_slice(&(!(payload.len() as u16)).to_le_bytes());
        out.extend_from_slice(payload);
        out
    }

    #[test]
    fn stored_block_roundtrips() {
        let payload = b"hello epub, hello deflate";
        let mut out = Vec::new();
        inflate(&stored_stream(payload), &mut out, 4096).unwrap();
        assert_eq!(out, payload);
    }

    #[test]
    fn ceiling_is_enforced() {
        let payload = vec![0xABu8; 100];
        let mut out = Vec::new();
        assert_eq!(
            inflate(&stored_stream(&payload), &mut out, 16),
            Err(InflateError::OutputCeiling(16))
        );
    }

    #[test]
    fn truncated_stream_errors() {
        let mut out = Vec::new();
        assert_eq!(
            inflate(&[0x01, 0x05, 0x00], &mut out, 4096),
            Err(InflateError::UnexpectedEof)
        );
    }

    fn hex(s: &str) -> Vec<u8> {
        let mut out = Vec::new();
        let cleaned: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        for i in (0..cleaned.len()).step_by(2) {
            out.push(u8::from_str_radix(&cleaned[i..i + 2], 16).unwrap());
        }
        out
    }

    // Reference vectors generated with Python zlib (raw deflate, wbits=-15)
    // during the EPUB work; pinned so regressions in the Huffman paths are
    // loud.

    #[test]
    fn fixed_huffman_vector_from_zlib() {
        // zlib level 1 over "hello hello hello hello world" — fixed codes.
        let stream = hex("cb48cdc9c957c8c020cbf38b725200");
        let mut out = Vec::new();
        inflate(&stream, &mut out, 4096).unwrap();
        assert_eq!(out, b"hello hello hello hello world");
    }

    #[test]
    fn dynamic_huffman_vector_from_zlib() {
        // zlib level 9 over a 527-byte text — dynamic codes with matches.
        let stream = hex(
            "edca310ec2300c46e1abfc27e82190901840620089d525a63529769a382de4f4204ec1c0f8f43e1f1973
             956b449f6d55dcec897b7da4025b38c33f7ba2f642b0a1fbd61fff18de1ecf1b5c76a7c31e8972111de
             05c1c819cb08a8fc89cd8c5c514a4015565ae0cb7c85a30496434d2263de5ee0d",
        );
        let mut out = Vec::new();
        inflate(&stream, &mut out, 8192).unwrap();
        assert_eq!(out.len(), 527);
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("the quick brown fox"));
        assert!(text.ends_with("zanzibar."));
    }

    #[test]
    fn dynamic_huffman_runs_vector_from_zlib() {
        // zlib level 9 over 2000 zeros + "AB"*500 + 1000 zeros — long
        // matches spanning the window.
        let stream = hex("edd4010d000008c3b05b03ffa2d0c1d3cec31200e0bb5949ed391df43b");
        let mut out = Vec::new();
        inflate(&stream, &mut out, 8192).unwrap();
        assert_eq!(out.len(), 4000);
        assert!(out[..2000].iter().all(|&b| b == 0));
        assert_eq!(&out[2000..3000], b"AB".repeat(500));
        assert!(out[3000..].iter().all(|&b| b == 0));
    }
}
