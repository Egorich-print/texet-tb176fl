//! The DOCX reading pipeline: ZIP → `word/document.xml` → [`Document`].
//!
//! DOCX is what Word writes: a ZIP holding an OOXML package. The project
//! already had both halves — a bounded ZIP reader (from the EPUB path) and
//! a pull-parser over XML — so this format costs little to add, and it is
//! the one that brings the documents the project's audience actually has.
//!
//! # Scope (deliberately minimal, stated honestly)
//!
//! * `word/document.xml` → paragraphs, headings, lists, tables and
//!   emphasis;
//! * `word/styles.xml` → the heading levels, resolved by style id;
//! * `word/numbering.xml` → whether a list is bullets or numbers;
//! * `docProps/core.xml` → the title and the author;
//! * everything else — headers, footers, images, comments, footnotes,
//!   tracked changes — is ignored.
//!
//! **Not** supported: tracked changes (`w:ins`/`w:del`), text boxes,
//! equations, and the old binary `.doc` format, which is a different
//! format entirely and is not a ZIP.
//!
//! # The limits
//!
//! Everything untrusted is bounded, exactly as in the other parsers: the
//! input size, the size of each inflated part, the number of blocks, and
//! the number of styles and numbering definitions.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use texet_document_core::{Block, Cell, Document, ParseError, Span, TextStyle};

use crate::epub::xml::{Event, XmlParser};
use crate::epub::zipfile::ZipArchive;

/// The largest `word/document.xml` may be when inflated.
pub const MAX_ITEM_SIZE: usize = 4 * 1024 * 1024;

/// The largest `word/styles.xml` may be when inflated.
pub const MAX_STYLES_SIZE: usize = 1024 * 1024;

/// The largest `word/numbering.xml` may be when inflated.
pub const MAX_NUMBERING_SIZE: usize = 1024 * 1024;

/// The largest `docProps/core.xml` may be when inflated.
pub const MAX_PROPERTIES_SIZE: usize = 256 * 1024;

/// How many styles the style table may hold.
const MAX_STYLES: usize = 4096;

/// How many numbering definitions the numbering table may hold.
const MAX_NUMBERING: usize = 4096;

/// Parses a DOCX container into a [`Document`].
pub fn parse_docx(input: &[u8]) -> Result<Document, ParseError> {
    let archive = ZipArchive::parse(input)
        .map_err(|e| ParseError::InvalidFormat(format!("docx zip: {e}")))?;

    // The style table and the numbering table are optional: a document
    // without them still reads, it just has no resolved headings and its
    // lists are all assumed to be numbered.
    let styles = match archive.by_name("word/styles.xml") {
        Some(entry) => {
            let bytes = read_item(&archive, entry, MAX_STYLES_SIZE)?;
            parse_styles(&bytes)?
        }
        None => Styles::default(),
    };
    let numbering = match archive.by_name("word/numbering.xml") {
        Some(entry) => {
            let bytes = read_item(&archive, entry, MAX_NUMBERING_SIZE)?;
            parse_numbering(&bytes)?
        }
        None => Numbering::default(),
    };

    let Some(entry) = archive.by_name("word/document.xml") else {
        return Err(ParseError::InvalidFormat(
            "docx has no word/document.xml".into(),
        ));
    };
    let body = read_item(&archive, entry, MAX_ITEM_SIZE)?;

    let mut doc = Document::new();
    if let Some(entry) = archive.by_name("docProps/core.xml") {
        let bytes = read_item(&archive, entry, MAX_PROPERTIES_SIZE)?;
        // The properties are a nicety: a document whose properties cannot
        // be read is still a document.
        if let Ok(props) = parse_properties(&bytes) {
            doc.title = props.title;
            doc.author = props.author;
            doc.language = props.language;
        }
    }

    let mut reader = BodyReader {
        styles,
        numbering,
        blocks: Vec::new(),
        spans: Vec::new(),
        style: TextStyle::PLAIN,
        in_rpr: false,
        in_text: false,
        para_style: None,
        para_outline: None,
        para_number: None,
        list: None,
        table: None,
        row: Vec::new(),
        cell: Vec::new(),
        in_cell: false,
    };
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
        .map_err(|e| ParseError::InvalidFormat(format!("docx part: {e}")))
}

// --- The style table --------------------------------------------------------

