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

pub mod csv;
pub mod epub;
pub mod fb2;
pub mod png;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use texet_document_core::{Block, Cell, Document, ParseError, Span, TextStyle};

/// Maximum accepted input size for a single document.
pub const MAX_INPUT: usize = 16 * 1024 * 1024;
/// Maximum number of blocks a document may contain.
pub const MAX_BLOCKS: usize = 200_000;
/// Maximum structural nesting depth.
pub const MAX_NESTING: usize = 64;

/// Detects the document format from its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    PlainText,
    Markdown,
    Json,
    Csv,
    Epub,
    Fb2,
    Unknown,
}

impl Format {
    pub fn from_extension(ext: &str) -> Format {
        match ext.to_ascii_lowercase().as_str() {
            "txt" | "text" => Format::PlainText,
            "md" | "markdown" => Format::Markdown,
            "json" => Format::Json,
            "csv" => Format::Csv,
            "epub" => Format::Epub,
            "fb2" => Format::Fb2,
            _ => Format::Unknown,
        }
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
        Format::Unknown => Err(ParseError::InvalidFormat("unknown format".into())),
    }
}

// --- Plain text -------------------------------------------------------------

/// Splits plain text into paragraphs on blank lines, preserving hard line
/// breaks inside a paragraph.
pub fn parse_plain_text(input: &[u8]) -> Result<Document, ParseError> {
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
    }
    Ok(doc)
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
    let text = decode_utf8(input)?;
    let mut doc = Document::new();
    doc.title = first_line_title(&text);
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
            && let Some(close) = find_char(&chars, i + 1, ']')
            && close + 1 < chars.len()
            && chars[close + 1] == '('
            && let Some(paren) = find_char(&chars, close + 2, ')')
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
    let mut blocks = 0usize;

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
                        blocks += json_to_blocks(v, &mut doc.blocks)?;
                    }
                    _ => {
                        doc.metadata.push((k.clone(), json_to_string(v)));
                    }
                }
            }
        }
        Json::Array(_items) => {
            json_to_blocks(&value, &mut doc.blocks)?;
        }
        other => {
            doc.blocks.push(Block::Paragraph {
                spans: vec![Span::plain(json_to_string(other))],
            });
            blocks += 1;
        }
    }

    if blocks > MAX_BLOCKS {
        return Err(ParseError::LimitExceeded {
            what: "blocks",
            limit: MAX_BLOCKS as u64,
        });
    }
    Ok(doc)
}

fn json_to_blocks(value: &Json, out: &mut Vec<Block>) -> Result<usize, ParseError> {
    let mut count = 0usize;
    match value {
        Json::Array(items) => {
            let mut spans = Vec::new();
            for item in items {
                match item {
                    Json::Object(fields) => {
                        for (k, v) in fields {
                            match (k.as_str(), v) {
                                ("title" | "heading" | "name", Json::String(s)) => {
                                    out.push(Block::Heading {
                                        level: 1,
                                        spans: vec![Span::plain(s.clone())],
                                    });
                                    count += 1;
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
                out.push(Block::Paragraph { spans });
                count += 1;
            }
        }
        Json::Object(fields) => {
            for (k, v) in fields {
                match (k.as_str(), v) {
                    ("title" | "heading", Json::String(s)) => {
                        out.push(Block::Heading {
                            level: 1,
                            spans: vec![Span::plain(s.clone())],
                        });
                        count += 1;
                    }
                    ("text" | "body" | "content", Json::String(s)) => {
                        out.push(Block::Paragraph {
                            spans: vec![Span::plain(s.clone())],
                        });
                        count += 1;
                    }
                    _ => {}
                }
            }
        }
        Json::String(s) => {
            out.push(Block::Paragraph {
                spans: vec![Span::plain(s.clone())],
            });
            count += 1;
        }
        other => {
            out.push(Block::Paragraph {
                spans: vec![Span::plain(json_to_string(other))],
            });
            count += 1;
        }
    }
    Ok(count)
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
