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
//! * the **header** of the stored frame is read and compared with the
//!   geometry the test claims, so a golden rendered at another size cannot
//!   pass as this one;
//! * `UPDATE_GOLDEN=1` re-blesses the corpus — and **only** `1` does.
//!
//! The SHA-256 is implemented here rather than pulled in as a dependency:
//! the firmware's dependency graph must stay empty (§19), and a test that
//! needs no dependency is a test that cannot rot.

// Each test binary compiles this module and uses part of it, so the unused
// parts would warn in every one of them.
#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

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

/// What `UPDATE_GOLDEN` asks the test to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoldenMode {
    /// Compare the rendered frame with the stored golden.
    Compare,
    /// Overwrite the stored golden with the rendered frame.
    Bless,
}

/// What the value of `UPDATE_GOLDEN` means.
///
/// **Only the exact value `1` re-blesses.** `UPDATE_GOLDEN=0` is the
/// obvious way to say *do not* bless, and a variable that blesses on *any*
/// value turns a routine command into a way to rewrite the corpus — and a
/// golden corpus that a routine command can overwrite is not a guard at
/// all. So every other value is a **mistake**, and a mistake is refused
/// loudly rather than interpreted.
///
/// The decision is a pure function of the value, so it can be asked about
/// without touching the filesystem: a check that has never failed is not a
/// check (`E-341`).
pub fn golden_mode(value: Option<&str>) -> GoldenMode {
    match value {
        None => GoldenMode::Compare,
        Some("1") => GoldenMode::Bless,
        Some(other) => panic!(
            "UPDATE_GOLDEN={other:?} is not a mode this test knows: use UPDATE_GOLDEN=1 to re-bless the corpus, or leave it unset to compare against it"
        ),
    }
}

/// The value of `UPDATE_GOLDEN`, if it is set at all.
///
/// The value is read lossily on purpose: a variable that is not even text
/// cannot be the exact value `1`, so it has to be refused rather than
/// ignored.
fn update_golden() -> Option<String> {
    std::env::var_os("UPDATE_GOLDEN").map(|value| value.to_string_lossy().into_owned())
}

/// Compares `actual` with the stored golden `name`, or re-blesses it when
/// `UPDATE_GOLDEN=1` is set.
///
/// The comparison is byte-for-byte, and the failure names the first
/// differing pixel so that the change can be looked at.
pub fn check_golden(name: &str, actual: &[u8], width: u32, height: u32) {
    check_golden_in(&golden_dir(), name, actual, width, height);
}

/// The same check, against a directory of the caller's choosing.
///
/// The directory is a parameter so that the check can be pointed at a
/// temporary one: the refusal has to be *seen* to refuse, and a check that
/// can only be exercised against the repository's own corpus cannot be
/// shown failing.
pub fn check_golden_in(dir: &Path, name: &str, actual: &[u8], width: u32, height: u32) {
    if golden_mode(update_golden().as_deref()) == GoldenMode::Bless {
        bless_golden(dir, name, actual);
        return;
    }
    compare_golden_in(dir, name, actual, width, height);
}

/// Overwrites the stored golden with the rendered frame, and its sidecar
/// with the frame's own digest.
fn bless_golden(dir: &Path, name: &str, actual: &[u8]) {
    let path = dir.join(format!("{name}.pgm"));
    let sidecar = dir.join(format!("{name}.pgm.sha256"));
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
}

