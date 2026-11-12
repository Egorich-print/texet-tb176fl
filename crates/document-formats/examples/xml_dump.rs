//! Prints **our** XML pull-parser's event stream for one document.
//!
//! This is the **real** implementation, not a copy of it: the oracle in
//! `scripts/check-xml-reference.py` runs this binary and compares what it
//! printed with Python's own `xml.etree.ElementTree` (expat) — an
//! implementation nobody in this repository wrote. A parser written a second
//! time inside the oracle would be a second parser, and a second parser can
//! be wrong in a way the first one is not, which is the whole reason the
//! check exists (E-342, E-347, E-351).
//!
//! The output is one event per line:
//!
//! ```text
//! START <name> <attribute>=<value> ...
//! END <name>
//! TEXT <text>
//! EMPTY <name> <attribute>=<value> ...
//! ERROR <message>
//! ```
//!
//! `EMPTY` is what the parser calls a self-closing tag; expat reports such a
//! tag as a start **and** an end, and the oracle normalises the two streams
//! onto the same shape.
//!
//! Every field is escaped, so a document's own spaces, newlines, quotes and
//! equals signs cannot forge a field boundary: a space becomes `\s`, an
//! equals sign `=`, a backslash `\\`, a newline `\n`, a tab `\t` and any
//! other control character `\uXXXX`.

use texet_document_formats::epub::xml::{Event, XmlParser};

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("usage: xml_dump <document.xml>");
        std::process::exit(2);
    };

    let data = match std::fs::read(&path) {
        Ok(data) => data,
        Err(error) => {
            eprintln!("cannot read {path}: {error}");
            std::process::exit(1);
        }
    };

    let mut parser = XmlParser::new(&data);
    loop {
        match parser.next_event() {
            Ok(Some(event)) => print_event(&event),
            Ok(None) => break,
            Err(error) => {
                // A refused document is an **outcome**, not a failure of this
                // tool: the oracle has to see it, so it is printed and the
                // exit code stays zero.
                println!("ERROR {}", escape(&error.to_string()));
                break;
            }
        }
    }
}

/// Prints one event, in the format the oracle reads.
fn print_event(event: &Event) {
    match event {
        Event::Start { name, attrs } => {
            println!("START {}{}", escape(name), attributes(attrs));
        }
        Event::End { name } => println!("END {}", escape(name)),
        Event::Text(text) => println!("TEXT {}", escape(text)),
        Event::Empty { name, attrs } => {
            println!("EMPTY {}{}", escape(name), attributes(attrs));
        }
    }
}

/// The attribute list, as ` name=value` pairs.
fn attributes(attrs: &[(String, String)]) -> String {
    let mut out = String::new();
    for (name, value) in attrs {
        out.push(' ');
        out.push_str(&escape(name));
        out.push('=');
        out.push_str(&escape(value));
    }
    out
}

/// Escapes one field so that it cannot be mistaken for a field boundary.
fn escape(text: &str) -> String {
    let mut out = String::new();
    for character in text.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            ' ' => out.push_str("\\s"),
            '=' => out.push_str("\\="),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other if (other as u32) < 0x20 || other as u32 == 0x7F => {
                out.push_str(&format!("\\u{:04X}", other as u32));
            }
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::escape;

    #[test]
    fn the_escaping_covers_every_field_boundary() {
        assert_eq!(escape("a b"), "a\\sb");
        assert_eq!(escape("a=b"), "a\\=b");
        assert_eq!(escape("a\\b"), "a\\\\b");
        assert_eq!(escape("a\nb"), "a\\nb");
        assert_eq!(escape("a\tb"), "a\\tb");
        assert_eq!(escape("a\"b"), "a\\\"b");
        assert_eq!(escape("a\u{1}b"), "a\\u0001b");
        assert_eq!(escape("a\u{7F}b"), "a\\u007Fb");
    }

    #[test]
    fn the_escaping_leaves_ordinary_text_alone() {
        assert_eq!(escape("TeXet TB-176FL"), "TeXet\\sTB-176FL");
        assert_eq!(escape("Привет"), "Привет");
    }
}
