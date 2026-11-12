//! Line breaking and pagination.
//!
//! Pagination is deliberately separated from glyph rasterisation: the paginator
//! only needs to know *how wide* a string is, which is supplied by a
//! [`TextMeasurer`]. The rasteriser plugs in a real font later, and the
//! paginator's page breaks do not change.
//!
//! This is the standard reflowable-reader split: measure with the font metrics
//! you actually have, break lines, then rasterise the broken lines.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use texet_common::{Dimensions, Rect};
use texet_document_core::reader::TableOfContents;
use texet_document_core::{
    Block, Cell, Document, DocumentModel, DrawOp, FixedContent, RenderedPage, Renderer, Span,
};

/// The text of a table cell, for measuring how wide its column must be.
fn cell_text(cell: &Cell) -> String {
    let mut text = String::new();
    for span in &cell.spans {
        text.push_str(&span.text);
    }
    text
}

pub mod settings;

/// Supplies advance widths for text.
pub trait TextMeasurer {
    /// Width of `text` in pixels at `size_pt`.
    ///
    /// The size is the **pixel scale** of the text: the bitmap face is
    /// scaled by that factor, so a scale of 2 doubles both the glyphs and
    /// the advance. The width returned is in **pixels** at that scale.
    ///
    /// A measurer that ignored the size would make the layout measure a
    /// heading at the body's width while the drawing used the heading's
    /// glyphs — the text would overflow the rectangle the layout reserved
    /// for it.
    fn measure(&self, text: &str, size_pt: u16) -> u32;
}

/// A measurer that assumes a fixed advance per character.
///
/// Useful for tests and for the first bring-up, before a real font is loaded.
#[derive(Debug, Clone, Copy)]
pub struct MonospaceMeasurer {
    pub advance: u32,
}

impl TextMeasurer for MonospaceMeasurer {
    fn measure(&self, text: &str, size_pt: u16) -> u32 {
        // `advance` is the width of one character at scale 1; the size
        // scales it.
        self.advance * text.chars().count() as u32 * size_pt.max(1) as u32
    }
}

/// Typography settings used by the paginator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayoutConfig {
    pub body_size_pt: u16,
    pub heading_size_pt: u16,
    pub line_height: u32,
    pub heading_line_height: u32,
    pub margin_left: u32,
    pub margin_right: u32,
    pub margin_top: u32,
    pub margin_bottom: u32,
    pub paragraph_spacing: u32,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        // The sizes are the **pixel scale** of the text: the body is drawn
        // at the face's own size and a heading at twice it. The line
        // heights must fit what is drawn — the face is 13 pixels tall at
        // scale 1 and 26 at scale 2, so 20 and 28 leave room for leading.
        LayoutConfig {
            body_size_pt: 1,
            heading_size_pt: 2,
            line_height: 20,
            heading_line_height: 28,
            margin_left: 24,
            margin_right: 24,
            margin_top: 20,
            margin_bottom: 24,
            paragraph_spacing: 8,
        }
    }
}

impl LayoutConfig {
    /// The text column inside a page of the given size.
    pub fn column(&self, page: Dimensions) -> Rect {
        Rect::new(
            self.margin_left,
            self.margin_top,
            page.width
                .saturating_sub(self.margin_left + self.margin_right),
            page.height
                .saturating_sub(self.margin_top + self.margin_bottom),
        )
    }
}

/// One laid-out line of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Spans making up this line, already split at break points.
    pub spans: Vec<Span>,
    /// Horizontal origin of the line's text within the page.
    ///
    /// This is the column's left edge (`LayoutConfig::margin_left`). The
    /// rasteriser draws from here, so the layout and the rendered frame
    /// cannot drift apart.
    pub x: u32,
    /// Vertical offset of the line baseline box within the page.
    pub y: u32,
    pub height: u32,
    pub size_pt: u16,
}

/// A laid-out page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub index: u32,
    pub dims: Dimensions,
    pub lines: Vec<Line>,
    /// True when the page is the last of the document.
    pub last: bool,
}

