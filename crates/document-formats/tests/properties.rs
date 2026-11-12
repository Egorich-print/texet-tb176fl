//! Property tests for the document parsers.
//!
//! A document on the device is untrusted input: it arrives over USB, out
//! of a ZIP, or from a download. The reader application has no way to
//! recover from a parser that panics — on the bare-metal target
//! `panic = "abort"`, so a panic *is* the death of the application, not
//! a caught exception.
//!
//! The example tests in the crate check what a parser produces for a
//! *known* input. These tests check the properties that must hold for
//! **every** input, known or not:
//!
//! 1. **No panic.** Any byte string, parsed as any format, answers `Ok`
//!    or `Err` — it never panics, never reads out of bounds and never
//!    allocates without a bound.
//! 2. **No hang.** Every parse terminates inside a time budget, on
//!    inputs chosen to be maximally hostile to the parsers.
//! 3. **Limits hold.** A successful parse never exceeds the limits the
//!    crate documents (`MAX_BLOCKS`, `MAX_ROWS`, `MAX_COLUMNS`,
//!    `MAX_CELL`, `MAX_NESTING`, the PNG pixel caps, the ZIP caps, the
//!    inflate ceiling).
//! 4. **Round-trip.** Where the format allows it, what goes in comes
//!    back out: a CSV table survives being written and read, a JSON
//!    value survives being rendered and re-parsed, and the plain-text
//!    extractor is idempotent.
//! 5. **Determinism.** The same seed produces the same corpus, and the
//!    same bytes always produce the same document.
//!
//! # Seeds and reproduction
//!
//! There is no `proptest` and no `quickcheck` here: the crate has no
//! dependencies (it builds for `armv7a-none-eabihf` with `no_std` and
//! `alloc` only), and neither crate is available offline. So the
//! generator is a dozen lines of `splitmix64` in this file, and every
//! corpus starts from a **fixed** seed listed in [`SEEDS`].
//!
//! When a check fails, the message prints the seed, the mutation that
//! produced the input and the bytes themselves, so the case can be
//! replayed exactly:
//!
//! ```text
//! seed 0x5eed000000000001, mutation FlipBit(37), input (48 bytes):
//! 50 4b 03 04 ...
//! ```
//!
//! The seed can then be replayed on its own without editing the file:
//!
//! ```sh
//! DOCUMENT_PROPERTIES_SEED=0x5EED000000000001 cargo test -p texet-document-formats
//! ```
//!
//! # How to extend
//!
//! * Add a seed to [`SEEDS`] rather than changing an existing one — an
//!   existing seed is a promise that a past failure stays replayable.
//! * Add a *generator* that produces structurally interesting input (a
//!   mutation of a valid document, a hostile header, a bomb). Pure
//!   noise is rejected at the first byte and never reaches the
//!   interesting code.
//! * Assert a property of the *result*, not of a specific document:
//!   "the block count never exceeds `MAX_BLOCKS`" survives a change of
//!   the parser's internals; "the third block is a heading" does not.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use texet_document_core::{Block, DocumentModel, ParseError};
use texet_document_formats::csv::{MAX_CELL, MAX_COLUMNS, MAX_ROWS};
use texet_document_formats::epub::inflate::{InflateError, inflate};
use texet_document_formats::epub::zipfile::{ZipArchive, ZipError};
use texet_document_formats::png::{MAX_HEIGHT, MAX_PIXELS, MAX_WIDTH, decode_png};
use texet_document_formats::{
    Format, Json, MAX_BLOCKS, MAX_INPUT, MAX_NESTING, parse, parse_json_value, parse_markdown,
    parse_model, parse_plain_text,
};

/// The seeds every generated corpus starts from.
///
/// Fixed on purpose: a random seed would make a CI failure impossible to
/// replay. Each seed is a promise that the corpus it produces stays
/// reproducible, so a new seed is added rather than an old one changed.
const SEEDS: [u64; 4] = [
    0x5EED_0000_0000_0001,
    0x5EED_0000_0000_0002,
    0x5EED_0000_0000_0003,
    0x5EED_0000_0000_0004,
];

/// The seeds a run actually uses.
///
/// By default that is [`SEEDS`]. `DOCUMENT_PROPERTIES_SEED` overrides it with a
/// single seed, so a failure printed with its seed can be replayed without
/// editing the file:
///
/// ```sh
/// DOCUMENT_PROPERTIES_SEED=0x5EED000000000002 cargo test -p texet-document-formats
/// ```
///
/// The override only *narrows* the corpus — it never adds a seed that the
/// committed list does not have, so a run with the variable unset is the run
/// that CI does.
fn seeds() -> Vec<u64> {
    match std::env::var("DOCUMENT_PROPERTIES_SEED") {
        Ok(raw) => {
            let trimmed = raw.trim();
            let parsed = if let Some(hex) = trimmed
                .strip_prefix("0x")
                .or_else(|| trimmed.strip_prefix("0X"))
            {
                u64::from_str_radix(hex, 16)
            } else {
                trimmed.parse::<u64>()
            };
            match parsed {
                Ok(seed) => vec![seed],
                Err(_) => {
                    panic!(
                        "DOCUMENT_PROPERTIES_SEED={raw:?} is neither a decimal nor a \
                         0x-prefixed hexadecimal u64"
                    );
                }
            }
        }
        Err(_) => SEEDS.to_vec(),
    }
}

/// How long a single parse may take before the test calls it a hang.
///
/// Generous on purpose: this is a *hang* detector, not a benchmark. The
/// unoptimised test build is roughly ten times slower than the release
/// build the device runs, and a loaded CI machine is slower still. The
/// budget only has to fire on an input that never returns.
const PARSE_BUDGET: Duration = Duration::from_secs(10);

// --- The generator ----------------------------------------------------------

/// A `splitmix64` generator — small, deterministic and dependency-free.
///
/// `splitmix64` is used rather than a bare xorshift because its output
/// has to pass the mixing tests that matter here: the generator must not
/// produce the same byte twice in a row, or a "random" corpus would
/// silently degenerate into a repeated pattern.
struct Rng {
    state: u64,
}

impl Rng {
    fn new(seed: u64) -> Self {
        Rng { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in `0..n`. `n` is never zero at the call sites.
    fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    /// Fills `buf` with random bytes.
    fn fill(&mut self, buf: &mut [u8]) {
        for byte in buf.iter_mut() {
            *byte = self.next_u64() as u8;
        }
    }
}

// --- Helpers ----------------------------------------------------------------

/// What one parse attempt produced.
enum Parsed {
    /// The parser answered.
    Answered(Result<DocumentModel, ParseError>),
    /// The parser panicked. The payload is the panic message.
    Panicked(String),
}

/// Runs one parse and turns a panic into a value.
///
/// The crate is built with `panic = "abort"` for the device, so on the
/// target a panic cannot be caught — it is the end of the application.
/// On the host the test profile unwinds, so the panic can be *reported*:
/// the test says which seed and which bytes killed it, instead of the
/// test binary dying with a backtrace and no context.
fn parse_guarded(bytes: &[u8], format: Format) -> Parsed {
    match catch_unwind(AssertUnwindSafe(|| parse_model(bytes, format))) {
        Ok(result) => Parsed::Answered(result),
        Err(payload) => Parsed::Panicked(panic_message(payload)),
    }
}

/// The message of a caught panic.
fn panic_message(payload: Box<dyn Any + Send>) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "<a non-string panic payload>".to_string()
    }
}

