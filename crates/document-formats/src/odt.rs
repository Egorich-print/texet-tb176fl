//! The ODT reading pipeline: ZIP, then content.xml, then a Document.
//!
//! ODT is what LibreOffice and OpenOffice Writer write: a ZIP whose text
//! lives in content.xml. It reuses the same two halves as the DOCX path —
//! a bounded ZIP reader and an XML pull-parser — so the format costs little
//! to add, and it is the format the project's own notes are written in.
//!
//! # Scope (deliberately minimal, stated honestly)
//!
//! * content.xml gives paragraphs, headings, lists, tables and emphasis;
//! * meta.xml gives the title, the author and the language;
//! * everything else is ignored.
//!
//! **Not** supported, yet: styles.xml is never read, so a paragraph style
//! matters only when its *name* says something (a Heading_N style, a Bold
//! span); images, footnotes, links, tracked changes and the legacy binary
//! formats are out. Nested lists are flattened into the outer list. A list
//! is called ordered only when its style name says so — ODF stores the
//! real numbering in styles.xml, which is not read. A `text:s` element
//! (a run of spaces) is ignored: the spaces it stands for are lost.
//!
//! # The limits
//!
//! Everything untrusted is bounded, exactly as in the other parsers: the
//! input size, the size of each inflated part, the number of blocks, and
//! the spans of a single block.
//!
//! Elements are matched by their **prefixed names** (`text:p`,
//! `table:table`), as every ODF writer emits them; a package that renames
//! the prefixes would read as an empty document, not as an error. Flat
//! (`fodt`) packages are not accepted: the reader starts from a ZIP.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use texet_document_core::{Block, Cell, Document, ParseError, Span, TextStyle};

use crate::epub::xml::{Event, XmlParser};
use crate::epub::zipfile::ZipArchive;

/// The largest content.xml may be when inflated.
pub const MAX_CONTENT_SIZE: usize = 8 * 1024 * 1024;

/// The largest meta.xml may be when inflated.
pub const MAX_META_SIZE: usize = 256 * 1024;

/// The largest number of spans one paragraph or table cell may hold.
///
/// Past this, further text joins the last span instead of being dropped:
/// the cap protects the allocation, not the prose.
const MAX_SPANS_PER_BLOCK: usize = 16 * 1024;

/// Parses an ODT container into a Document.
pub fn parse_odt(input: &[u8]) -> Result<Document, ParseError> {
    let archive =
        ZipArchive::parse(input).map_err(|e| ParseError::InvalidFormat(format!("odt zip: {e}")))?;

    let Some(entry) = archive.by_name("content.xml") else {
        return Err(ParseError::InvalidFormat("odt has no content.xml".into()));
    };
    let body = read_item(&archive, entry, MAX_CONTENT_SIZE)?;

    let mut doc = Document::new();
    if let Some(meta) = archive.by_name("meta.xml") {
        let bytes = read_item(&archive, meta, MAX_META_SIZE)?;
        // The metadata is a nicety: a document whose metadata cannot be
        // read is still a document.
        if let Ok(m) = parse_meta(&bytes) {
            if let Some(title) = m.title {
                doc.title = title;
            }
            doc.author = m.author;
            doc.language = m.language;
        }
    }

    let mut reader = BodyReader::default();
    reader.read(&body)?;
    doc.blocks = reader.blocks;
    Ok(doc)
}

/// Reads one part of the package.
fn read_item(
    archive: &ZipArchive<'_>,
    entry: &crate::epub::zipfile::Entry,
    ceiling: usize,
) -> Result<Vec<u8>, ParseError> {
    archive
        .read(entry, ceiling)
        .map_err(|e| ParseError::InvalidFormat(format!("odt part: {e}")))
}

// --- meta.xml ----------------------------------------------------------------

/// What meta.xml said about the document.
#[derive(Debug, Default)]
struct Meta {
    title: Option<String>,
    author: Option<String>,
    language: Option<String>,
}

