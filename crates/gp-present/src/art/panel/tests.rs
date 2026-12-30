use super::*;
use crate::art::{ArtRules, Painter};
use crate::view::{Framed, Window};
use crate::words::{On, Said, Text};
use crate::{Draw, Picture, Scene};

/// The open font the scratch game `words` carries.
fn font() -> Font {
    let f = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../gp-exts/scratch/words/themes/plate/fonts/LeagueSpartan-Bold.otf"
    );
    Font::read(&std::fs::read(f).unwrap()).unwrap()
}

fn present() -> Present {
    let text = |n: &str| Text {
        name: n.into(),
        ..Text::default()
    };
    Present {
        pictures: vec![Picture {
            file: "8.png".into(),
            size: [8, 8],
        }],
        texts: vec![text("shout"), text("banner")],
        ..Present::default()
    }
}

const HEAD: &str = "gp-art 1\nscale 4\nlimit off\n\
    #+ font round fonts/a.otf\n#+ font_licence round OFL 1.1, its makers\n\
    #+ type text round 10 ffffff\n";
/// Edges of 5, 6, 3 and 4 in a picture of 20 by 16.
const PLATE: &str = "#+ panel plate art/plate.png 20 16 5 6 3 4\n";

fn art(lines: &str) -> Art {
    let rules = ArtRules::read(&format!("{HEAD}{lines}")).unwrap();
    assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
    let mut a = Art::new(rules, &present()).unwrap();
    a.set_font("round", font()).unwrap();
    a
}

fn framed(words: &str, on: On, align: Align, at: [i64; 2]) -> Framed {
    Framed {
        scene: Scene {
            level: Some(0),
            bodies: vec![Some(Draw {
                pic: 0,
                x: 40,
                y: at[1],
                flip_x: false,
                flip_y: false,
            })],
            said: vec![Said {
                of: Of::Text(0),
                words: words.into(),
                on,
                at,
                wide: 0,
                align,
            }],
            ..Scene::default()
        },
        window: Window {
            w: 256,
            h: 240,
            ..Window::default()
        },
        ..Framed::default()
    }
}

/// A part drawn: which of the picture (in 1024ths of a game pixel) and its
/// box in canvas pixels at `k`.
type Drawn = ([i64; 4], [i64; 4]);

fn parts(a: &Art, f: &Framed, k: i64) -> Vec<Drawn> {
    Painter::new()
        .frame(a, &present(), f, 256)
        .draws
        .iter()
        .filter_map(|d| match d.src {
            Src::Part { part, .. } => Some((
                part,
                [d.x, d.y, d.w, d.h].map(|v| (v * k).div_euclid(ART_SUB)),
            )),
            _ => None,
        })
        .collect()
}

fn bounds(parts: &[Drawn]) -> [i64; 4] {
    let min = |i: usize| parts.iter().map(|p| p.1[i]).min().unwrap();
    let max = |i: usize| parts.iter().map(|p| p.1[i] + p.1[i + 2]).max().unwrap();
    [min(0), min(1), max(0) - min(0), max(1) - min(1)]
}

/// The boxes cover `b` whole and none lies on another.
fn tiled(parts: &[Drawn], b: [i64; 4]) {
    let area: i64 = parts.iter().map(|p| p.1[2] * p.1[3]).sum();
    assert_eq!(area, b[2] * b[3]);
    assert_eq!(bounds(parts), b);
    for (i, (_, p)) in parts.iter().enumerate() {
        for (_, q) in &parts[..i] {
            let apart = |k: usize| p[k] + p[k + 2] <= q[k] || q[k] + q[k + 2] <= p[k];
            assert!(apart(0) || apart(1), "{p:?} {q:?}");
        }
    }
}

#[test]
fn a_box_is_its_corners_kept_and_the_rest_between_them() {
    // Stretched: nine parts, the middle first each way.
    let c = cuts([10, 20, 100, 50], [8, 12, 5, 6], [None, None]);
    assert_eq!(c.len(), 9);
    let of = |part| *c.iter().find(|c| c.part == part).unwrap();
    assert_eq!((of([0, 0]).at, of([0, 0]).size), ([10, 20], [8, 5]));
    assert_eq!((of([2, 2]).at, of([2, 2]).size), ([98, 64], [12, 6]));
    assert_eq!((of([1, 1]).at, of([1, 1]).size), ([18, 25], [80, 39]));
    // Repeated: whole ones and the last cut where the middle ends.
    let c = cuts([0, 0, 50, 10], [10, 10, 0, 0], [Some(12), None]);
    let run: Vec<_> = c
        .iter()
        .map(|c| (c.part[0], c.at[0], c.size[0], c.shown[0]))
        .collect();
    assert_eq!(
        run,
        [
            (1, 10, 12, 12),
            (1, 22, 12, 12),
            (1, 34, 12, 6),
            (0, 0, 10, 10),
            (2, 40, 10, 10)
        ]
    );
    // No edges: the middle alone. A box too small shares itself out.
    assert_eq!(cuts([1, 2, 3, 4], [0; 4], [None; 2]).len(), 1);
    assert_eq!(fit([30, 10], 20), [15, 5]);
    assert_eq!(cuts([0, 0, 20, 5], [30, 10, 0, 0], [None; 2]).len(), 2);
}

