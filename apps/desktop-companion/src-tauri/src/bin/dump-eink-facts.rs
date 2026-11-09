//! Dumps this board's E-Ink facts as JSON — the companion's mock dataset.
//!
//! The native shell answers `board_eink_facts` out of `crates/platform-rk29`
//! itself; a browser has no backend, so it falls back to this file. It is
//! generated from the same crate, so the mock cannot carry a number the
//! board does not have. Regenerate it after changing the crate:
//!
//! ```text
//! cargo run -p desktop-companion --bin dump-eink-facts \
//!     > apps/desktop-companion/src/lib/eink-facts.mock.json
//! ```

fn main() {
    let facts = desktop_companion_lib::eink_facts();
    println!(
        "{}",
        serde_json::to_string_pretty(&facts).expect("the facts are serialisable")
    );
}
