//! Particles (GitHub issue 337) painted by the tools' painter
//! (gp_look::paint) and kept in `scripts/web/page/particles.json` with
//! their draws, which the page's painter is held to in a real browser
//! (`scripts/web/page/particles.test.mjs`): the four styles of a theme's
//! `particles` effect, a burst where the game has it and the same burst far
//! off under a camera, its specks smaller than a pixel. After a change
//! write the file again:
//! `GP_WRITE_PAINTERS=1 cargo test -p gp-look --test particles`.

use std::path::Path;

use gp_look::paint::{Pictures, draws};
use gp_present::art::{Art, ArtDraw, ArtRules, Painter, Src};
use gp_present::particles::{Burst, Style, Styled};
use gp_present::view::{Framed, Window};
use gp_present::{Draw, Effect, Picture, Present, Scene};
use gp_theme::pix::Rgba;
use serde_json::json;

/// The window, in game pixels.
const SIZE: [u32; 2] = [96, 64];
const GREY: [u8; 4] = [90, 90, 90, 255];

fn styles() -> Vec<ArtDraw> {
    let around = [[40, 24, 16, 16]];
    let over = [[0, 0, i64::from(SIZE[0]), i64::from(SIZE[1])]];
    Style::ALL
        .iter()
        .flat_map(|&style| {
            let follows = matches!(style, Style::Fireflies | Style::Sparks);
            Styled {
                style,
                color: [255, 214, 90],
                count: 12,
                seed: 7,
            }
            .draws(100, if follows { &around } else { &over }, follows)
        })
        .collect()
}

/// A burst 12 frames old at a body 0 or 240 pixels along the floor, by a
/// look with a camera when `far` is given.
fn burst(far: Option<i64>) -> (Art, Vec<ArtDraw>) {
    let present = Present {
        pictures: vec![Picture {
            file: "hero.png".into(),
            size: [16, 16],
        }],
        effects: vec![Effect {
            emitter: Some("puff".into()),
            ..Effect::default()
        }],
        ..Present::default()
    };
    let view = "#+ view perspective 48 10 60 30 -60 less\n#+ track 0 0\n#+ place hero.png 0 x 0\n";
    let rules = ArtRules::read(&format!(
        "gp-art 1\nscale 4\nlimit off\n{}#+ emitter puff 32 16 24 128 512 0 360 16 12 3 2 2 color=60d0ff\n",
        if far.is_some() { view } else { "" }
    ))
    .unwrap();
    assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
    let art = Art::new(rules, &present).unwrap();
    let x = far.unwrap_or(40);
    let scene = |age| Scene {
        level: Some(0),
        bodies: vec![Some(Draw {
            pic: 0,
            x,
            y: 24,
            flip_x: false,
            flip_y: false,
        })],
        bursts: vec![Burst {
            frame: 9,
            age,
            at: [x + 8, 32],
            entity: Some(0),
            ..Burst::default()
        }],
        ..Scene::default()
    };
    let mut painter = Painter::new();
    let (no, none) = (
        |_: &str, _: &str, _: i64| false,
        |_: usize, _: &str| None::<i64>,
    );
    for age in 0..=12 {
        painter.step_by(&art, &present, &scene(age), &no, &none);
    }
    let framed = Framed {
        scene: scene(12),
        window: Window {
            w: SIZE[0],
            h: SIZE[1],
            ..Window::default()
        },
        ..Framed::default()
    };
    let list = painter.frame(&art, &present, &framed, SIZE[1]).draws;
    let list = list
        .into_iter()
        .filter(|d| matches!(d.src, Src::Fill(_)))
        .collect();
    (art, list)
}

#[test]
fn particles_are_painted_as_kept_for_the_page() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let (art, near) = burst(None);
    let far = burst(Some(240)).1;
    assert!(near.len() == 32 && far.len() == 32);
    // Specks: a fifth of the two pixels they are where the game has them.
    assert!(far.iter().all(|d| d.w < 8), "{:?}", far[0]);
    let mut cases = Vec::new();
    for (name, list) in [("styles", styles()), ("burst", near), ("far burst", far)] {
        // Three does not divide the sixteenths a draw is placed in.
        for scale in [1, 3u32] {
            let mut img = Rgba::new(SIZE[0] * scale, SIZE[1] * scale);
            for y in 0..img.height {
                for x in 0..img.width {
                    img.set(x, y, GREY);
                }
            }
            let mut pics = Pictures::new(here);
            draws(&mut img, [0, 0], scale.into(), &list, &art, None, &mut pics);
            let placed: Vec<_> = list
                .iter()
                .map(|d| {
                    let Src::Fill(c) = d.src else { unreachable!() };
                    json!([["fill", c], d.x, d.y, d.w, d.h, false, false, d.alpha])
                })
                .collect();
            cases.push(json!({
                "name": name, "scale": scale, "draws": placed, "rows": rows(&img),
            }));
        }
    }
    let kept = json!({
        "note": "Written by crates/gp-look/tests/particles.rs",
        "size": SIZE, "ground": GREY, "cases": cases,
    });
    let text = kept.to_string().replace("},{\"draws\"", "},\n{\"draws\"") + "\n";
    let file = here.join("../../scripts/web/page/particles.json");
    if std::env::var_os("GP_WRITE_PAINTERS").is_some() {
        std::fs::write(&file, &text).unwrap();
    }
    assert!(
        std::fs::read_to_string(&file).is_ok_and(|t| t == text),
        "the tools' painter paints particles another way than {} has it: write it again with GP_WRITE_PAINTERS=1, then run scripts/web/page/particles.test.mjs",
        file.display()
    );
}

/// Each row's pixels that aren't the ground: `X:RRGGBB...`, one run a word.
fn rows(p: &Rgba) -> Vec<String> {
    (0..p.height)
        .map(|y| {
            let mut out = String::new();
            let mut run = false;
            for x in 0..p.width {
                let c = p.get(x, y);
                if c == GREY {
                    run = false;
                    continue;
                }
                if !run {
                    out += &format!("{}{x}:", if out.is_empty() { "" } else { " " });
                }
                run = true;
                out += &format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
            }
            out
        })
        .collect()
}
