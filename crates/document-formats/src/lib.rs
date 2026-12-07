//! Format parsers that produce a [`Document`] (DocumentIR).
//!
//! The first vertical slice of the document engine covers plain text,
//! Markdown, JSON and a simple EPUB subset. Everything is written against
//! `core` + `alloc` so the same parsers run on the bare-metal target.
//!
//! # Safety model for untrusted documents
//!
//! Documents are untrusted input. Every parser here enforces explicit limits:
//!
//! * `MAX_BLOCKS` — the number of blocks a document may contain,
//! * `MAX_NESTING` — the structural nesting depth (JSON, XML),
//! * `MAX_INPUT` — the maximum accepted input size.
//!
//! Exceeding a limit produces [`ParseError::LimitExceeded`], never a panic and
//! never an unbounded allocation.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

#[cfg(test)]
extern crate std;

pub mod cp1251;
pub mod csv;
pub mod docx;
pub mod epub;
pub mod fb2;
pub mod html;
pub mod jpeg;
pub mod odt;
pub mod png;
pub mod rtf;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use texet_common::Dimensions;
use texet_document_core::{
    Block, Cell, Document, DocumentModel, FixedContent, FixedDocument, FixedPage, ParseError, Span,
    TextStyle,
};

/// Maximum accepted input size for a single document.
pub const MAX_INPUT: usize = 16 * 1024 * 1024;
/// Maximum number of blocks a document may contain.
pub const MAX_BLOCKS: usize = 200_000;
/// Maximum structural nesting depth.
pub const MAX_NESTING: usize = 64;

/// Refuses an input larger than [`MAX_INPUT`].
///
/// The dispatchers (`parse`, `parse_model`) check the size before they
/// dispatch, but the per-format parsers are public as well — a caller that
/// reaches for `parse_plain_text`, `parse_markdown` or `parse_json_value`
/// directly must get the same answer as one that goes through `parse`.
fn check_input_size(input: &[u8]) -> Result<(), ParseError> {
    if input.len() > MAX_INPUT {
        return Err(ParseError::LimitExceeded {
            what: "input size",
            limit: MAX_INPUT as u64,
        });
    }
    Ok(())
}

/// The format of a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    PlainText,
    Markdown,
    Json,
    Csv,
    Epub,
    Fb2,
    /// The Word format: a ZIP holding an OOXML package.
    ///
    /// The same machinery the EPUB path uses — a bounded ZIP reader and an
    /// XML pull-parser — with a different package inside.
    Docx,
    /// OpenDocument Text — the ZIP that LibreOffice Writer writes.
    ///
    /// The same machinery as Docx: a bounded ZIP reader and an XML
    /// pull-parser. Only content.xml and meta.xml are read; styles.xml is
    /// not, so a style matters only when its name says something.
    Odt,
    /// HTML — a page, not a package.
    ///
    /// HTML is not XML, so this format gets its own tolerant reader:
    /// unclosed tags, boolean attributes and script contents are all
    /// things real pages carry. The element vocabulary is the EPUB
    /// XHTML subset's; the limits are the other parsers'.
    Html,
    /// RTF — a control-word language, not a markup tree.
    ///
    /// A bounded reader for the subset books actually use: paragraphs,
    /// inline emphasis, the three text encodings RTF carries, and the
    /// document properties. Tables, lists and headers are documented as
    /// not read in the module.
    Rtf,
    /// A raster image — the only **fixed-layout** format here.
    ///
    /// It is not reflowable: the page *is* the picture's pixels, so it
    /// produces a [`DocumentModel::Fixed`] rather than a [`Document`].
    Png,
    /// A JPEG photograph — the other **fixed-layout** format.
    ///
    /// The same shape as [`Format::Png`]: the page *is* the picture's
    /// pixels, so it produces a [`DocumentModel::Fixed`]. The panel is grey,
    /// and a JPEG's luma channel is the luminance, so the chroma planes are
    /// decoded (the entropy stream needs them) and then discarded.
    Jpeg,
    Unknown,
}

impl Format {
    /// Every format the project can read.
    pub const ALL: [Format; 12] = [
        Format::PlainText,
        Format::Markdown,
        Format::Json,
        Format::Csv,
        Format::Epub,
        Format::Fb2,
        Format::Docx,
        Format::Odt,
        Format::Html,
        Format::Rtf,
        Format::Png,
        Format::Jpeg,
    ];