/// Parses meta.xml: the Dublin Core title, creator and language.
fn parse_meta(bytes: &[u8]) -> Result<Meta, ParseError> {
    let mut meta = Meta::default();
    let mut current: Option<&'static str> = None;
    let mut p = XmlParser::new(bytes);
    while let Some(ev) = p.next_event().map_err(xml_err)? {
        match ev {
            Event::Start { name, .. } => {
                current = match name.as_str() {
                    "dc:title" => Some("title"),
                    "dc:creator" => Some("author"),
                    "dc:language" => Some("language"),
                    _ => None,
                };
            }
            Event::Text(text) => {
                let Some(field) = current else { continue };
                let text = text.trim();
                if text.is_empty() {
                    continue;
                }
                match field {
                    "title" => {
                        if meta.title.is_none() {
                            meta.title = Some(text.to_string());
                        }
                    }
                    "author" => {
                        if meta.author.is_none() {
                            meta.author = Some(text.to_string());
                        }
                    }
                    _ => {
                        if meta.language.is_none() {
                            meta.language = Some(text.to_string());
                        }
                    }
                }
            }
            Event::End { .. } => current = None,
            Event::Empty { .. } => {}
        }
    }
    Ok(meta)
}

// --- content.xml -------------------------------------------------------------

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

/// The walk over content.xml.
#[derive(Debug, Default)]
struct BodyReader {
    blocks: Vec<Block>,
    /// The spans of the paragraph or heading being read.
    spans: Vec<Span>,
    /// Inline styles, innermost last; empty means plain text.
    style_stack: Vec<TextStyle>,
    /// The heading level of the element being read, if it is a heading.
    heading: Option<u8>,
    /// How many text:list elements are open; 0 means no list.
    list_depth: usize,
    /// The outermost open list.
    list: Option<ListState>,
    /// Whether a list item is open.
    in_list_item: bool,
    /// The table being read, if any.
    table: Option<TableState>,
    /// The spans of the cell being read.
    cell: Vec<Span>,
    /// Whether a table cell is open.
    in_cell: bool,
    /// The colspan of the cell being read.
    cell_colspan: u16,
}

impl BodyReader {
    fn read(&mut self, input: &[u8]) -> Result<(), ParseError> {
        let mut p = XmlParser::new(input);
        while let Some(ev) = p.next_event().map_err(xml_err)? {
            match ev {
                Event::Start { name, attrs } => self.start(&name, &attrs),
                Event::End { name } => self.end(&name),
                Event::Text(text) => self.text(&text),
                Event::Empty { name, attrs } => {
                    self.start(&name, &attrs);
                    self.end(&name);
                }
            }
            if self.blocks.len() > crate::MAX_BLOCKS {
                return Err(ParseError::LimitExceeded {
                    what: "blocks",
                    limit: crate::MAX_BLOCKS as u64,
                });
            }
        }
        // A document that ends mid-list still has that list.
        self.flush_list();
        Ok(())
    }

