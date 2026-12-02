//! DocumentIR — the intermediate representation between a document *format* and
//! a *renderer*.
//!
//! # Why an IR at all
//!
//! Reflowable formats (EPUB, FB2, HTML, Markdown) and fixed-layout formats
//! (PDF, and to a lesser extent DOC/XLS) have fundamentally different models:
//! a reflowable document is a stream of styled blocks that a paginator can
//! split anywhere, while a fixed-layout document already *is* a sequence of
//! pages. Forcing both through one IR would either lose the page geometry of
//! the fixed-layout formats or give the paginator a fight it cannot win.
//!
//! So there are two IRs:
//!
//! * [`Document`] — a block/span tree for reflowable content.
//! * [`FixedDocument`] — a page list with a fixed geometry, for PDF-like input.
//!
//! Both are produced by the same *renderer* interface ([`Renderer`]) so the
//! E-Ink pipeline downstream of them is identical.
//!
//! # Status
//!
//! `host-tested`. The IR itself is format-independent and has no hardware
//! dependencies at all.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod reader;

use alloc::string::String;
#[cfg(test)]
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use texet_common::{Dimensions, Rect};

/// Inline styling attached to a run of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextStyle {
    pub bold: bool,
    pub italic: bool,
    pub monospace: bool,
    pub underline: bool,
    /// Relative emphasis, 0 = normal, 1 = strong, 2 = stronger.
    pub emphasis: u8,
}

impl TextStyle {
    pub const PLAIN: TextStyle = TextStyle {
        bold: false,
        italic: false,
        monospace: false,
        underline: false,
        emphasis: 0,
    };
}

/// A span of text with a single style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: TextStyle,
    /// Target of a hyperlink, if this span is one.
    pub link: Option<String>,
}

impl Span {
    pub fn plain(text: impl Into<String>) -> Self {
        Span {
            text: text.into(),
            style: TextStyle::PLAIN,
            link: None,
        }
    }
}

/// A single table cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub spans: Vec<Span>,
    /// Number of columns this cell spans.
    pub colspan: u16,
}

/// One block of a reflowable document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    Heading {
        level: u8,
        spans: Vec<Span>,
    },
    Paragraph {
        spans: Vec<Span>,
    },
    List {
        ordered: bool,
        items: Vec<Vec<Span>>,
    },
    Quote {
        spans: Vec<Span>,
    },
    Code {
        text: String,
        language: Option<String>,
    },
    Table {
        header: bool,
        rows: Vec<Vec<Cell>>,
    },
    Image {
        src: String,
        alt: String,
        width: Option<u32>,
        height: Option<u32>,
    },
    HorizontalRule,
}

/// A reflowable document.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Document {
    pub title: String,
    pub author: Option<String>,
    pub language: Option<String>,
    pub metadata: Vec<(String, String)>,
    /// The cover image's own bytes, when the document carries one.
    ///
    /// The parser does **not** decode it: a library decides what size a cover
    /// is drawn at, and an application that never draws covers should not pay
    /// for a decoder.
    pub cover: Option<Vec<u8>>,
    pub blocks: Vec<Block>,
}

impl Document {
    pub fn new() -> Self {
        Document::default()
    }

    /// Approximate number of characters, used for progress reporting and for
    /// deciding whether a document can be rendered incrementally.
    pub fn char_count(&self) -> usize {
        self.blocks
            .iter()
            .map(|b| match b {
                Block::Heading { spans, .. }
                | Block::Paragraph { spans }
                | Block::Quote { spans } => spans.iter().map(|s| s.text.chars().count()).sum(),
                Block::List { items, .. } => items
                    .iter()
                    .flat_map(|i| i.iter())
                    .map(|s| s.text.chars().count())
                    .sum(),
                Block::Code { text, .. } => text.chars().count(),
                Block::Table { rows, .. } => rows
                    .iter()
                    .flat_map(|r| r.iter())
                    .flat_map(|c| c.spans.iter())
                    .map(|s| s.text.chars().count())
                    .sum(),
                Block::Image { alt, .. } => alt.chars().count(),
                Block::HorizontalRule => 0,
            })
            .sum()
    }

    /// Number of blocks.
    pub fn block_count(&self) -> usize {
        self.blocks.len()
    }

    /// Plain-text extraction, used for search and for the file browser preview.
    pub fn to_plain_text(&self) -> String {
        let mut out = String::new();
        for b in &self.blocks {
            match b {
                Block::Heading { spans, .. } => {
                    out.push_str(&spans_text(spans));
                    out.push('\n');
                }
                Block::Paragraph { spans } => {
                    out.push_str(&spans_text(spans));
                    out.push('\n');
                }
                Block::Quote { spans } => {
                    out.push_str(&spans_text(spans));
                    out.push('\n');
                }
                Block::List { items, .. } => {
                    for it in items {
                        out.push_str("- ");
                        out.push_str(&spans_text(it));
                        out.push('\n');
                    }
                }
                Block::Code { text, .. } => {
                    out.push_str(text);
                    out.push('\n');
                }
                Block::Table { rows, .. } => {
                    for row in rows {
                        let cells: alloc::string::String = row
                            .iter()
                            .map(|c| spans_text(&c.spans))
                            .collect::<Vec<_>>()
                            .join(" | ");
                        out.push_str(&cells);
                        out.push('\n');
                    }
                }
                Block::Image { alt, .. } => {
                    out.push_str(alt);
                    out.push('\n');
                }
                Block::HorizontalRule => out.push_str("---\n"),
            }
        }
        out
    }
}