    /// The format a name or an extension names.
    ///
    /// This is the **single source of truth**: the CLI, the companion and the
    /// tests all ask this function, so they cannot disagree about which
    /// formats exist. They used to: the CLI knew four, the companion three,
    /// and the frontend re-derived the map in TypeScript — while the parsers
    /// for CSV and FB2 sat finished and unreachable.
    pub fn from_name(name: &str) -> Format {
        match name.to_ascii_lowercase().as_str() {
            "txt" | "text" => Format::PlainText,
            "md" | "markdown" => Format::Markdown,
            "json" => Format::Json,
            "csv" => Format::Csv,
            "epub" => Format::Epub,
            "fb2" => Format::Fb2,
            "docx" => Format::Docx,
            "odt" | "opendocument" => Format::Odt,
            "html" | "htm" | "xhtml" => Format::Html,
            "rtf" => Format::Rtf,
            "png" => Format::Png,
            "jpg" | "jpeg" => Format::Jpeg,
            _ => Format::Unknown,
        }
    }

    /// Detects the document format from its extension.
    pub fn from_extension(ext: &str) -> Format {
        Format::from_name(ext)
    }

    /// The extension the format is usually stored under.
    pub const fn extension(self) -> &'static str {
        match self {
            Format::PlainText => "txt",
            Format::Markdown => "md",
            Format::Json => "json",
            Format::Csv => "csv",
            Format::Epub => "epub",
            Format::Fb2 => "fb2",
            Format::Docx => "docx",
            Format::Odt => "odt",
            Format::Html => "html",
            Format::Rtf => "rtf",
            Format::Png => "png",
            Format::Jpeg => "jpg",
            Format::Unknown => "bin",
        }
    }

    /// Whether the format is reflowable text, or a fixed-layout picture.
    pub const fn is_reflowable(self) -> bool {
        !matches!(self, Format::Png | Format::Jpeg)
    }
}

/// Parses `input` according to `format`.
pub fn parse(input: &[u8], format: Format) -> Result<Document, ParseError> {
    if input.len() > MAX_INPUT {
        return Err(ParseError::LimitExceeded {
            what: "input size",
            limit: MAX_INPUT as u64,
        });
    }
    match format {
        Format::PlainText => parse_plain_text(input),
        Format::Csv => csv::parse_csv(input),
        Format::Markdown => parse_markdown(input),
        Format::Json => parse_json(input),
        Format::Epub => epub::parse_epub(input),
        Format::Fb2 => fb2::parse_fb2(input),
        Format::Docx => docx::parse_docx(input),
        Format::Odt => odt::parse_odt(input),
        Format::Html => html::parse_html(input),
        Format::Rtf => rtf::parse_rtf(input),
        // A picture has no blocks to reflow into. `parse_model` is the entry
        // point that can take it.
        Format::Png | Format::Jpeg => Err(ParseError::InvalidFormat(
            "a picture is a fixed-layout document; use parse_model".into(),
        )),
        Format::Unknown => Err(ParseError::InvalidFormat("unknown format".into())),
    }
}

/// Parses `input` into a **document model** — every format, in one call.
///
/// The reflowable formats produce a [`Document`]; the fixed-layout ones (a
/// PNG image) produce a [`FixedDocument`], whose page *is* the picture's
/// pixels. An application that opens "whatever the user picked" wants this
/// and not [`parse`]: it is the only function that knows every format in
/// [`Format::ALL`], so nothing has to re-derive the list.
pub fn parse_model(input: &[u8], format: Format) -> Result<DocumentModel, ParseError> {
    if input.len() > MAX_INPUT {
        return Err(ParseError::LimitExceeded {
            what: "input size",
            limit: MAX_INPUT as u64,
        });
    }
    match format {
        Format::Jpeg => {
            let image = jpeg::decode_jpeg(input)?;
            let dims = Dimensions::new(image.width, image.height);
            Ok(DocumentModel::Fixed(FixedDocument {
                title: "photograph".into(),
                pages: vec![FixedPage {
                    dims,
                    content: FixedContent::Image(image.pixels),
                }],
            }))
        }
        Format::Png => {
            let image = png::decode_png(input)?;
            let dims = Dimensions::new(image.width, image.height);
            Ok(DocumentModel::Fixed(FixedDocument {
                title: "picture".into(),
                pages: vec![FixedPage {
                    dims,
                    content: FixedContent::Image(image.pixels),
                }],
            }))
        }
        other => Ok(DocumentModel::Reflowable(parse(input, other)?)),
    }
}

// --- Plain text -------------------------------------------------------------

/// Splits plain text into paragraphs on blank lines, preserving hard line
/// breaks inside a paragraph.
pub fn parse_plain_text(input: &[u8]) -> Result<Document, ParseError> {
    check_input_size(input)?;
    let text = decode_utf8(input)?;
    let mut doc = Document::new();
    doc.title = first_line_title(&text);
    let mut current = String::new();
    let mut blocks = 0usize;

    for line in text.lines() {
        if line.trim().is_empty() {
            if !current.is_empty() {
                doc.blocks.push(Block::Paragraph {
                    spans: vec![Span::plain(current.clone())],
                });
                blocks += 1;
                current.clear();
                if blocks > MAX_BLOCKS {
                    return Err(ParseError::LimitExceeded {
                        what: "blocks",
                        limit: MAX_BLOCKS as u64,
                    });
                }
            }
        } else {
            if !current.is_empty() {
                current.push('\n');
            }
            current.push_str(line);
        }
    }
    if !current.is_empty() {
        doc.blocks.push(Block::Paragraph {
            spans: vec![Span::plain(current)],
        });
        // The last paragraph is pushed after the loop, so the counter has to
        // be advanced here as well — otherwise a document with exactly
        // `MAX_BLOCKS + 1` paragraphs passes the limit below.
        blocks += 1;
        if blocks > MAX_BLOCKS {
            return Err(ParseError::LimitExceeded {
                what: "blocks",
                limit: MAX_BLOCKS as u64,
            });
        }
    }
    Ok(doc)
}

