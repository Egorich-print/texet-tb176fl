//! The panel's **calibration pattern** — the image the residual measurement
//! is taken from.
//!
//! # What is being measured
//!
//! The glass keeps a memory of what it showed. After a refresh that memory
//! is the **residual image**, and the simulator's residue model
//! (`texet_eink_simulator`) is a **calibration** — a constant per refresh
//! mode — until a photograph of this board's own glass says what it is.
//!
//! A photograph of a *page of text* cannot say it: the strokes are thin, the
//! residual is faint, and there is nothing to measure against. The pattern is
//! built so that one photograph carries **everything**:
//!
//! * a **clean ladder** — sixteen patches, one per grey level, which the
//!   second refresh does **not** touch. It is the *reference*: it says how
//!   this panel renders each level, so a faint tint in the other ladder can
//!   be read as a number of levels rather than as "a bit grey";
//! * a **residual ladder** — sixteen patches, which the second refresh
//!   **inverts**. Each of them was drawn in one tone and is asked for the
//!   opposite one, and what the glass shows afterwards is the residual: how
//!   much of the old tone survived the new drive.
//!
//! The sixteen inversions cover the whole range: the first patch is asked to
//! go from black to white and the last from white to black — the two changes
//! that leave the most visible ghost — and the middle ones are asked for
//! changes of a single level, which the table's balance says are the
//! **weakest** drives (`E-282`).
//!
//! # Why the second refresh is a *differential* one
//!
//! A **full** refresh carries the opposite extreme of every target and moves
//! every pixel — it **cleans** the glass, which is exactly what makes it
//! useless for this measurement. A **differential** refresh carries the tone
//! each pixel is in now, and the table's balance cancels out on the diagonal:
//! a pixel that did not change is **not moved**, so it keeps its tone — and
//! the clean ladder is what proves it (`firmware/drivers/src/lanes.rs`).
//!
//! # The pattern is a *description*, not a picture
//!
//! [`Calibration`] hands out the patches' rectangles and tones, so the
//! photograph can be read against them by machine — the same numbers the
//! device drew. Nothing about the layout is written down twice.

use alloc::vec::Vec;

use texet_common::{Dimensions, Gray, Rect};

use crate::Frame;

/// What a patch of the pattern is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The **clean** rendering of one grey level — the reference the residual
    /// is read against. The second refresh does not touch it.
    Clean,
    /// The **residual** of a differential refresh: this patch is inverted by
    /// the second refresh, so what it shows afterwards is what the drive left
    /// of the old tone.
    Residual,
}

/// One patch of the calibration pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Patch {
    /// Where the patch is, in panel coordinates.
    pub rect: Rect,
    /// The tone the patch carries in the **base** stage.
    pub base: Gray,
    /// The tone the patch carries in the **differential** stage.
    pub differential: Gray,
    /// What the patch measures.
    pub role: Role,
}

impl Patch {
    /// How many levels the second refresh moves this patch by.
    pub fn change(&self) -> i32 {
        i32::from(self.differential.0) - i32::from(self.base.0)
    }
}

/// The calibration pattern of one panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calibration {
    dims: Dimensions,
    patches: Vec<Patch>,
}

