//! Adversarial input test for the untrusted-document parsers.
//!
//! Documents come from the open internet, so the parsers must survive
//! arbitrary bytes without panicking, hanging, or allocating without bound.
//! This test drives every format parser with truncated, random and
//! deliberately malformed inputs.

use texet_document_formats::{Format, parse};

fn all_formats() -> [Format; 4] {
    [
        Format::PlainText,
        Format::Markdown,
        Format::Json,
        Format::Fb2,
    ]
}

/// A small xorshift generator, so the test needs no dependency.
struct Rng(u32);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }
}

#[test]
fn parsers_never_panic_on_junk() {
    let mut rng = Rng(0x1234_5678);

    let seeds: &[&[u8]] = &[
        b"",
        b"\x00",
        b"<?xml version=\"1.0\"?><FictionBook><body><section><p>",
        b"PK\x03\x04",
        b"PK\x03\x04\x00\x00\x00\x00",
        b"<FictionBook><description><title-info><book-title>x</book-title>",
        b"\xff\xfe\x00broken",
        b"{\"a\":[1,2,3],",
        b"# \n\n\n```\nunterminated fence",
    ];

    for f in all_formats() {
        for s in seeds {
            let _ = parse(s, f);
        }
    }

    // Random bytes, every length up to 512.
    for _ in 0..2000 {
        let n = (rng.next() % 512) as usize;
        let mut buf = vec![0u8; n];
        for b in buf.iter_mut() {
            *b = (rng.next() % 256) as u8;
        }
        for f in all_formats() {
            let _ = parse(&buf, f);
        }
    }
}

#[test]
fn epub_rejects_junk_without_panicking() {
    let mut rng = Rng(0x0BAD_C0DE);
    for _ in 0..1000 {
        let n = (rng.next() % 256) as usize;
        let mut buf = vec![0u8; n];
        for b in buf.iter_mut() {
            *b = (rng.next() % 256) as u8;
        }
        if buf.len() >= 4 {
            buf[0..4].copy_from_slice(b"PK\x03\x04");
        }
        let _ = parse(&buf, Format::Epub);
    }
}