    fn start(&mut self, name: &str, attrs: &[(String, String)]) {
        match name {
            "text:p" => {
                self.spans = Vec::new();
                self.style_stack.clear();
                // A paragraph whose *style name* says Heading_N is a
                // heading, exactly as a text:h is: styles.xml is not
                // read, so the name is the only evidence there is.
                self.heading =
                    attr(attrs, "text:style-name").and_then(heading_level_from_style_name);
            }
            "text:h" => {
                self.spans = Vec::new();
                self.style_stack.clear();
                self.heading = Some(heading_level(attrs));
            }
            "text:span" | "text:strong" => {
                // text:strong is bold by definition; text:span is bold,
                // italic, underlined or monospace only when its style name
                // says so.
                let mut style = self.current_style();
                if name == "text:strong" {
                    style.bold = true;
                } else if let Some(s) = attr(attrs, "text:style-name") {
                    apply_style_name(&mut style, s);
                }
                self.style_stack.push(style);
            }
            "text:emphasis" => {
                let mut style = self.current_style();
                style.italic = true;
                self.style_stack.push(style);
            }
            "text:line-break" => {
                self.push_text("\n", self.current_style());
            }
            "text:tab" => {
                self.push_text("\t", self.current_style());
            }
            "text:list" => {
                self.list_depth += 1;
                if self.list_depth == 1 {
                    let ordered = attr(attrs, "text:list-style-name").is_some_and(looks_numbered);
                    self.list = Some(ListState {
                        ordered,
                        items: Vec::new(),
                    });
                }
            }
            "text:list-item" => {
                self.in_list_item = true;
                if let Some(list) = &mut self.list {
                    list.items.push(Vec::new());
                }
            }
            "table:table" => {
                self.table = Some(TableState::default());
            }
            "table:table-row" => {
                if let Some(table) = &mut self.table {
                    table.rows.push(Vec::new());
                }
            }
            "table:table-cell" | "table:table-header-cell" => {
                self.cell = Vec::new();
                self.cell_colspan = 1;
                self.in_cell = true;
                if name == "table:table-header-cell"
                    && let Some(table) = &mut self.table
                {
                    table.header = true;
                }
                if let Some(v) = attr(attrs, "table:number-columns-spanned")
                    && let Ok(n) = v.parse::<u32>()
                {
                    self.cell_colspan = n.clamp(1, 256) as u16;
                }
            }
            _ => {}
        }
    }

    fn end(&mut self, name: &str) {
        match name {
            "text:p" | "text:h" => self.flush_paragraph(),
            "text:span" | "text:strong" | "text:emphasis" => {
                self.style_stack.pop();
            }
            "text:list" => {
                self.list_depth = self.list_depth.saturating_sub(1);
                if self.list_depth == 0 {
                    self.flush_list();
                }
            }
            "text:list-item" => {
                self.in_list_item = false;
            }
            "table:table-cell" | "table:table-header-cell" => {
                if self.in_cell {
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
                self.in_cell = false;
            }
            "table:table" => {
                if let Some(table) = self.table.take() {
                    self.blocks.push(Block::Table {
                        header: table.header,
                        rows: table.rows,
                    });
                }
            }
            _ => {}
        }
    }

    /// Ends the paragraph or heading being read.
    fn flush_paragraph(&mut self) {
        if self.spans.is_empty() {
            return;
        }
        let spans = core::mem::take(&mut self.spans);
        if self.in_list_item {
            // A list item's paragraphs become the item's own text.
            if let Some(list) = &mut self.list
                && let Some(item) = list.items.last_mut()
            {
                item.extend(spans);
            }
            return;
        }
        match self.heading.take() {
            Some(level) => self.blocks.push(Block::Heading { level, spans }),
            None => self.blocks.push(Block::Paragraph { spans }),
        }
    }

    /// Emits the open list, if it produced anything.
    fn flush_list(&mut self) {
        self.in_list_item = false;
        if let Some(list) = self.list.take()
            && !list.items.is_empty()
        {
            self.blocks.push(Block::List {
                ordered: list.ordered,
                items: list.items,
            });
        }
    }

    fn text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let target_is_empty = if self.in_cell {
            self.cell.is_empty()
        } else {
            self.spans.is_empty()
        };
        if target_is_empty && text.chars().all(|c| c.is_whitespace()) {
            return;
        }
        self.push_text(text, self.current_style());
    }

    /// The style of the innermost open inline element.
    fn current_style(&self) -> TextStyle {
        self.style_stack.last().copied().unwrap_or(TextStyle::PLAIN)
    }

    fn push_text(&mut self, text: &str, style: TextStyle) {
        if self.in_cell {
            push_capped(&mut self.cell, text, style);
        } else {
            push_capped(&mut self.spans, text, style);
        }
    }
}

// --- Helpers ------------------------------------------------------------------

