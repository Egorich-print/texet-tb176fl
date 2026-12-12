//! The on-device interface: the thirteen screens, their panels and the rules
//! the layout obeys.
//!
//! This crate is the **model**, not the drawing. It knows which panels a
//! screen is made of, where they sit on the 600×800 panel, and which of them
//! may be updated on their own — and it knows nothing about fonts, canvases
//! or the compositor. That split is the point: the same model can be drawn by
//! the firmware's renderer, by the host simulator and by the desktop
//! companion, and the *layout* can be tested without a screen.
//!
//! # The rules the layout obeys
//!
//! E-Ink is slow and has no animation. So:
//!
//! * a touch target is never smaller than [`MIN_TOUCH`] on a side — the
//!   panel is a finger, not a mouse;
//! * the panels a screen is made of are laid out in a **grid**, and the grid
//!   is computed from the screen's real size, not from a hard-coded one;
//! * every panel carries a **zone**: whether it may be refreshed on its own
//!   or has to take the whole screen with it. That distinction is what the
//!   compositor's partial update is built on, so it belongs to the model and
//!   not to the drawing code.
//!
//! The visual language the mission asks for — industrial, informative,
//! terminal typography, an expressive grid and minimal navigation — is a
//! property of the *content* of the panels; this crate fixes the structure.

#![cfg_attr(not(test), no_std)]
extern crate alloc;

pub mod navigation;

use alloc::vec::Vec;

use texet_common::{Dimensions, Rect};

/// The panel's real width: **600**. The panel is portrait — the owner has
/// the device in front of them and that is what it shows. Evidence:
/// `E-043b` (the factory's `0x258`) and the device itself.
pub const PANEL_WIDTH: u32 = 600;
/// The panel's real height: **800**. Evidence: `E-043b` (the factory's
/// `0x320`) and the device itself.
pub const PANEL_HEIGHT: u32 = 800;

/// The smallest side a touch target may have.
///
/// A finger on the 600×800 panel, read at arm's length: anything under about
/// 8 mm is a miss. The panel is 6.5 inches wide, so 48 pixels is about
/// 3.9 mm — too small. 64 pixels is about 5.2 mm, which is the lower end of
/// what a thumb can hit reliably.
pub const MIN_TOUCH: u32 = 64;

/// The thirteen screens the product uses (ADR-0021).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// The home screen: a compact system header and the usual shortcuts.
    Home,
    /// The document library.
    Library,
    /// The reader.
    Reader,
    /// Search in the open book and in the library.
    Search,
    /// Bookmarks, highlights and notes.
    Notes,
    /// Settings.
    Settings,
    /// The file manager.
    Files,
    /// Network and Wi-Fi.
    Network,
    /// The remote display and the host-rendered browser path.
    Remote,
    /// System information.
    SystemInfo,
    /// Hardware diagnostics.
    Diagnostics,
    /// Firmware and recovery information.
    Firmware,
    /// Developer mode.
    Developer,
}

impl Screen {
    /// Every screen, in the product's order (ADR-0021).
    pub const ALL: [Screen; 13] = [
        Screen::Home,
        Screen::Library,
        Screen::Reader,
        Screen::Search,
        Screen::Notes,
        Screen::Settings,
        Screen::Files,
        Screen::Network,
        Screen::Remote,
        Screen::SystemInfo,
        Screen::Diagnostics,
        Screen::Firmware,
        Screen::Developer,
    ];

    /// The screen's name, as the interface shows it.
    pub const fn title(self) -> &'static str {
        match self {
            Screen::Home => "HOME",
            Screen::Library => "LIBRARY",
            Screen::Reader => "READER",
            Screen::Search => "SEARCH",
            Screen::Notes => "NOTES",
            Screen::Settings => "SETTINGS",
            Screen::Files => "FILES",
            Screen::Network => "NETWORK",
            Screen::Remote => "REMOTE",
            Screen::SystemInfo => "SYSTEM",
            Screen::Diagnostics => "DIAGNOSTICS",
            Screen::Firmware => "FIRMWARE",
            Screen::Developer => "DEVELOPER",
        }
    }

    /// The screen with the given title, if there is one.
    ///
    /// The titles are the screens' names in the store and on the wire, so
    /// this is how a name finds its screen — the same one-directional
    /// question `Format::from_name` answers for the document formats.
    pub fn from_title(title: &str) -> Option<Screen> {
        Screen::ALL
            .iter()
            .copied()
            .find(|s| s.title().eq_ignore_ascii_case(title))
    }
}

