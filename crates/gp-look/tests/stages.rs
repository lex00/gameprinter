//! A room built from pieces in several shades (GitHub issue 346), painted by
//! the tools' painter (gp_look::paint, `stage`) and kept in
//! `scripts/web/page/stages.json` with its draws, which the page's painter
//! is held to in a real browser (`scripts/web/page/stages.test.mjs`). The
//! piece is made up here. After a change of the painter write the file
//! again: `GP_WRITE_PAINTERS=1 cargo test -p gp-look --test stages`.

use std::collections::BTreeMap;
use std::path::Path;

use gp_look::paint::stage;
use gp_present::art::stage::{Stage, StageDraw, StageSrc};
use gp_theme::pix::Rgba;
use serde_json::json;

/// A piece whose every pixel is its own colour, one row of it clear in part.
fn piece() -> Rgba {
    let mut p = Rgba::new(16, 8);
    for y in 0..8 {
        for x in 0..16 {
            let alpha = if y == 5 { 130 } else { 255 };
            p.set(x, y, [(x * 17) as u8, (y * 36) as u8, 250, alpha]);
        }
    }
    p
}

#[test]
fn a_shaded_room_is_painted_as_kept_for_the_page() {
    let draw = |k: i64, shade| StageDraw {
        src: StageSrc::Piece(0),
        part: [0, 1000],
        x: (k % 3) * 20 + 2,
        y: (k / 3) * 12 + 2,
        w: 16,
        h: 8,
        flip_x: k % 2 == 1,
        shade,
        clip: None,
    };
    let mut draws: Vec<_> = (0..)
        .zip([1000, 1060, 930, 1040, 960, 500, 1500, 0])
        .map(|(k, shade)| draw(k, shade))
        .collect();
    // Its right half alone, cut.
    let mut half = draw(8, 700);
    half.part = [500, 500];
    half.w = 8;
    half.clip = Some([half.x, half.y, 6, 7]);
    draws.push(half);
    let st = Stage {
        size: [32, 20],
        scale: 2,
        backdrop: [[90, 90, 90]; 2],
        draws,
        ..Stage::default()
    };
    let img = stage(&st, &BTreeMap::from([(0, piece())]));
    let hex = |p: &Rgba, n: usize| -> String {
        p.pixels
            .iter()
            .flat_map(|c| &c[..n])
            .map(|v| format!("{v:02x}"))
            .collect()
    };
    let list: Vec<_> = st
        .draws
        .iter()
        .map(|d| {
            json!([
                ["piece", 0],
                d.part,
                d.x,
                d.y,
                d.w,
                d.h,
                d.flip_x,
                d.shade,
                d.clip
            ])
        })
        .collect();
    let text = json!({
        "note": "Written by crates/gp-look/tests/stages.rs",
        "stage": {"size": st.size, "scale": st.scale, "backdrop": st.backdrop, "draws": list},
        "piece": {"size": [16, 8], "rgba": hex(&piece(), 4)},
        "pixels": hex(&img, 3),
    })
    .to_string()
        + "\n";
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/web/page/stages.json");
    if std::env::var_os("GP_WRITE_PAINTERS").is_some() {
        std::fs::write(&file, &text).unwrap();
    }
    assert!(
        std::fs::read_to_string(&file).is_ok_and(|t| t == text),
        "the tools' painter paints a shaded room another way than {} has it: write it again with GP_WRITE_PAINTERS=1, then run scripts/web/page/stages.test.mjs",
        file.display()
    );
}
