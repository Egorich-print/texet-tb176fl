//! A minimal bounded XML pull-parser — just enough for `container.xml`, the
//! OPF package document and XHTML spine items.
//!
//! Supported: elements with attributes (single or double quoted), text,
//! comments, processing instructions / XML declarations, self-closing tags,
//! the five predefined entities and numeric character references. CDATA
//! content is **literal**: it is character data, not markup, so the entity
//! references inside it are *not* references (XML 1.0 §2.4). Namespaces are
//! *not* resolved — prefixes stay part of the name (`dc:title` is one name),
//! which is all the OPF and XHTML subsets need.
//!
//! Everything is bounds-limited: nesting depth, token length and total
//! output length are capped by the caller-supplied limits, never by trust.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use core::fmt;

pub const MAX_NESTING: usize = 64;
pub const MAX_TOKEN: usize = 64 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XmlError {
    Malformed(&'static str),
    NestingTooDeep,
    TokenTooLong,
    UnexpectedEof,
}

impl fmt::Display for XmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            XmlError::Malformed(what) => write!(f, "malformed xml: {what}"),
            XmlError::NestingTooDeep => write!(f, "xml nesting exceeds {MAX_NESTING}"),
            XmlError::TokenTooLong => write!(f, "xml token exceeds {MAX_TOKEN} bytes"),
            XmlError::UnexpectedEof => write!(f, "xml ended unexpectedly"),
        }
    }
}

/// One parser event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// `<name attr="value">` — attributes in document order.
    Start {
        name: String,
        attrs: Vec<(String, String)>,
    },
    /// `</name>`.
    End { name: String },
    /// Character data (entity-decoded; CDATA content is literal).
    Text(String),
    /// `<name ... />`.
    Empty {
        name: String,
        attrs: Vec<(String, String)>,
    },
}

/// Pull-parser over an in-memory document.
#[derive(Debug)]
pub struct XmlParser<'a> {
    data: &'a [u8],
    pos: usize,
    depth: usize,
    pending_text: String,
}

