//! The picture-scaling rules — asked of states they must get right.
//!
//! A fixed-layout document keeps its own page (ADR 0003), so a photograph
//! arrives with the size the camera wrote, and the raster **samples** it into
//! the page rather than blitting it into the corner. The sampler is
//! hand-written integer arithmetic, so it has to be checked against
//! something other than itself:
//!
//! 1. **the picture's own size is copied pixel for pixel** — the old path,
//!    unchanged, and the existing golden frames depend on it;
//! 2. **a ramp comes out as the ramp** — the expected values are computed
//!    here *by hand*, from the definition of the filter (the destination
//!    pixel's centre picks the source pixels around it, weighted by a
//!    triangle), not by calling the code under test. A test that computed
//!    them with the same function would agree with every bug in it;
//! 3. **a flat picture stays flat**;
//! 4. **nothing overshoots** — the result stays between the source's
//!    darkest and lightest tone, because a weighted mean cannot leave the
//!    range it averages;
//! 5. **a reduction keeps the mean** — the picture does not get brighter or
//!    darker as it is scaled down.
//!
//! No device, no flash: a frame on the host is the whole world here.

use texet_common::{Dimensions, Gray, Point, Rect};
use texet_document_core::{
    DocumentModel, DrawOp, FixedContent, FixedDocument, FixedPage, RenderedPage, Renderer,
};
use texet_eink_core::{Frame, PixelFormat};
use texet_eink_raster::draw_page;
use texet_text_layout::{DocumentRenderer, LayoutConfig};

/// Packs tones into the panel's own format: four bits of grey, two pixels per
/// byte, low nibble first.
fn pack(tones: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; tones.len().div_ceil(2)];
    for (index, tone) in tones.iter().enumerate() {
        if index % 2 == 0 {
            out[index / 2] |= tone & 0x0F;
        } else {
            out[index / 2] |= (tone & 0x0F) << 4;
        }
    }
    out
}

