//! The **host** tests of the port surface.
//!
//! These are not tests of a constant against itself. Each one ties two modules
//! that used to carry the same fact separately, so a port that changes the
//! board in `src/board.rs` is taken to the place that would otherwise keep the
//! old number and pass silently:
//!
//! * the glass's geometry against the **window word the driver programs**;
//! * the pins against the ones the platform crate's bring-up drives;
//! * the waveform window against the address the loader's own container lives
//!   at (`E-210`).

use texet_platform_rk29::bringup::{Block, CABC_ENABLE_GPIO, PANEL_POWER_GPIO, VCOM_GPIO};
use texet_platform_rk29::ebc::WinDsp;
use texet_platform_rk29::regs;

use crate::board::TB176FL;

/// The window word is the factory's for this glass: the low half is the number
/// of scan lines, the high half the pixels per line.
#[test]
fn the_geometry_is_the_window_word_the_driver_programs() {
    let panel = TB176FL.panel;
    let word = (panel.width << 16) | panel.height;
    assert_eq!(
        word, 0x0258_0320,
        "600 x 800 is the factory's own window word"
    );
    assert_eq!(
        WinDsp::tb176fl().registers()[2].1,
        word,
        "the driver's window register and the board's geometry are one fact"
    );
}

/// The pins the port names are the pins the bring-up drives.
#[test]
fn the_pins_are_the_platform_crates_own() {
    assert_eq!(TB176FL.pins.power, PANEL_POWER_GPIO);
    assert_eq!(TB176FL.pins.cabc_enable, CABC_ENABLE_GPIO);
    assert_eq!(TB176FL.pins.vcom_control, VCOM_GPIO);
    // ...and the panel's power line is the one the factory's own code names:
    // GPIO 186, port 5, pin 26, active low.
    assert_eq!(TB176FL.pins.power.number, 186);
    assert_eq!(TB176FL.pins.power.block, Block::Gpio5);
    assert_eq!(TB176FL.pins.power.pin, 26);
}

/// The waveform window is where the loader stages this board's container.
#[test]
fn the_waveform_window_is_the_loader_s_own() {
    assert_eq!(TB176FL.waveform_window.base, 0x6BE0_0000);
    assert_eq!(TB176FL.waveform_window.base, regs::WAVEFORM_WINDOW_BASE);
    assert_eq!(TB176FL.waveform_window.size, regs::WAVEFORM_WINDOW_SIZE);
}

/// The EBC block and the timer block are distinct and inside the APB window.
#[test]
fn the_blocks_are_this_board_s() {
    assert_eq!(TB176FL.ebc.base, regs::EBC_BASE);
    assert_eq!(TB176FL.timer.base, 0x2004_8000);
    assert_ne!(TB176FL.ebc.base, TB176FL.timer.base);
    assert_eq!(TB176FL.name, "texet-tb176fl");
    assert_eq!(TB176FL.soc, "rk2906");
}

/// The **Home** screen fits this glass and draws ink on it.
///
/// The ui-frame variant now draws Home from the UI model
/// (display::drive_panel_experiment), and until this test that was an
/// assumption: the layout's dimensions and the panel's must agree, or the
/// picture is drawn at the wrong size - or not at all, and the glass stays
/// blank while every register write reports success.
#[test]
fn home_fits_the_panel_and_draws_ink() {
    use texet_eink_core::{Frame, PixelFormat};

    let layout = texet_ui_model::panel_layout(texet_ui_model::Screen::Home);
    assert_eq!(
        (layout.dims.width, layout.dims.height),
        (TB176FL.panel.width, TB176FL.panel.height),
        "the Home layout is this panel's own size"
    );

    let mut frame = Frame::new(layout.dims, PixelFormat::Gray4);
    texet_ui_render::render(&layout, &mut frame);
    let ink = frame.data().iter().filter(|byte| **byte != 0).count();
    assert!(
        ink > 100,
        "Home must carry ink on this panel, got {ink} bytes"
    );
    assert!(layout.panels.len() > 1, "Home is more than one panel");
}