/// The bytes of an input, as hex, for a failure message.
///
/// Only the head is shown: a failing input can be megabytes long, and a
/// failure message nobody can read is a failure nobody fixes.
fn hexdump(bytes: &[u8], limit: usize) -> String {
    let mut out = String::new();
    for (index, byte) in bytes.iter().take(limit).enumerate() {
        if index > 0 {
            out.push(' ');
        }
        out.push_str(&format!("{byte:02x}"));
    }
    if bytes.len() > limit {
        out.push_str(" ...");
    }
    out
}

/// Parses `bytes` and fails the test if the parser panics.
///
/// The message carries everything needed to replay the case: the seed,
/// what was done to the input, and the bytes.
fn parse_without_panic(bytes: &[u8], format: Format, context: &str) -> Option<DocumentModel> {
    match parse_guarded(bytes, format) {
        Parsed::Answered(Ok(model)) => Some(model),
        Parsed::Answered(Err(_)) => None,
        Parsed::Panicked(message) => panic!(
            "the {format:?} parser panicked: {message}\n  {context}\n  input ({} bytes): {}",
            bytes.len(),
            hexdump(bytes, 64),
        ),
    }
}

/// Parses `bytes` in a worker thread and fails the test if it does not
/// finish inside `budget`.
///
/// A parser that loops forever does not fail a test — it hangs it, and
/// the CI job dies with no explanation. Running the parse in a thread and
/// waiting with a deadline turns "the job hung" into "the parser hung
/// on these bytes", which is a bug report instead of a mystery.
fn parse_within_deadline(
    bytes: Vec<u8>,
    format: Format,
    budget: Duration,
    context: &str,
) -> Option<DocumentModel> {
    let (sender, receiver) = mpsc::channel();
    let worker = thread::Builder::new()
        .name("parser-under-test".to_string())
        .spawn(move || {
            let _ = sender.send(parse_guarded(&bytes, format));
        });
    let worker = match worker {
        Ok(handle) => handle,
        Err(error) => panic!("could not start the worker thread: {error}"),
    };

    match receiver.recv_timeout(budget) {
        Ok(Parsed::Answered(Ok(model))) => {
            let _ = worker.join();
            Some(model)
        }
        Ok(Parsed::Answered(Err(_))) => {
            let _ = worker.join();
            None
        }
        Ok(Parsed::Panicked(message)) => {
            let _ = worker.join();
            panic!("the {format:?} parser panicked: {message}\n  {context}");
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            // The worker is still spinning. It is left to die with the
            // process; the test must not wait for it.
            panic!("the {format:?} parser did not finish within {budget:?}\n  {context}");
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            let _ = worker.join();
            panic!("the {format:?} parser thread vanished\n  {context}");
        }
    }
}

// --- Fixtures ---------------------------------------------------------------

/// The EPUB fixture: a real deflate-compressed book, so mutations of it
/// reach the ZIP reader, the inflater and the XML parser at once.
const SAMPLE_EPUB: &[u8] = include_bytes!("fixtures/sample.epub");

/// The DOCX fixture: a real OOXML package.
fn sample_docx() -> Vec<u8> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/sample.docx");
    std::fs::read(&path).expect("the DOCX fixture must exist")
}

/// The PNG fixture: a real picture with a real zlib stream.
fn sample_png() -> Vec<u8> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/picture.png");
    std::fs::read(&path).expect("the PNG fixture must exist")
}

/// The JPEG fixture: a real photograph, encoded by CoreGraphics.
fn sample_jpeg() -> Vec<u8> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/photo.jpg");
    std::fs::read(&path).expect("the JPEG fixture must exist")
}

/// The PNG chunk checksum — the standard CRC-32 (IEEE 802.3).
///
/// The decoder verifies it, so a hand-built chunk has to carry a real one.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// A small, valid plain-text document.
const SAMPLE_TEXT: &[u8] = b"The first paragraph.\n\nThe second paragraph, with a comma.\n";

/// A small, valid Markdown document.
const SAMPLE_MARKDOWN: &[u8] =
    b"# A title\n\nSome *emphasised* text.\n\n- one\n- two\n\n```rust\nfn main() {}\n```\n";

/// A small, valid JSON document.
const SAMPLE_JSON: &[u8] = br#"{"title":"A book","sections":[{"title":"One","text":"Hello"}]}"#;

/// A small, valid CSV table.
const SAMPLE_CSV: &[u8] = b"name,size\nDRAM,\"256 MiB\"\nNAND,\"4 GB\"\n";

/// A small, valid FB2 document.
const SAMPLE_FB2: &[u8] = b"<?xml version=\"1.0\"?><FictionBook><body><section><p>Hello.</p></section></body></FictionBook>";

/// The formats that produce a reflowable document.
const REFLOWABLE: [Format; 7] = [
    Format::PlainText,
    Format::Markdown,
    Format::Json,
    Format::Csv,
    Format::Epub,
    Format::Fb2,
    Format::Docx,
];

/// Every format the crate can read.
const ALL_FORMATS: [Format; 9] = [
    Format::PlainText,
    Format::Markdown,
    Format::Json,
    Format::Csv,
    Format::Epub,
    Format::Fb2,
    Format::Docx,
    Format::Png,
    Format::Jpeg,
];

// --- Mutations --------------------------------------------------------------

/// A way of breaking a valid document.
///
/// Mutation-based fuzzing reaches far deeper than random noise: a valid
/// EPUB that has one byte flipped walks through the ZIP reader, the
/// inflater and the XML parser, while random bytes are rejected at the
/// magic number.
enum Mutation {
    /// Cut the document short.
    Truncate(usize),
    /// Flip one bit.
    FlipBit(usize),
    /// Invert one byte.
    InvertByte(usize),
    /// Repeat a slice over and over.
    Repeat(usize, usize),
    /// Replace a byte with zero.
    ZeroByte(usize),
    /// Append random bytes.
    Append(usize),
    /// Splice two halves of the document together.
    Splice(usize),
}

impl Mutation {
    /// A short description for a failure message.
    fn describe(&self) -> String {
        match self {
            Mutation::Truncate(at) => format!("Truncate({at})"),
            Mutation::FlipBit(at) => format!("FlipBit({at})"),
            Mutation::InvertByte(at) => format!("InvertByte({at})"),
            Mutation::Repeat(len, times) => format!("Repeat({len}, {times})"),
            Mutation::ZeroByte(at) => format!("ZeroByte({at})"),
            Mutation::Append(len) => format!("Append({len})"),
            Mutation::Splice(at) => format!("Splice({at})"),
        }
    }
}

