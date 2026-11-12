//! The XML pull-parser, checked against what the XML specification says —
//! and, from the outside, against **expat**.
//!
//! The parser's own unit tests could only compare it with itself. The
//! oracle in `scripts/check-xml-reference.py` compares it with Python's
//! own `xml.etree.ElementTree` (expat) over a corpus of documents, and
//! that comparison found two real defects:
//!
//! * **CDATA was decoded.** CDATA content is character data, not markup:
//!   `<![CDATA[&amp;]]>` is the five characters `&amp;` and not `&`
//!   (XML 1.0 §2.4). The parser used to decode it — and it *refused* a
//!   CDATA section that carried a bare `&`.
//! * **The prolog was handed out as text.** The whitespace between the XML
//!   declaration and the root element is "misc", not content, and expat
//!   does not report it as text.
//!
//! Both are pinned below, together with the behaviours the oracle
//! confirmed and the places where the parser is deliberately more lenient
//! than the specification (each of them named, none of them silent).

use texet_document_formats::epub::xml::{Event, XmlError, XmlParser};

/// Every event of a document, or the error that stopped it.
fn collect(document: &[u8]) -> Result<Vec<Event>, XmlError> {
    let mut parser = XmlParser::new(document);
    let mut events = Vec::new();
    loop {
        match parser.next_event()? {
            Some(event) => events.push(event),
            None => return Ok(events),
        }
    }
}

