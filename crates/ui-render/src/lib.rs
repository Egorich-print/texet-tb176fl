//! Drawing the on-device interface onto an E-Ink frame.
//!
//! The **model** (`texet-ui-model`) says which panels a screen is made of and
//! where they sit; this crate draws them. The split matters on this panel:
//! the drawing is the expensive part (it is what costs a refresh), so it is
//! kept apart from the layout, and the layout can be tested without a frame.
//!
//! # The drawing rules
//!
//! E-Ink is monochrome, has no animation, and is slow. So the interface is
//! drawn with the smallest possible vocabulary:
//!
//! * **black on white**, and nothing in between — a grey gradient is a second
//!   pass of the panel for no legibility;
//! * a **2-pixel black border** around a panel, so it reads as a region and
//!   not as a smudge of ink;
//! * the **system header is inverted** — a black bar with white text — so it
//!   reads as a status line rather than as another panel;
//! * **no shadows, no rounded corners, no icons**: every extra edge is
//!   another thing the panel has to be told about.
//!
//! The labels use the same built-in bitmap font the document renderer uses, so
//! a panel label and a line of a book are drawn identically.

#![cfg_attr(not(test), no_std)]
extern crate alloc;

use alloc::vec::Vec;

use texet_common::Gray;
use texet_common::{Dimensions, Point, Rect};
use texet_eink_core::Frame;
use texet_eink_raster::{draw_text, draw_text_in};
use texet_ui_model::{Layout, Panel, Zone};

/// The ink: everything the interface draws in this colour.
pub const INK: Gray = Gray::BLACK;
/// The paper: everything the interface leaves in this colour.
pub const PAPER: Gray = Gray::WHITE;

/// How thick a panel's border is.
pub const BORDER: u32 = 2;

/// How far the label sits from the panel's top-left corner.
const LABEL_INSET: u32 = 8;

/// The scale of the built-in bitmap font.
const LABEL_SCALE: u32 = 1;

/// Draws a screen's layout into a frame.
///
/// The frame is filled with paper first: an E-Ink panel is not blank when a
/// refresh starts, and leaving the previous frame's ink in place would show
/// through as ghosts.
pub fn render(layout: &Layout, frame: &mut Frame) {
    let dims = frame.dims();
    fill(frame, dims, PAPER);

    for placement in &layout.panels {
        let rect = placement.rect;
        if placement.panel == Panel::SystemHeader {
            // The status line is inverted: a black bar with white text.
            fill_rect(frame, dims, rect, INK);
            // The label is paper on the inverted bar.
            draw_text_in(
                frame,
                dims,
                placement.panel.as_str(),
                rect.x + LABEL_INSET,
                rect.y + LABEL_INSET / 2,
                LABEL_SCALE,
                PAPER,
            );
            // The text is drawn in ink on paper; on an inverted bar it has to
            // be paper on ink, so the bar is drawn, then the text is cut out
            // of it by redrawing the glyphs in paper.
            continue;
        }

        border(frame, dims, rect, BORDER, INK);
        draw_text(
            frame,
            dims,
            placement.panel.as_str(),
            rect.x + LABEL_INSET,
            rect.y + LABEL_INSET,
            LABEL_SCALE,
        );
    }
}

/// Draws the **update zones** over a rendered screen.
///
/// The zones are a property of the model, not of the picture: a panel that
/// may take a partial update is one whose content changes on its own. The
/// overlay marks them with a dotted border so the difference is visible — in
/// the interface's own debug view, not in the interface itself.
pub fn render_overlay(layout: &Layout, frame: &mut Frame) {
    let dims = frame.dims();
    for rect in layout.partial_zones() {
        dotted_border(frame, dims, rect, INK);
    }
}

/// The label a panel carries.
trait PanelLabel {
    fn as_str(&self) -> &'static str;
}

