//! RTF — a bounded reader for the subset that books actually use.
//!
//! RTF is a control-word language, not a markup tree: a group is a
//! scope for properties, not a container of content, and a real file
//! carries a font table, a colour table and a stylesheet before a
//! single paragraph. An XML-style parser is therefore the wrong tool;
//! this reader walks the bytes once and keeps the prose.
//!
//! What is read:
//!
//! * paragraphs (\par), soft breaks (\line) and tabs-as-nothing;
//! * inline bold, italic and underline (\b, \i, \u with 0/1), reset
//!   by \plain;
//! * text in three encodings: plain ASCII, \'hh escapes decoded
//!   windows-1251 when \ansicpg1251 is declared (and latin-1
//!   otherwise), and \'uN unicode escapes with their fallback byte
//!   skipped;
//! * document properties: \title, \author, \lang (1049 Russian,
//!   1033 English; anything else is left unset);
//! * whitespace the way RTF treats it: a newline-or-tab-only run
//!   between control words is the file's own formatting and is
//!   dropped; a spaces-only run is an inter-word space and is kept;
//!   whitespace inside a run that carries text is significant.
//!
//! What is deliberately **not** read, and why:
//!
//! * the font, colour, stylesheet, list and info tables are skipped
//!   wholesale — their contents are not prose; so are the
//!   \\*-destinations (a generator string, a comment, a user
//!   property): the word after \\* is a destination like any other;
//! * headers and footers are skipped — a reflowable book has no
//!   pages to put them on;
//! * lists are not read: an RTF list is a numbering definition plus
//!   markers, and the marker alone does not say which definition;
//! * tables are not read: their cell text flows into paragraphs.
//!   \trowd, \cell and \row are recognised only so their text is
//!   not lost.
//!
//! The limits are the other parsers': MAX_INPUT, MAX_BLOCKS, a group
//! nesting cap and a span cap per paragraph past which text joins the
//! last span instead of being dropped.

use alloc::{string::String, vec::Vec};

use texet_document_core::{Block, Document, ParseError, Span, TextStyle};

use crate::cp1251::cp1251_char;

/// The largest number of spans one paragraph may hold; past it, text
/// joins the last span (the cap protects the allocation, not the prose).
const MAX_SPANS_PER_PARAGRAPH: usize = 16 * 1024;

/// Parses an RTF document into a Document.
///
/// The input is read as bytes: RTF is an ASCII language, and the
/// non-ASCII characters reach it through escapes, not through the
/// file's own encoding.
pub fn parse_rtf(input: &[u8]) -> Result<Document, ParseError> {
    crate::check_input_size(input)?;
    let mut reader = RtfReader::default();
    reader.read(input)?;
    let mut doc = Document::new();
    if let Some(title) = reader.title {
        doc.title = title;
    }
    doc.author = reader.author;
    doc.language = reader.language;
    doc.blocks = reader.blocks;
    Ok(doc)
}

/// The reader's whole state: prose in progress, properties, and the
/// two flags that keep table and stylesheet contents out of the text.
#[derive(Default)]
struct RtfReader {
    /// The blocks finished so far.
    blocks: Vec<Block>,
    /// The spans of the paragraph being read.
    spans: Vec<Span>,
    /// The inline style in effect (RTF styles persist until reset).
    style: TextStyle,
    /// Whether \'hh escapes mean windows-1251 (\ansicpg1251).
    cp1251: bool,
    /// The next text run is a document property, not prose.
    pending_title: bool,
    pending_author: bool,
    title: Option<String>,
    author: Option<String>,
    language: Option<String>,
    /// The depth of the group being skipped (a table, a stylesheet,
    /// a header); text is dropped while the depth stays at or above it.
    skip_group: Option<usize>,
    /// Group nesting depth.
    depth: usize,
    /// Set after \'uN: the fallback byte that follows is skipped.
    skip_hex_fallback: bool,
}

