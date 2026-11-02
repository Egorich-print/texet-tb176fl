//! EPUB support: a bounded ZIP container reader (with raw-DEFLATE
//! decompression), a minimal XML pull-parser for `container.xml` and the
//! OPF package document, and an XHTML-to-DocumentIR converter for spine
//! items.
//!
//! Module map:
//!
//! * [`zipfile`] — the ZIP container (stored + deflate entries);
//! * [`inflate`] — raw DEFLATE (RFC 1951);
//! * `opf` / `xhtml` live in the parent `epub` parse pipeline
//!   ([`parse_epub`]).

pub mod inflate;
pub mod reader;
pub mod xml;
pub mod zipfile;

pub use reader::parse_epub;