/// Draws a picture of `width`×`height` into a rectangle of `dst`×`dst`, and
/// returns the frame it landed in.
fn scaled(width: u32, height: u32, tones: &[u8], dst: u32) -> Frame {
    let page = RenderedPage {
        index: 0,
        dims: Dimensions::new(dst, dst),
        ops: vec![DrawOp::Image {
            rect: Rect::new(0, 0, dst, dst),
            pixels: pack(tones),
            width,
            height,
        }],
    };
    let mut frame = Frame::new(Dimensions::new(dst, dst), PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    draw_page(&mut frame, &page);
    frame
}

fn tone_at(frame: &Frame, x: u32, y: u32) -> u8 {
    frame
        .get(Point::new(x, y))
        .expect("the pixel is on the frame")
        .0
}

#[test]
fn the_picture_at_its_own_size_is_copied_pixel_for_pixel() {
    // The old path: a picture of its own size is a copy, not a resample. The
    // golden frames of the PNG and JPEG pages depend on this being exactly
    // what it was.
    let tones: Vec<u8> = (0..16u8).collect();
    let frame = scaled(4, 4, &tones, 4);
    for y in 0..4u32 {
        for x in 0..4u32 {
            assert_eq!(
                tone_at(&frame, x, y),
                tones[(y * 4 + x) as usize],
                "the pixel at {x},{y} was not copied"
            );
        }
    }
}

#[test]
fn a_ramp_comes_out_as_the_ramp() {
    // The expected values are the definition, worked out by hand.
    //
    //   source (4 px): 0, 5, 10, 15 — a pixel stands for the square around its
    //   centre, so the centres are at 0.5, 1.5, 2.5 and 3.5;
    //   destination (8 px): the centre of pixel d is at (d + 0.5)·4/8;
    //   the weight of a source pixel is 1 − its distance from that centre.
    //
    //   d=0 → 0.25 → only source 0 (weight 0.75)          → 0
    //   d=1 → 0.75 → 0 (0.75) and 5 (0.25)                  → 1.25 → 1
    //   d=2 → 1.25 → 0 (0.25) and 5 (0.75)                 → 3.75 → 4
    //   d=3 → 1.75 → 5 (0.75) and 10 (0.25)                → 6.25 → 6
    //   d=4 → 2.25 → 5 (0.25) and 10 (0.75)                → 8.75 → 9
    //   d=5 → 2.75 → 10 (0.75) and 15 (0.25)               → 11.25 → 11
    //   d=6 → 3.25 → 10 (0.25) and 15 (0.75)               → 13.75 → 14
    //   d=7 → 3.75 → 15 (0.75); there is no source 4      → 15
    //
    // So the destination is the linear interpolation of the source's centres,
    // rounded to the nearest level.
    let source = [0u8, 5, 10, 15];
    let expected = [0u8, 1, 4, 6, 9, 11, 14, 15];
    let frame = scaled(4, 1, &source, 8);
    for (index, want) in expected.iter().enumerate() {
        assert_eq!(
            tone_at(&frame, index as u32, 0),
            *want,
            "the pixel at {index} is not the ramp's value"
        );
    }
}

#[test]
fn a_flat_picture_stays_flat() {
    // Any filter that is a weighted mean of the source keeps a constant
    // source constant — and a filter that was not a mean would not.
    for dst in [3u32, 8, 17] {
        let frame = scaled(4, 4, &[9u8; 16], dst);
        for y in 0..dst {
            for x in 0..dst {
                assert_eq!(tone_at(&frame, x, y), 9, "the flat picture is not flat");
            }
        }
    }
}

#[test]
fn nothing_overshoots() {
    // The result is a weighted mean of the source's tones, so it stays
    // between the source's darkest and lightest tone — and the source here
    // does **not** use the whole range, so a sampler that reached outside it
    // would show: a ringing edge would be a grey halo the picture never had.
    let mut tones = vec![0u8; 64];
    for (index, tone) in tones.iter_mut().enumerate() {
        *tone = 4 + (index % 8) as u8; // 4 … 11
    }
    for dst in [3u32, 8, 32, 64] {
        let frame = scaled(8, 8, &tones, dst);
        for y in 0..dst {
            for x in 0..dst {
                let tone = tone_at(&frame, x, y);
                assert!(
                    (4..=11).contains(&tone),
                    "the tone {tone} is outside the source's own range 4…11"
                );
            }
        }
    }
}

#[test]
fn a_reduction_keeps_the_mean() {
    // A reduction is an average, so the picture does not get brighter or
    // darker as it is scaled down: the mean of the result is the mean of the
    // source (within a level, the rounding at the edges).
    let tones: Vec<u8> = (0..64u8).map(|index| index % 16).collect();
    let source_mean = tones.iter().map(|t| u32::from(*t)).sum::<u32>() as f64 / tones.len() as f64;
    for dst in [4u32, 8, 16] {
        let frame = scaled(8, 8, &tones, dst);
        let mut total = 0u64;
        for y in 0..dst {
            for x in 0..dst {
                total += u64::from(tone_at(&frame, x, y));
            }
        }
        let mean = total as f64 / (dst * dst) as f64;
        assert!(
            (mean - source_mean).abs() <= 1.0,
            "the mean moved from {source_mean} to {mean}"
        );
    }
}

#[test]
fn a_picture_is_clipped_by_the_frame_not_by_the_rect() {
    // A rectangle that reaches past the frame is cut off at the frame's edge —
    // the drawing must never write outside it.
    let page = RenderedPage {
        index: 0,
        dims: Dimensions::new(4, 4),
        ops: vec![DrawOp::Image {
            rect: Rect::new(2, 2, 8, 8),
            pixels: pack(&[3u8; 64]),
            width: 8,
            height: 8,
        }],
    };
    let mut frame = Frame::new(Dimensions::new(4, 4), PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    draw_page(&mut frame, &page);
    assert_eq!(
        tone_at(&frame, 0, 0),
        15,
        "outside the rectangle was drawn on"
    );
    assert_eq!(
        tone_at(&frame, 3, 3),
        3,
        "inside the rectangle was not drawn"
    );
}

/// The reader's layout — the same one the device uses.
fn layout() -> LayoutConfig {
    LayoutConfig {
        body_size_pt: 1,
        heading_size_pt: 2,
        margin_left: 16,
        margin_right: 16,
        margin_top: 16,
        margin_bottom: 16,
        ..LayoutConfig::default()
    }
}

#[test]
fn a_picture_is_fitted_to_the_page_and_centred_in_it() {
    // A 120×90 photograph on a 600×700 page: the width binds, so the picture
    // is 600 wide and 450 high, and it sits in the middle of the page's
    // height — 125 pixels of paper above it and below.
    let tones = vec![7u8; 120 * 90];
    let document = FixedDocument {
        title: "photo".into(),
        pages: vec![FixedPage {
            dims: Dimensions::new(120, 90),
            content: FixedContent::Image(pack(&tones)),
        }],
    };
    let measurer = texet_eink_raster::font::FontMeasurer;
    let renderer = DocumentRenderer::with_measurer(layout(), &measurer);
    let model = DocumentModel::Fixed(document);
    let pages = renderer.render(&model, Dimensions::new(600, 700)).unwrap();
    assert_eq!(pages.len(), 1);

    // The page **is** the page area now, and the picture is fitted into it.
    assert_eq!(pages[0].dims, Dimensions::new(600, 700));
    let DrawOp::Image {
        rect,
        width,
        height,
        ..
    } = &pages[0].ops[0]
    else {
        panic!("the page's command is not a picture");
    };
    assert_eq!(
        *rect,
        Rect::new(0, 125, 600, 450),
        "the picture is not fitted"
    );
    assert_eq!(
        (*width, *height),
        (120, 90),
        "the picture's own size was lost"
    );

    // And the frame shows the picture where it was put, and paper around it.
    let mut frame = Frame::new(Dimensions::new(600, 700), PixelFormat::Gray4);
    frame.fill(Gray::WHITE);
    draw_page(&mut frame, &pages[0]);
    assert_eq!(
        tone_at(&frame, 0, 0),
        15,
        "the paper above the picture was drawn on"
    );
    assert_eq!(tone_at(&frame, 300, 350), 7, "the picture was not drawn");
    assert_eq!(
        tone_at(&frame, 300, 699),
        15,
        "the paper below the picture was drawn on"
    );
}
