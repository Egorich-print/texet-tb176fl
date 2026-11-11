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
//!   differential refresh does **not** touch. It is the *reference*: it says
//!   how this panel renders each level, so a faint tint in the other ladder
//!   can be read as a number of levels rather than as "a bit grey";
//! * a **residual ladder** — sixteen patches, which the measured refresh
//!   moves. Each of them is asked for a different tone, and what the glass
//!   shows afterwards is the residual: how much of the old tone survived the
//!   new drive.
//!
//! # The pattern is a **sequence** of stages, not one picture
//!
//! One visit to the book must measure as much as possible: every extra trip
//! to the device costs the owner a power cycle and a photograph. So the
//! pattern is not one picture but **four stages**, and each of them is
//! driven in the mode that measures a *different* residue:
//!
//! | stage | mode | what it measures | photograph |
//! |---|---|---|---|
//! | `base` | full | nothing — it is the **reference** picture | — |
//! | `fast` | fast monochrome | the **fast monochrome** pass's residue | **A** |
//! | `full` | full | the **full** refresh's residue | **B** |
//! | `differential` | partial | the **partial** refresh's residue | **C** |
//!
//! The stages are a **chain**: each one starts from the state the previous
//! one left, so the tone a patch is in before a stage is exactly the tone the
//! previous stage asked for — and the measurement never has to guess it.
//!
//! ⇒ **the order is the safety net.** The stage that is worth the most —
//! the **partial** one, the simulator's own `MEASURED_RESIDUE_PARTIAL` — is
//! **last**. If the photograph cannot be taken (no clock to pause on, the
//! owner late, a cable pulled), the glass still holds the **last** state, and
//! the last state is the one worth having. The stages before it are lost, not
//! the measurement.
//!
//! # Why the differential stage asks for the **base** tones
//!
//! The differential stage's picture is **the base picture again**: the ladder
//! is asked for the tones it started from. That is not a repetition — the
//! *drive* is the difference. The base stage reached those tones with a
//! **full** refresh (which cleans), and the differential stage reaches the
//! **same** tones with a **differential** refresh, out of the tones the full
//! stage left behind. The two photographs therefore show the **same target**
//! reached by **two different drives**, and the difference between them is
//! the drive's own doing.
//!
//! # The pattern is a *description*, not a picture
//!
//! [`Calibration`] hands out the patches' rectangles and the tone each of
//! them carries in each stage, so the photograph can be read against them by
//! machine — the same numbers the device drew. Nothing about the layout is
//! written down twice.

use alloc::vec;
use alloc::vec::Vec;

use texet_common::{Dimensions, Gray, Rect};

use crate::Frame;
use crate::{RefreshIntent, RefreshMode};

/// What a patch of the pattern is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The **clean** rendering of one grey level — the reference the residual
    /// is read against. The differential refresh does not touch it.
    Clean,
    /// The **residual** of a refresh: this patch is asked for another tone,
    /// so what it shows afterwards is what the drive left of the old one.
    Residual,
}

/// One patch of the calibration pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Patch {
    /// Where the patch is, in panel coordinates.
    pub rect: Rect,
    /// What the patch measures.
    pub role: Role,
    /// The tone the patch carries in the **base** stage.
    ///
    /// Every stage starts from these tones: the base stage draws them, and
    /// each later stage either keeps them or asks for another one.
    pub base: Gray,
}

/// One measurement a stage takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Measurement {
    /// Which patch the measurement is taken from — an index into
    /// [`Calibration::patches`].
    pub patch: usize,
    /// The tone the patch was in **before** the stage.
    ///
    /// This is a fact, not a guess: it is the tone the **previous** stage
    /// asked for, and a full refresh settles every pixel (`E-284`).
    pub old: u8,
    /// The tone the stage asked for.
    pub target: u8,
}

impl Measurement {
    /// How far the drive has to push the patch, in levels.
    ///
    /// The residue is read as a fraction of this distance, so a patch that
    /// moves one level says far less about the drive than a patch that moves
    /// fifteen: the measurement's own precision is what limits it.
    pub fn distance(&self) -> i32 {
        i32::from(self.target) - i32::from(self.old)
    }
}