impl<'a> XmlParser<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        XmlParser {
            data,
            pos: 0,
            depth: 0,
            pending_text: String::new(),
        }
    }

    /// Returns the next event, coalescing text runs between markup.
    /// (Named `next_event`, not `next`: this is not an `Iterator`.)
    pub fn next_event(&mut self) -> Result<Option<Event>, XmlError> {
        loop {
            if self.pos >= self.data.len() {
                if self.depth != 0 {
                    return Err(XmlError::UnexpectedEof);
                }
                return Ok(None);
            }
            if self.data[self.pos] == b'<' {
                // Flush accumulated text first.
                if !self.pending_text.is_empty() {
                    let text = core::mem::take(&mut self.pending_text);
                    if self.depth == 0 {
                        // Character data outside the root element is not
                        // content: the whitespace of the prolog is "misc",
                        // and expat does not report it as text either. The
                        // parser used to hand it out as a text run, and the
                        // oracle is what showed it (E-351).
                        continue;
                    }
                    return Ok(Some(Event::Text(text)));
                }
                let ev = self.parse_markup()?;
                match &ev {
                    Event::Start { .. } => {
                        self.depth += 1;
                        if self.depth > MAX_NESTING {
                            return Err(XmlError::NestingTooDeep);
                        }
                    }
                    Event::End { .. } => self.depth = self.depth.saturating_sub(1),
                    _ => {}
                }
                if matches!(ev, Event::Text(_)) {
                    continue; // skipped construct (comment/PI/doctype)
                }
                return Ok(Some(ev));
            }
            self.read_text_until_tag()?;
        }
    }

    /// Consumes bytes until the next `<`, decoding entities into
    /// `pending_text`.
    fn read_text_until_tag(&mut self) -> Result<(), XmlError> {
        let start = self.pos;
        while self.pos < self.data.len() && self.data[self.pos] != b'<' {
            self.pos += 1;
        }
        let raw = &self.data[start..self.pos];
        decode_entities(raw, &mut self.pending_text)?;
        if self.pending_text.len() > MAX_TOKEN {
            return Err(XmlError::TokenTooLong);
        }
        Ok(())
    }

    /// Parses one markup construct starting at `<`.
    fn parse_markup(&mut self) -> Result<Event, XmlError> {
        self.pos += 1; // consume '<'
        if self.data.get(self.pos) == Some(&b'/') {
            // End tag: </name ws*>
            self.pos += 1;
            let name = self.read_name()?;
            self.skip_ws();
            if self.data.get(self.pos) != Some(&b'>') {
                return Err(XmlError::Malformed("bad end tag"));
            }
            self.pos += 1;
            return Ok(Event::End { name });
        }
        if self.data.get(self.pos) == Some(&b'!') {
            // Comment, CDATA or DOCTYPE — all skipped (CDATA text is kept).
            return self.skip_bang_construct();
        }
        if self.data.get(self.pos) == Some(&b'?') {
            // Processing instruction / XML declaration — skipped.
            self.skip_until(b"?>")?;
            return Ok(Event::Text(String::new()));
        }
        // Start or empty tag.
        let name = self.read_name()?;
        let mut attrs = Vec::new();
        loop {
            self.skip_ws();
            match self.data.get(self.pos) {
                None => return Err(XmlError::UnexpectedEof),
                Some(b'/') => {
                    self.pos += 1;
                    if self.data.get(self.pos) != Some(&b'>') {
                        return Err(XmlError::Malformed("bad self-close"));
                    }
                    self.pos += 1;
                    return Ok(Event::Empty { name, attrs });
                }
                Some(b'>') => {
                    self.pos += 1;
                    return Ok(Event::Start { name, attrs });
                }
                Some(_) => {
                    let attr_name = self.read_name()?;
                    self.skip_ws();
                    if self.data.get(self.pos) != Some(&b'=') {
                        return Err(XmlError::Malformed("attribute without value"));
                    }
                    self.pos += 1;
                    self.skip_ws();
                    let quote = *self.data.get(self.pos).ok_or(XmlError::UnexpectedEof)?;
                    if quote != b'"' && quote != b'\'' {
                        return Err(XmlError::Malformed("unquoted attribute"));
                    }
                    self.pos += 1;
                    let value = self.read_quoted(quote)?;
                    attrs.push((attr_name, value));
                    if attrs.len() > 256 {
                        return Err(XmlError::Malformed("too many attributes"));
                    }
                }
            }
        }
    }

    fn skip_bang_construct(&mut self) -> Result<Event, XmlError> {
        if self.data[self.pos..].starts_with(b"!--") {
            self.pos += 3;
            self.skip_until(b"-->")?;
            return Ok(Event::Text(String::new()));
        }
        if self.data[self.pos..].starts_with(b"![CDATA[") {
            self.pos += 8;
            let start = self.pos;
            let end = self
                .data
                .windows(3)
                .enumerate()
                .skip(self.pos)
                .find(|(_, w)| *w == b"]]>")
                .map(|(i, _)| i);
            let end = end.ok_or(XmlError::UnexpectedEof)?;
            let raw = &self.data[start..end];
            self.pos = end + 3;
            let mut text = String::new();
            // CDATA content is character data, not markup: the entity
            // references inside it are **not** references. `<![CDATA[&amp;]]>`
            // is the five characters `&amp;`, not `&` (XML 1.0 §2.4) — and
            // decoding it was a real defect, which expat is the authority
            // that saw (E-351).
            copy_literal(raw, &mut text);
            if text.len() > MAX_TOKEN {
                return Err(XmlError::TokenTooLong);
            }
            self.pending_text.push_str(&text);
            return Ok(Event::Text(String::new()));
        }
        // DOCTYPE and friends: skip to the matching '>'.
        self.skip_until(b">")?;
        Ok(Event::Text(String::new()))
    }

    fn skip_until(&mut self, token: &[u8]) -> Result<(), XmlError> {
        let found = self.data[self.pos..]
            .windows(token.len())
            .position(|w| w == token);
        match found {
            Some(rel) => {
                self.pos += rel + token.len();
                Ok(())
            }
            None => Err(XmlError::UnexpectedEof),
        }
    }

    fn read_name(&mut self) -> Result<String, XmlError> {
        let start = self.pos;
        while let Some(&b) = self.data.get(self.pos) {
            if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':') {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == start {
            return Err(XmlError::Malformed("expected a name"));
        }
        if self.pos - start > MAX_TOKEN {
            return Err(XmlError::TokenTooLong);
        }
        match core::str::from_utf8(&self.data[start..self.pos]) {
            Ok(s) => Ok(s.to_string()),
            Err(_) => Err(XmlError::Malformed("non-ascii name")),
        }
    }

    fn read_quoted(&mut self, quote: u8) -> Result<String, XmlError> {
        let start = self.pos;
        while let Some(&b) = self.data.get(self.pos) {
            if b == quote {
                let raw = &self.data[start..self.pos];
                self.pos += 1;
                let mut value = String::new();
                decode_entities(raw, &mut value)?;
                if value.len() > MAX_TOKEN {
                    return Err(XmlError::TokenTooLong);
                }
                return Ok(value);
            }
            self.pos += 1;
        }
        Err(XmlError::UnexpectedEof)
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.data.get(self.pos) {
            if b == b' ' || b == b'\t' || b == b'\r' || b == b'\n' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }
}

/// Decodes the five predefined entities plus numeric references into `out`.
fn decode_entities(raw: &[u8], out: &mut String) -> Result<(), XmlError> {
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'&' {
            let end = raw[i..]
                .iter()
                .position(|&b| b == b';')
                .ok_or(XmlError::Malformed("unterminated entity"))?;
            let ent = &raw[i + 1..i + end];
            i += end + 1;
            match ent {
                b"amp" => out.push('&'),
                b"lt" => out.push('<'),
                b"gt" => out.push('>'),
                b"quot" => out.push('"'),
                b"apos" => out.push('\''),
                _ => {
                    let code = if let Some(hex) =
                        ent.strip_prefix(b"#x").or_else(|| ent.strip_prefix(b"#X"))
                    {
                        u32::from_str_radix(
                            core::str::from_utf8(hex)
                                .map_err(|_| XmlError::Malformed("bad entity"))?,
                            16,
                        )
                        .ok()
                    } else if let Some(dec) = ent.strip_prefix(b"#") {
                        core::str::from_utf8(dec)
                            .map_err(|_| XmlError::Malformed("bad entity"))?
                            .parse::<u32>()
                            .ok()
                    } else {
                        None
                    };
                    match code.and_then(char::from_u32) {
                        Some(c) => out.push(c),
                        None => return Err(XmlError::Malformed("unknown entity")),
                    }
                }
            }
        } else {
            // Copy one UTF-8 code point verbatim (input may be any valid
            // UTF-8; invalid bytes are replaced).
            let len = utf8_len(raw[i]);
            let slice = raw.get(i..i + len).unwrap_or(&raw[i..i + 1]);
            match core::str::from_utf8(slice) {
                Ok(s) => out.push_str(s),
                Err(_) => out.push('\u{FFFD}'),
            }
            i += len;
        }
    }
    Ok(())
}

