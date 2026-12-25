//! A ground turned under a camera (GitHub issue 341), and layers drawn line
//! by line (GitHub issue 347), painted by the tools' painter
//! (gp_look::paint) and kept in `scripts/web/page/ground.json` with
//! its draws, which the page's painter is held to in a real browser
//! (`scripts/web/page/ground.test.mjs`). The picture is made up here. After
//! a change of the painter write the file again:
//! `GP_WRITE_PAINTERS=1 cargo test -p gp-look --test ground`.

use std::path::Path;

use gp_look::paint::{Pictures, draws, line_span};
use gp_present::art::{ART_SUB, Art, ArtDraw, ArtRules, Painter};
use gp_present::place::level;
use gp_present::view::{Framed, Window};
use gp_present::{Picture, Present, Scene};
use gp_theme::pix::Rgba;
use serde_json::json;

/// The window, in game pixels.
const SIZE: [u32; 2] = [48, 40];
/// The first row under the horizon.
const TOP: u32 = 10;
const GREY: [u8; 4] = [90, 90, 90, 255];
/// The picture's size: its sides differ, so a swap of them shows.
const PICTURE: [u32; 2] = [40, 24];

/// A made-up ground: a dark edge all round, fields of flat colour, a corner
/// of single-pixel checks and a pond, see-through when `holes` says so.
fn picture(holes: bool) -> Rgba {
    let [w, h] = PICTURE;
    let mut p = Rgba::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let pond = (i64::from(x) - 28).pow(2) + (i64::from(y) - 15).pow(2) < 30;
            let colour = if pond && holes {
                [40, 90, 210, 60]
            } else if pond {
                [40, 90, 210, 255]
            } else if x == 0 || y == 0 {
                [20, 16, 40, 255]
            } else if x < 12 && y < 10 && (x + y) % 2 == 0 {
                [250, 240, 200, 255]
            } else if x < 20 {
                [200, 50, 60, 255]
            } else if y < 8 {
                [240, 220, 60, 255]
            } else {
                [60, 150, 70, 255]
            };
            p.set(x, y, colour);
        }
    }
    p
}

/// The look whose view has the plane `turn` of a whole turn of 360.
fn look(turn: &str) -> (Art, Vec<ArtDraw>) {
    seen(
        &format!("perspective 20 {TOP} 30 24 5 less\n#+ track 0 0"),
        turn,
    )
}

/// The ground seen by the view `view`.
fn seen(view: &str, turn: &str) -> (Art, Vec<ArtDraw>) {
    let present = Present {
        pictures: vec![Picture {
            file: "room".into(),
            size: SIZE,
        }],
        ..Present::default()
    };
    let [w, h] = PICTURE;
    let rules = ArtRules::read(&format!(
        "gp-art 1\nscale 1\nlimit off\n#+ view {view}\n\
         #+ plane - ground g.png {w} {h} 0 48 80{turn}\n"
    ))
    .unwrap();
    assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
    let art = Art::new(rules, &present).unwrap();
    let framed = Framed {
        scene: Scene {
            level: Some(0),
            ..Scene::default()
        },
        window: Window {
            w: SIZE[0],
            h: SIZE[1],
            ..Window::default()
        },
        ..Framed::default()
    };
    let list = Painter::new().frame(&art, &present, &framed, SIZE[1]).draws;
    assert_eq!(list.len(), 1);
    (art, list)
}

fn painted(art: &Art, dir: &Path, scale: i64, list: &[ArtDraw]) -> Rgba {
    let mut img = Rgba::new(SIZE[0] * scale as u32, SIZE[1] * scale as u32);
    img.pixels.fill(GREY);
    let mut pics = Pictures::new(dir);
    draws(&mut img, [0, 0], scale, list, art, None, &mut pics);
    img
}