/// One stage of the calibration: a state the glass is driven into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stage {
    /// The stage's name — the console prints it, and the photograph is named
    /// after it.
    pub name: &'static str,
    /// The intent the stage is driven with.
    ///
    /// The **scheduler** turns the intent into a mode; the stage says which
    /// intent it wants, not which mode it will get — and the console reports
    /// the mode the *plan* chose.
    pub intent: RefreshIntent,
    /// The mode the stage **expects** to be driven in.
    ///
    /// It is an expectation, not a fact: the scheduler may escalate, and then
    /// the stage measures something else. The console says which mode it was.
    pub expect: RefreshMode,
    /// The label of the photograph this stage is read from — `None` when the
    /// stage is not photographed.
    pub photo: Option<&'static str>,
    /// The tone every patch carries in this stage — one entry per patch, in
    /// the order of [`Calibration::patches`].
    tones: Vec<u8>,
    /// What the stage measures.
    pub measures: Vec<Measurement>,
}

impl Stage {
    /// The tone a patch carries in this stage.
    pub fn tone(&self, patch: usize) -> Option<u8> {
        self.tones.get(patch).copied()
    }

    /// The tone a patch carries in this stage, as a [`Gray`].
    pub fn gray(&self, patch: usize) -> Option<Gray> {
        self.tone(patch).map(Gray::new)
    }

    /// The patches this stage measures.
    pub fn measures(&self) -> &[Measurement] {
        &self.measures
    }

    /// The patches this stage does **not** touch — the ones whose tone is
    /// the same as in the previous stage.
    ///
    /// They are the **reference** a photograph is calibrated against: their
    /// tone is known, and the drive did not move them.
    pub fn untouched(&self, previous: &Stage) -> Vec<usize> {
        (0..self.tones.len())
            .filter(|index| self.tones[*index] == previous.tones[*index])
            .collect()
    }
}

/// The calibration pattern of one panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calibration {
    dims: Dimensions,
    patches: Vec<Patch>,
    stages: Vec<Stage>,
}

