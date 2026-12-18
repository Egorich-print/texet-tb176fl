//! The widget kit: the content that goes **inside** a panel.
//!
//! The model (`texet-ui-model`) says which panels a screen has and where
//! they sit; the renderer (`texet-ui-render`) draws the panel's frame. This
//! crate draws what is inside:
//!
//! * a **list** of rows, with the focused row inverted, a value on the right
//!   and an optional progress bar — the library, the settings, the notes;
//! * a **status bar** — time, battery, page, Wi-Fi — inverted, one line;
//! * a **dialog** — a title, lines of text, and buttons the finger can hit;
//! * a **progress** view — a label, a bar and its percentage;
//! * a **text** run — a label or one line of information.
//!
//! # The rules it keeps
//!
//! E-Ink is monochrome and slow, so every widget draws in two tones only
//! (ink and paper), allocates nothing while drawing, and asks the frame for
//! no more pixels than its rectangle holds. The font is the same bitmap face
//! the reader draws books with, so a row and a line of a book look alike.
//!
//! The **touch rules** are the model's and the kit honours them: a row is
//! never shorter than `MIN_TOUCH` when it starts from the kit's default, and
//! a dialog's buttons are checked against the same minimum. A kit that let a
//! screen build a 20-pixel row would make the accessibility rule a promise
//! about the model that the product does not keep.
//!
//! The kit is deliberately **not** a layout engine: it does not stack
//! children or negotiate sizes. A screen's panels are the model's; a widget
//! fills the rectangle it is given. That is the smallest thing that removes
//! the drawing code duplicated in each screen, and the shell can grow a
//! layout engine later without changing the widgets.

#![cfg_attr(not(test), no_std)]
extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;

use texet_common::{Dimensions, Gray, Point, Rect};
use texet_eink_core::Frame;
use texet_eink_raster::{draw_text_in, font};

/// The ink: everything a widget draws in this colour.
pub const INK: Gray = Gray::BLACK;
/// The paper: everything a widget leaves in this colour.
pub const PAPER: Gray = Gray::WHITE;

/// The smallest side a touch target may have — the model's own rule.
pub const MIN_TOUCH: u32 = texet_ui_model::MIN_TOUCH;

/// The height of a list row the kit builds by default.
///
/// A row is a touch target, so it is never shorter than `MIN_TOUCH`.
pub const ROW_HEIGHT: u32 = MIN_TOUCH;

/// A row's left and right inset inside its panel.
pub const ROW_INSET: u32 = 4;

/// The gap between a row's fill and the row above it.
pub const ROW_GAP: u32 = 2;

/// The status bar's height, at the panel's top.
pub const STATUS_HEIGHT: u32 = 56;

/// The progress view's height.
pub const PROGRESS_HEIGHT: u32 = 56;

/// A dialog's padding inside its rectangle.
pub const DIALOG_PADDING: u32 = 8;

/// A dialog's title bar height.
pub const DIALOG_TITLE_HEIGHT: u32 = 40;

/// A dialog button's height — a touch target, so `MIN_TOUCH`.
pub const DIALOG_BUTTON_HEIGHT: u32 = MIN_TOUCH;

/// The gap between two dialog buttons.
const BUTTON_GAP: u32 = 8;

/// The line height of a dialog's body text.
const LINE_HEIGHT: u32 = 20;

/// A run of text: a label or one line of information.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    /// What the run says.
    pub text: String,
    /// The bitmap face's pixel scale.
    pub scale: u32,
    /// Whether the run is paper on an ink bar instead of ink on paper.
    pub inverted: bool,
}

impl Text {
    /// A run of text at scale 1, ink on paper.
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            scale: 1,
            inverted: false,
        }
    }

    /// The run at another pixel scale.
    pub fn scale(mut self, scale: u32) -> Self {
        self.scale = scale.max(1);
        self
    }

    /// The run drawn paper-on-ink.
    pub fn inverted(mut self) -> Self {
        self.inverted = true;
        self
    }

    /// How tall the run needs to be.
    pub fn height(&self) -> u32 {
        font::GLYPH_HEIGHT.saturating_mul(self.scale.max(1)) + 8
    }

    /// Draws the run into `rect`.
    pub fn draw(&self, frame: &mut Frame, rect: Rect) {
        let scale = self.scale.max(1);
        if rect.height < font::GLYPH_HEIGHT.saturating_mul(scale) {
            return;
        }
        let (tone, background) = if self.inverted {
            (PAPER, INK)
        } else {
            (INK, PAPER)
        };
        fill_rect(frame, rect, background);
        draw_line(frame, rect, &self.text, scale, tone);
    }

    /// Whether the run fits its rectangle without losing text.
    pub fn fits(&self, rect: Rect) -> bool {
        fit_text(&self.text, inner_width(rect), self.scale.max(1)).len() == self.text.len()
    }
}

/// A status bar: the screen's name on the left, the state on the right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusBar {
    /// The left segment — usually the screen's name.
    pub left: String,
    /// The middle segment — usually the page or the clock. May be empty.
    pub center: String,
    /// The right segment — battery, Wi-Fi, counts. May be empty.
    pub right: String,
}