/// The ground at several turns, one tilted by hand, one see-through and
/// half as strong, and a layer of today's lines said as turned ones.
fn cases() -> Vec<(&'static str, bool, ArtDraw)> {
    let ground = |deg: i64| look(&format!(" turn {deg} 360")).1.remove(0);
    let mut out = vec![
        ("turn 0", false, ground(0)),
        ("turn 30", false, ground(30)),
        ("turn 90", false, ground(90)),
        ("turn 215", false, ground(215)),
    ];
    // Any line of a picture, as a camera that tilts would have them: each
    // step across is a slant and no row is level.
    let mut tilted = ground(0);
    for (n, l) in tilted.slants.iter_mut().enumerate() {
        *l = [
            l[0],
            n as i64 * 40000,
            n as i64 * 30000,
            50000,
            -21000,
            21000,
            50000,
            0,
        ];
    }
    out.push(("tilted", false, tilted));
    let mut faint = ground(30);
    faint.alpha = 128;
    out.push(("see-through", true, faint));
    let mut today = ground(0);
    let wide = i64::from(SIZE[0]);
    today.slants = (10..40)
        .map(|r| [r, (r - 10) * 12, 400 + r * 40, r - 20])
        .map(|l| level(l, PICTURE[0].into(), wide))
        .collect();
    out.push(("level", false, today));
    // From a camera that leans too (GitHub issue 326): the ground, its far
    // edge across the window, and straight down with the ground all round.
    let leaning = |at: &str| {
        let (_, mut list) = seen(&format!("camera 20 {TOP} 30 360 7 5 24 {at}"), "");
        assert!(list[0].transform.is_some());
        list.remove(0)
    };
    out.push(("leaning 17", false, leaning("40 -8 17")));
    out.push(("leaning -35", false, leaning("200 -20 -35")));
    out.push(("leaning down", false, leaning("0 -90 60")));
    let mut faint = leaning("40 -8 17");
    faint.alpha = 128;
    out.push(("leaning see-through", true, faint));
    // Layers whose lines each take one row of the picture (GitHub issue 347):
    // a plane that does not turn, and one with keys, narrower than the window
    // toward its top and its middle between two pixels.
    let floor = look("").1.remove(0);
    assert!(!floor.lines.is_empty() && floor.slants.is_empty());
    out.push(("a floor", false, floor.clone()));
    let mut keyed = floor.clone();
    keyed.lines = (10..40)
        .map(|r| [r, (r - 10) * 12, 700 + r * 40, 3 * r - 60])
        .collect();
    out.push(("a layer with keys", false, keyed));
    let mut faint = floor;
    faint.alpha = 128;
    out.push(("a see-through floor", true, faint));
    out
}

#[test]
fn a_turned_ground_is_painted_as_kept_for_the_page() {
    let d = tempfile::tempdir().unwrap();
    let art = look("").0;
    let mut kept = Vec::new();
    for (name, holes, draw) in cases() {
        std::fs::write(d.path().join("g.png"), picture(holes).png()).unwrap();
        // The larger scale for one of each kind: the file is a page's test,
        // and a turn is a turn.
        let scales: &[i64] = if [
            "turn 0",
            "turn 90",
            "turn 215",
            "leaning -35",
            "leaning down",
        ]
        .contains(&name)
        {
            &[1]
        } else {
            &[1, 3]
        };
        for &scale in scales {
            let img = painted(&art, d.path(), scale, std::slice::from_ref(&draw));
            // One that leans may be anywhere in the window.
            let top = if draw.transform.is_some() { 0 } else { TOP };
            let mut hex = String::new();
            for c in &img.pixels[(top * img.width * scale as u32) as usize..] {
                hex += &format!("{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
            }
            let mut case = json!({
                "name": name, "scale": scale, "holes": holes,
                "draw": [["art", 0], draw.x, draw.y, draw.w, draw.h, false, false, draw.alpha, [], null, draw.transform, draw.lines, draw.slants],
                "pixels": hex,
            });
            if top != TOP {
                case["top"] = json!(top);
            }
            kept.push(case);
        }
    }
    let bytes = |p: Rgba| p.pixels.concat();
    let text = json!({
        "note": "Written by crates/gp-look/tests/ground.rs",
        "size": SIZE, "top": TOP, "ground": GREY, "picture": PICTURE,
        "art": [bytes(picture(false)), bytes(picture(true))], "cases": kept,
    })
    .to_string()
    .replace("},{\"draw\"", "},\n{\"draw\"")
        + "\n";
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/web/page/ground.json");
    if std::env::var_os("GP_WRITE_PAINTERS").is_some() {
        std::fs::write(&file, &text).unwrap();
    }
    assert!(
        std::fs::read_to_string(&file).is_ok_and(|t| t == text),
        "the tools' painter paints a turned ground another way than {} has it: write it again with GP_WRITE_PAINTERS=1, then run scripts/web/page/ground.test.mjs",
        file.display()
    );
}

/// A layer's line said as a turned one shows the same pixel of the picture
/// at every column it reaches, and past its edges the picture again.
#[test]
fn a_line_of_today_is_a_turned_line_with_a_level_step() {
    let [pw, ph] = PICTURE.map(i64::from);
    let wide = i64::from(SIZE[0]);
    for line in [
        [3, 40, 1024, 0],
        [9, 200, 300, -37],
        [30, 383, 2500, 90],
        [31, 0, 1777, 5],
    ] {
        let [row, x, y, dx, dy, _, ey, off] = level(line, pw, wide);
        assert_eq!((row, dy, off), (line[0], 0, 0));
        assert!(ey > 0 && ey / 2 < 65536 / 16, "it stays on its row");
        let span = line_span(line, [0, 0], wide, 1, [pw, ph]);
        assert_eq!(y >> 16, span.row);
        for col in span.x0.max(0)..span.x1.min(wide) {
            let at = (2 * x + dx * (2 * col + 1)) as f64 / 131_072.0;
            let want = span.column(col) as f64;
            // On its pixel, or a hair over an edge of it.
            assert!(
                at > want - 0.01 && at < want + 1.01,
                "{line:?} at {col}: {at}, not {want}"
            );
        }
    }
}

/// A layer turned whole by nothing is the layer as it is, and one that
/// leans covers the window under its far edge with no gap between its lines.
#[test]
fn a_leaning_ground_is_whole() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("g.png"), picture(false).png()).unwrap();
    let (art, list) = look(" turn 30 360");
    let mut one = list[0].clone();
    let level = painted(&art, d.path(), 2, &[one.clone()]);
    one.transform = Some(gp_present::place::IDENTITY);
    let leaned = painted(&art, d.path(), 2, &[one]);
    for (i, (a, b)) in level.pixels.iter().zip(&leaned.pixels).enumerate() {
        assert!((0..4).all(|k| a[k].abs_diff(b[k]) <= 1), "{i}: {a:?} {b:?}");
    }
    let (art, list) = seen("camera 20 10 30 360 7 5 24 0 -90 60", "");
    let all = painted(&art, d.path(), 2, &list);
    assert!(all.pixels.iter().all(|p| *p != GREY));
}

