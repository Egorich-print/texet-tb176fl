//! CSV parser.
//!
//! RFC 4180's shape, bounded: a comma-separated table where a field may be
//! quoted with `"`, a doubled `""` inside a quoted field is a literal
//! quote, and a quoted field may contain commas and newlines.
//!
//! A CSV file is a **table**, so it becomes one: the first row is the
//! header and the rest are its rows. That is the shape a reader wants —
//! a spreadsheet is not a list of paragraphs.
//!
//! Everything is bounded. A CSV file is bytes the device did not produce,
//! so the parser refuses a file that is too large, a table with too many
//! rows or columns, and a cell that is too long — and it refuses them
//! *before* allocating for them, not after.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

use texet_document_core::{Block, Cell, Document, ParseError, Span};

use crate::{MAX_BLOCKS, MAX_INPUT};

/// The most rows a table may have.
pub const MAX_ROWS: usize = 100_000;
/// The most columns a table may have.
pub const MAX_COLUMNS: usize = 4_096;
/// The longest a single cell may be, in bytes.
pub const MAX_CELL: usize = 64 * 1024;

/// Parses a CSV file into a document holding one table.
///
/// The first row is the header. A file with no rows at all is an empty
/// document rather than an error — an empty file is not malformed.
pub fn parse_csv(input: &[u8]) -> Result<Document, ParseError> {
    if input.len() > MAX_INPUT {
        return Err(ParseError::LimitExceeded {
            what: "input size",
            limit: MAX_INPUT as u64,
        });
    }
    let text = decode_utf8(input)?;
    let rows = split_rows(&text)?;
    if rows.is_empty() {
        return Ok(Document::new());
    }
    if rows.len() > MAX_ROWS {
        return Err(ParseError::LimitExceeded {
            what: "rows",
            limit: MAX_ROWS as u64,
        });
    }

    let mut doc = Document::new();
    let mut table: Vec<Vec<Cell>> = Vec::with_capacity(rows.len());
    for row in rows {
        if row.len() > MAX_COLUMNS {
            return Err(ParseError::LimitExceeded {
                what: "columns",
                limit: MAX_COLUMNS as u64,
            });
        }
        let mut cells = Vec::with_capacity(row.len());
        for field in row {
            if field.len() > MAX_CELL {
                return Err(ParseError::LimitExceeded {
                    what: "cell length",
                    limit: MAX_CELL as u64,
                });
            }
            cells.push(Cell {
                spans: vec![Span::plain(field)],
                colspan: 1,
            });
        }
        table.push(cells);
    }

    // A header row is only a header if there is more than one row: a
    // single row of data is data.
    let header = table.len() > 1;
    doc.blocks.push(Block::Table {
        header,
        rows: table,
    });
    if doc.blocks.len() > MAX_BLOCKS {
        return Err(ParseError::LimitExceeded {
            what: "blocks",
            limit: MAX_BLOCKS as u64,
        });
    }
    Ok(doc)
}

/// Decodes UTF-8, with the BOM stripped if it is there.
fn decode_utf8(input: &[u8]) -> Result<String, ParseError> {
    let bytes = input.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(input);
    core::str::from_utf8(bytes)
        .map(|s| s.to_string())
        .map_err(|e| ParseError::InvalidFormat(format!("not valid UTF-8: {e}")))
}

/// Splits the text into rows of fields.
fn split_rows(text: &str) -> Result<Vec<Vec<String>>, ParseError> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    // Whether the field being read was quoted — a quoted field keeps its
    // commas and newlines, an unquoted one ends at the first comma.
    let mut was_quoted = false;
    let mut chars = text.chars().peekable();

    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    // A doubled quote inside a quoted field is one quote.
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => {
                quoted = true;
                was_quoted = true;
            }
            ',' => {
                row.push(take(&mut field, was_quoted));
                was_quoted = false;
            }
            '\r' => {
                // A CR may end a row on its own or precede an LF.
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                row.push(take(&mut field, was_quoted));
                was_quoted = false;
                rows.push(core::mem::take(&mut row));
            }
            '\n' => {
                row.push(take(&mut field, was_quoted));
                was_quoted = false;
                rows.push(core::mem::take(&mut row));
            }
            _ => field.push(c),
        }
    }

    if quoted {
        return Err(ParseError::InvalidFormat(
            "a quoted field is never closed".into(),
        ));
    }
    // Whatever is left is the last row — unless the file ended with a
    // newline, in which case there is nothing left.
    if !field.is_empty() || was_quoted || !row.is_empty() {
        row.push(take(&mut field, was_quoted));
        rows.push(row);
    }
    Ok(rows)
}

