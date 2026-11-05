//! The reader's own structures: the table of contents and the search.
//!
//! These sit on top of the DocumentIR and belong to the *reader* rather
//! than to any one format: a book's contents and a book's search are the
//! same questions whichever parser produced the document.
//!
//! The table of contents is built from the document's headings. The page
//! numbers are filled in later, by the paginator, which is the only thing
//! that knows where a heading landed — so an entry's page is optional, and
//! an outline without pagination is still an outline.

use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::{Block, Document};

/// One entry of a table of contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocEntry {
    /// The heading's level. `1` is the document's top heading; a level `n`
    /// heading sits under the nearest level `n - 1` heading above it.
    pub level: u8,
    /// The heading's text.
    pub text: String,
    /// The page the heading starts on, once the document has been paginated.
    pub page: Option<u32>,
}

/// A document's table of contents.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TableOfContents {
    /// The entries, in the order the headings appear.
    pub entries: Vec<TocEntry>,
}

impl TableOfContents {
    /// The document's outline, without page numbers.
    ///
    /// The page numbers are the paginator's to give: it is the only thing
    /// that knows where a heading landed.
    pub fn from_document(document: &Document) -> Self {
        let mut entries = Vec::new();
        for block in &document.blocks {
            if let Block::Heading { level, spans } = block {
                let mut text = String::new();
                for span in spans {
                    text.push_str(&span.text);
                }
                entries.push(TocEntry {
                    level: *level,
                    text,
                    page: None,
                });
            }
        }
        TableOfContents { entries }
    }

    /// Whether the document has no headings at all.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The entries no deeper than `level`.
    ///
    /// A reader shows the top of the book and lets the reader open the
    /// chapters; a level cap is how the depth is chosen.
    pub fn at_depth(&self, level: u8) -> impl Iterator<Item = &TocEntry> {
        self.entries.iter().filter(move |e| e.level <= level)
    }

    /// The entries under the entry at `index` — the chapter's own
    /// subsections.
    ///
    /// The subsections are the entries that follow it and are deeper than
    /// it, up to the next entry at its own level or shallower.
    pub fn children_of(&self, index: usize) -> &[TocEntry] {
        let Some(entry) = self.entries.get(index) else {
            return &[];
        };
        let level = entry.level;
        let start = index + 1;
        let mut end = start;
        while end < self.entries.len() && self.entries[end].level > level {
            end += 1;
        }
        &self.entries[start..end]
    }
}

/// One match of a search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchMatch {
    /// The index of the block the match is in.
    pub block: usize,
    /// The match's text.
    pub text: String,
    /// The character offset of the match within the block's text.
    pub offset: usize,
}

/// One match of a **text** search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextMatch {
    /// The match's text, as it appears in the searched text.
    pub text: String,
    /// The byte offset of the match within the searched text.
    pub offset: usize,
}

/// Searches a plain text for `needle`.
///
/// This is the matching itself, on a caller's text rather than on a
/// document's blocks — so a caller that holds text (a rendered page, a
/// panel's label, a line of a book) uses the *same* search as the document
/// search and not a second implementation that could drift from it.
///
/// The search is **case-insensitive** and works on characters rather than
/// bytes, so it finds a Cyrillic or accented word the same way it finds an
/// ASCII one.
///
/// The offsets are **byte** offsets into the searched text.
pub fn search_text(haystack: &str, needle: &str) -> Vec<TextMatch> {
    find_all(haystack, needle)
        .into_iter()
        .map(|(offset, length)| TextMatch {
            text: haystack[offset..offset + length].to_string(),
            offset,
        })
        .collect()
}

