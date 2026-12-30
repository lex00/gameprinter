//! One sprite scaled and turned, painted by the tools' painter
//! (gp_look::paint) and kept in `scripts/web/page/painters.json`, which
//! the page's painter is held to in a real browser
//! (`scripts/web/page/painters.test.mjs`; GitHub issue 321). The sprite is
//! made up here. The file also names how far apart each game of the
//! checkout lets the two painters be, from its contract (`[painters]` in
//! `fidelity.toml`; GitHub issue 328), and the page's test holds the
//! painters to every one. A last set is a theme's lossy WebP, which each
//! painter reads with its own decoder (GitHub issue 379). After a change of the painter write the file again:
//! `GP_WRITE_PAINTERS=1 cargo test -p gp-look --test painters`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use gp_look::paint::{Pictures, draws};
use gp_present::art::{ART_SUB, Art, ArtDraw, ArtRules, Of, Painter, Src};
use gp_present::place::{IDENTITY, ONE, about};
use gp_present::view::{Framed, Window};
use gp_present::{Picture, Present, Scene};
use gp_theme::pix::Rgba;

/// The window, in game pixels a side, and the sprite's box in it.
const SIDE: i64 = 40;
const BOX: [i64; 4] = [12, 12, 16, 16];
const GREY: [u8; 4] = [90, 90, 90, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

/// What a case is painted over. A turned sprite and a radial view's pieces
/// are over white: a box's turned edge is where the two painters were an
/// eighth of a pixel's cover apart, and the sprite's dark edge shows that
/// most there (21 and 23 of 255, where grey showed 14 and 7; GitHub issue
/// 405). The rest are over grey, where the sprite's light foot shows.
fn ground(name: &str) -> [u8; 4] {
    if name.starts_with("turn") || name == "radial" {
        WHITE
    } else {
        GREY
    }
}

/// A made-up sprite of `n` pixels a side: a disc with a dark edge, two
/// colours a side, a light bar and a corner of single-pixel checks. No
/// two of its quarters are alike, so a wrong turn or flip shows. It stands
/// on a light foot that goes to the picture's bottom edge, so how much of a
/// pixel a box's edge covers shows (GitHub issue 402).
fn sprite(n: u32) -> Rgba {
    let mut p = Rgba::new(n, n);
    let c = f64::from(n) / 2.0;
    for y in 0..n {
        for x in 0..n {
            let (dx, dy) = (f64::from(x) + 0.5 - c, f64::from(y) + 0.5 - c);
            let r = dx.hypot(dy) / c;
            let colour = if r > 0.85 && dy > 0.0 && dx.abs() < c / 4.0 {
                [240, 240, 240, 255]
            } else if r > 1.0 {
                [0, 0, 0, 0]
            } else if r > 0.85 {
                [20, 16, 40, 255]
            } else if dx < 0.0 && dy < 0.0 && (x + y) % 2 == 0 {
                [250, 240, 200, 255]
            } else if dy.abs() < c / 8.0 {
                [240, 220, 60, 255]
            } else if dx < 0.0 {
                [200, 50, 60, 255]
            } else {
                [40, 90, 210, 255]
            };
            p.set(x, y, colour);
        }
    }
    p
}

/// The transforms measured, by name: four scales about the box's foot
/// ([`gp_present::place::about`]), which stays on its row (about the middle
/// each is the same picture a whole number of pixels higher or lower, so
/// those are not kept; GitHub issue 404), three turns about its middle, and
/// two scales that leave its foot between two pixels.
fn cases() -> Vec<(String, [i64; 6])> {
    let mut out = Vec::new();
    for (n, s) in [("1/4", 256), ("1/2", 512), ("3/4", 768), ("3/2", 1536)] {
        let t = about([s, 0, 0, s, 0, 0], [0, BOX[3] * ART_SUB / 2]);
        out.push((format!("foot {n}"), t));
    }
    for (deg, cos, sin) in [(15, 989, 265), (45, 724, 724), (90, 0, ONE)] {
        out.push((format!("turn {deg}"), [cos, sin, -sin, cos, 0, 0]));
    }
    // A little larger and moved, as a view has a body that comes nearer: the
    // foot's edge is between two pixels, three eighths past a pixel's top at
    // one scale or the other (GitHub issue 402).
    for (s, down) in [(1054, -6), (1064, -8)] {
        out.push((format!("upright {s}"), [s, 0, 0, s, 0, down]));
    }
    out
}

/// The last row of game pixels the sprite is painted on.
fn foot(img: &Rgba, scale: i64) -> i64 {
    let last = (0..img.height)
        .rev()
        .find(|&y| (0..img.width).any(|x| img.get(x, y) != GREY))
        .unwrap();
    i64::from(last) / scale
}

/// The sprite's draw in its box under `t`.
fn one(t: [i64; 6]) -> ArtDraw {
    let [x, y, w, h] = BOX.map(|v| v * ART_SUB);
    ArtDraw {
        src: Src::Art(0),
        x,
        y,
        w,
        h,
        flip_x: false,
        flip_y: false,
        alpha: 255,
        cut: Vec::new(),
        clip: None,
        transform: Some(t),
        white: 0,
        lines: Vec::new(),
        slants: Vec::new(),
        of: Of::Other,
        by: None,
    }
}

/// The art draws of a frame with six bodies on two lanes of a camera's
/// view (GitHub issue 311): each at its own distance and scale, between
/// pixels, one of them at its own size.
fn camera(art: &Art, present: &Present) -> Vec<ArtDraw> {
    let bodies = [(4, 0), (9, 1), (16, 0), (24, 1), (41, 0), (77, 1)];
    let draws = frame(art, present, &bodies);
    assert_eq!(draws.len(), bodies.len());
    draws
}

/// The art draws of a frame with these bodies.
fn frame(art: &Art, present: &Present, bodies: &[(i64, i64)]) -> Vec<ArtDraw> {
    let framed = Framed {
        scene: Scene {
            level: Some(1),
            bodies: bodies
                .iter()
                .map(|&(x, y)| {
                    Some(gp_present::Draw {
                        pic: 0,
                        x,
                        y,
                        flip_x: false,
                        flip_y: false,
                    })
                })
                .collect(),
            ..Scene::default()
        },
        window: Window {
            x: 0,
            y: 0,
            w: SIDE as u32,
            h: SIDE as u32,
            ..Window::default()
        },
        ..Framed::default()
    };
    let f = Painter::new().frame(art, present, &framed, SIDE as u32);
    f.draws
        .into_iter()
        .filter(|d| matches!(d.src, Src::Art(_)))
        .collect()
}

/// The art draws of a frame in a radial view (GitHub issue 342): two pieces
/// that stand on a line, one turned with its lane and one upright, each cut
/// for the bodies before and behind it.
fn radial(present: &Present, scale: i64) -> Vec<ArtDraw> {
    let rules = ArtRules::read(&format!(
        "gp-art 1\nscale {scale}\npic s s.png 16 16 0 0\n\
         #+ view radial 20 20 0 1024 1024 0 -1024 360\n#+ ray 0 0\n#+ ray 1 70\n#+ ray 2 200\n\
         #+ place s band:y:0:1:0,1,2 x 0\n\
         #+ piece - bar s.png 16 16 -8 0 1 -4 under\n#+ piece_turned - bar\n\
         #+ piece_base - bar 8 0 8 16 0\n\
         #+ piece - rail s.png 16 16 -12 -10 0 6 under\n#+ piece_base - rail 0 10 16 16 6\n"
    ))
    .unwrap();
    assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
    let art = Art::new(rules, present).unwrap();
    let list = frame(&art, present, &[(10, 0), (9, 1), (3, 2)]);
    let cut = |turned: bool| {
        list.iter()
            .filter(|d| d.clip.is_some() && d.transform.is_some() == turned)
            .count()
    };
    assert!(cut(true) > 1 && cut(false) > 1, "{list:?}");
    // The pieces alone, over the flat ground the turns are measured on.
    list.into_iter().filter(|d| d.clip.is_some()).collect()
}

fn painted(dir: &Path, art: &Art, scale: i64, list: &[ArtDraw], ground: [u8; 4]) -> Rgba {
    let side = (SIDE * scale) as u32;
    let mut img = Rgba::new(side, side);
    img.pixels.fill(ground);
    draws(
        &mut img,
        [0, 0],
        scale,
        list,
        art,
        None,
        &mut Pictures::new(dir),
    );
    img
}

/// A picture's rows as runs, `COUNT*COLOUR`, a colour its place in
/// `colours`.
fn rows(p: &Rgba, colours: &mut Vec<[u8; 4]>) -> String {
    let mut out = String::new();
    for y in 0..p.height {
        let mut row: Vec<(usize, u32)> = Vec::new();
        for x in 0..p.width {
            let c = p.get(x, y);
            let k = colours.iter().position(|o| *o == c).unwrap_or_else(|| {
                colours.push(c);
                colours.len() - 1
            });
            match row.last_mut() {
                Some((last, n)) if *last == k => *n += 1,
                _ => row.push((k, 1)),
            }
        }
        let words: Vec<String> = row.iter().map(|(k, n)| format!("{n}*{k}")).collect();
        let _ = write!(
            out,
            "{}\"{}\"",
            if y == 0 { "" } else { ",\n" },
            words.join(" ")
        );
    }
    out
}

/// What each game of the checkout with a contract holds the painters to:
/// its folder's name, the most a pixel may be apart and the mean.
fn held() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for games in ["templates", "crates/gp-exts/scratch"] {
        for e in std::fs::read_dir(root.join(games)).unwrap() {
            let dir = e.unwrap().path();
            let Ok(text) = std::fs::read_to_string(dir.join(gp_contract::CONTRACT_FILE)) else {
                continue;
            };
            let p = gp_contract::Contract::parse(&text)
                .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
                .painters();
            let name = dir.file_name().unwrap().to_string_lossy().into_owned();
            out.push(format!("[\"{name}\", {}, {}]", p.most, p.mean));
        }
    }
    out.sort();
    out.join(", ")
}

