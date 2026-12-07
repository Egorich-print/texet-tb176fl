//! The HTML reading pipeline: text in, a Document out.
//!
//! HTML is not XML: real pages carry unclosed p and br tags, boolean
//! attributes, and markup inside script. The bounded XML pull-parser
//! the EPUB and ODT paths use refuses exactly those, so HTML gets its
//! own tolerant reader instead — a single pass over the text that maps
//! the same element vocabulary the EPUB XHTML subset maps (headings,
//! paragraphs, lists, quotes, tables, emphasis), with the implicit
//! closes a browser gives us for free.
//!
//! # Scope (deliberately minimal, stated honestly)
//!
//! * paragraphs, headings h1-h6, block quotes, preformatted code,
//!   horizontal rules;
//! * bullet and numbered lists; nested lists are flattened into the
//!   outer one;
//! * tables with colspan; rowspans are ignored;
//! * bold, italic, underline, monospace, strike, sup/sub emphasis, and
//!   links — the href stays on the span;
//! * title and meta name="author" give the document's title and
//!   author; html lang gives its language;
//! * images become Image blocks (src, alt, numeric width/height);
//!   script and style contents are skipped, never parsed.
//!
//! **Not** supported: CSS, frames, forms, iframes, SVG/MathML content,
//! definition lists, and the encoding sniff beyond a windows-1251
//! declaration in the first four kilobytes — anything else must be
//! valid UTF-8, exactly as the FB2 path requires.
//!
//! # The limits
//!
//! Everything untrusted is bounded, exactly as in the other parsers:
//! the input size, the number of blocks, and the spans of a single
//! block. A tag that never closes is tolerated the way a browser
//! tolerates it; a run of text that never ends hits the span cap and
//! joins its last span.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use texet_document_core::{Block, Cell, Document, ParseError, Span, TextStyle};

use crate::cp1251::cp1251_char;

/// The largest number of spans one block may hold.
///
/// Past this, further text joins the last span instead of being
/// dropped: the cap protects the allocation, not the prose.
const MAX_SPANS_PER_BLOCK: usize = 16 * 1024;

/// The largest number of rows one table may hold.
///
/// A page of row tags has no other bound: each row is an
/// allocation. Past this cap the document is refused, as the CSV
/// path refuses too many columns - an allocation limit, not a
/// judgement about the book.
const MAX_TABLE_ROWS: usize = 100_000;

/// Parses an HTML document into a Document.
pub fn parse_html(input: &[u8]) -> Result<Document, ParseError> {
    crate::check_input_size(input)?;
    let text = decode_html(input)?;
    let mut reader = HtmlReader::default();
    reader.read(&text)?;
    let mut doc = Document::new();
    if let Some(title) = reader.title {
        doc.title = title;
    }
    doc.author = reader.author;
    doc.language = reader.language;
    doc.blocks = reader.blocks;
    Ok(doc)
}

/// Decodes the bytes: a windows-1251 declaration in the first four
/// kilobytes decodes through the table, everything else must be UTF-8.
fn decode_html(input: &[u8]) -> Result<String, ParseError> {
    let head_len = core::cmp::min(input.len(), 4096);
    let mut lower = Vec::with_capacity(head_len);
    for &b in &input[..head_len] {
        lower.push(b.to_ascii_lowercase());
    }
    let declared = contains_sub(&lower, b"windows-1251")
        || contains_sub(&lower, b"cp1251")
        || contains_sub(&lower, b"cp-1251");
    if declared {
        let mut out = String::with_capacity(input.len());
        for &b in input {
            out.push(cp1251_char(b));
        }
        Ok(out)
    } else {
        core::str::from_utf8(input)
            .map(|s| s.to_string())
            .map_err(|_| {
                ParseError::InvalidFormat(
                    "html is not valid UTF-8; declare windows-1251 if it is".into(),
                )
            })
    }
}

/// Whether the haystack holds the needle.
fn contains_sub(hay: &[u8], needle: &[u8]) -> bool {
    if needle.len() > hay.len() {
        return false;
    }
    hay.windows(needle.len()).any(|w| w == needle)
}

