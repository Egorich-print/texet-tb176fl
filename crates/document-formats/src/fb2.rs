//! FictionBook 2 (FB2) parser.
use crate::epub::xml::{Event, XmlError, XmlParser};
use crate::{MAX_BLOCKS, MAX_INPUT};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use texet_document_core::{Block, Document, ParseError, Span, TextStyle};

const MAX_ELEMENTS: usize = 200_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Coin {
    None,
    Title,
    Author,
    Lang,
}

pub fn parse_fb2(input: &[u8]) -> Result<Document, ParseError> {
    if input.len() > MAX_INPUT {
        return Err(ParseError::LimitExceeded {
            what: "input size",
            limit: MAX_INPUT as u64,
        });
    }
    let data = decode(input)?;
    let mut p = XmlParser::new(&data);
    let mut doc = Document::new();
    let mut blocks: Vec<Block> = Vec::new();
    let mut blocks_count = 0usize;
    let mut spans: Vec<Span> = Vec::new();
    let mut current_text = String::new();
    let mut current_style = TextStyle::PLAIN;
    let mut current_link: Option<String> = None;
    let mut section_depth: usize = 0;
    let mut quote_depth: usize = 0;
    let mut in_binary = false;
    let mut in_title_info = false;
    let mut in_description = false;
    let mut collect_heading = false;
    let mut heading_level: u8 = 1;
    let mut coin = Coin::None;
    let mut element_count = 0usize;

    macro_rules! flush_text {
        () => {
            if !current_text.is_empty() {
                spans.push(Span {
                    text: core::mem::take(&mut current_text),
                    style: current_style,
                    link: current_link.clone(),
                });
            }
        };
    }
    macro_rules! flush_para {
        () => {
            flush_text!();
            let text: String = spans.iter().map(|s| s.text.as_str()).collect();
            if !text.trim().is_empty() && !collect_heading {
                if quote_depth > 0 {
                    blocks.push(Block::Quote {
                        spans: core::mem::take(&mut spans),
                    });
                } else {
                    blocks.push(Block::Paragraph {
                        spans: core::mem::take(&mut spans),
                    });
                }
                blocks_count += 1;
                if blocks_count > MAX_BLOCKS {
                    return Err(ParseError::LimitExceeded {
                        what: "blocks",
                        limit: MAX_BLOCKS as u64,
                    });
                }
            } else if text.trim().is_empty() {
                spans.clear();
            }
        };
    }

    while let Some(ev) = p.next_event().map_err(xml_err)? {
        match ev {
            Event::Start { name, attrs } => {
                element_count += 1;
                if element_count > MAX_ELEMENTS {
                    return Err(ParseError::LimitExceeded {
                        what: "elements",
                        limit: MAX_ELEMENTS as u64,
                    });
                }
                match name.as_str() {
                    "description" => in_description = true,
                    "title-info" => {
                        if in_description {
                            in_title_info = true;
                        }
                    }
                    "section" => {
                        flush_para!();
                        section_depth = (section_depth + 1).min(8);
                    }
                    "title" => {
                        flush_para!();
                        collect_heading = true;
                        heading_level = section_depth.clamp(1, 6) as u8;
                        if heading_level == 0 {
                            heading_level = 1;
                        }
                    }
                    "subtitle" => {
                        flush_para!();
                        collect_heading = true;
                        heading_level = (section_depth + 1).clamp(1, 6) as u8;
                    }
                    "epigraph" | "cite" => {
                        flush_para!();
                        quote_depth += 1;
                    }
                    "p" => {
                        if !collect_heading {
                            flush_para!();
                        }
                    }
                    "empty-line" => {
                        flush_para!();
                        blocks.push(Block::Paragraph { spans: vec![] });
                        blocks_count += 1;
                        if blocks_count > MAX_BLOCKS {
                            return Err(ParseError::LimitExceeded {
                                what: "blocks",
                                limit: MAX_BLOCKS as u64,
                            });
                        }
                    }
                    "poem" | "stanza" | "v" | "text-author" => {
                        flush_para!();
                    }
                    "image" => {
                        flush_para!();
                        let src = attr(&attrs, "l:href")
                            .or_else(|| attr(&attrs, "href"))
                            .or_else(|| attr(&attrs, "xlink:href"))
                            .unwrap_or_default();
                        blocks.push(Block::Image {
                            src,
                            alt: String::new(),
                            width: None,
                            height: None,
                        });
                        blocks_count += 1;
                        if blocks_count > MAX_BLOCKS {
                            return Err(ParseError::LimitExceeded {
                                what: "blocks",
                                limit: MAX_BLOCKS as u64,
                            });
                        }
                    }
                    "binary" => {
                        flush_para!();
                        in_binary = true;
                    }
                    "emphasis" | "i" => {
                        flush_text!();
                        current_style.italic = true;
                    }
                    "strong" | "b" => {
                        flush_text!();
                        current_style.bold = true;
                    }
                    "code" => {
                        flush_text!();
                        current_style.monospace = true;
                    }
                    "a" => {
                        flush_text!();
                        let href = attr(&attrs, "l:href")
                            .or_else(|| attr(&attrs, "href"))
                            .unwrap_or_default();
                        current_link = Some(href);
                    }
                    "book-title" => {
                        if in_title_info {
                            coin = Coin::Title;
                        }
                    }
                    "first-name" | "last-name" => {
                        if in_title_info {
                            coin = Coin::Author;
                        }
                    }
                    "lang" if in_title_info => {
                        coin = Coin::Lang;
                    }
                    _ => {}
                }
            }
            Event::Text(t) => {
                if in_binary {
                    continue;
                }
                if in_title_info {
                    let ct = collapse_ws(&t);
                    if !ct.is_empty() {
                        match coin {
                            Coin::Title => {
                                if doc.title.is_empty() {
                                    doc.title = ct;
                                } else {
                                    doc.title.push(' ');
                                    doc.title.push_str(&ct);
                                }
                            }
                            Coin::Author => {
                                let a = doc.author.get_or_insert_with(String::new);
                                if !a.is_empty() {
                                    a.push(' ');
                                }
                                a.push_str(&ct);
                            }
                            Coin::Lang => {
                                doc.language = Some(ct);
                            }
                            Coin::None => {}
                        }
                    }
                    continue;
                }
                if collect_heading {
                    let ct = collapse_ws(&t);
                    if !ct.is_empty() {
                        current_text.push_str(&ct);
                        spans.push(Span {
                            text: core::mem::take(&mut current_text),
                            style: current_style,
                            link: current_link.clone(),
                        });
                    }
                    continue;
                }
                let ct = collapse_ws(&t);
                if !ct.is_empty() {
                    current_text.push_str(&ct);
                }
            }
            Event::End { name } => match name.as_str() {
                "description" => in_description = false,
                "title-info" => in_title_info = false,
                "section" => {
                    flush_para!();
                    section_depth = section_depth.saturating_sub(1);
                    collect_heading = false;
                    spans.clear();
                    current_text.clear();
                }
                "title" => {
                    flush_text!();
                    if collect_heading && !spans.is_empty() {
                        let lvl = heading_level.clamp(1, 6);
                        blocks.push(Block::Heading {
                            level: lvl,
                            spans: core::mem::take(&mut spans),
                        });
                        blocks_count += 1;
                        if blocks_count > MAX_BLOCKS {
                            return Err(ParseError::LimitExceeded {
                                what: "blocks",
                                limit: MAX_BLOCKS as u64,
                            });
                        }
                    } else {
                        spans.clear();
                    }
                    collect_heading = false;
                }
                "subtitle" => {
                    flush_text!();
                    if collect_heading && !spans.is_empty() {
                        let lvl = heading_level.clamp(1, 6);
                        blocks.push(Block::Heading {
                            level: lvl,
                            spans: core::mem::take(&mut spans),
                        });
                        blocks_count += 1;
                        if blocks_count > MAX_BLOCKS {
                            return Err(ParseError::LimitExceeded {
                                what: "blocks",
                                limit: MAX_BLOCKS as u64,
                            });
                        }
                    } else {
                        spans.clear();
                    }
                    collect_heading = false;
                }
                "epigraph" | "cite" => {
                    flush_para!();
                    quote_depth = quote_depth.saturating_sub(1);
                }
                "p" => {
                    if !collect_heading {
                        flush_para!();
                    }
                }
                "v" | "text-author" => {
                    flush_para!();
                }
                "binary" => in_binary = false,
                "emphasis" | "i" => {
                    flush_text!();
                    current_style.italic = false;
                }
                "strong" | "b" => {
                    flush_text!();
                    current_style.bold = false;
                }
                "code" => {
                    flush_text!();
                    current_style.monospace = false;
                }
                "a" => {
                    flush_text!();
                    current_link = None;
                }
                "book-title" | "first-name" | "last-name" | "lang" => {
                    coin = Coin::None;
                }
                _ => {}
            },
            Event::Empty { name, attrs } => {
                element_count += 1;
                if element_count > MAX_ELEMENTS {
                    return Err(ParseError::LimitExceeded {
                        what: "elements",
                        limit: MAX_ELEMENTS as u64,
                    });
                }
                match name.as_str() {
                    "empty-line" => {
                        flush_para!();
                        blocks.push(Block::Paragraph { spans: vec![] });
                        blocks_count += 1;
                        if blocks_count > MAX_BLOCKS {
                            return Err(ParseError::LimitExceeded {
                                what: "blocks",
                                limit: MAX_BLOCKS as u64,
                            });
                        }
                    }
                    "image" => {
                        flush_para!();
                        let src = attr(&attrs, "l:href")
                            .or_else(|| attr(&attrs, "href"))
                            .or_else(|| attr(&attrs, "xlink:href"))
                            .unwrap_or_default();
                        blocks.push(Block::Image {
                            src,
                            alt: String::new(),
                            width: None,
                            height: None,
                        });
                        blocks_count += 1;
                        if blocks_count > MAX_BLOCKS {
                            return Err(ParseError::LimitExceeded {
                                what: "blocks",
                                limit: MAX_BLOCKS as u64,
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    flush_para!();
    if doc.title.is_empty() {
        doc.title = "Untitled".to_string();
    }
    doc.blocks = blocks;
    Ok(doc)
}

fn attr(attrs: &[(String, String)], name: &str) -> Option<String> {
    attrs
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.clone())
}
fn xml_err(e: XmlError) -> ParseError {
    ParseError::InvalidFormat(format!("xml: {e}"))
}
fn collapse_ws(text: &str) -> String {
    let mut out = String::new();
    let mut in_ws = false;
    for c in text.chars() {
        if c.is_whitespace() {
            in_ws = !out.is_empty();
        } else {
            if in_ws {
                out.push(' ');
                in_ws = false;
            }
            out.push(c);
        }
    }
    out
}
fn decode(input: &[u8]) -> Result<Vec<u8>, ParseError> {
    let mut lower = alloc::vec![0u8; input.len()];
    for (i, &b) in input.iter().enumerate() {
        lower[i] = b.to_ascii_lowercase();
    }
    let has = contains(&lower, b"windows-1251")
        || contains(&lower, b"cp1251")
        || contains(&lower, b"cp-1251");
    if has {
        let mut out = String::new();
        for &b in input {
            out.push(cp1251_char(b));
        }
        Ok(out.into_bytes())
    } else {
        match core::str::from_utf8(input) {
            Ok(_) => Ok(input.to_vec()),
            Err(_) => Err(ParseError::InvalidFormat("input is not valid UTF-8".into())),
        }
    }
}
fn contains(hay: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    // `hay` may be shorter than `needle`; slicing it by `needle.len()` would
    // panic. `windows` yields only the valid, in-bounds starting positions.
    hay.windows(needle.len()).any(|w| w == needle)
}
fn cp1251_char(b: u8) -> char {
    match b {
        0x00..=0x7F => b as char,
        0xA8 => '\u{0401}',
        0xB8 => '\u{0451}',
        0xC0..=0xDF => char::from_u32(0x0410 + (b as u32 - 0xC0)).unwrap(),
        0xE0..=0xEF => char::from_u32(0x0430 + (b as u32 - 0xE0)).unwrap(),
        0xF0..=0xFF => char::from_u32(0x0440 + (b as u32 - 0xF0)).unwrap(),
        _ => '\u{FFFD}',
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn small_fb2() -> &'static str {
        r##"<FictionBook><description><title-info><book-title>Test Book</book-title><author><first-name>Ivan</first-name><last-name>Petrov</last-name></author><lang>ru</lang></title-info></description><body><section><title><p>Chapter 1</p></title><p>Hello <strong>world</strong>.</p><empty-line/><subtitle>Sub</subtitle><image l:href="#img1"/></section></body><binary id="img1" content-type="image/png">AAAA</binary></FictionBook>"##
    }
    #[test]
    fn small_document() {
        let doc = parse_fb2(small_fb2().as_bytes()).unwrap();
        assert_eq!(doc.title, "Test Book");
        assert_eq!(doc.author.as_deref(), Some("Ivan Petrov"));
        assert_eq!(doc.language.as_deref(), Some("ru"));
        assert!(doc.blocks.len() >= 4, "got {}", doc.blocks.len());
    }
    #[test]
    fn windows1251_decodes() {
        let head = r##"<FictionBook><description><title-info><book-title>"##;
        let tail = r##"</book-title></title-info></description><body><section><p>Hello</p></section></body></FictionBook>"##;
        let title = "Привет";
        let mut cp: Vec<u8> = Vec::new();
        for ch in title.chars() {
            if (0x0410..=0x042F).contains(&(ch as u32)) {
                cp.push((0xC0 + (ch as u32 - 0x0410)) as u8);
            } else if (0x0430..=0x044F).contains(&(ch as u32)) {
                cp.push((0xE0 + (ch as u32 - 0x0430)) as u8);
            } else if ch == 'Ё' {
                cp.push(0xA8);
            } else if ch == 'ё' {
                cp.push(0xB8);
            } else {
                for b in ch.to_string().as_bytes() {
                    cp.push(*b);
                }
            }
        }
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"<?xml version=\"1.0\" encoding=\"windows-1251\"?>");
        bytes.extend_from_slice(head.as_bytes());
        bytes.extend_from_slice(&cp);
        bytes.extend_from_slice(tail.as_bytes());
        let doc = parse_fb2(&bytes).unwrap();
        assert!(doc.title.contains("Привет"), "title = {:?}", doc.title);
    }
    #[test]
    fn nested_sections() {
        let xml = r##"<FictionBook><body><section><title><p>Outer</p></title><section><title><p>Inner</p></title><p>x</p></section></section></body></FictionBook>"##;
        let doc = parse_fb2(xml.as_bytes()).unwrap();
        assert!(
            doc.blocks
                .iter()
                .any(|b| matches!(b, Block::Heading { .. }))
        );
    }
    #[test]
    fn malformed_xml_rejected() {
        let err = parse_fb2(b"<FictionBook><body><p>oops").unwrap_err();
        assert!(matches!(
            err,
            ParseError::InvalidFormat(_) | ParseError::UnexpectedEof
        ));
    }
    #[test]
    fn over_deep_nesting_rejected() {
        let mut s = String::new();
        s.push_str("<FictionBook><body>");
        for _ in 0..80 {
            s.push_str("<section>");
        }
        s.push_str("<p>x</p>");
        for _ in 0..80 {
            s.push_str("</section>");
        }
        s.push_str("</body></FictionBook>");
        assert!(parse_fb2(s.as_bytes()).is_err());
    }
}
