//! The reader's typographic settings.
//!
//! A reader on a six-hundred-pixel-wide panel is read at arm's length, and
//! the text size is not a preference — it is the difference between reading
//! and squinting. These are the settings that decide how a page is laid
//! out: the size of the body text, the size of the headings, the margin
//! around the text, and the leading between the lines.
//!
//! The settings are a *model*; the layout engine takes them and produces
//! a [`LayoutConfig`]. Keeping the two apart means the settings can be
//! stored, shown and changed without the engine's configuration drifting
//! away from what the reader asked for.
//!
//! # The sizes are pixel scales
//!
//! The text is a bitmap face, so its size is an **integer scale**: 1 is the
//! face's own size, 2 is twice it. There is no size between, because
//! there is no glyph between — which is why the presets are steps of a
//! whole number rather than a smooth slider.

use crate::LayoutConfig;

/// A step of the text size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextSize {
    /// The smallest the panel can show legibly.
    Small,
    /// The default.
    Normal,
    /// Larger — for reading at arm's length.
    Large,
    /// The largest that still leaves a readable measure.
    Huge,
}

impl TextSize {
    /// Every size, smallest first.
    pub const ALL: [TextSize; 4] = [
        TextSize::Small,
        TextSize::Normal,
        TextSize::Large,
        TextSize::Huge,
    ];

    /// The size's name, as a setting row shows it.
    pub const fn title(self) -> &'static str {
        match self {
            TextSize::Small => "SMALL",
            TextSize::Normal => "NORMAL",
            TextSize::Large => "LARGE",
            TextSize::Huge => "HUGE",
        }
    }

    /// The size with the given name, if there is one.
    ///
    /// The names are what a store keeps, so they are the stable
    /// representation: a number would shift if a size were ever inserted.
    pub fn from_name(name: &str) -> Option<TextSize> {
        TextSize::ALL
            .iter()
            .copied()
            .find(|size| size.title().eq_ignore_ascii_case(name))
    }

    /// The next size, wrapping from the largest to the smallest.
    ///
    /// The sizes are a fixed ladder, so "next" is the model's own answer
    /// rather than a table each screen keeps.
    pub const fn next(self) -> TextSize {
        match self {
            TextSize::Small => TextSize::Normal,
            TextSize::Normal => TextSize::Large,
            TextSize::Large => TextSize::Huge,
            TextSize::Huge => TextSize::Small,
        }
    }

    /// The pixel scale of the body text at this size.
    pub const fn body_scale(self) -> u16 {
        match self {
            TextSize::Small => 1,
            TextSize::Normal => 2,
            TextSize::Large => 3,
            TextSize::Huge => 4,
        }
    }
}

/// The reader's typographic settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReaderSettings {
    /// The text size.
    pub size: TextSize,
    /// The margin around the text, in pixels.
    pub margin: u32,
    /// The leading between the lines, in pixels.
    pub leading: u32,
}

impl Default for ReaderSettings {
    fn default() -> Self {
        ReaderSettings {
            size: TextSize::Normal,
            margin: 24,
            leading: 4,
        }
    }
}

impl ReaderSettings {
    /// The settings for a given text size, with the default margin.
    pub fn with_size(size: TextSize) -> Self {
        ReaderSettings {
            size,
            ..ReaderSettings::default()
        }
    }

    /// The pixel scale of the body text.
    pub const fn body_scale(&self) -> u16 {
        self.size.body_scale()
    }

    /// The pixel scale of the headings — twice the body's, so a heading
    /// reads as a heading.
    pub const fn heading_scale(&self) -> u16 {
        self.body_scale() * 2
    }

    /// The layout these settings describe.
    ///
    /// `glyph_height` is the height of the font at scale 1 — the caller
    /// knows it, because the font is the rasteriser's. The line heights
    /// follow the text size: a line must be at least as tall as the
    /// glyphs it holds, or the lines would run into each other.
    pub fn to_layout_config(&self, glyph_height: u32) -> LayoutConfig {
        let body = u32::from(self.body_scale());
        let heading = u32::from(self.heading_scale());
        LayoutConfig {
            body_size_pt: self.body_scale(),
            heading_size_pt: self.heading_scale(),
            line_height: glyph_height * body + self.leading,
            heading_line_height: glyph_height * heading + self.leading,
            margin_left: self.margin,
            margin_right: self.margin,
            margin_top: self.margin,
            margin_bottom: self.margin,
            paragraph_spacing: self.leading,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    /// The face's height at scale 1 — the rasteriser's `font::GLYPH_HEIGHT`.
    /// This crate cannot depend on the rasteriser, so the number is a
    /// stand-in; what the tests below check is the *relation* between the
    /// line heights and the text size, which holds for any height.
    const GLYPH_HEIGHT: u32 = 15;

    #[test]
    fn a_line_is_always_taller_than_the_glyphs_it_holds() {
        for size in TextSize::ALL {
            let settings = ReaderSettings::with_size(size);
            let config = settings.to_layout_config(GLYPH_HEIGHT);
            assert!(
                config.line_height >= GLYPH_HEIGHT * u32::from(settings.body_scale()),
                "{:?}: the line is shorter than the text",
                size
            );
            assert!(
                config.heading_line_height >= GLYPH_HEIGHT * u32::from(settings.heading_scale()),
                "{:?}: the heading line is shorter than the heading",
                size
            );
        }
    }

    #[test]
    fn a_heading_is_bigger_than_the_body() {
        for size in TextSize::ALL {
            let settings = ReaderSettings::with_size(size);
            assert!(settings.heading_scale() > settings.body_scale());
            assert_eq!(settings.heading_scale(), settings.body_scale() * 2);
        }
    }

    #[test]
    fn the_margin_is_carried_into_the_layout() {
        let settings = ReaderSettings {
            size: TextSize::Large,
            margin: 40,
            leading: 8,
        };
        let config = settings.to_layout_config(GLYPH_HEIGHT);
        assert_eq!(config.margin_left, 40);
        assert_eq!(config.margin_right, 40);
        assert_eq!(config.margin_top, 40);
        assert_eq!(config.margin_bottom, 40);
        assert_eq!(config.paragraph_spacing, 8);
    }

    #[test]
    fn the_sizes_form_a_wrapping_ladder() {
        let mut size = TextSize::Normal;
        let mut seen = Vec::new();
        for _ in 0..TextSize::ALL.len() {
            size = size.next();
            seen.push(size);
        }
        assert_eq!(
            seen,
            alloc::vec![
                TextSize::Large,
                TextSize::Huge,
                TextSize::Small,
                TextSize::Normal
            ]
        );
    }

    #[test]
    fn a_size_is_found_by_its_name() {
        assert_eq!(TextSize::from_name("LARGE"), Some(TextSize::Large));
        assert_eq!(TextSize::from_name("large"), Some(TextSize::Large));
        assert_eq!(TextSize::from_name("NONSENSE"), None);
    }

    #[test]
    fn every_size_has_a_distinct_scale() {
        let mut scales: Vec<u16> = TextSize::ALL.iter().map(|s| s.body_scale()).collect();
        scales.sort_unstable();
        scales.dedup();
        assert_eq!(scales.len(), TextSize::ALL.len());
    }
}