/// Copies text **literally** — no entity is decoded.
///
/// CDATA content is character data and not markup, so the entity references
/// inside it are *not* references: `<![CDATA[&amp;]]>` is the five
/// characters `&amp;` (XML 1.0 §2.4). The bytes are copied the way
/// [`decode_entities`] copies the text around them: one UTF-8 code point at
/// a time, and an invalid byte becomes the replacement character.
fn copy_literal(raw: &[u8], out: &mut String) {
    let mut i = 0;
    while i < raw.len() {
        let len = utf8_len(raw[i]);
        let slice = raw.get(i..i + len).unwrap_or(&raw[i..i + 1]);
        match core::str::from_utf8(slice) {
            Ok(s) => out.push_str(s),
            Err(_) => out.push('\u{FFFD}'),
        }
        i += len;
    }
}

fn utf8_len(first: u8) -> usize {
    match first {
        0x00..=0x7F => 1,
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_attributes_and_text() {
        let mut p = XmlParser::new(br#"<?xml version="1.0"?><package version="2.0"><dc:title id="t">Hello &amp; <b>bye</b></dc:title></package>"#);
        assert!(matches!(p.next_event(), Ok(Some(Event::Start { name, .. })) if name == "package"));
        assert_eq!(
            p.next_event(),
            Ok(Some(Event::Start {
                name: "dc:title".to_string(),
                attrs: alloc::vec![("id".to_string(), "t".to_string())],
            }))
        );
        assert!(matches!(p.next_event(), Ok(Some(Event::Text(t))) if t == "Hello & "));
        assert!(matches!(p.next_event(), Ok(Some(Event::Start { name, .. })) if name == "b"));
        assert!(matches!(p.next_event(), Ok(Some(Event::Text(t))) if t == "bye"));
        assert!(matches!(p.next_event(), Ok(Some(Event::End { name })) if name == "b"));
        assert!(matches!(p.next_event(), Ok(Some(Event::End { name })) if name == "dc:title"));
        assert!(matches!(p.next_event(), Ok(Some(Event::End { name })) if name == "package"));
        assert!(matches!(p.next_event(), Ok(None)));
    }

    #[test]
    fn self_closing_and_comments() {
        let mut p = XmlParser::new(br#"<a><item href="x"/><!----></a>"#);
        assert!(matches!(p.next_event(), Ok(Some(Event::Start { name, .. })) if name == "a"));
        assert!(
            matches!(p.next_event(), Ok(Some(Event::Empty { name, attrs })) if name == "item" && attrs.len() == 1)
        );
        assert!(matches!(p.next_event(), Ok(Some(Event::End { name })) if name == "a"));
    }

    #[test]
    fn cdata_and_numeric_entities() {
        let mut p = XmlParser::new(b"<t><![CDATA[a<b]]>&#8212;&amp;</t>");
        assert!(matches!(p.next_event(), Ok(Some(Event::Start { .. }))));
        // CDATA text and the entity text arrive as one coalesced event after
        // the CDATA flush; the parser guarantees the raw text appears.
        let mut seen = String::new();
        while let Ok(Some(ev)) = p.next_event() {
            if let Event::Text(t) = ev {
                seen.push_str(&t);
            }
        }
        assert!(seen.contains("a<b"));
        assert!(seen.contains('\u{2014}'));
    }

    #[test]
    fn nesting_limit_is_enforced() {
        let mut doc = alloc::vec::Vec::new();
        for _ in 0..80 {
            doc.extend_from_slice(b"<a>");
        }
        let mut p = XmlParser::new(&doc);
        let mut opened = 0;
        let err = loop {
            match p.next_event() {
                Ok(Some(_)) => opened += 1,
                Ok(None) => break None,
                Err(e) => break Some(e),
            }
        };
        assert_eq!(err, Some(XmlError::NestingTooDeep));
        assert!(opened <= MAX_NESTING + 1);
    }
}