/// Far off, where a pixel goes over many of the ground's, a ground of fine
/// checks stays as it is when the camera moves a step, and is their average
/// (GitHub issue 360). Near the camera each check is there to be seen.
#[test]
fn a_far_ground_does_not_flicker() {
    let d = tempfile::tempdir().unwrap();
    let [w, h] = PICTURE;
    let mut checks = Rgba::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let v = if (x * 7 + y * 5) % 3 == 0 { 250 } else { 40 };
            checks.set(x, y, [v, v, v, 255]);
        }
    }
    std::fs::write(d.path().join("g.png"), checks.png()).unwrap();
    let shot = |along: i64| {
        let view = format!("camera 20 {TOP} 30 360 7 {along} 24 10 0 0");
        let (art, list) = seen(&view, "");
        painted(&art, d.path(), 1, &list)
    };
    let shots: Vec<Rgba> = (0..8).map(shot).collect();
    let rows = |from: u32, to: u32| -> [f64; 2] {
        let (mut moved, mut off, mut n) = (0.0, 0.0, 0.0);
        for two in shots.windows(2) {
            for (y, x) in (from..to).flat_map(|y| (0..SIZE[0]).map(move |x| (y, x))) {
                let [a, b] = [&two[0], &two[1]].map(|i| f64::from(i.get(x, y)[0]));
                moved += (a - b).abs();
                off += (a - 110.0).abs();
                n += 1.0;
            }
        }
        [moved / n, off / n]
    };
    let far = rows(TOP, TOP + 5);
    println!("far {far:?}, near {:?}", rows(30, 40));
    assert!(far[0] < 5.0 && far[1] < 10.0, "{far:?}");
    assert!(rows(30, 40)[1] > 30.0);
}

/// A turned draw is cut to its clip and to the draw's box, and a line with
/// both steps along one line is not drawn.
#[test]
fn a_turned_line_keeps_to_its_box_and_clip() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("g.png"), picture(false).png()).unwrap();
    let (art, list) = look(" turn 75 360");
    let mut one = list[0].clone();
    let whole = painted(&art, d.path(), 2, &[one.clone()]);
    one.clip = Some([10 * ART_SUB, 0, 20 * ART_SUB, 25 * ART_SUB]);
    one.slants[2][5] = one.slants[2][3] * 3;
    one.slants[2][6] = one.slants[2][4] * 3;
    let cut = painted(&art, d.path(), 2, &[one]);
    for y in 0..80 {
        for x in 0..96 {
            // The ground is from row 10; its third row is the flat one.
            let on = (20..60).contains(&x) && (20..50).contains(&y) && y / 2 != 12;
            let want = if on { whole.get(x, y) } else { GREY };
            assert_eq!(cut.get(x, y), want, "{x},{y}");
        }
    }
    assert!((20..80).all(|y| whole.get(0, y) != GREY && whole.get(95, y) != GREY));
}

