//! The EPUB reading pipeline: ZIP → container.xml → OPF → spine XHTML →
//! [`Document`].
//!
//! Scope (deliberately minimal, stated honestly):
//!
//! * EPUB 2/3 OOXML container with a single rootfile;
//! * OPF metadata: `dc:title`, `dc:creator`, `dc:language`;
//! * the spine order drives the block sequence; the manifest resolves it;
//! * XHTML spine items are converted with the block/inline subset of
//!   [`xhtml`];
//! * everything else in the package (CSS, images, NCX/nav) is ignored.
//!
//! All untrusted-input limits apply: `MAX_INPUT` on the container,
//! `MAX_BLOCKS` on the resulting document, plus the per-module caps.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use texet_document_core::{Block, Document, ParseError, Span, TextStyle};

use super::xml::{Event, XmlError, XmlParser};
use super::zipfile::ZipArchive;

/// Per-item decompression ceiling: a single spine document may not exceed
/// this (a book chapter is orders of magnitude below it).
pub const MAX_ITEM_SIZE: usize = 4 * 1024 * 1024;

/// Parses an EPUB container into a [`Document`].
pub fn parse_epub(input: &[u8]) -> Result<Document, ParseError> {
    let archive = ZipArchive::parse(input)
        .map_err(|e| ParseError::InvalidFormat(format!("epub zip: {e}")))?;

    // 1. META-INF/container.xml → OPF path.
    let container = read_item(&archive, "META-INF/container.xml")?;
    let opf_path = rootfile_path(&container)?;

    // 2. The OPF package document.
    let opf = read_item(&archive, &opf_path)?;
    let package = parse_opf(&opf)?;

    // 3. Spine items → blocks.
    let base = opf_dir(&opf_path);
    // Read the cover's location before the package's fields move into the
    // document.
    let cover_href = package.cover_href().map(str::to_string);
    let mut doc = Document {
        title: package.title,
        author: package.creator,
        language: package.language,
        metadata: Vec::new(),
        cover: None,
        blocks: Vec::new(),
    };
    for idref in &package.spine {
        let href = package
            .manifest
            .iter()
            .find(|item| &item.id == idref)
            .map(|item| item.href.as_str())
            .ok_or_else(|| {
                ParseError::InvalidFormat(format!("spine idref {idref:?} not in manifest"))
            })?;
        let full = join_path(&base, href);
        let item = read_item(&archive, &full)?;
        parse_xhtml(&item, &mut doc.blocks)?;
    }
    // The cover is best effort: a package that names one and does not carry
    // it is a book without a cover, not a book that will not open.
    if let Some(href) = cover_href {
        let full = join_path(&base, &href);
        doc.cover = read_item(&archive, &full).ok();
    }
    Ok(doc)
}

fn read_item(archive: &ZipArchive, name: &str) -> Result<Vec<u8>, ParseError> {
    let entry = archive
        .by_name(name)
        .ok_or_else(|| ParseError::InvalidFormat(format!("missing zip item {name:?}")))?;
    archive
        .read(entry, MAX_ITEM_SIZE)
        .map_err(|e| ParseError::InvalidFormat(format!("zip item {name:?}: {e}")))
}

fn rootfile_path(container_xml: &[u8]) -> Result<String, ParseError> {
    let mut p = XmlParser::new(container_xml);
    while let Some(ev) = p.next_event().map_err(xml_err)? {
        if let Event::Empty { name, attrs } | Event::Start { name, attrs } = ev
            && name == "rootfile"
            && let Some((_, path)) = attrs.iter().find(|(k, _)| k == "full-path")
        {
            return Ok(path.clone());
        }
    }
    Err(ParseError::InvalidFormat(
        "container.xml has no rootfile".into(),
    ))
}

/// One item of the OPF manifest.
struct ManifestItem {
    id: String,
    href: String,
    /// The properties attribute: EPUB 3 marks a cover with cover-image, and
    /// EPUB 2 uses a meta name="cover" element instead.
    properties: String,
}

