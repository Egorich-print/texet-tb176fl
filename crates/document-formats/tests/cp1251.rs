//! The Windows-1251 table, and what the FB2 decoder makes of it.
//!
//! The decoder used to cover only the **letters** — 65 of the 127
//! non-ASCII bytes — so every byte of the punctuation block (« » „ “ ” –
//! — … № and forty more) arrived as `U+FFFD`: a Russian reader saw
//! replacement boxes where the punctuation should be.
//!
//! The expectation below is the **WHATWG index** for windows-1251 — the
//! published standard — with one byte changed: Microsoft's own table
//! leaves `0x98` undefined, so it is the replacement character here,
//! while the WHATWG index maps it to `U+0098`. Every other byte is the
//! same in the two authorities. The divergence is recorded in
//! `crates/document-formats/src/cp1251.rs`, and the table itself is
//! checked against **Python's own codec** by
//! `scripts/check-cp1251-reference.py` — an implementation nobody in this
//! repository wrote, which is the only kind that can see a wrong constant
//! (E-342, E-347).

use texet_document_core::{Block, Document};
use texet_document_formats::cp1251::{CP1251, cp1251_char};
use texet_document_formats::{Format, parse};

/// The WHATWG index for windows-1251, sixteen bytes to a line — one line
/// per row of the published index.
#[rustfmt::skip]
const EXPECTED: [u32; 256] = [
    0x0000, 0x0001, 0x0002, 0x0003, 0x0004, 0x0005, 0x0006, 0x0007, 0x0008, 0x0009, 0x000A, 0x000B, 0x000C, 0x000D, 0x000E, 0x000F, // 0x00
    0x0010, 0x0011, 0x0012, 0x0013, 0x0014, 0x0015, 0x0016, 0x0017, 0x0018, 0x0019, 0x001A, 0x001B, 0x001C, 0x001D, 0x001E, 0x001F, // 0x10
    0x0020, 0x0021, 0x0022, 0x0023, 0x0024, 0x0025, 0x0026, 0x0027, 0x0028, 0x0029, 0x002A, 0x002B, 0x002C, 0x002D, 0x002E, 0x002F, // 0x20
    0x0030, 0x0031, 0x0032, 0x0033, 0x0034, 0x0035, 0x0036, 0x0037, 0x0038, 0x0039, 0x003A, 0x003B, 0x003C, 0x003D, 0x003E, 0x003F, // 0x30
    0x0040, 0x0041, 0x0042, 0x0043, 0x0044, 0x0045, 0x0046, 0x0047, 0x0048, 0x0049, 0x004A, 0x004B, 0x004C, 0x004D, 0x004E, 0x004F, // 0x40
    0x0050, 0x0051, 0x0052, 0x0053, 0x0054, 0x0055, 0x0056, 0x0057, 0x0058, 0x0059, 0x005A, 0x005B, 0x005C, 0x005D, 0x005E, 0x005F, // 0x50
    0x0060, 0x0061, 0x0062, 0x0063, 0x0064, 0x0065, 0x0066, 0x0067, 0x0068, 0x0069, 0x006A, 0x006B, 0x006C, 0x006D, 0x006E, 0x006F, // 0x60
    0x0070, 0x0071, 0x0072, 0x0073, 0x0074, 0x0075, 0x0076, 0x0077, 0x0078, 0x0079, 0x007A, 0x007B, 0x007C, 0x007D, 0x007E, 0x007F, // 0x70
    0x0402, 0x0403, 0x201A, 0x0453, 0x201E, 0x2026, 0x2020, 0x2021, 0x20AC, 0x2030, 0x0409, 0x2039, 0x040A, 0x040C, 0x040B, 0x040F, // 0x80
    0x0452, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0xFFFD, 0x2122, 0x0459, 0x203A, 0x045A, 0x045C, 0x045B, 0x045F, // 0x90
    0x00A0, 0x040E, 0x045E, 0x0408, 0x00A4, 0x0490, 0x00A6, 0x00A7, 0x0401, 0x00A9, 0x0404, 0x00AB, 0x00AC, 0x00AD, 0x00AE, 0x0407, // 0xA0
    0x00B0, 0x00B1, 0x0406, 0x0456, 0x0491, 0x00B5, 0x00B6, 0x00B7, 0x0451, 0x2116, 0x0454, 0x00BB, 0x0458, 0x0405, 0x0455, 0x0457, // 0xB0
    0x0410, 0x0411, 0x0412, 0x0413, 0x0414, 0x0415, 0x0416, 0x0417, 0x0418, 0x0419, 0x041A, 0x041B, 0x041C, 0x041D, 0x041E, 0x041F, // 0xC0
    0x0420, 0x0421, 0x0422, 0x0423, 0x0424, 0x0425, 0x0426, 0x0427, 0x0428, 0x0429, 0x042A, 0x042B, 0x042C, 0x042D, 0x042E, 0x042F, // 0xD0
    0x0430, 0x0431, 0x0432, 0x0433, 0x0434, 0x0435, 0x0436, 0x0437, 0x0438, 0x0439, 0x043A, 0x043B, 0x043C, 0x043D, 0x043E, 0x043F, // 0xE0
    0x0440, 0x0441, 0x0442, 0x0443, 0x0444, 0x0445, 0x0446, 0x0447, 0x0448, 0x0449, 0x044A, 0x044B, 0x044C, 0x044D, 0x044E, 0x044F, // 0xF0
];