/// Searches a document for `needle`.
///
/// The search is **case-insensitive** and works on characters rather than
/// bytes, so it finds a Cyrillic or accented word the same way it finds an
/// ASCII one. It is a plain substring search over the document's blocks —
/// no regular expressions, no stemming, no index: a reader's find is a
/// find.
///
/// The blocks are searched in order, and a block yields one match per
/// occurrence, so the caller can say "3 of 17" without counting again.
///
/// The offsets are **byte** offsets into the block's text, which is what a
/// caller needs to highlight the match.
pub fn search(document: &Document, needle: &str) -> Vec<SearchMatch> {
    let mut out = Vec::new();
    if needle.is_empty() {
        return out;
    }
    for (index, block) in document.blocks.iter().enumerate() {
        let text = block_text(block);
        for m in search_text(&text, needle) {
            out.push(SearchMatch {
                block: index,
                text: m.text,
                offset: m.offset,
            });
        }
    }
    out
}

/// A character's lowercase form, if it has a single one.
///
/// Some characters lower to a *sequence* ("İ" lowers to "i" plus a dot).
/// Such a character is compared as itself, so the search stays
/// well-defined rather than pretending the sequence is one character.
fn lower(c: char) -> char {
    let mut lowered = c.to_lowercase();
    match (lowered.next(), lowered.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

/// Every occurrence of `needle` in `haystack`, as byte offsets and lengths.
///
/// The comparison is per character, so the offsets are exact even when the
/// text is not ASCII — lowercasing the whole string first would shift
/// them.
fn find_all(haystack: &str, needle: &str) -> Vec<(usize, usize)> {
    let wanted: Vec<char> = needle.chars().map(lower).collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let chars: Vec<(char, usize)> = haystack.char_indices().map(|(i, c)| (c, i)).collect();
    let mut out = Vec::new();
    for start in 0..chars.len() {
        if start + wanted.len() > chars.len() {
            break;
        }
        let matches = chars[start..start + wanted.len()]
            .iter()
            .zip(&wanted)
            .all(|((c, _), want)| lower(*c) == *want);
        if !matches {
            continue;
        }
        let byte_start = chars[start].1;
        let byte_end = if start + wanted.len() < chars.len() {
            chars[start + wanted.len()].1
        } else {
            haystack.len()
        };
        out.push((byte_start, byte_end - byte_start));
    }
    out
}

/// The plain text of a block.
fn block_text(block: &Block) -> String {
    let mut text = String::new();
    match block {
        Block::Heading { spans, .. } | Block::Paragraph { spans } | Block::Quote { spans } => {
            for span in spans {
                text.push_str(&span.text);
            }
        }
        Block::List { items, .. } => {
            for item in items {
                for span in item {
                    text.push_str(&span.text);
                    text.push(' ');
                }
                text.push('\n');
            }
        }
        Block::Code { text: code, .. } => text.push_str(code),
        Block::Table { rows, .. } => {
            for row in rows {
                for cell in row {
                    for span in &cell.spans {
                        text.push_str(&span.text);
                    }
                    text.push(' ');
                }
                text.push('\n');
            }
        }
        Block::Image { alt, .. } => text.push_str(alt),
        Block::HorizontalRule => {}
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Document, Span};
    use alloc::vec;

    fn document() -> Document {
        let mut doc = Document::new();
        doc.blocks.push(Block::Heading {
            level: 1,
            spans: vec![Span::plain("The teXet TB-176FL")],
        });
        doc.blocks.push(Block::Paragraph {
            spans: vec![Span::plain("A reader on electronic paper.")],
        });
        doc.blocks.push(Block::Heading {
            level: 2,
            spans: vec![Span::plain("The panel")],
        });
        doc.blocks.push(Block::Paragraph {
            spans: vec![Span::plain("Six hundred by eight hundred.")],
        });
        doc.blocks.push(Block::Heading {
            level: 3,
            spans: vec![Span::plain("The waveform")],
        });
        doc.blocks.push(Block::Heading {
            level: 2,
            spans: vec![Span::plain("The software")],
        });
        doc
    }

    #[test]
    fn the_table_of_contents_lists_the_headings_in_order() {
        let toc = TableOfContents::from_document(&document());
        assert_eq!(toc.entries.len(), 4);
        assert_eq!(toc.entries[0].text, "The teXet TB-176FL");
        assert_eq!(toc.entries[0].level, 1);
        assert_eq!(toc.entries[1].text, "The panel");
        assert_eq!(toc.entries[1].level, 2);
        assert_eq!(toc.entries[3].text, "The software");
        assert!(toc.entries.iter().all(|e| e.page.is_none()));
    }

    #[test]
    fn a_depth_caps_how_deep_the_outline_shows() {
        let toc = TableOfContents::from_document(&document());
        assert_eq!(toc.at_depth(1).count(), 1);
        assert_eq!(toc.at_depth(2).count(), 3);
        assert_eq!(toc.at_depth(3).count(), 4);
    }

    #[test]
    fn an_entry_knows_its_subsections() {
        let toc = TableOfContents::from_document(&document());
        // "The panel" (level 2) has one subsection: "The waveform".
        assert_eq!(toc.children_of(1).len(), 1);
        assert_eq!(toc.children_of(1)[0].text, "The waveform");
        // The top heading (level 1) has everything under it: the panel
        // chapter, the waveform under it, and the software chapter.
        assert_eq!(toc.children_of(0).len(), 3);
        assert_eq!(toc.children_of(0)[0].text, "The panel");
        assert_eq!(toc.children_of(0)[1].text, "The waveform");
        assert_eq!(toc.children_of(0)[2].text, "The software");
    }

    #[test]
    fn the_search_is_case_insensitive() {
        let doc = document();
        // "panel" occurs once — in the chapter's heading.
        assert_eq!(search(&doc, "panel").len(), 1);
        assert_eq!(search(&doc, "PANEL").len(), 1);
        assert_eq!(search(&doc, "PaNeL").len(), 1);
        assert_eq!(search(&doc, "waveform").len(), 1);
        assert!(search(&doc, "nothing here").is_empty());
    }

    #[test]
    fn the_search_offsets_point_at_the_match() {
        let doc = document();
        // "Six hundred by eight hundred." — the word occurs twice.
        let found = search(&doc, "hundred");
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].block, 3);
        assert_eq!(found[1].block, 3);
        assert_eq!(found[0].text, "hundred");
        // The offset is a byte offset into the block's own text.
        let block_text = block_text(&doc.blocks[3]);
        assert_eq!(&block_text[found[0].offset..found[0].offset + 7], "hundred");
        assert_eq!(&block_text[found[1].offset..found[1].offset + 7], "hundred");
        assert!(
            found[0].offset < found[1].offset,
            "the matches are in order"
        );
    }

    #[test]
    fn the_search_finds_cyrillic() {
        let mut doc = Document::new();
        doc.blocks.push(Block::Paragraph {
            spans: vec![Span::plain("Электронная бумага")],
        });
        assert_eq!(search(&doc, "электронная").len(), 1);
        assert_eq!(search(&doc, "ЭЛЕКТРОННАЯ").len(), 1);
        assert_eq!(search(&doc, "бумага").len(), 1);
        assert!(search(&doc, "бумаге").is_empty());
    }

    #[test]
    fn an_empty_needle_finds_nothing() {
        let doc = document();
        assert!(search(&doc, "").is_empty());
    }

    #[test]
    fn the_text_search_finds_the_same_thing_as_the_document_search() {
        let haystack = "Электронная бумага и electronic paper";
        let hits = search_text(haystack, "бумага");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].text, "бумага");
        // The offset is a byte offset into the searched text.
        assert_eq!(
            &haystack[hits[0].offset..hits[0].offset + hits[0].text.len()],
            "бумага"
        );
        // Case does not matter, exactly as in the document search.
        assert_eq!(search_text(haystack, "БУМАГА").len(), 1);
        assert_eq!(search_text(haystack, "paper").len(), 1);
        assert!(search_text(haystack, "nothing here").is_empty());
        assert!(search_text(haystack, "").is_empty());
    }

    #[test]
    fn the_text_search_finds_every_occurrence() {
        let hits = search_text("panel panel panel", "panel");
        assert_eq!(hits.len(), 3);
        assert_eq!(
            hits.iter()
                .map(|h| h.offset)
                .collect::<alloc::vec::Vec<_>>(),
            alloc::vec![0, 6, 12]
        );
    }
}