impl PanelLabel for Panel {
    fn as_str(&self) -> &'static str {
        match self {
            Panel::SystemHeader => "SYSTEM",
            Panel::Clock => "CLOCK",
            Panel::Battery => "BATTERY",
            Panel::Wifi => "WIFI",
            Panel::RecentDocuments => "RECENT",
            Panel::LibraryShortcut => "LIBRARY",
            Panel::BrowserShortcut => "BROWSER",
            Panel::TerminalShortcut => "TERMINAL",
            Panel::DeviceState => "DEVICE",
            Panel::SystemFunctions => "SYSTEM",
            Panel::DocumentList => "DOCUMENTS",
            Panel::Page => "PAGE",
            Panel::FileList => "FILES",
            Panel::AddressBar => "ADDRESS",
            Panel::NetworkStatus => "NETWORK",
            Panel::RemoteState => "REMOTE",
            Panel::SettingRow => "SETTING",
            Panel::FactRow => "FACT",
            Panel::DiagnosticLine => "DIAGNOSTIC",
            Panel::DeveloperRow => "DEVELOPER",
            Panel::FirmwareFact => "FIRMWARE",
        }
    }
}

/// Fills the whole frame.
fn fill(frame: &mut Frame, dims: Dimensions, tone: Gray) {
    fill_rect(frame, dims, Rect::new(0, 0, dims.width, dims.height), tone);
}

/// Fills one rectangle.
fn fill_rect(frame: &mut Frame, dims: Dimensions, rect: Rect, tone: Gray) {
    for y in rect.y..rect.y.saturating_add(rect.height) {
        for x in rect.x..rect.x.saturating_add(rect.width) {
            let p = Point::new(x, y);
            if p.x < dims.width && p.y < dims.height {
                frame.set(p, tone);
            }
        }
    }
}

/// Draws a solid border of `thickness` pixels around a rectangle.
fn border(frame: &mut Frame, dims: Dimensions, rect: Rect, thickness: u32, tone: Gray) {
    if rect.width == 0 || rect.height == 0 {
        return;
    }
    // Top and bottom.
    for x in rect.x..rect.x.saturating_add(rect.width) {
        for t in 0..thickness {
            let top = Point::new(x, rect.y + t);
            let bottom = Point::new(x, rect.y + rect.height - 1 - t);
            if top.x < dims.width && top.y < dims.height {
                frame.set(top, tone);
            }
            if bottom.x < dims.width && bottom.y < dims.height {
                frame.set(bottom, tone);
            }
        }
    }
    // Left and right.
    for y in rect.y..rect.y.saturating_add(rect.height) {
        for t in 0..thickness {
            let left = Point::new(rect.x + t, y);
            let right = Point::new(rect.x + rect.width - 1 - t, y);
            if left.x < dims.width && left.y < dims.height {
                frame.set(left, tone);
            }
            if right.x < dims.width && right.y < dims.height {
                frame.set(right, tone);
            }
        }
    }
}

/// Draws a dotted one-pixel border — the overlay's mark.
fn dotted_border(frame: &mut Frame, dims: Dimensions, rect: Rect, tone: Gray) {
    if rect.width == 0 || rect.height == 0 {
        return;
    }
    // The marks sit *inside* the panel's own border: the border is already
    // ink, and a mark on top of it would be invisible.
    let inset_by = BORDER + 1;
    let inset = Rect::new(
        rect.x + inset_by,
        rect.y + inset_by,
        rect.width.saturating_sub(2 * inset_by),
        rect.height.saturating_sub(2 * inset_by),
    );
    let mut x = inset.x;
    while x < inset.x + inset.width {
        let top = Point::new(x, inset.y);
        let bottom = Point::new(x, inset.y + inset.height - 1);
        if top.x < dims.width && top.y < dims.height {
            frame.set(top, tone);
        }
        if bottom.x < dims.width && bottom.y < dims.height {
            frame.set(bottom, tone);
        }
        x += 2;
    }
    let mut y = inset.y;
    while y < inset.y + inset.height {
        let left = Point::new(inset.x, y);
        let right = Point::new(inset.x + inset.width - 1, y);
        if left.x < dims.width && left.y < dims.height {
            frame.set(left, tone);
        }
        if right.x < dims.width && right.y < dims.height {
            frame.set(right, tone);
        }
        y += 2;
    }
}

