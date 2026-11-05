//! Adversarial input test for the untrusted-document parsers.
//!
//! Documents come from the open internet, so the parsers must survive
//! arbitrary bytes without panicking, hanging, or allocating without bound.
//! This test drives every format parser with truncated, random and
//! deliberately malformed inputs.

use texet_document_formats::{Format, parse};

fn all_formats() -> [Format; 6] {
    [
        Format::PlainText,
        Format::Markdown,
        Format::Json,
        Format::Csv,
        Format::Fb2,
        Format::Docx,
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
        b"a,\"b,c\",d\n",
        b"\"unterminated",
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

/// DOCX is a ZIP holding XML, so the junk that hurts it is a ZIP that is
/// well-formed enough to be opened and a document inside it that is not.
#[test]
fn docx_rejects_junk_without_panicking() {
    let mut rng = Rng(0x0D0C_0D0C);
    for _ in 0..1000 {
        let n = (rng.next() % 256) as usize;
        let mut buf = vec![0u8; n];
        for b in buf.iter_mut() {
            *b = (rng.next() % 256) as u8;
        }
        if buf.len() >= 4 {
            buf[0..4].copy_from_slice(b"PK\x03\x04");
        }
        let _ = parse(&buf, Format::Docx);
    }

    // The fixture itself, truncated at every length: a ZIP that claims an
    // entry the archive does not really hold.
    let fixture = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/sample.docx"),
    )
    .expect("the fixture must exist");
    for cut in 0..fixture.len() {
        let _ = parse(&fixture[..cut], Format::Docx);
    }
}

/// The DEFLATE decoder is hand-written and runs on compressed bytes out of an
/// archive the device did not produce. The junk tests above only reach it
/// when the ZIP happens to be well-formed enough to get that far, so it is
/// driven directly here.
#[test]
fn the_inflate_survives_arbitrary_bytes() {
    let mut rng = Rng(0x1EAF_0E11);
    for _ in 0..4000 {
        let n = (rng.next() % 1024) as usize;
        let mut buf = vec![0u8; n];
        for b in buf.iter_mut() {
            *b = (rng.next() % 256) as u8;
        }
        let mut out = Vec::new();
        // An error is the expected outcome; a panic, an overflow or a
        // runaway allocation is not.
        let _ = texet_document_formats::epub::inflate::inflate(&buf, &mut out, 1 << 16);
        assert!(out.len() <= 1 << 16, "the ceiling must hold");
    }
}

/// The ZIP reader walks a central directory whose every offset is
/// attacker-controlled. It must report an error rather than read out of
/// bounds.
#[test]
fn the_zip_reader_survives_arbitrary_bytes() {
    let mut rng = Rng(0x21B_0A5E);
    for _ in 0..4000 {
        let n = (rng.next() % 1024) as usize;
        let mut buf = vec![0u8; n];
        for b in buf.iter_mut() {
            *b = (rng.next() % 256) as u8;
        }
        if buf.len() >= 4 {
            buf[0..4].copy_from_slice(b"PK\x03\x04");
        }
        let _ = texet_document_formats::epub::zipfile::ZipArchive::parse(&buf);
    }
}

/// The CSV parser's own edge cases, driven with the shapes that make it
/// work hardest: quotes, embedded newlines and commas, and a file that is
/// almost entirely one enormous field.
#[test]
fn the_csv_parser_survives_its_own_edge_cases() {
    let mut rng = Rng(0x0C5_0C5);
    for _ in 0..2000 {
        let n = (rng.next() % 512) as usize;
        let mut buf = vec![0u8; n];
        for b in buf.iter_mut() {
            // Mostly CSV-ish bytes, so the parser is actually exercised
            // rather than rejected on the first byte.
            let pick = rng.next() % 10;
            *b = match pick {
                0 => b'"',
                1 => b',',
                2 => b'\n',
                3 => b'\r',
                4 => b' ',
                _ => (rng.next() % 256) as u8,
            };
        }
        let _ = parse(&buf, Format::Csv);
    }
}

/// A long input with a *valid* header reaches much further into a parser
/// than a short one, and it is the size that makes the difference.
#[test]
fn a_valid_header_with_random_bodies_reaches_deep_code() {
    let mut rng = Rng(0x0DEF_1CE0);
    for _ in 0..500 {
        let n = 4096 + (rng.next() % 4096) as usize;
        let mut buf = vec![0u8; n];
        for b in buf.iter_mut() {
            *b = (rng.next() % 256) as u8;
        }
        // A ZIP local file header, and an XML declaration: both pass the
        // magic check, so the parsers actually run.
        buf[0..4].copy_from_slice(b"PK\x03\x04");
        let _ = parse(&buf, Format::Epub);
        buf[0..5].copy_from_slice(b"<?xml");
        let _ = parse(&buf, Format::Fb2);
        let _ = parse(&buf, Format::Json);
    }
}