// --- The reader --------------------------------------------------------------

/// The state of one list being read.
#[derive(Debug, Default)]
struct ListState {
    ordered: bool,
    items: Vec<Vec<Span>>,
}

/// The state of one table being read.
#[derive(Debug, Default)]
struct TableState {
    rows: Vec<Vec<Cell>>,
    header: bool,
}

/// The tolerant walk over one HTML document.
#[derive(Debug, Default)]
struct HtmlReader {
    blocks: Vec<Block>,
    /// Set when a table passes the row cap; `read` refuses it.
    table_overflow: bool,
    /// The spans of the paragraph, heading, quote or list item being read.
    spans: Vec<Span>,
    /// Inline styles, innermost last; empty means plain text.
    style_stack: Vec<TextStyle>,
    /// The href of the open anchor, if any.
    link: Option<String>,
    /// The document's title, from the title element.
    title: Option<String>,
    /// The document's author, from meta name="author".
    author: Option<String>,
    /// The document's language, from html lang.
    language: Option<String>,
    /// Whether the walk is inside head.
    in_head: bool,
    /// Whether the walk is inside title.
    in_title: bool,
    /// Whether the walk is inside a pre element.
    in_pre: bool,
    /// The pre element's text.
    pre_text: String,
    /// Whether a block quote is open.
    in_quote: bool,
    /// The heading level of the element being read, if it is one.
    heading: Option<u8>,
    /// How many ul/ol elements are open; 0 means no list.
    list_depth: usize,
    /// The outermost open list.
    list: Option<ListState>,
    /// Whether a list item is open.
    in_li: bool,
    /// The table being read, if any.
    table: Option<TableState>,
    /// The spans of the cell being read.
    cell: Vec<Span>,
    /// Whether a table cell is open.
    in_cell: bool,
    /// The colspan of the open cell.
    cell_colspan: u16,
}