/// A markdown document's title: its first heading, without the hashes.
///
/// The first line of a markdown book is usually a heading, and a library
/// row that read "# Что за книга" would be showing the markup rather than
/// the title. A document that does not start with a heading keeps the old
/// rule, so a plain paragraph is still the title.
fn markdown_title(text: &str) -> String {
    let first = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    if let Some(heading) = first.strip_prefix('#') {
        let heading = heading.trim_start_matches('#').trim();
        if !heading.is_empty() {
            return heading.chars().take(120).collect();
        }
    }
    first_line_title(text)
}

fn first_line_title(text: &str) -> String {
    text.lines()
        .map(|l| l.trim())
        .find(|l| !l.is_empty())
        .unwrap_or("")
        .chars()
        .take(120)
        .collect()
}

fn decode_utf8(input: &[u8]) -> Result<String, ParseError> {
    core::str::from_utf8(input)
        .map(|s| s.to_string())
        .map_err(|_| ParseError::InvalidFormat("input is not valid UTF-8".into()))
}

// --- Markdown ---------------------------------------------------------------

/// Parses the CommonMark subset that matters for books: headings, paragraphs,
/// unordered and ordered lists, fenced code blocks, block quotes, horizontal
/// rules, and inline emphasis / strong / code / links.
pub fn parse_markdown(input: &[u8]) -> Result<Document, ParseError> {
    check_input_size(input)?;
    let text = decode_utf8(input)?;
    let mut doc = Document::new();
    doc.title = markdown_title(&text);
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0usize;
    let mut blocks = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Fenced code block
        if trimmed.starts_with("```") {
            let lang = trimmed.trim_start_matches('`').trim();
            let lang = if lang.is_empty() {
                None
            } else {
                Some(lang.to_string())
            };
            i += 1;
            let mut code = String::new();
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code.push_str(lines[i]);
                code.push('\n');
                i += 1;
            }
            if i < lines.len() {
                i += 1; // closing fence
            }
            doc.blocks.push(Block::Code {
                text: code,
                language: lang,
            });
            blocks += 1;
        } else if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            doc.blocks.push(Block::HorizontalRule);
            blocks += 1;
            i += 1;
        } else if let Some((level, rest)) = heading(trimmed) {
            doc.blocks.push(Block::Heading {
                level,
                spans: parse_inline(rest),
            });
            blocks += 1;
            i += 1;
        } else if trimmed.starts_with('>') {
            let mut quote = String::new();
            while i < lines.len() && lines[i].trim().starts_with('>') {
                quote.push_str(lines[i].trim().trim_start_matches('>').trim_start());
                quote.push('\n');
                i += 1;
            }
            doc.blocks.push(Block::Quote {
                spans: parse_inline(quote.trim_end()),
            });
            blocks += 1;
        } else if is_list_item(trimmed) {
            let ordered = is_ordered(trimmed);
            let mut items: Vec<Vec<Span>> = Vec::new();
            while i < lines.len() {
                let t = lines[i].trim();
                if !is_list_item(t) {
                    break;
                }
                let content = strip_list_marker(t);
                items.push(parse_inline(&content));
                i += 1;
            }
            doc.blocks.push(Block::List { ordered, items });
            blocks += 1;
        } else {
            // Paragraph: consume until a blank line or a block starter.
            let mut para = String::new();
            while i < lines.len() {
                let t = lines[i].trim();
                if t.is_empty() || heading(t).is_some() || is_list_item(t) || t.starts_with('>') {
                    break;
                }
                if !para.is_empty() {
                    para.push('\n');
                }
                para.push_str(t);
                i += 1;
            }
            doc.blocks.push(Block::Paragraph {
                spans: parse_inline(&para),
            });
            blocks += 1;
        }

        if blocks > MAX_BLOCKS {
            return Err(ParseError::LimitExceeded {
                what: "blocks",
                limit: MAX_BLOCKS as u64,
            });
        }
    }
    Ok(doc)
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let hashes = line.chars().take_while(|c| *c == '#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let rest = line[hashes..].trim_start();
    if rest.is_empty() {
        return None;
    }
    Some((hashes as u8, rest))
}

