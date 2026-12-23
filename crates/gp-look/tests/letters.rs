//! Words in a theme's font (GitHub issue 335), placed by the look, painted
//! by the tools' painter (gp_look::paint) and kept in
//! `scripts/web/page/letters.json` with the draws and each letter's
//! picture, which the page's painter is held to in a real browser
//! (`scripts/web/page/letters.test.mjs`). The font is the scratch game
//! `words`' own. After a change write the file again:
//! `GP_WRITE_PAINTERS=1 cargo test -p gp-look --test letters`.

use std::collections::BTreeMap;
use std::path::Path;

use gp_look::paint::{Pictures, draws};
use gp_present::art::{Art, ArtRules, Painter, Src};
use gp_present::font::Font;
use gp_present::view::{Framed, Window};
use gp_present::words::{Align, Of, On, Said, Text};
use gp_present::{Draw, Picture, Present, Scene};
use gp_theme::pix::Rgba;
use serde_json::json;

/// The window, in game pixels.
const SIZE: [u32; 2] = [96, 48];
const GREY: [u8; 4] = [90, 90, 90, 255];
const FONT: &str = "../gp-exts/scratch/words/themes/plate/fonts/LeagueSpartan-Bold.otf";

fn look(font: &Font) -> (Art, Present) {
    let present = Present {
        pictures: vec![Picture {
            file: "note.png".into(),
            size: [8, 8],
        }],
        texts: ["score", "shout"]
            .map(|n| Text {
                name: n.into(),
                ..Text::default()
            })
            .into(),
        ..Present::default()
    };
    // The shouts stand on a camera's lane, each at its own scale.
    let rules = ArtRules::read(
        "gp-art 1\nscale 4\nlimit off\n#+ font round a.otf\n#+ font_licence round OFL\n\
         #+ type text:score round 10 ffffff\n#+ type text:shout round 12.5 ffb000 center\n\
         #+ view perspective 48 4 60 40 0 less\n#+ track 0 0\n\
         #+ place text:shout 0 y 0\n",
    )
    .unwrap();
    let mut art = Art::new(rules, &present).unwrap();
    art.set_font("round", font.clone()).unwrap();
    (art, present)
}

fn framed() -> Framed {
    let said = |n, words: &str, on, at| Said {
        of: Of::Text(n),
        words: words.into(),
        on,
        at,
        wide: 0,
        align: Align::Left,
    };
    let body = |i, y| said(1, "PERFECT +300", On::Body(i, [40, y]), [44, y]);
    Framed {
        scene: Scene {
            level: Some(0),
            bodies: vec![None::<Draw>; 2],
            // The score begins left of the window, so a letter is cut by it.
            said: vec![
                body(0, 90),
                body(1, 58),
                said(0, "AV 001234", On::Screen, [-3, 10]),
            ],
            ..Scene::default()
        },
        window: Window {
            w: SIZE[0],
            h: SIZE[1],
            ..Window::default()
        },
        ..Framed::default()
    }
}

#[test]
fn words_are_painted_as_kept_for_the_page() {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let font = Font::read(&std::fs::read(here.join(FONT)).unwrap()).unwrap();
    let (mut art, present) = look(&font);
    let mut cases = Vec::new();
    // A page draws a look at any scale up to its own; three does not divide
    // the sixteenths a draw is placed in.
    for scale in [1, 3u32] {
        art.canvas = Some(scale);
        let frame = Painter::new().frame(&art, &present, &framed(), SIZE[1]);
        let list: Vec<_> = frame
            .draws
            .into_iter()
            .filter(|d| matches!(d.src, Src::Letter { .. }))
            .collect();
        assert!(list.len() >= 20, "{}", list.len());
        let mut img = Rgba::new(SIZE[0] * scale, SIZE[1] * scale);
        for y in 0..img.height {
            for x in 0..img.width {
                img.set(x, y, GREY);
            }
        }
        let mut pics = Pictures::new(here);
        let k = i64::from(scale);
        draws(&mut img, [0, 0], k, &list, &art, None, &mut pics);
        let mut letters = BTreeMap::new();
        let placed: Vec<_> = list
            .iter()
            .map(|d| {
                let Src::Letter {
                    font: f,
                    ch,
                    size,
                    color,
                } = d.src
                else {
                    unreachable!()
                };
                // The bytes the module gives the page for it (gp_letter).
                letters
                    .entry(format!("{}:{size}", ch as u32))
                    .or_insert_with(|| {
                        let l = font.letter(ch, size);
                        let head = [l.w, l.h].map(u32::to_le_bytes).concat();
                        hex(&[head, l.cover].concat())
                    });
                json!([["letter", f, ch as u32, size, color], d.x, d.y, d.w, d.h])
            })
            .collect();
        cases.push(json!({
            "scale": scale, "draws": placed, "letters": letters, "rows": rows(&img),
        }));
    }
    let kept = json!({
        "note": "Written by crates/gp-look/tests/letters.rs",
        "size": SIZE, "ground": GREY, "cases": cases,
    });
    let text = kept.to_string().replace("},{\"draws\"", "},\n{\"draws\"") + "\n";
    let file = here.join("../../scripts/web/page/letters.json");
    if std::env::var_os("GP_WRITE_PAINTERS").is_some() {
        std::fs::write(&file, &text).unwrap();
    }
    assert!(
        std::fs::read_to_string(&file).is_ok_and(|t| t == text),
        "the tools' painter writes words another way than {} has it: write it again with GP_WRITE_PAINTERS=1, then run scripts/web/page/letters.test.mjs",
        file.display()
    );
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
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
                out += &hex(&c[..3]);
            }
            out
        })
        .collect()
}
