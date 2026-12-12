//! The E-Ink compositor.
//!
//! Pipeline:
//!
//! ```text
//! Application Surface -> Layout -> Rasterizer -> Dirty Region Tracker
//!                    -> Refresh Scheduler -> Panel Backend
//! ```
//!
//! The compositor owns a target framebuffer and a [`PanelBackend`]. Every
//! update goes through the same path, whether the backend is the real
//! controller driver, the host simulator, or a recording stub. That is the
//! property that lets the UI and the document renderer be developed before the
//! hardware exists.
//!
//! # Status
//!
//! `host-tested`. The backend trait is implemented by the simulator; no
//! teXet-specific controller driver exists yet.

#![cfg_attr(not(feature = "std"), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use texet_common::{Dimensions, Gray, Point, Rect};
use texet_eink_core::{
    DirtyRegions, Frame, PanelState, PhaseCounts, PixelFormat, RefreshIntent, RefreshMode,
    RefreshPlan, RefreshScheduler, SchedulerPolicy, WaveformProfile,
};

/// A hardware panel that the compositor can drive.
///
/// Implementations translate an abstract refresh plan into whatever the panel
/// actually needs: an ioctl sequence, a waveform table upload, a DMA kick.
pub trait PanelBackend {
    /// Applies a refresh plan. The backend must drive exactly `plan.region`.
    fn refresh(&mut self, frame: &Frame, plan: &RefreshPlan) -> Result<(), BackendError>;

    /// Current panel dimensions.
    fn dims(&self) -> Dimensions;

    /// A human-readable name, used by the simulator and the diagnostics view.
    fn name(&self) -> &str;

    /// The content the panel is **actually showing** — the glass, ghost and
    /// all.
    ///
    /// A backend that models the glass can say what the panel holds: the
    /// simulator's residual image lives here, and a caller can measure how
    /// much of the screen still differs from the target.
    ///
    /// ⚠ **The plan does not use it, on purpose.** The device refreshes the
    /// framebuffer's changed region — the glass cannot be read back, so the
    /// device's plan is a difference between two *desired* images. A
    /// simulator that planned against the glass would predict a **different**
    /// refresh than the one the book performs, which is the one thing a
    /// simulator must not do. The residual image shows in the *picture*, not
    /// in the plan (`research/simulator/SIMULATOR-REVIEW.md`, item 2 — see
    /// the addendum for why it was not done).
    fn visible_content(&self) -> Option<&Frame> {
        None
    }
}

/// Errors a backend can raise.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendError {
    /// The backend cannot perform the requested mode.
    UnsupportedMode(RefreshMode),
    /// The plan was out of range for the panel.
    OutOfRange,
    /// Transport-level failure.
    Transport(String),
    /// The panel is in the safe state after repeated failures and must not be
    /// driven again until the fault is cleared.
    PanelFaulted,
    /// The panel has no waveform for this mode, so the update must not be
    /// driven (the mission forbids running a mode without a correct
    /// waveform).
    NoWaveform(RefreshMode),
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BackendError::UnsupportedMode(m) => write!(f, "backend does not support {m:?}"),
            BackendError::OutOfRange => write!(f, "refresh plan out of range for panel"),
            BackendError::Transport(s) => write!(f, "panel transport error: {s}"),
            BackendError::PanelFaulted => {
                write!(f, "panel is in the safe state after repeated failures")
            }
            BackendError::NoWaveform(m) => {
                write!(f, "no waveform available for {m:?}")
            }
        }
    }
}

/// A rectangular region of the screen with content.
///
/// The compositor does not implement a widget toolkit; a `Surface` is the
/// smallest unit the application layer draws into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Surface {
    pub rect: Rect,
    pub content: Frame,
}

impl Surface {
    pub fn new(rect: Rect, format: PixelFormat) -> Self {
        Surface {
            rect,
            content: Frame::new(rect.dims(), format),
        }
    }

    pub fn dims(&self) -> Dimensions {
        self.rect.dims()
    }
}

