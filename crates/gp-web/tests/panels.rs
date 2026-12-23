//! Panels from one small picture (GitHub issue 339), on the scratch game
//! `words`: its theme `plate` draws the score, a run of hits and the shout
//! of a hit each on the same panel, as large as the words. The page's
//! module (this crate) gives the draws. No ROM.

use std::path::{Path, PathBuf};

use gp_interp::baseline::ModelBaseline;
use gp_interp::{Bundle, Interp, Lifted};
use gp_web::Preview;
use serde_json::Value;

/// Canvas pixels to a game pixel.
const K: i64 = 4;

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../gp-exts/scratch/words")
}

/// The scratch game as `gp-web-prep` makes it, with its theme.
fn game() -> Preview {
    let built = gp_assets::authored::Authored::load(&dir())
        .unwrap()
        .build()
        .unwrap();
    let map = gp_assets::AssetMap::parse(&built.map_text).unwrap();
    let (files, _) = gp_assets::lift(&built.image, &map, &built.map_text).unwrap();
    let out = tempfile::tempdir().unwrap();
    for f in &files {
        std::fs::write(out.path().join(&f.name), &f.bytes).unwrap();
    }
    let text = std::fs::read_to_string(dir().join("model.toml")).unwrap();
    let model = gp_model::Model::parse(&text).unwrap();
    let bundle = Bundle::new(&model, Lifted::read_dir(out.path(), &model).unwrap()).to_bytes();
    let interp = Interp::from_bundle(&Bundle::from_bytes(&bundle).unwrap()).unwrap();
    let art = gp_look::present::art(&model, interp.spec(), out.path()).unwrap();
    let mut p = Preview::load(&bundle).unwrap();
    p.load_present(&art.present_text()).unwrap();
    let theme = dir().join("themes/plate");
    let rules = std::fs::read_to_string(theme.join("art.txt")).unwrap();
    let said: Value = serde_json::from_str(&p.load_art(&rules).unwrap()).unwrap();
    assert_eq!(said["files"], serde_json::json!(["art/plate.png"]));
    let font = std::fs::read(theme.join("fonts/LeagueSpartan-Bold.otf")).unwrap();
    p.set_font("plate", &font).unwrap();
    p.set_canvas(K as u32);
    p
}

/// A part's place in the picture, in game pixels, and its box in canvas
/// pixels.
type Part = ([i64; 4], [i64; 4]);

/// The frame's panels, each with the letters drawn over it.
fn panels(p: &Preview) -> Vec<(Vec<Part>, String)> {
    let f: Value = serde_json::from_str(&p.art_frame().unwrap()).unwrap();
    let mut out: Vec<(Vec<Part>, String)> = Vec::new();
    for d in f["draws"].as_array().unwrap() {
        let n = |v: &Value| v.as_i64().unwrap();
        match d[0][0].as_str().unwrap() {
            "part" => {
                assert_eq!(d[0][3], serde_json::json!([24 * 1024, 24 * 1024]));
                if out.last().is_none_or(|(_, words)| !words.is_empty()) {
                    out.push((Vec::new(), String::new()));
                }
                let part = [0, 1, 2, 3].map(|i| n(&d[0][2][i]) / 1024);
                let to = [1, 2, 3, 4].map(|i| (n(&d[i]) * K).div_euclid(16));
                out.last_mut().unwrap().0.push((part, to));
            }
            "letter" => {
                let ch = char::from_u32(n(&d[0][2]) as u32).unwrap();
                out.last_mut().unwrap().1.push(ch);
            }
            _ => {}
        }
    }
    out
}

fn size(parts: &[Part]) -> [i64; 2] {
    [0, 1].map(|i| {
        let min = parts.iter().map(|p| p.1[i]).min().unwrap();
        parts.iter().map(|p| p.1[i] + p.1[i + 2]).max().unwrap() - min
    })
}

#[test]
fn one_picture_is_a_panel_at_three_sizes_and_grows_with_its_words() {
    let mut p = game();
    // The baseline's two presses, close to the mark and then early.
    let kept = ModelBaseline::load(&dir().join("baselines/main.toml")).unwrap();
    let mut seen = Vec::new();
    for (n, f) in kept.input().unwrap().frames.iter().enumerate() {
        p.step(f.pads[0], false).unwrap();
        if [100, 199].contains(&n) {
            seen.push(panels(&p));
        }
    }
    let words = |f: usize| seen[f].iter().map(|x| x.1.as_str()).collect::<Vec<_>>();
    assert_eq!(words(0), ["PERFECT+300", "SCORE000300"]);
    assert_eq!(words(1), ["GOOD+100", "SCORE000400", "2INAROW"]);
    for (parts, words) in seen.iter().flatten() {
        assert_eq!(parts.len(), 9, "{words}");
        for x in [0, 16] {
            for y in [0, 16] {
                let corner = parts.iter().find(|c| c.0 == [x, y, 8, 8]).unwrap();
                // Eight game pixels each way: one pixel of the picture to one.
                assert_eq!(corner.1[2..], [8 * K, 8 * K], "{words}");
            }
        }
    }
    // Three sizes on one frame, and the shout's as wide as what it says.
    let [good, score, row] = [0, 1, 2].map(|i| size(&seen[1][i].0));
    assert!(score != good && good != row && score != row);
    let perfect = size(&seen[0][0].0);
    assert!(perfect[0] > good[0] + 60, "{perfect:?} {good:?}");
    assert_eq!(perfect[1], good[1]);
}