/// A panel on a screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    /// The compact system header: time, battery, Wi-Fi.
    SystemHeader,
    /// The clock.
    Clock,
    /// The battery state.
    Battery,
    /// The Wi-Fi state.
    Wifi,
    /// The most recently opened documents.
    RecentDocuments,
    /// A shortcut to the library.
    LibraryShortcut,
    /// A shortcut to the remote display.
    RemoteShortcut,
    /// A shortcut to the terminal.
    TerminalShortcut,
    /// The device's state.
    DeviceState,
    /// The system functions panel.
    SystemFunctions,
    /// The document list.
    DocumentList,
    /// The page being read.
    Page,
    /// The file list.
    FileList,
    /// Search results.
    SearchResults,
    /// Bookmarks, highlights and notes.
    NoteList,
    /// The network status.
    NetworkStatus,
    /// The remote display's state.
    RemoteState,
    /// A settings row.
    SettingRow,
    /// A fact in the system information list.
    FactRow,
    /// A diagnostic line.
    DiagnosticLine,
    /// A developer switch.
    DeveloperRow,
    /// A firmware or recovery fact.
    FirmwareFact,
}

impl Panel {
    /// The label the interface shows for this panel.
    ///
    /// The dictionary lives in the **model** so the firmware, the host
    /// renderer and the companion all show the same word; before it was here
    /// the label was private to `texet-ui-render`, and a second renderer
    /// would have had to invent its own.
    pub const fn title(self) -> &'static str {
        match self {
            Panel::SystemHeader => "SYSTEM",
            Panel::Clock => "ЧАСЫ",
            Panel::Battery => "BATTERY",
            Panel::Wifi => "WIFI",
            Panel::RecentDocuments => "НЕДАВНИЕ",
            Panel::LibraryShortcut => "БИБЛИОТЕКА",
            Panel::RemoteShortcut => "REMOTE",
            Panel::TerminalShortcut => "TERMINAL",
            Panel::DeviceState => "УСТРОЙСТВО",
            Panel::SystemFunctions => "СИСТЕМА",
            Panel::DocumentList => "DOCUMENTS",
            Panel::Page => "PAGE",
            Panel::FileList => "FILES",
            Panel::SearchResults => "SEARCH",
            Panel::NoteList => "NOTES",
            Panel::NetworkStatus => "NETWORK",
            Panel::RemoteState => "REMOTE",
            Panel::SettingRow => "НАСТРОЙКИ",
            Panel::FactRow => "FACT",
            Panel::DiagnosticLine => "DIAGNOSTIC",
            Panel::DeveloperRow => "DEVELOPER",
            Panel::FirmwareFact => "FIRMWARE",
        }
    }
}

/// Whether a panel may be refreshed on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    /// The panel changes on its own — it can take a partial update.
    Partial,
    /// The panel belongs to the whole screen: it changes only when the
    /// screen does, so it never triggers a refresh by itself.
    Whole,
}

/// One panel and where it sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// Which panel this is.
    pub panel: Panel,
    /// Where it sits on the screen.
    pub rect: Rect,
    /// Whether it may be refreshed on its own.
    pub zone: Zone,
    /// Whether the user can touch it.
    ///
    /// The system header is a status line, not a control: it may be short.
    /// Everything the user can actually hit must be at least
    /// [`MIN_TOUCH`] on a side.
    pub touchable: bool,
}

/// A screen's layout: its panels, in reading order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// Which screen this is.
    pub screen: Screen,
    /// The size the layout was computed for.
    pub dims: Dimensions,
    /// The panels, top to bottom.
    pub panels: Vec<Placement>,
}

impl Layout {
    /// The panels that may take a partial update.
    pub fn partial_zones(&self) -> Vec<Rect> {
        self.panels
            .iter()
            .filter(|p| p.zone == Zone::Partial)
            .map(|p| p.rect)
            .collect()
    }

