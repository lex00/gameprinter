//! A far layer (GitHub issue 338) painted by the tools' painter
//! (gp_look::paint) and kept in `scripts/web/page/far-layers.json` with its
//! draws, which the page's painter is held to in a real browser
//! (`scripts/web/page/far-layers.test.mjs`): its copies edge against edge at
//! three places of the camera, and a changed cell it shows in. After a
//! change write the file again:
//! `GP_WRITE_PAINTERS=1 cargo test -p gp-look --test far_layers`.

use std::path::Path;

use gp_look::paint::{Pictures, draws};
use gp_present::art::{Art, ArtDraw, ArtRules, Painter, Src};
use gp_present::view::{Framed, Window};
use gp_present::{CellLook, Draw, LevelLook, Picture, Present, Scene};
use gp_theme::pix::Rgba;
use serde_json::{Value, json};

/// The window, and the layer's picture, in game pixels.
const SIZE: [u32; 2] = [48, 28];
const SIDE: [u32; 2] = [24, 16];
const GREY: [u8; 4] = [90, 90, 90, 255];

/// A made-up picture, no two of its columns or rows alike, some of it clear
/// and some half so, `scale` pixels to a game pixel.
fn hills(scale: u32) -> Rgba {
    let mut img = Rgba::new(SIDE[0] * scale, SIDE[1] * scale);
    for y in 0..img.height {
        for x in 0..img.width {
            let a = match (x + y) % 7 {
                0 => 0,
                1 => 128,
                _ => 255,
            };
            img.set(x, y, [(x * 3) as u8, (y * 5) as u8, 200, a]);
        }
    }
    img
}

/// The frame's draws that are the layer's or its cell's, the window's left
/// edge at `camera`.
fn frame(camera: i64) -> (Art, Vec<ArtDraw>) {
    let pic = |f: &str, w, h| Picture {
        file: f.into(),
        size: [w, h],
    };
    let present = Present {
        pictures: vec![pic("level.png", 512, 40), pic("sky.png", 16, 16)],
        levels: vec![LevelLook {
            cells: Some(CellLook {
                kinds: vec![(gp_sim::spec::Tile::Empty as u8, 1, 1)],
                ..CellLook::default()
            }),
            ..LevelLook::default()
        }],
        ..Present::default()
    };
    let rules = ArtRules::read(&format!(
        "gp-art 1\nscale 3\n#+ far_layer - hills hills.png {} {} 5 9 512 1024 along behind\n",
        SIDE[0], SIDE[1]
    ))
    .unwrap();
    assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
    let art = Art::new(rules, &present).unwrap();
    let framed = Framed {
        scene: Scene {
            clear: [20, 40, 60],
            level: Some(0),
            cells: vec![Draw {
                pic: 1,
                x: camera + 13,
                y: 12,
                flip_x: false,
                flip_y: false,
            }],
            ..Scene::default()
        },
        window: Window {
            x: camera,
            w: SIZE[0],
            h: SIZE[1],
            ..Window::default()
        },
        ..Framed::default()
    };
    let list = Painter::new()
        .frame(&art, &present, &framed, SIZE[1])
        .draws
        .into_iter()
        .filter(|d| !matches!(d.src, Src::Own(_)))
        .collect();
    (art, list)
}

#[test]
fn far_layers_are_painted_as_kept_for_the_page() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut sets = Vec::new();
    for scale in [1, 3u32] {
        let dir = tempfile::tempdir().unwrap();
        let own = hills(scale);
        std::fs::write(dir.path().join("hills.png"), own.png()).unwrap();
        let cameras: &[i64] = if scale == 1 { &[0, 37, 200] } else { &[37] };
        let cases: Vec<Value> = cameras
            .iter()
            .map(|&camera| {
                let (art, list) = frame(camera);
                let mut img = Rgba::new(SIZE[0] * scale, SIZE[1] * scale);
                img.pixels.fill(GREY);
                let mut pics = Pictures::new(dir.path());
                draws(&mut img, [0, 0], scale.into(), &list, &art, None, &mut pics);
                let placed: Vec<Value> = list
                    .iter()
                    .map(|d| {
                        let src = match d.src {
                            Src::Art(n) => json!(["art", n]),
                            Src::Fill(c) => json!(["fill", c]),
                            _ => unreachable!(),
                        };
                        json!([
                            src, d.x, d.y, d.w, d.h, false, false, d.alpha, d.cut, d.clip
                        ])
                    })
                    .collect();
                assert!(list.len() >= 5, "{camera}: {}", list.len());
                json!({"camera": camera, "draws": placed, "rows": rows(&img, 3)})
            })
            .collect();
        sets.push(json!({
            "scale": scale, "picture": rows(&own, 4), "cases": cases,
        }));
    }
    let kept = json!({
        "note": "Written by crates/gp-look/tests/far_layers.rs",
        "size": SIZE, "side": SIDE, "ground": GREY, "sets": sets,
    });
    let text = kept.to_string().replace("},{\"", "},\n{\"") + "\n";
    let file = here.join("../../scripts/web/page/far-layers.json");
    if std::env::var_os("GP_WRITE_PAINTERS").is_some() {
        std::fs::write(&file, &text).unwrap();
    }
    assert!(
        std::fs::read_to_string(&file).is_ok_and(|t| t == text),
        "the tools' painter paints a far layer another way than {} has it: write it again with GP_WRITE_PAINTERS=1, then run scripts/web/page/far-layers.test.mjs",
        file.display()
    );
}

/// Each row's pixels in hex, `of` numbers a pixel.
fn rows(p: &Rgba, of: usize) -> Vec<String> {
    p.pixels
        .chunks(p.width as usize)
        .map(|r| {
            r.iter()
                .flat_map(|c| &c[..of])
                .map(|v| format!("{v:02x}"))
                .collect()
        })
        .collect()
}