/// Compares the rendered frame with the stored golden — and never blesses.
///
/// The comparison is separated from the mode decision so that it can be
/// exercised against a temporary directory whatever `UPDATE_GOLDEN` says.
pub fn compare_golden_in(dir: &Path, name: &str, actual: &[u8], width: u32, height: u32) {
    fs::create_dir_all(dir).unwrap();
    let path = dir.join(format!("{name}.pgm"));
    let sidecar = dir.join(format!("{name}.pgm.sha256"));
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

    // The golden's **own header**: the geometry it was rendered at. It used
    // to be skipped — the comparison started *after* the header — so a
    // golden rendered at another size was accepted as if it were this one.
    let stored = pgm_header(&expected).unwrap_or_else(|| {
        panic!(
            "golden {} has no readable PGM header, so its geometry is unknown",
            path.display()
        )
    });
    assert!(
        stored.width == width && stored.height == height,
        "golden {name} was rendered at {}x{}, but the frame under test is {width}x{height}: the two geometries are not the same frame",
        stored.width,
        stored.height
    );
    let header = format!("P5\n{width} {height}\n255\n");
    assert_eq!(
        stored.maxval, 255,
        "golden {name} has a maximum value of {}, not 255",
        stored.maxval
    );
    assert_eq!(
        &expected[..stored.len],
        header.as_bytes(),
        "golden {name} has a different header: {:?} instead of {:?}",
        String::from_utf8_lossy(&expected[..stored.len]),
        header
    );

    assert_eq!(
        expected.len(),
        actual.len(),
        "golden {} has a different size than the rendered frame",
        path.display()
    );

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

/// A PGM's header: its magic, its geometry and its maximum value.
struct PgmHeader {
    width: u32,
    height: u32,
    maxval: u32,
    /// How many bytes the header occupies.
    len: usize,
}

/// Reads a PGM's header out of the file's bytes.
///
/// The golden's header says what size the frame was rendered at, so it is
/// **read** rather than assumed. A comment is skipped, as the format allows.
fn pgm_header(data: &[u8]) -> Option<PgmHeader> {
    let mut fields: [&[u8]; 4] = [&[]; 4];
    let mut index = 0usize;
    for field in fields.iter_mut() {
        loop {
            while index < data.len() && data[index].is_ascii_whitespace() {
                index += 1;
            }
            if index < data.len() && data[index] == b'#' {
                while index < data.len() && data[index] != b'\n' {
                    index += 1;
                }
                continue;
            }
            break;
        }
        let start = index;
        while index < data.len() && !data[index].is_ascii_whitespace() {
            index += 1;
        }
        if start == index {
            return None;
        }
        *field = &data[start..index];
    }
    // The header ends after the fourth field and the one whitespace byte
    // that follows it.
    let len = index + 1;
    if len > data.len() {
        return None;
    }
    if fields[0] != b"P5" {
        return None;
    }
    let number = |field: &[u8]| std::str::from_utf8(field).ok()?.parse::<u32>().ok();
    Some(PgmHeader {
        width: number(fields[1])?,
        height: number(fields[2])?,
        maxval: number(fields[3])?,
        len,
    })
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

    if golden_mode(update_golden().as_deref()) == GoldenMode::Bless {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the exact value `1` may re-bless.
    ///
    /// The variable used to be asked for with `is_ok()`, which is true for
    /// `UPDATE_GOLDEN=0` as well — so a run that said *do not bless* in the
    /// most obvious way re-blessed every golden and reported success. A
    /// corpus that a routine command can rewrite is not a guard at all.
    #[test]
    fn only_the_exact_value_one_reblesses() {
        assert_eq!(golden_mode(None), GoldenMode::Compare);
        assert_eq!(golden_mode(Some("1")), GoldenMode::Bless);
    }

    /// Every other value is a mistake, and a mistake is refused loudly.
    #[test]
    fn every_other_value_is_refused() {
        for value in ["", "0", "true", "yes", "2", "01", "1 "] {
            let refused = std::panic::catch_unwind(|| golden_mode(Some(value)));
            assert!(
                refused.is_err(),
                "UPDATE_GOLDEN={value:?} was accepted; only the exact value 1 may re-bless"
            );
        }
    }

    /// The refusal says what to do instead.
    #[test]
    fn the_refusal_names_the_two_modes() {
        let refused = std::panic::catch_unwind(|| golden_mode(Some("0")));
        let message = match refused {
            Ok(_) => panic!("UPDATE_GOLDEN=0 was accepted"),
            Err(payload) => payload
                .downcast_ref::<String>()
                .cloned()
                .unwrap_or_default(),
        };
        assert!(
            message.contains("UPDATE_GOLDEN=1"),
            "the refusal must say how to re-bless: {message}"
        );
    }

    /// A golden whose header says another geometry is refused.
    ///
    /// The golden here is a frame of 160×80 whose header says 80×160 — and
    /// it holds the very same pixels. Its **length** is the frame's length,
    /// so nothing but the header can tell the two apart: without the header
    /// check this golden passes.
    #[test]
    fn a_golden_with_a_wrong_header_is_refused() {
        let dir = std::env::temp_dir().join(format!("texet-golden-header-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let pixels = vec![255u8; 160 * 80];
        let mut golden = Vec::new();
        golden.extend_from_slice(b"P5\n80 160\n255\n");
        golden.extend_from_slice(&pixels);
        fs::write(dir.join("wrong-header.pgm"), &golden).unwrap();
        fs::write(
            dir.join("wrong-header.pgm.sha256"),
            format!("{}  wrong-header.pgm\n", sha256_hex(&golden)),
        )
        .unwrap();

        let mut actual = Vec::new();
        actual.extend_from_slice(b"P5\n160 80\n255\n");
        actual.extend_from_slice(&pixels);

        let refused =
            std::panic::catch_unwind(|| compare_golden_in(&dir, "wrong-header", &actual, 160, 80));
        let message = match refused {
            Ok(()) => panic!("a golden with a wrong header was accepted"),
            Err(payload) => payload
                .downcast_ref::<String>()
                .cloned()
                .unwrap_or_default(),
        };
        assert!(
            message.contains("80x160") && message.contains("160x80"),
            "the refusal must name both geometries: {message}"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// A golden whose header is right is accepted — the check must not
    /// refuse everything.
    #[test]
    fn a_golden_with_the_right_header_is_accepted() {
        let dir =
            std::env::temp_dir().join(format!("texet-golden-header-ok-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let pixels = vec![255u8; 160 * 80];
        let mut golden = Vec::new();
        golden.extend_from_slice(b"P5\n160 80\n255\n");
        golden.extend_from_slice(&pixels);
        fs::write(dir.join("right-header.pgm"), &golden).unwrap();
        fs::write(
            dir.join("right-header.pgm.sha256"),
            format!("{}  right-header.pgm\n", sha256_hex(&golden)),
        )
        .unwrap();

        compare_golden_in(&dir, "right-header", &golden, 160, 80);

        let _ = fs::remove_dir_all(&dir);
    }
}