impl HtmlReader {
    /// Walks the whole text, once, left to right.
    fn read(&mut self, text: &str) -> Result<(), ParseError> {
        let bytes = text.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] != b'<' {
                // A text run until the next tag.
                let start = i;
                while i < bytes.len() && bytes[i] != b'<' {
                    i += 1;
                }
                self.text_chunk(&text[start..i]);
            } else {
                self.parse_tag(text, &mut i);
            }
            self.check_blocks()?;
        }
        if self.table_overflow {
            return Err(ParseError::LimitExceeded {
                what: "table rows",
                limit: MAX_TABLE_ROWS as u64,
            });
        }
        self.finish();
        Ok(())
    }

    /// The block count is capped, exactly as in the other parsers.
    fn check_blocks(&self) -> Result<(), ParseError> {
        if self.blocks.len() > crate::MAX_BLOCKS {
            return Err(ParseError::LimitExceeded {
                what: "blocks",
                limit: crate::MAX_BLOCKS as u64,
            });
        }
        Ok(())
    }

    /// Parses the tag at *pos (which is a '<') and advances past it.
    fn parse_tag(&mut self, text: &str, pos: &mut usize) {
        let bytes = text.as_bytes();
        let rest = &text[*pos..];
        // Comments, doctypes and processing instructions are skipped.
        if rest.starts_with("<!--") {
            *pos = match rest.find("-->") {
                Some(end) => *pos + end + 3,
                None => text.len(),
            };
            return;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            *pos += match rest.find('>') {
                Some(end) => end + 1,
                None => rest.len(),
            };
            return;
        }
        if rest.starts_with("</") {
            let mut j = *pos + 2;
            let name_start = j;
            while j < bytes.len() && is_name_byte(bytes[j]) {
                j += 1;
            }
            let name = text[name_start..j].to_ascii_lowercase();
            *pos = skip_to_gt(text, j);
            self.end(&name);
            return;
        }
        let mut j = *pos + 1;
        let name_start = j;
        while j < bytes.len() && is_name_byte(bytes[j]) {
            j += 1;
        }
        if j == name_start {
            // A stray '<' is text, not a tag.
            self.text_chunk("<");
            *pos += 1;
            return;
        }
        let name = text[name_start..j].to_ascii_lowercase();
        let mut attrs: Vec<(String, String)> = Vec::new();
        let mut self_closing = false;
        loop {
            while j < bytes.len() && is_html_whitespace(bytes[j]) {
                j += 1;
            }
            if j >= bytes.len() {
                break;
            }
            if bytes[j] == b'>' {
                j += 1;
                break;
            }
            if bytes[j] == b'/' && j + 1 < bytes.len() && bytes[j + 1] == b'>' {
                j += 2;
                self_closing = true;
                break;
            }
            let attr_start = j;
            while j < bytes.len() && is_attr_name_byte(bytes[j]) && bytes[j] != b'=' {
                j += 1;
            }
            if j == attr_start {
                // Not a name we understand: skip one byte to make progress.
                j += 1;
                continue;
            }
            let attr_name = text[attr_start..j].to_ascii_lowercase();
            while j < bytes.len() && is_html_whitespace(bytes[j]) {
                j += 1;
            }
            let mut value = String::new();
            if j < bytes.len() && bytes[j] == b'=' {
                j += 1;
                while j < bytes.len() && is_html_whitespace(bytes[j]) {
                    j += 1;
                }
                if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                    let quote = bytes[j];
                    j += 1;
                    let v_start = j;
                    while j < bytes.len() && bytes[j] != quote {
                        j += 1;
                    }
                    value = text[v_start..j].to_string();
                    if j < bytes.len() {
                        j += 1;
                    }
                } else {
                    let v_start = j;
                    while j < bytes.len() && !is_html_whitespace(bytes[j]) && bytes[j] != b'>' {
                        j += 1;
                    }
                    value = text[v_start..j].to_string();
                }
            }
            attrs.push((attr_name, decode_entities(&value)));
        }
        *pos = j;
        if name == "script" || name == "style" {
            // The content of a raw-text element is never markup.
            skip_raw_text(text, pos, &name);
            return;
        }
        self.start(&name, &attrs, self_closing);
    }

    fn start(&mut self, name: &str, attrs: &[(String, String)], self_closing: bool) {
        match name {
            "html" => {
                if let Some(v) = attr(attrs, "lang") {
                    self.language = Some(v.to_string());
                }
            }
            "head" => self.in_head = true,
            "body" => self.in_head = false,
            "title" => self.in_title = true,
            "meta" => {
                let kind = attr(attrs, "name").unwrap_or("").to_ascii_lowercase();
                let content = attr(attrs, "content").unwrap_or("");
                if kind == "author" && !content.is_empty() && self.author.is_none() {
                    self.author = Some(content.to_string());
                }
            }
            "p" | "div" => {
                self.close_block();
                self.open_inline();
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.close_block();
                self.open_inline();
                self.heading = Some(name.as_bytes()[1] - b'0');
            }
            "blockquote" => {
                self.close_block();
                self.open_inline();
                self.in_quote = true;
            }
            "pre" => {
                self.close_block();
                self.in_pre = true;
                self.pre_text.clear();
            }
            "hr" => {
                self.close_block();
                self.blocks.push(Block::HorizontalRule);
            }
            "ul" | "ol" => {
                self.close_li();
                self.list_depth += 1;
                if self.list_depth == 1 {
                    self.list = Some(ListState {
                        ordered: name == "ol",
                        items: Vec::new(),
                    });
                }
            }
            "li" => {
                self.close_li();
                self.in_li = true;
                if let Some(list) = &mut self.list {
                    list.items.push(Vec::new());
                }
            }
            "table" => {
                self.close_block();
                self.close_li();
                self.table = Some(TableState::default());
            }
            "tr" => {
                if let Some(table) = &mut self.table {
                    if table.rows.len() >= MAX_TABLE_ROWS {
                        // `start` cannot fail; `read` refuses the flag.
                        self.table_overflow = true;
                    } else {
                        table.rows.push(Vec::new());
                    }
                }
            }
            "thead" | "tbody" | "tfoot" => {}
            "td" | "th" => {
                self.close_cell();
                self.in_cell = true;
                self.cell_colspan = 1;
                if name == "th"
                    && let Some(table) = &mut self.table
                {
                    table.header = true;
                }
                if let Some(v) = attr(attrs, "colspan")
                    && let Ok(n) = v.parse::<u32>()
                {
                    self.cell_colspan = n.clamp(1, 256) as u16;
                }
            }
            "br" => {
                self.push_inline_text("\n");
            }
            "img" => {
                self.close_block();
                let src = attr(attrs, "src").unwrap_or("").to_string();
                let alt = attr(attrs, "alt").unwrap_or("").to_string();
                let width = attr(attrs, "width").and_then(|v| v.parse::<u32>().ok());
                let height = attr(attrs, "height").and_then(|v| v.parse::<u32>().ok());
                self.blocks.push(Block::Image {
                    src,
                    alt,
                    width,
                    height,
                });
            }
            "a" => {
                self.link = attr(attrs, "href").map(|v| v.to_string());
            }
            "b" | "strong" => {
                let mut style = self.current_style();
                style.bold = true;
                // Inline styling deeper than the crate's nesting cap is
                // ignored: the stack must not grow with the input.
                if self.style_stack.len() < crate::MAX_NESTING {
                    self.style_stack.push(style);
                }
            }
            "i" | "em" => {
                let mut style = self.current_style();
                style.italic = true;
                // Inline styling deeper than the crate's nesting cap is
                // ignored: the stack must not grow with the input.
                if self.style_stack.len() < crate::MAX_NESTING {
                    self.style_stack.push(style);
                }
            }
            "u" | "ins" => {
                let mut style = self.current_style();
                style.underline = true;
                // Inline styling deeper than the crate's nesting cap is
                // ignored: the stack must not grow with the input.
                if self.style_stack.len() < crate::MAX_NESTING {
                    self.style_stack.push(style);
                }
            }
            "code" | "tt" | "kbd" | "samp" | "var" => {
                let mut style = self.current_style();
                style.monospace = true;
                // Inline styling deeper than the crate's nesting cap is
                // ignored: the stack must not grow with the input.
                if self.style_stack.len() < crate::MAX_NESTING {
                    self.style_stack.push(style);
                }
            }
            "s" | "del" | "strike" => {
                let mut style = self.current_style();
                style.underline = true;
                // Inline styling deeper than the crate's nesting cap is
                // ignored: the stack must not grow with the input.
                if self.style_stack.len() < crate::MAX_NESTING {
                    self.style_stack.push(style);
                }
            }
            "sup" | "sub" => {
                let mut style = self.current_style();
                style.emphasis = 1;
                // Inline styling deeper than the crate's nesting cap is
                // ignored: the stack must not grow with the input.
                if self.style_stack.len() < crate::MAX_NESTING {
                    self.style_stack.push(style);
                }
            }
            _ => {}
        }
        if self_closing {
            self.end(name);
        }
    }

    fn end(&mut self, name: &str) {
        match name {
            "head" | "body" => self.in_head = false,
            "title" => self.in_title = false,
            "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                self.flush_spans();
            }
            "blockquote" => {
                self.flush_spans();
                self.in_quote = false;
            }
            "pre" => {
                self.in_pre = false;
                let text = core::mem::take(&mut self.pre_text);
                if !text.is_empty() {
                    self.blocks.push(Block::Code {
                        text,
                        language: None,
                    });
                }
            }
            "li" => {
                self.close_li();
            }
            "ul" | "ol" => {
                self.close_li();
                self.list_depth = self.list_depth.saturating_sub(1);
                if self.list_depth == 0 {
                    self.flush_list();
                }
            }
            "td" | "th" => {
                self.close_cell();
            }
            "table" => {
                self.close_cell();
                if let Some(table) = self.table.take() {
                    self.blocks.push(Block::Table {
                        header: table.header,
                        rows: table.rows,
                    });
                }
            }
            "a" => self.link = None,
            "b" | "strong" | "i" | "em" | "u" | "ins" | "code" | "tt" | "kbd" | "samp" | "var"
            | "s" | "del" | "strike" | "sup" | "sub" => {
                self.style_stack.pop();
            }
            _ => {}
        }
    }

    /// Ends the paragraph-like context: the spans become their block,
    /// as in the EPUB path.
    fn close_block(&mut self) {
        self.flush_spans();
    }

    /// Ends the paragraph, heading, quote or cell being read.
    fn flush_spans(&mut self) {
        if self.spans.is_empty() {
            self.spans = Vec::new();
            self.style_stack.clear();
            self.link = None;
            return;
        }
        let spans = core::mem::take(&mut self.spans);
        if self.in_cell {
            self.cell.extend(spans);
            self.style_stack.clear();
            self.link = None;
            return;
        }
        if self.in_li {
            // A list item's paragraphs become the item's own text.
            if let Some(list) = &mut self.list
                && let Some(item) = list.items.last_mut()
            {
                item.extend(spans);
            }
            self.style_stack.clear();
            self.link = None;
            return;
        }
        if self.in_quote {
            self.in_quote = false;
            self.blocks.push(Block::Quote { spans });
            self.style_stack.clear();
            self.link = None;
            return;
        }
        match self.heading.take() {
            Some(level) => self.blocks.push(Block::Heading { level, spans }),
            None => self.blocks.push(Block::Paragraph { spans }),
        }
        self.style_stack.clear();
        self.link = None;
    }

    /// Opens a fresh paragraph-like context.
    fn open_inline(&mut self) {
        self.spans = Vec::new();
        self.style_stack.clear();
        self.link = None;
        self.heading = None;
    }

    fn close_li(&mut self) {
        if self.in_li {
            self.flush_spans();
            self.in_li = false;
        }
    }

    fn close_cell(&mut self) {
        if !self.in_cell {
            return;
        }
        self.in_cell = false;
        if !self.spans.is_empty() {
            self.cell.extend(core::mem::take(&mut self.spans));
            self.style_stack.clear();
            self.link = None;
        }
        if self.table.is_some() {
            let cell = Cell {
                spans: core::mem::take(&mut self.cell),
                colspan: self.cell_colspan,
            };
            if let Some(table) = &mut self.table
                && let Some(row) = table.rows.last_mut()
            {
                row.push(cell);
            }
        }
    }

    fn flush_list(&mut self) {
        if let Some(list) = self.list.take()
            && !list.items.is_empty()
        {
            self.blocks.push(Block::List {
                ordered: list.ordered,
                items: list.items,
            });
        }
    }

    /// Ends the document: whatever is still open becomes its block.
    fn finish(&mut self) {
        if self.in_pre {
            self.in_pre = false;
            let text = core::mem::take(&mut self.pre_text);
            if !text.is_empty() {
                self.blocks.push(Block::Code {
                    text,
                    language: None,
                });
            }
        }
        self.close_li();
        self.flush_spans();
        if self.list_depth > 0 {
            self.list_depth = 0;
            self.flush_list();
        }
        self.close_cell();
        if let Some(table) = self.table.take() {
            self.blocks.push(Block::Table {
                header: table.header,
                rows: table.rows,
            });
        }
    }

    fn push_inline_text(&mut self, text: &str) {
        let style = self.current_style();
        let link = self.link.clone();
        if self.in_cell {
            push_capped(&mut self.cell, text, style, link);
        } else {
            push_capped(&mut self.spans, text, style, link);
        }
    }

    /// The style of the innermost open inline element.
    fn current_style(&self) -> TextStyle {
        self.style_stack.last().copied().unwrap_or(TextStyle::PLAIN)
    }

    /// One run of character data.
    fn text_chunk(&mut self, raw: &str) {
        if self.in_title {
            let trimmed = decode_entities(raw).trim().to_string();
            if self.title.is_none() && !trimmed.is_empty() {
                self.title = Some(trimmed);
            }
            return;
        }
        if self.in_head {
            return;
        }
        if self.in_pre {
            self.pre_text.push_str(&decode_entities(raw));
            return;
        }
        let decoded = decode_entities(raw);
        if decoded.is_empty() {
            return;
        }
        let style = self.current_style();
        let link = self.link.clone();
        if self.in_cell {
            push_capped(&mut self.cell, &decoded, style, link);
            return;
        }
        if decoded.trim().is_empty() && self.spans.is_empty() {
            return;
        }
        push_capped(&mut self.spans, &decoded, style, link);
    }
}