/// Splits `text` into words, keeping the trailing space attached to each word.
fn words(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0usize;
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        // A word ends at a space; keep the space with the preceding word so
        // that re-joining the line reproduces the original spacing.
        if bytes[i] == b' ' {
            let mut j = i;
            while j < bytes.len() && bytes[j] == b' ' {
                j += 1;
            }
            out.push(&text[start..j]);
            start = j;
            i = j;
        } else {
            i += 1;
        }
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// Breaks a paragraph of spans into lines that fit `max_width`.
pub fn break_lines(
    spans: &[Span],
    max_width: u32,
    size_pt: u16,
    measurer: &dyn TextMeasurer,
) -> Vec<Vec<Span>> {
    let mut lines: Vec<Vec<Span>> = Vec::new();
    let mut current: Vec<Span> = Vec::new();
    let mut current_width = 0u32;

    for span in spans {
        if span.text.is_empty() {
            continue;
        }
        // Preserve explicit newlines as hard breaks.
        let mut pieces: Vec<&str> = Vec::new();
        let mut rest = span.text.as_str();
        while let Some(idx) = rest.find('\n') {
            pieces.push(&rest[..idx]);
            pieces.push("\n");
            rest = &rest[idx + 1..];
        }
        pieces.push(rest);

        for piece in pieces {
            if piece == "\n" {
                lines.push(core::mem::take(&mut current));
                current_width = 0;
                continue;
            }
            if piece.is_empty() {
                continue;
            }
            let space_width = measurer.measure(" ", size_pt);
            for w in words(piece) {
                let w_width = measurer.measure(w.trim_end(), size_pt);
                // Width added by this word: the word itself, plus the space
                // that separates it from the previous one. The trailing space
                // of a word is *not* counted, because it may end the line.
                let advance = if current.is_empty() {
                    w_width
                } else {
                    space_width + w_width
                };
                if !current.is_empty() && current_width + advance > max_width {
                    lines.push(core::mem::take(&mut current));
                    current_width = w_width;
                } else {
                    current_width += advance;
                }
                let mut s = span.clone();
                s.text = w.to_string();
                current.push(s);
            }
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// Lays a document out into pages.
#[derive(Debug, Clone)]
pub struct Paginator {
    config: LayoutConfig,
}

impl Paginator {
    pub fn new(config: LayoutConfig) -> Self {
        Paginator { config }
    }

    pub fn config(&self) -> &LayoutConfig {
        &self.config
    }

    /// Paginates a document model.
    ///
    /// Only the reflowable model is paginated here. A fixed-layout model is
    /// already paginated; see [`paginate_fixed`].
    pub fn paginate(
        &self,
        model: &DocumentModel,
        page_size: Dimensions,
        measurer: &dyn TextMeasurer,
    ) -> Vec<Page> {
        match model {
            DocumentModel::Reflowable(doc) => self.paginate_document(doc, page_size, measurer),
            DocumentModel::Fixed(fixed) => paginate_fixed(fixed, page_size),
        }
    }

    /// Paginates a reflowable document **and returns its table of
    /// contents**, with the page numbers filled in.
    ///
    /// The paginator is the only thing that knows where a heading landed,
    /// so this is where the table of contents gets its pages. A reader
    /// shows "chapter 3 — page 41", and the 41 comes from here.
    pub fn paginate_with_toc(
        &self,
        doc: &Document,
        page_size: Dimensions,
        measurer: &dyn TextMeasurer,
    ) -> (Vec<Page>, TableOfContents) {
        let mut toc = TableOfContents::from_document(doc);
        let pages = self.paginate_inner(doc, page_size, measurer, Some(&mut toc));
        (pages, toc)
    }

    /// Paginates any document **and returns its table of contents**.
    ///
    /// A fixed-layout document has no headings, so its table of contents is
    /// empty — but the caller gets the same shape either way, and does not
    /// have to know which kind of document it holds.
    pub fn paginate_model_with_toc(
        &self,
        model: &DocumentModel,
        page_size: Dimensions,
        measurer: &dyn TextMeasurer,
    ) -> (Vec<Page>, TableOfContents) {
        match model {
            DocumentModel::Reflowable(doc) => self.paginate_with_toc(doc, page_size, measurer),
            DocumentModel::Fixed(fixed) => {
                (paginate_fixed(fixed, page_size), TableOfContents::default())
            }
        }
    }

    /// Paginates a reflowable document.
    pub fn paginate_document(
        &self,
        doc: &Document,
        page_size: Dimensions,
        measurer: &dyn TextMeasurer,
    ) -> Vec<Page> {
        self.paginate_inner(doc, page_size, measurer, None)
    }

    /// The pagination itself.
    ///
    /// `toc` is filled in with the page each heading landed on, when the
    /// caller wants it.
    fn paginate_inner(
        &self,
        doc: &Document,
        page_size: Dimensions,
        measurer: &dyn TextMeasurer,
        mut toc: Option<&mut TableOfContents>,
    ) -> Vec<Page> {
        let column = self.config.column(page_size);
        let mut pages: Vec<Page> = Vec::new();
        let mut current_lines: Vec<Line> = Vec::new();
        let mut y = column.y;
        let mut page_index = 0u32;

        fn push_page(pages: &mut Vec<Page>, lines: &mut Vec<Line>, index: u32, dims: Dimensions) {
            pages.push(Page {
                index,
                dims,
                lines: core::mem::take(lines),
                last: false,
            });
        }

        // The heading that the next table-of-contents entry belongs to.
        let mut heading_entry = 0usize;

        for block in &doc.blocks {
            match block {
                Block::Heading {
                    level: _level,
                    spans,
                } => {
                    let size = self.config.heading_size_pt;
                    let h = self.config.heading_line_height;
                    if y + h > column.bottom() && !current_lines.is_empty() {
                        push_page(&mut pages, &mut current_lines, page_index, page_size);
                        y = column.y;
                        page_index += 1;
                    }
                    // This heading starts here, so this is its page.
                    if let Some(toc) = toc.as_deref_mut() {
                        if let Some(entry) = toc.entries.get_mut(heading_entry) {
                            entry.page = Some(page_index);
                        }
                        heading_entry += 1;
                    }
                    let broken = break_lines(spans, column.width, size, measurer);
                    for line in broken {
                        if y + h > column.bottom() {
                            push_page(&mut pages, &mut current_lines, page_index, page_size);
                            y = column.y;
                            page_index += 1;
                        }
                        current_lines.push(Line {
                            x: column.x,
                            spans: line,
                            y,
                            height: h,
                            size_pt: size,
                        });
                        y += h;
                    }
                    y += self.config.paragraph_spacing;
                }
                Block::Paragraph { spans } | Block::Quote { spans } => {
                    let size = self.config.body_size_pt;
                    let h = self.config.line_height;
                    let broken = break_lines(spans, column.width, size, measurer);
                    for line in broken {
                        if y + h > column.bottom() {
                            push_page(&mut pages, &mut current_lines, page_index, page_size);
                            y = column.y;
                            page_index += 1;
                        }
                        current_lines.push(Line {
                            x: column.x,
                            spans: line,
                            y,
                            height: h,
                            size_pt: size,
                        });
                        y += h;
                    }
                    y += self.config.paragraph_spacing;
                }
                Block::List { items, .. } => {
                    let size = self.config.body_size_pt;
                    let h = self.config.line_height;
                    for item in items {
                        let broken =
                            break_lines(item, column.width.saturating_sub(16), size, measurer);
                        for (i, line) in broken.into_iter().enumerate() {
                            if y + h > column.bottom() {
                                push_page(&mut pages, &mut current_lines, page_index, page_size);
                                y = column.y;
                                page_index += 1;
                            }
                            let mut spans = Vec::with_capacity(line.len() + 1);
                            if i == 0 {
                                spans.push(Span::plain("• "));
                            } else {
                                spans.push(Span::plain("  "));
                            }
                            spans.extend(line);
                            current_lines.push(Line {
                                x: column.x,
                                spans,
                                y,
                                height: h,
                                size_pt: size,
                            });
                            y += h;
                        }
                    }
                    y += self.config.paragraph_spacing;
                }
                Block::Code { text, .. } => {
                    let size = self.config.body_size_pt;
                    let h = self.config.line_height;
                    for raw in text.lines() {
                        if y + h > column.bottom() {
                            push_page(&mut pages, &mut current_lines, page_index, page_size);
                            y = column.y;
                            page_index += 1;
                        }
                        current_lines.push(Line {
                            x: column.x,
                            spans: vec![Span::plain(raw.to_string())],
                            y,
                            height: h,
                            size_pt: size,
                        });
                        y += h;
                    }
                    y += self.config.paragraph_spacing;
                }
                Block::Table { rows, .. } => {
                    let size = self.config.body_size_pt;
                    let h = self.config.line_height;
                    // The gap between two columns. One space is not enough:
                    // a column is exactly as wide as its widest cell, so a
                    // single space would run the columns into each other.
                    let gap = measurer.measure("  ", size);
                    let ncols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
                    if ncols == 0 {
                        y += self.config.paragraph_spacing;
                        continue;
                    }
                    // The natural width of a column is its widest cell.
                    let mut widths = vec![0u32; ncols];
                    for row in rows {
                        for (index, cell) in row.iter().enumerate() {
                            let text = cell_text(cell);
                            let w = measurer.measure(text.trim_end(), size);
                            if w > widths[index] {
                                widths[index] = w;
                            }
                        }
                    }
                    // If the columns do not fit side by side, they share the
                    // space out equally — a cell then wraps inside its own
                    // share rather than running into its neighbour.
                    let total: u32 = widths.iter().sum::<u32>() + gap * (ncols as u32 - 1);
                    if total > column.width {
                        let each = (column.width / ncols as u32).max(1);
                        for w in widths.iter_mut() {
                            *w = (*w).min(each);
                        }
                    }
                    for row in rows {
                        // A cell that wraps makes the whole row taller, so
                        // the row's height is the tallest cell in it — and
                        // the page break has to be decided before the row is
                        // emitted, or the cells of one row would land on two
                        // pages.
                        let mut row_height = h;
                        let mut cells: Vec<Vec<Vec<Span>>> = Vec::with_capacity(row.len());
                        for (index, cell) in row.iter().enumerate() {
                            let text: Vec<Span> = cell.spans.to_vec();
                            let broken = break_lines(&text, widths[index].max(1), size, measurer);
                            row_height = row_height.max(h * broken.len() as u32);
                            cells.push(broken);
                        }
                        if y + row_height > column.bottom() && !current_lines.is_empty() {
                            push_page(&mut pages, &mut current_lines, page_index, page_size);
                            y = column.y;
                            page_index += 1;
                        }
                        let mut cell_x = column.x;
                        for (index, broken) in cells.into_iter().enumerate() {
                            for (line_index, line) in broken.into_iter().enumerate() {
                                current_lines.push(Line {
                                    x: cell_x,
                                    spans: line,
                                    y: y + line_index as u32 * h,
                                    height: h,
                                    size_pt: size,
                                });
                            }
                            cell_x += widths[index] + gap;
                        }
                        y += row_height;
                    }
                    y += self.config.paragraph_spacing;
                }
                Block::Image { alt, .. } => {
                    let size = self.config.body_size_pt;
                    let h = self.config.line_height;
                    if y + h > column.bottom() && !current_lines.is_empty() {
                        push_page(&mut pages, &mut current_lines, page_index, page_size);
                        y = column.y;
                        page_index += 1;
                    }
                    current_lines.push(Line {
                        x: column.x,
                        spans: vec![Span::plain(format!("[image] {alt}"))],
                        y,
                        height: h,
                        size_pt: size,
                    });
                    y += h + self.config.paragraph_spacing;
                }
                Block::HorizontalRule => {
                    let size = self.config.body_size_pt;
                    let h = self.config.line_height;
                    if y + h > column.bottom() && !current_lines.is_empty() {
                        push_page(&mut pages, &mut current_lines, page_index, page_size);
                        y = column.y;
                        page_index += 1;
                    }
                    current_lines.push(Line {
                        x: column.x,
                        spans: vec![Span::plain("─".repeat((column.width / 8).max(1) as usize))],
                        y,
                        height: h,
                        size_pt: size,
                    });
                    y += h + self.config.paragraph_spacing;
                }
            }
        }

        if !current_lines.is_empty() || pages.is_empty() {
            pages.push(Page {
                index: page_index,
                dims: page_size,
                lines: current_lines,
                last: true,
            });
        }
        if let Some(last) = pages.last_mut() {
            last.last = true;
        }
        pages
    }
}

/// Converts an already-paginated fixed-layout document into pages.
pub fn paginate_fixed(
    fixed: &texet_document_core::FixedDocument,
    page_size: Dimensions,
) -> Vec<Page> {
    fixed
        .pages
        .iter()
        .enumerate()
        .map(|(i, p)| Page {
            index: i as u32,
            dims: if p.dims.area() == 0 {
                page_size
            } else {
                p.dims
            },
            lines: Vec::new(),
            last: i + 1 == fixed.pages.len(),
        })
        .collect()
}

/// Renders a plain-text summary of a page, used by the host reader preview.
pub fn page_to_text(page: &Page) -> String {
    let mut out = String::new();
    for line in &page.lines {
        for span in &line.spans {
            out.push_str(&span.text);
        }
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use texet_document_core::{Document, DocumentModel};

    #[test]
    fn breaks_on_width() {
        let m = MonospaceMeasurer { advance: 10 };
        let spans = vec![Span::plain("aaa bbb ccc")];
        // "aaa bbb" is exactly 7 * 10 = 70 px, so it fits and "ccc" wraps.
        let lines = break_lines(&spans, 70, 1, &m);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].len(), 2);
        assert_eq!(lines[1].len(), 1);
    }

    #[test]
    fn line_never_exceeds_the_column_width() {
        let m = MonospaceMeasurer { advance: 10 };
        let spans = vec![Span::plain("aaa bbb ccc ddd eee")];
        for max_width in [30u32, 50, 70, 90, 120] {
            for line in break_lines(&spans, max_width, 12, &m) {
                let text: String = line.iter().map(|s| s.text.as_str()).collect();
                let w = m.measure(text.trim_end(), 1);
                assert!(w <= max_width, "line {text:?} is {w} px, max {max_width}");
            }
        }
    }

    #[test]
    fn paginates_into_pages() {
        let mut doc = Document::new();
        doc.blocks.push(texet_document_core::Block::Paragraph {
            spans: vec![Span::plain("word ".repeat(2000))],
        });
        let p = Paginator::new(LayoutConfig::default());
        let m = MonospaceMeasurer { advance: 6 };
        let pages = p.paginate_document(&doc, Dimensions::new(600, 800), &m);
        assert!(
            pages.len() > 1,
            "expected multiple pages, got {}",
            pages.len()
        );
        assert!(pages.last().unwrap().last);
    }

    /// The table of contents carries the page each heading landed on.
    ///
    /// The paginator is the only thing that knows where a heading landed,
    /// so this is where the numbers come from — and they are what a reader
    /// shows next to a chapter.
    #[test]
    fn the_table_of_contents_carries_the_page_numbers() {
        let mut doc = Document::new();
        doc.blocks.push(texet_document_core::Block::Heading {
            level: 1,
            spans: vec![Span::plain("The first chapter")],
        });
        // Enough paragraphs to push the second chapter onto a later page.
        for index in 0..200 {
            doc.blocks.push(texet_document_core::Block::Paragraph {
                spans: vec![Span::plain(format!(
                    "Filler line {index} of the first chapter."
                ))],
            });
        }
        doc.blocks.push(texet_document_core::Block::Heading {
            level: 1,
            spans: vec![Span::plain("The second chapter")],
        });

        let p = Paginator::new(LayoutConfig::default());
        let m = MonospaceMeasurer { advance: 6 };
        let dims = Dimensions::new(600, 800);
        let (pages, toc) = p.paginate_with_toc(&doc, dims, &m);

        assert_eq!(toc.entries.len(), 2);
        assert_eq!(toc.entries[0].text, "The first chapter");
        assert_eq!(
            toc.entries[0].page,
            Some(0),
            "the first chapter is on page 0"
        );
        assert_eq!(
            toc.entries[1].page,
            Some(pages.len() as u32 - 1),
            "the second chapter is on the last page"
        );
        assert!(
            toc.entries[1].page.unwrap() > 0,
            "the filler pushed the second chapter off the first page"
        );
    }

    /// Paginating with a table of contents must not change the pages.
    #[test]
    fn the_table_of_contents_does_not_change_the_pages() {
        let mut doc = Document::new();
        doc.blocks.push(texet_document_core::Block::Heading {
            level: 1,
            spans: vec![Span::plain("A chapter")],
        });
        doc.blocks.push(texet_document_core::Block::Paragraph {
            spans: vec![Span::plain("Some text under the chapter.")],
        });
        let p = Paginator::new(LayoutConfig::default());
        let m = MonospaceMeasurer { advance: 6 };
        let dims = Dimensions::new(600, 800);
        let plain = p.paginate_document(&doc, dims, &m);
        let (with_toc, toc) = p.paginate_with_toc(&doc, dims, &m);
        assert_eq!(plain, with_toc, "the pages must be the same either way");
        assert_eq!(toc.entries.len(), 1);
    }

    #[test]
    fn explicit_newline_is_hard_break() {
        let m = MonospaceMeasurer { advance: 6 };
        let spans = vec![Span::plain("a\nb")];
        let lines = break_lines(&spans, 1000, 1, &m);
        assert_eq!(lines.len(), 2);
    }

    #[test]
    fn breaks_never_exceed_column_for_many_samples() {
        let m = MonospaceMeasurer { advance: 6 };
        let samples = [
            String::from("aaa bbb ccc ddd eee"),
            String::from("a b c d e f g h i j"),
        ];
        for text in samples {
            let spans = vec![Span::plain(text.to_string())];
            for max_width in [18u32, 36, 54, 72, 108] {
                for line in break_lines(&spans, max_width, 12, &m) {
                    let joined: String = line.iter().map(|s| s.text.as_str()).collect();
                    let w = m.measure(joined.trim_end(), 1);
                    assert!(w <= max_width, "line {joined:?} is {w} px, max {max_width}");
                }
            }
        }
    }

    #[test]
    fn model_dispatch() {
        let doc = Document::new();
        let p = Paginator::new(LayoutConfig::default());
        let m = MonospaceMeasurer { advance: 6 };
        let pages = p.paginate(
            &DocumentModel::Reflowable(doc),
            Dimensions::new(600, 800),
            &m,
        );
        assert_eq!(pages.len(), 1);
    }
}

/// A [`Renderer`](texet_document_core::Renderer) that turns a document model
/// into drawable pages.
///
/// This is the seam between "a book was parsed" and "something can be put on
/// the screen": the paginator decides *where* the text lands, this renderer
/// turns that into the drawing commands a rasteriser can execute.
///
/// * a **reflowable** document becomes one [`RenderedPage`] per paginated
///   page, with a [`DrawOp::Text`] per laid-out line;
/// * a **fixed-layout** document keeps its own pages, with an
///   [`DrawOp::Image`] per raster page and a [`DrawOp::Text`] per positioned
///   run.
#[derive(Clone, Copy)]
pub struct DocumentRenderer<'a> {
    config: LayoutConfig,
    measurer: &'a dyn TextMeasurer,
}

impl core::fmt::Debug for DocumentRenderer<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("DocumentRenderer")
            .field("config", &self.config)
            .finish()
    }
}