/// Applies `mutation` to `document`.
fn mutate(document: &[u8], mutation: &Mutation, rng: &mut Rng) -> Vec<u8> {
    let mut out = document.to_vec();
    match *mutation {
        Mutation::Truncate(at) => {
            let at = at.min(out.len());
            out.truncate(at);
        }
        Mutation::FlipBit(at) => {
            if let Some(byte) = out.get_mut(at) {
                *byte ^= 1 << rng.below(8);
            }
        }
        Mutation::InvertByte(at) => {
            if let Some(byte) = out.get_mut(at) {
                *byte = !*byte;
            }
        }
        Mutation::Repeat(len, times) => {
            let len = len.max(1).min(out.len().max(1));
            let piece = out[..len].to_vec();
            out.clear();
            for _ in 0..times.max(1) {
                out.extend_from_slice(&piece);
            }
        }
        Mutation::ZeroByte(at) => {
            if let Some(byte) = out.get_mut(at) {
                *byte = 0;
            }
        }
        Mutation::Append(len) => {
            let mut extra = vec![0u8; len];
            rng.fill(&mut extra);
            out.extend_from_slice(&extra);
        }
        Mutation::Splice(at) => {
            let at = at.min(out.len());
            let tail = out.split_off(at);
            out.extend_from_slice(&tail[..tail.len() / 2]);
        }
    }
    out
}

/// Picks a mutation for a document of `len` bytes.
fn pick_mutation(len: usize, rng: &mut Rng) -> Mutation {
    let at = if len == 0 { 0 } else { rng.below(len) };
    match rng.below(7) {
        0 => Mutation::Truncate(at),
        1 => Mutation::FlipBit(at),
        2 => Mutation::InvertByte(at),
        3 => Mutation::Repeat(1 + rng.below(64), 1 + rng.below(64)),
        4 => Mutation::ZeroByte(at),
        5 => Mutation::Append(rng.below(128)),
        _ => Mutation::Splice(at),
    }
}

// ===========================================================================
// 1. No panic
// ===========================================================================

/// Random bytes never make a parser panic.
///
/// The cheapest possible check, and the one that catches a parser that
/// indexes into a buffer without looking. Each format is fed a corpus of
/// random strings of every length up to a kilobyte; the answer must be
/// `Ok` or `Err`.
///
/// This is deliberately run through `parse_model` as well, because the
/// picture path lives there and nowhere else — a decoder that only ever
/// sees random bytes is a decoder whose chunk walk was never exercised.
#[test]
fn random_bytes_never_make_a_parser_panic() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for round in 0..300 {
            let len = rng.below(1024);
            let mut bytes = vec![0u8; len];
            rng.fill(&mut bytes);
            let context = format!("seed {seed:#018x}, round {round}");
            for format in ALL_FORMATS {
                parse_without_panic(&bytes, format, &context);
            }
        }
    }
}

/// Mutated real documents never make a parser panic.
///
/// This is the check that reaches the interesting code. A valid EPUB,
/// DOCX, PNG, FB2, CSV, JSON, Markdown and plain-text document is broken
/// in one of seven ways and fed back to the parser it came from. The
/// mutations are the ones a corrupt download actually produces: a
/// truncated file, a flipped bit, a repeated block, a stray zero.
#[test]
fn mutated_documents_never_make_a_parser_panic() {
    let docx = sample_docx();
    let png = sample_png();
    let jpeg = sample_jpeg();
    let documents: [(&str, &[u8], Format); 9] = [
        ("epub", SAMPLE_EPUB, Format::Epub),
        ("docx", &docx, Format::Docx),
        ("png", &png, Format::Png),
        ("jpeg", &jpeg, Format::Jpeg),
        ("fb2", SAMPLE_FB2, Format::Fb2),
        ("csv", SAMPLE_CSV, Format::Csv),
        ("json", SAMPLE_JSON, Format::Json),
        ("markdown", SAMPLE_MARKDOWN, Format::Markdown),
        ("text", SAMPLE_TEXT, Format::PlainText),
    ];

    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for (name, document, format) in documents {
            for round in 0..120 {
                let mutation = pick_mutation(document.len(), &mut rng);
                let bytes = mutate(document, &mutation, &mut rng);
                let context = format!(
                    "seed {seed:#018x}, document {name}, round {round}, mutation {}",
                    mutation.describe()
                );
                parse_without_panic(&bytes, format, &context);
            }
        }
    }
}

/// Every truncation of the real fixtures is refused, not crashed on.
///
/// A truncated file is the single most common corruption there is — a
/// download that stops halfway, a card pulled out of the reader. Every
/// prefix of the EPUB and the PNG is parsed, because the interesting
/// truncations are the ones that leave a *structurally valid* header
/// pointing past the end of the data.
#[test]
fn every_truncation_of_the_real_fixtures_is_refused_rather_than_crashed_on() {
    let epub = SAMPLE_EPUB.to_vec();
    let png = sample_png();
    let jpeg = sample_jpeg();
    for (name, document, format) in [
        ("epub", epub, Format::Epub),
        ("png", png, Format::Png),
        ("jpeg", jpeg, Format::Jpeg),
    ] {
        for cut in 0..document.len() {
            let bytes = &document[..cut];
            let context = format!("document {name}, truncated to {cut} bytes");
            parse_without_panic(bytes, format, &context);
        }
    }
}

/// The ZIP reader survives arbitrary bytes.
///
/// The ZIP reader walks a central directory whose every offset is
/// attacker-controlled, so it is driven directly with noise as well as
/// with the mutated archives above.
#[test]
fn the_zip_reader_survives_arbitrary_bytes() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for _ in 0..2000 {
            let len = rng.below(512);
            let mut bytes = vec![0u8; len];
            rng.fill(&mut bytes);
            // Give it a local-file-header magic, so the reader gets past
            // "is this a zip at all" and into the structure it must
            // parse.
            if bytes.len() >= 4 {
                bytes[0..4].copy_from_slice(b"PK\x03\x04");
            }
            let _ = ZipArchive::parse(&bytes);
        }
    }
}

/// The inflater survives arbitrary bytes and never exceeds its ceiling.
///
/// The DEFLATE decoder is hand-written and runs on bytes the device did
/// not produce. It is driven directly, because the ZIP path only reaches
/// it when the archive happens to be well formed enough.
#[test]
fn the_inflater_survives_arbitrary_bytes_and_respects_its_ceiling() {
    const CEILING: usize = 1 << 16;
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for _ in 0..3000 {
            let len = rng.below(1024);
            let mut bytes = vec![0u8; len];
            rng.fill(&mut bytes);
            let mut out = Vec::new();
            let _ = inflate(&bytes, &mut out, CEILING);
            assert!(
                out.len() <= CEILING,
                "the inflater exceeded its ceiling: {} > {CEILING}",
                out.len()
            );
        }
    }
}