/// Appends text to a span list, capped at MAX_SPANS_PER_BLOCK spans: past
/// the cap, the text joins the last span instead of being dropped.
fn push_capped(spans: &mut Vec<Span>, text: &str, style: TextStyle) {
    if spans.len() >= MAX_SPANS_PER_BLOCK
        && let Some(last) = spans.last_mut()
    {
        last.text.push_str(text);
        return;
    }
    spans.push(Span {
        text: text.to_string(),
        style,
        link: None,
    });
}

/// The value of an attribute, if it is there.
fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// Turns an XML error into a parse error.
fn xml_err(e: crate::epub::xml::XmlError) -> ParseError {
    ParseError::InvalidFormat(format!("odt xml: {e}"))
}

/// The heading level of a text:h: its text:outline-level, or the number
/// carried by a Heading_N style name, or 1.
fn heading_level(attrs: &[(String, String)]) -> u8 {
    if let Some(v) = attr(attrs, "text:outline-level")
        && let Ok(n) = v.parse::<u32>()
    {
        return n.clamp(1, 9) as u8;
    }
    attr(attrs, "text:style-name")
        .and_then(heading_level_from_style_name)
        .unwrap_or(1)
}

/// The level a `Heading_N` style name carries, if the name is one.
fn heading_level_from_style_name(name: &str) -> Option<u8> {
    let lower = name.to_ascii_lowercase();
    if !lower.starts_with("heading") {
        return None;
    }
    if let Some(digit) = lower.chars().rev().find(|c| c.is_ascii_digit()) {
        let n = digit as u8 - b'0';
        if (1..=9).contains(&n) {
            return Some(n);
        }
    }
    Some(1)
}

/// Applies what a style *name* says about a span. ODF keeps the real
/// styling in styles.xml, which this v1 does not read; the names of the
/// default styles are the only thing the name can honestly say.
fn apply_style_name(style: &mut TextStyle, name: &str) {
    let lower = name.to_ascii_lowercase();
    if lower.contains("bold") || lower.contains("strong") {
        style.bold = true;
    }
    if lower.contains("italic") {
        style.italic = true;
    }
    if lower.contains("underline") {
        style.underline = true;
    }
    if lower.contains("emphasis") {
        style.emphasis = 1;
    }
    if lower.contains("monospace") || lower.contains("courier") || lower.contains("fixed") {
        style.monospace = true;
    }
}