// --- Helpers ------------------------------------------------------------------

/// Whether a byte can be part of a tag name.
fn is_name_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b':' | b'_')
}

/// Whether a byte can be part of an attribute name.
fn is_attr_name_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'-' | b':' | b'_' | b'.')
}

/// Whether a byte is HTML whitespace.
fn is_html_whitespace(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0C)
}

/// Skips to just past the next '>' (or the end of the text).
fn skip_to_gt(text: &str, from: usize) -> usize {
    match text[from..].find('>') {
        Some(end) => from + end + 1,
        None => text.len(),
    }
}

/// Skips the content of a script or style element: everything until
/// its end tag, whatever it holds.
fn skip_raw_text(text: &str, pos: &mut usize, name: &str) {
    let bytes = text.as_bytes();
    let lower_name = name.as_bytes();
    let mut i = *pos;
    while i + 1 + lower_name.len() <= bytes.len() {
        if bytes[i] == b'<' && bytes[i + 1] == b'/' {
            let candidate = &bytes[i + 2..i + 2 + lower_name.len()];
            if candidate.eq_ignore_ascii_case(lower_name) {
                let mut j = i + 2 + lower_name.len();
                while j < bytes.len() && is_name_byte(bytes[j]) {
                    j += 1;
                }
                if j < bytes.len() && bytes[j] == b'>' {
                    *pos = j + 1;
                    return;
                }
            }
        }
        i += 1;
    }
    *pos = text.len();
}

