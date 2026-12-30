use super::*;
use crate::view::Window;
use crate::{Draw, Picture};

fn present() -> Present {
    let pic = |f: &str, w, h| Picture {
        file: f.into(),
        size: [w, h],
    };
    Present {
        pictures: vec![
            pic("level.png", 256, 240),
            pic("hero.png", 16, 16),
            pic("foe.png", 16, 16),
            pic("boss.png", 48, 32),
            pic("boss-throw.png", 48, 32),
            pic("ball.png", 16, 16),
            pic("other-level.png", 256, 240),
            pic("bug.png", 16, 16),
        ],
        ..Present::default()
    }
}

fn draw(pic: u32, x: i64, y: i64) -> Option<Draw> {
    Some(Draw {
        pic,
        x,
        y,
        flip_x: false,
        flip_y: false,
    })
}

fn framed(s: Scene) -> Framed {
    Framed {
        scene: s,
        window: Window {
            x: 0,
            y: 8,
            w: 256,
            h: 224,
            hud: [0, 8],
            ..Default::default()
        },
        ..Framed::default()
    }
}

fn art(text: &str) -> Art {
    Art::new(
        ArtRules::read(&format!("gp-art 1\n{text}")).unwrap(),
        &present(),
    )
    .unwrap()
}

/// The draws of the bodies' and props' art, as (file, x, y) in pixels.
fn arts(f: &ArtFrame) -> Vec<(u32, i64, i64)> {
    f.draws
        .iter()
        .filter_map(|d| match d.src {
            Src::Art(a) => Some((a, d.x / ART_SUB, d.y / ART_SUB)),
            _ => None,
        })
        .collect()
}

#[test]
fn reads_rules() {
    let r = ArtRules::read(
        "gp-art 1\nscale 6\nlimit off\n# a note\npic hero.png a/hero.png 16 18 0 -2\n\
         timed boss.png 0 12 a/push.png 48 38 0 -5 every=60 after=ball.png wait=26 hide\n\
         face bug.png\nface_turn 4\nheld ball.png\n\
         near a/yell.png 48 38 0 -5\nnear_when boss.png\nnear_other hero.png\n\
         elsewhere level.png 0 -9 foe.png\n\
         prop level.png a/stump.png 28 200 37 18\nprop_over ball.png\nprop_burst foe.png\n\
         drift level.png 47 8 72\ndrift_art a/s.png 51 208\ndrift_at 23 0\n",
    )
    .unwrap();
    assert_eq!(r.scale, 6);
    assert!(!r.limit);
    assert_eq!(r.pics[0].art.size, [16, 18]);
    let t = &r.timed[0];
    assert_eq!(
        (t.from, t.to, t.every, t.wait, t.hide),
        (0, 12, 60, 26, true)
    );
    assert_eq!(t.after.as_deref(), Some("ball.png"));
    assert_eq!(r.face_turn, 4);
    assert_eq!(r.props[0].burst, vec!["foe.png".to_string()]);
    assert_eq!(r.drift.as_ref().unwrap().at, vec![(23, 0)]);
    assert_eq!(
        r.files(),
        [
            "a/hero.png",
            "a/push.png",
            "a/yell.png",
            "a/stump.png",
            "a/s.png"
        ]
    );
    for bad in [
        "pic a.png ../x.png 1 1 0 0",
        "scale 0",
        "near_when a.png",
        "timed a.png 0 1 b.png 1 1 0 0 soon",
        "what",
    ] {
        assert!(
            ArtRules::read(&format!("gp-art 1\n{bad}")).is_err(),
            "{bad}"
        );
    }
    assert!(ArtRules::read("gp-look 1").is_err());
}

#[test]
fn a_rule_for_a_missing_picture_is_left_out_but_a_look_for_another_build_is_refused() {
    // One dump of a game can lack a picture another has (a glyph): the rest
    // of the look still draws.
    let r = ArtRules::read(
        "gp-art 1\npic nope.png a.png 16 16 0 0\npic hero.png h.png 16 16 0 0\nheld nope.png",
    )
    .unwrap();
    let a = Art::new(r, &present()).unwrap();
    assert!(a.pics[1].is_some());
    // None of its pictures: a look made for another game.
    let r = ArtRules::read("gp-art 1\npic nope.png a.png 16 16 0 0").unwrap();
    assert!(Art::new(r, &present()).is_err());
}

/// `#+ draw_scale N` is the scale a page draws the look at when none is
/// picked: a frame carries it beside the look's own scale, and its JSON
/// says it only when it is smaller, so a look that says nothing has the
/// frame it had. One larger than the look's scale counts for nothing, and
/// one that is no whole number from 1 to 16 is a line passed over.
#[test]
fn a_look_names_the_scale_it_is_drawn_at_when_none_is_picked() {
    let p = present();
    let f = framed(Scene {
        level: Some(0),
        ..Scene::default()
    });
    let rules = "pic hero.png a/hero.png 16 18 0 -2";
    for (lines, own, drawn, json) in [
        ("scale 8", 8, 8, ""),
        ("scale 8\n#+ draw_scale 4", 8, 4, ",\"draw\":4"),
        ("#+ draw_scale 4\nscale 8", 8, 4, ",\"draw\":4"),
        ("scale 6\n#+ draw_scale 6", 6, 6, ""),
        ("scale 4\n#+ draw_scale 8", 4, 4, ""),
        ("scale 8\n#+ draw_scale 1", 8, 1, ",\"draw\":1"),
    ] {
        let a = art(&format!("{lines}\n{rules}"));
        assert!(a.rules.skipped.is_empty(), "{lines}");
        assert_eq!(a.rules.scale, own, "{lines}");
        assert_eq!(a.rules.drawn_scale(), drawn, "{lines}");
        let out = Painter::new().frame(&a, &p, &f, 224);
        assert_eq!((out.scale, out.draw), (own, drawn), "{lines}");
        assert_eq!(out.draw_json(), json, "{lines}");
    }
    for bad in ["0", "17", "4.5", "four", "", "4 8"] {
        let r = ArtRules::read(&format!("gp-art 1\nscale 8\n#+ draw_scale {bad}\n")).unwrap();
        assert_eq!(r.draw_scale, None, "{bad}");
        assert_eq!(r.skipped.len(), 1, "{bad}");
        assert_eq!(r.drawn_scale(), 8, "{bad}");
    }
    // A frame made by hand has no draw scale: its own.
    assert_eq!(ArtFrame::default().draw_json(), "");
}

#[test]
fn replaced_pictures_draw_as_art_and_the_rest_as_the_builds() {
    let p = present();
    let a = art("scale 6\npic hero.png a/hero.png 16 18 0 -2");
    let mut f = framed(Scene {
        level: Some(0),
        bodies: vec![draw(1, 40, 100), draw(2, 80, 100)],
        cut: vec![vec![], vec![[0, 0, 8, 16]]],
        ..Scene::default()
    });
    f.alpha = vec![255, 128];
    f.scene.bodies[0].as_mut().unwrap().flip_x = true;
    let out = Painter::new().frame(&a, &p, &f, 224);
    assert_eq!(out.scale, 6);
    assert_eq!(out.draws.len(), 3);
    assert_eq!(out.draws[0].src, Src::Own(0));
    assert_eq!(out.draws[0].y, -8 * ART_SUB);
    // The hero: its art, at its size and offset, drawn whole.
    let h = &out.draws[1];
    assert_eq!(h.src, Src::Art(0));
    assert_eq!(
        [h.x, h.y, h.w, h.h],
        [40 * ART_SUB, 90 * ART_SUB, 16 * ART_SUB, 18 * ART_SUB]
    );
    assert!(h.flip_x);
    assert!(h.cut.is_empty());
    // The foe: the build's picture, its cut and alpha kept.
    let e = &out.draws[2];
    assert_eq!(e.src, Src::Own(2));
    assert_eq!(e.alpha, 128);
    assert_eq!(e.cut, vec![[0, 0, 8, 16]]);
}

#[test]
fn timed_frames_follow_how_long_a_picture_has_shown() {
    let p = present();
    let a = art("pic boss.png a/stand.png 48 38 0 -5\n\
         timed boss.png 0 12 a/push.png 48 38 0 -5\n\
         timed boss.png 12 26 a/hold.png 48 38 0 -5 hide\n");
    let s = Scene {
        bodies: vec![draw(3, 10, 30)],
        ..Scene::default()
    };
    let mut pt = Painter::new();
    let mut seen = Vec::new();
    for _ in 0..30 {
        pt.step(&a, &s);
        seen.push(arts(&pt.frame(&a, &p, &framed(s.clone()), 224))[0].0);
    }
    // push for 12 frames, hold for 14, then the base picture.
    assert_eq!(seen[0], 1);
    assert_eq!(seen[11], 1);
    assert_eq!(seen[12], 2);
    assert_eq!(seen[25], 2);
    assert_eq!(seen[26], 0);
}

#[test]
fn a_timed_frame_after_another_picture_needs_it_before() {
    let p = present();
    let a = art("timed boss.png 0 99 a/after.png 48 38 0 0 after=hero.png");
    let mut pt = Painter::new();
    let one = |pic| Scene {
        bodies: vec![draw(pic, 0, 0)],
        ..Scene::default()
    };
    // boss straight away: no picture before it.
    pt.step(&a, &one(3));
    assert!(arts(&pt.frame(&a, &p, &framed(one(3)), 224)).is_empty());
    // foe, then hero, then boss: the picture before the last (hero) is foe.
    let mut pt = Painter::new();
    for pic in [2, 1, 3] {
        pt.step(&a, &one(pic));
    }
    assert!(arts(&pt.frame(&a, &p, &framed(one(3)), 224)).is_empty());
    // hero, then boss-throw, then boss: it is hero.
    let mut pt = Painter::new();
    for pic in [1, 4, 3] {
        pt.step(&a, &one(pic));
    }
    assert_eq!(arts(&pt.frame(&a, &p, &framed(one(3)), 224)).len(), 1);
}

#[test]
fn a_held_ball_is_hidden_while_the_pose_holds_it() {
    let p = present();
    let a = art("timed boss.png 0 99 a/hold.png 48 38 0 0 hide\nheld ball.png");
    let s = Scene {
        bodies: vec![draw(3, 20, 40), draw(5, 30, 50), draw(5, 120, 50)],
        ..Scene::default()
    };
    let mut pt = Painter::new();
    pt.step(&a, &s);
    let out = pt.frame(&a, &p, &framed(s), 224);
    let balls: Vec<i64> = out
        .draws
        .iter()
        .filter(|d| d.src == Src::Own(5))
        .map(|d| d.x / ART_SUB)
        .collect();
    // The ball in the boss's box isn't drawn; the one away from it is.
    assert_eq!(balls, vec![120]);
}

#[test]
fn a_face_body_turns_only_after_it_has_gone_far_enough() {
    let p = present();
    let a = art("pic bug.png a/bug.png 16 16 0 0\nface bug.png\nface_turn 6");
    let mut pt = Painter::new();
    let mut flips = Vec::new();
    // Right 5, back 2, right on: it turns once it is 6 right of where it
    // last went left (100), at 106.
    for x in [
        100, 101, 102, 103, 104, 105, 104, 103, 104, 106, 108, 110, 112,
    ] {
        let s = Scene {
            bodies: vec![draw(7, x, 50)],
            ..Scene::default()
        };
        pt.step(&a, &s);
        flips.push(pt.frame(&a, &p, &framed(s), 224).draws[0].flip_x);
    }
    assert_eq!(
        flips,
        [
            false, false, false, false, false, false, false, false, false, true, true, true, true
        ]
    );
}

#[test]
fn the_near_pose_turns_toward_the_other_body() {
    let p = present();
    let a = art("near a/yell.png 48 38 0 -5\nnear_when boss.png\nnear_other hero.png");
    // The boss at x 100, y 20: its feet at 52. The hero level with them, left.
    let s = Scene {
        bodies: vec![draw(3, 100, 20), draw(1, 60, 36)],
        ..Scene::default()
    };
    let mut pt = Painter::new();
    pt.step(&a, &s);
    let out = pt.frame(&a, &p, &framed(s), 224);
    let k = &out.draws[0];
    assert_eq!(k.src, Src::Art(0));
    assert!(k.flip_x);
    // Lower down, no yell.
    let s = Scene {
        bodies: vec![draw(3, 100, 20), draw(1, 60, 100)],
        ..Scene::default()
    };
    assert_eq!(pt.frame(&a, &p, &framed(s), 224).draws[0].src, Src::Own(3));
}

#[test]
fn elsewhere_moves_pictures_off_their_level() {
    let p = present();
    let a = art("elsewhere level.png 0 -9 foe.png");
    let on = |level| Scene {
        level: Some(level),
        bodies: vec![draw(2, 50, 60)],
        ..Scene::default()
    };
    let pt = Painter::new();
    let y = |s| {
        pt.frame(&a, &p, &framed(s), 224)
            .draws
            .iter()
            .find(|d| d.src == Src::Own(2))
            .unwrap()
            .y
            / ART_SUB
    };
    assert_eq!(y(on(0)), 52);
    assert_eq!(y(on(6)), 43);
}