/// Ties together the framebuffer, the panel state and the scheduler.
pub struct Compositor<B: PanelBackend> {
    dims: Dimensions,
    format: PixelFormat,
    frame: Frame,
    panel: PanelState,
    scheduler: RefreshScheduler,
    backend: B,
    /// Regions drawn since the last accepted refresh.
    pending: DirtyRegions,
    /// Monotonic millisecond counter; advanced by the caller.
    clock_ms: u64,
    /// Statistics for the diagnostics view.
    stats: CompositorStats,
}

/// Counters exposed by the compositor for benchmarking and diagnostics.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CompositorStats {
    pub refreshes: u32,
    pub full_refreshes: u32,
    pub partial_refreshes: u32,
    pub fast_refreshes: u32,
    pub total_changed_pixels: u64,
    pub total_driven_pixels: u64,
    pub total_estimated_ms: u64,
}

impl<B: PanelBackend> fmt::Debug for Compositor<B> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Compositor")
            .field("dims", &self.dims)
            .field("format", &self.format)
            .field("backend", &self.backend.name())
            .field("stats", &self.stats)
            .finish()
    }
}

impl<B: PanelBackend> Compositor<B> {
    pub fn new(backend: B, dims: Dimensions, format: PixelFormat) -> Self {
        Self::with_scheduler(backend, dims, format, RefreshScheduler::default())
    }

    /// Builds a compositor with an explicit scheduler.
    ///
    /// On hardware this is where the caller states which waveforms the panel
    /// actually has: the scheduler then refuses (or degrades) any mode whose
    /// waveform is missing, because a refresh driven by the wrong waveform
    /// cannot be undone.
    pub fn with_scheduler(
        backend: B,
        dims: Dimensions,
        format: PixelFormat,
        scheduler: RefreshScheduler,
    ) -> Self {
        let mut frame = Frame::new(dims, format);
        // An E-Ink panel powers up white; the compositor's framebuffer must
        // start from the same state or the very first diff would report the
        // whole screen as changed.
        frame.fill(Gray::WHITE);
        let panel = PanelState::new(dims);
        Compositor {
            dims,
            format,
            frame,
            panel,
            scheduler,
            backend,
            pending: DirtyRegions::new(),
            clock_ms: 0,
            stats: CompositorStats::default(),
        }
    }

    pub fn with_policy(
        backend: B,
        dims: Dimensions,
        format: PixelFormat,
        policy: SchedulerPolicy,
    ) -> Self {
        let mut c = Self::new(backend, dims, format);
        c.scheduler = RefreshScheduler::new(policy);
        c
    }

    pub fn backend(&self) -> &B {
        &self.backend
    }

    pub fn backend_mut(&mut self) -> &mut B {
        &mut self.backend
    }

    pub fn stats(&self) -> &CompositorStats {
        &self.stats
    }

    pub fn frame(&self) -> &Frame {
        &self.frame
    }

    /// The compositor's framebuffer, mutably.
    ///
    /// The compositor owns the frame the panel is driven from, and a caller
    /// that draws — the document path — has to write into it. Without this
    /// the framebuffer could only ever stay blank, and every refresh plan
    /// would report "nothing changed".
    pub fn frame_mut(&mut self) -> &mut Frame {
        &mut self.frame
    }

    /// Returns the compositor to the state a **fresh boot** starts in.
    ///
    /// The kernel's heap never frees, so a second experiment reuses this
    /// compositor and its buffers; what it must not reuse is the first
    /// experiment's **state**: the picture, the dirty regions, the statistics
    /// and the panel's history/fault flags. The storage stays exactly where
    /// it is — the frame is filled in place and the region set is cleared,
    /// not replaced.
    pub fn reset_for_new_experiment(&mut self) {
        self.frame.fill(texet_common::Gray::WHITE);
        self.panel.reset_for_new_experiment();
        self.pending.clear();
        self.stats = CompositorStats::default();
        self.clock_ms = 0;
    }

    pub fn panel(&self) -> &PanelState {
        &self.panel
    }

    /// The panel state, mutably - for the hardware facts the caller learns
    /// (battery, temperature, phase counts).
    pub fn panel_mut(&mut self) -> &mut PanelState {
        &mut self.panel
    }

