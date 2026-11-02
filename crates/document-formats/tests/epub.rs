//! End-to-end EPUB integration: a real deflate-compressed EPUB fixture
//! (generated once with Python's zipfile, stored under `tests/fixtures/`)
//! through the full pipeline: ZIP → inflate → container.xml → OPF →
//! spine XHTML → DocumentIR.

use texet_document_core::{Block, ParseError};
use texet_document_formats::{Format, parse};

const SAMPLE: &[u8] = include_bytes!("fixtures/sample.epub");

#[test]
fn parses_the_real_deflate_epub() {
    let doc = parse(SAMPLE, Format::Epub).expect("sample.epub must parse");
    assert_eq!(doc.title, "The Deflate Sample");
    assert_eq!(doc.author.as_deref(), Some("M. Fixture"));
    assert_eq!(doc.language.as_deref(), Some("en"));
    // c1: h1, p, blockquote; c2: h2, ol, hr, p
    assert_eq!(doc.blocks.len(), 7);
    assert!(matches!(&doc.blocks[0], Block::Heading { level: 1, .. }));
    assert!(matches!(&doc.blocks[2], Block::Quote { .. }));
    assert!(matches!(
        &doc.blocks[4],
        Block::List {
            ordered: true,
            items
        } if items.len() == 2
    ));
    assert!(matches!(&doc.blocks[5], Block::HorizontalRule));
}

#[test]
fn em_styling_survives_deflate() {
    let doc = parse(SAMPLE, Format::Epub).unwrap();
    match &doc.blocks[1] {
        Block::Paragraph { spans } => {
            let styled: Vec<_> = spans.iter().filter(|s| s.style.italic).collect();
            assert_eq!(styled.len(), 1);
            assert_eq!(styled[0].text, "work");
        }
        other => panic!("expected paragraph, got {other:?}"),
    }
}

#[test]
fn truncated_epub_fails_loudly() {
    let cut = &SAMPLE[..SAMPLE.len() / 2];
    let err = parse(cut, Format::Epub).unwrap_err();
    assert!(matches!(
        err,
        ParseError::InvalidFormat(_) | ParseError::UnexpectedEof
    ));
}

#[test]
fn corrupted_eocd_fails_loudly() {
    // Flip a byte inside the end-of-central-directory signature: the
    // archive must be rejected, never half-parsed.
    let mut corrupt = SAMPLE.to_vec();
    let last = corrupt.len() - 1;
    corrupt[last - 3] ^= 0xFF;
    assert!(parse(&corrupt, Format::Epub).is_err());
}
