//! A horizontal rule is a **line**, not a row of characters.
//!
//! It used to be drawn with the box-drawing character `─` (U+2500), which
//! the face does **not** cover — so every rule on the glass was a row of
//! fallback boxes — and the number of them was computed for a scale-1 face
//! (`column.width / 8`), so at the device's scale the row ran past the
//! column's edge and was clipped by the frame.
//!
//! The rule is now a filled rectangle: the column's width wide at every
//! text size, and independent of the face's coverage.

use texet_common::Dimensions;
use texet_document_core::{Block, Document};
use texet_text_layout::settings::{ReaderSettings, TextSize};
use texet_text_layout::{Paginator, TextMeasurer};

/// The page the tests lay out on.
const PAGE: Dimensions = Dimensions::new(600, 800);

/// A measurer with a fixed advance, so every number is exact.
struct Fixed;

impl TextMeasurer for Fixed {
    fn measure(&self, text: &str, size_pt: u16) -> u32 {
        text.chars().count() as u32 * 6 * u32::from(size_pt.max(1))
    }
}

fn document_with_a_rule() -> Document {
    let mut doc = Document::new();
    doc.blocks.push(Block::Paragraph {
        spans: vec![texet_document_core::Span::plain("before")],
    });
    doc.blocks.push(Block::HorizontalRule);
    doc.blocks.push(Block::Paragraph {
        spans: vec![texet_document_core::Span::plain("after")],
    });
    doc
}

#[test]
fn a_rule_is_a_rectangle_the_column_is_wide() {
    for size in [TextSize::Small, TextSize::Normal] {
        let config = ReaderSettings::with_size(size).to_layout_config(15);
        let column = config.column(PAGE);
        let pages = Paginator::new(config).paginate_document(&document_with_a_rule(), PAGE, &Fixed);

        let rules: Vec<_> = pages.iter().flat_map(|page| page.rules.iter()).collect();
        assert_eq!(rules.len(), 1, "{size:?}: the document has one rule");
        let rule = rules[0];
        assert_eq!(
            rule.width, column.width,
            "{size:?}: the rule is the column's width"
        );
        assert_eq!(rule.x, column.x, "{size:?}: the rule starts at the column");
        assert_eq!(
            rule.height,
            u32::from(size.body_scale()),
            "{size:?}: the rule is as thick as the text's own scale"
        );
        assert!(
            rule.y + rule.height <= column.bottom(),
            "{size:?}: the rule ends at {} and the column ends at {}",
            rule.y + rule.height,
            column.bottom()
        );
    }
}

#[test]
fn a_rule_is_not_text() {
    // The rule must not be a line of the document: it has no glyph, no
    // width to measure and no text to search for.
    let config = ReaderSettings::with_size(TextSize::Normal).to_layout_config(15);
    let pages = Paginator::new(config).paginate_document(&document_with_a_rule(), PAGE, &Fixed);
    for page in &pages {
        for line in &page.lines {
            let text: String = line.spans.iter().map(|s| s.text.as_str()).collect();
            assert!(
                !text.contains('\u{2500}'),
                "the rule is still drawn as the character U+2500: {text:?}"
            );
        }
    }
}

#[test]
fn the_rule_does_not_run_past_the_column_at_the_device_scale() {
    // The defect in numbers: the old row was `column.width / 8` characters
    // wide at every scale, and the character's advance is not 8 px — so at
    // the device's scale the row reached past the column's edge.
    let config = ReaderSettings::with_size(TextSize::Normal).to_layout_config(15);
    let column = config.column(PAGE);
    let pages = Paginator::new(config).paginate_document(&document_with_a_rule(), PAGE, &Fixed);
    for page in &pages {
        for rule in &page.rules {
            assert!(
                rule.x + rule.width <= column.right(),
                "the rule ends at {} and the column ends at {}",
                rule.x + rule.width,
                column.right()
            );
        }
    }
}