/// Whether a list style name says the list is numbered. ODF keeps the real
/// numbering in styles.xml, which this v1 does not read, so the name is
/// the only evidence there is.
fn looks_numbered(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("number") || lower.contains("numeric") || lower.contains("nummer")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds an ODT package around a content.xml body.
    fn odt(body: &str) -> Vec<u8> {
        let content = format!(
            "<?xml version='1.0' encoding='UTF-8'?><office:document-content xmlns:office='urn:oasis:names:tc:opendocument:xmlns:office:1.0' xmlns:text='urn:oasis:names:tc:opendocument:xmlns:text:1.0' xmlns:table='urn:oasis:names:tc:opendocument:xmlns:table:1.0'><office:body><office:text>{body}</office:text></office:body></office:document-content>",
            body = body
        );
        crate::epub::reader::tests::build_zip(&[
            ("mimetype", b"application/vnd.oasis.opendocument.text"),
            ("content.xml", content.as_bytes()),
        ])
    }

    #[test]
    fn paragraphs_and_headings_are_read() {
        let bytes =
            odt("<text:h text:outline-level='2'>Chapter</text:h><text:p>First paragraph.</text:p>");
        let doc = parse_odt(&bytes).expect("an ODT must parse");
        assert_eq!(doc.blocks.len(), 2);
        assert!(matches!(&doc.blocks[0], Block::Heading { level: 2, .. }));
        assert!(matches!(&doc.blocks[1], Block::Paragraph { .. }));
    }

    #[test]
    fn a_heading_style_name_gives_the_level() {
        let bytes = odt("<text:h text:style-name='Heading_20_3'>Title</text:h>");
        let doc = parse_odt(&bytes).expect("an ODT must parse");
        assert!(matches!(&doc.blocks[0], Block::Heading { level: 3, .. }));
    }

    #[test]
    fn emphasis_survives_the_span_boundaries() {
        let bytes = odt(
            "<text:p><text:strong>bold</text:strong> and <text:span text:style-name='Emphasis'>emph</text:span></text:p>",
        );
        let doc = parse_odt(&bytes).expect("an ODT must parse");
        let Block::Paragraph { spans } = &doc.blocks[0] else {
            panic!("a paragraph");
        };
        assert!(spans.iter().any(|s| s.style.bold), "bold");
        assert!(spans.iter().any(|s| s.style.emphasis == 1), "emphasis");
    }

    #[test]
    fn lists_become_list_blocks() {
        let bytes = odt(
            "<text:list text:list-style-name='BulletList'><text:list-item><text:p>one</text:p></text:list-item><text:list-item><text:p>two</text:p></text:list-item></text:list>",
        );
        let doc = parse_odt(&bytes).expect("an ODT must parse");
        let Block::List { ordered, items } = &doc.blocks[0] else {
            panic!("a list");
        };
        assert!(!ordered);
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn a_numbered_style_name_makes_an_ordered_list() {
        let bytes = odt(
            "<text:list text:list-style-name='Numbered_20_List'><text:list-item><text:p>step</text:p></text:list-item></text:list>",
        );
        let doc = parse_odt(&bytes).expect("an ODT must parse");
        assert!(matches!(&doc.blocks[0], Block::List { ordered: true, .. }));
    }

    #[test]
    fn nested_lists_are_flattened() {
        let bytes = odt(
            "<text:list><text:list-item><text:p>outer</text:p><text:list><text:list-item><text:p>inner</text:p></text:list-item></text:list></text:list-item></text:list>",
        );
        let doc = parse_odt(&bytes).expect("an ODT must parse");
        assert_eq!(doc.blocks.len(), 1);
        let Block::List { items, .. } = &doc.blocks[0] else {
            panic!("a list");
        };
        assert_eq!(items.len(), 2);
    }

    #[test]
    fn tables_become_table_blocks() {
        let bytes = odt(concat!(
            "<table:table>",
            "<table:table-row><table:table-header-cell><text:p>H</text:p></table:table-header-cell></table:table-row>",
            "<table:table-row><table:table-cell><text:p>a</text:p></table:table-cell><table:table-cell table:number-columns-spanned='2'><text:p>b</text:p></table:table-cell></table:table-row>",
            "</table:table>",
        ));
        let doc = parse_odt(&bytes).expect("an ODT must parse");
        let Block::Table { header, rows } = &doc.blocks[0] else {
            panic!("a table");
        };
        assert!(header, "a header cell marks the table");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1][1].colspan, 2);
    }

    #[test]
    fn meta_sets_the_title_author_and_language() {
        let bytes = crate::epub::reader::tests::build_zip(&[
            ("mimetype", b"application/vnd.oasis.opendocument.text"),
            (
                "content.xml",
                b"<office:document-content><office:body><office:text><text:p>x</text:p></office:text></office:body></office:document-content>",
            ),
            (
                "meta.xml",
                b"<office:document-meta><meta:header><dc:title>My Book</dc:title><dc:creator>A. Writer</dc:creator><dc:language>en-US</dc:language></meta:header></office:document-meta>",
            ),
        ]);
        let doc = parse_odt(&bytes).expect("an ODT must parse");
        assert_eq!(doc.title, "My Book");
        assert_eq!(doc.author.as_deref(), Some("A. Writer"));
        assert_eq!(doc.language.as_deref(), Some("en-US"));
    }

    #[test]
    fn a_zip_without_content_xml_is_rejected() {
        let bytes = crate::epub::reader::tests::build_zip(&[("mimetype", b"x")]);
        let err = parse_odt(&bytes).unwrap_err();
        assert!(matches!(err, ParseError::InvalidFormat(_)), "got {err:?}");
    }

    #[test]
    fn empty_paragraphs_are_skipped() {
        let bytes = odt("<text:p/><text:p>real</text:p>");
        let doc = parse_odt(&bytes).expect("an ODT must parse");
        assert_eq!(doc.blocks.len(), 1);
    }

    #[test]
    fn a_huge_paragraph_merges_text_instead_of_dropping_it() {
        let mut body = String::from("<text:p>");
        for _ in 0..(MAX_SPANS_PER_BLOCK + 50) {
            body.push_str("<text:span>x</text:span>");
        }
        body.push_str("</text:p>");
        let bytes = odt(&body);
        let doc = parse_odt(&bytes).expect("an ODT must parse");
        let Block::Paragraph { spans } = &doc.blocks[0] else {
            panic!("a paragraph");
        };
        assert_eq!(spans.len(), MAX_SPANS_PER_BLOCK);
        assert_eq!(spans.last().unwrap().text.len(), 51);
    }

    #[test]
    fn a_paragraph_with_a_heading_style_name_is_a_heading() {
        let bytes = odt("<text:p text:style-name='Heading_20_2'>Sub</text:p>");
        let doc = parse_odt(&bytes).expect("an ODT must parse");
        assert!(matches!(&doc.blocks[0], Block::Heading { level: 2, .. }));
    }

    /// The fixture: a real ODF package, built by
    /// `tools/make-odt-fixture.py` and checked against LibreOffice —
    /// the same kind of archive a word processor writes, not one the
    /// project invented.
    fn fixture() -> Vec<u8> {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/sample.odt"
        );
        std::fs::read(path).expect("the fixture must exist")
    }

    fn parse_fixture() -> Document {
        parse_odt(&fixture()).expect("the fixture must parse")
    }

    #[test]
    fn the_fixture_reads_as_a_document() {
        let doc = parse_fixture();
        assert_eq!(doc.title, "Пример ODT");
        assert_eq!(doc.author.as_deref(), Some("TeXet TB-176FL fixtures"));
        assert_eq!(doc.language.as_deref(), Some("ru-RU"));
        assert!(doc.blocks.len() >= 8, "got {}", doc.blocks.len());
    }

    #[test]
    fn the_fixture_headings_are_headings() {
        let doc = parse_fixture();
        assert!(
            matches!(&doc.blocks[0], Block::Heading { level: 1, .. }),
            "the text:h is a heading"
        );
        assert!(
            doc.blocks
                .iter()
                .any(|b| matches!(b, Block::Heading { level: 2, .. })),
            "a Heading_20_2 style name on a text:p is a heading"
        );
    }

    #[test]
    fn the_fixture_keeps_the_spaces_between_the_runs() {
        let doc = parse_fixture();
        let para = doc
            .blocks
            .iter()
            .find_map(|b| match b {
                Block::Paragraph { spans } => Some(spans),
                _ => None,
            })
            .expect("a paragraph");
        // "Это " + bold "жирный" + " и " + italic "курсив" + " в одном абзаце."
        let texts: Vec<&str> = para.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts.len(), 5, "got {texts:?}");
        assert_eq!(texts[0], "Это ");
        assert!(para[1].style.bold);
        assert_eq!(texts[2], " и ");
        assert!(para[3].style.italic);
        assert_eq!(texts[4], " в одном абзаце.");
    }

    #[test]
    fn the_fixture_lists_and_table() {
        let doc = parse_fixture();
        let lists: Vec<&Block> = doc
            .blocks
            .iter()
            .filter(|b| matches!(b, Block::List { .. }))
            .collect();
        assert_eq!(lists.len(), 2);
        assert!(
            !matches!(lists[0], Block::List { ordered: true, .. }),
            "the BulletList is not ordered"
        );
        assert!(
            matches!(lists[1], Block::List { ordered: true, .. }),
            "the NumberedList is ordered"
        );
        if let Block::Table { header, rows } = doc
            .blocks
            .iter()
            .find(|b| matches!(b, Block::Table { .. }))
            .expect("a table")
        {
            assert!(!header);
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0].len(), 2);
        } else {
            unreachable!("a table");
        }
    }
}
