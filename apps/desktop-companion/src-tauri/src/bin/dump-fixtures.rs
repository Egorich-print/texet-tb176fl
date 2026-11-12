//! Dumps the repository's sample documents as JSON — the companion's mock
//! dataset.
//!
//! The native shell answers `list_fixtures` out of the project's own
//! `tests/fixtures` directory; a browser has no backend, so it falls back to
//! this file. It is generated from the same list, so the mock cannot show a
//! document the project does not have — and the gate checks the dump against
//! the directory, so it cannot fall behind either (`E-336`).
//!
//! Regenerate it after a document is added or removed:
//!
//! ```text
//! cargo run -p desktop-companion --bin dump-fixtures \
//!     > apps/desktop-companion/src/lib/fixtures.mock.json
//! ```

fn main() {
    let fixtures = desktop_companion_lib::fixtures();
    println!(
        "{}",
        serde_json::to_string_pretty(&fixtures).expect("the fixtures are serialisable")
    );
}