impl StatusBar {
    /// A bar whose only segment is the left one.
    pub fn new(left: impl Into<String>) -> Self {
        Self {
            left: left.into(),
            center: String::new(),
            right: String::new(),
        }
    }

    /// Adds the middle segment.
    pub fn with_center(mut self, center: impl Into<String>) -> Self {
        self.center = center.into();
        self
    }

    /// Adds the right segment.
    pub fn with_right(mut self, right: impl Into<String>) -> Self {
        self.right = right.into();
        self
    }

    /// Draws the bar into `rect`: an ink bar with paper text.
    pub fn draw(&self, frame: &mut Frame, rect: Rect) {
        if rect.is_empty() {
            return;
        }
        fill_rect(frame, rect, INK);
        let dims = frame.dims();
        let scale = 2;
        let glyph_height = font::GLYPH_HEIGHT.saturating_mul(scale);
        if rect.height < glyph_height {
            return;
        }
        let y = rect.y + (rect.height - glyph_height) / 2;
        let inset = 8;

        let left = fit_text(&self.left, rect.width / 2, scale);
        let left_width = font::text_width(left, scale);
        let _ = draw_text_in(frame, dims, left, rect.x + inset, y, scale, PAPER);

        let right = fit_text(&self.right, rect.width / 2, scale);
        let right_width = font::text_width(right, scale);
        if !right.is_empty() {
            let x = rect
                .x
                .saturating_add(rect.width)
                .saturating_sub(inset)
                .saturating_sub(right_width);
            let _ = draw_text_in(frame, dims, right, x, y, scale, PAPER);
        }

        // The middle segment is drawn only when the two sides leave room for
        // it. On E-Ink a clipped word is worse than no word: it reads as a
        // different word.
        if !self.center.is_empty() {
            let center_width = font::text_width(&self.center, scale);
            let right_start = rect
                .x
                .saturating_add(rect.width)
                .saturating_sub(inset)
                .saturating_sub(right_width);
            let left_end = rect.x + inset + left_width;
            if right_start > left_end && center_width + 16 <= right_start - left_end {
                let x = left_end + (right_start - left_end - center_width) / 2;
                let _ = draw_text_in(frame, dims, &self.center, x, y, scale, PAPER);
            }
        }
    }
}

/// One row of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The row's name.
    pub label: String,
    /// The value on the right — a size, a state, a count. May be empty.
    pub value: String,
    /// A progress percentage, drawn as a bar under the label.
    pub progress: Option<u8>,
    /// Space reserved at the row's left, for a picture the caller draws into
    /// the row afterwards. Zero means none, and the label starts at the edge.
    pub lead: u32,
}

impl Row {
    /// A row with a label and nothing else.
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: String::new(),
            progress: None,
            lead: 0,
        }
    }

    /// Reserves room at the row's left for a picture.
    ///
    /// The list only leaves the space empty and moves the label past it: what
    /// goes in the space is the caller's decision (a cover, an icon), and it
    /// is drawn after the list with [`List::row_rect`].
    pub fn with_lead(mut self, width: u32) -> Self {
        self.lead = width;
        self
    }

    /// Adds the value on the right.
    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }

    /// Adds a progress bar; the value is clamped to 0…100 when drawn.
    pub fn with_progress(mut self, percent: u8) -> Self {
        self.progress = Some(percent.min(100));
        self
    }
}

/// A list of rows, one of which is focused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct List {
    /// The rows, top to bottom.
    pub rows: Vec<Row>,
    /// The focused row's index.
    pub focus: usize,
    /// How tall one row is.
    pub row_height: u32,
    /// The first row the list would like to show; the window moves it when
    /// the focus would otherwise be out of view.
    pub first: usize,
}

impl List {
    /// A list of rows with the kit's default row height.
    pub fn new(rows: Vec<Row>) -> Self {
        Self {
            rows,
            focus: 0,
            row_height: ROW_HEIGHT,
            first: 0,
        }
    }

    /// The same list with another row height.
    ///
    /// A height under `MIN_TOUCH` is allowed by the type and refused by
    /// [`List::is_sound`] — the caller that builds a small row has to say so
    /// and a test has to accept it.
    pub fn with_row_height(mut self, row_height: u32) -> Self {
        self.row_height = row_height;
        self
    }

    /// How many rows the list holds.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether the list is empty.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Moves the focus by `delta` rows, clamped to the list.
    ///
    /// It reports whether the focus changed, so a caller can tell "the reader
    /// moved" from "the reader was already at the end".
    pub fn move_focus(&mut self, delta: isize) -> bool {
        if self.rows.is_empty() {
            return false;
        }
        let last = self.rows.len() - 1;
        let current = self.focus.min(last);
        let next = if delta >= 0 {
            current.saturating_add(delta.unsigned_abs()).min(last)
        } else {
            current.saturating_sub(delta.unsigned_abs())
        };
        if next == self.focus {
            return false;
        }
        self.focus = next;
        true
    }