fn is_list_item(line: &str) -> bool {
    // An empty list item ("- ") is still a list item: it produces an empty
    // bullet rather than being swallowed as a paragraph.
    if line.starts_with("- ") || line.starts_with("* ") || line.starts_with("+ ") {
        return true;
    }
    // ordered: "12. "
    let digits = line.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 {
        let rest = &line[digits..];
        return rest.starts_with(". ") || rest.starts_with(") ");
    }
    false
}

fn is_ordered(line: &str) -> bool {
    let digits = line.chars().take_while(|c| c.is_ascii_digit()).count();
    digits > 0
}

fn strip_list_marker(line: &str) -> String {
    if let Some(rest) = line.strip_prefix("- ") {
        return rest.to_string();
    }
    if let Some(rest) = line.strip_prefix("* ") {
        return rest.to_string();
    }
    if let Some(rest) = line.strip_prefix("+ ") {
        return rest.to_string();
    }
    let digits = line.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 {
        let rest = &line[digits..];
        if let Some(r) = rest.strip_prefix(". ") {
            return r.to_string();
        }
        if let Some(r) = rest.strip_prefix(") ") {
            return r.to_string();
        }
    }
    line.to_string()
}

/// Parses inline markdown into styled spans.
pub fn parse_inline(text: &str) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    let mut plain = String::new();
    // Whitespace that precedes the next styled span. Keeping it separate
    // avoids emitting whitespace-only spans, which would otherwise be treated
    // as words by the line breaker.
    let mut pending = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    // The two delimiters the link syntax needs. Each one remembers where it
    // was last looked for, so a run of unmatched brackets costs one scan
    // rather than one per bracket.
    let mut close_bracket = CloseFinder::new(']');
    let mut close_paren = CloseFinder::new(')');

    macro_rules! flush_plain {
        () => {
            if !plain.is_empty() {
                if plain.trim().is_empty() {
                    pending.push_str(&plain);
                } else {
                    spans.push(Span::plain(core::mem::take(&mut plain)));
                }
                plain.clear();
            }
        };
    }

    macro_rules! push_styled {
        ($content:expr, $style:expr, $link:expr) => {{
            flush_plain!();
            let mut body = core::mem::take(&mut pending);
            body.push_str($content);
            spans.push(Span {
                text: body,
                style: $style,
                link: $link,
            });
        }};
    }

    while i < chars.len() {
        // `code`
        if chars[i] == '`'
            && let Some(end) = find_char(&chars, i + 1, '`')
        {
            let content: String = chars[i + 1..end].iter().collect();
            push_styled!(
                &content,
                TextStyle {
                    monospace: true,
                    ..TextStyle::PLAIN
                },
                None
            );
            i = end + 1;
            continue;
        }
        // **strong**
        if chars[i] == '*'
            && i + 1 < chars.len()
            && chars[i + 1] == '*'
            && let Some(end) = find_seq(&chars, i + 2, "**")
        {
            let content: String = chars[i + 2..end].iter().collect();
            push_styled!(
                &content,
                TextStyle {
                    bold: true,
                    emphasis: 1,
                    ..TextStyle::PLAIN
                },
                None
            );
            i = end + 2;
            continue;
        }
        // *italic*
        if chars[i] == '*'
            && let Some(end) = find_char(&chars, i + 1, '*')
        {
            let content: String = chars[i + 1..end].iter().collect();
            push_styled!(
                &content,
                TextStyle {
                    italic: true,
                    emphasis: 1,
                    ..TextStyle::PLAIN
                },
                None
            );
            i = end + 1;
            continue;
        }
        // [text](href)
        if chars[i] == '['
            && let Some(close) = close_bracket.find(&chars, i + 1)
            && close + 1 < chars.len()
            && chars[close + 1] == '('
            && let Some(paren) = close_paren.find(&chars, close + 2)
        {
            let label: String = chars[i + 1..close].iter().collect();
            let href: String = chars[close + 2..paren].iter().collect();
            push_styled!(
                &label,
                TextStyle {
                    underline: true,
                    ..TextStyle::PLAIN
                },
                Some(href)
            );
            i = paren + 1;
            continue;
        }
        plain.push(chars[i]);
        i += 1;
    }
    flush_plain!();
    if !pending.is_empty() {
        spans.push(Span::plain(pending));
    }
    spans
}

fn find_char(chars: &[char], from: usize, target: char) -> Option<usize> {
    (from..chars.len()).find(|&idx| chars[idx] == target)
}