impl RtfReader {
    /// Walks the bytes once.
    fn read(&mut self, input: &[u8]) -> Result<(), ParseError> {
        let mut i = 0usize;
        while i < input.len() {
            match input[i] {
                b'{' => {
                    self.depth += 1;
                    if self.depth > crate::MAX_NESTING {
                        return Err(ParseError::LimitExceeded {
                            what: "groups",
                            limit: crate::MAX_NESTING as u64,
                        });
                    }
                    // A destination word seen outside a group governs the
                    // group that follows it.
                    if self.skip_group == Some(0) {
                        self.skip_group = Some(1);
                    }
                    i += 1;
                }
                b'}' => {
                    // The skip ends when the governed group closes: the
                    // word sat in it, or (depth 0) the group it governs
                    // has just closed.
                    if let Some(d) = self.skip_group
                        && self.depth <= d
                    {
                        self.skip_group = None;
                    }
                    self.depth = self.depth.saturating_sub(1);
                    i += 1;
                }
                b'\\' => {
                    i = self.control(input, i)?;
                    self.check_blocks()?;
                }
                _ => {
                    // A text run: everything up to the next control.
                    let start = i;
                    while i < input.len()
                        && input[i] != b'{'
                        && input[i] != b'}'
                        && input[i] != b'\\'
                    {
                        i += 1;
                    }
                    let run = &input[start..i];
                    if run.iter().all(|b| is_rtf_whitespace(*b)) {
                        // A whitespace-only run between control words:
                        // newlines and tabs are the file's own formatting
                        // and are dropped; a spaces-only run is an
                        // inter-word space and is kept. Whitespace inside
                        // a run that carries text is significant and is
                        // pushed as written.
                        if !run
                            .iter()
                            .any(|b| matches!(b, b'\n' | b'\r' | b'\t' | 0x0C))
                        {
                            self.push_run(run);
                        }
                        continue;
                    }
                    self.push_run(run);
                }
            }
        }
        self.flush_paragraph();
        Ok(())
    }

    /// Reads one control starting at the backslash; returns the
    /// position just past it.
    fn control(&mut self, input: &[u8], at: usize) -> Result<usize, ParseError> {
        let mut j = at + 1;
        if j >= input.len() {
            return Ok(input.len());
        }
        match input[j] {
            b'*' => {
                // \* marks an optional destination; the word it
                // introduces follows as \*\word — a generator string,
                // a comment, a list table. Its contents are never
                // prose, so the group it sits in is skipped, exactly
                // as for a bare destination word.
                let mut k = j + 1;
                if k < input.len() && input[k] == b'\\' {
                    k += 1;
                }
                if k < input.len() && input[k].is_ascii_alphabetic() {
                    while k < input.len() && input[k].is_ascii_alphabetic() {
                        k += 1;
                    }
                    // An active skip governs: a nested \* inside the
                    // group being skipped must not narrow it.
                    if self.skip_group.is_none() {
                        self.skip_group = Some(self.depth);
                    }
                    return Ok(k);
                }
                Ok(j + 1)
            }
            b'\\' | b'{' | b'}' => {
                // A literal character.
                let c = if input[j] == b'\\' {
                    '\\'
                } else {
                    input[j] as char
                };
                if self.skip_group.is_none() {
                    self.push_char(c);
                }
                Ok(j + 1)
            }
            b'\'' => {
                // \'hh — one byte in the declared encoding.
                if j + 2 < input.len()
                    && input[j + 1].is_ascii_hexdigit()
                    && input[j + 2].is_ascii_hexdigit()
                {
                    let byte = (hex_digit(input[j + 1]) << 4) | hex_digit(input[j + 2]);
                    self.push_byte(byte);
                    Ok(j + 3)
                } else {
                    Ok(j + 1)
                }
            }
            _ => {
                // A control word: a name, an optional signed parameter,
                // and one optional space that is a delimiter.
                let name_start = j;
                while j < input.len() && input[j].is_ascii_alphabetic() {
                    j += 1;
                }
                let name = core::str::from_utf8(&input[name_start..j]).unwrap_or("");
                let mut param: Option<i64> = None;
                if j < input.len() && input[j] == b'-' {
                    j += 1;
                    let digits_start = j;
                    while j < input.len() && input[j].is_ascii_digit() {
                        j += 1;
                    }
                    if j > digits_start {
                        let n: i64 = input[digits_start..j]
                            .iter()
                            .fold(0i64, |acc, d| acc * 10 + (d - b'0') as i64);
                        param = Some(-n);
                    }
                } else if j < input.len() && input[j].is_ascii_digit() {
                    let digits_start = j;
                    while j < input.len() && input[j].is_ascii_digit() {
                        j += 1;
                    }
                    let n: i64 = input[digits_start..j]
                        .iter()
                        .fold(0i64, |acc, d| acc * 10 + (d - b'0') as i64);
                    param = Some(n);
                }
                if j < input.len() && input[j] == b' ' {
                    j += 1;
                }
                self.dispatch(name, param);
                Ok(j)
            }
        }
    }