    /// Focuses a row by index, clamped to the list.
    pub fn focus_on(&mut self, index: usize) -> bool {
        if self.rows.is_empty() {
            return false;
        }
        let next = index.min(self.rows.len() - 1);
        if next == self.focus {
            return false;
        }
        self.focus = next;
        true
    }

    /// The half-open range of rows the list shows in a panel `height` tall.
    ///
    /// The window follows the focus: if the focused row would be out of view,
    /// the window moves just enough to bring it in. That is why drawing and
    /// the hit test both ask this one function — they cannot disagree about
    /// which row is where.
    pub fn window(&self, height: u32) -> (usize, usize) {
        if self.rows.is_empty() || self.row_height == 0 {
            return (0, 0);
        }
        let visible = (height / self.row_height).max(1) as usize;
        let last_start = self.rows.len().saturating_sub(visible);
        let mut first = self.first.min(last_start);
        if self.focus < first {
            first = self.focus;
        }
        if self.focus >= first + visible {
            first = self.focus.saturating_add(1).saturating_sub(visible);
        }
        if first > last_start {
            first = last_start;
        }
        let end = (first + visible).min(self.rows.len());
        (first, end)
    }

    /// The row under the point, if the point is inside the list's rectangle.
    ///
    /// The gap between two rows belongs to the row above it: a finger in the
    /// gap is a finger on the row, not a miss.
    pub fn hit(&self, rect: Rect, x: u32, y: u32) -> Option<usize> {
        if !rect.contains(Point::new(x, y)) || self.row_height == 0 {
            return None;
        }
        let (first, end) = self.window(rect.height);
        let slot = ((y - rect.y) / self.row_height) as usize;
        let index = first + slot;
        if index < end { Some(index) } else { None }
    }

    /// Whether every row is big enough to hit and the focus is in the list.
    pub fn is_sound(&self) -> bool {
        if self.row_height < MIN_TOUCH {
            return false;
        }
        if self.rows.is_empty() {
            self.focus == 0
        } else {
            self.focus < self.rows.len()
        }
    }

    /// The rectangle a row is drawn in, when the list is showing it.
    ///
    /// A caller that draws into a row's reserved lead area uses this, so the
    /// picture lands where the label expects it.
    pub fn row_rect(&self, rect: Rect, index: usize) -> Option<Rect> {
        if rect.is_empty() || self.row_height == 0 || index >= self.rows.len() {
            return None;
        }
        let (first, end) = self.window(rect.height);
        if index < first || index >= end {
            return None;
        }
        let slot = (index - first) as u32;
        let row_rect = Rect::new(
            rect.x + ROW_INSET,
            rect.y + slot * self.row_height,
            rect.width.saturating_sub(2 * ROW_INSET),
            self.row_height.saturating_sub(ROW_GAP),
        );
        (!row_rect.is_empty()).then_some(row_rect)
    }

    /// Draws the list into `rect`.
    pub fn draw(&self, frame: &mut Frame, rect: Rect) {
        if rect.is_empty() || self.row_height == 0 {
            return;
        }
        let (first, end) = self.window(rect.height);
        for index in first..end {
            let row = &self.rows[index];
            let Some(row_rect) = self.row_rect(rect, index) else {
                continue;
            };
            let focused = index == self.focus;
            let tone = if focused {
                fill_rect(frame, row_rect, INK);
                PAPER
            } else {
                INK
            };
            self.draw_row_text(frame, row_rect, row, tone);

            if let Some(percent) = row.progress {
                let bar = Rect::new(
                    row_rect.x + 6,
                    row_rect.bottom().saturating_sub(8),
                    row_rect.width.saturating_sub(12),
                    4,
                );
                draw_bar(frame, bar, percent, tone);
            }
        }
    }

    /// Draws one row's label and value.
    fn draw_row_text(&self, frame: &mut Frame, row_rect: Rect, row: &Row, tone: Gray) {
        let scale = if row_rect.height >= 48 && row_rect.width >= 300 {
            2
        } else {
            1
        };
        let glyph_height = font::GLYPH_HEIGHT * scale;
        if row_rect.height < glyph_height + 4 {
            return;
        }
        let y = row_rect.y + (row_rect.height - glyph_height) / 2;
        let left = row_rect.x.saturating_add(6).saturating_add(row.lead);
        let right = row_rect.right().saturating_sub(6);

        let value = fit_text(&row.value, row_rect.width / 3, scale);
        let value_width = font::text_width(value, scale);
        let label_max = row_rect
            .width
            .saturating_sub(12)
            .saturating_sub(row.lead)
            .saturating_sub(value_width)
            .saturating_sub(if value.is_empty() { 0 } else { 8 });
        let label = fit_text(&row.label, label_max, scale);
        let ellipsis = "...";
        if label.len() < row.label.len() && label_max >= font::text_width(ellipsis, scale) {
            let prefix =
                fit_text(label, label_max - font::text_width(ellipsis, scale), scale).trim_end();
            let _ = draw_text_in(frame, frame.dims(), prefix, left, y, scale, tone);
            let after = left.saturating_add(font::text_width(prefix, scale));
            let _ = draw_text_in(frame, frame.dims(), ellipsis, after, y, scale, tone);
        } else {
            let _ = draw_text_in(frame, frame.dims(), label, left, y, scale, tone);
        }
        if !value.is_empty() {
            let x = right.saturating_sub(value_width);
            let _ = draw_text_in(frame, frame.dims(), value, x, y, scale, tone);
        }
    }
}

