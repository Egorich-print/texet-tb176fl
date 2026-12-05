//! The front light: the shell exposes the factory's front-light model so the
//! reader can turn the panel light up or down from the Settings screen.
//!
//! The Frontlight model lives in texet_platform_rk29; here we test that
//! ReaderApp carries one and reports its level and percentage. The screen's
//! own keys are checked in `lib.rs`, where the Settings list lives.

use texet_common::Dimensions;
use texet_ram_fs::FileSystem;
use texet_reader_app::ReaderApp;

fn app() -> ReaderApp {
    ReaderApp::new(FileSystem::new(1 << 20, 256), Dimensions::new(600, 800))
}

#[test]
fn the_front_light_starts_off() {
    let app = app();
    assert_eq!(app.brightness_level(), 0);
    assert_eq!(app.brightness_percent(), 0);
}

#[test]
fn set_brightness_clamps_to_the_factory_ceiling() {
    let mut app = app();
    assert!(app.set_brightness(60));
    assert_eq!(app.brightness_level(), 52, "clamped to the factory's 52");
    assert_eq!(app.brightness_percent(), 100);
}

#[test]
fn set_the_same_level_twice_reports_the_change_once() {
    let mut app = app();
    assert!(app.set_brightness(20));
    assert!(!app.set_brightness(20), "setting the same level is a no-op");
    assert!(app.set_brightness(21));
    assert_eq!(app.brightness_level(), 21);
}

#[test]
fn toggle_light_flips_on_and_off() {
    let mut app = app();
    assert!(app.toggle_light());
    assert_ne!(app.brightness_level(), 0, "toggling on lights it");
    assert!(app.toggle_light());
    assert_eq!(app.brightness_level(), 0, "toggling off switches it off");
}

#[test]
fn the_settings_backlight_row_shows_the_percent() {
    let mut app = app();
    app.set_brightness(26);
    assert_eq!(app.brightness_percent(), 50);
}