/// One picture at three sizes, at every scale a page draws at: nine draws,
/// each corner the size it has in the picture, no gap between any two.
#[test]
fn a_panel_at_three_sizes_keeps_its_corners() {
    let p = Panel {
        name: "plate".into(),
        art: "a.png".into(),
        size: [20, 16],
        edges: [5, 6, 3, 4],
        repeat: false,
    };
    assert_eq!(p.words(), "plate a.png 20 16 5 6 3 4 stretch");
    for k in 1..=16 {
        for [w, h] in [[20, 16], [64, 16], [151, 73]] {
            let b = [-3 * k, 7 * k, w * k, h * k];
            let got: Vec<Drawn> = p
                .draws(b, k, ONE, 0)
                .iter()
                .map(|d| {
                    let Src::Part { part, whole, .. } = d.src else {
                        unreachable!()
                    };
                    assert_eq!(whole, [20 * PART, 16 * PART]);
                    (
                        part,
                        [d.x, d.y, d.w, d.h].map(|v| (v * k).div_euclid(ART_SUB)),
                    )
                })
                .collect();
            assert_eq!(got.len(), 9);
            tiled(&got, b);
            for (x, w) in [(0, 5), (14, 6)] {
                for (y, h) in [(0, 3), (12, 4)] {
                    let part = [x, y, w, h].map(|v| v * PART);
                    let corner = got.iter().find(|g| g.0 == part).unwrap();
                    assert_eq!(corner.1[2..], [w * k, h * k], "at {k}");
                }
            }
        }
    }
}

/// A panel that repeats shows its edges and its middle at their own size,
/// and of the last as much as fits.
#[test]
fn a_repeated_panel_keeps_the_size_of_every_part() {
    let p = Panel {
        name: "rope".into(),
        art: "a.png".into(),
        size: [20, 16],
        edges: [5, 6, 3, 4],
        repeat: true,
    };
    for k in [1, 3, 4] {
        let b = [0, 0, 60 * k, 40 * k];
        let got: Vec<Drawn> = p
            .draws(b, k, ONE, 0)
            .iter()
            .map(|d| {
                let Src::Part { part, .. } = d.src else {
                    unreachable!()
                };
                (
                    part,
                    [d.x, d.y, d.w, d.h].map(|v| (v * k).div_euclid(ART_SUB)),
                )
            })
            .collect();
        tiled(&got, b);
        // 49 across by 9 and 33 down by 9: six columns and four rows of the
        // middle, and the edges.
        assert_eq!(got.len(), (6 + 2) * (4 + 2));
        for (part, to) in got {
            for i in [2, 3] {
                assert!((part[i] * k - to[i] * PART).abs() <= k, "{part:?} {to:?}");
            }
        }
    }
}

/// The bubble's panel is as wide as its words and what goes round them: a
/// longer line makes it wider by as much, no taller, its corners as they
/// were, and the letters are drawn over it.
#[test]
fn a_panel_grows_to_fit_a_longer_line_of_words() {
    let a = art(&format!("{PLATE}#+ panel_on text:shout plate\n"));
    let at = |words: &str| {
        let f = framed(words, On::Screen, Align::Center, [128, 100]);
        let got = parts(&a, &f, 4);
        assert_eq!(got.len(), 9);
        let b = bounds(&got);
        tiled(&got, b);
        let draws = Painter::new().frame(&a, &present(), &f, 256).draws;
        let part = |d: &ArtDraw| matches!(d.src, Src::Part { .. });
        let first = draws.iter().position(part).unwrap();
        assert!(draws[first..first + 9].iter().all(part));
        assert!(!draws[first + 9..].is_empty());
        assert!(!draws[first + 9..].iter().any(part));
        (b, font().line(words, 10 * 4 * 4, |_| 0).0)
    };
    let ((short, short_words), (long, long_words)) = (at("GOOD"), at("PERFECT, AND AGAIN"));
    for (b, words) in [(short, short_words), (long, long_words)] {
        // Edges of 5 and 6 pixels, at four to a pixel.
        assert!((b[2] - (round(words, 64) + 44)).abs() <= 1, "{b:?}");
        // The words' middle, four pixels to one.
        assert!((b[0] + 20 + (b[2] - 44) / 2 - 512).abs() <= 1, "{b:?}");
    }
    assert!(long[2] > 2 * short[2]);
    assert_eq!((short[1], short[3]), (long[1], long[3]));
    // Words that say nothing have no panel.
    let none = framed("", On::Screen, Align::Center, [128, 100]);
    assert_eq!(parts(&a, &none, 4), []);
}