    /// The panel under the point `(x, y)`.
    ///
    /// Later panels are drawn on top of earlier ones, so they are hit-tested
    /// first; a point that is inside two panels belongs to the one on top.
    /// A point outside every panel belongs to no panel.
    ///
    /// **This is the hit test.** The firmware and the desktop companion both
    /// ask it, so they cannot disagree about what is under the finger. (The
    /// companion used to re-implement it in TypeScript while the firmware had
    /// none at all — so the promise that the two "cannot disagree" was empty:
    /// there was nothing to agree with.) It is a pure function of the layout,
    /// so it is host-testable without a device.
    pub fn panel_at(&self, x: u32, y: u32) -> Option<&Placement> {
        self.panels.iter().rev().find(|p| {
            let r = p.rect;
            // Subtract only after the lower-bound checks: unlike `x + width`,
            // these offsets cannot overflow for a malformed external layout.
            x >= r.x && x - r.x < r.width && y >= r.y && y - r.y < r.height
        })
    }

    /// Whether every panel is inside the screen and every panel the user can
    /// touch is big enough to hit.
    pub fn is_sound(&self) -> bool {
        self.panels.iter().all(|p| {
            let r = p.rect;
            // Check the origins before subtracting them from the dimensions.
            // This also rejects rectangles whose far edge would exceed u32.
            let inside = r.x <= self.dims.width
                && r.width <= self.dims.width - r.x
                && r.y <= self.dims.height
                && r.height <= self.dims.height - r.y;
            let big_enough = !p.touchable || (r.width >= MIN_TOUCH && r.height >= MIN_TOUCH);
            inside && big_enough
        })
    }
}

/// The screen's outer margin: one number for every edge, so the page reads as
/// a page and not as a box drawn near the edges.
pub const MARGIN: u32 = 16;

/// The gap between two panels. Panels never share an edge: two 2-pixel borders
/// meeting make a 4-pixel line that reads as a different weight of rule.
pub const GUTTER: u32 = 16;

/// The system's header: time, battery, Wi-Fi — one line, always on top.
pub const HEADER_HEIGHT: u32 = 64;