/// Appends text to a span list, capped at MAX_SPANS_PER_BLOCK spans:
/// past the cap, the text joins the last span instead of being dropped.
fn push_capped(spans: &mut Vec<Span>, text: &str, style: TextStyle, link: Option<String>) {
    if spans.len() >= MAX_SPANS_PER_BLOCK
        && let Some(last) = spans.last_mut()
    {
        last.text.push_str(text);
        return;
    }
    spans.push(Span {
        text: text.to_string(),
        style,
        link,
    });
}

/// The value of an attribute, if it is there.
fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// Decodes the entities HTML text and attribute values carry: the five
/// predefined ones, the handful a book page actually uses, and numeric
/// references. An unknown reference stays literal — visible, never a
/// guess.
fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 1..];
        match after.find(';') {
            Some(semi) => match decode_entity(&after[..semi]) {
                Some(decoded) => {
                    out.push_str(&decoded);
                    rest = &after[semi + 1..];
                }
                None => {
                    // Unknown reference: the '&' stays, and the scan
                    // carries on after it.
                    out.push('&');
                    rest = after;
                }
            },
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Decodes one entity body: the name without its '&' and ';'.
fn decode_entity(name: &str) -> Option<String> {
    if let Some(digits) = name.strip_prefix('#') {
        let (radix, digits) = match digits
            .strip_prefix('x')
            .or_else(|| digits.strip_prefix('X'))
        {
            Some(rest) => (16, rest),
            None => (10, digits),
        };
        let code = u32::from_str_radix(digits, radix).ok()?;
        return core::char::from_u32(code).map(|c| c.to_string());
    }
    match name {
        "amp" => Some("&".to_string()),
        "lt" => Some("<".to_string()),
        "gt" => Some(">".to_string()),
        "quot" => Some("\"".to_string()),
        "apos" => Some("'".to_string()),
        "nbsp" => Some("\u{A0}".to_string()),
        "mdash" => Some("—".to_string()),
        "ndash" => Some("–".to_string()),
        "hellip" => Some("…".to_string()),
        "laquo" => Some("«".to_string()),
        "raquo" => Some("»".to_string()),
        "bull" => Some("•".to_string()),
        "middot" => Some("·".to_string()),
        "copy" => Some("©".to_string()),
        "reg" => Some("®".to_string()),
        "trade" => Some("™".to_string()),
        "deg" => Some("°".to_string()),
        "plusmn" => Some("±".to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Document {
        parse_html(text.as_bytes()).expect("the page must parse")
    }

    #[test]
    fn a_page_reads_its_title_and_paragraphs() {
        let doc = parse(
            "<html><head><title>Моя страница</title></head><body><p>Первый.</p><p>Второй.</p></body></html>",
        );
        assert_eq!(doc.title, "Моя страница");
        assert_eq!(doc.blocks.len(), 2);
        assert!(matches!(&doc.blocks[0], Block::Paragraph { .. }));
    }

    #[test]
    fn headings_map_their_level() {
        let doc = parse("<h2>Раздел</h2><h3>Подраздел</h3>");
        assert!(matches!(&doc.blocks[0], Block::Heading { level: 2, .. }));
        assert!(matches!(&doc.blocks[1], Block::Heading { level: 3, .. }));
    }

    #[test]
    fn unclosed_paragraphs_are_tolerated() {
        // Real pages forget the closing tag more often than they write it.
        let doc = parse("<p>Один<p>Два");
        assert_eq!(doc.blocks.len(), 2);
    }

    #[test]
    fn emphasis_survives_the_run_boundaries() {
        let doc = parse("<p>Это <b>жирный</b> и <em>курсив</em> текст.</p>");
        let Block::Paragraph { spans } = &doc.blocks[0] else {
            panic!("a paragraph");
        };
        assert_eq!(spans.len(), 5);
        assert!(spans[1].style.bold);
        assert!(spans[3].style.italic);
    }

    #[test]
    fn lists_become_list_blocks() {
        let doc = parse("<ul><li>one</li><li>two</li></ul><ol><li>a</li></ol>");
        let Block::List { ordered, items } = &doc.blocks[0] else {
            panic!("a list");
        };
        assert!(!ordered);
        assert_eq!(items.len(), 2);
        assert!(matches!(&doc.blocks[1], Block::List { ordered: true, .. }));
    }

    #[test]
    fn nested_lists_are_flattened() {
        let doc = parse("<ul><li>outer<ul><li>inner</li></ul></li></ul>");
        assert_eq!(doc.blocks.len(), 1);
        let Block::List { items, .. } = &doc.blocks[0] else {
            panic!("a list");
        };
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn tables_with_headers_and_colspan() {
        let doc = parse(
            "<table><tr><th>H</th><th>H2</th></tr><tr><td>a</td><td colspan='2'>b</td></tr></table>",
        );
        let Block::Table { header, rows } = &doc.blocks[0] else {
            panic!("a table");
        };
        assert!(header);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1][1].colspan, 2);
    }

    #[test]
    fn quotes_pre_and_rules() {
        let doc = parse("<blockquote>Цитата</blockquote><pre>fn main() {}</pre><hr>");
        assert!(matches!(&doc.blocks[0], Block::Quote { .. }));
        if let Block::Code { text, .. } = &doc.blocks[1] {
            assert_eq!(text, "fn main() {}");
        } else {
            panic!("a code block");
        }
        assert!(matches!(&doc.blocks[2], Block::HorizontalRule));
    }

    #[test]
    fn images_and_links() {
        let doc = parse(
            "<img src='pic.png' alt='Картинка' width='200'><p><a href='https://x.ru'>ссылка</a></p>",
        );
        if let Block::Image {
            src,
            alt,
            width,
            height,
        } = &doc.blocks[0]
        {
            assert_eq!(src, "pic.png");
            assert_eq!(alt, "Картинка");
            assert_eq!(*width, Some(200));
            assert_eq!(*height, None);
        } else {
            panic!("an image");
        }
        let Block::Paragraph { spans } = &doc.blocks[1] else {
            panic!("a paragraph");
        };
        assert_eq!(spans[0].link.as_deref(), Some("https://x.ru"));
    }

    #[test]
    fn entities_are_decoded() {
        let doc = parse("<p>a &amp; b &lt;c&gt; &#1071; &#x41; &foo; &#xD800;</p>");
        let Block::Paragraph { spans } = &doc.blocks[0] else {
            panic!("a paragraph");
        };
        let text: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(text, "a & b <c> Я A &foo; &#xD800;");
    }

    #[test]
    fn line_breaks_become_newlines() {
        let doc = parse("<p>раз<br/>два</p>");
        let Block::Paragraph { spans } = &doc.blocks[0] else {
            panic!("a paragraph");
        };
        let text: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(text, "раз\nдва");
    }

    #[test]
    fn script_and_style_contents_are_never_markup() {
        let doc =
            parse("<script>var a = \"<p>x</p>\";</script><style>p{color:red}</style><p>real</p>");
        assert_eq!(doc.blocks.len(), 1);
    }

    #[test]
    fn comments_and_doctypes_are_skipped() {
        let doc = parse("<!DOCTYPE html><!-- comment <p> --><p>text</p>");
        assert_eq!(doc.blocks.len(), 1);
    }

    #[test]
    fn a_windows_1251_page_is_decoded() {
        let mut bytes: Vec<u8> =
            b"<html><head><meta charset=\"windows-1251\"></head><body><p>".to_vec();
        // "Привет" in windows-1251.
        bytes.extend([0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2]);
        bytes.extend(b"</p></body></html>");
        let doc = parse_html(&bytes).expect("the page must parse");
        let Block::Paragraph { spans } = &doc.blocks[0] else {
            panic!("a paragraph");
        };
        let text: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(text, "Привет");
    }

    #[test]
    fn inline_styling_deeper_than_the_nesting_cap_is_ignored() {
        let mut page = String::from("<p>");
        for _ in 0..(crate::MAX_NESTING + 100) {
            page.push_str("<b>");
        }
        page.push('x');
        for _ in 0..(crate::MAX_NESTING + 100) {
            page.push_str("</b>");
        }
        page.push_str("</p>");
        let doc = parse_html(page.as_bytes()).expect("the page must parse");
        assert_eq!(doc.blocks.len(), 1);
    }

    #[test]
    fn a_table_past_the_row_cap_is_refused() {
        let mut page = String::from("<table><tr>");
        for _ in 0..MAX_TABLE_ROWS {
            page.push_str("<tr>");
        }
        page.push_str("</tr></table>");
        let err = parse_html(page.as_bytes()).unwrap_err();
        assert!(
            matches!(err, ParseError::LimitExceeded { .. }),
            "got {err:?}"
        );
    }

    #[test]
    fn an_oversized_page_is_refused_rather_than_read() {
        let mut page = Vec::with_capacity(crate::MAX_INPUT + 1);
        page.extend_from_slice(b"<p>x");
        while page.len() <= crate::MAX_INPUT {
            page.push(b'a');
        }
        let err = parse_html(&page).unwrap_err();
        assert!(
            matches!(err, ParseError::LimitExceeded { .. }),
            "got {err:?}"
        );
    }

    #[test]
    fn invalid_utf8_without_a_declaration_is_refused() {
        // "<p>" + a lone 0xFF + "</p>": not valid UTF-8, not declared.
        let err = parse_html(b"<p>\xFF</p>").unwrap_err();
        assert!(matches!(err, ParseError::InvalidFormat(_)), "got {err:?}");
    }

    #[test]
    fn a_huge_run_merges_text_instead_of_dropping_it() {
        let mut page = String::from("<p>");
        for _ in 0..(MAX_SPANS_PER_BLOCK + 50) {
            page.push_str("<b>x</b>");
        }
        page.push_str("</p>");
        let doc = parse(&page);
        let Block::Paragraph { spans } = &doc.blocks[0] else {
            panic!("a paragraph");
        };
        assert_eq!(spans.len(), MAX_SPANS_PER_BLOCK);
        assert_eq!(spans.last().unwrap().text.len(), 51);
    }
}
