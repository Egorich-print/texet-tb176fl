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

const TOL_PIXELS: usize = 16;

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
            .map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().next().unwrap_or("").to_string())
            .unwrap_or_default();
        fs::write(&sidecar, format!("{}  {}\n", out, path.file_name().unwrap().to_string_lossy())).unwrap();
        println!("re-blessed {}", path.display());
        return;
    }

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