/// What is known about one paragraph style.
#[derive(Debug, Default, Clone)]
struct StyleInfo {
    /// The style's name, as Word writes it (`heading 1`).
    name: String,
    /// The outline level: `0` is the top heading.
    outline: Option<u8>,
}

/// The style table: a style id → what is known about it.
#[derive(Debug, Default)]
struct Styles {
    entries: Vec<(String, StyleInfo)>,
}

impl Styles {
    fn get(&self, id: &str) -> Option<&StyleInfo> {
        self.entries
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(id))
            .map(|(_, info)| info)
    }
}

/// Parses `word/styles.xml` into the style table.
///
/// Only two things are read: the style's **name** and its **outline
/// level** (`w:outlineLvl`), which is what makes a paragraph a heading.
/// The name matters because Word's own heading styles are named
/// `heading 1`, `heading 2` and so on — and in Russian Word, `Заголовок 1`.
fn parse_styles(input: &[u8]) -> Result<Styles, ParseError> {
    let mut p = XmlParser::new(input);
    let mut styles = Styles::default();
    let mut current_id: Option<String> = None;
    let mut current = StyleInfo::default();
    let mut in_style = false;

    while let Some(ev) = p.next_event().map_err(xml_err)? {
        match ev {
            Event::Start { name, attrs } => match name.as_str() {
                "w:style" => {
                    if styles.entries.len() >= MAX_STYLES {
                        break;
                    }
                    in_style = true;
                    current_id = attr(&attrs, "w:styleId").map(|s| s.to_string());
                    current = StyleInfo::default();
                }
                "w:name" if in_style => {
                    if let Some(value) = attr(&attrs, "w:val") {
                        current.name = value.to_string();
                    }
                }
                "w:outlineLvl" if in_style => {
                    if let Some(value) = attr(&attrs, "w:val")
                        && let Ok(level) = value.parse::<u8>()
                    {
                        current.outline = Some(level);
                    }
                }
                _ => {}
            },
            Event::End { name } => {
                if name == "w:style" && in_style {
                    if let Some(id) = current_id.take() {
                        styles.entries.push((id, core::mem::take(&mut current)));
                    }
                    in_style = false;
                }
            }
            Event::Empty { name, attrs } => {
                if in_style
                    && name == "w:outlineLvl"
                    && let Some(value) = attr(&attrs, "w:val")
                    && let Ok(level) = value.parse::<u8>()
                {
                    current.outline = Some(level);
                }
            }
            Event::Text(_) => {}
        }
    }
    Ok(styles)
}

// --- The numbering table ----------------------------------------------------

/// One numbering definition: the format of each of its levels.
#[derive(Debug, Default, Clone)]
struct NumberingLevel {
    /// Whether the level is numbered (`decimal`) or a bullet.
    ordered: bool,
}

/// The numbering table: a numbering id → its levels.
#[derive(Debug, Default)]
struct Numbering {
    /// The abstract definitions, by abstract id.
    abstracts: Vec<(String, Vec<NumberingLevel>)>,
    /// The numbering instances, by numbering id → abstract id.
    instances: Vec<(String, String)>,
}

impl Numbering {
    /// Whether the list at `num_id`/`level` is numbered or a bullet.
    ///
    /// An unknown numbering is assumed to be numbered — the common case —
    /// rather than refused: a document with an exotic numbering is still
    /// readable, and the difference is a bullet instead of a number.
    fn is_ordered(&self, num_id: &str, level: u8) -> bool {
        let Some((_, abstract_id)) = self
            .instances
            .iter()
            .find(|(id, _)| id.eq_ignore_ascii_case(num_id))
        else {
            return true;
        };
        let Some((_, levels)) = self
            .abstracts
            .iter()
            .find(|(id, _)| id.eq_ignore_ascii_case(abstract_id))
        else {
            return true;
        };
        levels
            .get(level as usize)
            .map(|l| l.ordered)
            .unwrap_or(true)
    }
}

