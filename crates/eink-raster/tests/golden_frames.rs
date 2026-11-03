use std::fs;
use std::path::PathBuf;

use texet_common::Dimensions;
use texet_document_core::{Block, Document, Span};
use texet_eink_raster::{frame_to_pgm, rasterize_page};
use texet_text_layout::{LayoutConfig, Paginator, TextMeasurer};

struct FontMeasurer;
impl TextMeasurer for FontMeasurer {
    fn measure(&self, text: &str, size_pt: u16) -> u32 {
        texet_eink_raster::font::text_width(text, if size_pt == 0 { 1 } else { size_pt as u32 })
    }
}

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("tests")
        .join("golden")
}

fn render_frame() -> Vec<u8> {
    let mut doc = Document::new();
    doc.blocks.push(Block::Paragraph {
        spans: vec![Span::plain("Hello, world!")],
    });
    doc.blocks.push(Block::Paragraph {
        spans: vec![Span::plain("Second line of golden fixture.")],
    });
    let measurer = FontMeasurer;
    let paginator = Paginator::new(LayoutConfig {
        margin_left: 4,
        margin_right: 4,
        margin_top: 4,
        margin_bottom: 4,
        ..LayoutConfig::default()
    });
    let pages = paginator.paginate_document(&doc, Dimensions::new(160, 80), &measurer);
    let r = rasterize_page(&pages[0], Dimensions::new(160, 80), 1);
    frame_to_pgm(&r.frame)
}

/// Pixel tolerance.
///
/// **Zero.** The renderer is fully deterministic: a fixed bitmap face, integer
/// metrics, no antialiasing and no floating point. There is therefore no
/// legitimate source of variation between runs, so *any* differing pixel is a
/// real change and must fail the test. A non-zero tolerance would silently
/// absorb small regressions — which is exactly what a golden frame exists to
/// prevent.
const TOL_PIXELS: usize = 0;

/// Verifies the stored golden against its SHA-256 sidecar.
///
/// This catches the case where the golden file was edited on disk without
/// re-blessing it, which would otherwise make the comparison meaningless.
fn verify_sidecar(dir: &std::path::Path, path: &std::path::Path) {
    let sidecar = path.with_extension("pgm.sha256");
    let Ok(text) = fs::read_to_string(&sidecar) else {
        panic!(
            "missing golden sidecar {}; run with UPDATE_GOLDEN=1 to create",
            sidecar.display()
        );
    };
    let expected = text.split_whitespace().next().unwrap_or("").to_lowercase();
    let actual = sha256_hex(&fs::read(path).unwrap());
    assert_eq!(
        actual,
        expected,
        "golden {} does not match its sidecar; it was edited without re-blessing.          Run with UPDATE_GOLDEN=1 if the change is intended.",
        path.display()
    );
    let _ = dir;
}

/// Minimal SHA-256 so the test needs no dependency.
fn sha256_hex(data: &[u8]) -> String {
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

#[test]
fn golden_hello_frame() {
    let dir = golden_dir();
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("hello.pgm");
    let actual = render_frame();

    if std::env::var("UPDATE_GOLDEN").is_ok() {
        fs::write(&path, &actual).unwrap();
        let sidecar = dir.join("hello.pgm.sha256");
        let out = std::process::Command::new("shasum")
            .arg("-a")
            .arg("256")
            .arg(&path)
            .output()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_string()
            })
            .unwrap_or_default();
        fs::write(
            &sidecar,
            format!("{}  {}\n", out, path.file_name().unwrap().to_string_lossy()),
        )
        .unwrap();
        println!("re-blessed {}", path.display());
        return;
    }

    verify_sidecar(&dir, &path);

    let expected = match fs::read(&path) {
        Ok(b) => b,
        Err(_) => {
            panic!(
                "missing golden {}; run with UPDATE_GOLDEN=1 to create",
                path.display()
            );
        }
    };

    let hdr = format!("P5\n{} {}\n255\n", 160, 80);
    let hdr_len = hdr.len();
    let mut diff = 0usize;
    let mut first: Option<(usize, usize, u8, u8)> = None;
    let n = expected.len().min(actual.len());
    for i in hdr_len..n {
        if expected[i] != actual[i] {
            diff += 1;
            if first.is_none() {
                let idx = i - hdr_len;
                let x = idx % 160;
                let y = idx / 160;
                first = Some((x, y, expected[i], actual[i]));
            }
        }
    }
    if diff > TOL_PIXELS {
        let (x, y, e, a) = first.unwrap();
        panic!(
            "golden frame drifted: {} differing pixels (tol {}); first diff at (x={},y={}) expected={} actual={}",
            diff, TOL_PIXELS, x, y, e, a
        );
    }
}
