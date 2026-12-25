//! Panels (GitHub issue 339), laid out by the look, painted by the tools'
//! painter (gp_look::paint) and kept in `scripts/web/page/panels.json` with
//! the draws, which the page's painter is held to in a real browser
//! (`scripts/web/page/panels.test.mjs`): the scratch game `words`' own theme,
//! its one picture at three sizes, a panel that repeats, near and far off
//! under a camera, and panels with no words (GitHub issue 362). After a change write the file again:
//! `GP_WRITE_PAINTERS=1 cargo test -p gp-look --test panels`.

use std::path::Path;

use gp_look::paint::{Pictures, draws};
use gp_present::art::{Art, ArtDraw, ArtRules, Painter, Src};
use gp_present::font::Font;
use gp_present::view::{Framed, Window};
use gp_present::words::{Align, Of, On, Said, Text};
use gp_present::{Draw, Present, Scene};
use gp_theme::pix::Rgba;
use serde_json::json;

const GREY: [u8; 4] = [90, 90, 90, 255];
const THEME: &str = "../gp-exts/scratch/words/themes/plate";
/// The picture that repeats: 12 game pixels each way at two to one, its
/// edges 4.
const ROPE: u32 = 24;

/// Every pixel its own colour, some of them clear in part.
fn rope() -> Rgba {
    let mut img = Rgba::new(ROPE, ROPE);
    for y in 0..ROPE {
        for x in 0..ROPE {
            let alpha = if (x + y) % 7 == 0 { 130 } else { 255 };
            let c = [x * 10, y * 10, 255 - (x * y) % 200, alpha];
            img.set(x, y, c.map(|v| v as u8));
        }
    }
    img
}

fn look(rules: &str) -> (Art, Present) {
    let present = Present {
        texts: ["score", "shout", "banner"]
            .map(|n| Text {
                name: n.into(),
                ..Text::default()
            })
            .into(),
        ..Present::default()
    };
    let rules = ArtRules::read(rules).unwrap();
    assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
    (Art::new(rules, &present).unwrap(), present)
}

fn framed(said: Vec<Said>, [w, h]: [u32; 2]) -> Framed {
    Framed {
        scene: Scene {
            level: Some(0),
            bodies: vec![None::<Draw>; 2],
            said,
            ..Scene::default()
        },
        window: Window {
            w,
            h,
            ..Window::default()
        },
        ..Framed::default()
    }
}

fn said(n: usize, words: &str, on: On, at: [i64; 2], align: Align) -> Said {
    Said {
        of: Of::Text(n),
        words: words.into(),
        on,
        at,
        wide: 0,
        align,
    }
}