#[test]
fn a_panels_pad_and_least_width_are_kept() {
    let b = |line: &str, align| {
        let a = art(&format!("{PLATE}#+ panel_on text plate {line}\n"));
        bounds(&parts(&a, &framed("HI", On::Screen, align, [100, 100]), 4))
    };
    let own = b("", Align::Left);
    let same = b("pad=5,6,3,4", Align::Left);
    assert_eq!(own, same);
    let more = b("pad=7,6,3,14", Align::Left);
    assert_eq!(
        more,
        [own[0] - 8, own[1], own[2] + 8, own[3] + 40],
        "{own:?}"
    );
    // The least width grows the way the words do.
    let (left, center, right) = (
        b("least=80", Align::Left),
        b("least=80", Align::Center),
        b("least=80", Align::Right),
    );
    assert_eq!([left[2], center[2], right[2]], [320; 3]);
    assert_eq!(left[0], own[0]);
    // The words' own middle stays the panel's but for the edges.
    assert!((center[0] + 20 + (320 - 44) / 2 - 400).abs() <= 1);
    assert_eq!(right[0] + right[2], 400 + 24);
    // One with less than its corners round it is its corners.
    let tight = b("pad=-9,-9,-9,-9", Align::Left);
    assert_eq!(tight[2..], [44, 28]);
}

/// On a body under a view that places, the panel and its corners have the
/// scale the words have.
#[test]
fn a_panel_on_a_body_has_the_scale_of_its_words() {
    let a = art(&format!(
        "pic 8.png b.png 8 8 0 0\n{PLATE}#+ panel_on text plate\n\
         #+ view perspective 128 80 100 60 0 less\n#+ track 0 0\n#+ place 8.png 0 y 0\n"
    ));
    let at = |y| {
        let f = framed("PERFECT", On::Body(0, [40, y]), Align::Center, [44, y - 10]);
        let got = parts(&a, &f, 4);
        let scale = Painter::new()
            .frame(&a, &present(), &f, 256)
            .draws
            .iter()
            .find(|d| matches!(d.src, Src::Art(_)))
            .and_then(|d| d.transform)
            .map_or(ONE, |t| t[0]);
        (got, scale)
    };
    let ((near, near_scale), (far, far_scale)) = (at(70), at(200));
    assert!(far_scale * 3 / 2 < near_scale);
    for (got, scale) in [(near, near_scale), (far, far_scale)] {
        assert_eq!(got.len(), 9);
        tiled(&got, bounds(&got));
        let corner = [0, 0, 5 * PART, 3 * PART];
        let corner = got.iter().find(|g| g.0 == corner).unwrap();
        assert_eq!(
            corner.1[2..],
            [round(20 * scale, ONE), round(12 * scale, ONE)]
        );
    }
}

/// The lines that name words win over the last for all of them, and a line
/// that can't be read is passed over.
#[test]
fn panel_lines_read_and_refuse_what_they_cant() {
    let r = ArtRules::read(&format!(
        "{HEAD}{PLATE}#+ panel rope art/rope.png 24 24 8 8 8 8 repeat\n\
         #+ panel_on text:shout plate pad=1,2,3,-4 least=60\n#+ panel_on text rope\n"
    ))
    .unwrap();
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    assert_eq!(r.files(), ["art/plate.png", "art/rope.png"]);
    let p = present();
    let shout = r.panels.rule(&p, Of::Text(0)).unwrap();
    assert_eq!(
        (shout.panel.as_str(), shout.pad, shout.least),
        ("plate", Some([1, 2, 3, -4]), 60)
    );
    assert_eq!(r.panels.rule(&p, Of::Text(1)).unwrap().panel, "rope");
    assert_eq!(r.panels.rule(&p, Of::Screen(0)), None);
    for bad in [
        // Named twice, a middle of nothing, one too small to repeat, a file
        // outside, a fill there is none of, too few numbers.
        "#+ panel plate art/b.png 20 16 5 6 3 4",
        "#+ panel b art/b.png 11 16 5 6 3 4",
        "#+ panel b art/b.png 14 16 5 6 3 4 repeat",
        "#+ panel b ../b.png 20 16 5 6 3 4",
        "#+ panel b art/b.png 20 16 5 6 3 4 tile",
        "#+ panel b art/b.png 20 16 5 6 3",
        "#+ panel b art/b.png 20 16 -5 6 3 4",
        "#+ panel_on text none",
        "#+ panel_on floor plate",
        "#+ panel_on text plate pad=1,2,3",
        "#+ panel_on text plate least=0",
        "#+ panel_on text plate wide",
    ] {
        let r = ArtRules::read(&format!("{HEAD}{PLATE}{bad}\n")).unwrap();
        assert_eq!(r.skipped.len(), 1, "{bad}");
        assert!(
            r.panels.panels.len() == 1 && r.panels.on.is_empty(),
            "{bad}"
        );
    }
}