#[test]
fn a_ball_landing_on_the_prop_bursts_and_is_not_drawn() {
    let p = present();
    let a = art(
        "prop level.png a/stump.png 28 200 37 18\nprop_over ball.png\nprop_burst foe.png hero.png",
    );
    let at = |y| Scene {
        level: Some(0),
        bodies: vec![draw(5, 30, y)],
        ..Scene::default()
    };
    let mut pt = Painter::new();
    pt.step(&a, &at(150));
    let out = pt.frame(&a, &p, &framed(at(150)), 224);
    assert!(out.draws.iter().any(|d| d.src == Src::Own(5)));
    // On the stump: the ball goes, a burst starts at its middle.
    pt.step(&a, &at(190));
    let out = pt.frame(&a, &p, &framed(at(190)), 224);
    assert!(!out.draws.iter().any(|d| d.src == Src::Own(5)));
    let b = out
        .draws
        .iter()
        .find(|d| d.src == Src::Own(2))
        .expect("a burst");
    assert_eq!(b.w, 26 * ART_SUB);
    // Behind the stump's box, the stump is drawn over it, clipped to it.
    let st = out
        .draws
        .iter()
        .find(|d| d.src == Src::Art(0))
        .expect("the stump over it");
    assert_eq!(
        st.clip,
        Some([30 * ART_SUB, 182 * ART_SUB, 16 * ART_SUB, 16 * ART_SUB])
    );
    // The burst plays out in 14 frames, two pictures.
    for _ in 0..14 {
        pt.step(&a, &at(190));
    }
    let out = pt.frame(&a, &p, &framed(at(190)), 224);
    assert!(!out.draws.iter().any(|d| matches!(d.src, Src::Own(1 | 2))));
}

#[test]
fn drift_rises_and_fades_on_its_level_only() {
    let p = present();
    let a = art("drift level.png 47 8 72\ndrift_art a/s.png 48 208\ndrift_at 23 0");
    let mut pt = Painter::new();
    let s = Scene {
        level: Some(0),
        ..Scene::default()
    };
    let mut alphas = Vec::new();
    for _ in 0..72 {
        pt.step(&a, &s);
        alphas.push(pt.frame(&a, &p, &framed(s.clone()), 224).draws[1].alpha);
    }
    // Faint at the ends of a rise, near 0.9 in the middle.
    assert!(alphas[0] < 20 && alphas[71] < 20, "{alphas:?}");
    assert!(alphas[35] > 220, "{alphas:?}");
    let off = Scene {
        level: Some(6),
        ..Scene::default()
    };
    assert_eq!(pt.frame(&a, &p, &framed(off), 224).draws.len(), 1);
}

#[test]
fn whole_number_sine() {
    assert_eq!(isin(0), 0);
    assert_eq!(isin(500), 1000);
    assert_eq!(isin(1000), 0);
    assert_eq!(isin(1500), -1000);
    assert!((isin(250) - 707).abs() <= 2);
}

/// Every value is the one `isin` gave from the table it had of its own
/// before it read the core's (#333).
#[test]
fn the_cores_sine_leaves_every_value_as_it_was() {
    const Q: [i64; 17] = [
        0, 98, 195, 290, 383, 471, 556, 634, 707, 773, 831, 882, 924, 957, 981, 995, 1000,
    ];
    for t in 0..2000 {
        let half = t % 1000;
        let pos = half.min(1000 - half) * 32;
        let (k, r) = ((pos / 1000) as usize, pos % 1000);
        let up = Q.get(k + 1).map_or(0, |next| (next - Q[k]) * r / 1000);
        let was = if t < 1000 { Q[k] + up } else { -(Q[k] + up) };
        assert_eq!(isin(t), was, "{t}");
        assert_eq!(isin(t - 2000), was, "{t} a turn back");
    }
}

#[test]
fn a_screen_in_place_of_the_level_draws_as_the_looks_picture() {
    let p = present();
    let a = art("pic other-level.png a/title.png 256 240 0 0");
    let s = Scene {
        level: Some(6),
        ..Scene::default()
    };
    let out = Painter::new().frame(&a, &p, &framed(s), 224);
    assert_eq!(out.draws[0].src, Src::Art(0));
    assert_eq!(out.draws[0].y, -8 * ART_SUB);
}

/// Moss Hop's shape of HUD, made up: a layer picture over the screen, a
/// glyph in the background at row 3 (y 24) and one at row 5, and a HUD
/// sprite; with a body standing across row 3.
fn hud_present() -> Present {
    let mut p = present();
    p.pictures.push(Picture {
        file: "hud.png".into(),
        size: [256, 240],
    });
    p.pictures.push(Picture {
        file: "glyph-1.png".into(),
        size: [8, 8],
    });
    p.levels = vec![crate::LevelLook {
        picture: Some(0),
        hud_layer: Some(8),
        ..Default::default()
    }];
    p
}

fn hud_scene() -> Scene {
    Scene {
        level: Some(0),
        bodies: vec![draw(1, 40, 16)],
        hud: vec![
            draw(8, 0, 0).unwrap(),
            draw(9, 40, 24).unwrap(),
            draw(9, 48, 40).unwrap(),
            draw(5, 200, 16).unwrap(),
        ],
        hud_sprites: 1,
        hud_tints: vec![(8, [1, 2, 3])],
        ..Scene::default()
    }
}

fn hud_art(text: &str) -> Art {
    Art::new(
        ArtRules::read(&format!(
            "gp-art 1\npic hero.png a/hero.png 16 32 0 -8\n{text}"
        ))
        .unwrap(),
        &hud_present(),
    )
    .unwrap()
}

/// The frame's draws as (what, clip's top and height in pixels).
fn order(f: &ArtFrame) -> Vec<(String, Option<(i64, i64)>)> {
    f.draws
        .iter()
        .map(|d| {
            let what = match d.src {
                Src::Own(8) => "layer".to_owned(),
                Src::Tint(8, _) => "tint".to_owned(),
                Src::Own(9) => format!("glyph@{}", d.y / ART_SUB),
                Src::Own(5) => "hud-sprite".to_owned(),
                Src::Own(0) => "level".to_owned(),
                Src::Art(0) => "hero".to_owned(),
                other => format!("{other:?}"),
            };
            (what, d.clip.map(|c| (c[1] / ART_SUB, c[3] / ART_SUB)))
        })
        .collect()
}

#[test]
fn added_lines_read_and_an_older_reader_passes_over_them() {
    let plain = "gp-art 1\npic hero.png a/hero.png 16 18 0 -2\n";
    let added = format!(
        "{plain}#+ hud_over 3 1 3\n#+ in top-ledge pic hero.png a/short.png 16 12 0 4\n\
         #+ in top-ledge timed hero.png 0 8 a/blink.png 16 12 0 4 every=60\n\
         #+ sparkle 3\n#+ hud_over x\n#+ in Top! pic hero.png a/x.png 1 1 0 0\n"
    );
    let r = ArtRules::read(&added).unwrap();
    assert_eq!(r.hud_over, Some(vec![1, 3]));
    assert_eq!(r.regions(), ["top-ledge"]);
    assert_eq!(r.region_pics[0].1.art.size, [16, 12]);
    assert_eq!(r.region_timed[0].1.every, 60);
    // Lines this reader can't read are passed over, with their numbers.
    let skipped: Vec<usize> = r.skipped.iter().map(|x| x.0).collect();
    assert_eq!(skipped, [6, 7, 8]);
    // The new art comes after the rest, so the others keep their numbers.
    assert_eq!(r.files(), ["a/hero.png", "a/short.png", "a/blink.png"]);
    // An older reader (gp-art 1 before these lines) reads `#+` as a note:
    // the same rules as the look without them.
    let old = ArtRules::read(plain).unwrap();
    let without = ArtRules {
        hud_over: None,
        region_pics: Vec::new(),
        region_timed: Vec::new(),
        skipped: Vec::new(),
        ..r.clone()
    };
    assert_eq!(without, old);
    // A whole-HUD line wins over rows, in either order.
    for t in ["#+ hud_over\n#+ hud_over 2", "#+ hud_over 2\n#+ hud_over"] {
        let r = ArtRules::read(&format!("gp-art 1\n{t}")).unwrap();
        assert_eq!(r.hud_over, Some(vec![]), "{t}");
    }
}

#[test]
fn the_hud_is_under_the_bodies_unless_a_line_says_it_is_over() {
    let p = hud_present();
    let f = framed(hud_scene());
    let names = |v: Vec<(String, Option<(i64, i64)>)>| -> Vec<String> {
        v.into_iter()
            .map(|(w, c)| match c {
                None => w,
                Some((y, h)) => format!("{w}[{y}+{h}]"),
            })
            .collect()
    };
    // The default, as every look before the line: the HUD's layer, its
    // tints and its text, then the bodies, then the HUD's sprites.
    let a = hud_art("");
    let fr = Painter::new().frame(&a, &p, &f, 224);
    assert_eq!(
        names(order(&fr)),
        [
            "level",
            "layer",
            "tint",
            "glyph@24",
            "glyph@40",
            "hero",
            "hud-sprite"
        ]
    );
    // Over: the bodies first, then the HUD whole.
    let a = hud_art("#+ hud_over");
    let fr = Painter::new().frame(&a, &p, &f, 224);
    assert_eq!(
        names(order(&fr)),
        [
            "level",
            "hero",
            "layer",
            "tint",
            "glyph@24",
            "glyph@40",
            "hud-sprite"
        ]
    );
    // Row 3 only (y 24 to 32 on the screen, and in this window): the layer
    // and its tints in two bands under the bodies and one over them, the
    // text by its row.
    let a = hud_art("#+ hud_over 3");
    let fr = Painter::new().frame(&a, &p, &f, 224);
    let far = FAR;
    assert_eq!(
        names(order(&fr)),
        [
            "level".to_owned(),
            format!("layer[{}+{}]", -far, far + 24),
            format!("layer[32+{}]", far - 32),
            format!("tint[{}+{}]", -far, far + 24),
            format!("tint[32+{}]", far - 32),
            "glyph@40".to_owned(),
            "hero".to_owned(),
            "layer[24+8]".to_owned(),
            "tint[24+8]".to_owned(),
            "glyph@24".to_owned(),
            "hud-sprite".to_owned(),
        ]
    );
    // Rows next to each other make one band.
    assert_eq!(hud_bands(Some(&[2, 3, 6])).0, [(16, 32), (48, 56)]);
    assert_eq!(
        hud_bands(Some(&[2, 3, 6])).1,
        [(-FAR, 16), (32, 48), (56, FAR)]
    );
}

#[test]
fn a_pose_by_place_shows_only_in_its_region() {
    let p = present();
    let rules = "pic hero.png a/hero.png 16 32 0 -16\n\
         #+ in top-ledge pic hero.png a/short.png 16 12 0 4\n\
         #+ in top-ledge timed hero.png 0 4 a/blink.png 16 12 0 4\n";
    let mut a = art(rules);
    let at = |a: &Art, painter: &Painter, x: i64, y: i64, level: u32| {
        let f = framed(Scene {
            level: Some(level),
            bodies: vec![draw(1, x, y)],
            ..Scene::default()
        });
        let fr = painter.frame(a, &p, &f, 224);
        arts(&fr)[0].0
    };
    let mut painter = Painter::new();
    // Before the kit's regions are given, no `in` line holds.
    assert_eq!(at(&a, &painter, 40, 20, 0), 0);
    a.set_regions(
        &p,
        &[Region {
            name: "top-ledge".into(),
            level: "level.png".into(),
            rect: [32, 16, 64, 24],
        }],
    );
    // The body's feet (x 48, y 35) on the ledge: its first four frames
    // the timed pose, then the region's picture.
    let s = Scene {
        level: Some(0),
        bodies: vec![draw(1, 40, 20)],
        ..Scene::default()
    };
    painter.step(&a, &s);
    assert_eq!(at(&a, &painter, 40, 20, 0), 2);
    for _ in 0..4 {
        painter.step(&a, &s);
    }
    assert_eq!(at(&a, &painter, 40, 20, 0), 1);
    // Off it, below it, or on another level: the full picture.
    assert_eq!(at(&a, &painter, 120, 20, 0), 0);
    assert_eq!(at(&a, &painter, 40, 40, 0), 0);
    assert_eq!(at(&a, &painter, 40, 20, 6), 0);
    // A region the kit doesn't name: never.
    a.set_regions(&p, &[]);
    assert_eq!(at(&a, &painter, 40, 20, 0), 0);
}