/// A progress view: a label, a bar and its percentage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    /// The bar's value, 0…100.
    pub value: u8,
    /// What the bar is for.
    pub label: String,
}

impl Progress {
    /// A progress view at a percentage and a label.
    pub fn new(value: u8, label: impl Into<String>) -> Self {
        Self {
            value: value.min(100),
            label: label.into(),
        }
    }

    /// Draws the view into `rect`.
    pub fn draw(&self, frame: &mut Frame, rect: Rect) {
        if rect.is_empty() || rect.height < PROGRESS_HEIGHT {
            return;
        }
        let scale = 1;
        let y = rect.y + 4;
        let label = fit_text(&self.label, rect.width.saturating_sub(80), scale);
        let _ = draw_text_in(frame, frame.dims(), label, rect.x + 4, y, scale, INK);
        let percent = format_percent(self.value);
        let width = font::text_width(&percent, scale);
        let x = rect.right().saturating_sub(4).saturating_sub(width);
        let _ = draw_text_in(frame, frame.dims(), &percent, x, y, scale, INK);

        let bar = Rect::new(
            rect.x + 4,
            rect.y + 8 + font::GLYPH_HEIGHT,
            rect.width.saturating_sub(8),
            16,
        );
        draw_bar_outline(frame, bar, INK);
        let inner = Rect::new(
            bar.x + 3,
            bar.y + 3,
            bar.width.saturating_sub(6),
            bar.height.saturating_sub(6),
        );
        draw_bar(frame, inner, self.value, INK);
    }
}

/// A dialog: a title, lines of text and buttons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dialog {
    /// The title, drawn inverted.
    pub title: String,
    /// The body, one string per line. The caller wraps.
    pub lines: Vec<String>,
    /// The buttons, left to right.
    pub buttons: Vec<String>,
    /// The focused button's index.
    pub focus: usize,
}

impl Dialog {
    /// A dialog with a title and no body or buttons.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            lines: Vec::new(),
            buttons: Vec::new(),
            focus: 0,
        }
    }

    /// Adds a line to the body.
    pub fn with_line(mut self, line: impl Into<String>) -> Self {
        self.lines.push(line.into());
        self
    }

    /// Adds a button.
    pub fn with_button(mut self, button: impl Into<String>) -> Self {
        self.buttons.push(button.into());
        self
    }

    /// Moves the focus by `delta` buttons, wrapping around.
    pub fn move_focus(&mut self, delta: isize) -> bool {
        if self.buttons.is_empty() || delta == 0 {
            return false;
        }
        let count = self.buttons.len() as isize;
        let current = (self.focus.min(self.buttons.len() - 1)) as isize;
        let next = (current + delta).rem_euclid(count) as usize;
        if next == self.focus {
            return false;
        }
        self.focus = next;
        true
    }

    /// How tall the dialog needs to be.
    pub fn height(&self) -> u32 {
        let lines = self.lines.len() as u32 * LINE_HEIGHT;
        DIALOG_PADDING * 2 + DIALOG_TITLE_HEIGHT + lines + DIALOG_BUTTON_HEIGHT
    }

    /// Where the buttons sit in a dialog of this rectangle.
    fn button_rects(&self, rect: Rect) -> Vec<Rect> {
        if self.buttons.is_empty() || rect.width <= 2 * DIALOG_PADDING {
            return Vec::new();
        }
        let inner_width = rect.width - 2 * DIALOG_PADDING;
        let count = self.buttons.len() as u32;
        let gaps = BUTTON_GAP.saturating_mul(count.saturating_sub(1));
        let width = inner_width.saturating_sub(gaps) / count;
        let y = rect
            .y
            .saturating_add(rect.height)
            .saturating_sub(DIALOG_PADDING + DIALOG_BUTTON_HEIGHT);
        let mut buttons = Vec::with_capacity(self.buttons.len());
        for index in 0..count {
            let x = rect.x + DIALOG_PADDING + index * (width + BUTTON_GAP);
            buttons.push(Rect::new(x, y, width, DIALOG_BUTTON_HEIGHT));
        }
        buttons
    }

    /// The button under the point, if the point is on one.
    pub fn hit(&self, rect: Rect, x: u32, y: u32) -> Option<usize> {
        self.button_rects(rect)
            .iter()
            .position(|button| button.contains(Point::new(x, y)))
    }

    /// Whether the buttons are big enough to hit at this width.
    pub fn is_sound(&self, width: u32) -> bool {
        if self.buttons.is_empty() {
            return false;
        }
        if self.focus >= self.buttons.len() {
            return false;
        }
        let rect = Rect::new(0, 0, width, self.height());
        self.button_rects(rect)
            .iter()
            .all(|button| button.width >= MIN_TOUCH && button.height >= MIN_TOUCH)
    }

    /// Draws the dialog into `rect`.
    pub fn draw(&self, frame: &mut Frame, rect: Rect) {
        if rect.is_empty() {
            return;
        }
        fill_rect(frame, rect, PAPER);
        outline(frame, rect, 2, INK);

        let title = Rect::new(
            rect.x + DIALOG_PADDING,
            rect.y + DIALOG_PADDING,
            rect.width.saturating_sub(2 * DIALOG_PADDING),
            DIALOG_TITLE_HEIGHT,
        );
        if !title.is_empty() {
            fill_rect(frame, title, INK);
            draw_line(frame, title, &self.title, 1, PAPER);
        }

        let mut y = title.bottom() + 4;
        let buttons = self.button_rects(rect);
        let body_bottom = buttons.first().map(|b| b.y).unwrap_or(rect.bottom());
        for line in &self.lines {
            if y + font::GLYPH_HEIGHT > body_bottom {
                break;
            }
            let line_rect = Rect::new(title.x, y, title.width, font::GLYPH_HEIGHT);
            let _ = draw_text_in(
                frame,
                frame.dims(),
                fit_text(line, line_rect.width, 1),
                line_rect.x,
                line_rect.y,
                1,
                INK,
            );
            y += LINE_HEIGHT;
        }

        for (index, button) in buttons.iter().enumerate() {
            let focused = index == self.focus;
            if focused {
                fill_rect(frame, *button, INK);
            } else {
                outline(frame, *button, 2, INK);
            }
            let tone = if focused { PAPER } else { INK };
            draw_line(frame, *button, &self.buttons[index], 1, tone);
        }
    }
}