    /// What a control word does. Unknown words are ignored: RTF is
    /// full of words a plain-text reader has no use for.
    fn dispatch(&mut self, name: &str, param: Option<i64>) {
        match name {
            "par" => self.flush_paragraph(),
            "line" => self.push_text("\n"),
            "plain" => self.style = TextStyle::PLAIN,
            // Underline is \\ul; \\u is the unicode escape below.
            "b" | "i" | "ul" => {
                let on = param != Some(0);
                match name {
                    "b" => self.style.bold = on,
                    "i" => self.style.italic = on,
                    _ => self.style.underline = on,
                }
            }
            "title" => self.pending_title = true,
            "author" => self.pending_author = true,
            "lang" => match param {
                Some(1049) => self.language = Some("ru".into()),
                Some(1033) => self.language = Some("en".into()),
                _ => {}
            },
            "ansicpg" => self.cp1251 = param == Some(1251),
            "u" => {
                let mut n = param.unwrap_or(0);
                if n < 0 {
                    n += 65536;
                }
                if let Some(c) = char::from_u32(n as u32)
                    && self.skip_group.is_none()
                {
                    self.push_char(c);
                }
                self.skip_hex_fallback = true;
            }
            // Real files wrap every table destination in its own group
            // (Word writes {\fonttbl{...}}, {\header...}), so the group
            // the word sits in is the one that is skipped.
            "fonttbl" | "colortbl" | "stylesheet" | "listtable" | "listoverridetable" | "info"
            | "header" | "footer"
                if self.skip_group.is_none() =>
            {
                self.skip_group = Some(self.depth);
            }
            _ => {}
        }
    }

    /// A raw text run: decoded latin-1, or captured as a property.
    fn push_run(&mut self, run: &[u8]) {
        if self.skip_group.is_some() {
            return;
        }
        let s: String = run.iter().map(|b| *b as char).collect();
        if self.pending_title {
            self.pending_title = false;
            self.title = Some(s);
            return;
        }
        if self.pending_author {
            self.pending_author = false;
            self.author = Some(s);
            return;
        }
        for c in s.chars() {
            self.push_char(c);
        }
    }

    /// Pushes a literal string (an escape's character, a soft break).
    fn push_text(&mut self, s: &str) {
        if self.skip_group.is_some() {
            return;
        }
        for c in s.chars() {
            self.push_char(c);
        }
    }

    /// One \\'hh byte in the declared encoding.
    fn push_byte(&mut self, byte: u8) {
        if self.skip_hex_fallback {
            // The byte after \\uN is its fallback; it is not prose.
            self.skip_hex_fallback = false;
            return;
        }
        if self.skip_group.is_some() {
            return;
        }
        let c = if self.cp1251 {
            cp1251_char(byte)
        } else {
            byte as char
        };
        self.push_char(c);
    }

    /// Pushes one decoded character: merged into the last span while
    /// the style agrees, capped past which text joins the last span.
    fn push_char(&mut self, c: char) {
        if let Some(span) = self.spans.last_mut()
            && span.style == self.style
        {
            span.text.push(c);
            return;
        }
        if self.spans.len() >= MAX_SPANS_PER_PARAGRAPH {
            if let Some(span) = self.spans.last_mut() {
                span.text.push(c);
            }
            return;
        }
        self.spans.push(Span {
            text: alloc::format!("{c}"),
            style: self.style,
            link: None,
        });
    }

