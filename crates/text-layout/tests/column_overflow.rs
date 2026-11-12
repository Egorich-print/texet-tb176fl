//! The laid-out text must stay inside the column.
//!
//! Two things used to let it out. The marker of a list item was drawn
//! in front of the text without being subtracted from the line's budget,
//! and the gaps between table columns were drawn between the columns
//! without being subtracted from the row's. On the device that is text
//! over the bezel, so the tests below ask where the ink and the cells
//! end and compare that with the column's own edge.
//!
//! The face is a fixed one here, so every number is exact and can be
//! worked out by hand.

use texet_common::Dimensions;
use texet_document_core::{Block, Cell, Document, Span};
use texet_text_layout::{LayoutConfig, Line, Paginator, TextMeasurer};

/// The page the tests lay out on.
const PAGE: Dimensions = Dimensions::new(600, 800);

/// The advances of the face the tests pretend to have.
///
/// The bullet is **wider** than two spaces, as it is in a proportional
/// face: a layout that assumes a fixed indent for the marker is caught
/// here, and a layout that measures it is not.
const BULLET: u32 = 14;
const SPACE: u32 = 9;
const LETTER: u32 = 10;

/// "• " — the marker in front of a list item's first line.
const MARKER: u32 = BULLET + SPACE;
/// "  " — the indent in front of a list item's continuation lines.
const INDENT: u32 = SPACE + SPACE;
/// "  " — the gap between two table columns.
const GAP: u32 = SPACE + SPACE;

/// A measurer with hand-checkable advances.
struct Proportional;

impl TextMeasurer for Proportional {
    fn measure(&self, text: &str, size_pt: u16) -> u32 {
        let scale = size_pt.max(1) as u32;
        text.chars()
            .map(|c| match c {
                '\u{2022}' => BULLET,
                ' ' => SPACE,
                _ => LETTER,
            })
            .sum::<u32>()
            * scale
    }
}

/// A word of exactly `n` letters.
fn word(n: usize) -> String {
    "abcdefghijklmnopqrstuvwxyz"
        .chars()
        .cycle()
        .take(n)
        .collect()
}

/// A text of `count` words of `n` letters each.
fn text(n: usize, count: usize) -> String {
    (0..count).map(|_| word(n)).collect::<Vec<_>>().join(" ")
}

/// The width of a laid-out line.
///
/// The space that ends a line is not counted: the line breaker does not
/// charge it against the budget either, because it may end the line.
/// The crate's own tests measure the width the same way.
fn line_width(line: &Line) -> u32 {
    let joined: String = line.spans.iter().map(|s| s.text.as_str()).collect();
    Proportional.measure(joined.trim_end(), line.size_pt)
}

/// The width of a line's text without the marker in front of it.
fn text_width(line: &Line) -> u32 {
    let joined: String = line.spans.iter().map(|s| s.text.as_str()).collect();
    let marker = marker_width(line);
    Proportional.measure(joined.trim_end(), line.size_pt) - marker
}

/// The width of the marker in front of a line.
fn marker_width(line: &Line) -> u32 {
    match line.spans.first().map(|s| s.text.as_str()) {
        Some("\u{2022} ") => MARKER,
        _ => INDENT,
    }
}

/// The x of every cell of the table, in order.
fn cell_origins(pages: &[texet_text_layout::Page]) -> Vec<u32> {
    let mut xs: Vec<u32> = Vec::new();
    for line in pages.iter().flat_map(|page| page.lines.iter()) {
        if !xs.contains(&line.x) {
            xs.push(line.x);
        }
    }
    xs.sort_unstable();
    xs
}

/// The list item's lines must all end inside the column.
///
/// The item is long enough to wrap, and the first line carries the
/// marker, which is what used to be drawn for free.
#[test]
fn a_list_item_never_crosses_the_column_edge() {
    let mut doc = Document::new();
    let items: Vec<Vec<Span>> = (4..=14)
        .map(|letters| vec![Span::plain(text(letters, 12))])
        .collect();
    doc.blocks.push(Block::List {
        ordered: false,
        items,
    });

    let config = LayoutConfig::default();
    let column = config.column(PAGE);
    let pages = Paginator::new(config).paginate_document(&doc, PAGE, &Proportional);

    let mut lines = 0usize;
    for page in &pages {
        for line in &page.lines {
            let right = line.x + line_width(line);
            assert!(
                right <= column.right(),
                "a list line ends at {right}, the column ends at {} — {} px over",
                column.right(),
                right.saturating_sub(column.right())
            );
            lines += 1;
        }
    }
    assert!(lines > 0, "the list produced no lines at all");
}