/// What a widget reports under a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    /// Nothing the widget owns.
    None,
    /// A list row, by absolute index.
    Row(usize),
    /// A dialog button, by index.
    Button(usize),
}

/// One widget of a screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Widget {
    /// A run of text.
    Text(Text),
    /// A list of rows.
    List(List),
    /// The status bar.
    Status(StatusBar),
    /// A dialog.
    Dialog(Dialog),
    /// A progress view.
    Progress(Progress),
}

impl Widget {
    /// How tall the widget needs to be.
    pub fn height(&self) -> u32 {
        match self {
            Widget::Text(text) => text.height(),
            Widget::List(list) => list
                .row_height
                .saturating_mul(list.rows.len().try_into().unwrap_or(u32::MAX)),
            Widget::Status(_) => STATUS_HEIGHT,
            Widget::Dialog(dialog) => dialog.height(),
            Widget::Progress(_) => PROGRESS_HEIGHT,
        }
    }

    /// Draws the widget into `rect`.
    pub fn draw(&self, frame: &mut Frame, rect: Rect) {
        match self {
            Widget::Text(text) => text.draw(frame, rect),
            Widget::List(list) => list.draw(frame, rect),
            Widget::Status(status) => status.draw(frame, rect),
            Widget::Dialog(dialog) => dialog.draw(frame, rect),
            Widget::Progress(progress) => progress.draw(frame, rect),
        }
    }

    /// The row or button under the point.
    pub fn hit(&self, rect: Rect, x: u32, y: u32) -> Hit {
        match self {
            Widget::List(list) => list.hit(rect, x, y).map(Hit::Row).unwrap_or(Hit::None),
            Widget::Dialog(dialog) => dialog.hit(rect, x, y).map(Hit::Button).unwrap_or(Hit::None),
            _ => Hit::None,
        }
    }
}

/// The width available to text inside a rectangle.
fn inner_width(rect: Rect) -> u32 {
    rect.width.saturating_sub(2 * ROW_INSET)
}

/// The longest prefix of `text` that fits in `max_width`.
///
/// Cutting a string at a character boundary matters: a slice in the middle of
/// a Cyrillic letter is not a string, and the firmware would panic rather
/// than draw a short label.
fn fit_text(text: &str, max_width: u32, scale: u32) -> &str {
    let scale = scale.max(1);
    if font::text_width(text, scale) <= max_width {
        return text;
    }
    let mut end = 0;
    for (index, ch) in text.char_indices() {
        let next = index + ch.len_utf8();
        if font::text_width(&text[..next], scale) > max_width {
            break;
        }
        end = next;
    }
    &text[..end]
}

/// Draws a line of text vertically and horizontally centred in `rect`.
fn draw_line(frame: &mut Frame, rect: Rect, text: &str, scale: u32, tone: Gray) {
    let glyph_height = font::GLYPH_HEIGHT.saturating_mul(scale.max(1));
    if rect.is_empty() || rect.height < glyph_height {
        return;
    }
    let fitted = fit_text(text, rect.width.saturating_sub(16), scale);
    let width = font::text_width(fitted, scale);
    let x = rect.x + rect.width.saturating_sub(width) / 2;
    let y = rect.y + (rect.height - glyph_height) / 2;
    let _ = draw_text_in(frame, frame.dims(), fitted, x, y, scale, tone);
}