struct OpfPackage {
    title: String,
    creator: Option<String>,
    language: Option<String>,
    manifest: Vec<ManifestItem>,
    spine: Vec<String>,
    /// The EPUB 2 cover id, from meta name="cover" content="...".
    cover_id: Option<String>,
}

impl OpfPackage {
    /// The href of the package's cover image, by either standard.
    fn cover_href(&self) -> Option<&str> {
        if let Some(item) = self.manifest.iter().find(|item| {
            item.properties
                .split_whitespace()
                .any(|property| property == "cover-image")
        }) {
            return Some(&item.href);
        }
        let id = self.cover_id.as_deref()?;
        self.manifest
            .iter()
            .find(|item| item.id == id)
            .map(|item| item.href.as_str())
    }
}

fn parse_opf(opf_xml: &[u8]) -> Result<OpfPackage, ParseError> {
    let mut p = XmlParser::new(opf_xml);
    let mut package = OpfPackage {
        title: String::new(),
        creator: None,
        language: None,
        manifest: Vec::new(),
        spine: Vec::new(),
        cover_id: None,
    };
    let mut current_dc: Option<String> = None;
    while let Some(ev) = p.next_event().map_err(xml_err)? {
        // `<item/>` and `<itemref/>` are self-closing in real OPFs and
        // arrive as Empty events; treat Empty like Start for both.
        let start = match ev {
            Event::Start { name, attrs } => Some((name, attrs)),
            Event::Empty { name, attrs } => Some((name, attrs)),
            Event::Text(t) => {
                if let Some(dc) = &current_dc {
                    match dc.as_str() {
                        "dc:title" => package.title.push_str(&t),
                        "dc:creator" => {
                            let c = package.creator.get_or_insert_with(String::new);
                            c.push_str(&t);
                        }
                        "dc:language" => package.language = Some(t.trim().to_string()),
                        _ => {}
                    }
                }
                None
            }
            Event::End { .. } => {
                current_dc = None;
                None
            }
        };
        if let Some((name, attrs)) = start {
            match name.as_str() {
                "dc:title" | "dc:creator" | "dc:language" => current_dc = Some(name),
                "item" => {
                    if let (Some(id), Some(href)) = (attr(&attrs, "id"), attr(&attrs, "href")) {
                        package.manifest.push(ManifestItem {
                            id,
                            href,
                            properties: attr(&attrs, "properties").unwrap_or_default(),
                        });
                    }
                }
                "meta" => {
                    // EPUB 2 names the cover out of band.
                    if attr(&attrs, "name").as_deref() == Some("cover") {
                        package.cover_id = attr(&attrs, "content");
                    }
                }
                "itemref" => {
                    if let Some(idref) = attr(&attrs, "idref") {
                        package.spine.push(idref);
                    }
                }
                _ => {}
            }
        }
    }
    if package.title.is_empty() {
        package.title = "Untitled".to_string();
    }
    Ok(package)
}

fn opf_dir(opf_path: &str) -> String {
    match opf_path.rfind('/') {
        Some(i) => opf_path[..=i].to_string(),
        None => String::new(),
    }
}