/// A sentence in Windows-1251, byte for byte: «Привет» — мир! Издание №1…
/// „цитата“ — конец.
///
/// The bytes are written out rather than encoded by the table under test:
/// a test that built its input with the code it checks would agree with
/// every bug in it.
#[rustfmt::skip]
const WINDOWS_1251_TEXT: &[u8] = b"\xAB\xCF\xF0\xE8\xE2\xE5\xF2\xBB\x20\x97\x20\xEC\xE8\xF0\x21\x20\xC8\xE7\xE4\xE0\xED\xE8\xE5\x20\xB9\x31\x85\x20\x84\xF6\xE8\xF2\xE0\xF2\xE0\x93\x20\x97\x20\xEA\xEE\xED\xE5\xF6\x2E";

/// The same sentence, as the reader must show it.
const READ_TEXT: &str = "«Привет» — мир! Издание №1… „цитата“ — конец.";

/// Every character of the document, in order.
fn document_text(doc: &Document) -> String {
    let mut out = String::new();
    for block in &doc.blocks {
        if let Block::Paragraph { spans } | Block::Quote { spans } = block {
            for span in spans {
                out.push_str(&span.text);
            }
            out.push('\n');
        }
    }
    out
}

#[test]
fn every_byte_carries_its_windows_1251_character() {
    for (byte, expected) in EXPECTED.iter().enumerate() {
        let character = CP1251[byte];
        assert_eq!(
            character as u32, *expected,
            "byte 0x{byte:02X} carries U+{:04X}, the index says U+{expected:04X}",
            character as u32
        );
    }
}

#[test]
fn the_function_reads_the_table() {
    // The decoder's function *is* the table: a second copy of the mapping
    // beside it would be a second thing that could drift away from it.
    for byte in 0u16..=255 {
        assert_eq!(cp1251_char(byte as u8), CP1251[byte as usize]);
    }
}

#[test]
fn the_punctuation_block_is_not_replacement_characters() {
    let punctuation = [
        (0xAB, '«'),
        (0xBB, '»'),
        (0x84, '„'),
        (0x93, '“'),
        (0x94, '”'),
        (0x96, '–'),
        (0x97, '—'),
        (0x85, '…'),
        (0xB9, '№'),
        (0x88, '€'),
        (0x99, '™'),
        (0x95, '•'),
    ];
    for (byte, character) in punctuation {
        assert_eq!(cp1251_char(byte), character, "byte 0x{byte:02X}");
        assert_ne!(cp1251_char(byte), '\u{FFFD}', "byte 0x{byte:02X}");
    }
}

#[test]
fn an_fb2_in_windows_1251_decodes_its_punctuation() {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"<?xml version=\"1.0\" encoding=\"windows-1251\"?>");
    bytes.extend_from_slice(b"<FictionBook><body><section><p>");
    bytes.extend_from_slice(WINDOWS_1251_TEXT);
    bytes.extend_from_slice(b"</p></section></body></FictionBook>");

    let doc = parse(&bytes, Format::Fb2).expect("the book must parse");
    let text = document_text(&doc);
    assert!(
        text.contains(READ_TEXT),
        "the text is {text:?}, and it must carry {READ_TEXT:?}"
    );
    assert!(
        !text.contains('\u{FFFD}'),
        "a replacement character survived: {text:?}"
    );
}

#[test]
fn the_whole_high_half_decodes_without_replacement_characters() {
    // Every byte of 0x80..=0xBF except 0x98 — the one byte Microsoft's
    // table leaves undefined — must arrive as itself.
    for byte in 0x80u8..=0xBF {
        if byte == 0x98 {
            continue;
        }
        assert_ne!(
            cp1251_char(byte),
            '\u{FFFD}',
            "byte 0x{byte:02X} is still a replacement character"
        );
    }
}
