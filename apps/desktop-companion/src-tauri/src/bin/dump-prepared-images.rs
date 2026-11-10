//! Dumps the prepared board images as JSON — the companion's mock dataset.
//!
//! The native shell answers `read_prepared_images` out of the project's own
//! manifest (`research/device/prepared-images.json`); a browser has no
//! backend, so it falls back to this file. It is generated from the same
//! manifest, so the mock cannot show an image the project does not have.
//! Regenerate it after the manifest changes:
//!
//! ```text
//! cargo run -p desktop-companion --bin dump-prepared-images \
//!     > apps/desktop-companion/src/lib/prepared-images.mock.json
//! ```

fn main() {
    let images = desktop_companion_lib::prepared_images().expect("the manifest is readable");
    println!(
        "{}",
        serde_json::to_string_pretty(&images).expect("the images are serialisable")
    );
}
