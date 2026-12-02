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
        // heights must fit what is drawn — and the rule is that **a line is
        // at least as tall as the glyphs it holds**, or the lines would run
        // into each other.
        //
        // The face this project draws with is **15 px** tall at scale 1
        // (`texet_eink_raster::font::GLYPH_HEIGHT`), so the body needs 15 px
        // and the heading, at twice the scale, needs 30. This crate cannot
        // import that number — the rasteriser depends on **this** crate — so
        // it is written down here, and the heights below follow it. (This
        // default used to say 13 px and gave the heading 28: two pixels
        // **less** than the heading's own glyphs, so a heading ran into the
        // line under it. The device never saw that — it asks
        // `ReaderSettings`, which computes the heights from the real face.)
        LayoutConfig {
            body_size_pt: 1,
            heading_size_pt: 2,
            line_height: 20,
            heading_line_height: 35,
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
    /// The **rules** on this page — the horizontal lines a document draws
    /// between its sections.
    ///
    /// A rule is a line, not a row of characters: it is drawn as a filled
    /// rectangle, so it is the column's width wide whatever the text size
    /// is, and it does not depend on the face having a glyph for it.
    pub rules: Vec<Rect>,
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

/// How many words a line holds.
fn word_count(line: &[Span]) -> usize {
    line.iter()
        .map(|span| span.text.split_whitespace().count())
        .sum()
}

/// The text a line holds, as one string.
fn line_text(line: &[Span]) -> String {
    line.iter().map(|span| span.text.as_str()).collect()
}

/// A paragraph must not end on a line of one word.
///
/// The greedy break cannot see this coming: it fills each line as far as it
/// goes, so the last line gets the remainder — sometimes a single short word
/// on a line of its own, and the eye runs off the column to read it. Pulling
/// that word down from the line above costs nothing (the line above only gets
/// shorter) and the last line still fits, because the fit is checked rather
/// than assumed. The line above keeps at least two words: a paragraph whose
/// second-to-last line is already short is left alone rather than made worse.
fn avoid_widow(lines: &mut [Vec<Span>], width: u32, size_pt: u16, measurer: &dyn TextMeasurer) {
    if lines.len() < 2 {
        return;
    }
    let split = lines.len() - 1;
    let (head, tail) = lines.split_at_mut(split);
    let Some(previous) = head.last_mut() else {
        return;
    };
    let last = &mut tail[0];
    if word_count(last) != 1 || word_count(previous) < 3 {
        return;
    }
    let Some(index) = previous
        .iter()
        .rposition(|span| !span.text.trim_end().is_empty())
    else {
        return;
    };
    let trimmed = String::from(previous[index].text.trim_end());
    let start = trimmed.rfind(' ').map(|space| space + 1);
    match start {
        // The whole span is the word: move the span itself.
        None => {
            let mut span = previous.remove(index);
            span.text.truncate(span.text.trim_end().len());
            let joined = format!("{} {}", span.text, line_text(last).trim_start());
            if measurer.measure(joined.trim_end(), size_pt) > width {
                previous.insert(index, span);
                return;
            }
            span.text.push(' ');
            last.insert(0, span);
        }
        // The word sits at the end of a larger span: split it off.
        Some(start) => {
            let word = String::from(&trimmed[start..]);
            let joined = format!("{} {}", word, line_text(last).trim_start());
            if measurer.measure(joined.trim_end(), size_pt) > width {
                return;
            }
            let style = previous[index].style;
            let link = previous[index].link.clone();
            previous[index].text.truncate(start);
            last.insert(
                0,
                Span {
                    text: format!("{word} "),
                    style,
                    link,
                },
            );
        }
    }
}

/// Breaks a paragraph of spans into lines that fit `max_width`.
pub fn break_lines(
    spans: &[Span],
    max_width: u32,
    size_pt: u16,
    measurer: &dyn TextMeasurer,
) -> Vec<Vec<Span>> {
    break_lines_with(spans, max_width, max_width, size_pt, measurer)
}

/// Breaks a paragraph of spans into lines: the **first** line fits
/// `first_width` and every continuation line fits `rest_width`.
///
/// A list item needs the two budgets because its lines do not all carry
/// the same thing in front of them: the first carries the marker and the
/// rest carry the indent, and the two are not the same width.
fn break_lines_with(
    spans: &[Span],
    first_width: u32,
    rest_width: u32,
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
                // The budget of the line being filled: the first line of
                // the text has its own, the continuation lines another.
                let limit = if lines.is_empty() {
                    first_width
                } else {
                    rest_width
                };
                if !current.is_empty() && current_width + advance > limit {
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
    avoid_widow(&mut lines, rest_width, size_pt, measurer);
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
        let mut current_rules: Vec<Rect> = Vec::new();
        let mut y = column.y;
        let mut page_index = 0u32;

        fn push_page(
            pages: &mut Vec<Page>,
            lines: &mut Vec<Line>,
            rules: &mut Vec<Rect>,
            index: u32,
            dims: Dimensions,
        ) {
            pages.push(Page {
                index,
                dims,
                lines: core::mem::take(lines),
                rules: core::mem::take(rules),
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
                    // A heading keeps the text under it: a title that fits but
                    // leaves no room for at least two lines of its own text
                    // would be the last thing on the page, and the chapter
                    // would start overleaf from its own name.
                    let with_text = h + 2 * self.config.line_height;
                    if y + with_text > column.bottom()
                        && (!current_lines.is_empty() || !current_rules.is_empty())
                    {
                        push_page(
                            &mut pages,
                            &mut current_lines,
                            &mut current_rules,
                            page_index,
                            page_size,
                        );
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
                            push_page(
                                &mut pages,
                                &mut current_lines,
                                &mut current_rules,
                                page_index,
                                page_size,
                            );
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
                    // A paragraph does not begin with a single line at the
                    // foot of a page — an orphan, the companion of the widow
                    // the breaker already refuses. If fewer than two of its
                    // lines fit, it starts on the next page instead.
                    if broken.len() >= 2
                        && y + 2 * h > column.bottom()
                        && (!current_lines.is_empty() || !current_rules.is_empty())
                    {
                        push_page(
                            &mut pages,
                            &mut current_lines,
                            &mut current_rules,
                            page_index,
                            page_size,
                        );
                        y = column.y;
                        page_index += 1;
                    }
                    for line in broken {
                        if y + h > column.bottom() {
                            push_page(
                                &mut pages,
                                &mut current_lines,
                                &mut current_rules,
                                page_index,
                                page_size,
                            );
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
                    // The marker in front of the first line and the indent
                    // in front of the continuation lines are **drawn**, so
                    // they are paid for: the text gets what is left of the
                    // column. A marker that is not subtracted is text over
                    // the edge of the column — and how wide it is depends
                    // on the face, so it is measured rather than guessed.
                    let marker = measurer.measure("• ", size);
                    let indent = measurer.measure("  ", size);
                    for item in items {
                        let broken = break_lines_with(
                            item,
                            column.width.saturating_sub(marker),
                            column.width.saturating_sub(indent),
                            size,
                            measurer,
                        );
                        for (i, line) in broken.into_iter().enumerate() {
                            if y + h > column.bottom() {
                                push_page(
                                    &mut pages,
                                    &mut current_lines,
                                    &mut current_rules,
                                    page_index,
                                    page_size,
                                );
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
                            push_page(
                                &mut pages,
                                &mut current_lines,
                                &mut current_rules,
                                page_index,
                                page_size,
                            );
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
                    let mut gap = measurer.measure("  ", size);
                    let ncols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
                    if ncols == 0 {
                        y += self.config.paragraph_spacing;
                        continue;
                    }
                    let ncols = ncols as u32;
                    // The natural width of a column is its widest cell.
                    let mut widths = vec![0u32; ncols as usize];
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
                    let mut gaps = gap.saturating_mul(ncols - 1);
                    let total: u32 = widths.iter().sum::<u32>() + gaps;
                    // A table with more columns than the column has pixels
                    // cannot be laid out at all: its columns are given no
                    // width and their text is not drawn, because a cell
                    // drawn outside the column is text over the edge of the
                    // screen.
                    let mut degenerate = false;
                    if total > column.width {
                        // The gaps are part of the row, so they come out of
                        // the column **before** the width is shared among
                        // the columns: a row that does not fit ends inside
                        // the column and not past its edge.
                        let mut available = column.width.saturating_sub(gaps);
                        if available < ncols && ncols > 1 {
                            // The separator is eating the columns' room: it
                            // gives way first, because a column with no room
                            // at all is worse than a tight one.
                            gap = column.width.saturating_sub(ncols) / (ncols - 1);
                            gaps = gap.saturating_mul(ncols - 1);
                            available = column.width.saturating_sub(gaps);
                        }
                        let each = available / ncols;
                        degenerate = each == 0;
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
                            let broken = if degenerate {
                                Vec::new()
                            } else {
                                break_lines(&text, widths[index].max(1), size, measurer)
                            };
                            row_height = row_height.max(h * broken.len() as u32);
                            cells.push(broken);
                        }
                        if y + row_height > column.bottom() && !current_lines.is_empty() {
                            push_page(
                                &mut pages,
                                &mut current_lines,
                                &mut current_rules,
                                page_index,
                                page_size,
                            );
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
                    if y + h > column.bottom()
                        && (!current_lines.is_empty() || !current_rules.is_empty())
                    {
                        push_page(
                            &mut pages,
                            &mut current_lines,
                            &mut current_rules,
                            page_index,
                            page_size,
                        );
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
                    if y + h > column.bottom()
                        && (!current_lines.is_empty() || !current_rules.is_empty())
                    {
                        push_page(
                            &mut pages,
                            &mut current_lines,
                            &mut current_rules,
                            page_index,
                            page_size,
                        );
                        y = column.y;
                        page_index += 1;
                    }
                    // A rule is a **line**, not a row of characters. The
                    // box-drawing character this used to draw with is not in
                    // the face, so every rule was a row of fallback boxes —
                    // and the count was computed for a scale-1 face, so at
                    // scale 2 the row ran past the column's edge and was
                    // clipped by the frame. A filled rectangle is the
                    // column's width wide at every text size, and it does
                    // not depend on the face having a glyph for it.
                    let thickness = u32::from(size.max(1));
                    current_rules.push(Rect::new(
                        column.x,
                        y + h.saturating_sub(thickness) / 2,
                        column.width,
                        thickness,
                    ));
                    y += h + self.config.paragraph_spacing;
                }
            }
        }

        if !current_lines.is_empty() || !current_rules.is_empty() || pages.is_empty() {
            pages.push(Page {
                index: page_index,
                dims: page_size,
                lines: current_lines,
                rules: current_rules,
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
            rules: Vec::new(),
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

    /// The height of the face this project draws with, at scale 1.
    ///
    /// The rasteriser's own `font::GLYPH_HEIGHT` — written down here
    /// because the rasteriser depends on **this** crate, so this crate
    /// cannot import it.
    const FACE_HEIGHT: u32 = 15;

    fn span(text: &str) -> Span {
        Span::plain(alloc::string::String::from(text))
    }

    #[test]
    fn a_paragraph_does_not_end_on_one_word() {
        // Five four-letter words per twenty-four character line (4n + n - 1),
        // so sixteen words leave exactly one word on the last line.
        let text =
            "aaaa aaaa aaaa aaaa aaaa aaaa aaaa aaaa aaaa aaaa aaaa aaaa aaaa aaaa aaaa aaaa";
        let lines = break_lines(&[span(text)], 24, 1, &MonospaceMeasurer { advance: 1 });
        let counts: Vec<usize> = lines.iter().map(|line| word_count(line)).collect();
        assert_eq!(
            counts.last().copied(),
            Some(2),
            "the leftover word was pulled down: {counts:?}"
        );
        assert_eq!(counts[counts.len() - 2], 4, "and the line above gave it up");
    }

    #[test]
    fn a_short_line_above_a_widow_is_left_alone() {
        let mut lines = alloc::vec![
            alloc::vec![span("aaaa bbbb ")],
            alloc::vec![span("cccc dddd ")],
            alloc::vec![span("eeee")],
        ];
        avoid_widow(&mut lines, 100, 1, &MonospaceMeasurer { advance: 1 });
        assert_eq!(
            word_count(&lines[2]),
            1,
            "the line above holds only two words: leave it be"
        );
    }

    #[test]
    fn a_word_is_not_pulled_down_into_a_line_that_cannot_hold_it() {
        let mut lines = alloc::vec![alloc::vec![span("a b c ")], alloc::vec![span("aaaaaaaaaa")],];
        avoid_widow(&mut lines, 10, 1, &MonospaceMeasurer { advance: 1 });
        assert_eq!(word_count(&lines[1]), 1, "the last line has no room");
        assert_eq!(
            word_count(&lines[0]),
            3,
            "and the line above keeps its word"
        );
    }

    #[test]
    fn a_heading_is_never_the_last_thing_on_a_page() {
        // A page of 300x400 holds seventeen twenty-pixel lines; sixteen lines
        // of body text leave room for the heading alone, which is exactly the
        // case this rule is about.
        let mut doc = Document::new();
        doc.blocks.push(Block::Paragraph {
            spans: vec![Span::plain("aaaa ".repeat(800))],
        });
        doc.blocks.push(Block::Heading {
            level: 1,
            spans: vec![Span::plain(String::from("H"))],
        });
        doc.blocks.push(Block::Paragraph {
            spans: vec![Span::plain("bbbb ".repeat(20))],
        });

        let config = LayoutConfig::default();
        let paginator = Paginator::new(config);
        let pages = paginator.paginate_document(
            &doc,
            Dimensions::new(300, 400),
            &MonospaceMeasurer { advance: 1 },
        );
        assert!(pages.len() >= 2, "the document needs two pages");
        let heading = config.heading_size_pt;
        assert!(
            pages[0].lines.iter().all(|line| line.size_pt != heading),
            "the heading is the last thing on the first page"
        );
        assert_eq!(
            pages[1].lines.first().map(|line| line.size_pt),
            Some(heading),
            "and it opens the second page, with its text under it"
        );
    }

    #[test]
    fn a_paragraph_does_not_begin_with_one_line_at_the_page_foot() {
        // Sixteen lines fill the page to within one line; the paragraph that
        // follows must not start with that one line.
        let mut doc = Document::new();
        doc.blocks.push(Block::Paragraph {
            spans: vec![Span::plain("aaaa ".repeat(800))],
        });
        doc.blocks.push(Block::Paragraph {
            spans: vec![Span::plain("bbbb ".repeat(200))],
        });

        let config = LayoutConfig::default();
        let paginator = Paginator::new(config);
        let pages = paginator.paginate_document(
            &doc,
            Dimensions::new(300, 400),
            &MonospaceMeasurer { advance: 1 },
        );
        assert!(pages.len() >= 2, "the document needs two pages");
        assert_eq!(
            pages[0].lines.len(),
            16,
            "the first page holds only the first paragraph"
        );
        let first_text = pages[1]
            .lines
            .first()
            .and_then(|line| line.spans.first())
            .map(|span| span.text.as_str())
            .unwrap_or("");
        assert!(
            first_text.starts_with("bbbb"),
            "the second paragraph opens the next page, not the old one: {first_text:?}"
        );
    }

    #[test]
    fn the_default_layout_fits_the_glyphs_it_holds() {
        // The rule, in one place: **a line is at least as tall as the
        // glyphs it holds**. The default used to break it — the heading's
        // line box was 28 px while the heading's glyphs are 30 px — so the
        // line under a heading ran into it.
        let config = LayoutConfig::default();
        assert!(
            config.line_height >= FACE_HEIGHT * u32::from(config.body_size_pt),
            "the body line is {} px, the glyphs are {} px",
            config.line_height,
            FACE_HEIGHT * u32::from(config.body_size_pt)
        );
        assert!(
            config.heading_line_height >= FACE_HEIGHT * u32::from(config.heading_size_pt),
            "the heading line is {} px, the glyphs are {} px",
            config.heading_line_height,
            FACE_HEIGHT * u32::from(config.heading_size_pt)
        );
    }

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
        // The rules are drawn as what they are: a filled rectangle. They
        // are **not** text — a rule has no glyph, no width to measure and
        // no text to search for.
        for rule in &page.rules {
            ops.push(DrawOp::FillRect {
                rect: *rule,
                tone: 0,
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