/// Computes a screen's layout for the given panel size.
///
/// The panel is normally the device's own 600×800, but the layout is computed
/// from whatever size it is given, so the host preview and the firmware agree
/// by construction.
pub fn layout(screen: Screen, dims: Dimensions) -> Layout {
    let mut panels = Vec::new();
    let header = Rect::new(0, 0, dims.width, HEADER_HEIGHT);
    panels.push(Placement {
        panel: Panel::SystemHeader,
        rect: header,
        zone: Zone::Whole,
        touchable: false,
    });

    let top = HEADER_HEIGHT + GUTTER;
    let body_h = dims.height.saturating_sub(top + MARGIN);
    let body_w = dims.width.saturating_sub(2 * MARGIN);

    match screen {
        Screen::Home => {
            // The mission's home screen: a compact system header (time,
            // battery, Wi-Fi), the clock, the device's state, the system
            // functions — the library, the browser, the terminal — and the
            // most recent documents.
            //
            // A left column of state, a right column of shortcuts, and the
            // recent documents across the bottom.
            // Three rows of equal height, each split into two columns, with
            // the same gutter between them as the page has at its edge. The
            // old form let the columns keep different rhythms and put panels
            // edge to edge, which doubled the borders and made the labels sit
            // at uneven heights.
            let col = (body_w - GUTTER) / 2;
            let right = MARGIN + col + GUTTER;
            let third = (body_h - 2 * GUTTER) / 3;
            let row = |index: u32| top + index * (third + GUTTER);
            panels.push(Placement {
                panel: Panel::Clock,
                rect: Rect::new(MARGIN, row(0), col, third),
                zone: Zone::Partial,
                touchable: true,
            });
            panels.push(Placement {
                panel: Panel::SystemFunctions,
                rect: Rect::new(right, row(0), col, third),
                zone: Zone::Partial,
                touchable: true,
            });
            panels.push(Placement {
                panel: Panel::DeviceState,
                rect: Rect::new(MARGIN, row(1), col, third),
                zone: Zone::Partial,
                touchable: true,
            });
            panels.push(Placement {
                panel: Panel::LibraryShortcut,
                rect: Rect::new(right, row(1), col, third),
                zone: Zone::Partial,
                touchable: true,
            });
            panels.push(Placement {
                panel: Panel::RecentDocuments,
                // Across the bottom, as the screen's own description says.
                rect: Rect::new(MARGIN, row(2), body_w, third),
                zone: Zone::Partial,
                touchable: true,
            });
        }
        Screen::Library | Screen::Files => {
            panels.push(Placement {
                panel: if screen == Screen::Library {
                    Panel::DocumentList
                } else {
                    Panel::FileList
                },
                rect: Rect::new(MARGIN, top, body_w, body_h),
                zone: Zone::Partial,
                touchable: true,
            });
        }
        Screen::Reader => {
            panels.push(Placement {
                panel: Panel::Page,
                rect: Rect::new(MARGIN, top, body_w, body_h),
                zone: Zone::Partial,
                touchable: true,
            });
        }
        Screen::Search => {
            panels.push(Placement {
                panel: Panel::SearchResults,
                rect: Rect::new(MARGIN, top, body_w, body_h),
                zone: Zone::Partial,
                touchable: true,
            });
        }
        Screen::Notes => {
            panels.push(Placement {
                panel: Panel::NoteList,
                rect: Rect::new(MARGIN, top, body_w, body_h),
                zone: Zone::Partial,
                touchable: true,
            });
        }
        Screen::Network | Screen::Remote => {
            panels.push(Placement {
                panel: if screen == Screen::Network {
                    Panel::NetworkStatus
                } else {
                    Panel::RemoteState
                },
                rect: Rect::new(MARGIN, top, body_w, body_h),
                zone: Zone::Partial,
                touchable: true,
            });
        }
        Screen::Settings | Screen::Developer => {
            panels.push(Placement {
                panel: if screen == Screen::Settings {
                    Panel::SettingRow
                } else {
                    Panel::DeveloperRow
                },
                rect: Rect::new(MARGIN, top, body_w, body_h),
                zone: Zone::Partial,
                touchable: true,
            });
        }
        Screen::SystemInfo | Screen::Diagnostics | Screen::Firmware => {
            panels.push(Placement {
                panel: if screen == Screen::SystemInfo {
                    Panel::FactRow
                } else if screen == Screen::Diagnostics {
                    Panel::DiagnosticLine
                } else {
                    Panel::FirmwareFact
                },
                rect: Rect::new(MARGIN, top, body_w, body_h),
                zone: Zone::Partial,
                touchable: true,
            });
        }
    }

    Layout {
        screen,
        dims,
        panels,
    }
}