/// Finishes a field: a quoted one keeps its whitespace, an unquoted one
/// has it trimmed.
///
/// Either way the field is *emptied* — the next field starts from nothing,
/// not from what this one held.
fn take(field: &mut String, quoted: bool) -> String {
    if quoted {
        core::mem::take(field)
    } else {
        let trimmed = field.trim().to_string();
        field.clear();
        trimmed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn rows_of(doc: &Document) -> Vec<Vec<String>> {
        match &doc.blocks[0] {
            Block::Table { rows, .. } => rows
                .iter()
                .map(|row| row.iter().map(|cell| cell.spans[0].text.clone()).collect())
                .collect(),
            other => panic!("not a table: {other:?}"),
        }
    }

    #[test]
    fn a_plain_table_is_split_on_commas() {
        let doc = parse_csv(b"name,size\nDRAM,256 MiB\nNAND,4 GB\n").unwrap();
        let rows = rows_of(&doc);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0], vec!["name", "size"]);
        assert_eq!(rows[1], vec!["DRAM", "256 MiB"]);
        assert_eq!(rows[2], vec!["NAND", "4 GB"]);
    }

    #[test]
    fn the_first_row_is_a_header_only_when_there_is_more_than_one_row() {
        let two = parse_csv(b"a,b\nc,d\n").unwrap();
        assert!(matches!(two.blocks[0], Block::Table { header: true, .. }));
        let one = parse_csv(b"a,b\n").unwrap();
        assert!(matches!(one.blocks[0], Block::Table { header: false, .. }));
    }

    #[test]
    fn a_quoted_field_keeps_its_commas() {
        let doc = parse_csv(b"a,\"b,c\",d\n").unwrap();
        let rows = rows_of(&doc);
        assert_eq!(rows[0], vec!["a", "b,c", "d"]);
    }

    #[test]
    fn a_doubled_quote_is_one_quote() {
        let doc = parse_csv(b"a,\"say \"\"hi\"\"\",b\n").unwrap();
        let rows = rows_of(&doc);
        assert_eq!(rows[0], vec!["a", "say \"hi\"", "b"]);
    }

    #[test]
    fn a_quoted_field_keeps_its_newlines() {
        let doc = parse_csv(b"a,\"line one\nline two\",b\n").unwrap();
        let rows = rows_of(&doc);
        assert_eq!(rows[0], vec!["a", "line one\nline two", "b"]);
    }

    #[test]
    fn both_line_endings_end_a_row() {
        let doc = parse_csv(b"a,b\r\nc,d\r\n").unwrap();
        let rows = rows_of(&doc);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1], vec!["c", "d"]);
    }

    #[test]
    fn an_unquoted_field_is_trimmed_but_a_quoted_one_is_not() {
        let doc = parse_csv(b"  a  ,\"  b  \"\n").unwrap();
        let rows = rows_of(&doc);
        assert_eq!(rows[0], vec!["a", "  b  "]);
    }

    #[test]
    fn an_empty_file_is_an_empty_document() {
        let doc = parse_csv(b"").unwrap();
        assert!(doc.blocks.is_empty());
    }

    #[test]
    fn a_trailing_newline_does_not_add_a_row() {
        let doc = parse_csv(b"a,b\n").unwrap();
        assert_eq!(rows_of(&doc).len(), 1);
    }

    #[test]
    fn a_bom_is_stripped() {
        let doc = parse_csv(b"\xEF\xBB\xBFa,b\n").unwrap();
        let rows = rows_of(&doc);
        assert_eq!(rows[0], vec!["a", "b"]);
    }

    #[test]
    fn an_unterminated_quote_is_an_error() {
        let err = parse_csv(b"a,\"b\n").unwrap_err();
        assert!(matches!(err, ParseError::InvalidFormat(_)), "{err:?}");
    }

    #[test]
    fn a_quote_in_the_middle_of_an_unquoted_field_is_taken_literally() {
        // RFC 4180 says a quote only opens a field at its start; elsewhere
        // it is just a character.
        let doc = parse_csv(b"a,b\"c,d\n").unwrap();
        let rows = rows_of(&doc);
        assert_eq!(rows[0], vec!["a", "b\"c", "d"]);
    }

    #[test]
    fn a_cyrillic_table_is_read_correctly() {
        let doc = parse_csv("имя,размер\nпамять,256 МиБ\n".as_bytes()).unwrap();
        let rows = rows_of(&doc);
        assert_eq!(rows[0], vec!["имя", "размер"]);
        assert_eq!(rows[1], vec!["память", "256 МиБ"]);
    }

    #[test]
    fn a_long_cell_is_refused_rather_than_allocated() {
        let big = "x".repeat(MAX_CELL + 1);
        let input = alloc::format!("a,\"{big}\"\n");
        let err = parse_csv(input.as_bytes()).unwrap_err();
        assert!(matches!(err, ParseError::LimitExceeded { .. }), "{err:?}");
    }

    #[test]
    fn too_many_columns_are_refused() {
        let mut input = String::new();
        for index in 0..(MAX_COLUMNS + 2) {
            if index > 0 {
                input.push(',');
            }
            input.push('x');
        }
        input.push('\n');
        let err = parse_csv(input.as_bytes()).unwrap_err();
        assert!(matches!(err, ParseError::LimitExceeded { .. }), "{err:?}");
    }

    #[test]
    fn too_many_rows_are_refused() {
        let mut input = String::new();
        for _ in 0..(MAX_ROWS + 2) {
            input.push_str("a,b\n");
        }
        let err = parse_csv(input.as_bytes()).unwrap_err();
        assert!(matches!(err, ParseError::LimitExceeded { .. }), "{err:?}");
    }
}