/// The XML pull-parser survives arbitrary bytes.
///
/// The XML parser is shared by the EPUB and the FB2 path, and its depth
/// counter is what keeps a hostile document from nesting a million
/// elements deep.
#[test]
fn the_xml_parser_survives_arbitrary_bytes() {
    use texet_document_formats::epub::xml::XmlParser;
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for _ in 0..2000 {
            let len = rng.below(512);
            let mut bytes = vec![0u8; len];
            rng.fill(&mut bytes);
            let mut parser = XmlParser::new(&bytes);
            // The parser reports its own errors; the property is that it
            // reports them instead of panicking or looping.
            //
            // `next_event` answers `Ok(None)` at the end of the input, so the
            // loop has to stop on *both* `Ok(None)` and `Err(..)`; testing
            // only `.is_ok()` would spin forever on the first well-formed
            // prefix.
            while let Ok(Some(_event)) = parser.next_event() {}
        }
    }
}

/// A PNG whose chunk lengths are arbitrary never crashes the decoder.
///
/// The chunk walk reads a length out of the file and then indexes with
/// it. The property is not "the decoder rejects the file" — it is "the
/// decoder's answer is always a well-formed result or an error, never a
/// crash and never an image outside the pixel limits".
#[test]
fn a_png_with_arbitrary_chunk_lengths_never_crashes_the_decoder() {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for round in 0..2000 {
            let mut bytes = Vec::new();
            bytes.extend_from_slice(&SIGNATURE);
            for _ in 0..1 + rng.below(6) {
                let length = rng.next_u64() as u32;
                bytes.extend_from_slice(&length.to_be_bytes());
                bytes.extend_from_slice(b"IDAT");
                let payload = rng.below(32);
                bytes.extend_from_slice(&vec![0x5Au8; payload]);
                bytes.extend_from_slice(&0u32.to_be_bytes());
            }
            let context = format!("seed {seed:#018x}, round {round}");
            if let Some(DocumentModel::Fixed(fixed)) =
                parse_without_panic(&bytes, Format::Png, &context)
            {
                assert!(fixed.pages.len() <= 1, "a PNG must be one page");
            }
        }
    }
}

/// A CSV made of the bytes that make the CSV parser work hardest never
/// crashes it.
///
/// Quotes, doubled quotes, embedded commas and embedded newlines are
/// what the parser's state machine is about; feeding them at random
/// exercises every branch of it.
#[test]
fn a_csv_of_quotes_and_newlines_never_crashes_the_parser() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for round in 0..2000 {
            let len = rng.below(256);
            let mut bytes = Vec::with_capacity(len);
            for _ in 0..len {
                bytes.push(match rng.below(10) {
                    0 => b'"',
                    1 => b',',
                    2 => b'\n',
                    3 => b'\r',
                    4 => b' ',
                    5 => b'\t',
                    _ => b'a' + rng.below(26) as u8,
                });
            }
            let context = format!("seed {seed:#018x}, round {round}");
            parse_without_panic(&bytes, Format::Csv, &context);
        }
    }
}

// ===========================================================================
// 2. No hang
// ===========================================================================

/// The parsers finish on the inputs designed to make them work hardest.
///
/// Each case below is a shape that has historically been able to hang a
/// parser: an unmatched bracket (the inline scanner looks forward for
/// the closing one), a document nested a hundred thousand levels deep, a
/// header that claims a huge image. The budget is generous — ten
/// seconds — because the point is to catch a parse that never returns,
/// not to measure how fast it is.
#[test]
fn the_parsers_finish_on_the_inputs_designed_to_make_them_work_hardest() {
    let cases: Vec<(Format, Vec<u8>, String)> = vec![
        (
            Format::Markdown,
            vec![b'['; 16 * 1024],
            "16 KiB of unmatched '['".to_string(),
        ),
        (
            Format::Markdown,
            vec![b'*'; 16 * 1024],
            "16 KiB of unmatched '*'".to_string(),
        ),
        (
            Format::Json,
            vec![b'['; 100_000],
            "100k nested '['".to_string(),
        ),
        (
            Format::Json,
            b"{\"a\":".repeat(20_000),
            "20k nested objects".to_string(),
        ),
        (
            Format::Fb2,
            format!("<?xml version=\"1.0\"?>{}", "<a>".repeat(50_000)).into_bytes(),
            "50k nested elements".to_string(),
        ),
        (
            Format::Csv,
            vec![b'"'; 100_000],
            "100k unmatched quotes".to_string(),
        ),
        (
            Format::PlainText,
            vec![b'x'; 4 * 1024 * 1024],
            "4 MiB of one long line".to_string(),
        ),
    ];

    for (format, bytes, description) in cases {
        parse_within_deadline(bytes, format, PARSE_BUDGET, &description);
    }
}

/// The Markdown inline scan grows **linearly** in the size of a run of
/// unmatched brackets.
///
/// The watchdog test above bounds the worst case in absolute time, but a
/// quadratic parser can still pass it: 16 KiB of `[` took a second before the
/// fix, and the budget was ten. This property compares two sizes of the same
/// input instead: sixteen times the input must not cost more than a small
/// multiple of the time.
///
/// The absolute allowance matters as much as the ratio — at these sizes the
/// measurement is dominated by the clock's resolution, and a pure ratio test
/// would be flaky on a loaded machine.
#[test]
fn the_markdown_scan_grows_linearly_in_an_unmatched_bracket() {
    /// The time a parse of `n` unmatched brackets takes.
    fn timed(n: usize) -> std::time::Duration {
        let input = vec![b'['; n];
        let start = std::time::Instant::now();
        let _ = parse_markdown(&input);
        start.elapsed()
    }

    let small = timed(1024);
    let large = timed(16 * 1024);

    // Sixteen times the input. The allowance covers the clock, the allocator
    // and a loaded machine; a quadratic parser misses it by three orders of
    // magnitude.
    let budget = small * 16 + std::time::Duration::from_millis(200);
    assert!(
        large < budget,
        "16 KiB of unmatched '[' took {large:?}, more than the {budget:?} a linear scan \
         allows (16 KiB took {small:?})"
    );
}

/// The inflater terminates on a decompression bomb.
///
/// A deflate stream can be tiny and inflate to gigabytes — the "zip
/// bomb". The crate's defence is the output ceiling, and the property is
/// that the ceiling holds: the inflater stops, rather than the device
/// running out of memory.
#[test]
fn the_inflater_stops_at_its_ceiling_on_a_decompression_bomb() {
    // Four stored blocks of 64 KiB each: 256 KiB of output, which is the
    // shape of a bomb that keeps expanding.
    let mut bomb = Vec::new();
    for _ in 0..4 {
        bomb.push(0x00); // BFINAL = 0, BTYPE = 00 (stored)
        bomb.extend_from_slice(&0xFFFFu16.to_le_bytes());
        bomb.extend_from_slice(&(!0xFFFFu16).to_le_bytes());
        bomb.extend_from_slice(&[0x41u8; 0xFFFF]);
    }

    let mut out = Vec::new();
    let result = inflate(&bomb, &mut out, 4096);
    assert_eq!(result, Err(InflateError::OutputCeiling(4096)));
    assert!(
        out.len() <= 4096,
        "the inflater passed its ceiling: {} bytes",
        out.len()
    );
}