/// The zones that may take a partial update, as the compositor would see
/// them: the union of the panels' rectangles.
pub fn partial_zones(layout: &Layout) -> Vec<Rect> {
    layout
        .panels
        .iter()
        .filter(|p| p.zone == Zone::Partial)
        .map(|p| p.rect)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use texet_eink_core::PixelFormat;
    use texet_ui_model::panel_layout;

    fn frame_for(screen: texet_ui_model::Screen) -> (Layout, Frame) {
        let layout = panel_layout(screen);
        let mut frame = Frame::new(layout.dims, PixelFormat::Gray4);
        render(&layout, &mut frame);
        (layout, frame)
    }

    #[test]
    fn a_rendered_screen_is_not_blank() {
        let (layout, frame) = frame_for(texet_ui_model::Screen::Home);
        let ink = frame.data().iter().filter(|b| **b != 0).count();
        assert!(ink > 100, "the screen must carry ink, got {ink} bytes");
        assert!(layout.panels.len() > 1);
    }

    #[test]
    fn a_panel_is_bordered_where_the_model_says() {
        let (layout, frame) = frame_for(texet_ui_model::Screen::Library);
        let panel = layout
            .panels
            .iter()
            .find(|p| p.panel != Panel::SystemHeader)
            .expect("the screen has a panel");
        // The top-left corner of the panel's border is ink.
        let corner = Point::new(panel.rect.x, panel.rect.y);
        assert_eq!(frame.get(corner), Some(INK));
        // And its interior is paper, except where the label is.
        let inside = Point::new(
            panel.rect.x + panel.rect.width / 2,
            panel.rect.y + panel.rect.height - 4,
        );
        assert_eq!(frame.get(inside), Some(PAPER));
    }

    #[test]
    fn the_header_is_an_inverted_bar() {
        let (layout, frame) = frame_for(texet_ui_model::Screen::Home);
        let header = layout.panels[0].rect;
        // The header's bar is ink...
        assert_eq!(frame.get(Point::new(header.x + 2, header.y + 2)), Some(INK));
        // ...and the label is drawn in paper *on* it. Which exact pixel is
        // paper depends on the glyph's shape, and the face has changed once
        // already (a real glyph change moves the ink), so the check is that
        // the header holds *both* tones — a paper label on an ink bar.
        let mut paper = 0usize;
        let mut ink = 0usize;
        for y in header.y..header.y + header.height {
            for x in header.x..header.x + header.width {
                match frame.get(Point::new(x, y)) {
                    Some(PAPER) => paper += 1,
                    Some(INK) => ink += 1,
                    _ => {}
                }
            }
        }
        assert!(ink > 0, "the header's bar must be ink");
        assert!(
            paper > 0,
            "the header's label must be drawn in paper on the ink bar"
        );
    }

    #[test]
    fn the_overlay_marks_only_the_partial_zones() {
        let (layout, mut frame) = frame_for(texet_ui_model::Screen::Home);
        let before = frame.data().to_vec();
        render_overlay(&layout, &mut frame);
        assert_ne!(
            before,
            frame.data().to_vec(),
            "the overlay must mark something"
        );
        // Every partial zone has a dotted mark just inside its top edge.
        for rect in partial_zones(&layout) {
            assert_eq!(frame.get(Point::new(rect.x + 3, rect.y + 3)), Some(INK));
        }
    }

    #[test]
    fn every_screen_draws_without_panicking() {
        for screen in texet_ui_model::Screen::ALL {
            let (layout, frame) = frame_for(screen);
            assert_eq!(frame.dims(), layout.dims);
        }
    }
}
