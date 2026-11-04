//! The display path on bare metal: render a frame and plan the refresh.
//!
//! This is the first milestone that exercises the *product* code on the
//! device: the compositor, the scheduler and the rasteriser are the same
//! crates the host tools use, and the refresh plan is computed from the
//! **measured** phase counts of the vendor waveform — not from a guess.
//!
//! The panel itself is not touched: on this target there is no EBC, so the
//! frame goes to the simulator backend and the milestone reports what the
//! plan would have been. On the real board the same call drives the EBC
//! through `texet_firmware_drivers`.
use texet_common::{Dimensions, Gray, Point, Rect};
use texet_eink_core::{Frame, PixelFormat, RefreshIntent, RefreshMode};
use texet_eink_simulator::{SimulatedPanel, vendor_phase_counts};
use texet_eink_compositor::{Compositor, PanelBackend};

/// What the display milestone produced, so the boot trace can report it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DisplayProbe {
    /// The refresh mode the scheduler chose.
    pub mode: RefreshMode,
    /// How many phases the panel really drives (the vendor's count).
    pub phases: u8,
    /// The region the panel would be driven over.
    pub region: Rect,
    /// How many pixels actually differ from the residual image.
    pub changed_pixels: u64,
    /// Whether the plan says the phase count was measured.
    pub measured: bool,
}

/// Renders a page and plans one refresh of it.
pub fn render_and_plan(dims: Dimensions, temperature_c: i32) -> DisplayProbe {
    let mut frame = Frame::new(dims, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    // A black block, so the refresh plan has something to drive.
    let block = Rect::new(
        dims.width / 4,
        dims.height / 4,
        dims.width / 2,
        dims.height / 2,
    );
    for y in block.y..block.y + block.height {
        for x in block.x..block.x + block.width {
            frame.set(Point::new(x, y), Gray::BLACK);
        }
    }

    let mut compositor = Compositor::new(SimulatedPanel::new(dims), dims, PixelFormat::Gray4);
    // The panel's real phase counts, for the panel temperature.
    compositor.set_phase_counts(vendor_phase_counts(temperature_c));
    compositor.panel_mut().set_conditions(true, temperature_c);
    compositor.invalidate(Rect::new(0, 0, dims.width, dims.height));

    let plan = compositor.plan(RefreshIntent::Quality);
    let frame_copy = compositor.frame().clone();
    let _ = compositor.backend_mut().refresh(&frame_copy, &plan);
    let plan = match compositor.refresh(RefreshIntent::Quality) {
        Ok(plan) => plan,
        Err(_) => {
            return DisplayProbe {
                mode: RefreshMode::Full,
                phases: 0,
                region: Rect::new(0, 0, dims.width, dims.height),
                changed_pixels: 0,
                measured: false,
            };
        }
    };

    DisplayProbe {
        mode: plan.mode,
        phases: plan.mechanism.phases,
        region: plan.region,
        changed_pixels: plan.changed_pixels,
        measured: plan.mechanism.measured,
    }
}

/// A short page of text, rendered with the real rasteriser — proof that the
/// document path works on bare metal too.
pub fn render_text_page(dims: Dimensions, lines: &[&str]) -> Frame {
    use texet_document_core::Renderer;
    use texet_text_layout::{DocumentRenderer, LayoutConfig};

    let mut frame = Frame::new(dims, PixelFormat::Gray4);
    frame.fill(Gray::WHITE);

    let mut document = texet_document_core::Document::new();
    for line in lines {
        document.blocks.push(texet_document_core::Block::Paragraph {
            spans: alloc::vec![texet_document_core::Span::plain(*line)],
        });
    }

    let renderer = DocumentRenderer::new(LayoutConfig::default());
    let pages = renderer
        .render(
            &texet_document_core::DocumentModel::Reflowable(document),
            dims,
        )
        .unwrap_or_default();
    if let Some(page) = pages.first() {
        let _glyphs = texet_eink_raster::draw_page(&mut frame, page, 2);
    }
    frame
}