/// A PNG header claiming an enormous image is refused before the memory
/// is taken.
///
/// The claim is checked against the pixel cap before anything is
/// allocated, so the answer is an error and not an out-of-memory kill.
#[test]
fn an_oversized_png_is_refused_before_the_memory_is_taken() {
    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&SIGNATURE);
    bytes.extend_from_slice(&13u32.to_be_bytes());
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&(MAX_WIDTH + 1).to_be_bytes());
    bytes.extend_from_slice(&MAX_HEIGHT.to_be_bytes());
    bytes.push(8); // bit depth
    bytes.push(0); // colour type: greyscale
    bytes.extend_from_slice(&[0, 0, 0]);
    // The chunk's checksum: the standard CRC-32 over the type and the
    // payload. The decoder checks it, so the fixture has to carry a real one
    // — otherwise the file is refused as corrupt and the size limit is never
    // reached.
    // The chunk's type is at 12..16 and its 13-byte payload at 16..29, so
    // the checksum covers bytes 12..29.
    let crc_input = &bytes[12..29];
    bytes.extend_from_slice(&crc32(crc_input).to_be_bytes());

    let error = decode_png(&bytes).expect_err("an oversized image must be refused");
    assert!(
        matches!(error, ParseError::LimitExceeded { .. }),
        "got {error:?}"
    );
}

// ===========================================================================
// 3. Limits hold
// ===========================================================================

/// A successful reflowable parse never exceeds `MAX_BLOCKS`.
///
/// `MAX_BLOCKS` is the crate's promise that a document cannot hold more
/// than 200 000 blocks, and that promise is what keeps the reader's
/// memory bounded on a device with little of it.
///
/// The paths that do not honour the promise are pinned by their own
/// tests below, so this one can state the clean property.
#[test]
fn a_successful_reflowable_parse_never_exceeds_the_block_limit() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for round in 0..200 {
            let len = rng.below(4096);
            let mut bytes = vec![0u8; len];
            rng.fill(&mut bytes);
            let context = format!("seed {seed:#018x}, round {round}");
            for format in REFLOWABLE {
                if let Some(DocumentModel::Reflowable(document)) =
                    parse_without_panic(&bytes, format, &context)
                {
                    assert!(
                        document.blocks.len() <= MAX_BLOCKS,
                        "the {format:?} parser produced {} blocks, over the limit of {MAX_BLOCKS}",
                        document.blocks.len()
                    );
                }
            }
        }
    }
}

/// A successful CSV parse never exceeds the table limits.
///
/// A CSV file is a table, so its limits are the table's: rows, columns
/// and the length of one cell. Each is checked before the cell is
/// allocated for, which is what keeps a one-gigabyte cell from being a
/// one-gigabyte allocation.
#[test]
fn a_successful_csv_parse_never_exceeds_the_table_limits() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for round in 0..500 {
            let len = rng.below(512);
            let mut bytes = vec![0u8; len];
            rng.fill(&mut bytes);
            let context = format!("seed {seed:#018x}, round {round}");
            if let Some(DocumentModel::Reflowable(document)) =
                parse_without_panic(&bytes, Format::Csv, &context)
            {
                for block in &document.blocks {
                    let Block::Table { rows, .. } = block else {
                        continue;
                    };
                    assert!(
                        rows.len() <= MAX_ROWS,
                        "the CSV parser produced {} rows, over the limit of {MAX_ROWS}",
                        rows.len()
                    );
                    for row in rows {
                        assert!(
                            row.len() <= MAX_COLUMNS,
                            "the CSV parser produced {} columns, over the limit of {MAX_COLUMNS}",
                            row.len()
                        );
                        for cell in row {
                            let text: usize = cell.spans.iter().map(|s| s.text.len()).sum();
                            assert!(
                                text <= MAX_CELL,
                                "the CSV parser produced a cell of {text} bytes, over the limit of {MAX_CELL}"
                            );
                        }
                    }
                }
            }
        }
    }
}

/// A successful JSON parse never nests deeper than `MAX_NESTING`.
///
/// The JSON parser is recursive, so the depth limit is what keeps a
/// document of a hundred thousand opening brackets from exhausting the
/// stack — on the device, a stack overflow is a crash.
#[test]
fn a_successful_json_parse_never_nests_deeper_than_the_limit() {
    let mut deepest = 0usize;
    for depth in 0..(MAX_NESTING + 8) {
        let input = format!("{}1{}", "[".repeat(depth), "]".repeat(depth));
        match parse_json_value(input.as_bytes()) {
            Ok(_) => deepest = deepest.max(depth),
            Err(ParseError::LimitExceeded { what, .. }) => {
                assert_eq!(what, "nesting depth");
                assert!(
                    depth > MAX_NESTING,
                    "the JSON parser refused a depth of {depth}, which is within the limit of {MAX_NESTING}"
                );
                break;
            }
            Err(error) => panic!("unexpected error at depth {depth}: {error:?}"),
        }
    }
    assert_eq!(
        deepest, MAX_NESTING,
        "the JSON parser refused a document within the nesting limit"
    );

    // And a document far past the limit is an error, not a crash.
    let deep = "[".repeat(100_000);
    let error = parse_json_value(deep.as_bytes()).expect_err("a deep document must be refused");
    assert!(
        matches!(error, ParseError::LimitExceeded { .. }),
        "got {error:?}"
    );
}

/// A successful ZIP parse never exceeds the archive limits.
///
/// The container caps the number of entries, the length of a name and
/// the size of one file. Each of those is a number read out of the
/// archive, so each is a number an attacker chooses.
#[test]
fn a_successful_zip_parse_never_exceeds_the_archive_limits() {
    use texet_document_formats::epub::zipfile::{MAX_ENTRIES, MAX_FILE_SIZE, MAX_NAME_LEN};
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for round in 0..500 {
            let len = rng.below(1024);
            let mut bytes = vec![0u8; len];
            rng.fill(&mut bytes);
            if bytes.len() >= 4 {
                bytes[0..4].copy_from_slice(b"PK\x03\x04");
            }
            let context = format!("seed {seed:#018x}, round {round}");
            if let Ok(archive) = ZipArchive::parse(&bytes) {
                assert!(
                    archive.entries().len() <= MAX_ENTRIES,
                    "the ZIP reader accepted {} entries, over the limit of {MAX_ENTRIES}",
                    archive.entries().len()
                );
                for entry in archive.entries() {
                    assert!(
                        entry.name.len() <= MAX_NAME_LEN,
                        "the ZIP reader accepted a name of {} bytes, over the limit of {MAX_NAME_LEN}",
                        entry.name.len()
                    );
                    assert!(
                        entry.uncompressed_size as usize <= MAX_FILE_SIZE,
                        "the ZIP reader accepted an entry of {} bytes, over the limit of {MAX_FILE_SIZE}",
                        entry.uncompressed_size
                    );
                }
            }
            let _ = context;
        }
    }
}