/// A `#+ on SCREEN` rule holds on that screen (and a board's stage of it,
/// `SCREEN-N`) and the plain rule on every other: a drink's liquid drawn
/// one way in a room where the bartender stands mirrored and the other way
/// in the rest.
#[test]
fn a_rule_on_a_screen_holds_there_and_the_plain_one_elsewhere() {
    let pic = |f: &str, w, h| Picture {
        file: f.into(),
        size: [w, h],
    };
    let p = Present {
        pictures: vec![
            pic("screen_saloon", 512, 480),
            pic("screen_park", 512, 480),
            pic("screen_park-1", 512, 480),
            pic("sprite-beer-15", 32, 32),
            pic("sprite-man-1", 32, 32),
        ],
        ..Present::default()
    };
    let text = "gp-art 1\nscale 2\n\
        pic sprite-beer-15 a/beer.png 32 32 0 0\n\
        also sprite-man-1 a/mug.png 8 8 20 4\n\
        #+ on screen_park pic sprite-beer-15 a/beer-left.png 32 32 -10 0\n\
        #+ on screen_park also sprite-man-1 a/mug-left.png 8 8 2 4\n\
        #+ on screen_saloon screen_park timed sprite-man-1 0 2 a/blink.png 32 32 0 0\n\
        #+ on pic sprite-beer-15 a/x.png 1 1 0 0\n";
    let r = ArtRules::read(text).unwrap();
    assert_eq!(r.on_screen.len(), 3);
    assert_eq!(r.on_screen[2].screens, ["screen_saloon", "screen_park"]);
    // An `on` with no screen is passed over.
    assert_eq!(r.skipped.iter().map(|x| x.0).collect::<Vec<_>>(), [8]);
    // The screens are names the build must have.
    assert_eq!(
        r.passed_over(&["sprite-beer-15", "sprite-man-1"]),
        ["screen_park", "screen_saloon"]
    );
    let a = Art::new(r, &p).unwrap();
    let file = |n: &str| a.files.iter().position(|f| f == n).unwrap() as u32;
    let on = |level: u32, painter: &Painter| {
        let f = framed(Scene {
            level: Some(level),
            bodies: vec![draw(3, 100, 100), draw(4, 200, 100)],
            ..Scene::default()
        });
        arts(&painter.frame(&a, &p, &f, 224))
    };
    let old = Painter::new();
    let mut painter = Painter::new();
    // Past the timed frames: the screen's own beer and mug in the park and
    // in its stage, the plain ones in the saloon.
    for _ in 0..3 {
        painter.step(
            &a,
            &Scene {
                level: Some(0),
                bodies: vec![draw(3, 100, 100), draw(4, 200, 100)],
                ..Scene::default()
            },
        );
    }
    for level in [1, 2] {
        assert_eq!(
            on(level, &painter),
            [
                (file("a/beer-left.png"), 90, 92),
                (file("a/mug-left.png"), 202, 96)
            ],
            "level {level}"
        );
    }
    assert_eq!(
        on(0, &painter),
        [(file("a/beer.png"), 100, 92), (file("a/mug.png"), 220, 96)]
    );
    // A timed rule on both screens holds on each, before the rest.
    for level in [0, 1] {
        assert_eq!(on(level, &old)[1].0, file("a/blink.png"), "level {level}");
    }
}

/// `#+ on SCREEN... x=LO-HI pic ...` holds only while the body's left edge
/// is at board x LO to HI: a room with kegs at both ends, where the
/// bartender drinks facing each way. An `also` or `under` line with `x=`,
/// or a backwards range, is passed over.
#[test]
fn an_on_rule_with_x_holds_only_in_that_part_of_the_screen() {
    let p = Present {
        pictures: vec![
            pic_of("screen_club", 512, 480),
            pic_of("sprite-beer-15", 32, 32),
        ],
        ..Present::default()
    };
    let text = "gp-art 1\nscale 2\n\
        pic sprite-beer-15 a/beer.png 32 32 0 0\n\
        #+ on screen_club x=0-255 pic sprite-beer-15 a/beer-left.png 32 32 0 0\n\
        #+ on screen_club x=0-9 also sprite-beer-15 a/y.png 8 8 0 0\n\
        #+ on screen_club x=9-0 pic sprite-beer-15 a/z.png 8 8 0 0\n";
    let r = ArtRules::read(text).unwrap();
    assert_eq!(r.on_screen.len(), 1);
    assert_eq!(r.on_screen[0].xs, Some([0, 255]));
    assert_eq!(r.on_screen[0].screens, ["screen_club"]);
    assert_eq!(r.skipped.iter().map(|x| x.0).collect::<Vec<_>>(), [5, 6]);
    let a = Art::new(r, &p).unwrap();
    let file = |n: &str| a.files.iter().position(|f| f == n).unwrap() as u32;
    let at = |x: i64| {
        let f = framed(Scene {
            level: Some(0),
            bodies: vec![draw(1, x, 100)],
            ..Scene::default()
        });
        arts(&Painter::new().frame(&a, &p, &f, 224))[0].0
    };
    assert_eq!(at(126), file("a/beer-left.png"));
    assert_eq!(at(255), file("a/beer-left.png"));
    assert_eq!(at(328), file("a/beer.png"));
}

fn pic_of(f: &str, w: u32, h: u32) -> Picture {
    Picture {
        file: f.into(),
        size: [w, h],
    }
}

/// `#+ with PICTURE... pic|also ...`: a part two figures share (ball.png
/// beside hero.png in one, beside foe.png in the other) is the look's
/// picture, with its `also`, only in the figure that shows hero.png; the
/// other figure's part is the build's own, as is the part of a body that
/// is a figure alone. A `with` naming a picture the build hasn't got never
/// holds, and the name is passed over (row
/// pic-for-a-shared-part-by-its-figure).
#[test]
fn a_with_rule_holds_only_while_its_figure_draws_one_of_its_pictures() {
    let p = present();
    let text = "gp-art 1\nscale 2\n\
        pic hero.png a/hero.png 16 16 0 0\n\
        #+ with hero.png bug.png pic ball.png a/hand.png 16 16 0 -2\n\
        #+ with hero.png also ball.png a/mug.png 8 8 2 0\n\
        #+ with nope.png pic foe.png a/x.png 16 16 0 0\n\
        #+ with pic ball.png a/y.png 16 16 0 0\n";
    let r = ArtRules::read(text).unwrap();
    assert_eq!(r.with_figure.len(), 3);
    assert_eq!(r.with_figure[0].pictures, ["hero.png", "bug.png"]);
    // A `with` naming no picture is passed over.
    assert_eq!(r.skipped.iter().map(|x| x.0).collect::<Vec<_>>(), [7]);
    assert_eq!(
        r.passed_over(&["hero.png", "ball.png", "foe.png", "bug.png"]),
        ["nope.png"]
    );
    let a = Art::new(r, &p).unwrap();
    let file = |n: &str| a.files.iter().position(|f| f == n).unwrap() as u32;
    // Bodies 0 and 1 one figure (hero and its ball), 2 and 3 another (foe
    // and its ball).
    let scene = |figure: Vec<usize>| Scene {
        level: Some(0),
        bodies: vec![
            draw(1, 40, 100),
            draw(5, 56, 100),
            draw(2, 140, 100),
            draw(5, 156, 100),
        ],
        figure,
        ..Scene::default()
    };
    let out = Painter::new().frame(&a, &p, &framed(scene(vec![0, 0, 2, 2])), 224);
    assert_eq!(
        arts(&out),
        [
            (file("a/hero.png"), 40, 92),
            (file("a/hand.png"), 56, 90),
            (file("a/mug.png"), 58, 92),
        ]
    );
    let own: Vec<(u32, usize)> = out
        .draws
        .iter()
        .filter_map(|d| match (d.src, d.of) {
            (Src::Own(pic), Of::Body(i)) => Some((pic, i)),
            _ => None,
        })
        .collect();
    assert_eq!(own, [(2, 2), (5, 3)], "the other figure is the build's");
    // Each body a figure of its own: no ball shows hero.png with it.
    let alone = Painter::new().frame(&a, &p, &framed(scene(Vec::new())), 224);
    assert_eq!(arts(&alone), [(file("a/hero.png"), 40, 92)]);
}

/// A `#+ with` picture written `NAME*N` holds while at least N of the
/// figure's bodies show it: a drink's beer follows the count of bands the
/// board draws, however fast the guest drinks (the owner, 2026-12-04: 'on a
/// quick drink it looks wrong', with lines timed at one pace).
#[test]
fn a_counted_with_picture_holds_while_that_many_show() {
    let p = present();
    let text = "gp-art 1\nscale 2\n\
        #+ with ball.png*2 also hero.png a/two.png 8 8 0 0\n\
        #+ with ball.png*1 also hero.png a/one.png 8 8 0 0\n";
    let r = ArtRules::read(text).unwrap();
    assert_eq!(r.with_figure[0].pictures, ["ball.png"]);
    assert_eq!(r.with_figure[0].counts, [2]);
    assert!(
        ArtRules::read("gp-art 1\n#+ with ball.png*0 also hero.png a/x.png 8 8 0 0\n")
            .unwrap()
            .skipped
            .len()
            == 1
    );
    let a = Art::new(r, &p).unwrap();
    let file = |n: &str| a.files.iter().position(|f| f == n).unwrap() as u32;
    let shown = |balls: usize| {
        let mut bodies = vec![draw(1, 40, 100)];
        bodies.extend((0..balls).map(|k| draw(5, 52, 100 - 2 * k as i64)));
        let scene = Scene {
            level: Some(0),
            figure: vec![0; bodies.len()],
            bodies,
            ..Scene::default()
        };
        let out = Painter::new().frame(&a, &p, &framed(scene), 224);
        let mut got: Vec<u32> = arts(&out).into_iter().map(|x| x.0).collect();
        got.sort_unstable();
        got
    };
    assert_eq!(shown(0), Vec::<u32>::new());
    assert_eq!(shown(1), [file("a/one.png")]);
    let mut both = vec![file("a/one.png"), file("a/two.png")];
    both.sort_unstable();
    assert_eq!(shown(2), both);
    assert_eq!(shown(3), both);
    // Counted at an offset (`+12`): only the balls 12 right of the body,
    // of any figure, count; two drinkers 2 apart on a crowded level each
    // keep their own.
    let r = ArtRules::read(
        "gp-art 1\nscale 2\n#+ with ball.png*2+12 also hero.png a/two.png 8 8 0 0\n",
    )
    .unwrap();
    assert_eq!(r.with_figure[0].at, [Some(12)]);
    let a = Art::new(r, &p).unwrap();
    let two = a.files.iter().position(|f| f == "a/two.png").unwrap() as u32;
    let near = |xs: &[i64]| {
        let mut bodies = vec![draw(1, 40, 100), draw(1, 42, 100)];
        bodies.extend(
            xs.iter()
                .enumerate()
                .map(|(k, x)| draw(5, *x, 100 - 2 * (k as i64 % 2))),
        );
        let scene = Scene {
            level: Some(0),
            figure: (0..bodies.len()).collect(),
            bodies,
            ..Scene::default()
        };
        let out = Painter::new().frame(&a, &p, &framed(scene), 224);
        arts(&out)
            .into_iter()
            .filter(|d| d.0 == two)
            .map(|d| d.1)
            .collect::<Vec<_>>()
    };
    assert_eq!(near(&[52, 52, 54, 54]), [40, 42]);
    assert_eq!(near(&[54, 54]), [42]);
    assert_eq!(near(&[52, 54]), Vec::<i64>::new());
    // Counted at an offset down as well (`+0+6`): a ball holds only with
    // another exactly 6 below it at its own x, so of a stack 2 apart the
    // lowest three don't.
    let r = ArtRules::read(
        "gp-art 1\nscale 2\n#+ with ball.png*1+0+6 also ball.png a/two.png 8 8 0 0\n",
    )
    .unwrap();
    assert_eq!(r.with_figure[0].at, [Some(0)]);
    assert_eq!(r.with_figure[0].at_y, [Some(6)]);
    let a = Art::new(r, &p).unwrap();
    let two = a.files.iter().position(|f| f == "a/two.png").unwrap() as u32;
    let stack = |n: i64| {
        let bodies: Vec<_> = (0..n).map(|k| draw(5, 52, 100 - 2 * k)).collect();
        let scene = Scene {
            level: Some(0),
            figure: (0..bodies.len()).collect(),
            bodies,
            ..Scene::default()
        };
        let out = Painter::new().frame(&a, &p, &framed(scene), 224);
        arts(&out).into_iter().filter(|d| d.0 == two).count()
    };
    assert_eq!(stack(3), 0);
    assert_eq!(stack(4), 1);
    assert_eq!(stack(6), 3);
    // Joined by `&`: both must hold. Balls 12 right count only with a foe
    // 20 right too (a drinker's bands with his glass on the same side).
    let r = ArtRules::read(
        "gp-art 1\nscale 2\n#+ with ball.png*1+12&foe.png*1+20 also hero.png a/two.png 8 8 0 0\n",
    )
    .unwrap();
    assert_eq!(r.with_figure[0].group, [0, 0]);
    let a = Art::new(r, &p).unwrap();
    let two = a.files.iter().position(|f| f == "a/two.png").unwrap() as u32;
    let with = |others: Vec<Option<Draw>>| {
        let mut bodies = vec![draw(1, 40, 100)];
        bodies.extend(others);
        let scene = Scene {
            level: Some(0),
            figure: (0..bodies.len()).collect(),
            bodies,
            ..Scene::default()
        };
        let out = Painter::new().frame(&a, &p, &framed(scene), 224);
        arts(&out).iter().any(|d| d.0 == two)
    };
    assert!(with(vec![draw(5, 52, 100), draw(2, 60, 100)]));
    assert!(!with(vec![draw(5, 52, 100)]));
    assert!(!with(vec![draw(2, 60, 100)]));
    // A group naming a picture the build hasn't got never holds.
    let r = ArtRules::read(
        "gp-art 1\nscale 2\n#+ with ball.png*1+12&nope.png*1+20 also hero.png a/two.png 8 8 0 0\n",
    )
    .unwrap();
    let a2 = Art::new(r, &p).unwrap();
    let scene = Scene {
        level: Some(0),
        figure: vec![0, 1],
        bodies: vec![draw(1, 40, 100), draw(5, 52, 100)],
        ..Scene::default()
    };
    assert!(arts(&Painter::new().frame(&a2, &p, &framed(scene), 224)).is_empty());
}