/// A panel with no words stands at its place from the screen's corner, at
/// its size, over the bodies and under words of the screen.
#[test]
fn a_panel_with_no_words_stands_at_its_place() {
    let a = art(&format!("{PLATE}#+ panel_at plate 30 40 64 50\n"));
    let mut f = framed("GOOD", On::Screen, Align::Left, [100, 100]);
    let got = parts(&a, &f, 4);
    assert_eq!(got.len(), 9);
    tiled(&got, [120, 160, 256, 200]);
    let corner = got.iter().find(|g| g.0 == [0, 0, 5 * PART, 3 * PART]);
    assert_eq!(corner.unwrap().1, [120, 160, 20, 12]);
    let draws = Painter::new().frame(&a, &present(), &f, 256).draws;
    let part = |d: &ArtDraw| matches!(d.src, Src::Part { .. });
    let (first, last) = (
        draws.iter().position(part).unwrap(),
        draws.iter().rposition(part).unwrap(),
    );
    let body = draws.iter().position(|d| d.src == Src::Own(0)).unwrap();
    let letter = |d: &ArtDraw| matches!(d.src, Src::Letter { .. });
    assert!(body < first && last < draws.iter().position(letter).unwrap());
    // It keeps to the screen: the level moves under it, and a wider window
    // has the screen in its middle.
    (f.window.x, f.window.hud) = (50, [70, 0]);
    tiled(&parts(&a, &f, 4), [200, 160, 256, 200]);
}

/// One with `when` is drawn on the frames all its tests hold, and on none
/// where nothing answers them.
#[test]
fn a_panel_with_no_words_is_drawn_while_its_tests_hold() {
    let a = art(&format!(
        "{PLATE}#+ panel_at plate 30 40 64 50 when combo >= 2 lives != 0\n"
    ));
    let f = framed("", On::Screen, Align::Left, [0, 0]);
    let at = |combo: i64, lives: i64| {
        let holds = |c: &str, cmp: &str, v: i64| {
            let n = if c == "combo" { combo } else { lives };
            crate::art::cmp_holds(cmp, n, v)
        };
        let draws = Painter::new().frame_when(&a, &present(), &f, 256, &holds);
        let part = |d: &&ArtDraw| matches!(d.src, Src::Part { .. });
        draws.draws.iter().filter(part).count()
    };
    assert_eq!([at(2, 1), at(1, 1), at(2, 0)], [9, 0, 0]);
    assert_eq!(parts(&a, &f, 4), []);
}

#[test]
fn a_panel_at_line_reads_and_refuses_what_it_cant() {
    let read = |l: &str| ArtRules::read(&format!("{HEAD}{PLATE}#+ panel_at {l}\n")).unwrap();
    let r = read("plate -3 4 11 7 when combo >= 2");
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    assert_eq!(r.panels.at[0].bounds, [-3, 4, 11, 7]);
    assert_eq!(r.panels.at[0].when, [("combo".into(), ">=".into(), 2)]);
    for bad in [
        // No such panel, smaller than its corners each way, too few or too
        // large numbers, and tests that aren't.
        "none 0 0 40 40",
        "plate 0 0 10 40",
        "plate 0 0 40 6",
        "plate 0 0 40",
        "plate 0 0 40 1025",
        "plate 0 0 40 40 when",
        "plate 0 0 40 40 when combo = 2",
        "plate 0 0 40 40 combo == 2",
    ] {
        let r = read(bad);
        assert!(r.skipped.len() == 1 && r.panels.at.is_empty(), "{bad}");
    }
}