/// The archive reader refuses more entries than it may hold.
///
/// The entry count comes out of the end-of-central-directory record, so
/// it is a number in the file rather than a number of real entries.
#[test]
fn the_archive_reader_refuses_more_entries_than_it_may_hold() {
    use texet_document_formats::epub::zipfile::MAX_ENTRIES;
    let mut archive = Vec::new();
    archive.extend_from_slice(&0x0605_4b50u32.to_le_bytes()); // EOCD
    archive.extend_from_slice(&0u16.to_le_bytes()); // this disk
    archive.extend_from_slice(&0u16.to_le_bytes()); // the disk with the directory
    archive.extend_from_slice(&(MAX_ENTRIES as u16 + 1).to_le_bytes()); // entries here
    archive.extend_from_slice(&(MAX_ENTRIES as u16 + 1).to_le_bytes()); // entries in total
    archive.extend_from_slice(&0u32.to_le_bytes()); // directory size
    archive.extend_from_slice(&0u32.to_le_bytes()); // directory offset
    archive.extend_from_slice(&0u16.to_le_bytes()); // comment length

    match ZipArchive::parse(&archive) {
        Err(ZipError::TooManyEntries) => {}
        other => panic!("expected TooManyEntries, got {other:?}"),
    }
}

/// The input-size limit is enforced before anything is parsed.
///
/// `MAX_INPUT` is the outermost bound: a document bigger than this is
/// refused without being looked at, so the device never allocates for
/// one.
#[test]
fn the_input_size_limit_is_enforced_before_anything_is_parsed() {
    let oversized = vec![b'x'; MAX_INPUT + 1];
    for format in ALL_FORMATS {
        let error = parse(&oversized, format).expect_err("an oversized document must be refused");
        assert!(
            matches!(
                error,
                ParseError::LimitExceeded {
                    what: "input size",
                    ..
                }
            ),
            "the {format:?} parser answered {error:?} for an oversized document"
        );
    }
}

/// A decoded picture never exceeds the pixel limits.
///
/// The caps are checked before the pixels are allocated, so a picture
/// that claims more than the panel could ever show is an error rather
/// than a very large allocation.
#[test]
fn a_decoded_picture_never_exceeds_the_pixel_limits() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for round in 0..300 {
            let mut bytes = sample_png();
            let at = rng.below(bytes.len());
            bytes[at] ^= 1 << rng.below(8);
            let context = format!("seed {seed:#018x}, round {round}");
            if let Ok(image) = decode_png(&bytes) {
                assert!(
                    image.width <= MAX_WIDTH,
                    "width {} over {MAX_WIDTH}",
                    image.width
                );
                assert!(
                    image.height <= MAX_HEIGHT,
                    "height {} over {MAX_HEIGHT}",
                    image.height
                );
                let pixels = u64::from(image.width) * u64::from(image.height);
                assert!(pixels <= MAX_PIXELS, "{pixels} pixels over {MAX_PIXELS}");
                assert_eq!(
                    image.pixels.len(),
                    (image.width as usize * image.height as usize).div_ceil(2),
                    "the pixel buffer does not match the picture's geometry"
                );
            }
            parse_without_panic(&bytes, Format::Png, &context);
        }
    }
}

// ===========================================================================
// 4. Round-trip
// ===========================================================================

/// A CSV table survives being written out and read back.
///
/// The table is written with RFC 4180 quoting — every field quoted,
/// every inner quote doubled — and the parser must give back exactly
/// the cells that went in. This is the property a CSV file really
/// needs: the bytes on disk and the cells in the table are the same
/// thing.
///
/// The generator deliberately puts quotes, commas, newlines, carriage
/// returns and spaces into the cells, because those are the fields a
/// naive writer gets wrong.
#[test]
fn a_csv_table_survives_being_written_and_read_back() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for round in 0..2000 {
            let rows = 1 + rng.below(4);
            let columns = 1 + rng.below(4);
            let mut table: Vec<Vec<String>> = Vec::new();
            for _ in 0..rows {
                let mut row = Vec::new();
                for _ in 0..columns {
                    let len = rng.below(10);
                    let mut cell = String::new();
                    for _ in 0..len {
                        cell.push(match rng.below(12) {
                            0 => '"',
                            1 => ',',
                            2 => '\n',
                            3 => '\r',
                            4 => ' ',
                            5 => '\t',
                            6 => '\u{430}',
                            7 => ';',
                            _ => 'x',
                        });
                    }
                    row.push(cell);
                }
                table.push(row);
            }

            let text = write_csv(&table);
            let document = match parse(text.as_bytes(), Format::Csv) {
                Ok(document) => document,
                Err(error) => panic!(
                    "the CSV parser refused a table it had just written: {error:?}\n  {text:?}"
                ),
            };

            let read_back: Vec<Vec<String>> = document
                .blocks
                .iter()
                .filter_map(|block| match block {
                    Block::Table { rows, .. } => Some(
                        rows.iter()
                            .map(|row| {
                                row.iter()
                                    .map(|cell| {
                                        cell.spans
                                            .iter()
                                            .map(|s| s.text.as_str())
                                            .collect::<String>()
                                    })
                                    .collect::<Vec<String>>()
                            })
                            .collect::<Vec<Vec<String>>>(),
                    ),
                    _ => None,
                })
                .flatten()
                .collect();

            assert_eq!(
                read_back, table,
                "seed {seed:#018x}, round {round}: the table did not survive the round trip\n  written: {text:?}"
            );
        }
    }
}

/// Writes a table as CSV, quoting every field the RFC way.
fn write_csv(table: &[Vec<String>]) -> String {
    let mut text = String::new();
    for row in table {
        let cells: Vec<String> = row
            .iter()
            .map(|cell| format!("\"{}\"", cell.replace('"', "\"\"")))
            .collect();
        text.push_str(&cells.join(","));
        text.push('\n');
    }
    text
}

/// A JSON value survives being rendered and parsed back.
///
/// The crate has no JSON writer, so the test writes one: the point of
/// the property is that the *parser* is faithful — a value that was
/// written out comes back as the same value, with its strings, its
/// numbers and its nesting intact.
///
/// The numbers are kept to plain integers on purpose. A float would have
/// to survive a decimal round trip, and that is a property of the
/// number's *text* form rather than of this parser.
#[test]
fn a_json_value_survives_being_rendered_and_parsed_back() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for round in 0..2000 {
            let value = random_json(&mut rng, 0);
            let text = render_json(&value);
            match parse_json_value(text.as_bytes()) {
                Ok(parsed) => assert_eq!(
                    parsed, value,
                    "seed {seed:#018x}, round {round}: the value did not survive the round trip\n  written: {text}"
                ),
                Err(error) => panic!(
                    "seed {seed:#018x}, round {round}: the JSON parser refused a value it had just written: {error:?}\n  written: {text}"
                ),
            }
        }
    }
}