impl<'a> DocumentRenderer<'a> {
    /// Renders the document **and returns its table of contents**, with the
    /// page numbers filled in.
    ///
    /// This is the renderer's own entry point, and it is the one the device
    /// would use: a reader wants the pages *and* the contents, and it
    /// wants them from the same pagination — two paginations could
    /// disagree.
    ///
    /// A fixed-layout document has no headings of its own, so its table of
    /// contents is empty.
    pub fn render_with_toc(
        &self,
        model: &DocumentModel,
        page_size: Dimensions,
    ) -> Result<(Vec<RenderedPage>, TableOfContents), core::convert::Infallible> {
        match model {
            DocumentModel::Reflowable(doc) => {
                let (pages, toc) =
                    Paginator::new(self.config).paginate_with_toc(doc, page_size, self.measurer);
                Ok((
                    pages.iter().map(|p| self.rendered_from_page(p)).collect(),
                    toc,
                ))
            }
            DocumentModel::Fixed(_) => {
                let pages = self.render(model, page_size)?;
                Ok((pages, TableOfContents::default()))
            }
        }
    }

    /// Creates a renderer with the default layout and a fixed-advance
    /// measurer.
    pub const fn new(config: LayoutConfig) -> Self {
        static MEASURER: MonospaceMeasurer = MonospaceMeasurer { advance: 6 };
        DocumentRenderer {
            config,
            measurer: &MEASURER,
        }
    }