    /// Ends the paragraph being read; empty and whitespace-only
    /// paragraphs are dropped, and the style does not cross the
    /// boundary (a stray bold must not swallow the rest of the book).
    fn flush_paragraph(&mut self) {
        if self.spans.is_empty() {
            return;
        }
        let blank = self.spans.iter().all(|s| s.text.trim().is_empty());
        let spans = core::mem::take(&mut self.spans);
        self.style = TextStyle::PLAIN;
        if blank {
            return;
        }
        self.blocks.push(Block::Paragraph { spans });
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
}

/// Whether a byte is RTF formatting whitespace.
fn is_rtf_whitespace(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0C)
}

/// One hex digit's value.
fn hex_digit(b: u8) -> u8 {
    if b.is_ascii_digit() {
        b - b'0'
    } else {
        (b | 0x20) - b'a' + 10
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;
    use alloc::vec;

    fn parse(s: &str) -> Document {
        parse_rtf(s.as_bytes()).expect("the document must parse")
    }

    fn paragraph_text(doc: &Document) -> String {
        let Block::Paragraph { spans } = &doc.blocks[0] else {
            panic!("a paragraph");
        };
        spans.iter().map(|s| s.text.as_str()).collect()
    }

    fn texts(doc: &Document) -> Vec<String> {
        doc.blocks
            .iter()
            .map(|b| match b {
                Block::Paragraph { spans } => spans.iter().map(|s| s.text.as_str()).collect(),
                _ => panic!("a paragraph"),
            })
            .collect()
    }

    #[test]
    fn a_plain_run_is_one_paragraph() {
        let doc = parse("{\\rtf1 Hello world}");
        assert_eq!(doc.blocks.len(), 1);
        assert_eq!(paragraph_text(&doc), "Hello world");
    }

    #[test]
    fn bold_italic_and_underline_toggle() {
        let doc = parse("{\\b Bold\\plain plain}");
        let Block::Paragraph { spans } = &doc.blocks[0] else {
            panic!("a paragraph");
        };
        assert_eq!(spans.len(), 2);
        assert!(spans[0].style.bold);
        assert!(!spans[1].style.bold);
    }

    #[test]
    fn a_zero_parameter_turns_a_style_off() {
        let doc = parse("{\\b Bold\\b0 Bold}");
        let Block::Paragraph { spans } = &doc.blocks[0] else {
            panic!("a paragraph");
        };
        assert!(spans[0].style.bold);
        assert!(!spans[1].style.bold);
    }

    #[test]
    fn the_style_does_not_cross_a_paragraph_break() {
        let doc = parse("{\\b Bold\\par Plain}");
        assert_eq!(texts(&doc), vec!["Bold".to_string(), "Plain".to_string()]);
    }

    #[test]
    fn par_splits_paragraphs_and_drops_blank_ones() {
        let doc = parse("One\\par\\par   \\par Two");
        assert_eq!(texts(&doc), vec!["One".to_string(), "Two".to_string()]);
    }

    #[test]
    fn line_becomes_a_newline_inside_a_paragraph() {
        let doc = parse("a\\line b");
        assert_eq!(doc.blocks.len(), 1);
        assert_eq!(paragraph_text(&doc), "a\nb");
    }

    #[test]
    fn hex_escapes_decode_latin1() {
        let doc = parse("caf\\'E9");
        assert_eq!(paragraph_text(&doc), "café");
    }

    #[test]
    fn ansicpg1251_decodes_cyrillic() {
        let doc = parse("{\\ansicpg1251 \\'cf\\'f0\\'e8\\'e2\\'e5\\'f2}");
        assert_eq!(paragraph_text(&doc), "Привет");
    }

    #[test]
    fn unicode_escapes_skip_their_fallback_byte() {
        let doc = parse("\\u1071\\'3f");
        assert_eq!(paragraph_text(&doc), "Я");
    }

    #[test]
    fn title_author_and_language_are_read() {
        let doc = parse("{\\lang1049\\title My Book\\author Egor}Body");
        assert_eq!(doc.title, "My Book");
        assert_eq!(doc.author.as_deref(), Some("Egor"));
        assert_eq!(doc.language.as_deref(), Some("ru"));
        assert_eq!(paragraph_text(&doc), "Body");
    }

    #[test]
    fn table_contents_never_reach_the_text() {
        let doc = parse("{\\fonttbl{\\f0 Times New Roman;}}Hello");
        assert_eq!(paragraph_text(&doc), "Hello");
    }

    #[test]
    fn header_and_footer_are_skipped() {
        let doc = parse("{\\header Page 1\\par }Body");
        assert_eq!(paragraph_text(&doc), "Body");
    }

    #[test]
    fn unknown_control_words_are_ignored() {
        let doc = parse("{\\red0\\green255\\blue0\\cell x\\row y}");
        assert_eq!(paragraph_text(&doc), "xy");
    }

    #[test]
    fn table_cell_text_flows_into_paragraphs() {
        let doc = parse("{\\trowd\\cell A\\cell B\\row}");
        assert_eq!(paragraph_text(&doc), "AB");
    }

    #[test]
    fn literal_escapes_survive() {
        let doc = parse("a\\\\b \\{c\\} d");
        assert_eq!(paragraph_text(&doc), "a\\b {c} d");
    }

    #[test]
    fn groups_deeper_than_the_cap_are_refused() {
        let mut s = String::new();
        for _ in 0..(crate::MAX_NESTING + 1) {
            s.push('{');
        }
        s.push('x');
        let err = parse_rtf(s.as_bytes()).unwrap_err();
        assert!(
            matches!(err, ParseError::LimitExceeded { .. }),
            "got {err:?}"
        );
    }

    #[test]
    fn an_oversized_input_is_refused_rather_than_read() {
        let input = vec![b'x'; crate::MAX_INPUT + 1];
        let err = parse_rtf(&input).unwrap_err();
        assert!(
            matches!(err, ParseError::LimitExceeded { .. }),
            "got {err:?}"
        );
    }

    /// The fixture: a real RTF, written by LibreOffice from the
    /// project's own ODT fixture (`tests/fixtures/sample.odt`) — the
    /// same kind of file a word processor writes, not one the project
    /// invented. LibreOffice encodes the Cyrillic as \\uN escapes with
    /// a '3f fallback, and writes its tables as \\trowd/\\cell/\\row,
    /// whose text this reader lets flow into paragraphs.
    fn fixture() -> Vec<u8> {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/sample.rtf"
        );
        std::fs::read(path).expect("the fixture must exist")
    }

    fn fixture_text(doc: &Document) -> String {
        doc.blocks
            .iter()
            .map(|b| match b {
                Block::Paragraph { spans } => {
                    spans.iter().map(|s| s.text.as_str()).collect::<String>()
                }
                _ => String::new(),
            })
            .collect::<Vec<String>>()
            .join("\n")
    }

    #[test]
    fn the_fixture_reads_as_a_document() {
        let doc = parse_rtf(&fixture()).expect("the fixture must parse");
        assert!(
            doc.blocks.len() > 5,
            "a fixture document has many paragraphs"
        );
        // The first paragraph is the fixture's first heading.
        assert_eq!(texts(&doc)[0], "Заголовок первого уровня");
        // LibreOffice declares Russian (\lang1049).
        assert_eq!(doc.language.as_deref(), Some("ru"));
    }

    #[test]
    fn the_fixture_keeps_every_line_of_the_book() {
        let text = fixture_text(&parse_rtf(&fixture()).expect("the fixture must parse"));
        for expected in [
            "Заголовок первого уровня",
            "Это жирный и курсив в одном абзаце.",
            "Первый пункт списка",
            "Второй нумерованный пункт",
            "Область",
            "DRAM",
            "Конец документа.",
        ] {
            assert!(text.contains(expected), "the fixture lost {expected:?}");
        }
    }

    #[test]
    fn a_paragraph_holds_at_most_the_span_cap() {
        let mut s = String::new();
        for i in 0..(MAX_SPANS_PER_PARAGRAPH + 10) {
            // Alternating styles: each one differs from the last span,
            // so each one starts a span until the cap merges them.
            if i % 2 == 0 {
                s.push_str("\\plain{\\b x}");
            } else {
                s.push_str("\\plain{\\i y}");
            }
        }
        let doc = parse(&s);
        let Block::Paragraph { spans } = &doc.blocks[0] else {
            panic!("a paragraph");
        };
        assert_eq!(spans.len(), MAX_SPANS_PER_PARAGRAPH);
    }
}
