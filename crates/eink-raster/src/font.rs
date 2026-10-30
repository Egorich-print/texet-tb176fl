//! A compact 3x5 bitmap font.
//!
//! The font is deliberately tiny: the point of the host simulator is to prove
//! that the *pipeline* works end to end (parse -> paginate -> raster ->
//! dirty-track -> schedule -> panel), not to ship a beautiful typeface.
//!
//! Glyphs are authored as five rows of three characters (`#` = ink) and
//! converted into a column-major bit table at compile time, so the source
//! stays reviewable by eye.
//!
//! Lowercase is mapped to uppercase: a 3x5 cell cannot carry lowercase
//! legibly, and pretending otherwise would make the preview misleading.

/// A glyph: three columns, five bits per column, bit 0 = top row.
pub type Glyph = [u8; 3];

const ROWS: &[(char, [&str; 5])] = &[
    (' ', ["...", "...", "...", "...", "..."]),
    ('!', [".#.", ".#.", ".#.", "...", ".#."]),
    ('"', [".#.", ".#.", "...", "...", "..."]),
    ('#', [".#.", "###", ".#.", "###", ".#."]),
    ('\'', [".#.", ".#.", "...", "...", "..."]),
    ('(', ["..#", ".#.", ".#.", ".#.", "..#"]),
    (')', ["#..", ".#.", ".#.", ".#.", "#.."]),
    ('*', ["#.#", ".#.", "#.#", "...", "..."]),
    ('+', ["...", ".#.", "###", ".#.", "..."]),
    (',', ["...", "...", "...", ".#.", "#.."]),
    ('-', ["...", "...", "###", "...", "..."]),
    ('.', ["...", "...", "...", "...", ".#."]),
    ('/', ["..#", "..#", ".#.", "#..", "#.."]),
    ('0', [".#.", "#.#", "#.#", "#.#", ".#."]),
    ('1', [".#.", "##.", ".#.", ".#.", "###"]),
    ('2', ["###", "..#", "###", "#..", "###"]),
    ('3', ["###", "..#", ".##", "..#", "###"]),
    ('4', ["#.#", "#.#", "###", "..#", "..#"]),
    ('5', ["###", "#..", "###", "..#", "###"]),
    ('6', ["###", "#..", "###", "#.#", "###"]),
    ('7', ["###", "..#", "..#", "..#", "..#"]),
    ('8', ["###", "#.#", "###", "#.#", "###"]),
    ('9', ["###", "#.#", "###", "..#", "###"]),
    (':', ["...", ".#.", "...", ".#.", "..."]),
    (';', ["...", ".#.", "...", ".#.", "#.."]),
    ('<', ["..#", ".#.", "#..", ".#.", "..#"]),
    ('=', ["...", "###", "...", "###", "..."]),
    ('>', ["#..", ".#.", "..#", ".#.", "#.."]),
    ('?', ["###", "..#", ".##", "...", ".#."]),
    ('@', [".##", "#.#", "###", "#..", ".##"]),
    ('A', [".#.", "#.#", "###", "#.#", "#.#"]),
    ('B', ["##.", "#.#", "##.", "#.#", "##."]),
    ('C', [".##", "#..", "#..", "#..", ".##"]),
    ('D', ["##.", "#.#", "#.#", "#.#", "##."]),
    ('E', ["###", "#..", "##.", "#..", "###"]),
    ('F', ["###", "#..", "##.", "#..", "#.."]),
    ('G', [".##", "#..", "#.#", "#.#", ".##"]),
    ('H', ["#.#", "#.#", "###", "#.#", "#.#"]),
    ('I', ["###", ".#.", ".#.", ".#.", "###"]),
    ('J', ["..#", "..#", "..#", "#.#", ".#."]),
    ('K', ["#.#", "#.#", "##.", "#.#", "#.#"]),
    ('L', ["#..", "#..", "#..", "#..", "###"]),
    ('M', ["#.#", "###", "###", "#.#", "#.#"]),
    ('N', ["#.#", "###", "###", "###", "#.#"]),
    ('O', [".#.", "#.#", "#.#", "#.#", ".#."]),
    ('P', ["##.", "#.#", "##.", "#..", "#.."]),
    ('Q', [".#.", "#.#", "#.#", "###", ".##"]),
    ('R', ["##.", "#.#", "##.", "#.#", "#.#"]),
];

/// Build the 128-entry lookup table at compile time.
const fn build_font() -> [Glyph; 128] {
    let mut table = [[0u8; 3]; 128];
    let mut i = 0;
    while i < ROWS.len() {
        let (ch, rows) = ROWS[i];
        let code = ch as usize;
        if code < 128 {
            let mut col = 0;
            while col < 3 {
                let mut bits = 0u8;
                let mut row = 0;
                while row < 5 {
                    let cell = rows[row].as_bytes()[col];
                    if cell == b'#' {
                        bits |= 1 << row;
                    }
                    row += 1;
                }
                table[code][col] = bits;
                col += 1;
            }
        }
        i += 1;
    }
    table
}

static FONT: [Glyph; 128] = build_font();

/// Width of a glyph cell in pixels, including the one-pixel gap.
pub const GLYPH_WIDTH: u32 = 3;
/// Height of a glyph cell in pixels.
pub const GLYPH_HEIGHT: u32 = 5;
/// Horizontal advance per character (glyph + 1 px gap).
pub const ADVANCE: u32 = GLYPH_WIDTH + 1;

/// The glyph for `c`, falling back to a filled box for unknown characters.
pub fn glyph(c: char) -> Glyph {
    let up = c.to_ascii_uppercase();
    let code = up as usize;
    if code < 128 && FONT[code] != [0, 0, 0] {
        FONT[code]
    } else if up.is_ascii_whitespace() {
        FONT[b' ' as usize]
    } else {
        [0x1F, 0x11, 0x1F]
    }
}

/// Width in pixels of `text` at the given scale.
pub fn text_width(text: &str, scale: u32) -> u32 {
    text.chars().count() as u32 * ADVANCE * scale
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_glyphs_are_drawn() {
        let a = glyph('A');
        assert_eq!(a, [0x1E, 0x05, 0x1E]);
    }

    #[test]
    fn space_is_blank() {
        assert_eq!(glyph(' '), [0, 0, 0]);
    }

    #[test]
    fn unknown_char_falls_back_to_box() {
        let g = glyph('\u{2603}');
        assert_eq!(g, [0x1F, 0x11, 0x1F]);
    }

    #[test]
    fn width_scales() {
        assert_eq!(text_width("abc", 1), 12);
        assert_eq!(text_width("abc", 2), 24);
    }
}