/// An `also` picture is drawn with a body while it shows its build, over
/// the body and turned with it; another pose draws none. It is a file of
/// its own: a `pic` before it doesn't take its place.
#[test]
fn an_also_picture_comes_with_its_pose() {
    let p = present();
    let a = art("scale 6\npic bug.png a/first.png 8 8 0 0\nalso hero.png a/lever.png 8 8 4 -6");
    assert_eq!(a.files, ["a/first.png", "a/lever.png"]);
    let mut f = framed(Scene {
        level: Some(0),
        bodies: vec![draw(1, 40, 100), draw(2, 80, 100)],
        ..Scene::default()
    });
    f.scene.bodies[0].as_mut().unwrap().flip_x = true;
    let out = Painter::new().frame(&a, &p, &f, 224);
    assert_eq!(out.draws.len(), 4);
    assert_eq!(out.draws[1].src, Src::Own(1));
    let e = &out.draws[2];
    assert_eq!(e.src, Src::Art(1));
    // Turned with the body about the body's own picture: 4 from its left
    // edge unturned is 4 from its right edge turned.
    let body = &out.draws[1];
    assert_eq!(
        [e.x, e.y, e.w, e.h],
        [
            body.x + body.w - (4 + 8) * ART_SUB,
            86 * ART_SUB,
            8 * ART_SUB,
            8 * ART_SUB
        ]
    );
    assert!(e.flip_x);
    assert_eq!(out.draws[3].src, Src::Own(2));
    // Unturned, it stands at its offset from the body's left edge.
    f.scene.bodies[0].as_mut().unwrap().flip_x = false;
    let out = Painter::new().frame(&a, &p, &f, 224);
    assert_eq!(out.draws[2].x, 44 * ART_SUB);
}

/// An `also` line reads its range: none is every frame, `from` and `to`
/// alone are from the first frame and without end, and `#+ also` and
/// `#+ on SCREEN... also` take the same options. A word that is no option
/// is refused, on a `#+` line passed over.
#[test]
fn an_also_line_reads_the_frames_it_is_drawn_on() {
    let r = ArtRules::read(
        "gp-art 1\n\
         also hero.png a/lever.png 8 8 4 -6\n\
         also hero.png a/full.png 8 8 4 -6 to=20\n\
         also hero.png a/half.png 8 8 4 -6 from=20 to=40 every=90\n\
         also hero.png a/dry.png 8 8 4 -6 from=40\n\
         #+ also foe.png a/hat.png 8 8 0 -8 from=3 to=5\n\
         #+ on level.png also foe.png a/cap.png 8 8 0 -8 from=5 to=7\n\
         #+ also foe.png a/hat.png 8 8 0 -8 soon\n",
    )
    .unwrap();
    let ranges: Vec<_> = r.also.iter().map(|a| (a.from, a.to, a.every)).collect();
    assert_eq!(
        ranges,
        [
            (0, u64::MAX, 0),
            (0, 20, 0),
            (20, 40, 90),
            (40, u64::MAX, 0),
            (3, 5, 0)
        ]
    );
    assert_eq!(r.also[4].build, "foe.png");
    let OnRule::Also(on) = &r.on_screen[0].rule else {
        panic!("{:?}", r.on_screen[0].rule);
    };
    assert_eq!((on.from, on.to, on.every), (5, 7, 0));
    assert_eq!(r.skipped.iter().map(|x| x.0).collect::<Vec<_>>(), [8]);
    for bad in [
        "also hero.png a/full.png 8 8 4 -6 soon",
        "also hero.png a/full.png 8 8 4 -6 from=late",
        "also hero.png a/full.png 8 8 4 -6 wait=3",
    ] {
        assert!(
            ArtRules::read(&format!("gp-art 1\n{bad}")).is_err(),
            "{bad}"
        );
    }
}

/// An `also` picture with a range is drawn only while its body has shown
/// the picture that long, the frames a `timed` rule counts, so lines with
/// ranges that follow each other are an overlay that changes while the
/// body's own picture stays; with `every` it repeats on the look's clock.
/// One with no range is drawn on every frame, and a body that shows the
/// picture again starts its ranges over.
#[test]
fn an_also_picture_with_a_range_follows_how_long_its_pose_has_shown() {
    let p = present();
    let a = art("also hero.png a/full.png 8 8 4 -6 to=2\n\
         also hero.png a/half.png 8 8 4 -6 from=2 to=4\n\
         #+ also hero.png a/froth.png 8 8 4 -12 from=1 to=3 every=4\n\
         also foe.png a/hat.png 8 8 0 -8");
    assert_eq!(
        a.files,
        ["a/full.png", "a/half.png", "a/froth.png", "a/hat.png"]
    );
    let scene = |hero: u32| Scene {
        level: Some(0),
        bodies: vec![draw(hero, 40, 100), draw(2, 80, 100)],
        ..Scene::default()
    };
    let mut pt = Painter::new();
    let mut seen = Vec::new();
    // Six frames of the hero's picture, one of another, then it again.
    for hero in [1, 1, 1, 1, 1, 1, 7, 1] {
        let s = scene(hero);
        pt.step(&a, &s);
        let out = pt.frame(&a, &p, &framed(s), 224);
        // The bodies keep their own pictures throughout.
        for own in [hero, 2] {
            assert!(out.draws.iter().any(|d| d.src == Src::Own(own)), "{own}");
        }
        seen.push(arts(&out).iter().map(|d| d.0).collect::<Vec<_>>());
    }
    assert_eq!(
        seen,
        [
            vec![0, 2, 3],
            vec![0, 2, 3],
            vec![1, 3],
            vec![1, 3],
            vec![2, 3],
            vec![2, 3],
            vec![3],
            vec![0, 3]
        ]
    );
}

/// A `#+ under` line draws its stage piece once under each body of its
/// entity, by the middle of the body's picture box and its bottom row,
/// never turned, the piece its cycle has on the game's frame; another
/// entity's body gets none. A `#+ on` before it keeps it to those screens.
/// Lines it can't read are passed over.
#[test]
fn an_under_piece_follows_its_entitys_bodies_on_its_own_cycle() {
    let pic = |f: &str, w, h| Picture {
        file: f.into(),
        size: [w, h],
    };
    let p = Present {
        pictures: vec![
            pic("screen_a", 512, 480),
            pic("screen_b", 512, 480),
            pic("screen_b-1", 512, 480),
            pic("sprite-hero-41", 32, 32),
            pic("sprite-hero-1c2", 32, 32),
            pic("sprite-hero-cap-41", 32, 32),
            pic("sprite-foe-41", 32, 32),
        ],
        ..Present::default()
    };
    assert!(of_entity("sprite-hero-41", "hero"));
    assert!(of_entity("sprite-hero-cap-41", "hero-cap"));
    assert!(!of_entity("sprite-hero-cap-41", "hero"));
    assert!(!of_entity("sprite-hero-", "hero"));
    assert!(!of_entity("hero-41", "hero"));
    let head = "gp-art 1\nscale 2\nstage 2 0 0 0 0 0 0\n\
        stage_piece disc-a a/disc-a.png 48 16\n\
        stage_piece disc-b a/disc-b.png 40 12\n\
        stage_piece glow a/glow.png 20 20\n";
    let text = format!(
        "{head}#+ under hero 3 -4 disc-a:2 disc-b:3\n\
         #+ on screen_b under foe 0 0 glow:1\n\
         #+ under hero 0 0 lost:1\n\
         #+ under hero 0 0\n\
         #+ under hero 0 0 disc-a:0\n\
         #+ under hero x 0 disc-a:1\n\
         #+ on under hero 0 0 disc-a:1\n\
         #+ on screen_zz under hero 0 0 disc-a:1\n"
    );
    let r = ArtRules::read(&text).unwrap();
    // Without steps, with a step of no frames, with a word that isn't a
    // number, with `on` and no screen: passed over.
    assert_eq!(
        r.skipped.iter().map(|x| x.0).collect::<Vec<_>>(),
        [10, 11, 12, 13]
    );
    assert_eq!(r.under.len(), 4);
    assert_eq!(
        r.under[0],
        Under {
            entity: "hero".into(),
            offset: [3, -4],
            cycle: vec![("disc-a".into(), 2), ("disc-b".into(), 3)],
            screens: vec![],
            line: 7,
        }
    );
    assert_eq!(r.under[1].screens, ["screen_b"]);
    // An `on` line's screens are names the build must have.
    assert_eq!(
        r.passed_over(&["screen_a", "screen_b", "sprite-hero-41"]),
        ["screen_zz"]
    );
    let a = Art::new(r, &p).unwrap();
    let file = |n: &str| a.files.iter().position(|f| f == n).unwrap() as u32;
    // Two of the hero's bodies (the first turned), one of another entity
    // whose name starts the same, and a foe.
    let mut bodies = vec![
        draw(3, 100, 200),
        draw(4, 300, 80),
        draw(5, 10, 10),
        draw(6, 400, 300),
    ];
    bodies[0].as_mut().unwrap().flip_x = true;
    let u = ART_SUB;
    let at = |level: u32, frame: u64| -> Vec<(u32, [i64; 4], bool)> {
        a.under_draws(&bodies, Some(level), frame, [0, 0])
            .iter()
            .map(|d| {
                let Src::Art(f) = d.src else {
                    panic!("{:?}", d.src)
                };
                assert_eq!((d.of, d.clip, d.alpha), (Of::Other, None, 255));
                (f, [d.x, d.y, d.w, d.h], d.flip_x)
            })
            .collect()
    };
    // Frame 0, disc-a: 48 by 16 stage pixels at scale 2 is 24 by 8 on the
    // screen. Its middle 3 right of the box's middle (100 + 16), its top 4
    // above the box's bottom (200 + 32). One for each hero, none turned,
    // none for the others (the piece named `lost` has no stage_piece).
    let a_at = |x: i64, y: i64| [(x + 16 + 3 - 12) * u, (y + 32 - 4) * u, 24 * u, 8 * u];
    assert_eq!(
        at(0, 0),
        [
            (file("a/disc-a.png"), a_at(100, 200), false),
            (file("a/disc-a.png"), a_at(300, 80), false)
        ]
    );
    // Frame 2, disc-b: 20 by 6 on the screen, by the same middle and top.
    let b_at = |x: i64, y: i64| [(x + 16 + 3 - 10) * u, (y + 32 - 4) * u, 20 * u, 6 * u];
    assert_eq!(
        at(0, 2),
        [
            (file("a/disc-b.png"), b_at(100, 200), false),
            (file("a/disc-b.png"), b_at(300, 80), false)
        ]
    );
    // The cycle by the game's frame, round in 5.
    let files: Vec<u32> = (0..7).map(|f| at(0, f)[0].0).collect();
    let (da, db) = (file("a/disc-a.png"), file("a/disc-b.png"));
    assert_eq!(files, [da, da, db, db, db, da, da]);
    // The foe's glow on screen_b and on a board's stage of it only, after
    // the heroes' discs (the order of the lines).
    for level in [1, 2] {
        let d = at(level, 0);
        assert_eq!(d.len(), 3, "level {level}");
        assert_eq!(
            d[2],
            (
                file("a/glow.png"),
                [(400 + 16 - 5) * u, (300 + 32) * u, 10 * u, 10 * u],
                false
            )
        );
    }
    // From a window's corner, moved with it.
    let d = a.under_draws(&bodies, Some(0), 0, [-8, 5]);
    assert_eq!([d[0].x, d[0].y], [a_at(92, 205)[0], a_at(92, 205)[1]]);
    // No level picture: the plain lines hold, the `on` line doesn't.
    assert_eq!(a.under_draws(&bodies, None, 0, [0, 0]).len(), 2);
    // Before the `stage` line it has no pieces to draw: passed over.
    let r = ArtRules::read("gp-art 1\n#+ under hero 0 0 disc-a:1\n").unwrap();
    assert_eq!(r.skipped.len(), 1);
    assert!(r.under.is_empty());
}