fn spans_text(spans: &[Span]) -> String {
    let mut s = String::new();
    for sp in spans {
        s.push_str(&sp.text);
    }
    s
}

/// A fixed-layout document: pages that are already laid out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixedDocument {
    pub title: String,
    pub pages: Vec<FixedPage>,
}

/// One page of a fixed-layout document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixedPage {
    pub dims: Dimensions,
    /// Content of the page, in the page's own coordinate space.
    pub content: FixedContent,
}

/// A page's content as positioned boxes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FixedContent {
    /// A raster image covering the whole page.
    Image(Vec<u8>),
    /// A vector of positioned text runs.
    Text(Vec<PositionedRun>),
}

/// A positioned run of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PositionedRun {
    pub rect: Rect,
    pub spans: Vec<Span>,
    pub size_pt: u16,
}

/// A document ready for rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocumentModel {
    Reflowable(Document),
    Fixed(FixedDocument),
}

impl DocumentModel {
    /// The cover image's own bytes, when the document carries one.
    ///
    /// A fixed-layout document *is* its pages, so it has no separate cover.
    pub fn cover(&self) -> Option<&[u8]> {
        match self {
            DocumentModel::Reflowable(document) => document.cover.as_deref(),
            DocumentModel::Fixed(_) => None,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            DocumentModel::Reflowable(d) => &d.title,
            DocumentModel::Fixed(d) => &d.title,
        }
    }
}

/// A renderer turns a document model into drawable pages.
pub trait Renderer {
    /// Error produced while rendering.
    type Error;

    /// Renders the document into pages of the given size.
    fn render(
        &self,
        model: &DocumentModel,
        page_size: Dimensions,
    ) -> Result<Vec<RenderedPage>, Self::Error>;
}

/// A page produced by a [`Renderer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedPage {
    pub index: u32,
    pub dims: Dimensions,
    /// Drawing commands in page coordinates.
    pub ops: Vec<DrawOp>,
}

/// A single drawing command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DrawOp {
    /// Fill a rectangle with a 4-bit gray tone.
    FillRect { rect: Rect, tone: u8 },
    /// Draw a text run. The renderer is responsible for the glyphs; the
    /// compositor only needs to know where the run lands.
    Text {
        rect: Rect,
        spans: Vec<Span>,
        size_pt: u16,
    },
    /// Draw an image (grayscale bytes, 4bpp) into a rectangle.
    ///
    /// The **rectangle is where the picture lands**, and the **width and
    /// height are the picture's own size** — the two are separate, because
    /// the picture's own size travels with its pixels: a raster samples the
    /// picture into the rectangle, so a picture drawn at another size is
    /// resampled rather than blitted (and a picture drawn at its own size is
    /// copied pixel for pixel).
    Image {
        rect: Rect,
        pixels: Vec<u8>,
        width: u32,
        height: u32,
    },
}

/// Errors produced by the document parsers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    /// The input was not valid for the declared format.
    InvalidFormat(String),
    /// A structural limit was exceeded (nesting depth, size, ...).
    LimitExceeded { what: &'static str, limit: u64 },
    /// The input ended unexpectedly.
    UnexpectedEof,
    /// Unsupported but recognised feature.
    Unsupported(String),
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::InvalidFormat(s) => write!(f, "invalid format: {s}"),
            ParseError::LimitExceeded { what, limit } => {
                write!(f, "limit exceeded for {what} (max {limit})")
            }
            ParseError::UnexpectedEof => write!(f, "unexpected end of input"),
            ParseError::Unsupported(s) => write!(f, "unsupported: {s}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_extraction() {
        let mut d = Document::new();
        d.title = "Test".into();
        d.blocks.push(Block::Heading {
            level: 1,
            spans: vec![Span::plain("Chapter")],
        });
        d.blocks.push(Block::Paragraph {
            spans: vec![Span::plain("Hello"), Span::plain(" world")],
        });
        let t = d.to_plain_text();
        assert!(t.contains("Chapter"));
        assert!(t.contains("Hello world"));
        assert_eq!(d.char_count(), 18);
    }

    #[test]
    fn document_model_title() {
        let d = Document {
            cover: None,
            title: "X".into(),
            ..Default::default()
        };
        let m = DocumentModel::Reflowable(d);
        assert_eq!(m.title(), "X");
    }
}