/// A bar fills from its counter (GitHub issue 461): a colour or a panel
/// over as much of its box as the counter has come from its least toward
/// its most, from the edge its line names, over the empty part's.
#[test]
fn a_bar_fills_from_its_counter() {
    let f = framed("", On::Screen, Align::Left, [0, 0]);
    // Each fill's colour and box, in canvas pixels at 4 to a game pixel.
    let fills = |line: &str, power: i64| -> Vec<([u8; 3], [i64; 4])> {
        let a = art(&format!("{PLATE}#+ bar {line}\n"));
        let holds =
            |c: &str, cmp: &str, v: i64| c == "power" && crate::art::cmp_holds(cmp, power, v);
        let draws = Painter::new().frame_when(&a, &present(), &f, 256, &holds);
        let boxed = |d: &ArtDraw| [d.x, d.y, d.w, d.h].map(|v| (v * 4).div_euclid(ART_SUB));
        let fill = |d: &ArtDraw| match d.src {
            Src::Fill(c) => Some((c, boxed(d))),
            _ => None,
        };
        draws.draws.iter().filter_map(fill).collect()
    };
    let (full, empty) = ([0xff, 0xd2, 0x3c], [0x20, 0x20, 0x30]);
    let whole = [40, 80, 320, 32];
    // A quarter of the way from 10 to 50, under the least and over the most.
    let right = "power 10 50 10 20 80 8 right ffd23c 202030";
    assert_eq!(fills(right, 20), [(empty, whole), (full, [40, 80, 80, 32])]);
    assert_eq!(fills(right, 3), [(empty, whole)]);
    assert_eq!(fills(right, 90), [(empty, whole), (full, whole)]);
    // From each other edge, and with no empty part.
    let at = |toward: &str| fills(&format!("power 10 50 10 20 80 8 {toward} ffd23c"), 20);
    assert_eq!(at("left"), [(full, [280, 80, 80, 32])]);
    assert_eq!(at("down"), [(full, [40, 80, 320, 8])]);
    assert_eq!(at("up"), [(full, [40, 104, 320, 8])]);
    // Only while its tests hold.
    assert_eq!(fills(&format!("{right} when power >= 30"), 20), []);
    // A panel for each part: the empty one over the whole box, the full one
    // over the full part, its corners kept.
    let a = art(&format!(
        "{PLATE}#+ bar power 0 4 10 20 80 20 right plate plate\n"
    ));
    let holds = |_: &str, cmp: &str, v: i64| crate::art::cmp_holds(cmp, 2, v);
    let draws = Painter::new()
        .frame_when(&a, &present(), &f, 256, &holds)
        .draws;
    let got: Vec<Drawn> = draws
        .iter()
        .filter_map(|d| match d.src {
            Src::Part { part, .. } => Some((part, [d.x, d.y, d.w, d.h].map(|v| v * 4 / ART_SUB))),
            _ => None,
        })
        .collect();
    assert_eq!(got.len(), 18);
    tiled(&got[..9], [40, 80, 320, 80]);
    tiled(&got[9..], [40, 80, 160, 80]);

    let read = |l: &str| ArtRules::read(&format!("{HEAD}{PLATE}#+ bar {l}\n")).unwrap();
    let r = read("power -5 5 -3 4 30 9 up plate 202030 when combo >= 2");
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    let bar = &r.panels.bars[0];
    assert_eq!((bar.least, bar.most, bar.bounds), (-5, 5, [-3, 4, 30, 9]));
    assert_eq!(bar.full, BarPart::Panel("plate".into()));
    assert_eq!(bar.empty, Some(BarPart::Color([0x20, 0x20, 0x30])));
    assert_eq!(
        [bar.filled(-5, 9), bar.filled(0, 9), bar.filled(5, 9)],
        [0, 5, 9]
    );
    for bad in [
        // A most that isn't over the least, no size, no such way, neither a
        // panel nor a colour, a box under the empty panel's corners, a name
        // that is no counter's, and tests that aren't.
        "power 5 5 0 0 40 8 right ffd23c",
        "power 0 5 0 0 0 8 right ffd23c",
        "power 0 5 0 0 40 8 across ffd23c",
        "power 0 5 0 0 40 8 right none",
        "power 0 5 0 0 40 8 right ffd23c fff",
        "power 0 5 0 0 40 6 right ffd23c plate",
        "po.wer 0 5 0 0 40 8 right ffd23c",
        "power 0 5 0 0 40 8 right",
        "power 0 5 0 0 40 8 right ffd23c 202030 when",
        "power 0 5 0 0 40 8 right ffd23c 202030 combo >= 2",
    ] {
        let r = read(bad);
        assert!(r.skipped.len() == 1 && r.panels.bars.is_empty(), "{bad}");
    }
}