/// Parses `word/numbering.xml`.
///
/// Word describes a list twice: an *abstract* definition (the levels and
/// their formats) and a *numbering instance* that points at one. Only the
/// format matters here — `bullet` or anything else.
fn parse_numbering(input: &[u8]) -> Result<Numbering, ParseError> {
    let mut p = XmlParser::new(input);
    let mut numbering = Numbering::default();
    let mut abstract_id: Option<String> = None;
    let mut levels: Vec<NumberingLevel> = Vec::new();
    let mut in_abstract = false;
    let mut level_index: usize = 0;
    let mut instance_id: Option<String> = None;
    let mut instance_abstract: Option<String> = None;
    let mut in_num = false;

    while let Some(ev) = p.next_event().map_err(xml_err)? {
        match ev {
            Event::Start { name, attrs } => match name.as_str() {
                "w:abstractNum" => {
                    if numbering.abstracts.len() >= MAX_NUMBERING {
                        break;
                    }
                    in_abstract = true;
                    abstract_id = attr(&attrs, "w:abstractNumId").map(|s| s.to_string());
                    levels = Vec::new();
                    level_index = 0;
                }
                "w:lvl" if in_abstract => {
                    if let Some(value) = attr(&attrs, "w:ilvl")
                        && let Ok(index) = value.parse::<usize>()
                    {
                        level_index = index;
                    }
                    while levels.len() <= level_index {
                        levels.push(NumberingLevel::default());
                    }
                }
                "w:numFmt" if in_abstract => {
                    if let Some(value) = attr(&attrs, "w:val") {
                        while levels.len() <= level_index {
                            levels.push(NumberingLevel::default());
                        }
                        levels[level_index].ordered = !value.eq_ignore_ascii_case("bullet");
                    }
                }
                "w:num" => {
                    if numbering.instances.len() >= MAX_NUMBERING {
                        break;
                    }
                    in_num = true;
                    instance_id = attr(&attrs, "w:numId").map(|s| s.to_string());
                    instance_abstract = None;
                }
                "w:abstractNumId" if in_num => {
                    if let Some(value) = attr(&attrs, "w:val") {
                        instance_abstract = Some(value.to_string());
                    }
                }
                _ => {}
            },
            Event::End { name } => match name.as_str() {
                "w:abstractNum" => {
                    if in_abstract && let Some(id) = abstract_id.take() {
                        numbering.abstracts.push((id, core::mem::take(&mut levels)));
                    }
                    in_abstract = false;
                }
                "w:num" => {
                    if in_num
                        && let (Some(id), Some(abstract_id)) =
                            (instance_id.take(), instance_abstract.take())
                    {
                        numbering.instances.push((id, abstract_id));
                    }
                    in_num = false;
                }
                _ => {}
            },
            Event::Empty { name, attrs } => {
                // Both of these are written as empty elements.
                if name == "w:numFmt"
                    && in_abstract
                    && let Some(value) = attr(&attrs, "w:val")
                {
                    while levels.len() <= level_index {
                        levels.push(NumberingLevel::default());
                    }
                    levels[level_index].ordered = !value.eq_ignore_ascii_case("bullet");
                }
                if name == "w:abstractNumId"
                    && in_num
                    && let Some(value) = attr(&attrs, "w:val")
                {
                    instance_abstract = Some(value.to_string());
                }
            }
            Event::Text(_) => {}
        }
    }
    Ok(numbering)
}

// --- The document properties ------------------------------------------------

/// What `docProps/core.xml` says about the document.
#[derive(Debug, Default)]
struct Properties {
    title: String,
    author: Option<String>,
    language: Option<String>,
}

/// Parses `docProps/core.xml`.
///
/// Only three fields are read — the title, the author and the language —
/// because those are the three the reader's own model has.
fn parse_properties(input: &[u8]) -> Result<Properties, ParseError> {
    let mut p = XmlParser::new(input);
    let mut props = Properties::default();
    let mut in_text = false;
    let mut field = 0u8;

    while let Some(ev) = p.next_event().map_err(xml_err)? {
        match ev {
            Event::Start { name, .. } => match name.as_str() {
                "dc:title" => {
                    in_text = true;
                    field = 1;
                }
                "dc:creator" => {
                    in_text = true;
                    field = 2;
                }
                "dc:language" => {
                    in_text = true;
                    field = 3;
                }
                _ => {}
            },
            Event::End { name } => {
                if matches!(name.as_str(), "dc:title" | "dc:creator" | "dc:language") {
                    in_text = false;
                }
            }
            Event::Text(text) => {
                if in_text {
                    let text = text.trim().to_string();
                    match field {
                        1 => props.title = text,
                        2 => props.author = Some(text),
                        3 => props.language = Some(text),
                        _ => {}
                    }
                }
            }
            Event::Empty { .. } => {}
        }
    }
    Ok(props)
}

// --- The body ---------------------------------------------------------------