#[test]
fn panels_are_painted_as_kept_for_the_page() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let theme = here.join(THEME);
    let font = std::fs::read(theme.join("fonts/LeagueSpartan-Bold.otf")).unwrap();
    let font = Font::read(&font).unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("art")).unwrap();
    std::fs::copy(
        theme.join("art/plate.png"),
        dir.path().join("art/plate.png"),
    )
    .unwrap();
    std::fs::write(dir.path().join("art/rope.png"), rope().png()).unwrap();

    let own = std::fs::read_to_string(theme.join("art.txt")).unwrap();
    let rope_rules = "gp-art 1\nscale 2\nlimit off\n#+ font plate a.otf\n\
        #+ font_licence plate OFL\n#+ type text plate 10 ffffff\n\
        #+ panel rope art/rope.png 12 12 4 4 4 4 repeat\n#+ panel_on text rope\n\
        #+ view perspective 48 4 60 40 0 less\n#+ track 0 0\n#+ place text:shout 0 y 0\n";
    // One of each fill with no words; the second is cut by the window.
    let plate_alone = "gp-art 1\nscale 4\nlimit off\n\
        #+ panel plate art/plate.png 24 24 8 8 8 8\n#+ panel_at plate 6 5 50 34\n";
    let rope_alone = "gp-art 1\nscale 2\nlimit off\n\
        #+ panel rope art/rope.png 12 12 4 4 4 4 repeat\n#+ panel_at rope 50 9 60 51\n";
    // The score's panel begins left of the window, so a corner is cut by it.
    let three = framed(
        vec![
            said(0, "7", On::Screen, [4, 20], Align::Left),
            said(1, "GOOD +100", On::Screen, [78, 24], Align::Center),
            said(2, "2 IN A ROW", On::Screen, [80, 62], Align::Center),
        ],
        [160, 80],
    );
    let two = framed(
        vec![
            said(1, "FAR", On::Body(0, [40, 90]), [44, 90], Align::Center),
            said(1, "NEAR", On::Body(1, [40, 45]), [44, 45], Align::Center),
        ],
        [96, 72],
    );
    let none = framed(Vec::new(), [96, 72]);
    let mut cases = Vec::new();
    for (name, rules, f, scales, count) in [
        ("plate", own.as_str(), &three, &[1u32, 3, 4][..], 27),
        ("rope", rope_rules, &two, &[1, 2, 3], 40),
        ("plate-alone", plate_alone, &none, &[1, 3, 4], 9),
        ("rope-alone", rope_alone, &none, &[1, 2, 3, 4], 40),
    ] {
        let (mut art, present) = look(rules);
        if !art.rules.typeface.fonts.is_empty() {
            art.set_font("plate", font.clone()).unwrap();
        }
        for &scale in scales {
            art.canvas = Some(scale);
            let [w, h] = [f.window.w, f.window.h];
            let list: Vec<ArtDraw> = Painter::new()
                .frame(&art, &present, f, h)
                .draws
                .into_iter()
                .filter(|d| matches!(d.src, Src::Part { .. }))
                .collect();
            assert!(list.len() >= count, "{name} {scale}: {}", list.len());
            let mut img = Rgba::new(w * scale, h * scale);
            for y in 0..img.height {
                for x in 0..img.width {
                    img.set(x, y, GREY);
                }
            }
            let mut pics = Pictures::new(dir.path());
            draws(
                &mut img,
                [0, 0],
                i64::from(scale),
                &list,
                &art,
                None,
                &mut pics,
            );
            if let Some(to) = std::env::var_os("GP_SHOW_PANELS") {
                let to = Path::new(&to).join(format!("{name}-{scale}.png"));
                std::fs::write(to, img.png()).unwrap();
            }
            let placed: Vec<_> = list
                .iter()
                .map(|d| {
                    let Src::Part { art, part, whole } = d.src else {
                        unreachable!()
                    };
                    json!([["part", art, part, whole], d.x, d.y, d.w, d.h])
                })
                .collect();
            cases.push(json!({
                "name": name, "scale": scale, "size": [w, h],
                "draws": placed, "rows": rows(&img),
            }));
        }
    }
    let r = rope();
    let bytes: Vec<u8> = (0..ROPE * ROPE)
        .flat_map(|i| r.get(i % ROPE, i / ROPE))
        .collect();
    let kept = json!({
        "note": "Written by crates/gp-look/tests/panels.rs",
        "ground": GREY, "cases": cases,
        "pictures": {
            "plate": {"file": "crates/gp-exts/scratch/words/themes/plate/art/plate.png"},
            "rope": {"size": [ROPE, ROPE], "rgba": hex(&bytes)},
        },
    });
    let text = kept.to_string().replace("},{\"draws\"", "},\n{\"draws\"") + "\n";
    let file = here.join("../../scripts/web/page/panels.json");
    if std::env::var_os("GP_WRITE_PAINTERS").is_some() {
        std::fs::write(&file, &text).unwrap();
    }
    assert!(
        std::fs::read_to_string(&file).is_ok_and(|t| t == text),
        "the tools' painter paints a panel another way than {} has it: write it again with GP_WRITE_PAINTERS=1, then run scripts/web/page/panels.test.mjs",
        file.display()
    );
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Each row's pixels, a colour and how many of it: `RRGGBB*N`, the `*N` left
/// out for one, or `=` for a row that is the one over it again.
fn rows(p: &Rgba) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut last = String::new();
    for y in 0..p.height {
        let mut row = Vec::new();
        let mut x = 0;
        while x < p.width {
            let c = p.get(x, y);
            let n = (x..p.width).take_while(|i| p.get(*i, y) == c).count();
            let color = hex(&c[..3]);
            row.push(if n > 1 { format!("{color}*{n}") } else { color });
            x += n as u32;
        }
        let row = row.join(" ");
        out.push(if row == last { "=".into() } else { row.clone() });
        last = row;
    }
    out
}