/// The set of a theme's lossy WebP (GitHub issue 379): a made-up figure
/// with a soft edge and a grain, as a photo has, kept as `photo.webp.hex` at
/// its box times the scale. Each painter reads the file with its own
/// decoder, so the two are held to one picture of it.
fn lossy() -> String {
    const SCALE: i64 = 2;
    // The file as hex, for the repo keeps no binary file.
    let hex: String = include_str!("photo.webp.hex").split_whitespace().collect();
    let bytes: Vec<u8> = (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
        .collect();
    assert!(Rgba::is_lossy(&bytes));
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("s.webp"), bytes).unwrap();
    let present = Present {
        pictures: vec![Picture {
            file: "s".into(),
            size: [16, 16],
        }],
        ..Present::default()
    };
    let rules = ArtRules::read(&format!(
        "gp-art 1\nscale {SCALE}\npic s s.webp 16 16 0 0\n"
    ));
    let art = Art::new(rules.unwrap(), &present).unwrap();
    let list = [one(IDENTITY)];
    let img = painted(d.path(), &art, SCALE, &list, GREY);
    assert!(img.pixels.iter().any(|p| *p != GREY), "nothing painted");
    let mut colours = Vec::new();
    let r = rows(&img, &mut colours);
    let [x, y, w, h] = BOX.map(|v| v * ART_SUB);
    format!(
        ",\n{{\"scale\": {SCALE}, \"colours\": {colours:?},\n\"file\": \"{hex}\",\n\"cases\": [\n{{\"name\": \"webp\", \"ground\": {GREY:?}, \"draws\": [{:?}], \"rows\": [\n{r}]}}]}}",
        [[x, y, w, h].as_slice(), &IDENTITY].concat()
    )
}