/// The list being collected.
#[derive(Debug)]
struct ListState {
    ordered: bool,
    items: Vec<Vec<Span>>,
}

/// The table being collected.
#[derive(Debug, Default)]
struct TableState {
    rows: Vec<Vec<Vec<Span>>>,
}

/// The state of the body walk.
struct BodyReader {
    styles: Styles,
    numbering: Numbering,
    /// The blocks found so far.
    blocks: Vec<Block>,
    /// The current paragraph's spans.
    spans: Vec<Span>,
    /// The current run's style.
    style: TextStyle,
    /// Whether the walk is inside a run's properties.
    in_rpr: bool,
    /// Whether the walk is inside a text element.
    in_text: bool,
    /// The current paragraph's style id.
    para_style: Option<String>,
    /// The current paragraph's own outline level.
    para_outline: Option<u8>,
    /// The current paragraph's numbering: the numbering id and the level.
    para_number: Option<(String, u8)>,
    /// The list being collected.
    list: Option<ListState>,
    /// The table being collected.
    table: Option<TableState>,
    /// The current table row's cells.
    row: Vec<Vec<Span>>,
    /// The current cell's spans.
    cell: Vec<Span>,
    /// Whether the walk is inside a table cell.
    in_cell: bool,
}

impl BodyReader {
    fn read(&mut self, input: &[u8]) -> Result<(), ParseError> {
        let mut p = XmlParser::new(input);
        let mut in_ppr = false;
        let mut in_numpr = false;

        while let Some(ev) = p.next_event().map_err(xml_err)? {
            match ev {
                Event::Start { name, attrs } => {
                    self.start(&name, &attrs, &mut in_ppr, &mut in_numpr)
                }
                Event::End { name } => self.end(&name),
                Event::Text(text) => {
                    if self.in_text {
                        let text = text.to_string();
                        if !text.is_empty() {
                            self.spans.push(Span {
                                text,
                                style: self.style,
                                link: None,
                            });
                        }
                    }
                }
                Event::Empty { name, attrs } => {
                    self.start(&name, &attrs, &mut in_ppr, &mut in_numpr);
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
        // A document that ends mid-paragraph still has that paragraph.
        self.flush_paragraph();
        self.flush_list();
        Ok(())
    }

    fn start(
        &mut self,
        name: &str,
        attrs: &[(String, String)],
        in_ppr: &mut bool,
        in_numpr: &mut bool,
    ) {
        match name {
            "w:p" => {
                // The paragraph is closed by its own end tag. A dangling
                // one (malformed XML) is dropped here rather than merged
                // into the next.
                self.spans.clear();
                self.para_style = None;
                self.para_outline = None;
                self.para_number = None;
            }
            "w:pPr" => *in_ppr = true,
            "w:numPr" => *in_numpr = true,
            "w:pStyle" if *in_ppr => {
                if let Some(value) = attr(attrs, "w:val") {
                    self.para_style = Some(value.to_string());
                }
            }
            "w:outlineLvl" if *in_ppr => {
                if let Some(value) = attr(attrs, "w:val")
                    && let Ok(level) = value.parse::<u8>()
                {
                    self.para_outline = Some(level);
                }
            }
            "w:numId" if *in_numpr => {
                if let Some(value) = attr(attrs, "w:val") {
                    self.para_number = Some((value.to_string(), 0));
                }
            }
            "w:ilvl" if *in_numpr => {
                if let Some(value) = attr(attrs, "w:val")
                    && let Ok(level) = value.parse::<u8>()
                    && let Some((id, _)) = &self.para_number
                {
                    let id = id.clone();
                    self.para_number = Some((id, level));
                }
            }
            "w:r" => {
                self.style = TextStyle::PLAIN;
            }
            "w:rPr" => {
                self.in_rpr = true;
            }
            "w:b" if self.in_rpr => {
                self.style.bold = true;
            }
            "w:i" if self.in_rpr => {
                self.style.italic = true;
            }
            "w:u" if self.in_rpr => {
                self.style.underline = true;
            }
            "w:strike" if self.in_rpr => {
                self.style.underline = true;
            }
            "w:vertAlign" if self.in_rpr => {
                if let Some(value) = attr(attrs, "w:val")
                    && (value.eq_ignore_ascii_case("superscript")
                        || value.eq_ignore_ascii_case("subscript"))
                {
                    self.style.emphasis = 1;
                }
            }
            "w:t" => {
                self.in_text = true;
            }
            "w:br" | "w:cr" => {
                // A hard line break survives the whitespace collapse.
                self.spans.push(Span {
                    text: "\n".to_string(),
                    style: self.style,
                    link: None,
                });
            }
            "w:tab" => {
                self.spans.push(Span {
                    text: "\t".to_string(),
                    style: self.style,
                    link: None,
                });
            }
            "w:tbl" => {
                self.flush_list();
                self.table = Some(TableState::default());
            }
            "w:tr" => {
                self.row = Vec::new();
            }
            "w:tc" => {
                self.cell = Vec::new();
                self.in_cell = true;
            }
            _ => {}
        }
    }

    fn end(&mut self, name: &str) {
        match name {
            "w:p" => {
                self.flush_paragraph();
            }
            "w:rPr" => {
                // The style belongs to the *run*, not to its properties:
                // the text comes after `w:rPr` has ended.
                self.in_rpr = false;
            }
            "w:r" => {
                self.style = TextStyle::PLAIN;
            }
            "w:t" => {
                self.in_text = false;
            }
            "w:tc" => {
                if self.in_cell {
                    let cell = core::mem::take(&mut self.cell);
                    self.row.push(cell);
                }
                self.in_cell = false;
            }
            "w:tr" => {
                if let Some(table) = &mut self.table {
                    let row = core::mem::take(&mut self.row);
                    table.rows.push(row);
                }
            }
            "w:tbl" => {
                if let Some(table) = self.table.take() {
                    // A table with a single row is data, not a header.
                    let header = table.rows.len() > 1;
                    let rows = table
                        .rows
                        .into_iter()
                        .map(|row| {
                            row.into_iter()
                                .map(|spans| Cell { spans, colspan: 1 })
                                .collect()
                        })
                        .collect();
                    self.blocks.push(Block::Table { header, rows });
                }
            }
            _ => {}
        }
    }

    /// Closes the current paragraph.
    fn flush_paragraph(&mut self) {
        let spans = normalise(core::mem::take(&mut self.spans));
        let number = self.para_number.take();
        let style_id = self.para_style.take();
        let outline = self.para_outline.take();

        if spans.is_empty() {
            // An empty paragraph does **not** end the list it is in: Word
            // writes an empty paragraph between two items often enough.
            return;
        }

        // Inside a table cell the paragraph's text is the cell's text.
        if self.in_cell {
            self.cell.extend(spans);
            return;
        }

        if let Some((num_id, level)) = number {
            let ordered = self.numbering.is_ordered(&num_id, level);
            match &mut self.list {
                Some(list) if list.ordered == ordered => {}
                _ => {
                    self.flush_list();
                    self.list = Some(ListState {
                        ordered,
                        items: Vec::new(),
                    });
                }
            }
            if let Some(list) = &mut self.list {
                list.items.push(spans);
            }
            return;
        }

        self.flush_list();
        match self.heading_level(style_id, outline) {
            Some(level) => self.blocks.push(Block::Heading { level, spans }),
            None => self.blocks.push(Block::Paragraph { spans }),
        }
    }

    /// Closes the list being collected.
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

    /// The heading level of a paragraph, if it is a heading.
    ///
    /// Three sources, in order of authority: the paragraph's own outline
    /// level, the outline level of its style, and the *name* of its style
    /// — Word's own heading styles are `heading 1`, `heading 2` and so
    /// on, and in Russian Word `Заголовок 1`.
    fn heading_level(&self, style_id: Option<String>, outline: Option<u8>) -> Option<u8> {
        if let Some(level) = outline {
            return Some(level.saturating_add(1).min(6));
        }
        let style_id = style_id?;
        if let Some(info) = self.styles.get(&style_id) {
            if let Some(level) = info.outline {
                return Some(level.saturating_add(1).min(6));
            }
            if let Some(level) = heading_from_name(&info.name) {
                return Some(level);
            }
        }
        heading_from_name(&style_id)
    }
}

/// The heading level a style's **name** implies, if any.
fn heading_from_name(name: &str) -> Option<u8> {
    let lower = name.to_lowercase();
    for marker in ["heading", "заголовок"] {
        if let Some(pos) = lower.find(marker) {
            let digits: String = lower[pos + marker.len()..]
                .chars()
                .filter(char::is_ascii_digit)
                .collect();
            if let Ok(level) = digits.parse::<u8>()
                && (1..=6).contains(&level)
            {
                return Some(level);
            }
        }
    }
    if lower.contains("title") || lower.contains("название") {
        return Some(1);
    }
    None
}

/// Normalises a paragraph's spans.
///
/// Word splits a paragraph into runs at arbitrary points, so the
/// whitespace between two runs may be a real space — or nothing at all.
/// The whitespace is therefore collapsed **across** the runs, and the
/// styles are merged where they meet.
fn normalise(spans: Vec<Span>) -> Vec<Span> {
    let mut out: Vec<Span> = Vec::new();
    let mut pending_space = false;
    // The style of the run the collapsed whitespace came *from*: the space
    // between two runs belongs to the text it was written with, not to the
    // text that follows it.
    let mut pending_style = TextStyle::PLAIN;
    for span in spans {
        for ch in span.text.chars() {
            if ch == '\n' {
                // A hard break is not whitespace to be collapsed.
                pending_space = false;
                push_char(&mut out, '\n', span.style);
                continue;
            }
            if ch == '\t' {
                pending_space = false;
                push_char(&mut out, '\t', span.style);
                continue;
            }
            if ch.is_whitespace() {
                pending_space = true;
                pending_style = span.style;
                continue;
            }
            if pending_space && !out.is_empty() {
                push_char(&mut out, ' ', pending_style);
            }
            pending_space = false;
            push_char(&mut out, ch, span.style);
        }
    }
    out
}

/// Appends a character to the span list, merging it with the last span
/// when the style is the same.
fn push_char(out: &mut Vec<Span>, c: char, style: TextStyle) {
    if let Some(last) = out.last_mut()
        && last.style == style
    {
        last.text.push(c);
        return;
    }
    out.push(Span {
        text: c.to_string(),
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
    ParseError::InvalidFormat(format!("docx xml: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixture: a real OOXML package, built by
    /// `tools/make-docx-fixture.py`.
    fn fixture() -> Vec<u8> {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/sample.docx"
        );
        std::fs::read(path).expect("the fixture must exist")
    }

    fn parse_fixture() -> Document {
        parse_docx(&fixture()).expect("the fixture must parse")
    }

    #[test]
    fn the_fixture_reads_as_a_document() {
        let doc = parse_fixture();
        assert_eq!(doc.title, "Образец документа");
        assert_eq!(doc.author.as_deref(), Some("teXet"));
        assert_eq!(doc.language.as_deref(), Some("ru-RU"));
        assert!(!doc.blocks.is_empty());
    }

    #[test]
    fn the_style_id_resolves_to_a_heading() {
        let doc = parse_fixture();
        // The first block is the `Heading1` paragraph.
        match &doc.blocks[0] {
            Block::Heading { level, spans } => {
                assert_eq!(*level, 1);
                assert_eq!(spans[0].text, "Электронная книга");
            }
            other => panic!("expected a heading, got {other:?}"),
        }
        // And the `Heading2` paragraph is a second-level heading.
        let second = doc
            .blocks
            .iter()
            .find(|b| matches!(b, Block::Heading { level: 2, .. }))
            .expect("a second-level heading");
        match second {
            Block::Heading { spans, .. } => assert_eq!(spans[0].text, "Подзаголовок"),
            other => panic!("expected a heading, got {other:?}"),
        }
    }

    #[test]
    fn the_emphasis_survives_the_run_boundaries() {
        let doc = parse_fixture();
        let paragraph = doc
            .blocks
            .iter()
            .find(|b| matches!(b, Block::Paragraph { .. }))
            .expect("a paragraph");
        let Block::Paragraph { spans } = paragraph else {
            unreachable!()
        };
        // The whole paragraph is one line of text — the spaces *between*
        // the runs are real and must not be lost.
        let text: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(text, "Это жирный и курсив в одном абзаце.");
        // And the styles are on the right runs.
        let bold = spans.iter().find(|s| s.style.bold).expect("a bold run");
        assert_eq!(bold.text, "жирный");
        let italic = spans
            .iter()
            .find(|s| s.style.italic)
            .expect("an italic run");
        assert_eq!(italic.text, "курсив");
    }

    #[test]
    fn the_bullet_list_and_the_numbered_list_are_different() {
        let doc = parse_fixture();
        let lists: Vec<&Block> = doc
            .blocks
            .iter()
            .filter(|b| matches!(b, Block::List { .. }))
            .collect();
        assert_eq!(lists.len(), 2, "two lists: one bullet, one numbered");
        let (Block::List { ordered, items }, Block::List { ordered: o2, .. }) =
            (lists[0], lists[1])
        else {
            panic!("expected lists")
        };
        assert!(!*ordered, "the first list is the bullet one");
        assert!(*o2, "the second list is the numbered one");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0][0].text, "Первый пункт списка");
    }

    #[test]
    fn a_table_becomes_a_table() {
        let doc = parse_fixture();
        let table = doc
            .blocks
            .iter()
            .find(|b| matches!(b, Block::Table { .. }))
            .expect("a table");
        let Block::Table { header, rows } = table else {
            unreachable!()
        };
        assert!(*header, "two rows: the first is the header");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].len(), 2);
        assert_eq!(rows[0][0].spans[0].text, "Область");
        assert_eq!(rows[1][1].spans[0].text, "0x60000000");
    }

    #[test]
    fn a_paragraph_after_a_list_ends_the_list() {
        let doc = parse_fixture();
        let blocks = &doc.blocks;
        // The **last** list: the paragraph after it must not be swallowed
        // by it.
        let list_at = blocks
            .iter()
            .rposition(|b| matches!(b, Block::List { .. }))
            .expect("a list");
        let after = &blocks[list_at + 1];
        assert!(
            matches!(after, Block::Paragraph { .. }),
            "the paragraph after the list must not be swallowed by it: {after:?}"
        );
        match after {
            Block::Paragraph { spans } => {
                assert_eq!(spans[0].text, "Обычный абзац после списка.")
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn a_zip_without_a_document_is_refused() {
        // Not a ZIP at all.
        assert!(matches!(
            parse_docx(b"not a zip"),
            Err(ParseError::InvalidFormat(_))
        ));
        // A ZIP without `word/document.xml`.
        let err = parse_docx(&zip_of(&[("hello.txt", b"hi")])).unwrap_err();
        assert!(matches!(err, ParseError::InvalidFormat(_)));
    }

    #[test]
    fn a_document_with_malformed_xml_is_refused_not_panicked() {
        let bytes = zip_of(&[("word/document.xml", b"<w:document><w:p><w:r><w:t>x")]);
        assert!(matches!(
            parse_docx(&bytes),
            Err(ParseError::InvalidFormat(_))
        ));
    }

    #[test]
    fn arbitrary_bytes_never_panic() {
        // The adversarial shape: every prefix of the fixture, and some
        // pure noise.
        let good = fixture();
        for cut in 0..good.len().min(600) {
            let _ = parse_docx(&good[..cut]);
        }
        let _ = parse_docx(&[0x50, 0x4b, 0x03, 0x04]);
        let _ = parse_docx(&[0x00; 1024]);
        let _ = parse_docx(b"PK\x03\x04");
    }

    /// Builds a ZIP with the given parts, stored (not deflated).
    fn zip_of(parts: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        let mut central: Vec<u8> = Vec::new();
        let mut count = 0u16;
        for (name, data) in parts {
            let offset = out.len() as u32;
            let crc = crc32(data);
            // The local header.
            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes()); // version
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&0u16.to_le_bytes()); // method: stored
            out.extend_from_slice(&0u16.to_le_bytes()); // time
            out.extend_from_slice(&0u16.to_le_bytes()); // date
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);

            // The central directory entry.
            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes()); // version made by
            central.extend_from_slice(&20u16.to_le_bytes()); // version needed
            central.extend_from_slice(&0u16.to_le_bytes()); // flags
            central.extend_from_slice(&0u16.to_le_bytes()); // method
            central.extend_from_slice(&0u16.to_le_bytes()); // time
            central.extend_from_slice(&0u16.to_le_bytes()); // date
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes()); // extra
            central.extend_from_slice(&0u16.to_le_bytes()); // comment
            central.extend_from_slice(&0u16.to_le_bytes()); // disk
            central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
            central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
            count += 1;
        }
        let central_offset = out.len() as u32;
        let central_size = central.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // disk
        out.extend_from_slice(&0u16.to_le_bytes()); // cd disk
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&central_size.to_le_bytes());
        out.extend_from_slice(&central_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // comment
        out
    }

    /// The CRC-32 of a buffer (the ZIP format's polynomial).
    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for byte in data {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }
}
