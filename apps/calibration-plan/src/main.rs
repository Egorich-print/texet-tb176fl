//! Dumps the calibration pattern's **plan** as JSON.
//!
//! # What it is for
//!
//! The residual image is measured by **photographing the panel's glass**
//! after a known sequence of refreshes (`research/simulator/RESIDUAL-EXPERIMENT.md`).
//! The photograph is read against this file: where the patches are, what tone
//! each of them carries in each stage, which patches are the **reference**
//! and which ones are **measured**.
//!
//! # Why it is a tool and not a file
//!
//! The pattern's geometry and tones live in **one** place —
//! `texet_eink_core::pattern` — and the device draws them from there. A
//! hand-written copy of the layout would be a second source of truth, and it
//! would drift: the photograph would be read against a picture that the
//! device never drew. So the plan is **generated** from the same code the
//! device used.
//!
//! # Usage
//!
//! ```text
//! cargo run -p calibration-plan > /tmp/calibration-plan.json
//! scripts/residue-from-photo.py --plan /tmp/calibration-plan.json \
//!     --stage differential --photo /tmp/glass.png
//! ```

use texet_common::Dimensions;
use texet_eink_core::pattern::{Calibration, Role};
use texet_eink_core::{RefreshIntent, RefreshMode};

fn main() {
    // The panel's own geometry: 600×800, portrait (`E-209`).
    let dims = Dimensions::new(600, 800);
    let pattern = Calibration::new(dims);

    let mut out = String::new();
    out.push_str("{\n");
    out.push_str("\t\"schema\": \"texet.calibration-plan/1\",\n");
    out.push_str("\t\"panel\": { \"width\": 600, \"height\": 800 },\n");

    // --- the patches ----------------------------------------------------------
    out.push_str("\t\"patches\": [\n");
    for (index, patch) in pattern.patches().iter().enumerate() {
        out.push_str("\t\t{\n");
        out.push_str(&format!("\t\t\t\"index\": {index},\n"));
        out.push_str(&format!(
            "\t\t\t\"role\": \"{}\",\n",
            match patch.role {
                Role::Clean => "clean",
                Role::Residual => "residual",
            }
        ));
        out.push_str(&format!("\t\t\t\"x\": {},\n", patch.rect.x));
        out.push_str(&format!("\t\t\t\"y\": {},\n", patch.rect.y));
        out.push_str(&format!("\t\t\t\"w\": {},\n", patch.rect.width));
        out.push_str(&format!("\t\t\t\"h\": {}\n", patch.rect.height));
        out.push_str("\t\t}");
        if index + 1 < pattern.patches().len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("\t],\n");

    // --- the stages ------------------------------------------------------------
    out.push_str("\t\"stages\": [\n");
    let stages = pattern.stages();
    for (index, stage) in stages.iter().enumerate() {
        // The reference: the patches this stage did **not** measure. Their
        // tone is known, and the drive did not move them — so they are what
        // the photograph is calibrated against.
        let measured: Vec<usize> = stage.measures().iter().map(|m| m.patch).collect();
        let reference: Vec<usize> = (0..pattern.patches().len())
            .filter(|patch| !measured.contains(patch))
            .collect();

        out.push_str("\t\t{\n");
        out.push_str(&format!("\t\t\t\"name\": \"{}\",\n", stage.name));
        out.push_str(&format!(
            "\t\t\t\"intent\": \"{}\",\n",
            match stage.intent {
                RefreshIntent::Full => "full",
                RefreshIntent::Interactive => "interactive",
                RefreshIntent::Fast => "fast",
                RefreshIntent::Quality => "quality",
            }
        ));
        out.push_str(&format!(
            "\t\t\t\"expect\": \"{}\",\n",
            match stage.expect {
                RefreshMode::Full => "full",
                RefreshMode::Partial => "partial",
                RefreshMode::FastMono => "fast_mono",
            }
        ));
        out.push_str(&format!(
            "\t\t\t\"photo\": {},\n",
            match stage.photo {
                Some(photo) => format!("\"{photo}\""),
                None => "null".to_string(),
            }
        ));
        // The tone every patch carries in this stage.
        out.push_str("\t\t\t\"tones\": [");
        for (patch, _) in pattern.patches().iter().enumerate() {
            if patch > 0 {
                out.push(',');
            }
            out.push_str(&format!("{}", stage.tone(patch).unwrap_or(0)));
        }
        out.push_str("],\n");
        // The patches the photograph is calibrated against.
        out.push_str("\t\t\t\"reference\": [");
        for (index, patch) in reference.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(&format!("{patch}"));
        }
        out.push_str("],\n");
        // What the stage measures: the patch, the tone it was in, and the tone
        // it was asked for.
        out.push_str("\t\t\t\"measure\": [");
        for (index, measurement) in stage.measures().iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(&format!(
                "{{\"patch\":{},\"old\":{},\"target\":{}}}",
                measurement.patch, measurement.old, measurement.target
            ));
        }
        out.push_str("]\n");
        out.push_str("\t\t}");
        if index + 1 < stages.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("\t]\n");
    out.push_str("}\n");
    print!("{out}");
}