    /// Sets the panel's **measured** phase counts: how many phases each
    /// refresh mode really drives the panel through.
    ///
    /// The vendor waveform carries that count in every record, and it depends
    /// on the panel temperature - so a caller that knows the temperature can
    /// plan against the real numbers instead of the structural estimate.
    pub fn set_phase_counts(&mut self, counts: PhaseCounts) {
        self.panel.set_phase_counts(counts);
    }

    /// Advances the compositor's monotonic clock.
    pub fn tick(&mut self, delta_ms: u64) {
        self.clock_ms = self.clock_ms.saturating_add(delta_ms);
    }

    /// The current time in the compositor's monotonic timeline.
    pub fn now_ms(&self) -> u64 {
        self.clock_ms
    }

    /// Marks a rectangle as dirty without changing any pixels.
    ///
    /// Useful when a widget repaints identical content but the panel still
    /// needs to be told about it (for example an inverted selection).
    pub fn invalidate(&mut self, r: Rect) {
        self.pending
            .add(r.clip_to(self.dims.width, self.dims.height));
    }

    /// Draws a surface into the framebuffer and marks the covered area dirty.
    pub fn draw(&mut self, surface: &Surface) {
        let r = surface.rect.clip_to(self.dims.width, self.dims.height);
        if r.is_empty() {
            return;
        }
        // The surface content is authored in surface-local coordinates.
        for y in r.y..r.bottom() {
            for x in r.x..r.right() {
                let local = Point::new(x - surface.rect.x, y - surface.rect.y);
                if let Some(g) = surface.content.get(local) {
                    self.frame.set(Point::new(x, y), g);
                }
            }
        }
        self.pending.add(r);
    }

    /// Fills a rectangle with a tone.
    pub fn fill_rect(&mut self, r: Rect, tone: Gray) {
        let r = r.clip_to(self.dims.width, self.dims.height);
        if r.is_empty() {
            return;
        }
        self.frame.fill_rect(r, tone);
        self.pending.add(r);
    }

    /// Plans a refresh without performing it.
    pub fn plan(&self, intent: RefreshIntent) -> RefreshPlan {
        self.scheduler
            .plan(&self.panel, &self.frame, intent, self.clock_ms)
    }

    /// Performs a refresh.
    ///
    /// Returns the plan that was executed so callers (and tests) can assert on
    /// the mode, the region and the cost.
    pub fn refresh(&mut self, intent: RefreshIntent) -> Result<RefreshPlan, BackendError> {
        // Safe state: the panel's residual image is unknown, so it must not be
        // driven. Nothing is pushed and the residual image is not advanced.
        if self.scheduler.in_safe_state(&self.panel) {
            return Err(BackendError::PanelFaulted);
        }
        let plan = self.plan(intent);
        if !plan.update_possible {
            // No usable waveform: the panel must not be driven at all.
            return Err(BackendError::NoWaveform(plan.mode));
        }
        self.backend.refresh(&self.frame, &plan)?;
        self.scheduler
            .commit(&mut self.panel, &self.frame, &plan, self.clock_ms);
        self.pending = DirtyRegions::new();

        self.stats.refreshes += 1;
        match plan.mode {
            RefreshMode::Full => self.stats.full_refreshes += 1,
            RefreshMode::Partial => self.stats.partial_refreshes += 1,
            RefreshMode::FastMono => self.stats.fast_refreshes += 1,
        }
        self.stats.total_changed_pixels += plan.changed_pixels;
        self.stats.total_driven_pixels += plan.driven_pixels;
        self.stats.total_estimated_ms += plan.estimated_ms as u64;
        Ok(plan)
    }

    /// Reports a failed refresh to the scheduler. After the policy's limit the
    /// panel enters the safe state and further refreshes are refused.
    pub fn report_refresh_failure(&mut self) {
        self.scheduler.report_failure(&mut self.panel);
    }

    /// Reports a successful refresh: the failure counter is cleared.
    pub fn report_refresh_success(&mut self) {
        self.scheduler.report_success(&mut self.panel);
    }

    /// Whether the panel is in the safe state.
    pub fn in_safe_state(&self) -> bool {
        self.scheduler.in_safe_state(&self.panel)
    }