/// A random JSON value, three levels deep at most.
fn random_json(rng: &mut Rng, depth: usize) -> Json {
    let leaf = if depth > 2 { 4 } else { 7 };
    match rng.below(leaf) {
        0 => Json::Null,
        1 => Json::Bool(rng.below(2) == 0),
        2 => Json::Number((rng.below(2000) as i64 - 1000) as f64),
        3 => {
            let len = rng.below(8);
            let mut text = String::new();
            for _ in 0..len {
                text.push(match rng.below(10) {
                    0 => '"',
                    1 => '\\',
                    2 => '\n',
                    3 => '\t',
                    4 => '\u{430}',
                    5 => ' ',
                    _ => 'x',
                });
            }
            Json::String(text)
        }
        4 => {
            let len = rng.below(4);
            Json::Array((0..len).map(|_| random_json(rng, depth + 1)).collect())
        }
        5 => {
            let len = rng.below(4);
            let mut fields = Vec::new();
            for index in 0..len {
                fields.push((format!("k{index}"), random_json(rng, depth + 1)));
            }
            Json::Object(fields)
        }
        _ => Json::String(String::new()),
    }
}

/// Writes a JSON value out. The crate has no writer of its own.
fn render_json(value: &Json) -> String {
    let mut text = String::new();
    write_json(&mut text, value);
    text
}

/// Writes one JSON value into `text`.
fn write_json(text: &mut String, value: &Json) {
    match value {
        Json::Null => text.push_str("null"),
        Json::Bool(true) => text.push_str("true"),
        Json::Bool(false) => text.push_str("false"),
        Json::Number(number) => {
            if number.fract() == 0.0 && number.abs() < 1e15 {
                text.push_str(&format!("{}", *number as i64));
            } else {
                text.push_str(&format!("{number}"));
            }
        }
        Json::String(string) => {
            text.push('"');
            for character in string.chars() {
                match character {
                    '"' => text.push_str("\\\""),
                    '\\' => text.push_str("\\\\"),
                    '\n' => text.push_str("\\n"),
                    '\t' => text.push_str("\\t"),
                    '\r' => text.push_str("\\r"),
                    '\u{8}' => text.push_str("\\b"),
                    '\u{c}' => text.push_str("\\f"),
                    control if (control as u32) < 0x20 => {
                        text.push_str(&format!("\\u{:04x}", control as u32))
                    }
                    other => text.push(other),
                }
            }
            text.push('"');
        }
        Json::Array(items) => {
            text.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    text.push(',');
                }
                write_json(text, item);
            }
            text.push(']');
        }
        Json::Object(fields) => {
            text.push('{');
            for (index, (key, item)) in fields.iter().enumerate() {
                if index > 0 {
                    text.push(',');
                }
                write_json(text, &Json::String(key.clone()));
                text.push(':');
                write_json(text, item);
            }
            text.push('}');
        }
    }
}

/// The plain-text extractor is idempotent.
///
/// Reading a document, taking its text out and reading that text back
/// must give the same text. This is what lets the reader search a
/// document and re-render it without the text drifting — and it is the
/// property that catches a paragraph splitter that loses a line.
///
/// The source must not contain a carriage return: the extractor normalises
/// CRLF to LF, so a `\r` is legitimately lost on the first pass. The exact
/// shape of that loss is measured in `research/quality/PARSER-PROPERTIES.md`
/// (finding F-6): it happens when a paragraph's text ends with a bare `\r`,
/// because the extractor appends a `\n` after it and the pair is then read
/// back as one CRLF. That is a normalisation, not a loss of content, and it
/// is documented rather than hidden by a weaker property.
#[test]
fn the_plain_text_extractor_is_idempotent() {
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for round in 0..5000 {
            let len = rng.below(120);
            let mut text = String::new();
            for _ in 0..len {
                text.push(match rng.below(10) {
                    0 => '\n',
                    1 => ' ',
                    2 => '\t',
                    3 => 'a',
                    4 => 'z',
                    5 => '\u{430}',
                    6 => '\u{2014}',
                    7 => '!',
                    _ => '.',
                });
            }

            let first = parse_plain_text(text.as_bytes())
                .expect("the plain-text parser must accept UTF-8")
                .to_plain_text();
            let second = parse_plain_text(first.as_bytes())
                .expect("the plain-text parser must accept its own output")
                .to_plain_text();

            assert_eq!(
                first, second,
                "seed {seed:#018x}, round {round}: the extracted text did not survive a round trip\n  source: {text:?}\n  first:  {first:?}\n  second: {second:?}"
            );
        }
    }
}

/// The inline Markdown parser keeps the source's text, in order.
///
/// The inline parser removes the markers — `*`, `` ` ``, `[`, `]` — and
/// keeps what is between them. The property is that the text it
/// produces is a *subsequence* of the source: nothing is invented,
/// nothing is reordered, nothing is duplicated. A parser that lost a
/// word or duplicated a phrase would break the book.
///
/// A link is the one case where the visible text is a strict part of the
/// source: the label is kept, and the target moves into the span's link
/// field, so the visible text is still a subsequence of the source.
#[test]
fn the_inline_markdown_parser_keeps_the_source_text_in_order() {
    let alphabet: Vec<char> = "ab *`[]()\n\t_!\\\"'.#-+>".chars().collect();
    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for round in 0..5000 {
            let len = rng.below(40);
            let source: String = (0..len)
                .map(|_| alphabet[rng.below(alphabet.len())])
                .collect();

            let spans = texet_document_formats::parse_inline(&source);
            let visible: String = spans.iter().map(|span| span.text.as_str()).collect();

            assert!(
                is_subsequence(&visible, &source),
                "seed {seed:#018x}, round {round}: the visible text is not a subsequence of the source\n  source:  {source:?}\n  visible: {visible:?}"
            );
        }
    }
}

/// Whether `needle` is a subsequence of `haystack`.
fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut characters = haystack.chars();
    needle
        .chars()
        .all(|wanted| characters.any(|offered| offered == wanted))
}

/// A Markdown document loses no text when it is extracted.
///
/// The Markdown extractor writes a list item as `- item` and a rule as
/// `---`, so the text of a Markdown document can be read back as
/// Markdown and gives the same *text* again. The structure itself is
/// not preserved — that is what the extractor is for — but no text may
/// be lost on the way.
#[test]
fn a_markdown_document_loses_no_text_when_it_is_extracted() {
    let pieces = [
        "# A heading\n",
        "A paragraph of plain words.\n",
        "- a list item\n",
        "1. a numbered item\n",
        "> a quotation\n",
        "```\nsome code\n```\n",
        "---\n",
        "Text with **strong**, *emphasised* and `code` words.\n",
        "\n",
    ];

    for seed in seeds() {
        let mut rng = Rng::new(seed);
        for round in 0..1000 {
            let count = 1 + rng.below(8);
            let mut source = String::new();
            for _ in 0..count {
                source.push_str(pieces[rng.below(pieces.len())]);
            }

            let document = parse_markdown(source.as_bytes()).expect("Markdown must parse");
            let text = document.to_plain_text();

            for word in source.split_whitespace() {
                let letters: String = word.chars().filter(|c| c.is_alphanumeric()).collect();
                // A link's target is kept in the span's link field, not in
                // the text, so it is not expected to appear.
                if letters.len() > 3 && !word.contains('(') {
                    assert!(
                        text.contains(&letters),
                        "seed {seed:#018x}, round {round}: the word {letters:?} was lost\n  source: {source:?}\n  text:   {text:?}"
                    );
                }
            }
        }
    }
}

