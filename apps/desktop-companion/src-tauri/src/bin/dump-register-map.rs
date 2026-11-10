//! Dumps the EBC register map as JSON — the companion's mock dataset.
//!
//! The native shell answers `board_register_map` out of
//! `crates/platform-rk29` itself and reads the driver's own pinned recording;
//! a browser has no backend, so it falls back to this file. It is generated
//! from the same code, so the mock cannot carry a register the board does not
//! have. Regenerate it after changing the map or the driver:
//!
//! ```text
//! cargo run -p desktop-companion --bin dump-register-map \
//!     > apps/desktop-companion/src/lib/register-map.mock.json
//! ```

fn main() {
    let map = desktop_companion_lib::register_map();
    println!(
        "{}",
        serde_json::to_string_pretty(&map).expect("the map is serialisable")
    );
}