/// `#+ when COUNTER CMP VALUE... pic|timed|also ...`: a body's picture is
/// the first `when` line's whose tests all hold on the model's counters,
/// its `when` `also` with it, and the plain picture and `also` on every
/// other frame, with a runtime that gives no counters and with a counter
/// the model hasn't got. A line with no test, half a test, a comparison
/// that is not one, a value that is no number or no rule is passed over.
#[test]
fn a_when_rule_holds_while_its_counters_tests_do() {
    let p = present();
    let text = "gp-art 1\nscale 2\n\
        pic hero.png a/hero.png 16 16 0 0\n\
        also hero.png a/hat.png 8 8 4 -8\n\
        #+ when shown == 1 pic hero.png a/hero-1.png 16 16 0 0\n\
        #+ when shown >= 2 round != 0 pic hero.png a/hero-2r.png 16 16 2 0\n\
        #+ when shown >= 2 pic hero.png a/hero-2.png 16 16 0 0\n\
        #+ when shown == 3 also hero.png a/crown.png 8 8 4 -8\n\
        #+ when pic == 7 timed hero.png 0 2 a/blink.png 16 16 0 0\n\
        #+ when nothing == 0 pic hero.png a/never.png 16 16 0 0\n\
        #+ when pic hero.png a/x.png 16 16 0 0\n\
        #+ when shown == pic hero.png a/x.png 16 16 0 0\n\
        #+ when shown = 1 pic hero.png a/x.png 16 16 0 0\n\
        #+ when shown == one pic hero.png a/x.png 16 16 0 0\n\
        #+ when shown == 1\n\
        #+ when shown == 1 held hero.png\n\
        #+ when shown == 1 pic nobody.png a/nobody.png 16 16 0 0\n";
    let r = ArtRules::read(text).unwrap();
    assert_eq!(r.when_counters.len(), 7);
    assert_eq!(
        r.when_counters[1].when,
        [
            ("shown".to_owned(), ">=".to_owned(), 2),
            ("round".to_owned(), "!=".to_owned(), 0)
        ]
    );
    assert_eq!(r.when_counters[1].rule.build(), "hero.png");
    // A counter may be named as a rule's word is.
    assert_eq!(r.when_counters[4].when[0].0, "pic");
    assert!(matches!(r.when_counters[4].rule, OnRule::Timed(_)));
    assert_eq!(
        r.skipped.iter().map(|x| x.0).collect::<Vec<_>>(),
        [11, 12, 13, 14, 15, 16]
    );
    assert_eq!(r.when_names(), ["shown", "round", "pic", "nothing"]);
    // The picture a `when` line draws for is a name the build must have,
    // and its art is a file the look loads.
    assert_eq!(r.passed_over(&["hero.png"]), ["nobody.png"]);
    assert!(r.files().contains(&"a/hero-2r.png".to_owned()));
    let a = Art::new(r, &p).unwrap();
    let file = |n: &str| a.files.iter().position(|f| f == n).unwrap() as u32;
    let f = framed(Scene {
        level: Some(0),
        bodies: vec![draw(1, 100, 100)],
        ..Scene::default()
    });
    // The model's counters: `nothing` is not one of them.
    let at = |shown: i64, round: i64, pic: i64, painter: &Painter| {
        let holds = |c: &str, cmp: &str, v: i64| {
            let x = match c {
                "shown" => shown,
                "round" => round,
                "pic" => pic,
                _ => return false,
            };
            cmp_holds(cmp, x, v)
        };
        arts(&painter.frame_when(&a, &p, &f, 224, &holds))
    };
    let mut old = Painter::new();
    for _ in 0..3 {
        old.step(&a, &f.scene);
    }
    let (hero, hat) = (file("a/hero.png"), file("a/hat.png"));
    // No test holds: the plain picture and its plain `also`.
    assert_eq!(at(0, 0, 0, &old), [(hero, 100, 92), (hat, 104, 84)]);
    assert_eq!(
        at(1, 0, 0, &old),
        [(file("a/hero-1.png"), 100, 92), (hat, 104, 84)]
    );
    // Two lines hold: the first in the file.
    assert_eq!(at(2, 1, 0, &old)[0], (file("a/hero-2r.png"), 102, 92));
    assert_eq!(at(2, 0, 0, &old)[0], (file("a/hero-2.png"), 100, 92));
    // Its `when` `also` in place of the plain one.
    assert_eq!(
        at(3, 0, 0, &old),
        [
            (file("a/hero-2.png"), 100, 92),
            (file("a/crown.png"), 104, 84)
        ]
    );
    // A timed `when` rule holds in its frames only, then the next rule.
    assert_eq!(at(0, 0, 7, &Painter::new())[0].0, file("a/blink.png"));
    assert_eq!(at(0, 0, 7, &old)[0].0, hero);
    // A runtime that gives no counters draws as if no test held.
    assert_eq!(
        arts(&old.frame(&a, &p, &f, 224)),
        [(hero, 100, 92), (hat, 104, 84)]
    );
    // A look without `when` lines numbers its files as it did.
    assert_eq!((hero, hat), (0, 1));
}

/// A `#+ when` rule comes before a `#+ on` rule of the same picture, and
/// a picture with `when` lines alone is the build's own while none holds.
#[test]
fn a_when_rule_comes_before_the_others_and_needs_no_plain_line() {
    let p = present();
    let text = "gp-art 1\nscale 2\n\
        pic foe.png a/foe.png 16 16 0 0\n\
        #+ on level.png pic foe.png a/foe-here.png 16 16 0 0\n\
        #+ when bars > 1 pic foe.png a/foe-late.png 16 16 0 0\n\
        #+ when bars > 1 pic hero.png a/hero-late.png 16 16 0 0\n";
    let a = Art::new(ArtRules::read(text).unwrap(), &p).unwrap();
    let file = |n: &str| a.files.iter().position(|f| f == n).unwrap() as u32;
    let f = framed(Scene {
        level: Some(0),
        bodies: vec![draw(1, 10, 100), draw(2, 100, 100)],
        ..Scene::default()
    });
    let at = |bars: i64| {
        let holds = |c: &str, cmp: &str, v: i64| c == "bars" && cmp_holds(cmp, bars, v);
        Painter::new().frame_when(&a, &p, &f, 224, &holds)
    };
    assert_eq!(
        arts(&at(2)),
        [
            (file("a/hero-late.png"), 10, 92),
            (file("a/foe-late.png"), 100, 92)
        ]
    );
    let early = at(1);
    assert_eq!(arts(&early), [(file("a/foe-here.png"), 100, 92)]);
    assert!(early.draws.iter().any(|d| d.src == Src::Own(1)));
}

/// The sprite lines (issue 169): a sprite, its anchor, its inputs, its
/// frames and its slots, a slot added on a slot by its path; a line that
/// names a sprite or slot not given before it, an input twice, a frame 0
/// or an option it can't read is passed over as any unreadable `#+` line.
#[test]
fn sprite_lines_are_read_and_a_wrong_one_passed_over() {
    let r = ArtRules::read(
        "gp-art 1\n\
         #+ sprite beer\n#+ sprite_frame beer 2 a/beer-2.png 48 32 0 0\n\
         #+ sprite mug\n#+ sprite_frame mug 1 a/mug.png 48 32 -32 0\n\
         #+ sprite guest depth -1\n#+ sprite_anchor guest hero.png boss.png\n\
         #+ sprite_input guest holding pose boss.png\n\
         #+ sprite_input guest glass claim ball.png at 32 0..0 left -32\n\
         #+ sprite_input guest bands count foe.png at 12 -16..0\n\
         #+ sprite_input guest round counter bars\n\
         #+ sprite_slot guest mug mug at 32 0 on holding|glass\n\
         #+ sprite_slot guest/mug beer beer under at -32 0 frame bands\n\
         #+ sprite_slot guest/mug/beer foam beer frame 2\n\
         #+ sprite_slot guest/cup beer beer\n\
         #+ sprite_slot guest hat nobody\n\
         #+ sprite_input guest glass pose hero.png\n\
         #+ sprite_input guest 7 pose hero.png\n\
         #+ sprite_frame mug 0 a/mug.png 48 32 0 0\n\
         #+ sprite_slot guest cap mug sideways\n\
         #+ sprite_anchor nobody hero.png\n\
         #+ sprite mug\n",
    )
    .unwrap();
    let lines: Vec<usize> = r.skipped.iter().map(|(n, _)| *n).collect();
    assert_eq!(lines, (15..=22).collect::<Vec<_>>(), "{:?}", r.skipped);
    let g = &r.sprites[2];
    assert_eq!((g.name.as_str(), g.depth), ("guest", -1));
    assert_eq!(g.anchors, ["hero.png", "boss.png"]);
    assert_eq!(g.inputs.len(), 4);
    assert_eq!(
        g.inputs[1].kind,
        sprite::InputKind::Claim(sprite::Found {
            build: "ball.png".into(),
            dx: 32,
            y: [0, 0],
            left: Some(-32),
        })
    );
    let mug = &g.slots[0];
    assert_eq!((mug.at, mug.on.len(), mug.under), ([32, 0], 2, false));
    let beer = &mug.slots[0];
    assert_eq!(beer.frame, sprite::FrameBy::Input("bands".into()));
    assert!(beer.under);
    assert_eq!(beer.slots[0].frame, sprite::FrameBy::Fixed(2));
    // The shared mug holds no beer: only this guest's mug does.
    assert!(r.sprites[1].slots.is_empty());
    // Its frames' art is numbered after every other file; its pictures
    // are the game's names the rules give.
    assert_eq!(r.files(), ["a/beer-2.png", "a/mug.png"]);
    let named = r.game_names();
    for n in ["hero.png", "boss.png", "ball.png", "foe.png"] {
        assert!(named.contains(&n), "{n}");
    }
}

/// A name with no colour bank names the picture in every bank; one with a
/// bank names that bank's alone.
#[test]
fn a_sprites_plain_name_takes_every_bank() {
    use sprite::names_picture;
    assert!(names_picture("sprite-a-24", "sprite-a-24"));
    assert!(names_picture("sprite-a-24", "sprite-a-24@3"));
    assert!(!names_picture("sprite-a-24", "sprite-a-245"));
    assert!(!names_picture("sprite-a-24", "sprite-a-24@"));
    assert!(names_picture("sprite-a-24@1", "sprite-a-24@1"));
    assert!(!names_picture("sprite-a-24@1", "sprite-a-24@2"));
    assert!(!names_picture("sprite-a-24@1", "sprite-a-24"));
}

/// A sprite nested three deep (a hat on a head on a body), its frame by a
/// model counter, drawn in its slots' order with the body: the `under`
/// slot first, the body, then the rest, each slot's own slots with it. A
/// sprite that holds itself draws as deep as [`sprite::MAX_DEPTH`] and no
/// further. With no counters given (`Painter::frame`), the counter is 0.
#[test]
fn a_sprite_nests_three_deep_and_takes_its_frame_from_a_counter() {
    let p = present();
    let text = "gp-art 1\n\
        #+ sprite shadow\n#+ sprite_frame shadow 1 a/shadow.png 16 4 0 14\n\
        #+ sprite hat\n#+ sprite_frame hat 1 a/hat-1.png 8 4 0 0\n\
        #+ sprite_frame hat 2 a/hat-2.png 8 4 0 0\n\
        #+ sprite head\n#+ sprite_frame head 1 a/head.png 8 8 0 0\n\
        #+ sprite hero\n#+ sprite_anchor hero hero.png\n\
        #+ sprite_input hero round counter bars\n\
        #+ sprite_slot hero shadow shadow under\n\
        #+ sprite_slot hero head head at 4 -8\n\
        #+ sprite_slot hero/head hat hat at 0 -4 frame round\n\
        #+ sprite loop\n#+ sprite_frame loop 1 a/loop.png 1 1 0 0\n\
        #+ sprite_slot loop again loop at 1 0\n\
        #+ sprite foe\n#+ sprite_anchor foe foe.png\n#+ sprite_slot foe loop loop\n";
    let rules = ArtRules::read(text).unwrap();
    assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
    let a = Art::new(rules, &p).unwrap();
    let file = |n: &str| a.files.iter().position(|f| f == n).unwrap() as u32;
    let f = framed(Scene {
        bodies: vec![draw(1, 10, 100), draw(2, 100, 100)],
        ..Scene::default()
    });
    let at = |bars: i64| {
        let holds = |c: &str, cmp: &str, v: i64| c == "bars" && cmp_holds(cmp, bars, v);
        Painter::new().frame_when(&a, &p, &f, 224, &holds)
    };
    let drawn = arts(&at(2));
    assert_eq!(
        drawn[..4],
        [
            (file("a/shadow.png"), 10, 106),
            (file("a/head.png"), 14, 84),
            (file("a/hat-2.png"), 14, 80),
            (file("a/loop.png"), 100, 92),
        ]
    );
    assert_eq!(drawn.len(), 3 + sprite::MAX_DEPTH);
    assert_eq!(drawn.last(), Some(&(file("a/loop.png"), 115, 92)));
    // Frame 1 of the hat at 1, none at 0 or with no counters given.
    assert!(arts(&at(1)).contains(&(file("a/hat-1.png"), 14, 80)));
    let none = arts(&Painter::new().frame(&a, &p, &f, 224));
    assert!(
        !none
            .iter()
            .any(|d| d.0 == file("a/hat-1.png") || d.0 == file("a/hat-2.png"))
    );
    // The hero's own picture is the game's, between the shadow and the head.
    let all = at(2);
    let own = all.draws.iter().position(|d| d.src == Src::Own(1)).unwrap();
    assert_eq!(all.draws[own - 1].src, Src::Art(file("a/shadow.png")));
    assert_eq!(all.draws[own + 1].src, Src::Art(file("a/head.png")));
}