/// Finds a closing delimiter without scanning the same ground twice.
///
/// Two facts make a repeated forward scan unnecessary, and both are worth
/// remembering:
///
/// * a search that finds **nothing** proves that the delimiter does not occur
///   after the position the search started at — so every later search would
///   fail as well;
/// * a search that finds the delimiter at `k` answers every later search that
///   starts at or before `k` with the same `k`, because there is nothing
///   between the earlier start and `k`.
///
/// Without that, a run of unmatched brackets costs one forward scan each and
/// the parse becomes **quadratic**: 16 KiB of `[` took a second on the host,
/// and the reader has a Cortex-A8.
///
/// The delimiter is part of the finder, so a finder can never be reused for a
/// different one — that would make its memory answer the wrong question.
struct CloseFinder {
    target: char,
    /// The position the last search started at, and what it found there.
    last: Option<(usize, Option<usize>)>,
}

impl CloseFinder {
    fn new(target: char) -> Self {
        Self { target, last: None }
    }

    /// The next `target` at or after `from`, if there is one.
    fn find(&mut self, chars: &[char], from: usize) -> Option<usize> {
        if let Some((searched_from, found)) = self.last
            && from >= searched_from
        {
            return match found {
                // The same delimiter is still ahead of us.
                Some(k) if k >= from => Some(k),
                // There is none after `searched_from`, so there is none
                // after `from` either.
                None => None,
                // The delimiter is behind us; look again from here.
                Some(_) => self.scan(chars, from),
            };
        }
        self.scan(chars, from)
    }

    fn scan(&mut self, chars: &[char], from: usize) -> Option<usize> {
        let found = (from..chars.len()).find(|&idx| chars[idx] == self.target);
        self.last = Some((from, found));
        found
    }
}

fn find_seq(chars: &[char], from: usize, seq: &str) -> Option<usize> {
    let s: Vec<char> = seq.chars().collect();
    let mut idx = from;
    while idx + s.len() <= chars.len() {
        if chars[idx..idx + s.len()] == s[..] {
            return Some(idx);
        }
        idx += 1;
    }
    None
}

// --- JSON -------------------------------------------------------------------

/// A minimal JSON value, used to build blocks from structured documents.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

/// Parses JSON with an explicit nesting limit.
pub fn parse_json_value(input: &[u8]) -> Result<Json, ParseError> {
    check_input_size(input)?;
    let text = decode_utf8(input)?;
    let mut p = JsonParser {
        chars: text.chars().collect(),
        pos: 0,
    };
    p.skip_ws();
    let v = p.value(0)?;
    p.skip_ws();
    if p.pos != p.chars.len() {
        return Err(ParseError::InvalidFormat(
            "trailing data after JSON value".into(),
        ));
    }
    Ok(v)
}

struct JsonParser {
    chars: Vec<char>,
    pos: usize,
}

impl JsonParser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c == ' ' || c == '\t' || c == '\n' || c == '\r' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn expect(&mut self, c: char) -> Result<(), ParseError> {
        if self.bump() == Some(c) {
            Ok(())
        } else {
            Err(ParseError::InvalidFormat(format!("expected '{c}'")))
        }
    }

    fn value(&mut self, depth: usize) -> Result<Json, ParseError> {
        if depth > MAX_NESTING {
            return Err(ParseError::LimitExceeded {
                what: "nesting depth",
                limit: MAX_NESTING as u64,
            });
        }
        match self.peek() {
            None => Err(ParseError::UnexpectedEof),
            Some('{') => {
                self.bump();
                let mut items = Vec::new();
                self.skip_ws();
                if self.peek() == Some('}') {
                    self.bump();
                    return Ok(Json::Object(items));
                }
                loop {
                    self.skip_ws();
                    let key = match self.value(depth + 1)? {
                        Json::String(s) => s,
                        _ => {
                            return Err(ParseError::InvalidFormat(
                                "object key must be a string".into(),
                            ));
                        }
                    };
                    self.skip_ws();
                    self.expect(':')?;
                    self.skip_ws();
                    let val = self.value(depth + 1)?;
                    items.push((key, val));
                    self.skip_ws();
                    match self.bump() {
                        Some(',') => continue,
                        Some('}') => break,
                        _ => return Err(ParseError::InvalidFormat("malformed object".into())),
                    }
                }
                Ok(Json::Object(items))
            }
            Some('[') => {
                self.bump();
                let mut items = Vec::new();
                self.skip_ws();
                if self.peek() == Some(']') {
                    self.bump();
                    return Ok(Json::Array(items));
                }
                loop {
                    self.skip_ws();
                    items.push(self.value(depth + 1)?);
                    self.skip_ws();
                    match self.bump() {
                        Some(',') => continue,
                        Some(']') => break,
                        _ => return Err(ParseError::InvalidFormat("malformed array".into())),
                    }
                }
                Ok(Json::Array(items))
            }
            Some('"') => Ok(Json::String(self.string()?)),
            Some('t') => {
                self.literal("true")?;
                Ok(Json::Bool(true))
            }
            Some('f') => {
                self.literal("false")?;
                Ok(Json::Bool(false))
            }
            Some('n') => {
                self.literal("null")?;
                Ok(Json::Null)
            }
            Some(_) => self.number(),
        }
    }

    fn literal(&mut self, lit: &str) -> Result<(), ParseError> {
        for c in lit.chars() {
            if self.bump() != Some(c) {
                return Err(ParseError::InvalidFormat(format!("expected literal {lit}")));
            }
        }
        Ok(())
    }

    fn string(&mut self) -> Result<String, ParseError> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            match self.bump() {
                None => return Err(ParseError::UnexpectedEof),
                Some('"') => break,
                Some('\\') => match self.bump() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('b') => out.push('\u{8}'),
                    Some('f') => out.push('\u{c}'),
                    Some('u') => {
                        let mut code = 0u32;
                        for _ in 0..4 {
                            let c = self.bump().ok_or(ParseError::UnexpectedEof)?;
                            code = code * 16
                                + c.to_digit(16).ok_or_else(|| {
                                    ParseError::InvalidFormat("bad \\u escape".into())
                                })?;
                        }
                        out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                    }
                    Some(c) => out.push(c),
                    None => return Err(ParseError::UnexpectedEof),
                },
                Some(c) => out.push(c),
            }
        }
        Ok(out)
    }

    fn number(&mut self) -> Result<Json, ParseError> {
        let start = self.pos;
        if self.peek() == Some('-') {
            self.bump();
        }
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || c == '.' || c == 'e' || c == 'E' || c == '+' || c == '-' {
                self.bump();
            } else {
                break;
            }
        }
        let s: String = self.chars[start..self.pos].iter().collect();
        s.parse::<f64>()
            .map(Json::Number)
            .map_err(|_| ParseError::InvalidFormat("bad number".into()))
    }
}