/// The marker is subtracted from the budget of the line that carries it.
///
/// The first line of an item is broken against the column minus the
/// marker, and the continuation lines against the column minus the
/// indent: the marker is **measured**, and the two are not the same
/// width.
#[test]
fn the_marker_is_paid_for_before_the_text_is_broken() {
    let mut doc = Document::new();
    let items: Vec<Vec<Span>> = (4..=14)
        .map(|letters| vec![Span::plain(text(letters, 12))])
        .collect();
    doc.blocks.push(Block::List {
        ordered: false,
        items,
    });

    let config = LayoutConfig::default();
    let column = config.column(PAGE);
    let pages = Paginator::new(config).paginate_document(&doc, PAGE, &Proportional);

    let mut lines = 0usize;
    for page in &pages {
        for line in &page.lines {
            let marker = marker_width(line);
            let budget = column.width - marker;
            let width = text_width(line);
            assert!(
                width <= budget,
                "a list line's text is {width} px, its budget is {budget} px \
                 (the column is {} px, the marker {marker} px)",
                column.width
            );
            lines += 1;
        }
    }
    assert!(lines > 0, "the list produced no lines at all");
}

/// A table cell must not cross the column's edge.
///
/// Three columns that do not fit side by side: the gaps between them
/// are drawn, so they come out of the column before the width is
/// shared among the columns.
#[test]
fn a_table_cell_never_crosses_the_column_edge() {
    let mut doc = Document::new();
    let rows: Vec<Vec<Cell>> = (0..3)
        .map(|_| {
            (0..3)
                .map(|_| Cell {
                    spans: vec![Span::plain(text(8, 3))],
                    colspan: 1,
                })
                .collect()
        })
        .collect();
    doc.blocks.push(Block::Table {
        header: false,
        rows,
    });

    let config = LayoutConfig::default();
    let column = config.column(PAGE);
    let pages = Paginator::new(config).paginate_document(&doc, PAGE, &Proportional);

    // The ink of every cell ends inside the column.
    let mut lines = 0usize;
    for page in &pages {
        for line in &page.lines {
            let right = line.x + line_width(line);
            assert!(
                right <= column.right(),
                "a table cell's text ends at {right}, the column ends at {} — {} px over",
                column.right(),
                right.saturating_sub(column.right())
            );
            lines += 1;
        }
    }
    assert!(lines > 0, "the table produced no lines at all");

    // And so does the row the cells sit in: the cells share what is
    // left of the column after the two gaps have been taken out of it.
    let xs = cell_origins(&pages);
    assert_eq!(xs.len(), 3, "the table has three columns");
    let share = xs[1] - xs[0] - GAP;
    assert_eq!(
        share,
        (column.width - 2 * GAP) / 3,
        "the columns share what is left of the column after the gaps"
    );
    assert_eq!(
        xs[2] + share,
        column.right(),
        "the row ends at the column's edge"
    );
}

/// A table with more columns than fit shares the width between them.
///
/// Six columns in a column that holds three: the gaps come out of the
/// width first, and the columns share what is left.
#[test]
fn a_table_with_more_columns_than_fit_does_not_overflow() {
    let mut doc = Document::new();
    let rows: Vec<Vec<Cell>> = (0..2)
        .map(|_| {
            (0..6)
                .map(|_| Cell {
                    spans: vec![Span::plain(text(6, 3))],
                    colspan: 1,
                })
                .collect()
        })
        .collect();
    doc.blocks.push(Block::Table {
        header: false,
        rows,
    });

    let config = LayoutConfig::default();
    let column = config.column(PAGE);
    let pages = Paginator::new(config).paginate_document(&doc, PAGE, &Proportional);

    let mut lines = 0usize;
    for page in &pages {
        for line in &page.lines {
            let right = line.x + line_width(line);
            assert!(
                right <= column.right(),
                "a table cell's text ends at {right}, the column ends at {} — {} px over",
                column.right(),
                right.saturating_sub(column.right())
            );
            lines += 1;
        }
    }
    assert!(lines > 0, "the table produced no lines at all");

    let xs = cell_origins(&pages);
    assert_eq!(xs.len(), 6, "the table has six columns");
    let share = xs[1] - xs[0] - GAP;
    assert_eq!(
        share,
        (column.width - 5 * GAP) / 6,
        "the columns share what is left of the column after the gaps"
    );
    assert_eq!(
        xs[5] + share,
        column.right(),
        "the row ends at the column's edge"
    );
}

/// A table with more columns than the column has pixels draws nothing.
///
/// The columns cannot be given a pixel each, and a cell drawn outside
/// the column is text over the edge of the screen — so the row is left
/// empty rather than drawn over the edge.
#[test]
fn a_table_wider_than_the_column_draws_nothing_outside_it() {
    let mut doc = Document::new();
    let rows: Vec<Vec<Cell>> = vec![
        (0..20)
            .map(|_| Cell {
                spans: vec![Span::plain(text(6, 3))],
                colspan: 1,
            })
            .collect(),
    ];
    doc.blocks.push(Block::Table {
        header: false,
        rows,
    });

    // A page narrow enough that twenty columns cannot fit in it.
    let narrow = Dimensions::new(60, 200);
    let config = LayoutConfig::default();
    let column = config.column(narrow);
    let pages = Paginator::new(config).paginate_document(&doc, narrow, &Proportional);

    for page in &pages {
        for line in &page.lines {
            let right = line.x + line_width(line);
            assert!(
                right <= column.right(),
                "a table cell's text ends at {right}, the column ends at {} — {} px over",
                column.right(),
                right.saturating_sub(column.right())
            );
        }
    }
}