/// `#+ mask_sprite ... edge=art`: the room's top piece over a box (made-up
/// pieces on a stage drawn 4 stage pixels to a game pixel: a wall over the
/// whole of it, a bar twice over the wall and a backdrop in a corner) is
/// the piece of the last draw that paints in the box, each draw of it
/// there cut to the box; a box whose last draw is the backdrop or a shaded
/// piece takes the whole room (`None`), and a box nothing paints in takes
/// nothing. The rule's word names its pictures in `mask_edge` as well as
/// in `mask_sprite`; the word alone, or twice, is refused.
#[test]
fn a_mask_sprites_edge_by_art_is_the_rooms_top_piece() {
    use stage::StageDraw;
    let u = ART_SUB;
    let piece = |p, x, y, w, h| StageDraw::piece(p, x, y, w, h);
    let mut backdrop = piece(0, 0, 56, 8, 8);
    backdrop.src = StageSrc::Backdrop;
    let st = Stage {
        scale: 4,
        draws: vec![
            piece(0, 0, 0, 64, 64),
            piece(1, 16, 16, 32, 16),
            piece(1, 16, 48, 32, 16),
            backdrop,
        ],
        ..Stage::default()
    };
    let g = |b: [i64; 4]| b.map(|v| v * u);
    let cut = |d: &ArtDraw| (d.src, [d.x, d.y, d.w, d.h], d.clip);
    // In the first bar: that bar, cut to the box.
    let top = top_piece(&st, [0, 0], g([6, 5, 2, 2])).unwrap();
    assert_eq!(
        top.iter().map(cut).collect::<Vec<_>>(),
        [(Src::Art(1), g([4, 4, 8, 4]), Some(g([6, 5, 2, 2])))]
    );
    // Down through both bars: the second is last, and both are the piece.
    let top = top_piece(&st, [0, 0], g([4, 7, 1, 6])).unwrap();
    assert_eq!(
        top.iter().map(cut).collect::<Vec<_>>(),
        [
            (Src::Art(1), g([4, 4, 8, 4]), Some(g([4, 7, 1, 1]))),
            (Src::Art(1), g([4, 12, 8, 4]), Some(g([4, 12, 1, 1])))
        ]
    );
    // Only the wall there: the wall, moved with the screen's origin.
    let top = top_piece(&st, [10, 0], g([10, 0, 2, 2])).unwrap();
    assert_eq!(
        top.iter().map(cut).collect::<Vec<_>>(),
        [(Src::Art(0), g([10, 0, 16, 16]), Some(g([10, 0, 2, 2])))]
    );
    assert!(top.iter().all(|d| d.of == Of::Level));
    // The backdrop last: the whole room. Outside the stage: nothing.
    assert_eq!(top_piece(&st, [0, 0], g([0, 14, 1, 1])), None);
    assert_eq!(top_piece(&st, [0, 0], g([20, 20, 1, 1])), Some(Vec::new()));
    let mut shaded = st.clone();
    shaded.draws[2].shade = 500;
    assert_eq!(top_piece(&shaded, [0, 0], g([5, 13, 1, 1])), None);

    let r =
        ArtRules::read("gp-art 1\n#+ mask_sprite door-1 edge=art door-2\n#+ mask_sprite gate-1\n")
            .unwrap();
    assert!(r.skipped.is_empty());
    assert_eq!(r.mask_sprite, ["door-1", "door-2", "gate-1"]);
    assert_eq!(r.mask_edge, ["door-1", "door-2"]);
    for bad in ["edge=art", "door-1 edge=art edge=art"] {
        let r = ArtRules::read(&format!("gp-art 1\n#+ mask_sprite {bad}\n")).unwrap();
        assert_eq!(r.skipped.len(), 1, "{bad}");
        assert!(r.mask_sprite.is_empty() && r.mask_edge.is_empty(), "{bad}");
    }
}

/// `frame board` (issue 169, step 4): a slot drawn as the body its sprite
/// claimed, where the board draws that body and turned as it is, in its
/// parent's order: its sprite's frame 1, placed as a `pic` line places its
/// art, or with no frames the theme's own picture for that body. The
/// claimed body draws nothing else; with nothing claimed, nothing of it.
#[test]
fn a_slot_framed_by_the_board_is_drawn_as_the_body_it_claimed() {
    let p = present();
    let text = "gp-art 1\n\
        pic ball.png a/ball-own.png 16 16 0 0\n\
        #+ sprite hand\n#+ sprite_frame hand 1 a/hand.png 16 16 1 2\n\
        #+ sprite plain\n\
        #+ sprite hero\n#+ sprite_anchor hero hero.png\n\
        #+ sprite_input hero held claim ball.png at 16 0..0\n\
        #+ sprite_slot hero mitt hand on held frame board\n\
        #+ sprite_slot hero own plain under on held frame board\n";
    let rules = ArtRules::read(text).unwrap();
    assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
    assert!(sprite::problems(&rules.sprites).is_empty());
    let a = Art::new(rules, &p).unwrap();
    let file = |n: &str| a.files.iter().position(|f| f == n).unwrap() as u32;
    let mut ball = draw(5, 26, 100).unwrap();
    ball.flip_x = true;
    let f = framed(Scene {
        bodies: vec![draw(1, 10, 100), Some(ball)],
        ..Scene::default()
    });
    let fr = Painter::new().frame(&a, &p, &f, 224);
    assert_eq!(
        arts(&fr),
        [
            (file("a/ball-own.png"), 26, 92),
            (file("a/hand.png"), 27, 94)
        ]
    );
    // In the hero's order: the `under` one before him, the other after,
    // each turned as the ball is.
    let own = fr.draws.iter().position(|d| d.src == Src::Own(1)).unwrap();
    assert_eq!(fr.draws[own - 1].src, Src::Art(file("a/ball-own.png")));
    assert_eq!(fr.draws[own + 1].src, Src::Art(file("a/hand.png")));
    assert!(fr.draws[own + 1].flip_x);
    assert_eq!(fr.draws.len(), 3, "the ball draws nothing of its own");
    // The ball elsewhere: not claimed, drawn by its own line, no hand.
    let f = framed(Scene {
        bodies: vec![draw(1, 10, 100), draw(5, 60, 100)],
        ..Scene::default()
    });
    let fr = Painter::new().frame(&a, &p, &f, 224);
    assert_eq!(arts(&fr), [(file("a/ball-own.png"), 60, 92)]);
}

/// Frames of a sprite's own (issue 169, step 5): `frame every N` runs its
/// frames 1 to its last on the look's clock, each held N frames, over and
/// over; `frame age N` runs them once from the frame the anchor took its
/// picture, then holds the last. Both clocks are the painter's, so the
/// page and every native render draw the same frame.
#[test]
fn a_parts_own_frames_run_on_the_clock_and_on_the_anchors_age() {
    let p = present();
    let text = "gp-art 1\n\
        #+ sprite spin\n#+ sprite_frame spin 1 a/s1.png 8 8 0 0\n\
        #+ sprite_frame spin 2 a/s2.png 8 8 0 0\n#+ sprite_frame spin 3 a/s3.png 8 8 0 0\n\
        #+ sprite hero\n#+ sprite_anchor hero hero.png\n\
        #+ sprite_slot hero wheel spin frame every 2\n\
        #+ sprite_slot hero puff spin at 0 -8 frame age 3\n";
    let rules = ArtRules::read(text).unwrap();
    assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
    let a = Art::new(rules, &p).unwrap();
    let file = |n: &str| a.files.iter().position(|f| f == n).unwrap() as u32;
    let s = Scene {
        bodies: vec![draw(1, 10, 100)],
        ..Scene::default()
    };
    let f = framed(s.clone());
    let mut painter = Painter::new();
    let mut seen = Vec::new();
    for _ in 0..8 {
        painter.step(&a, &s);
        let d = arts(&painter.frame(&a, &p, &f, 224));
        seen.push((d[0].0, d[1].0));
    }
    let k = |n: u32| file(&format!("a/s{n}.png"));
    // The clock is 1 on the first frame stepped; the hero's age 0.
    assert_eq!(
        seen,
        [
            (k(1), k(1)),
            (k(2), k(1)),
            (k(2), k(1)),
            (k(3), k(2)),
            (k(3), k(2)),
            (k(1), k(2)),
            (k(1), k(3)),
            (k(2), k(3)),
        ]
    );
    assert_eq!(sprite::run_frame(7, 3, 0, true), 0, "no frames, nothing");
}

/// GitHub issue 297: a theme on the new format. The hero is the server,
/// the foe is a mug, and one door end stands between them on the lane.
const BY_PLACE: &str = "scale 6\n\
    pic hero.png a/server.png 16 16 0 0\n\
    pic foe.png a/mug.png 16 16 0 0\n\
    #+ view flat\n\
    #+ lane 0 0 0 1 0 0 1 more\n\
    #+ place hero.png 0 x y\n\
    #+ place foe.png 0 x y\n\
    #+ piece level.png door-end a/door.png 16 48 50 80 0 50 over\n\
    #+ piece - wall a/wall.png 256 100 0 0 - 0 under\n\
    #+ piece other-level.png far a/far.png 8 8 0 0 0 0 under\n";

/// The art files of a frame's art draws, in the order drawn, by name.
fn art_names(a: &Art, f: &ArtFrame) -> Vec<String> {
    f.draws
        .iter()
        .filter_map(|d| match d.src {
            Src::Art(i) => Some(a.files[i as usize].clone()),
            _ => None,
        })
        .collect()
}

/// The case the planes spike found: the server stands past the door end
/// and the mug before it. No one order of planes draws both; their places
/// do, and the bodies' own order has no say.
#[test]
fn two_actors_on_two_sides_of_one_piece_are_each_drawn_on_their_side() {
    let p = present();
    let a = art(BY_PLACE);
    let scene = |bodies| {
        framed(Scene {
            level: Some(0),
            bodies,
            ..Scene::default()
        })
    };
    let want = ["a/wall.png", "a/mug.png", "a/door.png", "a/server.png"];
    let f = scene(vec![draw(1, 60, 100), draw(2, 40, 100)]);
    let out = Painter::new().frame(&a, &p, &f, 224);
    assert_eq!(art_names(&a, &out), want);
    // The screen is drawn by its pieces: nothing of the board's under
    // them (GitHub issue 305).
    assert!(out.draws.iter().all(|d| d.of != Of::Level));
    // The bodies the other way round in the scene: the same picture.
    let f = scene(vec![draw(2, 40, 100), draw(1, 60, 100)]);
    let out = Painter::new().frame(&a, &p, &f, 224);
    assert_eq!(art_names(&a, &out), want);
    // The door end is at its place of the room, less the window's top.
    let door = out
        .draws
        .iter()
        .find(|d| d.src == Src::Art(a.files.iter().position(|f| f == "a/door.png").unwrap() as u32))
        .unwrap();
    assert_eq!(
        [door.x, door.y, door.w, door.h],
        [50 * ART_SUB, 72 * ART_SUB, 16 * ART_SUB, 48 * ART_SUB]
    );
    // Both past the door end: both over it.
    let f = scene(vec![draw(1, 60, 100), draw(2, 70, 100)]);
    let out = Painter::new().frame(&a, &p, &f, 224);
    assert_eq!(
        art_names(&a, &out),
        ["a/wall.png", "a/door.png", "a/server.png", "a/mug.png"]
    );
    // On another screen the door end is not drawn, and that screen's
    // piece is.
    let mut f = scene(vec![draw(1, 60, 100)]);
    f.scene.level = Some(6);
    let out = Painter::new().frame(&a, &p, &f, 224);
    assert_eq!(
        art_names(&a, &out),
        ["a/wall.png", "a/far.png", "a/server.png"]
    );
    // A screen the game hasn't got is passed over by name (GitHub issue
    // 412): a piece's, a plane's and a line layer's. Its piece is on no
    // screen, and the screen is the board's own.
    let names: Vec<&str> = p.pictures.iter().map(|x| x.file.as_str()).collect();
    let rules = |text: &str| ArtRules::read(&format!("gp-art 1\n{text}")).unwrap();
    assert!(rules(BY_PLACE).passed_over(&names).is_empty());
    let lost = format!(
        "{BY_PLACE}#+ piece main rug a/rug.png 8 8 0 0 0 0 under\n\
         #+ plane hall floor a/floor.png 64 64 0 64 64\n\
         #+ line_layer road stripes a/stripes.png 0 0\n"
    );
    assert_eq!(rules(&lost).passed_over(&names), ["main", "hall", "road"]);
    let a = art(&lost);
    for level in 0..p.pictures.len() as u32 {
        let mut f = scene(vec![draw(1, 60, 100)]);
        f.scene.level = Some(level);
        let out = Painter::new().frame(&a, &p, &f, 224);
        assert!(!art_names(&a, &out).contains(&"a/rug.png".to_owned()));
    }
}