    /// The waveform the scheduler would use for a given intent.
    pub fn waveform_for(&self, intent: RefreshIntent) -> WaveformProfile {
        self.plan(intent).waveform
    }
}

/// Convenience: the rectangle covering the whole panel.
pub fn full_screen(dims: Dimensions) -> Rect {
    dims.bounds()
}

/// A `Vec` of surfaces, used by the UI layer.
pub type SurfaceList = Vec<Surface>;

#[cfg(test)]
mod tests {
    use super::*;
    use texet_eink_core::PixelFormat;

    struct RecordingBackend {
        dims: Dimensions,
        plans: Vec<RefreshPlan>,
        frames: Vec<Frame>,
    }

    impl RecordingBackend {
        fn new(dims: Dimensions) -> Self {
            RecordingBackend {
                dims,
                plans: Vec::new(),
                frames: Vec::new(),
            }
        }
    }

    impl PanelBackend for RecordingBackend {
        fn refresh(&mut self, frame: &Frame, plan: &RefreshPlan) -> Result<(), BackendError> {
            self.plans.push(plan.clone());
            self.frames.push(frame.clone());
            Ok(())
        }
        fn dims(&self) -> Dimensions {
            self.dims
        }
        fn name(&self) -> &str {
            "recording"
        }
    }

    /// A backend that models the **glass**: it keeps a ghost of what it
    /// showed before and reports what it shows now.
    struct GhostingBackend {
        dims: Dimensions,
        shown: Frame,
    }

    impl GhostingBackend {
        fn new(dims: Dimensions) -> Self {
            let mut shown = Frame::new(dims, PixelFormat::Gray4);
            shown.fill(Gray::WHITE);
            GhostingBackend { dims, shown }
        }
    }

    impl PanelBackend for GhostingBackend {
        fn refresh(&mut self, frame: &Frame, _plan: &RefreshPlan) -> Result<(), BackendError> {
            // The glass moves 90 % of the way to the target.
            let mut next = frame.clone();
            for y in 0..self.dims.height {
                for x in 0..self.dims.width {
                    let p = Point::new(x, y);
                    let from = self.shown.get(p).unwrap_or(Gray::WHITE);
                    let to = frame.get(p).unwrap_or(Gray::WHITE);
                    next.set(p, mix_tone(from, to));
                }
            }
            self.shown = next;
            Ok(())
        }
        fn dims(&self) -> Dimensions {
            self.dims
        }
        fn name(&self) -> &str {
            "ghosting"
        }
        fn visible_content(&self) -> Option<&Frame> {
            Some(&self.shown)
        }
    }

    /// Moves `from` towards `to`, leaving a tenth of the old tone behind.
    fn mix_tone(from: Gray, to: Gray) -> Gray {
        let moved = to.0 as f32 + (from.0 as f32 - to.0 as f32) * 0.1;
        Gray(((moved.clamp(0.0, 15.0) + 0.5) as u8) & 0x0F)
    }

    /// The plan must be the **device's** plan: a difference between two
    /// *desired* images.
    ///
    /// The device refreshes the framebuffer's changed region — the glass
    /// cannot be read back, so a simulator that planned against the
    /// residual image would predict a refresh the book never performs.
    /// The residual image belongs in the *picture*, not in the plan.
    #[test]
    fn the_plan_ignores_the_residual_image() {
        let dims = Dimensions::new(32, 32);
        let mut c = Compositor::new(GhostingBackend::new(dims), dims, PixelFormat::Gray4);
        c.fill_rect(Rect::new(0, 0, 32, 16), Gray::BLACK);
        c.refresh(RefreshIntent::Fast).unwrap();

        // The glass does carry a ghost of the black bar.
        let ghosted = c
            .backend()
            .visible_content()
            .expect("the backend models the glass");
        let bar = ghosted.get(Point::new(4, 4)).unwrap();
        assert!(bar.0 > 0, "the glass must carry the ghost, got {bar:?}");

        // And the plan does not know about it: the page has not changed, so
        // the device would not refresh at all.
        let plan = c.plan(RefreshIntent::Fast);
        assert_eq!(
            plan.changed_pixels, 0,
            "the plan must stay the device's plan"
        );
    }