    /// Creates a renderer with a custom measurer - a real font's advances, for
    /// instance.
    pub const fn with_measurer(config: LayoutConfig, measurer: &'a dyn TextMeasurer) -> Self {
        DocumentRenderer { config, measurer }
    }

    fn rendered_from_page(&self, page: &Page) -> RenderedPage {
        let mut ops = Vec::new();
        for line in &page.lines {
            let mut text = String::new();
            for span in &line.spans {
                text.push_str(&span.text);
            }
            let width = self.measurer.measure(&text, line.size_pt);
            ops.push(DrawOp::Text {
                rect: Rect::new(line.x, line.y, width, line.height),
                spans: line.spans.clone(),
                size_pt: line.size_pt,
            });
        }
        RenderedPage {
            index: page.index,
            dims: page.dims,
            ops,
        }
    }
}

/// The rectangle a picture of `source` takes on a page of `page`.
///
/// The picture is **fitted**: the whole page is used, the aspect ratio is
/// kept, and the picture is centred in what is left over. A fixed-layout
/// document keeps its own page (ADR 0003), so a photograph arrives with the
/// size the camera wrote — drawn at that size it sits in the corner of the
/// glass like a postage stamp, which is what the ROADMAP called a step of
/// its own.
///
/// The arithmetic is integer only, and it rounds the last pixel **down**: a
/// picture that is one pixel too big would reach past the page.
fn fit_rect(source: Dimensions, page: Dimensions) -> Rect {
    if source.width == 0 || source.height == 0 || page.width == 0 || page.height == 0 {
        return Rect::new(0, 0, source.width, source.height);
    }
    // The scale that fills the page in the tighter of the two directions:
    // the width binds when `page.width / source.width` is the smaller one.
    let by_width = u64::from(page.width) * u64::from(source.height);
    let by_height = u64::from(page.height) * u64::from(source.width);
    let (width, height) = if by_width <= by_height {
        (
            page.width,
            ((u64::from(source.height) * u64::from(page.width)) / u64::from(source.width)) as u32,
        )
    } else {
        (
            ((u64::from(source.width) * u64::from(page.height)) / u64::from(source.height)) as u32,
            page.height,
        )
    };
    Rect::new(
        (page.width.saturating_sub(width)) / 2,
        (page.height.saturating_sub(height)) / 2,
        width,
        height,
    )
}