/// Converts a JSON document into blocks.
///
/// The mapping is intentionally simple and predictable:
///
/// * a top-level array becomes one list,
/// * an object with a `title`/`content`/`sections` shape becomes headings and
///   paragraphs,
/// * anything else becomes a paragraph per top-level value.
pub fn parse_json(input: &[u8]) -> Result<Document, ParseError> {
    let value = parse_json_value(input)?;
    let mut doc = Document::new();
    // The block budget is spent as the blocks are built, not counted
    // afterwards: the count is the only thing standing between a small input
    // and a large allocation, and a check that runs once the document is
    // complete has already paid for the memory it was meant to prevent.
    let mut budget = MAX_BLOCKS;

    match &value {
        Json::Object(fields) => {
            for (k, v) in fields {
                match k.as_str() {
                    "title" | "name" => {
                        if let Json::String(s) = v {
                            doc.title = s.clone();
                        }
                    }
                    "author" => {
                        if let Json::String(s) = v {
                            doc.author = Some(s.clone());
                        }
                    }
                    "language" | "lang" => {
                        if let Json::String(s) = v {
                            doc.language = Some(s.clone());
                        }
                    }
                    "sections" | "content" | "blocks" | "chapters" => {
                        json_to_blocks(v, &mut doc.blocks, &mut budget)?;
                    }
                    _ => {
                        doc.metadata.push((k.clone(), json_to_string(v)));
                    }
                }
            }
        }
        Json::Array(_items) => {
            json_to_blocks(&value, &mut doc.blocks, &mut budget)?;
        }
        other => {
            charge_block(&mut budget)?;
            doc.blocks.push(Block::Paragraph {
                spans: vec![Span::plain(json_to_string(other))],
            });
        }
    }

    Ok(doc)
}

/// Charges one block against the remaining budget.
fn charge_block(budget: &mut usize) -> Result<(), ParseError> {
    if *budget == 0 {
        return Err(ParseError::LimitExceeded {
            what: "blocks",
            limit: MAX_BLOCKS as u64,
        });
    }
    *budget -= 1;
    Ok(())
}

/// Converts a JSON document into blocks, charging every block it produces
/// against the remaining `budget`.
///
/// The limit is enforced **while** the document is built. That is the whole
/// point: a top-level array of a million items produces a million headings,
/// and a count taken after the fact has already allocated all of them.
fn json_to_blocks(
    value: &Json,
    out: &mut Vec<Block>,
    budget: &mut usize,
) -> Result<(), ParseError> {
    match value {
        Json::Array(items) => {
            let mut spans = Vec::new();
            for item in items {
                match item {
                    Json::Object(fields) => {
                        for (k, v) in fields {
                            match (k.as_str(), v) {
                                ("title" | "heading" | "name", Json::String(s)) => {
                                    charge_block(budget)?;
                                    out.push(Block::Heading {
                                        level: 1,
                                        spans: vec![Span::plain(s.clone())],
                                    });
                                }
                                ("text" | "body" | "content", Json::String(s)) => {
                                    spans.push(Span::plain(s.clone()));
                                }
                                _ => {}
                            }
                        }
                    }
                    Json::String(s) => spans.push(Span::plain(s.clone())),
                    other => spans.push(Span::plain(json_to_string(other))),
                }
            }
            if !spans.is_empty() {
                charge_block(budget)?;
                out.push(Block::Paragraph { spans });
            }
        }
        Json::Object(fields) => {
            for (k, v) in fields {
                match (k.as_str(), v) {
                    ("title" | "heading", Json::String(s)) => {
                        charge_block(budget)?;
                        out.push(Block::Heading {
                            level: 1,
                            spans: vec![Span::plain(s.clone())],
                        });
                    }
                    ("text" | "body" | "content", Json::String(s)) => {
                        charge_block(budget)?;
                        out.push(Block::Paragraph {
                            spans: vec![Span::plain(s.clone())],
                        });
                    }
                    _ => {}
                }
            }
        }
        Json::String(s) => {
            charge_block(budget)?;
            out.push(Block::Paragraph {
                spans: vec![Span::plain(s.clone())],
            });
        }
        other => {
            charge_block(budget)?;
            out.push(Block::Paragraph {
                spans: vec![Span::plain(json_to_string(other))],
            });
        }
    }
    Ok(())
}

