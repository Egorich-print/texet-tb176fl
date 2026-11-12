//! Prints the Windows-1251 table as the decoder sees it.
//!
//! This is the **real** implementation, not a copy of it: the oracle in
//! `scripts/check-cp1251-reference.py` runs this binary and compares its
//! output with Python's own `cp1251` codec. A copy of the table would be a
//! second table — and a second table can be wrong in a way the first one is
//! not, which is the whole reason the check exists (E-342, E-347).
//!
//! The output is one line per byte, `0xNN U+XXXX`, so that a script can
//! read it without knowing anything about Rust.

use texet_document_formats::cp1251::cp1251_char;

fn main() {
    for byte in 0u16..=255 {
        let character = cp1251_char(byte as u8);
        println!("0x{byte:02X} U+{:04X}", character as u32);
    }
}