/// GitHub issue 305, item 9: a screen with a piece of its own is drawn by
/// its pieces, and the board's screen is not drawn under them. A screen no
/// piece names keeps the board's, under every piece of every screen.
#[test]
fn a_screen_in_pieces_draws_nothing_of_the_board_s_under_them() {
    let p = present();
    let a = art(
        "scale 6\npic hero.png a/server.png 16 16 0 0\n#+ view flat\n\
         #+ lane 0 0 0 1 0 0 1 more\n#+ place hero.png 0 x y\n\
         #+ piece level.png door-end a/door.png 16 48 50 80 0 50 over\n\
         #+ piece - wall a/wall.png 256 100 0 0 - 0 under\n",
    );
    let at = |level| {
        let f = framed(Scene {
            level: Some(level),
            bodies: vec![draw(1, 60, 100)],
            ..Scene::default()
        });
        Painter::new().frame(&a, &p, &f, 224)
    };
    let pieces = at(0);
    assert!(pieces.draws.iter().all(|d| d.of != Of::Level));
    assert_eq!(
        art_names(&a, &pieces),
        ["a/wall.png", "a/door.png", "a/server.png"]
    );
    let board = at(6);
    assert_eq!(board.draws[0].of, Of::Level);
    assert_eq!(board.draws[0].src, Src::Own(6));
    assert_eq!(art_names(&a, &board), ["a/wall.png", "a/server.png"]);
    // The same lines with no view: the pieces are not drawn, the board's
    // screen is.
    let plain = art("scale 6\npic hero.png a/server.png 16 16 0 0\n\
         #+ piece level.png door-end a/door.png 16 48 50 80 0 50 over\n");
    let f = framed(Scene {
        level: Some(0),
        bodies: vec![draw(1, 60, 100)],
        ..Scene::default()
    });
    let out = Painter::new().frame(&plain, &p, &f, 224);
    assert_eq!(out.draws[0].src, Src::Own(0));
}

/// GitHub issue 305, item 10: the view is per room. A screen `#+
/// view_cuts` names keeps its cut rules and the board's order, and draws
/// the board's screen; the other screens are drawn by place.
#[test]
fn a_screen_that_keeps_its_cut_rules_is_not_drawn_by_place() {
    let p = present();
    let text = format!("{BY_PLACE}#+ view_cuts other-level.png\n#+ mask_sprite foe.png\n");
    let a = art(&text);
    // The cut rules are kept for the screen that keeps them.
    assert_eq!(a.rules.mask_sprite, ["foe.png"]);
    assert!(!a.cut_rules_on(Some(0)));
    assert!(a.cut_rules_on(Some(6)));
    assert!(!art(BY_PLACE).cut_rules_on(Some(6)));
    assert!(art("scale 6\n").cut_rules_on(Some(0)));
    let scene = |level| {
        framed(Scene {
            level: Some(level),
            bodies: vec![draw(1, 60, 100), draw(2, 40, 100)],
            ..Scene::default()
        })
    };
    // By place on the first screen.
    let out = Painter::new().frame(&a, &p, &scene(0), 224);
    assert_eq!(
        art_names(&a, &out),
        ["a/wall.png", "a/mug.png", "a/door.png", "a/server.png"]
    );
    // On the screen that keeps its cut rules: the board's screen, the
    // bodies in the game's order, no piece.
    let out = Painter::new().frame(&a, &p, &scene(6), 224);
    assert_eq!(out.draws[0].src, Src::Own(6));
    assert_eq!(art_names(&a, &out), ["a/server.png", "a/mug.png"]);
    // A screen that keeps its cut rules has no piece a mask draws again.
    assert_eq!(a.piece_files(Some(0)).len(), 2);
    assert!(a.piece_files(Some(6)).is_empty());
    // A view with no screen keeping its cut rules still reads its masks:
    // a mask holds on every screen (GitHub issue 306).
    let a = art(&format!("{BY_PLACE}#+ mask_sprite foe.png\n"));
    assert_eq!(a.rules.mask_sprite, ["foe.png"]);
    assert_eq!(a.piece_files(Some(6)).len(), 2);
}

/// GitHub issue 305, item 11: a piece with `sets=` is drawn on a lift of
/// one of those ROM sets only.
#[test]
fn a_piece_of_some_sets_is_drawn_on_those_sets_only() {
    let p = present();
    let mut a = art("scale 6\n#+ view flat\n#+ lane 0 0 0 1 0 0 1 more\n\
         #+ piece level.png gate a/gate.png 8 16 40 8 0 40 under sets=moss2,moss3\n\
         #+ piece level.png post a/post.png 8 16 0 8 0 0 under 1024 0 0 1024 0 0 sets=moss\n");
    assert!(a.rules.skipped.is_empty(), "{:?}", a.rules.skipped);
    assert_eq!(a.rules.depth.pieces[0].sets, ["moss2", "moss3"]);
    let f = framed(Scene {
        level: Some(0),
        ..Scene::default()
    });
    let mut names = |set: Option<&str>| {
        a.room_set = set.map(str::to_owned);
        art_names(&a, &Painter::new().frame(&a, &p, &f, 224))
    };
    assert_eq!(names(Some("moss3")), ["a/gate.png"]);
    assert_eq!(names(Some("moss")), ["a/post.png"]);
    assert!(names(None).is_empty());
    // A word after the transform that is not `sets=` is passed over.
    let bad =
        ArtRules::read("gp-art 1\n#+ piece level.png gate a/gate.png 8 16 40 8 0 40 under 1 2\n")
            .unwrap();
    assert_eq!(bad.skipped.len(), 1);
}

/// GitHub issue 305: a place reads its lane from a counter of the model
/// (the lane whose number it holds) or from a field of the body. A
/// counter for a distance is refused.
#[test]
fn a_place_reads_its_lane_from_a_counter_or_a_field() {
    let p = present();
    let a = art("scale 6\n\
        pic hero.png a/server.png 16 16 0 0\n\
        pic foe.png a/mug.png 16 16 0 0\n\
        #+ view flat\n\
        #+ lane 0 0 0 1 0 0 1 more\n\
        #+ lane 1 0 0 1 0 0 1 more\n\
        #+ place hero.png counter:bar x y\n\
        #+ place foe.png field:row x y\n");
    // The server past the mug, on one lane: the mug is behind him.
    let f = framed(Scene {
        level: Some(0),
        bodies: vec![draw(1, 60, 100), draw(2, 40, 100)],
        ..Scene::default()
    });
    let on = |bar: i64, row: i64| {
        let holds = move |c: &str, cmp: &str, v: i64| c == "bar" && cmp == "==" && v == bar;
        let fields = move |i: usize, name: &str| (i == 1 && name == "row").then_some(row);
        art_names(
            &a,
            &Painter::new().frame_by(&a, &p, &f, 224, &holds, &fields),
        )
    };
    assert_eq!(on(0, 0), ["a/mug.png", "a/server.png"]);
    // The mug on the front lane by its field: in front of him.
    assert_eq!(on(0, 1), ["a/server.png", "a/mug.png"]);
    // Both on the front lane: by distance again.
    assert_eq!(on(1, 1), ["a/mug.png", "a/server.png"]);
    // A counter that holds no lane's number: the server drawn in his turn.
    assert_eq!(on(7, 1).len(), 2);
    let r = ArtRules::read("gp-art 1\n#+ place hero.png 0 counter:bar 0\n").unwrap();
    assert!(r.depth.places.is_empty());
    assert_eq!(r.skipped.len(), 1, "{:?}", r.skipped);
}

/// GitHub issues 297 and 306: a theme on the new format reads its masks
/// as a theme with no view does. A mask is the board's own, and holds on
/// a screen drawn by place too.
#[test]
fn a_theme_on_the_new_format_reads_its_masks() {
    let cuts = "pic hero.png a/h.png 16 16 0 0\n#+ mask_sprite hero.png foe.png edge=art\n";
    let old = ArtRules::read(&format!("gp-art 1\n{cuts}")).unwrap();
    assert_eq!(old.mask_sprite.len(), 2);
    assert_eq!(old.mask_edge.len(), 2);
    assert!(!old.depth.view);
    let new = ArtRules::read(&format!("gp-art 1\n{cuts}#+ view flat\n")).unwrap();
    assert!(new.depth.view);
    assert_eq!(new.mask_sprite, old.mask_sprite);
    assert_eq!(new.mask_edge, old.mask_edge);
}

/// GitHub issue 297: a transform is on every art draw of a body whose
/// picture has one, the identity is no transform at all, and a look with
/// no view keeps the order it had.
#[test]
fn a_transform_is_on_its_picture_s_draws_and_the_identity_is_none() {
    let p = present();
    let rules = "scale 6\npic hero.png a/h.png 16 16 0 0\npic foe.png a/f.png 16 16 0 0\n";
    let f = framed(Scene {
        level: Some(0),
        bodies: vec![draw(1, 60, 100), draw(2, 40, 100)],
        ..Scene::default()
    });
    let plain = Painter::new().frame(&art(rules), &p, &f, 224);
    assert!(
        plain
            .draws
            .iter()
            .all(|d| d.transform.is_none() && d.lines.is_empty())
    );
    assert!(plain.draws.iter().all(|d| d.more_json().is_empty()));
    let same = art(&format!("{rules}#+ transform hero.png 1024 0 0 1024 0 0\n"));
    assert_eq!(Painter::new().frame(&same, &p, &f, 224), plain);
    let turned = art(&format!(
        "{rules}#+ transform hero.png 0 1024 -1024 0 16 0\n"
    ));
    let out = Painter::new().frame(&turned, &p, &f, 224);
    let t: Vec<_> = out.draws.iter().map(|d| d.transform).collect();
    assert_eq!(t, [None, Some([0, 1024, -1024, 0, 16, 0]), None]);
    assert_eq!(out.draws[1].more_json(), ",[0,1024,-1024,0,16,0],[]");
    // But for the transform, the frame is the one it was.
    let mut back = out.clone();
    back.draws[1].transform = None;
    assert_eq!(back, plain);
}

/// GitHub issue 297: a per-line layer is one draw with its lines, each
/// row from the window's top, sorted on its lane with the bodies.
#[test]
fn a_per_line_layer_is_a_draw_with_its_lines_on_its_lane() {
    let p = present();
    let a = art("scale 6\npic hero.png a/h.png 16 16 0 0\n#+ view flat\n\
         #+ lane 0 0 0 1 0 0 1 more\n#+ lane 1 0 0 1 0 0 1 more\n\
         #+ place hero.png 1 x y\n\
         #+ line_layer - floor a/floor.png 0 0\n\
         #+ line_key floor 120 0 256 0\n#+ line_key floor 124 64 1024 -32\n");
    let f = framed(Scene {
        level: Some(0),
        bodies: vec![draw(1, 60, 100)],
        ..Scene::default()
    });
    let out = Painter::new().frame(&a, &p, &f, 224);
    assert_eq!(art_names(&a, &out), ["a/floor.png", "a/h.png"]);
    let floor = &out.draws[1];
    // The window's top is 8 pixels down the room.
    assert_eq!(
        floor.lines,
        [
            [112, 0, 256, 0],
            [113, 16, 448, -8],
            [114, 32, 640, -16],
            [115, 48, 832, -24],
            [116, 64, 1024, -32],
        ]
    );
    assert_eq!(
        [floor.x, floor.y, floor.w, floor.h],
        [0, 112 * ART_SUB, 256 * ART_SUB, 5 * ART_SUB]
    );
    assert!(floor.more_json().starts_with(",null,[[112,0,256,0],"));
    // A key out of order, or one for no layer, is passed over.
    let r = ArtRules::read(
        "gp-art 1\n#+ line_layer - floor a/floor.png 0 0\n#+ line_key floor 5 0 1024 0\n\
         #+ line_key floor 5 0 1024 0\n#+ line_key roof 1 0 1024 0\n",
    )
    .unwrap();
    assert_eq!(r.depth.layers[0].keys.len(), 1);
    assert_eq!(r.skipped.len(), 2);
}