#[test]
fn the_measured_sprite_paints_as_kept_for_the_page() {
    let mut text = format!(
        "{{\"note\": \"Written by crates/gp-look/tests/painters.rs\",\n\"side\": {SIDE}, \"foot\": {},\n\"held\": [{}],\n\"sets\": [",
        BOX[1] + BOX[3] - 1,
        held()
    );
    for (i, scale) in [1i64, 6].into_iter().enumerate() {
        let d = tempfile::tempdir().unwrap();
        let pic = sprite((16 * scale) as u32);
        std::fs::write(d.path().join("s.png"), pic.png()).unwrap();
        let present = Present {
            pictures: vec![
                Picture {
                    file: "s".into(),
                    size: [16, 16],
                },
                Picture {
                    file: "room".into(),
                    size: [40, 40],
                },
            ],
            ..Present::default()
        };
        let rules = ArtRules::read(&format!(
            "gp-art 1\nscale {scale}\npic s s.png 16 16 0 0\n\
             #+ view perspective 21 6 16 30 0 less\n#+ track 0 -9\n#+ track 1 7\n\
             #+ place s band:y:0:1:0,1 x 0\n"
        ))
        .unwrap();
        let art = Art::new(rules, &present).unwrap();
        let mut colours = Vec::new();
        let own = rows(&pic, &mut colours);
        let mut sets = String::new();
        let mut all: Vec<(String, Vec<ArtDraw>)> = cases()
            .into_iter()
            .map(|(n, t)| (n, vec![one(t)]))
            .collect();
        all.push(("camera".into(), camera(&art, &present)));
        all.push(("radial".into(), radial(&present, scale)));
        for (k, (name, list)) in all.into_iter().enumerate() {
            let over = ground(&name);
            let img = painted(d.path(), &art, scale, &list, over);
            if name.starts_with("foot") {
                assert_eq!(foot(&img, scale), BOX[1] + BOX[3] - 1, "{name} at {scale}");
            }
            // Each draw's box and its transform, ten numbers, and its clip's
            // four when it has one.
            let boxes: Vec<Vec<i64>> = list
                .iter()
                .map(|d| {
                    let mut v = vec![d.x, d.y, d.w, d.h];
                    v.extend(d.transform.unwrap_or(IDENTITY));
                    v.extend(
                        d.clip
                            .unwrap_or_default()
                            .iter()
                            .filter(|_| d.clip.is_some()),
                    );
                    v
                })
                .collect();
            let r = rows(&img, &mut colours);
            let _ = write!(
                sets,
                "{}{{\"name\": \"{name}\", \"ground\": {over:?}, \"draws\": {boxes:?}, \"rows\": [\n{r}]}}",
                if k == 0 { "" } else { ",\n" }
            );
        }
        let _ = write!(
            text,
            "{}{{\"scale\": {scale}, \"colours\": {colours:?},\n\"sprite\": [\n{own}],\n\"cases\": [\n{sets}]}}",
            if i == 0 { "\n" } else { ",\n" }
        );
    }
    text.push_str(&lossy());
    text.push_str("]}\n");
    let file: PathBuf =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/web/page/painters.json");
    if std::env::var_os("GP_WRITE_PAINTERS").is_some() {
        std::fs::write(&file, &text).unwrap();
    }
    assert!(
        std::fs::read_to_string(&file).is_ok_and(|t| t == text),
        "the tools' painter draws the measured sprite, or a game's contract holds the painters, another way than {} has it: write it again with GP_WRITE_PAINTERS=1, then run scripts/web/page/painters.test.mjs",
        file.display()
    );
}