/// The layout of the device's own panel.
pub fn panel_layout(screen: Screen) -> Layout {
    layout(screen, Dimensions::new(PANEL_WIDTH, PANEL_HEIGHT))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_home_panels_do_not_overlap() {
        let layout = panel_layout(Screen::Home);
        for (i, a) in layout.panels.iter().enumerate() {
            for b in layout.panels.iter().skip(i + 1) {
                let a = a.rect;
                let b = b.rect;
                let overlap = a.x < b.x + b.width
                    && b.x < a.x + a.width
                    && a.y < b.y + b.height
                    && b.y < a.y + a.height;
                assert!(!overlap, "two Home panels overlap");
            }
        }
    }

    #[test]
    fn the_home_grid_shares_one_right_edge() {
        let layout = panel_layout(Screen::Home);
        let right = |panel| {
            layout
                .panels
                .iter()
                .find(|p| p.panel == panel)
                .map(|p| p.rect.x + p.rect.width)
                .expect("the panel is placed")
        };
        let page = PANEL_WIDTH - MARGIN;
        assert_eq!(right(Panel::SystemFunctions), page);
        assert_eq!(right(Panel::RecentDocuments), page);
        // The columns are one gutter apart, and the seam is the same in both
        // rows -- the two rhythms the old form had are gone.
        let left = |panel| {
            layout
                .panels
                .iter()
                .find(|p| p.panel == panel)
                .map(|p| p.rect.x)
                .expect("the panel is placed")
        };
        assert_eq!(right(Panel::Clock) + GUTTER, left(Panel::SystemFunctions));
        assert_eq!(
            right(Panel::DeviceState) + GUTTER,
            left(Panel::LibraryShortcut)
        );
        assert_eq!(left(Panel::SystemFunctions), left(Panel::LibraryShortcut));
    }

    /// The page has one margin on every edge, one gutter between panels, and
    /// every panel is a touch target. The layout drifted twice before this
    /// test existed: an 8-pixel edge against a 16-pixel gutter, and panels
    /// set edge to edge so their borders doubled.
    #[test]
    fn the_page_has_one_margin_one_gutter_and_no_shared_edges() {
        let layout = panel_layout(Screen::Home);
        let dims = layout.dims;
        for placement in &layout.panels {
            let r = placement.rect;
            if placement.panel == Panel::SystemHeader {
                assert_eq!(
                    (r.x, r.y, r.width, r.height),
                    (0, 0, dims.width, HEADER_HEIGHT)
                );
                continue;
            }
            assert!(
                r.x >= MARGIN,
                "{} starts left of the margin",
                placement.panel.title()
            );
            assert!(
                r.y >= HEADER_HEIGHT + GUTTER,
                "{} starts under the header",
                placement.panel.title()
            );
            assert!(
                r.x + r.width <= dims.width - MARGIN,
                "{} runs past the right margin",
                placement.panel.title()
            );
            assert!(
                r.y + r.height <= dims.height - MARGIN,
                "{} runs past the bottom margin",
                placement.panel.title()
            );
            if placement.touchable {
                assert!(
                    r.width >= MIN_TOUCH && r.height >= MIN_TOUCH,
                    "{} is smaller than a finger",
                    placement.panel.title()
                );
            }
        }
        // No two panels touch: every pair is at least one gutter apart on the
        // axis they are separated along.
        let body: Vec<_> = layout
            .panels
            .iter()
            .filter(|p| p.panel != Panel::SystemHeader)
            .collect();
        for (index, a) in body.iter().enumerate() {
            for b in body.iter().skip(index + 1) {
                let (a_rect, b_rect) = (a.rect, b.rect);
                let apart_x = a_rect.x + a_rect.width + GUTTER <= b_rect.x
                    || b_rect.x + b_rect.width + GUTTER <= a_rect.x;
                let apart_y = a_rect.y + a_rect.height + GUTTER <= b_rect.y
                    || b_rect.y + b_rect.height + GUTTER <= a_rect.y;
                assert!(
                    apart_x || apart_y,
                    "{} and {} share an edge",
                    a.panel.title(),
                    b.panel.title()
                );
            }
        }
    }

    #[test]
    fn there_are_thirteen_screens() {
        assert_eq!(Screen::ALL.len(), 13);
        let mut titles = Vec::new();
        for screen in Screen::ALL {
            assert!(!titles.contains(&screen.title()), "duplicate title");
            titles.push(screen.title());
        }
    }

    #[test]
    fn every_screen_lays_out_on_the_real_panel() {
        for screen in Screen::ALL {
            let layout = panel_layout(screen);
            assert!(
                layout.is_sound(),
                "{:?} has a panel that is too small",
                screen
            );
            assert!(!layout.panels.is_empty());
            // The header is always first.
            assert_eq!(layout.panels[0].panel, Panel::SystemHeader);
        }
    }

    #[test]
    fn the_layout_follows_the_panel_it_is_given() {
        let wide = layout(Screen::Library, Dimensions::new(1024, 768));
        let narrow = layout(Screen::Library, Dimensions::new(800, 600));
        assert!(wide.panels[1].rect.width > narrow.panels[1].rect.width);
    }

    #[test]
    fn the_home_screen_offers_the_shortcuts_the_mission_lists() {
        let layout = panel_layout(Screen::Home);
        let panels: Vec<Panel> = layout.panels.iter().map(|p| p.panel).collect();
        assert!(panels.contains(&Panel::Clock));
        assert!(panels.contains(&Panel::DeviceState));
        assert!(panels.contains(&Panel::SystemFunctions));
        assert!(panels.contains(&Panel::RecentDocuments));
    }

    #[test]
    fn the_header_is_never_a_partial_zone() {
        for screen in Screen::ALL {
            let layout = panel_layout(screen);
            assert_eq!(layout.panels[0].zone, Zone::Whole);
        }
    }

    // --- The hit test -----------------------------------------------------
    //
    // The hit test is the model's, so the firmware and the console cannot
    // disagree about what is under the finger. If it is not in the model,
    // the promise is empty.

    #[test]
    fn a_point_inside_a_panel_finds_that_panel() {
        for screen in Screen::ALL {
            let layout = panel_layout(screen);
            for p in &layout.panels {
                // A point in the middle of the panel.
                let x = p.rect.x + p.rect.width / 2;
                let y = p.rect.y + p.rect.height / 2;
                let hit = layout.panel_at(x, y).expect("the point is inside a panel");
                // It may be a panel drawn *on top* of this one, but it must
                // be a panel of this screen, and the point must be inside it.
                assert!(hit.rect.x <= x && x < hit.rect.x + hit.rect.width);
                assert!(hit.rect.y <= y && y < hit.rect.y + hit.rect.height);
            }
        }
    }

    #[test]
    fn a_point_outside_every_panel_finds_nothing() {
        for screen in Screen::ALL {
            let layout = panel_layout(screen);
            // The panel layout is built for the panel's real geometry.
            assert!(
                layout
                    .panel_at(layout.dims.width + 10, layout.dims.height + 10)
                    .is_none(),
                "{:?}: a point outside the screen hit a panel",
                screen
            );
            assert!(
                layout.panel_at(0, 0).is_some(),
                "{:?}: the origin hit nothing",
                screen
            );
        }
    }

    #[test]
    fn the_topmost_panel_wins() {
        // Two panels that overlap: the one drawn later is on top, so it is
        // the one under the finger.
        let layout = Layout {
            screen: Screen::Home,
            dims: Dimensions::new(600, 800),
            panels: vec![
                Placement {
                    panel: Panel::Clock,
                    rect: Rect::new(0, 0, 100, 100),
                    zone: Zone::Partial,
                    touchable: true,
                },
                Placement {
                    panel: Panel::DeviceState,
                    rect: Rect::new(50, 50, 100, 100),
                    zone: Zone::Partial,
                    touchable: true,
                },
            ],
        };
        let hit = layout.panel_at(60, 60).expect("the point is in both");
        assert_eq!(hit.panel, Panel::DeviceState, "the later panel is on top");
        // A point only in the earlier panel still finds it.
        assert_eq!(layout.panel_at(10, 10).unwrap().panel, Panel::Clock);
    }

    #[test]
    fn rectangles_at_the_integer_limit_do_not_wrap() {
        let layout = Layout {
            screen: Screen::Home,
            dims: Dimensions::new(600, 800),
            panels: vec![Placement {
                panel: Panel::Clock,
                rect: Rect::new(u32::MAX - 5, u32::MAX - 5, 10, 10),
                zone: Zone::Partial,
                touchable: false,
            }],
        };
        // Both points belong to the mathematical rectangle. In particular,
        // u32::MAX is not lost by a wrapped `origin + width` calculation.
        assert!(layout.panel_at(u32::MAX, u32::MAX).is_some());
        assert!(layout.panel_at(u32::MAX - 5, u32::MAX - 5).is_some());
        assert!(
            !layout.is_sound(),
            "the out-of-screen far edge must fail validation"
        );
    }

    #[test]
    fn the_hit_test_agrees_with_the_panel_list() {
        // Every touchable panel must be reachable: its own centre finds *a*
        // panel, and that panel must be touchable — otherwise the finger
        // lands on something the user cannot press.
        for screen in Screen::ALL {
            let layout = panel_layout(screen);
            for p in &layout.panels {
                if !p.touchable {
                    continue;
                }
                let x = p.rect.x + p.rect.width / 2;
                let y = p.rect.y + p.rect.height / 2;
                if let Some(hit) = layout.panel_at(x, y) {
                    assert!(
                        hit.touchable,
                        "{:?}: the touchable panel {:?} is covered by {:?}",
                        screen, p.panel, hit.panel
                    );
                }
            }
        }
    }
}