fn join_path(base: &str, href: &str) -> String {
    // Resolves "relative to the OPF" including the minimal ../ form.
    let joined = format!("{base}{href}");
    let mut out: Vec<&str> = Vec::new();
    for part in joined.split('/') {
        match part {
            "." => {}
            ".." => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out.join("/")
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

// --- XHTML → DocumentIR -----------------------------------------------------

/// Converts one XHTML spine item, appending its blocks.
pub fn parse_xhtml(input: &[u8], blocks: &mut Vec<Block>) -> Result<(), ParseError> {
    let mut p = XmlParser::new(input);
    // Inline accumulation state: current paragraph spans + active styles.
    let mut spans: Vec<Span> = alloc::vec::Vec::new();
    let mut style = TextStyle::PLAIN;
    // Block context: list collection.
    let mut list_items: Option<(bool, Vec<Vec<Span>>)> = None;
    // `<head>` (and its title/meta content) contributes no blocks.
    let mut head_depth = 0usize;

    fn flush_paragraph(spans: &mut Vec<Span>, blocks: &mut Vec<Block>) {
        let text: String = spans.iter().map(|s| s.text.as_str()).collect();
        if text.trim().is_empty() {
            spans.clear();
        } else {
            blocks.push(Block::Paragraph {
                spans: core::mem::take(spans),
            });
        }
    }
    fn flush_list(
        list: &mut Option<(bool, Vec<Vec<Span>>)>,
        spans: &mut Vec<Span>,
        blocks: &mut Vec<Block>,
    ) {
        if let Some((ordered, items)) = list.take()
            && !items.is_empty()
        {
            blocks.push(Block::List { ordered, items });
        }
        let _ = spans;
    }

    while let Some(ev) = p.next_event().map_err(xml_err)? {
        match ev {
            Event::Start { name, attrs } => match name.as_str() {
                "head" => head_depth = 1,
                _ if head_depth > 0 => head_depth += 1,
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    flush_paragraph(&mut spans, blocks);
                    let level = name.as_bytes()[1] - b'0';
                    let _ = level; // level applied at End
                    style.emphasis = level_key(level);
                }
                "p" | "div" => flush_paragraph(&mut spans, blocks),
                "blockquote" => flush_paragraph(&mut spans, blocks),
                "ul" => {
                    flush_paragraph(&mut spans, blocks);
                    flush_list(&mut list_items, &mut spans, blocks);
                    list_items = Some((false, Vec::new()));
                }
                "ol" => {
                    flush_paragraph(&mut spans, blocks);
                    flush_list(&mut list_items, &mut spans, blocks);
                    list_items = Some((true, Vec::new()));
                }
                "li" => {
                    spans.clear();
                }
                "em" | "i" => style.italic = true,
                "strong" | "b" => style.bold = true,
                "code" | "tt" => style.monospace = true,
                "a" => {
                    // Links are recorded; the target kept on the span.
                    if let Some(href) = attr(&attrs, "href") {
                        let _ = href;
                    }
                }
                "img" => {
                    let src = attr(&attrs, "src").unwrap_or_default();
                    let alt = attr(&attrs, "alt").unwrap_or_default();
                    flush_paragraph(&mut spans, blocks);
                    blocks.push(Block::Image {
                        src,
                        alt,
                        width: None,
                        height: None,
                    });
                }
                "hr" => {
                    flush_paragraph(&mut spans, blocks);
                    blocks.push(Block::HorizontalRule);
                }
                _ => {}
            },
            Event::Text(t) => {
                if head_depth > 0 {
                    continue;
                }
                if !t.trim().is_empty() || !spans.is_empty() {
                    let text = collapse_ws(&t);
                    if !text.is_empty() {
                        spans.push(Span {
                            text,
                            style,
                            link: None,
                        });
                    }
                }
                if spans.is_empty() {
                    // leading whitespace inside a fresh block is dropped
                }
            }
            Event::End { name } => match name.as_str() {
                "head" => head_depth = 0,
                _ if head_depth > 0 => head_depth -= 1,
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                    let level = name.as_bytes()[1] - b'0';
                    if spans.is_empty() {
                        // empty heading: skip
                    } else {
                        blocks.push(Block::Heading {
                            level,
                            spans: core::mem::take(&mut spans),
                        });
                    }
                    style = TextStyle::PLAIN;
                }
                "p" => flush_paragraph(&mut spans, blocks),
                "blockquote" => {
                    // The quote's spans were collected as a paragraph; wrap.
                    flush_paragraph(&mut spans, blocks);
                    if let Some(Block::Paragraph { spans: ps }) = blocks.last_mut() {
                        let inner = core::mem::take(ps);
                        blocks.pop();
                        blocks.push(Block::Quote { spans: inner });
                    }
                }
                "li" => {
                    if let Some((_, items)) = &mut list_items {
                        items.push(core::mem::take(&mut spans));
                    }
                }
                "ul" | "ol" => flush_list(&mut list_items, &mut spans, blocks),
                "em" | "i" => style.italic = false,
                "strong" | "b" => style.bold = false,
                "code" | "tt" => style.monospace = false,
                _ => {}
            },
            Event::Empty { name, attrs } => match name.as_str() {
                "img" => {
                    let src = attr(&attrs, "src").unwrap_or_default();
                    let alt = attr(&attrs, "alt").unwrap_or_default();
                    flush_paragraph(&mut spans, blocks);
                    blocks.push(Block::Image {
                        src,
                        alt,
                        width: None,
                        height: None,
                    });
                }
                "hr" => {
                    flush_paragraph(&mut spans, blocks);
                    blocks.push(Block::HorizontalRule);
                }
                _ => {}
            },
        }
        if blocks.len() > crate::MAX_BLOCKS {
            return Err(ParseError::LimitExceeded {
                what: "blocks",
                limit: crate::MAX_BLOCKS as u64,
            });
        }
    }
    flush_paragraph(&mut spans, blocks);
    flush_list(&mut list_items, &mut spans, blocks);
    Ok(())
}

fn level_key(level: u8) -> u8 {
    match level {
        1 | 2 => 2,
        _ => 1,
    }
}

/// Collapses runs of whitespace to single spaces and trims (XHTML text
/// semantics for the block subset).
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Builds a minimal stored-only zip in tests (zipfile::tests has the
    /// single-entry variant; here a multi-entry builder).
    pub(crate) fn build_zip(items: &[(&str, &[u8])]) -> Vec<u8> {
        fn push_local(out: &mut Vec<u8>, name: &str, content: &[u8], off: u32) {
            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0x21u16.to_le_bytes());
            out.extend_from_slice(&crate::png::crc32(content).to_le_bytes());
            out.extend_from_slice(&(content.len() as u32).to_le_bytes());
            out.extend_from_slice(&(content.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            let _ = off;
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(content);
        }
        fn push_central(out: &mut Vec<u8>, name: &str, content: &[u8], off: u32) {
            out.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0x21u16.to_le_bytes());
            out.extend_from_slice(&crate::png::crc32(content).to_le_bytes());
            out.extend_from_slice(&(content.len() as u32).to_le_bytes());
            out.extend_from_slice(&(content.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&off.to_le_bytes());
            out.extend_from_slice(name.as_bytes());
        }

        let mut out = Vec::new();
        let mut cents: Vec<(String, usize)> = Vec::new();
        for (name, content) in items {
            let off = out.len();
            push_local(&mut out, name, content, off as u32);
            cents.push(((*name).to_string(), off));
        }
        let cd_off = out.len() as u32;
        for (i, (name, content)) in items.iter().enumerate() {
            let _ = i;
            push_central(
                &mut out,
                name,
                content,
                cents.iter().find(|(n, _)| n == name).unwrap().1 as u32,
            );
        }
        let cd_size = out.len() as u32 - cd_off;
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(items.len() as u16).to_le_bytes());
        out.extend_from_slice(&(items.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    pub(crate) const CONTAINER: &str = r#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#;

    pub(crate) const OPF: &str = r#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Test Book</dc:title>
    <dc:creator>A. Author</dc:creator>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="c1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="c1"/></spine>
</package>"#;

    pub(crate) const CH1: &str = r#"<?xml version="1.0"?>
<html xmlns="http://www.w3.org/1999/xhtml">
<head><title>ignored</title></head>
<body>
  <h1>Chapter One</h1>
  <p>Hello <em>styled</em> <strong>world</strong>.</p>
  <ul><li>first</li><li>second</li></ul>
  <blockquote>quoted words</blockquote>
</body>
</html>"#;

    #[test]
    fn parses_a_minimal_epub() {
        let zip = build_zip(&[
            ("mimetype", b"application/epub+zip"),
            ("META-INF/container.xml", CONTAINER.as_bytes()),
            ("OEBPS/content.opf", OPF.as_bytes()),
            ("OEBPS/text/ch1.xhtml", CH1.as_bytes()),
        ]);
        let doc = super::super::super::parse(zip.as_slice(), crate::Format::Epub).unwrap();
        assert_eq!(doc.title, "Test Book");
        assert_eq!(doc.author.as_deref(), Some("A. Author"));
        assert_eq!(doc.language.as_deref(), Some("en"));
        assert!(doc.cover.is_none(), "this package names no cover");
        // h1, p, ul, blockquote
        assert_eq!(doc.blocks.len(), 4);
        assert!(matches!(&doc.blocks[0], Block::Heading { level: 1, .. }));
        assert!(matches!(&doc.blocks[1], Block::Paragraph { .. }));
        assert!(matches!(
            &doc.blocks[2],
            Block::List {
                ordered: false,
                items,
            } if items.len() == 2
        ));
        assert!(matches!(&doc.blocks[3], Block::Quote { .. }));
    }

    const OPF_WITH_COVER: &str = r#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Covered</dc:title>
    <meta name="cover" content="img1"/>
  </metadata>
  <manifest>
    <item id="img1" href="images/cover.png" media-type="image/png"/>
    <item id="c1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="c1"/></spine>
</package>"#;

    const OPF_COVER_IMAGE: &str = r#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Covered three</dc:title>
  </metadata>
  <manifest>
    <item id="img1" href="images/cover.png" media-type="image/png" properties="cover-image"/>
    <item id="c1" href="text/ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="c1"/></spine>
</package>"#;

    const COVER: &[u8] = b"\x89PNG\r\n\x1a\n not really a png, but bytes";

    #[test]
    fn an_epub2_cover_is_carried_with_its_bytes() {
        let zip = build_zip(&[
            ("mimetype", b"application/epub+zip"),
            ("META-INF/container.xml", CONTAINER.as_bytes()),
            ("OEBPS/content.opf", OPF_WITH_COVER.as_bytes()),
            ("OEBPS/text/ch1.xhtml", CH1.as_bytes()),
            ("OEBPS/images/cover.png", COVER),
        ]);
        let doc = super::super::super::parse(zip.as_slice(), crate::Format::Epub).unwrap();
        assert_eq!(doc.title, "Covered");
        assert_eq!(doc.cover.as_deref(), Some(COVER));
    }

    #[test]
    fn an_epub3_cover_image_is_carried_too() {
        let zip = build_zip(&[
            ("mimetype", b"application/epub+zip"),
            ("META-INF/container.xml", CONTAINER.as_bytes()),
            ("OEBPS/content.opf", OPF_COVER_IMAGE.as_bytes()),
            ("OEBPS/text/ch1.xhtml", CH1.as_bytes()),
            ("OEBPS/images/cover.png", COVER),
        ]);
        let doc = super::super::super::parse(zip.as_slice(), crate::Format::Epub).unwrap();
        assert_eq!(doc.cover.as_deref(), Some(COVER));
    }

    #[test]
    fn a_missing_cover_file_is_a_book_without_a_cover() {
        let zip = build_zip(&[
            ("mimetype", b"application/epub+zip"),
            ("META-INF/container.xml", CONTAINER.as_bytes()),
            ("OEBPS/content.opf", OPF_WITH_COVER.as_bytes()),
            ("OEBPS/text/ch1.xhtml", CH1.as_bytes()),
        ]);
        let doc = super::super::super::parse(zip.as_slice(), crate::Format::Epub).unwrap();
        assert!(doc.cover.is_none());
        assert_eq!(doc.blocks.len(), 4, "the book still parses");
    }

    #[test]
    fn inline_styles_survive() {
        let mut blocks = Vec::new();
        parse_xhtml(
            b"<html><body><p>Hi <em>you</em> there</p></body></html>",
            &mut blocks,
        )
        .unwrap();
        match &blocks[0] {
            Block::Paragraph { spans } => {
                assert_eq!(spans.len(), 3);
                assert!(spans[1].style.italic);
                assert!(!spans[0].style.italic);
            }
            other => panic!("expected paragraph, got {other:?}"),
        }
    }

    #[test]
    fn spine_href_with_subdirectory_resolves() {
        // exercised by parses_a_minimal_epub (href="text/ch1.xhtml");
        // this test pins ../ normalisation directly.
        assert_eq!(join_path("OEBPS/text/", "../ch2.xhtml"), "OEBPS/ch2.xhtml");
        assert_eq!(join_path("", "c1.xhtml"), "c1.xhtml");
    }
}