/// GitHub issue 341: a plane that turns is one draw with turned lines, by
/// a number or a field of the first body that has it, one a body can't say
/// is not turned, and one that doesn't turn has the lines it had.
#[test]
fn a_plane_turns_by_a_number_or_a_body_s_field() {
    let look = |turn: &str| {
        let a = art(&format!(
            "scale 6\n#+ view perspective 128 80 100 60 -60 less\n#+ track 0 0\n\
             #+ plane - floor a/floor.png 64 32 0 64 128{turn}\n"
        ));
        assert!(a.rules.skipped.is_empty(), "{:?}", a.rules.skipped);
        a
    };
    let f = framed(Scene {
        level: Some(0),
        bodies: vec![None, draw(1, 60, 100)],
        ..Scene::default()
    });
    // The second body is the first with a heading, a body not drawn too.
    let fields = |i: usize, f: &str| (f == "heading" && i == 1).then_some(405);
    let floor = |turn: &str| {
        let a = look(turn);
        let mut out = Painter::new().frame_by(&a, &present(), &f, 224, &|_, _, _| false, &fields);
        assert!(matches!(out.draws[0].src, Src::Art(_)));
        out.draws.remove(0)
    };
    let (still, zero, fixed) = (floor(""), floor(" turn 0 360"), floor(" turn 45 360"));
    assert!(still.slants.is_empty() && !still.lines.is_empty());
    assert!(zero.lines.is_empty() && zero.slants.len() == 144);
    assert_eq!(
        [zero.x, zero.y, zero.w, zero.h],
        [still.x, still.y, still.w, still.h]
    );
    assert_ne!(fixed.slants, zero.slants);
    assert_eq!(floor(" turn field:heading 360"), fixed);
    assert_eq!(floor(" turn field:nothing 360"), zero);
    let json = zero.more_json();
    assert!(json.starts_with(",null,[],[[80,") && json.ends_with("]]"));
    // Words it can't read make no plane.
    for bad in ["turn", "turn 1", "turn 1 0", "turn counter:c 8", "spin 1 8"] {
        let r = ArtRules::read(&format!("gp-art 1\n#+ plane - f f.png 8 8 0 8 8 {bad}\n")).unwrap();
        assert!(r.depth.planes.is_empty() && r.skipped.len() == 1, "{bad}");
    }
}

/// GitHub issue 310: a view that places what it draws. The hero and the
/// foe stand on two lanes read from the band their height is in; the hero
/// carries an `also` picture, and the ball has no place.
const OBLIQUE: &str = "scale 6\n\
    pic hero.png a/hero.png 20 24 -2 -8\n\
    also hero.png a/hat.png 8 8 4 -12\n\
    pic foe.png a/foe.png 16 16 0 0\n\
    #+ view oblique 20 180 768 0 512 -20480 0 -1024 more 0 1\n\
    #+ place hero.png band:y:0:100:0,1 x 0\n\
    #+ place foe.png band:y:0:100:0,1 x field:up\n\
    #+ piece level.png floor a/floor.png 256 240 0 0 - 0 under\n\
    #+ piece level.png post a/post.png 8 40 -4 -40 1 60 over\n";

fn oblique_frame(a: &Art, s: Scene) -> ArtFrame {
    let up = |_: usize, f: &str| (f == "up").then_some(5);
    Painter::new().frame_by(a, &present(), &framed(s), 224, &|_, _, _| false, &up)
}

#[test]
fn a_view_that_places_moves_a_body_with_all_its_draws() {
    let a = art(OBLIQUE);
    assert!(a.rules.skipped.is_empty(), "{:?}", a.rules.skipped);
    let mut s = Scene {
        level: Some(0),
        // The foe on the back lane, the hero on the front one, a ball.
        bodies: vec![draw(1, 100, 120), draw(2, 40, 60), draw(5, 7, 9)],
        cells: vec![draw(5, 0, 0).unwrap()],
        ..Scene::default()
    };
    let out = oblique_frame(&a, s.clone());
    let file = |n: &str| a.files.iter().position(|f| f == n).unwrap() as u32;
    let at = |n: &str| {
        let d = out
            .draws
            .iter()
            .find(|d| d.src == Src::Art(file(n)))
            .unwrap();
        assert_eq!((d.x % ART_SUB, d.y % ART_SUB, d.transform), (0, 0, None));
        [d.x / ART_SUB, d.y / ART_SUB]
    };
    // The window is 8 down the room. The hero's foot, 8 right of and 16
    // under his picture's corner, is at 20 + 100 * 3/4 = 95 and 180.
    assert_eq!(at("a/hero.png"), [95 - 8 - 2, 180 - 8 - 16 - 8]);
    assert_eq!(at("a/hat.png"), [95 - 8 + 4, 180 - 8 - 16 - 12]);
    // The foe's: a lane deeper is half a pixel right and 20 up, and he is
    // 5 over it: 50.5 to the nearest pixel, and 155.
    assert_eq!(at("a/foe.png"), [51 - 8, 155 - 8 - 16]);
    // The post is from the view's point for its place, 65 and 180; the
    // floor, on no lane, is where it says.
    assert_eq!(at("a/post.png"), [61, 132]);
    assert_eq!(at("a/floor.png"), [0, -8]);
    // Back to front, and the ball, which has no place, where the game has
    // it. Nothing of the board's screen or its changed cells.
    assert_eq!(
        art_names(&a, &out),
        [
            "a/floor.png",
            "a/foe.png",
            "a/post.png",
            "a/hero.png",
            "a/hat.png"
        ]
    );
    let last = out.draws.last().unwrap();
    assert_eq!((last.src, last.x), (Src::Own(5), 7 * ART_SUB));
    assert_eq!(out.draws.len(), 6);
    // A board's words are drawn, and a screen that keeps its cuts is the
    // board's.
    s.words = true;
    assert_eq!(oblique_frame(&a, s.clone()).draws.len(), 7);
    let cut = art(&format!("{OBLIQUE}#+ view_cuts level.png\n"));
    let out = oblique_frame(&cut, s);
    assert!(out.draws.iter().any(|d| d.of == Of::Level));
    assert!(out.draws.iter().any(|d| [d.x, d.y] == [98 * 16, 104 * 16]));
}

/// A figure's part with no place of its own takes its owner's, and another
/// sprite of a body its body's, whatever its own picture's rule reads.
#[test]
fn a_part_and_another_sprite_take_their_owner_s_place() {
    let a = art(OBLIQUE);
    let s = Scene {
        level: Some(0),
        // The hero with the ball in his hand, and his other sprite, which
        // is a foe's picture on another band.
        bodies: vec![draw(5, 110, 124), draw(1, 100, 120), draw(2, 100, 90)],
        figure: vec![7, 7, 2],
        owner: vec![0, 1, 1],
        ..Scene::default()
    };
    let out = oblique_frame(&a, s);
    let by = |i| {
        let d = out.draws.iter().find(|d| d.by == Some(i)).unwrap();
        [d.x / ART_SUB, d.y / ART_SUB]
    };
    let hero = by(1);
    assert_eq!(hero, [85, 148]);
    // Each as far from him as the game has it (his art is at -2 -8).
    assert_eq!(by(0), [hero[0] + 2 + 10, hero[1] + 8 + 4]);
    assert_eq!(by(2), [hero[0] + 2, hero[1] + 8 - 30]);
}

#[test]
fn a_band_gives_the_lane_a_coordinate_falls_in() {
    let read = |w: &str| ArtRules::read(&format!("gp-art 1\n#+ place hero.png {w} x 0\n")).unwrap();
    for bad in [
        "band:y:0:0:1",
        "band:y:0:8",
        "band:3:0:8:1",
        "band:counter:n:0:8:1",
        "band:y:0:8:a",
    ] {
        assert_eq!(read(bad).skipped.len(), 1, "{bad}");
    }
    assert!(read("band:field:row:0:8:1,2").skipped.is_empty());
    // A band gives a lane only, and a view names a lane once.
    for bad in [
        "place hero.png 0 band:y:0:8:1 0",
        "view oblique 0 0 1024 0 0 0 0 -1024 more 1 1",
        "view oblique 0 0 1024 0 0 0 0 -1024 more",
        "view oblique 0 0 9999999 0 0 0 0 -1024 more 1",
    ] {
        let r = ArtRules::read(&format!("gp-art 1\n#+ {bad}\n")).unwrap();
        assert_eq!(r.skipped.len(), 1, "{bad}");
    }
    let a = art(OBLIQUE);
    let lane = |y| {
        let f = framed(Scene {
            level: Some(0),
            bodies: vec![draw(1, 0, y)],
            ..Scene::default()
        });
        Painter::new().puts(&a, &present(), &f, &|_, _, _| false, &|_, _| None)[0]
            .map(|p| p.at.lane)
    };
    assert_eq!(
        [-1, 0, 99, 100, 199, 200].map(lane),
        [None, Some(0), Some(0), Some(1), Some(1), None]
    );
}

/// The check of a view: a frame with nothing wrong has no fault, and each
/// rule names the body that breaks it.
#[test]
fn a_view_s_check_names_what_is_out_of_place() {
    use faults::{Check, Rule};
    // The board's own lanes: 0 at y 60 and 1 at y 120.
    let board = "#+ board_lane 0 0 60 1 0 0 -1\n#+ board_lane 1 0 120 1 0 0 -1\n";
    let found = |rules: &str, bodies: Vec<Option<Draw>>| {
        let a = art(rules);
        assert!(a.rules.skipped.is_empty(), "{:?}", a.rules.skipped);
        let f = framed(Scene {
            level: Some(0),
            bodies,
            ..Scene::default()
        });
        let zero = |_: usize, _: &str| Some(0);
        Check::new(&a)
            .frame(
                &Painter::new(),
                &a,
                &present(),
                &f,
                224,
                &|_, _, _| false,
                &zero,
            )
            .into_iter()
            .map(|x| (x.rule, x.body))
            .collect::<Vec<_>>()
    };
    let rules = format!("{OBLIQUE}{board}");
    let good = vec![draw(1, 100, 120), draw(2, 40, 60)];
    assert_eq!(found(&rules, good.clone()), []);
    let mut more = good.clone();
    more.push(draw(5, 7, 9));
    assert_eq!(found(&rules, more.clone()), [(Rule::NoPlace, 2)]);
    let over = format!("{rules}#+ drawn_over ball.png\n");
    assert_eq!(found(&over, more), []);
    let lane = rules.replace("place hero.png band:y:0:100:0,1", "place hero.png 9");
    assert_eq!(found(&lane, good), [(Rule::NoLane, 0)]);
    assert_eq!(
        found(&rules, vec![draw(1, 100, 121)]),
        [(Rule::BoardPoint, 0)]
    );
    // 230 along is inside the board's window, and on this view past it.
    let wide = rules.replace("20 180 768", "20 180 1024");
    assert_eq!(
        found(&wide, vec![draw(1, 230, 120)]),
        [(Rule::OutOfWindow, 0)]
    );
    // The foe over the hero on the board; by distance the hero is in
    // front. With the board's own order he is not.
    let two = vec![draw(1, 104, 120), draw(2, 100, 120)];
    assert_eq!(found(&rules, two.clone()), [(Rule::Order, 1)]);
    assert_eq!(found(&rules.replace(" more ", " board "), two), []);
}

/// The check covers a camera's view (GitHub issue 311): scaled draws that
/// moved with their body pass; one near the glass is out of the window;
/// what overlaps on the board may be painted the other way round.
#[test]
fn a_camera_s_view_is_checked_too() {
    use faults::{Check, Rule};
    let rules = "scale 6\n\
        pic hero.png a/hero.png 20 24 -2 -8\n\
        also hero.png a/hat.png 8 8 4 -12\n\
        pic foe.png a/foe.png 16 16 0 0\n\
        #+ view perspective 128 80 200 60 -100 less\n#+ track 0 -80\n#+ track 1 40\n\
        #+ place hero.png 0 x 0\n#+ place foe.png 0 x 0\n";
    let a = art(rules);
    assert!(a.rules.skipped.is_empty(), "{:?}", a.rules.skipped);
    let found = |bodies: Vec<Option<Draw>>| {
        let f = framed(Scene {
            level: Some(0),
            bodies,
            ..Scene::default()
        });
        let none = |_: usize, _: &str| None;
        Check::new(&a)
            .frame(
                &Painter::new(),
                &a,
                &present(),
                &f,
                224,
                &|_, _, _| false,
                &none,
            )
            .into_iter()
            .map(|x| (x.rule, x.body))
            .collect::<Vec<_>>()
    };
    assert_eq!(found(vec![draw(1, 100, 120), draw(2, 104, 120)]), []);
    assert_eq!(found(vec![draw(2, 104, 120), draw(1, 100, 120)]), []);
    assert_eq!(found(vec![draw(1, 0, 120)]), [(Rule::OutOfWindow, 0)]);
    // Each draw is half its size at twice the distance, about the foot,
    // and a transform of its own is under the view's.
    let turned = art(&format!("{rules}#+ transform foe.png 0 1024 -1024 0 0 0\n"));
    let f = framed(Scene {
        level: Some(0),
        bodies: vec![draw(2, 300, 120)],
        ..Scene::default()
    });
    let d = &Painter::new().frame(&turned, &present(), &f, 224).draws[0];
    // The foot is at 88, 110; the box's middle 8 over it, now 4 over.
    assert_eq!([d.x, d.y], [80 * ART_SUB, 94 * ART_SUB]);
    assert_eq!(d.transform, Some([0, 512, -512, 0, 0, 4 * ART_SUB]));
}