/// Fills a rectangle, clipped to the frame.
fn fill_rect(frame: &mut Frame, rect: Rect, tone: Gray) {
    if rect.is_empty() {
        return;
    }
    let dims = frame.dims();
    for y in rect.y..rect.bottom() {
        for x in rect.x..rect.right() {
            if x < dims.width && y < dims.height {
                frame.set(Point::new(x, y), tone);
            }
        }
    }
}

/// Draws a border of `thickness` pixels inside the rectangle's edges.
fn outline(frame: &mut Frame, rect: Rect, thickness: u32, tone: Gray) {
    if rect.is_empty() || thickness == 0 {
        return;
    }
    let dims = frame.dims();
    let thickness = thickness.min(rect.width).min(rect.height);
    for t in 0..thickness {
        for x in rect.x..rect.right() {
            put(frame, dims, x, rect.y + t, tone);
            put(frame, dims, x, rect.bottom() - 1 - t, tone);
        }
        for y in rect.y..rect.bottom() {
            put(frame, dims, rect.x + t, y, tone);
            put(frame, dims, rect.right() - 1 - t, y, tone);
        }
    }
}

/// Draws a filled bar for a percentage, inside `rect`.
fn draw_bar(frame: &mut Frame, rect: Rect, percent: u8, tone: Gray) {
    if rect.is_empty() {
        return;
    }
    let percent = percent.min(100) as u32;
    let width = rect.width * percent / 100;
    if width == 0 {
        return;
    }
    fill_rect(frame, Rect::new(rect.x, rect.y, width, rect.height), tone);
}

/// Draws a bar's outline and its empty interior.
fn draw_bar_outline(frame: &mut Frame, rect: Rect, tone: Gray) {
    if rect.is_empty() {
        return;
    }
    fill_rect(frame, rect, PAPER);
    outline(frame, rect, 2, tone);
}

/// Sets one pixel if it is on the frame.
fn put(frame: &mut Frame, dims: Dimensions, x: u32, y: u32, tone: Gray) {
    if x < dims.width && y < dims.height {
        frame.set(Point::new(x, y), tone);
    }
}

