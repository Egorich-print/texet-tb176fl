//! The shared golden-frame machinery.
//!
//! A golden frame pins what the renderer produces, so that a refactor
//! cannot change what the reader sees without the change being visible.
//! The rules are the same for every frame:
//!
//! * **zero tolerance** — the renderer is fully deterministic (a fixed
//!   bitmap face, integer metrics, no antialiasing, no floating point), so
//!   any differing pixel is a real change;
//! * a **SHA-256 sidecar** next to each frame, so a golden edited on disk
//!   without re-blessing is caught rather than silently accepted;
//! * `UPDATE_GOLDEN=1` re-blesses the corpus.
//!
//! The SHA-256 is implemented here rather than pulled in as a dependency:
//! the firmware's dependency graph must stay empty (§19), and a test that
//! needs no dependency is a test that cannot rot.

// Each test binary compiles this module and uses part of it, so the unused
// parts would warn in every one of them.
#![allow(dead_code)]

use std::fs;
use std::path::PathBuf;

/// The repository's golden-frame directory.
pub fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("golden")
}

/// Pixel tolerance.
///
/// **Zero.** A non-zero tolerance would silently absorb small regressions —
/// which is exactly what a golden frame exists to prevent.
pub const TOL_PIXELS: usize = 0;

/// Compares `actual` with the stored golden `name`, or re-blesses it when
/// `UPDATE_GOLDEN` is set.
///
/// The comparison is byte-for-byte, and the failure names the first
/// differing pixel so that the change can be looked at.
pub fn check_golden(name: &str, actual: &[u8], width: u32, height: u32) {
    let dir = golden_dir();
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.pgm"));
    let sidecar = dir.join(format!("{name}.pgm.sha256"));

    if std::env::var("UPDATE_GOLDEN").is_ok() {
        fs::write(&path, actual).unwrap();
        let digest = sha256_hex(&fs::read(&path).unwrap());
        fs::write(
            &sidecar,
            format!(
                "{}  {}\n",
                digest,
                path.file_name().unwrap().to_string_lossy()
            ),
        )
        .unwrap();
        println!("re-blessed {}", path.display());
        return;
    }

    // The sidecar first: a golden that was edited without re-blessing must
    // fail even if it still matches what the renderer produces now.
    let Ok(text) = fs::read_to_string(&sidecar) else {
        panic!(
            "missing golden sidecar {}; run with UPDATE_GOLDEN=1 to create",
            sidecar.display()
        );
    };
    let expected_digest = text.split_whitespace().next().unwrap_or("").to_lowercase();
    let actual_digest = sha256_hex(&fs::read(&path).unwrap());
    assert_eq!(
        actual_digest,
        expected_digest,
        "golden {} does not match its sidecar; it was edited without re-blessing. Run with UPDATE_GOLDEN=1 if the change is intended.",
        path.display()
    );

    let expected = match fs::read(&path) {
        Ok(b) => b,
        Err(_) => {
            panic!(
                "missing golden {}; run with UPDATE_GOLDEN=1 to create",
                path.display()
            );
        }
    };
    assert_eq!(
        expected.len(),
        actual.len(),
        "golden {} has a different size than the rendered frame",
        path.display()
    );

    let header = format!("P5\n{width} {height}\n255\n");
    let header_len = header.len();
    let mut diff = 0usize;
    let mut first: Option<(usize, usize, u8, u8)> = None;
    for i in header_len..actual.len() {
        if expected[i] != actual[i] {
            diff += 1;
            if first.is_none() {
                let index = i - header_len;
                let x = index % width as usize;
                let y = index / width as usize;
                first = Some((x, y, expected[i], actual[i]));
            }
        }
    }
    if diff > TOL_PIXELS {
        let (x, y, e, a) = first.unwrap();
        panic!(
            "golden frame {name} drifted: {diff} differing pixels (tol {TOL_PIXELS}); first diff at (x={x},y={y}) expected={e} actual={a}",
        );
    }
}

/// Checks a **text** golden — the scheduler's plan, for instance.
///
/// The plan is data, not an image, and it changes when the scheduler's
/// decisions change. Pinning it means a change in *what* the panel is asked
/// to refresh is as visible as a change in *how* it is drawn.
pub fn check_golden_text(name: &str, actual: &str) {
    let dir = golden_dir();
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(format!("{name}.txt"));

    if std::env::var("UPDATE_GOLDEN").is_ok() {
        fs::write(&path, actual).unwrap();
        println!("re-blessed {}", path.display());
        return;
    }

    let expected = match fs::read_to_string(&path) {
        Ok(b) => b,
        Err(_) => {
            panic!(
                "missing golden {}; run with UPDATE_GOLDEN=1 to create",
                path.display()
            );
        }
    };
    assert_eq!(
        expected, actual,
        "golden {name} drifted:\n--- expected ---\n{expected}\n--- actual ---\n{actual}"
    );
}

/// Minimal SHA-256 so the tests need no dependency.
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bitlen = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bitlen.to_be_bytes());

    for block in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    h.iter().map(|v| format!("{v:08x}")).collect()
}

/// The repository's `tests/fixtures` directory.
pub fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("fixtures")
}

/// Reads a fixture, panicking with a clear message if it is missing.
pub fn fixture(name: &str) -> Vec<u8> {
    let path = fixtures_dir().join(name);
    fs::read(&path).unwrap_or_else(|e| panic!("cannot read the fixture {}: {e}", path.display()))
}