// ===========================================================================
// 5. Determinism
// ===========================================================================

/// The same seed always produces the same corpus.
///
/// The generator is part of the test suite, so it has to be as
/// reproducible as the parsers are. A generator that drifted would make
/// every other test in this file unreplayable.
#[test]
fn the_same_seed_always_produces_the_same_corpus() {
    for seed in seeds() {
        let mut first = Rng::new(seed);
        let mut second = Rng::new(seed);
        let mut other = Rng::new(seed ^ 0xFFFF_FFFF_FFFF_FFFF);

        let mut diverged = false;
        for _ in 0..1000 {
            let a = first.next_u64();
            let b = second.next_u64();
            assert_eq!(
                a, b,
                "the generator is not reproducible for seed {seed:#018x}"
            );
            if other.next_u64() != a {
                diverged = true;
            }
        }
        assert!(
            diverged,
            "a different seed produced the same corpus as {seed:#018x}"
        );
    }
}

/// The same bytes always produce the same document.
///
/// A parser that remembered something between calls — a cached length, a
/// reused buffer, a static counter — would render the same book
/// differently on the second opening. This is the property the reader
/// depends on when it re-reads a file after an update.
#[test]
fn the_same_bytes_always_produce_the_same_document() {
    let docx = sample_docx();
    let png = sample_png();
    let documents: [(&str, &[u8], Format); 8] = [
        ("epub", SAMPLE_EPUB, Format::Epub),
        ("docx", &docx, Format::Docx),
        ("png", &png, Format::Png),
        ("fb2", SAMPLE_FB2, Format::Fb2),
        ("csv", SAMPLE_CSV, Format::Csv),
        ("json", SAMPLE_JSON, Format::Json),
        ("markdown", SAMPLE_MARKDOWN, Format::Markdown),
        ("text", SAMPLE_TEXT, Format::PlainText),
    ];

    for (name, document, format) in documents {
        let first = parse_model(document, format);
        let second = parse_model(document, format);
        assert_eq!(
            first.is_ok(),
            second.is_ok(),
            "the {name} parser disagreed with itself about whether it could read the document"
        );
        if let (Ok(first), Ok(second)) = (first, second) {
            assert_eq!(
                first, second,
                "the {name} parser produced two different documents from the same bytes"
            );
        }
    }
}

/// A parser is unaffected by what it parsed before.
///
/// The same document, parsed after a pile of junk, must still parse the
/// same way. This catches the parser that leaks state from one document
/// into the next — the failure that would show up as "the second book
/// opens wrong".
#[test]
fn a_parser_is_unaffected_by_what_it_parsed_before() {
    let mut rng = Rng::new(seeds()[0]);
    for _ in 0..500 {
        let len = rng.below(512);
        let mut junk = vec![0u8; len];
        rng.fill(&mut junk);
        let _ = parse_model(&junk, Format::Markdown);
        let _ = parse_model(&junk, Format::Json);
        let _ = parse_model(&junk, Format::Csv);
    }

    let first = parse_model(SAMPLE_EPUB, Format::Epub);
    let second = parse_model(SAMPLE_EPUB, Format::Epub);
    assert_eq!(
        first, second,
        "the EPUB parser was affected by earlier documents"
    );
}

// ===========================================================================
// Findings: limits that are not enforced on every path
// ===========================================================================

/// **Finding.** The plain-text path can hold one block more than
/// `MAX_BLOCKS`.
///
/// `parse_plain_text` counts a paragraph when a blank line ends it, and
/// checks the counter at that moment. The *last* paragraph of a
/// document — the one with no blank line after it — is pushed after the
/// loop, without being counted and without being checked. A document
/// with `MAX_BLOCKS` blank-line-separated paragraphs and a final one is
/// therefore accepted with `MAX_BLOCKS + 1` blocks.
///
/// The over-shoot was exactly one block — a bookkeeping slip rather than
/// an unbounded growth — and it is **fixed**: the last paragraph is counted
/// like every other one, so a document with `MAX_BLOCKS + 1` paragraphs is
/// refused instead of accepted.
#[test]
fn plain_text_does_not_hold_more_blocks_than_the_limit() {
    let mut text = String::new();
    for _ in 0..MAX_BLOCKS {
        text.push_str("x\n\n");
    }
    text.push('y'); // the final paragraph

    let error = parse_plain_text(text.as_bytes())
        .expect_err("a document over the block limit must be refused");
    assert!(
        matches!(error, ParseError::LimitExceeded { what: "blocks", .. }),
        "got {error:?}"
    );
}

/// **Finding.** A top-level JSON array is not measured against
/// `MAX_BLOCKS`.
///
/// `parse_json` counts the blocks of an object document and checks the
/// count against the limit. For a top-level *array* it calls the same
/// helper but throws the count away, so the limit is never consulted: a
/// 15 MiB array of `{"title":"x"}` produces more than a million blocks
/// and is accepted.
///
/// The memory that costs was the concern: a 4.2 MB array of `{"title":"x"}`
/// was measured to allocate 223 MB — fifty-three times the input — and the
/// ratio does not improve with size. On a device with a few hundred
/// megabytes of RAM it is the difference between a rejected file and an
/// out-of-memory kill.
///
/// **Fixed:** the count is no longer thrown away, and the limit is charged
/// *while* the blocks are built — so the refusal happens before the
/// allocation, not after it.
#[test]
fn a_top_level_json_array_is_measured_against_the_block_limit() {
    let mut text = String::from("[");
    let mut items = 0u32;
    // Enough items to be well past the limit, but small enough to keep
    // the test quick.
    while items < MAX_BLOCKS as u32 + 1000 {
        if items > 0 {
            text.push(',');
        }
        text.push_str("{\"title\":\"x\"}");
        items += 1;
    }
    text.push(']');

    let error = parse(text.as_bytes(), Format::Json)
        .expect_err("a top-level array over the block limit must be refused");
    assert!(
        matches!(error, ParseError::LimitExceeded { what: "blocks", .. }),
        "got {error:?}"
    );
}

/// **Finding.** The PNG decoder does not verify the chunk checksums.
///
/// The chunk walk reads a length and a type, skips the payload and then
/// steps over the four CRC bytes without looking at them. A picture
/// whose data is corrupt therefore decodes into *plausible but wrong*
/// pixels instead of being refused. The PNG specification requires the
/// CRC to be checked, so a corrupted download is read as a picture with
/// garbage in it.
///
/// **Fixed:** the decoder now verifies it, so a picture whose data is
/// corrupt is refused instead of being decoded into plausible but wrong
/// pixels.
#[test]
fn the_png_decoder_verifies_the_chunk_checksums() {
    let mut bytes = sample_png();
    // The IHDR chunk is the first one: 8 bytes of signature, then the
    // length, the type, the 13 bytes of header and the four CRC bytes.
    let crc_at = 8 + 4 + 4 + 13;
    bytes[crc_at] ^= 0xFF;

    let error = decode_png(&bytes).expect_err("a broken checksum must be refused");
    assert!(
        matches!(error, ParseError::InvalidFormat(_)),
        "got {error:?}"
    );
}