    /// A faulted panel must not be driven again, and the residual image must
    /// not advance: the panel keeps showing what it was showing.
    /// The plan must carry the **measured** phase count when the caller
    /// supplied one - the ghosting model reads it from there.
    #[test]
    fn the_plan_carries_the_measured_phase_count() {
        let dims = Dimensions::new(64, 64);
        let mut compositor = Compositor::new(RecordingBackend::new(dims), dims, PixelFormat::Gray4);
        compositor.set_phase_counts(PhaseCounts {
            full: 119,
            partial: 54,
            fast_mono: 10,
        });
        compositor.invalidate(Rect::new(0, 0, 64, 64));
        let plan = compositor.refresh(RefreshIntent::Quality).unwrap();
        assert_eq!(plan.mechanism.phases, 119);
        assert!(
            plan.mechanism.measured,
            "the plan must say the count is measured"
        );
    }

    #[test]
    fn a_faulted_panel_is_not_driven_again() {
        let dims = Dimensions::new(100, 100);
        let mut c = Compositor::new(RecordingBackend::new(dims), dims, PixelFormat::Gray4);
        c.fill_rect(Rect::new(10, 10, 20, 20), Gray::BLACK);

        // Three failed refreshes fault the panel.
        c.report_refresh_failure();
        c.report_refresh_failure();
        c.report_refresh_failure();
        assert!(c.in_safe_state());

        // The next refresh is refused before the backend is touched.
        let err = c.refresh(RefreshIntent::Fast).unwrap_err();
        assert_eq!(err, BackendError::PanelFaulted);

        // A success lifts the fault again.
        c.report_refresh_success();
        assert!(!c.in_safe_state());
        assert!(c.refresh(RefreshIntent::Fast).is_ok());
    }

    /// Without a waveform the panel must not be driven at all — the backend is
    /// never reached.
    #[test]
    fn a_panel_without_a_waveform_is_not_driven() {
        let dims = Dimensions::new(100, 100);
        let scheduler = RefreshScheduler::new(texet_eink_core::SchedulerPolicy {
            available_waveforms: texet_eink_core::WaveformAvailability::NONE,
            ..texet_eink_core::SchedulerPolicy::default()
        });
        let mut c = Compositor::with_scheduler(
            RecordingBackend::new(dims),
            dims,
            PixelFormat::Gray4,
            scheduler,
        );
        c.fill_rect(Rect::new(10, 10, 20, 20), Gray::BLACK);

        let err = c.refresh(RefreshIntent::Fast).unwrap_err();
        assert!(
            matches!(err, BackendError::NoWaveform(_)),
            "expected a no-waveform refusal, got {err:?}"
        );
    }

    #[test]
    fn draw_marks_dirty_and_refreshes() {
        let dims = Dimensions::new(100, 100);
        let mut c = Compositor::new(RecordingBackend::new(dims), dims, PixelFormat::Gray4);
        c.fill_rect(Rect::new(10, 10, 20, 20), Gray::BLACK);
        let plan = c.refresh(RefreshIntent::Fast).unwrap();
        assert_eq!(plan.changed_pixels, 400);
        assert_eq!(c.backend().plans.len(), 1);
        assert!(c.backend().plans[0].region.contains(Point::new(15, 15)));
    }

    #[test]
    fn nothing_changed_yields_empty_plan() {
        let dims = Dimensions::new(50, 50);
        let mut c = Compositor::new(RecordingBackend::new(dims), dims, PixelFormat::Gray4);
        let plan = c.refresh(RefreshIntent::Fast).unwrap();
        assert_eq!(plan.changed_pixels, 0);
    }

    #[test]
    fn stats_track_refreshes() {
        let dims = Dimensions::new(50, 50);
        let mut c = Compositor::new(RecordingBackend::new(dims), dims, PixelFormat::Gray4);
        c.fill_rect(Rect::new(0, 0, 5, 5), Gray::BLACK);
        c.refresh(RefreshIntent::Fast).unwrap();
        c.refresh(RefreshIntent::Full).unwrap();
        assert_eq!(c.stats().refreshes, 2);
        assert_eq!(c.stats().full_refreshes, 1);
        assert_eq!(c.stats().partial_refreshes, 1);
    }
}