fn json_to_string(value: &Json) -> String {
    match value {
        Json::Null => "null".into(),
        Json::Bool(b) => b.to_string(),
        Json::Number(n) => {
            // `fract()`/`trunc()` are std-only; `%` is available in core.
            if *n % 1.0 == 0.0 {
                format!("{}", *n as i64)
            } else {
                format!("{n}")
            }
        }
        Json::String(s) => s.clone(),
        Json::Array(items) => {
            let parts: Vec<String> = items.iter().map(json_to_string).collect();
            format!("[{}]", parts.join(", "))
        }
        Json::Object(fields) => {
            let parts: Vec<String> = fields
                .iter()
                .map(|(k, v)| format!("{k}: {}", json_to_string(v)))
                .collect();
            format!("{{{}}}", parts.join(", "))
        }
    }
}

/// Builds a table block from rows of cells.
pub fn table_block(header: bool, rows: Vec<Vec<Cell>>) -> Block {
    Block::Table { header, rows }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_text_splits_paragraphs() {
        let doc = parse_plain_text(b"First para.\n\nSecond para.").unwrap();
        assert_eq!(doc.block_count(), 2);
        assert_eq!(doc.title, "First para.");
    }

    #[test]
    fn a_markdown_books_title_is_its_first_heading() {
        let doc = parse_markdown("# Что за книга\n\nТекст.\n".as_bytes()).expect("parses");
        assert_eq!(doc.title, "Что за книга");
        // Without a heading the first line is still the title.
        let plain = parse_markdown("Просто первая строка.\n\nТекст.\n".as_bytes()).expect("parses");
        assert_eq!(plain.title, "Просто первая строка.");
        // A line of hashes with no words falls back to the first line.
        let empty = parse_markdown("###\n\nТекст.\n".as_bytes()).expect("parses");
        assert_eq!(empty.title, "###");
    }

    #[test]
    fn markdown_headings_and_lists() {
        let md = b"# Title\n\nSome text.\n\n- one\n- two\n\n```rust\nfn main() {}\n```\n";
        let doc = parse_markdown(md).unwrap();
        assert!(matches!(doc.blocks[0], Block::Heading { level: 1, .. }));
        assert!(matches!(doc.blocks[1], Block::Paragraph { .. }));
        assert!(matches!(doc.blocks[2], Block::List { ordered: false, .. }));
        assert!(matches!(doc.blocks[3], Block::Code { .. }));
    }

    #[test]
    fn markdown_inline_styles() {
        let spans = parse_inline("plain **bold** *italic* `code` [link](http://x)");
        assert_eq!(spans.len(), 5);
        assert!(spans[1].style.bold);
        assert!(spans[2].style.italic);
        assert!(spans[3].style.monospace);
        assert_eq!(spans[4].link.as_deref(), Some("http://x"));
    }

    #[test]
    fn json_parsing_and_limits() {
        let v = parse_json_value(b"{\"a\":[1,2,3],\"b\":{\"c\":\"d\"}}").unwrap();
        match v {
            Json::Object(fields) => {
                assert_eq!(fields.len(), 2);
            }
            _ => panic!("expected object"),
        }
        let deep = format!("{}{}", "[".repeat(200), "]".repeat(200));
        let err = parse_json_value(deep.as_bytes()).unwrap_err();
        assert!(matches!(err, ParseError::LimitExceeded { .. }));
    }

    #[test]
    fn epub_fails_loudly_on_non_epub() {
        // The EPUB pipeline is implemented (valid EPUBs are exercised in
        // `epub::reader::tests`); non-EPUB input must fail loudly rather
        // than return an empty document that would look like a parsed book.
        let err = parse(b"PK\x03\x04", Format::Epub).unwrap_err();
        assert!(matches!(err, ParseError::InvalidFormat(_)), "got {err:?}");
        assert!(parse(b"", Format::Epub).is_err());
    }

    #[test]
    fn unknown_format_is_rejected() {
        assert!(matches!(
            parse(b"x", Format::Unknown).unwrap_err(),
            ParseError::InvalidFormat(_)
        ));
    }

    /// Every format has a name, and the name finds the format.
    ///
    /// The parsers own the list of formats, and the applications ask this
    /// crate what a name means. That only stays true if the two directions
    /// agree — so they are checked against each other here, rather than in
    /// each application (which is where the drift happened).
    #[test]
    fn every_format_has_a_name_that_finds_it() {
        for format in Format::ALL {
            assert_ne!(format, Format::Unknown);
            assert_eq!(
                Format::from_name(format.extension()),
                format,
                "the name {:?} does not find its own format",
                format.extension()
            );
            assert_eq!(Format::from_extension(format.extension()), format);
        }
    }

    /// Every format is reachable through the model-level entry point.
    ///
    /// `parse_model` is what an application calls to open "whatever the
    /// user picked". A format that only worked through `parse` would be
    /// finished and unreachable — which is exactly how the CSV and FB2
    /// parsers sat for a week.
    #[test]
    fn every_format_is_reachable_through_the_model() {
        for format in Format::ALL {
            let bytes: alloc::vec::Vec<u8> = match format {
                Format::PlainText => b"Hello.\n".to_vec(),
                Format::Markdown => b"# Title\n\nText.\n".to_vec(),
                Format::Json => b"{\"title\":\"Book\",\"text\":\"Hello\"}".to_vec(),
                Format::Csv => b"a,b\n1,2\n".to_vec(),
                // A minimal but *valid* EPUB and FB2 are big to inline, so
                // these two are covered by their own modules' tests; here
                // only the *dispatch* is checked.
                Format::Epub | Format::Fb2 => continue,
                Format::Html => {
                    // HTML is text: a tiny page is cheap to inline.
                    b"<html><head><title>Page</title></head><body><p>Hello HTML.</p></body></html>"
                        .to_vec()
                }
                Format::Rtf => {
                    // RTF is text too: a tiny document is cheap to inline.
                    b"{\\rtf1\\par Hello RTF.}".to_vec()
                }
                Format::Odt => {
                    // A tiny synthetic ODT, built by the same helper the
                    // EPUB reader tests use: a stored-only zip with a
                    // mimetype and one content.xml.
                    crate::epub::reader::tests::build_zip(&[
                        ("mimetype", b"application/vnd.oasis.opendocument.text"),
                        (
                            "content.xml",
                            b"<office:document-content xmlns:office='urn:oasis:names:tc:opendocument:xmlns:office:1.0' xmlns:text='urn:oasis:names:tc:opendocument:xmlns:text:1.0'><office:body><office:text><text:p>Hello ODT.</text:p></office:text></office:body></office:document-content>",
                        ),
                    ])
                }
                Format::Docx => {
                    // The real fixture, so the DOCX path is exercised on
                    // the same bytes a Word package carries.
                    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../../tests/fixtures/sample.docx");
                    std::fs::read(&path).expect("the DOCX fixture must exist")
                }
                Format::Png => {
                    // The real fixture, so the picture path is exercised on
                    // the same bytes the corpus renders.
                    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../../tests/fixtures/picture.png");
                    std::fs::read(&path).expect("the PNG fixture must exist")
                }
                Format::Jpeg => {
                    // The real fixture, so the photograph path is exercised on
                    // the same bytes a camera would produce.
                    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                        .join("../../tests/fixtures/photo.jpg");
                    std::fs::read(&path).expect("the JPEG fixture must exist")
                }
                Format::Unknown => continue,
            };
            let model = parse_model(&bytes, format).expect("the format must parse");
            match format {
                Format::Png | Format::Jpeg => {
                    assert!(matches!(model, DocumentModel::Fixed(_)));
                }
                _ => {
                    assert!(matches!(model, DocumentModel::Reflowable(_)));
                }
            }
        }
    }

    /// A picture is not reflowable, and says so.
    #[test]
    fn a_picture_is_not_a_reflowable_document() {
        let err = parse(b"not a png", Format::Png).unwrap_err();
        assert!(matches!(err, ParseError::InvalidFormat(_)), "got {err:?}");
    }

    #[test]
    fn oversized_input_is_rejected_before_parsing() {
        // The size guard runs before any parsing work.
        let big = vec![b'x'; MAX_INPUT + 1];
        assert!(matches!(
            parse(&big, Format::PlainText).unwrap_err(),
            ParseError::LimitExceeded { .. }
        ));
    }

    #[test]
    fn json_document_shape() {
        let doc = parse_json(
            b"{\"title\":\"Book\",\"sections\":[{\"title\":\"Ch1\",\"text\":\"Hello\"}]}",
        )
        .unwrap();
        assert_eq!(doc.title, "Book");
        assert!(doc.block_count() >= 1);
    }
}