/// The percentage as text: the font has digits, so no formatting is needed
/// beyond the number itself.
fn format_percent(value: u8) -> String {
    let value = value.min(100);
    let mut text = String::new();
    if value >= 100 {
        text.push_str("100");
    } else {
        if value >= 10 {
            text.push((b'0' + value / 10) as char);
        }
        text.push((b'0' + value % 10) as char);
    }
    text.push('%');
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use texet_eink_core::PixelFormat;

    fn frame(width: u32, height: u32) -> Frame {
        let mut frame = Frame::new(Dimensions::new(width, height), PixelFormat::Gray4);
        frame.fill(PAPER);
        frame
    }

    fn row(label: &str) -> Row {
        Row::new(label)
    }

    fn list(count: usize) -> List {
        List::new(
            (0..count)
                .map(|index| row(&format!("row {index}")))
                .collect(),
        )
    }

    // --- The touch rules --------------------------------------------------

    #[test]
    fn the_default_row_is_a_touch_target() {
        let list = list(3);
        assert_eq!(list.row_height, MIN_TOUCH);
        assert!(list.is_sound());
    }

    #[test]
    fn a_row_under_the_minimum_is_refused() {
        let list = list(3).with_row_height(20);
        assert!(!list.is_sound(), "a 20-pixel row must not pass");
    }

    #[test]
    fn the_dialog_buttons_are_touch_targets() {
        let dialog = Dialog::new("SLEEP?")
            .with_line("The book will go to sleep.")
            .with_button("CANCEL")
            .with_button("SLEEP");
        assert!(dialog.is_sound(584));
    }

    #[test]
    fn too_many_buttons_make_a_dialog_unsound() {
        let mut dialog = Dialog::new("PICK");
        for index in 0..12 {
            dialog = dialog.with_button(format!("B{index}"));
        }
        assert!(
            !dialog.is_sound(584),
            "twelve buttons in 584 px cannot all be 64 px wide"
        );
    }

    // --- Focus and the window --------------------------------------------

    #[test]
    fn the_focus_is_clamped_to_the_list() {
        let mut list = list(3);
        assert!(!list.move_focus(-1));
        assert!(list.move_focus(5));
        assert_eq!(list.focus, 2);
        assert!(!list.move_focus(1));
        assert!(list.move_focus(-2));
        assert_eq!(list.focus, 0);
    }

    #[test]
    fn an_empty_list_has_no_focus() {
        let mut list = list(0);
        assert!(!list.move_focus(1));
        assert!(!list.focus_on(3));
        assert_eq!(list.window(400), (0, 0));
        assert!(list.is_sound());
    }

    #[test]
    fn the_window_follows_the_focus() {
        // Ten rows of 64 px in a 640 px panel: ten are visible, so the
        // window has to move only when the focus leaves the first ten.
        let mut list = list(30);
        assert_eq!(list.window(640), (0, 10));
        list.focus_on(15);
        assert_eq!(list.window(640), (6, 16));
        list.focus_on(29);
        assert_eq!(list.window(640), (20, 30));
        list.focus_on(4);
        assert_eq!(list.window(640), (0, 10));
    }

    #[test]
    fn the_window_never_scrolls_past_the_end() {
        let mut list = list(12);
        list.first = 99;
        list.focus = 11;
        assert_eq!(list.window(640), (2, 12));
    }

    // --- Hit tests --------------------------------------------------------

    #[test]
    fn a_tap_finds_the_row_under_it() {
        let list = list(10);
        let rect = Rect::new(8, 56, 584, 640);
        // The third slot's centre.
        let y = rect.y + 2 * list.row_height + list.row_height / 2;
        assert_eq!(list.hit(rect, rect.x + 100, y), Some(2));
        // The gap under a row's fill belongs to that row, not to the next.
        let gap = rect.y + list.row_height - 1;
        assert_eq!(list.hit(rect, rect.x + 100, gap), Some(0));
    }

    #[test]
    fn a_tap_outside_the_list_finds_nothing() {
        let list = list(10);
        let rect = Rect::new(8, 56, 584, 640);
        assert_eq!(list.hit(rect, 0, 60), None);
        assert_eq!(list.hit(rect, rect.x + 100, rect.y + 700), None);
    }

    #[test]
    fn a_tap_maps_to_the_scrolled_row() {
        let mut list = list(30);
        list.focus_on(20);
        let rect = Rect::new(8, 56, 584, 640);
        let (first, _) = list.window(rect.height);
        let y = rect.y + list.row_height / 2;
        assert_eq!(list.hit(rect, rect.x + 10, y), Some(first));
        assert!(first > 0, "the window must have scrolled");
    }

    #[test]
    fn a_dialog_tap_finds_its_button() {
        let dialog = Dialog::new("DELETE?")
            .with_line("This cannot be undone.")
            .with_button("KEEP")
            .with_button("DELETE");
        let rect = Rect::new(40, 200, 520, dialog.height());
        let buttons = dialog.button_rects(rect);
        assert_eq!(buttons.len(), 2);
        let first = buttons[0];
        let second = buttons[1];
        assert_eq!(
            dialog.hit(rect, first.x + first.width / 2, first.y + 10),
            Some(0)
        );
        assert_eq!(
            dialog.hit(rect, second.x + second.width / 2, second.y + 10),
            Some(1)
        );
        assert_eq!(dialog.hit(rect, rect.x + 2, rect.y + 2), None);
    }

    #[test]
    fn the_dialog_focus_wraps() {
        let mut dialog = Dialog::new("?")
            .with_button("A")
            .with_button("B")
            .with_button("C");
        assert!(dialog.move_focus(1));
        assert_eq!(dialog.focus, 1);
        assert!(dialog.move_focus(2));
        assert_eq!(dialog.focus, 0, "3 + 2 wraps to 0");
        assert!(dialog.move_focus(-1));
        assert_eq!(dialog.focus, 2);
    }

    // --- Drawing ----------------------------------------------------------

    #[test]
    fn the_status_bar_is_ink_with_paper_text() {
        let mut frame = frame(600, 48);
        let bar = StatusBar::new("LIBRARY")
            .with_center("12:30")
            .with_right("82%");
        bar.draw(&mut frame, Rect::new(0, 0, 600, STATUS_HEIGHT));
        // The bar's own pixels are ink.
        assert_eq!(frame.get(Point::new(300, 40)), Some(INK));
        // And the label is drawn in paper: the bar holds both tones.
        let paper = (0..48)
            .flat_map(|y| (0..600).map(move |x| (x, y)))
            .filter(|&(x, y)| frame.get(Point::new(x, y)) == Some(PAPER))
            .count();
        assert!(paper > 100, "the status bar must carry paper text");
    }

    #[test]
    fn the_focused_row_is_inverted() {
        let mut frame = frame(600, 400);
        let list = list(4);
        list.draw(&mut frame, Rect::new(0, 0, 600, 300));
        // The first row is focused: its fill is ink.
        assert_eq!(frame.get(Point::new(6, 30)), Some(INK));
        // The second row is paper, with ink text.
        assert_eq!(frame.get(Point::new(300, 100)), Some(PAPER));
    }

    #[test]
    fn the_progress_bar_fills_in_proportion() {
        let mut frame = frame(400, 80);
        Progress::new(50, "Copying").draw(&mut frame, Rect::new(0, 0, 400, PROGRESS_HEIGHT));
        let bar = Rect::new(4, 4 + 8 + font::GLYPH_HEIGHT, 392, 16);
        // A quarter of the way along the bar is ink at 50 %...
        let left = bar.x + 3 + (bar.width - 6) / 4;
        assert_eq!(frame.get(Point::new(left, bar.y + 8)), Some(INK));
        // ...and three quarters along is paper.
        let right = bar.x + 3 + (bar.width - 6) * 3 / 4;
        assert_eq!(frame.get(Point::new(right, bar.y + 8)), Some(PAPER));
    }

    #[test]
    fn the_progress_percentage_is_drawn() {
        assert_eq!(format_percent(0), "0%");
        assert_eq!(format_percent(7), "7%");
        assert_eq!(format_percent(42), "42%");
        assert_eq!(format_percent(100), "100%");
        assert_eq!(format_percent(255), "100%");
    }

    #[test]
    fn text_never_draws_outside_its_rectangle() {
        let mut frame = frame(300, 100);
        let rect = Rect::new(20, 20, 120, 30);
        Text::new("a very long line that cannot possibly fit in this rectangle")
            .draw(&mut frame, rect);
        for y in 0..100 {
            for x in 0..300 {
                if !rect.contains(Point::new(x, y)) {
                    assert_eq!(
                        frame.get(Point::new(x, y)),
                        Some(PAPER),
                        "text escaped at {x},{y}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_dialog_draws_its_title_buttons_and_border() {
        let mut frame = frame(600, 400);
        let dialog = Dialog::new("SLEEP?")
            .with_line("The book will go to sleep.")
            .with_button("CANCEL")
            .with_button("SLEEP");
        let rect = Rect::new(20, 20, 560, dialog.height());
        dialog.draw(&mut frame, rect);

        // The border is ink, the body is paper.
        assert_eq!(frame.get(Point::new(rect.x, rect.y)), Some(INK));
        assert_eq!(
            frame.get(Point::new(rect.x + 500, rect.y + 58)),
            Some(PAPER)
        );
        // The title bar is inverted.
        assert_eq!(frame.get(Point::new(rect.x + 20, rect.y + 20)), Some(INK));
        // The focused button (index 0) is filled; the second is outlined.
        let buttons = dialog.button_rects(rect);
        assert_eq!(
            frame.get(Point::new(buttons[0].x + 10, buttons[0].y + 10)),
            Some(INK)
        );
        assert_eq!(
            frame.get(Point::new(buttons[1].x + 10, buttons[1].y + 10)),
            Some(PAPER)
        );
    }

    #[test]
    fn every_widget_draws_without_panicking() {
        let mut frame = frame(600, 800);
        let widgets = [
            Widget::Text(Text::new("label")),
            Widget::List(list(20)),
            Widget::Status(StatusBar::new("HOME").with_right("12:00")),
            Widget::Dialog(Dialog::new("?").with_line("line").with_button("OK")),
            Widget::Progress(Progress::new(30, "Loading")),
        ];
        for widget in &widgets {
            let rect = Rect::new(8, 56, 584, widget.height().min(700));
            widget.draw(&mut frame, rect);
            let _ = widget.hit(rect, rect.x + 4, rect.y + 4);
        }
    }

    #[test]
    fn a_widget_reports_the_row_it_was_hit_on() {
        let widget = Widget::List(list(5));
        let rect = Rect::new(0, 0, 584, 320);
        let y = 2 * ROW_HEIGHT + 4;
        assert_eq!(widget.hit(rect, 100, y), Hit::Row(2));
        let dialog = Widget::Dialog(Dialog::new("?").with_button("OK"));
        assert_eq!(
            dialog.hit(Rect::new(0, 0, 584, 200), 100, 160),
            Hit::Button(0)
        );
        assert_eq!(Widget::Text(Text::new("x")).hit(rect, 1, 1), Hit::None);
    }

    #[test]
    fn a_cyrillic_label_cuts_on_a_character_boundary() {
        // Fifteen characters of Cyrillic at scale 1 are wider than 40 px;
        // the cut must not split a two-byte letter.
        let text = "Привет, мир! Это тест.";
        let cut = fit_text(text, 40, 1);
        assert!(text.starts_with(cut));
        assert!(cut.len() < text.len());
        assert!(text.is_char_boundary(cut.len()));
    }

    #[test]
    fn a_row_with_a_lead_starts_its_label_after_it() {
        let frame_of = |lead: u32| {
            let mut list = List::new(alloc::vec![Row::new("H").with_lead(lead)]);
            // No row focused: a focused row is an ink bar, and a bar hides
            // what the lead is there to show.
            list.focus = 1;
            let mut frame = Frame::new(Dimensions::new(200, 100), PixelFormat::Gray4);
            frame.fill(Gray::WHITE);
            list.draw(&mut frame, Rect::new(0, 0, 200, 80));
            frame
        };
        // Whether a strip of the row carries ink at all.
        let inked = |frame: &Frame, from: u32, width: u32| {
            (from..from + width).any(|x| {
                (0..ROW_HEIGHT / 2 + 6).any(|y| {
                    frame
                        .get(Point::new(x, y))
                        .is_some_and(|tone| !tone.is_white())
                })
            })
        };
        let plain = frame_of(0);
        let leaded = frame_of(40);
        assert!(
            inked(&plain, ROW_INSET + 6, 8),
            "without a lead the label is at the row's edge"
        );
        assert!(
            !inked(&leaded, ROW_INSET + 6, 40),
            "the lead is left empty for the picture"
        );
        assert!(
            inked(&leaded, ROW_INSET + 6 + 40, 8),
            "the label starts after the lead"
        );
    }
}
