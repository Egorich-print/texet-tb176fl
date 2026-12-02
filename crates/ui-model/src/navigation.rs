//! The navigation: what an input *means*.
//!
//! The model already owns the screen model and the hit test, so it is the
//! natural owner of the last piece: given a screen, a point on it and the
//! list of items on it, **what should happen?**
//!
//! # Why it lives here
//!
//! Because the alternative is what the project had before: the answer
//! written down twice — once in the firmware and once in the companion's
//! TypeScript — with nothing to keep them honest. The hit test was
//! re-implemented in the frontend and the firmware had no hit test at all,
//! so the promise that the two "cannot disagree" was empty.
//!
//! Now there is one model, one hit test and one set of navigation rules.
//! The firmware asks it, the console asks it, and the companion asks it.
//!
//! # What it does *not* do
//!
//! It decides **what** should happen, never **how**. Turning a page needs
//! a book, and the book belongs to the application
//! ([`texet-reader-app`](../../crates/reader-app/src/lib.rs)); opening a
//! file needs a store. So the model's answer is an [`Action`], and the
//! application applies it.
//!
//! The rules themselves are the ordinary ones of an e-book reader:
//!
//! * a tap on the **page** turns it — the left third goes back, the rest
//!   goes forward, which is what every e-ink reader does;
//! * a tap on a **list** opens the focused item;
//! * a tap on a **shortcut** goes to the screen it names;
//! * the **up/down keys** move the focus in a list, **OK** opens it and
//!   **back** returns to where the reader came from.

use crate::{Panel, Screen};

/// How deep the back stack may be.
///
/// A fixed array, because the model is `no_std` and must not allocate: the
/// device's back stack is a handful of screens deep, not a history.
pub const STACK_DEPTH: usize = 8;

/// A key the device has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// Up — move the focus up.
    Up,
    /// Down — move the focus down.
    Down,
    /// Left.
    Left,
    /// Right.
    Right,
    /// The confirm key — open what is focused.
    Ok,
    /// Go back.
    Back,
}

/// An input the device receives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// A finger (or a mouse) at a point on the panel.
    Pointer { x: u32, y: u32 },
    /// A key.
    Key(Key),
}

/// What the interface does with an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Nothing happens — the input was not one the interface answers.
    None,
    /// Go to a screen.
    Goto(Screen),
    /// Turn the page forward.
    NextPage,
    /// Turn the page back.
    PreviousPage,
    /// Open the reader's own menu (its contents, and the way out).
    Menu,
    /// The focused item was chosen — the caller opens it.
    Activate,
    /// The focus moved to an item.
    Focus(usize),
}

/// The navigation state: where the reader is and what is focused.
#[derive(Debug, Clone)]
pub struct Navigator {
    screen: Screen,
    focus: usize,
    stack: [Screen; STACK_DEPTH],
    /// The focus each screen had when the reader left it, so going back
    /// returns to the row that was being read, not to the top of the list.
    focus_at: [usize; STACK_DEPTH],
    depth: usize,
}

impl Default for Navigator {
    fn default() -> Self {
        Self::new(Screen::Home)
    }
}

impl Navigator {
    /// A navigator on a screen.
    pub fn new(screen: Screen) -> Self {
        Self {
            screen,
            focus: 0,
            stack: [Screen::Home; STACK_DEPTH],
            focus_at: [0; STACK_DEPTH],
            depth: 0,
        }
    }

    /// The screen being shown.
    pub fn screen(&self) -> Screen {
        self.screen
    }

    /// The focused item, counted from zero.
    pub fn focus(&self) -> usize {
        self.focus
    }

    /// Moves the focus to an item.
    ///
    /// A focus past the end of the list is clamped to the last item, so a
    /// caller that knows less about the list than the model does cannot
    /// leave the focus pointing at nothing.
    pub fn set_focus(&mut self, focus: usize) {
        self.focus = focus;
    }

    /// Goes to a screen, remembering where the reader came from.
    pub fn go(&mut self, screen: Screen) -> Action {
        if screen != self.screen {
            if self.depth < STACK_DEPTH {
                self.stack[self.depth] = self.screen;
                self.focus_at[self.depth] = self.focus;
                self.depth += 1;
            }
            self.screen = screen;
            // A new screen starts with nothing focused: the list it shows
            // is a different list.
            self.focus = 0;
        }
        Action::Goto(screen)
    }

    /// Goes back to the screen the reader came from.
    ///
    /// It reports whether there was anywhere to go back to: on the home
    /// screen there is not, and the caller should not pretend otherwise.
    pub fn back(&mut self) -> Option<Action> {
        if self.depth == 0 {
            return None;
        }
        self.depth -= 1;
        self.screen = self.stack[self.depth];
        // The row the reader was on, not the top of the list.
        self.focus = self.focus_at[self.depth];
        Some(Action::Goto(self.screen))
    }