impl Calibration {
    /// The pattern for a panel of this geometry.
    ///
    /// The layout is designed for the TB-176FL's own **600×800** panel and
    /// scales with the geometry, so the proportions hold on any panel of this
    /// shape. The numbers that matter for the measurement are the patches'
    /// rectangles and tones, and those are in [`Self::patches`].
    pub fn new(dims: Dimensions) -> Self {
        let mut patches = Vec::new();

        // --- the clean ladder -------------------------------------------------
        //
        // Sixteen patches, one per level, in the **top** half. They are drawn
        // in the base stage and the differential stage does not touch them.
        let clean_w = dims.width * 7 / 30;
        let clean_h = dims.height * 19 / 160;
        let clean_x0 = dims.width / 120;
        let clean_y0 = dims.height / 160;
        let clean_dx = clean_w + dims.width / 60;
        let clean_dy = clean_h + dims.height / 160;
        for row in 0..4u32 {
            for column in 0..4u32 {
                let level = (row * 4 + column) as u8;
                patches.push(Patch {
                    rect: Rect::new(
                        clean_x0 + column * clean_dx,
                        clean_y0 + row * clean_dy,
                        clean_w,
                        clean_h,
                    ),
                    base: Gray::new(level),
                    differential: Gray::new(level),
                    role: Role::Clean,
                });
            }
        }

        // --- the residual ladder ----------------------------------------------
        //
        // Sixteen patches in the **bottom** half, each one inverted by the
        // differential stage. The background between them stays white, and
        // white is white in both stages — so the background is *not* part of
        // the change, and the changed area is exactly the patches.
        let ghost_w = dims.width / 6;
        let ghost_h = dims.height * 7 / 80;
        let ghost_x0 = dims.width / 30;
        let ghost_y0 = dims.height * 21 / 40;
        let ghost_dx = ghost_w + dims.width * 2 / 30;
        let ghost_dy = ghost_h + dims.height / 40;
        for row in 0..4u32 {
            for column in 0..4u32 {
                let level = (row * 4 + column) as u8;
                patches.push(Patch {
                    rect: Rect::new(
                        ghost_x0 + column * ghost_dx,
                        ghost_y0 + row * ghost_dy,
                        ghost_w,
                        ghost_h,
                    ),
                    base: Gray::new(level),
                    // The inversion: the opposite end of the scale.
                    differential: Gray::new(15 - level),
                    role: Role::Residual,
                });
            }
        }

        Calibration { dims, patches }
    }

    /// The panel this pattern is for.
    pub fn dims(&self) -> Dimensions {
        self.dims
    }

    /// Every patch, clean ladder first.
    pub fn patches(&self) -> &[Patch] {
        &self.patches
    }

    /// The patches of one role.
    pub fn patches_of(&self, role: Role) -> Vec<Patch> {
        self.patches
            .iter()
            .copied()
            .filter(|patch| patch.role == role)
            .collect()
    }

    /// How many pixels the **differential** stage changes.
    ///
    /// This is the number the scheduler's own threshold is about: a change
    /// bigger than the threshold escalates to a full refresh — and a full
    /// refresh cleans the glass, which would leave nothing to measure.
    pub fn changed_pixels(&self) -> u64 {
        self.patches
            .iter()
            .filter(|patch| patch.role == Role::Residual)
            .map(|patch| patch.rect.area())
            .sum()
    }

    /// Draws the **base** stage: the clean ladder at its own tones and the
    /// residual ladder at the tones it starts from.
    pub fn draw_base(&self, frame: &mut Frame) {
        frame.fill(Gray::WHITE);
        for patch in &self.patches {
            frame.fill_rect(patch.rect, patch.base);
        }
    }