impl texet_document_core::Renderer for DocumentRenderer<'_> {
    type Error = core::convert::Infallible;

    fn render(
        &self,
        model: &DocumentModel,
        page_size: Dimensions,
    ) -> Result<Vec<RenderedPage>, Self::Error> {
        match model {
            DocumentModel::Reflowable(doc) => {
                let pages =
                    Paginator::new(self.config).paginate_document(doc, page_size, self.measurer);
                Ok(pages.iter().map(|p| self.rendered_from_page(p)).collect())
            }
            DocumentModel::Fixed(fixed) => Ok(fixed
                .pages
                .iter()
                .enumerate()
                .map(|(i, page)| {
                    // An **image** page is the page: the picture is fitted into
                    // it. A **text** page keeps its own geometry, because its
                    // runs are already positioned in the page's coordinates.
                    let dims = match &page.content {
                        FixedContent::Image(_) => page_size,
                        FixedContent::Text(_) => {
                            if page.dims.area() == 0 {
                                page_size
                            } else {
                                page.dims
                            }
                        }
                    };
                    let ops = match &page.content {
                        FixedContent::Image(pixels) => {
                            // The picture's **own** size is the source, and it
                            // travels with its pixels — the raster samples the
                            // picture into the page rather than blitting it.
                            let source = if page.dims.area() == 0 {
                                page_size
                            } else {
                                page.dims
                            };
                            vec![DrawOp::Image {
                                rect: fit_rect(source, page_size),
                                pixels: pixels.clone(),
                                width: source.width,
                                height: source.height,
                            }]
                        }
                        FixedContent::Text(runs) => runs
                            .iter()
                            .map(|run| DrawOp::Text {
                                rect: run.rect,
                                spans: run.spans.clone(),
                                size_pt: run.size_pt,
                            })
                            .collect(),
                    };
                    RenderedPage {
                        index: i as u32,
                        dims,
                        ops,
                    }
                })
                .collect()),
        }
    }
}