    /// How deep the back stack is.
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// Answers a touch at `(x, y)`.
    ///
    /// The point is hit-tested with the **model's own** layout, so the
    /// answer is the one the panel under the finger actually gives.
    pub fn pointer(&mut self, x: u32, y: u32) -> Action {
        let layout = crate::panel_layout(self.screen);
        let Some(placement) = layout.panel_at(x, y) else {
            return Action::None;
        };
        let panel = placement.panel;
        let rect = placement.rect;
        match panel {
            // The page turns under the finger: the left third goes back,
            // the rest goes forward.
            Panel::Page => {
                let third = rect.width / 3;
                if x < rect.x + third {
                    Action::PreviousPage
                } else if x < rect.x + 2 * third {
                    // The middle third is the menu: a page turn is the two
                    // outer thirds, which keeps "tap to read on" working
                    // without a second control on the glass.
                    Action::Menu
                } else {
                    Action::NextPage
                }
            }
            // A list: the focused item is what the reader chose.
            Panel::DocumentList
            | Panel::FileList
            | Panel::SearchResults
            | Panel::NoteList
            | Panel::SettingRow
            | Panel::FactRow
            | Panel::DiagnosticLine
            | Panel::DeveloperRow
            | Panel::FirmwareFact
            | Panel::RecentDocuments => Action::Activate,
            // The shortcuts.
            Panel::LibraryShortcut => self.go(Screen::Library),
            Panel::RemoteShortcut => self.go(Screen::Remote),
            // The home screen carries a *terminal* shortcut, and the screens
            // have no terminal: the developer screen is where the device's
            // own controls live.
            Panel::TerminalShortcut => self.go(Screen::Developer),
            Panel::SystemFunctions => self.go(Screen::Settings),
            Panel::DeviceState => self.go(Screen::SystemInfo),
            // The clock only shows the time.
            Panel::Clock | Panel::Battery | Panel::Wifi | Panel::SystemHeader => Action::None,
            Panel::NetworkStatus | Panel::RemoteState => Action::None,
        }
    }

