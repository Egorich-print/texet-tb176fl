//! Dumps the interface model as JSON.
//!
//! The desktop companion falls back to this file when the native Tauri shell
//! is not there, so the mock cannot drift away from the model the firmware
//! uses. Regenerate it after changing the model:
//!
//! ```text
//! cargo run -p texet-ui-model --bin dump-layout \
//!     > apps/desktop-companion/src/lib/ui-layout.mock.json
//! ```

use texet_ui_model::{Screen, panel_layout};

fn main() {
    let mut out = String::from("[\n");
    for (index, screen) in Screen::ALL.iter().enumerate() {
        let layout = panel_layout(*screen);
        out.push_str("\t{\n");
        out.push_str(&format!("\t\t\"screen\": \"{}\",\n", layout.screen.title()));
        out.push_str(&format!("\t\t\"width\": {},\n", layout.dims.width));
        out.push_str(&format!("\t\t\"height\": {},\n", layout.dims.height));
        out.push_str("\t\t\"panels\": [\n");
        for (p, placement) in layout.panels.iter().enumerate() {
            out.push_str("\t\t\t{\n");
            out.push_str(&format!("\t\t\t\t\"panel\": \"{:?}\",\n", placement.panel));
            out.push_str(&format!("\t\t\t\t\"x\": {},\n", placement.rect.x));
            out.push_str(&format!("\t\t\t\t\"y\": {},\n", placement.rect.y));
            out.push_str(&format!("\t\t\t\t\"w\": {},\n", placement.rect.width));
            out.push_str(&format!("\t\t\t\t\"h\": {},\n", placement.rect.height));
            out.push_str(&format!("\t\t\t\t\"zone\": \"{:?}\",\n", placement.zone));
            out.push_str(&format!("\t\t\t\t\"touchable\": {}\n", placement.touchable));
            out.push_str("\t\t\t}");
            if p + 1 < layout.panels.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("\t\t]\n");
        out.push_str("\t}");
        if index + 1 < Screen::ALL.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("]\n");
    print!("{out}");
}
