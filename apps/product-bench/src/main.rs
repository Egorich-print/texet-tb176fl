//! Host timings of the product's hot paths.
//!
//! The device's budgets live in `docs/PERFORMANCE.md`; this tool measures
//! what the same code does on the **host**, where no panel, no SD card and no
//! battery are in the way. A host number is not a device number — the point
//! is to catch an order-of-magnitude regression between two commits, and to
//! keep the four paths the product lives by visible:
//!
//! * `open-pages` — parse and paginate the fixture book;
//! * `page-turn` — turn the page and render the whole 600x800 screen;
//! * `search` — search every rendered page of the book;
//! * `library-scan` — list a store of 500 books.
//!
//! ```text
//! cargo run --release -p product-bench
//! python3 scripts/product-bench.py --check
//! ```
//!
//! The output is one line per scenario — `bench <name> <iterations> <avg-us>`
//! — so the Python check can read it without a JSON dependency in a
//! `no_std`-minded tree.

use std::env;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use texet_common::Dimensions;
use texet_ram_fs::FileSystem;
use texet_reader_app::ReaderApp;

const WIDTH: u32 = 600;
const HEIGHT: u32 = 800;

/// The fixture's size. It has to paginate to at least [`MIN_PAGES`] pages at
/// the panel's geometry, or the scenario would be measuring a pamphlet.
const BOOK_BYTES: usize = 1_500_000;

/// The fewest pages the fixture must produce.
const MIN_PAGES: usize = 250;

/// The number of books the library scenario lists.
const LIBRARY_BOOKS: usize = 500;

/// A book of roughly `bytes` bytes, made of paragraphs a reader would meet.
fn fixture(bytes: usize) -> String {
    let mut text = String::with_capacity(bytes + 4096);
    let mut index = 0usize;
    while text.len() < bytes {
        text.push_str("Chapter ");
        text.push_str(&index.to_string());
        text.push_str("\n\n");
        for line in 0..3 {
            text.push_str("The quick brown fox jumps over the lazy dog, and the reader turns the page without a sound. ");
            text.push_str("A paragraph of ordinary prose is the hardest thing to lay out well: it has long words, short words, ");
            text.push_str(
                "punctuation — and it must break where a reader expects it to break. Line ",
            );
            text.push_str(&line.to_string());
            text.push_str(" of chapter ");
            text.push_str(&index.to_string());
            text.push_str(" ends here.\n\n");
        }
        index += 1;
    }
    text
}

/// One measurement: the iterations and the average microseconds per call.
#[derive(Debug)]
struct Measurement {
    name: &'static str,
    iterations: u32,
    micros: u128,
}

/// Times `op` over `iterations` calls, after one warm-up call.
fn measure(name: &'static str, iterations: u32, mut op: impl FnMut()) -> Measurement {
    op();
    let mut total = Duration::ZERO;
    for _ in 0..iterations {
        let start = Instant::now();
        op();
        total += start.elapsed();
    }
    let micros = total.as_micros() / u128::from(iterations.max(1));
    Measurement {
        name,
        iterations,
        micros: micros.max(1),
    }
}

fn main() -> ExitCode {
    let mut text = fixture(BOOK_BYTES);
    // The store holds the book and its own metadata. A store's largest file is
    // a quarter of its capacity, so the fixture needs five times its size.
    let mut fs = FileSystem::new(BOOK_BYTES * 5, 8);
    if let Err(error) = fs.write("fixture.txt", text.as_bytes()) {
        eprintln!("product-bench: the fixture does not fit the store: {error:?}");
        return ExitCode::FAILURE;
    }
    text.clear();

    let mut app = ReaderApp::new(fs, Dimensions::new(WIDTH, HEIGHT));
    if let Err(error) = app.open("fixture.txt") {
        eprintln!("product-bench: the fixture does not open: {error:?}");
        return ExitCode::FAILURE;
    }
    let pages = app.page_count();
    if pages < MIN_PAGES {
        eprintln!(
            "product-bench: the fixture paginates to {pages} pages, under the {MIN_PAGES} the benchmark needs"
        );
        return ExitCode::FAILURE;
    }

    let mut measurements = Vec::new();

    // The page turn is what the reader feels: the model's next page and the
    // whole screen drawn into a fresh frame.
    measurements.push(measure("page-turn", 50, || {
        if !app.next_page() {
            let _ = app.go_to_page(0);
        }
        let _ = app.render_to_frame();
    }));

    // Opening the book again is the parse and the pagination.
    measurements.push(measure("open-pages", 3, || {
        app.close();
        let _ = app.open("fixture.txt");
    }));

    // Search every rendered page.
    measurements.push(measure("search", 20, || {
        let _ = app.search("quick brown fox");
    }));

    // A store of 500 books, listed the way the library screen lists it.
    let mut shelf_fs = FileSystem::new(4 * 1024 * 1024, LIBRARY_BOOKS + 16);
    for index in 0..LIBRARY_BOOKS {
        let name = format!("book-{index:03}.txt");
        let body = format!(
            "Book {index}. The shelf is a list of names and sizes; the scan must not read every book to draw it."
        );
        if let Err(error) = shelf_fs.write(&name, body.as_bytes()) {
            eprintln!("product-bench: cannot build the 500-book store: {error:?}");
            return ExitCode::FAILURE;
        }
    }
    let shelf_app = ReaderApp::new(shelf_fs, Dimensions::new(WIDTH, HEIGHT));
    measurements.push(measure("library-scan", 50, || {
        let _ = shelf_app.shelf();
    }));

    // The card scan: a boot's own work — mount the volume, walk it, copy the
    // books into the shelf. The gate hands the image in, so the benchmark
    // measures the card it built rather than a synthetic list.
    let mut card_line = String::new();
    if let Ok(path) = env::var("TEXET_CARD_IMAGE") {
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!("product-bench: cannot read the card image {path}: {error}");
                return ExitCode::FAILURE;
            }
        };
        let fresh = || {
            ReaderApp::new(
                FileSystem::new(4 * 1024 * 1024, 256),
                Dimensions::new(WIDTH, HEIGHT),
            )
        };
        let mut probe = fresh();
        let report = match probe.import_card(&bytes) {
            Ok(report) => report,
            Err(error) => {
                eprintln!("product-bench: the card image does not import: {error:?}");
                return ExitCode::FAILURE;
            }
        };
        card_line = format!(
            "fixture card-books={} card-bytes={}",
            report.imported,
            bytes.len()
        );
        measurements.push(measure("import-scan", 3, || {
            let mut app = fresh();
            let _ = app.import_card(&bytes);
        }));
    }

    println!(
        "product-bench host={} arch={}",
        env::consts::OS,
        env::consts::ARCH
    );
    println!("fixture pages={pages} bytes={BOOK_BYTES}");
    if !card_line.is_empty() {
        println!("{card_line}");
    }
    for measurement in &measurements {
        println!(
            "bench {} {} {}",
            measurement.name, measurement.iterations, measurement.micros
        );
    }
    ExitCode::SUCCESS
}