impl Calibration {
    /// The pattern for a panel of this geometry.
    ///
    /// The layout is designed for the TB-176FL's own **600×800** panel and
    /// scales with the geometry, so the proportions hold on any panel of this
    /// shape. The numbers that matter for the measurement are the patches'
    /// rectangles and tones, and those are in [`Self::patches`] and
    /// [`Self::stages`].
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
                    role: Role::Clean,
                });
            }
        }

        // --- the residual ladder ----------------------------------------------
        //
        // Sixteen patches in the **bottom** half, each one asked for another
        // tone by the stages that measure. The background between them stays
        // white, and white is white in every stage — so the background is
        // *not* part of the change, and the changed area is exactly the
        // patches.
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
                    role: Role::Residual,
                });
            }
        }

        let ladder = 16..32usize;

        // --- the stages --------------------------------------------------------
        //
        // Four states, in the order they are driven. Each stage's tones are
        // the **previous** stage's tones with its own changes applied — the
        // chain is what makes the "old tone" of a measurement a fact.
        let base_tones: Vec<u8> = (0..16u8).chain(0..16u8).collect();

        // The fast monochrome stage: the clean ladder's **black** and **white**
        // patches are asked for the opposite tone.
        //
        // They are the only two the board's two-level waveform can move: the
        // `0xD1` GC16 row is not in play here, and the fast row drives black
        // out of white and white out of black and nothing else (`E-280`,
        // `E-282`). A grey patch asked for a grey is not driven at all — so
        // the measurement needs a black patch and a white patch, and the clean
        // ladder has both.
        let mut fast_tones = base_tones.clone();
        fast_tones[0] = 15;
        fast_tones[15] = 0;

        // The full stage: the residual ladder is asked for the opposite end
        // of the scale — the sixteen inversions that cover the whole range.
        let mut full_tones = base_tones.clone();
        for index in ladder.clone() {
            full_tones[index] = 15 - base_tones[index];
        }

        // The differential stage: the ladder is asked for the tones the full
        // stage left behind — the **base** picture again, reached by a
        // different drive.
        let differential_tones = base_tones.clone();

        let stages = vec![
            Stage {
                name: "base",
                intent: RefreshIntent::Quality,
                expect: RefreshMode::Full,
                photo: None,
                tones: base_tones.clone(),
                measures: Vec::new(),
            },
            Stage {
                name: "fast",
                intent: RefreshIntent::Interactive,
                expect: RefreshMode::FastMono,
                photo: Some("A"),
                tones: fast_tones,
                measures: vec![
                    Measurement {
                        patch: 0,
                        old: base_tones[0],
                        target: 15,
                    },
                    Measurement {
                        patch: 15,
                        old: base_tones[15],
                        target: 0,
                    },
                ],
            },
            Stage {
                name: "full",
                intent: RefreshIntent::Quality,
                expect: RefreshMode::Full,
                photo: Some("B"),
                tones: full_tones,
                measures: ladder
                    .clone()
                    .map(|index| Measurement {
                        patch: index,
                        old: base_tones[index],
                        target: 15 - base_tones[index],
                    })
                    .collect(),
            },
            Stage {
                name: "differential",
                intent: RefreshIntent::Fast,
                expect: RefreshMode::Partial,
                photo: Some("C"),
                tones: differential_tones,
                measures: ladder
                    .clone()
                    .map(|index| Measurement {
                        patch: index,
                        old: 15 - base_tones[index],
                        target: base_tones[index],
                    })
                    .collect(),
            },
        ];

        Calibration {
            dims,
            patches,
            stages,
        }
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

    /// The stages, in the order they are driven.
    pub fn stages(&self) -> &[Stage] {
        &self.stages
    }

    /// One stage, by name.
    pub fn stage(&self, name: &str) -> Option<&Stage> {
        self.stages.iter().find(|stage| stage.name == name)
    }

    /// How many pixels the **differential** stage changes.
    ///
    /// This is the number the scheduler's own threshold is about: a change
    /// bigger than the threshold escalates to a full refresh — and a full
    /// refresh cleans the glass, which would leave nothing to measure.
    pub fn changed_pixels(&self) -> u64 {
        self.changed_pixels_of(self.stage("differential"))
    }

    /// How many pixels a stage changes against the one before it.
    ///
    /// The **first** stage changes the whole picture: the glass is white (or
    /// whatever it was) and the stage paints the pattern over it.
    pub fn changed_pixels_of(&self, stage: Option<&Stage>) -> u64 {
        let Some(stage) = stage else {
            return 0;
        };
        let Some(index) = self
            .stages
            .iter()
            .position(|other| other.name == stage.name)
        else {
            return 0;
        };
        let previous = index.checked_sub(1).map(|before| &self.stages[before]);
        match previous {
            Some(previous) => self
                .patches
                .iter()
                .enumerate()
                .filter(|(index, _)| stage.tones[*index] != previous.tones[*index])
                .map(|(_, patch)| patch.rect.area())
                .sum(),
            None => self.patches.iter().map(|patch| patch.rect.area()).sum(),
        }
    }

    /// Draws a stage into a frame.
    ///
    /// The background is white — and white is white in every stage, so the
    /// background is never part of a measurement.
    pub fn draw(&self, stage: &Stage, frame: &mut Frame) {
        frame.fill(Gray::WHITE);
        for (index, patch) in self.patches.iter().enumerate() {
            if let Some(tone) = stage.tone(index) {
                frame.fill_rect(patch.rect, Gray::new(tone));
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

    /// The pattern of the TB-176FL.
    fn pattern() -> Calibration {
        Calibration::new(tb176fl())
    }

    #[test]
    fn the_pattern_has_thirty_two_patches() {
        let pattern = pattern();
        assert_eq!(pattern.patches().len(), 32);
        assert_eq!(pattern.patches_of(Role::Clean).len(), 16);
        assert_eq!(pattern.patches_of(Role::Residual).len(), 16);
    }

    #[test]
    fn every_patch_is_inside_the_panel() {
        let pattern = pattern();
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
        let pattern = pattern();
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

    /// The clean ladder is the **reference**: the differential stage must not
    /// change a single pixel of it.
    #[test]
    fn the_clean_ladder_is_untouched() {
        let pattern = pattern();
        let base = pattern.stage("base").expect("the base stage");
        let differential = pattern
            .stage("differential")
            .expect("the differential stage");
        for patch in pattern.patches_of(Role::Clean) {
            let index = pattern
                .patches()
                .iter()
                .position(|other| other.rect == patch.rect)
                .expect("the patch is in the pattern");
            assert_eq!(
                base.tone(index),
                differential.tone(index),
                "the differential stage must not move the clean ladder"
            );
        }
    }

    /// The full stage inverts the residual ladder: the sixteen changes cover
    /// the whole range — the two extremes (black to white and white to
    /// black) and the smallest change the scale has.
    #[test]
    fn the_full_stage_inverts_the_ladder() {
        let pattern = pattern();
        let full = pattern.stage("full").expect("the full stage");
        let distances: Vec<i32> = full
            .measures()
            .iter()
            .map(|measurement| measurement.distance().abs())
            .collect();
        assert_eq!(distances.len(), 16);
        assert!(distances.contains(&15), "the biggest change is missing");
        assert!(distances.contains(&1), "the smallest change is missing");
    }

    /// The fast stage asks the **black** and the **white** patch for the
    /// opposite tone — and only those two, because the board's two-level
    /// waveform moves nothing else (`E-280`, `E-282`).
    #[test]
    fn the_fast_stage_moves_only_black_and_white() {
        let pattern = pattern();
        let base = pattern.stage("base").expect("the base stage");
        let fast = pattern.stage("fast").expect("the fast stage");
        let changed: Vec<usize> = (0..32)
            .filter(|index| fast.tone(*index) != base.tone(*index))
            .collect();
        assert_eq!(changed.len(), 2, "only two patches may change");
        assert_eq!(fast.measures().len(), 2);
        // The black patch is asked for white, and the white one for black.
        let black = fast
            .measures()
            .iter()
            .find(|m| m.old == 0)
            .expect("the black patch");
        let white = fast
            .measures()
            .iter()
            .find(|m| m.old == 15)
            .expect("the white patch");
        assert_eq!(black.target, 15);
        assert_eq!(white.target, 0);
    }

    /// The stages are a **chain**: the tone a measurement starts from is the
    /// tone the previous stage asked for — a fact, not a guess.
    #[test]
    fn the_stages_are_a_chain() {
        let pattern = pattern();
        let stages = pattern.stages();
        for pair in stages.windows(2) {
            let (previous, stage) = (&pair[0], &pair[1]);
            for measurement in stage.measures() {
                assert_eq!(
                    previous.tone(measurement.patch),
                    Some(measurement.old),
                    "the measurement's old tone must be the previous stage's tone"
                );
                assert_eq!(
                    stage.tone(measurement.patch),
                    Some(measurement.target),
                    "the measurement's target must be this stage's tone"
                );
            }
        }
    }

    /// The differential stage asks for the tones the full stage left behind:
    /// the **same** picture, reached by a different drive.
    #[test]
    fn the_differential_stage_asks_for_the_full_stages_tones() {
        let pattern = pattern();
        let full = pattern.stage("full").expect("the full stage");
        let differential = pattern
            .stage("differential")
            .expect("the differential stage");
        for measurement in differential.measures() {
            assert_eq!(
                full.tone(measurement.patch),
                Some(measurement.old),
                "the differential stage starts from what the full stage left"
            );
        }
        // And the picture itself is the base picture again.
        let base = pattern.stage("base").expect("the base stage");
        for index in 0..32 {
            assert_eq!(
                differential.tone(index),
                base.tone(index),
                "the differential stage asks for the base tones"
            );
        }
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
        let pattern = pattern();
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
        let pattern = pattern();
        let changed = pattern.changed_pixels();
        let threshold = crate::SchedulerPolicy::default().partial_update_pixel_threshold;
        assert!(
            changed < threshold,
            "the change ({changed}) must stay under the scheduler's threshold ({threshold})"
        );
        // And the same holds for the fast stage, which is a partial-shaped
        // refresh too.
        let fast = pattern.changed_pixels_of(pattern.stage("fast"));
        assert!(
            fast < threshold,
            "the fast stage's change ({fast}) must stay under the threshold ({threshold})"
        );
    }

    /// The stage that is worth the most is **last**: if the photograph cannot
    /// be taken in time, the glass still holds the state worth having.
    #[test]
    fn the_partial_measurement_is_the_last_stage() {
        let pattern = pattern();
        let stages = pattern.stages();
        let last = stages.last().expect("there is a last stage");
        assert_eq!(last.name, "differential");
        assert_eq!(last.expect, RefreshMode::Partial);
        assert_eq!(last.photo, Some("C"));
        // And every stage before it is photographed in its own turn.
        let photos: Vec<Option<&str>> = stages.iter().map(|stage| stage.photo).collect();
        assert_eq!(photos, vec![None, Some("A"), Some("B"), Some("C")]);
    }

    /// Every stage draws what it says it draws.
    #[test]
    fn the_stages_draw_their_own_tones() {
        let pattern = pattern();
        let dims = tb176fl();
        for stage in pattern.stages() {
            let mut frame = Frame::new(dims, PixelFormat::Gray4);
            pattern.draw(stage, &mut frame);
            for (index, patch) in pattern.patches().iter().enumerate() {
                let point = Point::new(patch.rect.x, patch.rect.y);
                assert_eq!(
                    frame.get(point),
                    Some(Gray::new(stage.tone(index).expect("the patch has a tone"))),
                    "the stage {:?} does not hold the patch's own tone",
                    stage.name
                );
            }
        }
    }
}
