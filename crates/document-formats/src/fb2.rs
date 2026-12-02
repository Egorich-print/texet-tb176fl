//! FictionBook 2 (FB2) parser.
use crate::cp1251::cp1251_char;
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

/// The most base64 text kept while looking for a cover: a large photograph.
const MAX_BINARY_TEXT: usize = 4 * 1024 * 1024;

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
    let mut binary_id: Option<String> = None;
    let mut binary_text = String::new();
    let mut in_coverpage = false;
    let mut cover_id: Option<String> = None;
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
                        let src = attr(&attrs, "l:href")
                            .or_else(|| attr(&attrs, "href"))
                            .or_else(|| attr(&attrs, "xlink:href"))
                            .unwrap_or_default();
                        if in_coverpage {
                            // The cover page does not draw: it names the
                            // binary that holds the picture.
                            cover_id = Some(src.trim_start_matches('#').to_string());
                            continue;
                        }
                        flush_para!();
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
                    "coverpage" => in_coverpage = true,
                    "binary" => {
                        flush_para!();
                        in_binary = true;
                        binary_id = attr(&attrs, "id");
                        binary_text.clear();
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
                    // The parser only needs one binary: the cover's. It is
                    // decoded at the binary's end, and the bound is a base64
                    // text's worth of a large photograph.
                    if binary_text.len() < MAX_BINARY_TEXT {
                        binary_text.push_str(&t);
                    }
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
                "binary" => {
                    in_binary = false;
                    if let Some(id) = binary_id.take()
                        && cover_id.as_deref() == Some(id.as_str())
                        && doc.cover.is_none()
                    {
                        doc.cover = decode_base64(&binary_text);
                    }
                    binary_text.clear();
                }
                "coverpage" => in_coverpage = false,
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
                    // A self-closing <image/> arrives here, not in the Start
                    // arm: the cover page's one must name the binary rather
                    // than become a block.
                    "image" if in_coverpage => {
                        let src = attr(&attrs, "l:href")
                            .or_else(|| attr(&attrs, "href"))
                            .or_else(|| attr(&attrs, "xlink:href"))
                            .unwrap_or_default();
                        cover_id = Some(src.trim_start_matches('#').to_string());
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
            // The whole table, punctuation included: « » „ “ ” – — … № used
            // to arrive as replacement characters (E-347).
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

/// Decodes base64, the encoding FB2 stores its pictures in.
///
/// Whitespace is skipped (real files wrap it), padding ends the input, and a
/// character outside the alphabet makes the whole thing `None` — a cover is
/// not worth guessing at.
fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for byte in input.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn small_fb2() -> &'static str {
        r##"<FictionBook><description><title-info><book-title>Test Book</book-title><author><first-name>Ivan</first-name><last-name>Petrov</last-name></author><lang>ru</lang></title-info></description><body><section><title><p>Chapter 1</p></title><p>Hello <strong>world</strong>.</p><empty-line/><subtitle>Sub</subtitle><image l:href="#img1"/></section></body><binary id="img1" content-type="image/png">AAAA</binary></FictionBook>"##
    }
    #[test]
    fn an_fb2_cover_is_decoded_from_its_binary() {
        let xml = r##"<FictionBook><description><title-info><book-title>With a cover</book-title><coverpage><image l:href="#cover"/></coverpage></title-info></description><body><section><p>Text.</p></section></body><binary id="cover" content-type="image/png">aGVsbG8=</binary></FictionBook>"##;
        let doc = super::parse_fb2(xml.as_bytes()).expect("the book parses");
        assert_eq!(doc.title, "With a cover");
        assert_eq!(
            doc.cover.as_deref(),
            Some(&b"hello"[..]),
            "the cover is the decoded binary"
        );
        assert_eq!(doc.blocks.len(), 1, "the body still has its paragraph");
    }

    #[test]
    fn a_cover_id_without_its_binary_is_no_cover() {
        let xml = r##"<FictionBook><description><title-info><book-title>No cover</book-title><coverpage><image l:href="#missing"/></coverpage></title-info></description><body><section><p>Text.</p></section></body></FictionBook>"##;
        let doc = super::parse_fb2(xml.as_bytes()).expect("the book parses");
        assert!(doc.cover.is_none());
        assert_eq!(doc.blocks.len(), 1);
    }

    #[test]
    fn base64_survives_wrapping_and_refuses_rubbish() {
        assert_eq!(
            super::decode_base64("aGVs\n bG8=").as_deref(),
            Some(&b"hello"[..])
        );
        assert!(super::decode_base64("!!!!").is_none());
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