/// A foot's draw of `feet.json`; `even` with the step down at the window's
/// middle all through each line, as a line that does not know its horizon is.
fn foot_draw(like: &ArtDraw, d: &serde_json::Value, even: bool) -> ArtDraw {
    let mut out = like.clone();
    [out.x, out.y, out.w, out.h] = [1, 2, 3, 4].map(|k| d[k].as_i64().unwrap());
    out.transform = serde_json::from_value(d[10].clone()).unwrap();
    out.slants = serde_json::from_value(d[12].clone()).unwrap();
    if even {
        for l in out.slants.iter_mut().filter(|l| l[7] != 0) {
            let mid = (128 - out.x / ART_SUB) as f64 * 65536.0 / l[7] as f64;
            for k in [5, 6] {
                l[k] -= (l[k - 2] as f64 * mid) as i64;
            }
            l[7] = 0;
        }
    }
    out
}

/// The ground under a thing's foot is the spot it stands on, to one game
/// pixel, as the tools paint it: over the scratch game glide's flight, and
/// all over the window (GitHub issue 362). `scripts/web/page/feet.json` has
/// each foot, which `crates/gp-web/tests/camera.rs` writes; the picture's
/// colours say which point of it a pixel shows. The page's painter is held to
/// the same feet in `scripts/web/page/ground.test.mjs`.
#[test]
fn the_ground_under_a_foot_is_its_spot() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/web/page/feet.json");
    let kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    let chart = kept["chart"].as_f64().unwrap() as u32;
    let mut picture = Rgba::new(chart, chart);
    for y in 0..chart {
        for x in 0..chart {
            picture.set(x, y, [x as u8, y as u8, 0, 255]);
        }
    }
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("g.png"), picture.png()).unwrap();
    let (art, like) = look(" turn 1 360");
    let mut pics = Pictures::new(d.path());
    for part in ["flight", "window"] {
        for scale in [1i64, 4] {
            let mut most = [0f64; 2];
            let mut sum = [0f64; 2];
            let feet = kept[part].as_array().unwrap();
            let mut img = Rgba::new(256 * scale as u32, 224 * scale as u32);
            for f in feet {
                let foot = [0, 1].map(|k| f["foot"][k].as_f64().unwrap());
                let to: Vec<f64> = serde_json::from_value(f["to"].clone()).unwrap();
                let [px, py] = foot.map(|v| (v * scale as f64) as u32);
                // At a scale of 1 a line has one row of pixels, on its middle.
                let ways: &[bool] = if scale == 1 { &[false] } else { &[false, true] };
                for (k, &even) in ways.iter().enumerate() {
                    let mut draw = foot_draw(&like[0], &f["draw"], even);
                    // The game pixel the foot is in is enough.
                    let [x, y] = foot.map(|v| v as i64 * ART_SUB);
                    draw.clip = Some([x, y, ART_SUB, ART_SUB]);
                    img.set(px, py, GREY);
                    draws(&mut img, [0, 0], scale, &[draw], &art, None, &mut pics);
                    let c = img.get(px, py);
                    assert_eq!(c[2], 0, "no ground under {foot:?}");
                    // Where on the window the point shown is.
                    let [u, v] = [c[0], c[1]].map(|v| f64::from(v) + 0.5);
                    let [x, y, z] = [0, 3, 6].map(|k| to[k] * u + to[k + 1] * v + to[k + 2]);
                    let off = (x / z - foot[0]).hypot(y / z - foot[1]);
                    most[k] = most[k].max(off);
                    sum[k] += off;
                }
            }
            let mean = sum.map(|s| s / feet.len() as f64);
            println!(
                "{part} at scale {scale}: {} feet, most {:.2} px, mean {:.2}",
                feet.len(),
                most[0],
                mean[0]
            );
            if scale > 1 {
                println!("  with one step down a line {:.2}, {:.2}", most[1], mean[1]);
            }
            assert!(most[0] <= 1.0, "{part} at scale {scale}: {}", most[0]);
            // What it holds is there to be seen.
            assert!(scale == 1 || most[1] > 1.5, "{part}: {}", most[1]);
        }
    }
}
