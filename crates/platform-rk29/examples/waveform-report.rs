//! What is inside a waveform container, mode by mode.
//!
//! The project carries **two** of these files and had no way to compare them:
//! the board's own (waveform-tb176fl-board.rkf, taken off this unit) and the OEM
//! one from the factory image (waveform-rk2906-oem.rkf). The mode the driver
//! picks decides which table the EBC stamps into its own memory, and a table
//! that differs between the two is the difference between a page and a streak.
//!
//! cargo run -p texet-platform-rk29 --example waveform-report -- <file> [C]

use std::env;
use std::fs;

use texet_platform_rk29::dspram;
use texet_platform_rk29::waveform::{WaveformBlob, fingerprint};

fn main() {
    let mut args = env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("usage: waveform-report <container.rkf> [temperature-c]");
        std::process::exit(2);
    };
    let temperature: i32 = args.next().and_then(|t| t.parse().ok()).unwrap_or(22);

    let bytes = fs::read(&path).expect("the container must be readable");
    let Some(blob) = WaveformBlob::parse(&bytes) else {
        eprintln!("{path}: not a waveform container this tree can read");
        std::process::exit(1);
    };
    println!("{path}: {} bytes, {temperature} C", bytes.len());
    for mode in 1..=12u8 {
        match dspram::image_for(&blob, mode, temperature) {
            Some(image) => {
                let table = fingerprint(image.table());
                println!(
                    "  mode {mode:2}: phases={:2} table={:5} B nonzero={:5} crc=0x{:08X} pages={}",
                    image.phases(),
                    table.bytes,
                    table.nonzero,
                    table.crc,
                    image.page_count()
                );
            }
            None => println!("  mode {mode:2}: -"),
        }
    }
}