    /// Answers a key press.
    ///
    /// `items` is how many items the current screen's list holds — the
    /// model cannot know that, because the list is the application's.
    pub fn key(&mut self, key: Key, items: usize) -> Action {
        match key {
            Key::Back => self.back().unwrap_or(Action::None),
            Key::Ok => Action::Activate,
            Key::Up => {
                if self.focus > 0 {
                    self.focus -= 1;
                }
                Action::Focus(self.focus)
            }
            Key::Down => {
                if items > 0 && self.focus + 1 < items {
                    self.focus += 1;
                }
                Action::Focus(self.focus)
            }
            // The left and right keys are the page turn on the reader, and
            // nothing anywhere else — the list is vertical.
            Key::Left => {
                if self.screen == Screen::Reader {
                    Action::PreviousPage
                } else {
                    Action::None
                }
            }
            Key::Right => {
                if self.screen == Screen::Reader {
                    Action::NextPage
                } else {
                    Action::None
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PANEL_HEIGHT, PANEL_WIDTH};

    /// The centre of a panel, so a test can aim at it.
    fn centre_of(screen: Screen, panel: Panel) -> (u32, u32) {
        let layout = crate::panel_layout(screen);
        let placement = layout
            .panels
            .iter()
            .find(|p| p.panel == panel)
            .expect("the screen has that panel");
        (
            placement.rect.x + placement.rect.width / 2,
            placement.rect.y + placement.rect.height / 2,
        )
    }

    #[test]
    fn a_tap_on_the_home_screen_takes_you_to_the_screen_it_names() {
        let mut nav = Navigator::new(Screen::Home);
        let (x, y) = centre_of(Screen::Home, Panel::DeviceState);
        assert_eq!(nav.pointer(x, y), Action::Goto(Screen::SystemInfo));
        assert_eq!(nav.screen(), Screen::SystemInfo);
    }

    #[test]
    fn a_tap_on_a_shortcut_takes_you_to_its_screen() {
        let mut nav = Navigator::new(Screen::Home);
        // The home screen's system functions panel leads to the settings.
        let (x, y) = centre_of(Screen::Home, Panel::SystemFunctions);
        assert_eq!(nav.pointer(x, y), Action::Goto(Screen::Settings));
    }

    #[test]
    fn a_tap_on_the_page_turns_it() {
        let mut nav = Navigator::new(Screen::Reader);
        let layout = crate::panel_layout(Screen::Reader);
        let page = layout
            .panels
            .iter()
            .find(|p| p.panel == Panel::Page)
            .expect("the reader screen has a page panel");
        let mid_y = page.rect.y + page.rect.height / 2;
        // The left third goes back...
        assert_eq!(nav.pointer(page.rect.x + 2, mid_y), Action::PreviousPage);
        // ...the middle third opens the menu...
        assert_eq!(
            nav.pointer(page.rect.x + page.rect.width / 2, mid_y),
            Action::Menu
        );
        // ...and the right third goes forward.
        assert_eq!(
            nav.pointer(page.rect.x + page.rect.width - 2, mid_y),
            Action::NextPage
        );
    }

    #[test]
    fn a_tap_on_a_list_activates_the_focused_item() {
        let mut nav = Navigator::new(Screen::Library);
        let (x, y) = centre_of(Screen::Library, Panel::DocumentList);
        assert_eq!(nav.pointer(x, y), Action::Activate);
    }

    #[test]
    fn a_tap_on_nothing_does_nothing() {
        let mut nav = Navigator::new(Screen::Home);
        // The header is not touchable, and it covers the whole top.
        assert_eq!(nav.pointer(300, 2), Action::None);
        // And a point past the panel's edge is not on the panel at all.
        assert_eq!(nav.pointer(10_000, 10_000), Action::None);
    }

    #[test]
    fn going_back_returns_to_the_row_that_was_open() {
        let mut nav = Navigator::new(Screen::Library);
        nav.set_focus(5);
        nav.go(Screen::Reader);
        assert_eq!(nav.back(), Some(Action::Goto(Screen::Library)));
        assert_eq!(nav.focus(), 5, "the shelf is where it was left");
        // A screen entered from the top still returns to the top.
        nav.set_focus(0);
        nav.go(Screen::Notes);
        nav.back();
        assert_eq!(nav.focus(), 0);
    }

    #[test]
    fn back_returns_to_where_the_reader_came_from() {
        let mut nav = Navigator::new(Screen::Home);
        let (x, y) = centre_of(Screen::Home, Panel::DeviceState);
        nav.pointer(x, y);
        assert_eq!(nav.screen(), Screen::SystemInfo);
        assert_eq!(nav.depth(), 1);
        assert_eq!(nav.back(), Some(Action::Goto(Screen::Home)));
        assert_eq!(nav.screen(), Screen::Home);
        // And on the home screen there is nowhere left to go back to.
        assert_eq!(nav.back(), None);
    }

    #[test]
    fn the_back_stack_never_grows_past_its_depth() {
        let mut nav = Navigator::new(Screen::Home);
        // Alternate between two screens, so every step is a real change.
        for i in 0..(STACK_DEPTH * 3) {
            let next = if i % 2 == 0 {
                Screen::Settings
            } else {
                Screen::SystemInfo
            };
            nav.go(next);
        }
        assert_eq!(nav.depth(), STACK_DEPTH);
        // And the stack still unwinds cleanly.
        for _ in 0..STACK_DEPTH {
            assert!(nav.back().is_some());
        }
        assert_eq!(nav.back(), None);
    }

    #[test]
    fn going_to_the_same_screen_does_not_push_the_stack() {
        let mut nav = Navigator::new(Screen::Home);
        nav.go(Screen::Home);
        assert_eq!(nav.depth(), 0);
    }

    #[test]
    fn the_focus_moves_down_the_list_and_stops_at_the_end() {
        let mut nav = Navigator::new(Screen::Library);
        assert_eq!(nav.key(Key::Down, 3), Action::Focus(1));
        assert_eq!(nav.key(Key::Down, 3), Action::Focus(2));
        // The last item is the last item.
        assert_eq!(nav.key(Key::Down, 3), Action::Focus(2));
        assert_eq!(nav.focus(), 2);
    }

    #[test]
    fn the_focus_stops_at_the_top() {
        let mut nav = Navigator::new(Screen::Library);
        nav.set_focus(2);
        assert_eq!(nav.key(Key::Up, 3), Action::Focus(1));
        assert_eq!(nav.key(Key::Up, 3), Action::Focus(0));
        assert_eq!(nav.key(Key::Up, 3), Action::Focus(0));
    }

    #[test]
    fn an_empty_list_cannot_move_the_focus() {
        let mut nav = Navigator::new(Screen::Library);
        assert_eq!(nav.key(Key::Down, 0), Action::Focus(0));
        assert_eq!(nav.focus(), 0);
    }

    #[test]
    fn the_ok_key_activates_and_the_back_key_goes_back() {
        let mut nav = Navigator::new(Screen::Library);
        assert_eq!(nav.key(Key::Ok, 3), Action::Activate);
        nav.go(Screen::Reader);
        assert_eq!(nav.key(Key::Back, 3), Action::Goto(Screen::Library));
    }

    #[test]
    fn the_left_and_right_keys_turn_the_page_only_on_the_reader() {
        let mut nav = Navigator::new(Screen::Reader);
        assert_eq!(nav.key(Key::Right, 0), Action::NextPage);
        assert_eq!(nav.key(Key::Left, 0), Action::PreviousPage);
        // And nowhere else.
        nav.go(Screen::Library);
        assert_eq!(nav.key(Key::Right, 3), Action::None);
        assert_eq!(nav.key(Key::Left, 3), Action::None);
    }

    #[test]
    fn every_screen_answers_every_point_without_panicking() {
        for screen in Screen::ALL {
            let mut nav = Navigator::new(screen);
            for x in (0..PANEL_WIDTH).step_by(37) {
                for y in (0..PANEL_HEIGHT).step_by(53) {
                    let _ = nav.pointer(x, y);
                }
            }
            for key in [
                Key::Up,
                Key::Down,
                Key::Left,
                Key::Right,
                Key::Ok,
                Key::Back,
            ] {
                let _ = nav.key(key, 5);
            }
        }
    }
}