/// The document's text, with the runs joined.
fn text_of(document: &[u8]) -> String {
    collect(document)
        .expect("the document must parse")
        .iter()
        .filter_map(|event| match event {
            Event::Text(text) => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// The document's elements, in order.
fn names_of(document: &[u8]) -> Vec<String> {
    collect(document)
        .expect("the document must parse")
        .iter()
        .filter_map(|event| match event {
            Event::Start { name, .. } | Event::Empty { name, .. } | Event::End { name } => {
                Some(name.clone())
            }
            _ => None,
        })
        .collect()
}

// --- CDATA: literal, as the specification says ------------------------------

#[test]
fn cdata_content_is_literal() {
    // The defect: the entities inside a CDATA section were decoded.
    let text = text_of(b"<t><![CDATA[&amp;]]></t>");
    assert_eq!(text, "&amp;", "CDATA content is character data, not markup");
}

#[test]
fn cdata_carries_markup_and_a_bare_ampersand() {
    // The defect, the other side: a CDATA section with a bare `&` made the
    // parser *refuse the whole document*.
    let text = text_of(b"<t><![CDATA[plain <b>markup</b> & ampersand]]></t>");
    assert_eq!(text, "plain <b>markup</b> & ampersand");
}

#[test]
fn the_text_around_a_cdata_section_is_still_decoded() {
    let text = text_of(b"<t>a&amp;<![CDATA[&amp;]]>b&amp;</t>");
    assert_eq!(text, "a&&amp;b&", "only the CDATA section is literal");
}

#[test]
fn cdata_numeric_references_are_literal_too() {
    let text = text_of(b"<t><![CDATA[&#8212; &#x2014;]]></t>");
    assert_eq!(text, "&#8212; &#x2014;");
}

// --- The entities ------------------------------------------------------------

#[test]
fn the_five_predefined_entities_are_decoded() {
    let text = text_of(b"<t>&amp;&lt;&gt;&quot;&apos;</t>");
    assert_eq!(text, "&<>\"'");
}

#[test]
fn the_numeric_references_are_decoded() {
    let text = text_of(b"<t>&#65;&#8212;&#x41;&#x2014;</t>");
    assert_eq!(text, "A\u{2014}A\u{2014}");
}

#[test]
fn an_entity_in_an_attribute_value_is_decoded() {
    let events = collect(b"<t a=\"&amp;&#8212;\"/>").expect("the document must parse");
    match &events[0] {
        Event::Empty { attrs, .. } => {
            assert_eq!(attrs, &[("a".to_string(), "&\u{2014}".to_string())]);
        }
        other => panic!("expected an empty element, got {other:?}"),
    }
}

#[test]
fn an_unknown_entity_is_refused() {
    assert!(matches!(
        collect(b"<t>&nbsp;</t>"),
        Err(XmlError::Malformed("unknown entity"))
    ));
}

#[test]
fn an_unterminated_entity_is_refused() {
    assert!(matches!(
        collect(b"<t>&amp</t>"),
        Err(XmlError::Malformed("unterminated entity"))
    ));
}

// --- The names, the attributes and the markup --------------------------------

#[test]
fn a_prefixed_name_is_not_resolved() {
    // Namespaces are not resolved: the prefix stays part of the name.
    let events = collect(b"<dc:title xmlns:dc=\"urn:x\">t</dc:title>").expect("the document");
    match &events[0] {
        Event::Start { name, attrs } => {
            assert_eq!(name, "dc:title");
            assert_eq!(
                attrs,
                &[("xmlns:dc".to_string(), "urn:x".to_string())],
                "the declaration is an attribute like any other"
            );
        }
        other => panic!("expected a start event, got {other:?}"),
    }
}

#[test]
fn the_attributes_keep_their_order_and_both_quote_styles() {
    let events = collect(b"<t a=\"1\" b='2' c=\"3\"/>").expect("the document must parse");
    match &events[0] {
        Event::Empty { attrs, .. } => assert_eq!(
            attrs,
            &[
                ("a".to_string(), "1".to_string()),
                ("b".to_string(), "2".to_string()),
                ("c".to_string(), "3".to_string()),
            ]
        ),
        other => panic!("expected an empty element, got {other:?}"),
    }
}

#[test]
fn a_self_closing_tag_is_one_event() {
    let events = collect(b"<t><a/></t>").expect("the document must parse");
    assert_eq!(events.len(), 3);
    assert!(matches!(&events[1], Event::Empty { name, .. } if name == "a"));
}

#[test]
fn the_comments_and_the_processing_instructions_are_skipped() {
    let events = collect(b"<?xml version=\"1.0\"?><!-- c --><?pi data?><t>a<!-- c -->b</t>")
        .expect("the document must parse");
    // The comment is markup, so it breaks the run of character data: the
    // parser hands out "a" and "b" as two runs. The oracle coalesces the
    // runs on **both** sides before comparing them, because the XML data
    // model says the element's text is "ab".
    assert_eq!(
        events,
        vec![
            Event::Start {
                name: "t".to_string(),
                attrs: Vec::new(),
            },
            Event::Text("a".to_string()),
            Event::Text("b".to_string()),
            Event::End {
                name: "t".to_string(),
            },
        ]
    );
}

#[test]
fn a_doctype_is_skipped() {
    let events = collect(b"<!DOCTYPE t><t/>").expect("the document must parse");
    assert_eq!(events.len(), 1);
    assert!(matches!(&events[0], Event::Empty { name, .. } if name == "t"));
}

#[test]
fn the_whitespace_inside_the_root_is_content() {
    let text = text_of(b"<t>\n  <a/>\n</t>");
    assert_eq!(text, "\n  \n");
}

#[test]
fn the_whitespace_of_the_prolog_is_not_content() {
    // The defect: the prolog's whitespace was handed out as a text run.
    let text = text_of(b"<?xml version=\"1.0\"?>\n<t/>\n");
    assert_eq!(text, "", "the prolog is 'misc', not content");
    let events = collect(b"<?xml version=\"1.0\"?>\n<t/>\n").expect("the document");
    assert_eq!(events.len(), 1, "one element and nothing else: {events:?}");
}

#[test]
fn the_cyrillic_text_survives() {
    let text = text_of("<t>«Дар» — № 1, и всё же…</t>".as_bytes());
    assert_eq!(text, "«Дар» — № 1, и всё же…");
}

// --- The places where the parser is deliberately more lenient ----------------
//
// Each of these is a divergence from expat, measured by
// `scripts/check-xml-reference.py` and named in its allowlist. They are
// pinned here so that a change to any of them is a change on purpose.

#[test]
fn a_name_may_start_with_a_digit() {
    // Expat refuses this; the parser is lenient here.
    let events = collect(b"<1a/>").expect("the document must parse");
    assert!(matches!(&events[0], Event::Empty { name, .. } if name == "1a"));
}

#[test]
fn an_end_tag_need_not_match_the_open_start_tag() {
    // Expat refuses this; the parser is lenient here.
    let events = collect(b"<a><b></a></b>").expect("the document must parse");
    assert_eq!(
        names_of(b"<a><b></a></b>"),
        vec![
            "a".to_string(),
            "b".to_string(),
            "a".to_string(),
            "b".to_string()
        ]
    );
    assert_eq!(events.len(), 4);
}

#[test]
fn the_same_attribute_twice_is_accepted() {
    // Expat refuses this; the parser is lenient here.
    let events = collect(b"<a x=\"1\" x=\"2\"/>").expect("the document must parse");
    match &events[0] {
        Event::Empty { attrs, .. } => assert_eq!(attrs.len(), 2),
        other => panic!("expected an empty element, got {other:?}"),
    }
}

#[test]
fn an_undeclared_prefix_is_accepted() {
    // Expat refuses this; the parser does not resolve namespaces at all.
    let events = collect(b"<dc:title>x</dc:title>").expect("the document must parse");
    assert!(matches!(&events[0], Event::Start { name, .. } if name == "dc:title"));
}

// --- The rules the parser refuses -------------------------------------------

#[test]
fn an_unquoted_attribute_value_is_refused() {
    assert!(matches!(
        collect(b"<a b=c></a>"),
        Err(XmlError::Malformed("unquoted attribute"))
    ));
}

#[test]
fn an_attribute_without_a_value_is_refused() {
    assert!(matches!(
        collect(b"<a b></a>"),
        Err(XmlError::Malformed("attribute without value"))
    ));
}

#[test]
fn a_bad_end_tag_is_refused() {
    assert!(matches!(
        collect(b"<a></a"),
        Err(XmlError::Malformed("bad end tag"))
    ));
}

#[test]
fn a_bad_self_close_is_refused() {
    assert!(matches!(
        collect(b"<a /x></a>"),
        Err(XmlError::Malformed("bad self-close"))
    ));
}

#[test]
fn a_missing_name_is_refused() {
    assert!(matches!(
        collect(b"<>"),
        Err(XmlError::Malformed("expected a name"))
    ));
}

#[test]
fn too_many_attributes_are_refused() {
    let mut document = String::from("<a");
    for index in 0..300 {
        document.push_str(&format!(" a{index}=\"{index}\""));
    }
    document.push_str("/>");
    assert!(matches!(
        collect(document.as_bytes()),
        Err(XmlError::Malformed("too many attributes"))
    ));
}

#[test]
fn an_unclosed_element_is_refused() {
    assert!(matches!(collect(b"<a><b>"), Err(XmlError::UnexpectedEof)));
}

#[test]
fn an_unterminated_cdata_is_refused() {
    assert!(matches!(
        collect(b"<a><![CDATA[text"),
        Err(XmlError::UnexpectedEof)
    ));
}

#[test]
fn the_nesting_is_capped() {
    let mut document = String::new();
    for _ in 0..80 {
        document.push_str("<a>");
    }
    assert!(matches!(
        collect(document.as_bytes()),
        Err(XmlError::NestingTooDeep)
    ));
}

#[test]
fn the_token_length_is_capped() {
    let mut document = String::from("<a>");
    document.push_str(&"x".repeat(70 * 1024));
    document.push_str("</a>");
    assert!(matches!(
        collect(document.as_bytes()),
        Err(XmlError::TokenTooLong)
    ));
}

// --- The corpus --------------------------------------------------------------

#[test]
fn the_corpus_document_with_cdata_keeps_its_content_literal() {
    // The corpus file the oracle compares — the one that caught the defect.
    let document = include_bytes!("fixtures/xml/cdata-entities.xml");
    let text = text_of(document);
    assert!(text.contains("&amp;"), "the text is {text:?}");
    assert!(text.contains("&#8212;"), "the text is {text:?}");
    assert!(!text.contains('\u{2014}'), "the text is {text:?}");
}

#[test]
fn the_corpus_container_document_is_read_as_the_opf_reader_reads_it() {
    // `META-INF/container.xml` out of the repository's own EPUB fixture.
    let document = include_bytes!("fixtures/xml/container.xml");
    let names = names_of(document);
    assert_eq!(
        names,
        vec![
            "container".to_string(),
            "rootfiles".to_string(),
            "rootfile".to_string(),
            "rootfiles".to_string(),
            "container".to_string(),
        ]
    );
}

#[test]
fn the_corpus_opf_document_keeps_its_prefixed_names() {
    // `OEBPS/content.opf` out of the repository's own EPUB fixture.
    let document = include_bytes!("fixtures/xml/content.opf");
    let names = names_of(document);
    assert!(names.iter().any(|name| name == "dc:title"));
    assert!(names.iter().any(|name| name == "dc:creator"));
    assert!(names.iter().any(|name| name == "itemref"));
}