    /// Draws the **differential** stage **over** the base stage: only the
    /// residual ladder changes, and it is inverted.
    ///
    /// The clean ladder keeps its tones — and that is the point of it: a
    /// differential refresh does not move a pixel that is already at its
    /// target, so the clean patches must come out of the second refresh
    /// exactly as the first one drew them.
    pub fn draw_differential(&self, frame: &mut Frame) {
        for patch in &self.patches {
            if patch.role == Role::Residual {
                frame.fill_rect(patch.rect, patch.differential);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Frame, PixelFormat};
    use texet_common::Point;

    /// The panel this pattern is designed for.
    fn tb176fl() -> Dimensions {
        Dimensions::new(600, 800)
    }

    #[test]
    fn the_pattern_has_thirty_two_patches() {
        let pattern = Calibration::new(tb176fl());
        assert_eq!(pattern.patches().len(), 32);
        assert_eq!(pattern.patches_of(Role::Clean).len(), 16);
        assert_eq!(pattern.patches_of(Role::Residual).len(), 16);
    }

    #[test]
    fn every_patch_is_inside_the_panel() {
        let pattern = Calibration::new(tb176fl());
        for patch in pattern.patches() {
            assert!(
                patch.rect.right() <= 600 && patch.rect.bottom() <= 800,
                "a patch is outside the panel: {:?}",
                patch.rect
            );
            assert!(!patch.rect.is_empty(), "a patch has no area");
        }
    }

    #[test]
    fn no_two_patches_overlap() {
        let pattern = Calibration::new(tb176fl());
        let patches = pattern.patches();
        for (index, first) in patches.iter().enumerate() {
            for second in &patches[index + 1..] {
                assert!(
                    !first.rect.intersects(&second.rect),
                    "two patches overlap: {:?} and {:?}",
                    first.rect,
                    second.rect
                );
            }
        }
    }

    /// The clean ladder is the **reference**: the second refresh must not
    /// change a single pixel of it.
    #[test]
    fn the_clean_ladder_is_untouched() {
        let pattern = Calibration::new(tb176fl());
        for patch in pattern.patches_of(Role::Clean) {
            assert_eq!(patch.base, patch.differential);
            assert_eq!(patch.change(), 0);
        }
    }

    /// The residual ladder is inverted: every patch moves to the other end of
    /// the scale.
    #[test]
    fn the_residual_ladder_is_inverted() {
        let pattern = Calibration::new(tb176fl());
        for patch in pattern.patches_of(Role::Residual) {
            assert_eq!(patch.differential.0, 15 - patch.base.0);
        }
    }

    /// The change covers the whole range — the two extremes (black to white
    /// and white to black) and the smallest change the scale has.
    #[test]
    fn the_changes_cover_the_whole_range() {
        let pattern = Calibration::new(tb176fl());
        let changes: Vec<i32> = pattern
            .patches_of(Role::Residual)
            .iter()
            .map(|patch| patch.change().abs())
            .collect();
        assert!(changes.contains(&15), "the biggest change is missing");
        assert!(changes.contains(&1), "the smallest change is missing");
    }

    /// The two ladders must not touch: the clean one is in the **top** half
    /// and the residual one in the **bottom** half, with the white
    /// background between them.
    ///
    /// A layout that overlapped would make the photograph unreadable — the
    /// two ladders measure different things, and a patch that carried both
    /// would be neither.
    #[test]
    fn the_two_ladders_do_not_touch() {
        let pattern = Calibration::new(tb176fl());
        let clean = pattern.patches_of(Role::Clean);
        let residual = pattern.patches_of(Role::Residual);
        let clean_bottom = clean.iter().map(|p| p.rect.bottom()).max().unwrap_or(0);
        let clean_top = clean.iter().map(|p| p.rect.y).min().unwrap_or(0);
        let residual_top = residual.iter().map(|p| p.rect.y).min().unwrap_or(0);
        let residual_bottom = residual.iter().map(|p| p.rect.bottom()).max().unwrap_or(0);
        assert!(clean_top < 400, "the clean ladder must be in the top half");
        assert!(
            residual_top >= 400,
            "the residual ladder must be in the bottom half"
        );
        assert!(
            clean_bottom < residual_top,
            "the ladders must not touch: {clean_bottom} against {residual_top}"
        );
        assert!(
            residual_bottom <= 800,
            "the residual ladder must fit the panel"
        );
    }

    /// The second refresh changes **less** than the scheduler's threshold —
    /// a bigger change escalates to a full refresh, and a full refresh cleans
    /// the glass: there would be nothing left to measure.
    #[test]
    fn the_change_stays_under_the_schedulers_threshold() {
        let pattern = Calibration::new(tb176fl());
        let changed = pattern.changed_pixels();
        let threshold = crate::SchedulerPolicy::default().partial_update_pixel_threshold;
        assert!(
            changed < threshold,
            "the change ({changed}) must stay under the scheduler's threshold ({threshold})"
        );
    }

    /// The two stages differ **only** on the residual ladder.
    #[test]
    fn the_two_stages_differ_only_on_the_residual_ladder() {
        let dims = tb176fl();
        let pattern = Calibration::new(dims);
        let mut base = Frame::new(dims, PixelFormat::Gray4);
        pattern.draw_base(&mut base);
        let mut differential = base.clone();
        pattern.draw_differential(&mut differential);

        for patch in pattern.patches() {
            let point = Point::new(patch.rect.x, patch.rect.y);
            assert_eq!(
                base.get(point),
                Some(patch.base),
                "the base stage does not hold the patch's own tone"
            );
            assert_eq!(
                differential.get(point),
                Some(patch.differential),
                "the differential stage does not hold the patch's new tone"
            );
        }
    }
}
