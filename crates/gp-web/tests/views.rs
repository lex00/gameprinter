//! A view that places what it draws, in both painters: the page's module
//! (this crate, which gp_web.wasm is) and a native runtime driving
//! gp_present give the same draws, on Moss Hop and on the scratch game, in
//! every frame of a run (GitHub issues 310, 311 and 329). The games' art is
//! made up here: no ROM.

use gp_interp::{Bundle, Interp, Lifted};
use gp_present::art::{Art, ArtDraw, ArtFrame, ArtRules, Painter, Src};
use gp_present::{Animator, Frame, LevelLook, Look, Picture, Present};
use gp_runtime::InputFrame;
use gp_sim::{Spec, World};
use gp_web::Preview;

const SCRATCH: &str = include_str!("../../gp-exts/scratch/own_rule/model.toml");
const MOSSHOP: &str = include_str!("../../../templates/mosshop/model.toml");

/// A model with a level of open floor, `cells` wide, the ground's top at
/// 192: the level's character for ground, and how many metatiles the game
/// has.
fn bundle(
    model: &str,
    assets: &str,
    (ground, tiles): (&str, u8),
    cells: usize,
    more: &[(&str, &str)],
) -> Vec<u8> {
    let model = gp_model::Model::parse(model).unwrap();
    let tile = |t: u8| {
        format!(
            "[[metatile]]\ntiles = [{t}, {t}, {t}, {t}]\nsolid = {}\n{}",
            u8::from((1..=3).contains(&t)),
            if tiles == 9 { "kind = 0\n" } else { "" }
        )
    };
    let rows: Vec<String> = (0..15)
        .map(|r| {
            let c = if r >= 12 { ground } else { "." };
            format!("\"{}\",", c.repeat(cells))
        })
        .collect();
    let mut files = vec![
        ("assets.toml", assets.to_owned()),
        (
            "metatiles.toml",
            format!(
                "schema = 1\nasset = \"metatiles\"\n{}",
                (0..tiles).map(tile).collect::<String>()
            ),
        ),
        (
            "level.toml",
            format!(
                "schema = 1\nasset = \"level\"\nrows = [\n{}\n]\n",
                rows.join("\n")
            ),
        ),
    ];
    files.extend(more.iter().map(|(n, t)| (*n, (*t).to_owned())));
    let files = files.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
    Bundle::new(&model, Lifted { files }).to_bytes()
}

fn mosshop() -> Vec<u8> {
    bundle(
        MOSSHOP,
        include_str!("../../../assets/mosshop.toml"),
        ("S", 9),
        32,
        &[(
            "slugs.toml",
            "schema = 1\nasset = \"slugs\"\n[[row]]\nstart = 64\nend = 96\n[[row]]\nstart = 160\nend = 192\n",
        )],
    )
}

/// A picture for the level and one 16 by 16 for each kind, in the spec's
/// order (`KIND.png`).
fn present(spec: &Spec) -> Present {
    let pic = |f: String, w, h| Picture {
        file: f,
        size: [w, h],
    };
    let mut pictures = vec![pic("level.png".into(), 256, 240)];
    pictures.extend(
        spec.kinds
            .iter()
            .map(|k| pic(format!("{}.png", k.name), 16, 16)),
    );
    let look = |id: usize| Look {
        base: Frame {
            id: id as u32,
            ..Frame::default()
        },
        ..Look::default()
    };
    Present {
        frames: (1..pictures.len()).map(|p| vec![p as u32]).collect(),
        pictures,
        kinds: (0..spec.kinds.len())
            .map(|k| vec![Some(look(k)); 8])
            .collect(),
        levels: spec
            .levels
            .iter()
            .map(|_| LevelLook {
                picture: Some(0),
                ..LevelLook::default()
            })
            .collect(),
        ..Present::default()
    }
}

/// A draw as the page's JSON has it.
fn json_of(d: &ArtDraw) -> serde_json::Value {
    let src = match d.src {
        Src::Own(i) => serde_json::json!(["own", i]),
        Src::Art(i) => serde_json::json!(["art", i]),
        _ => panic!("{:?} is in no test here", d.src),
    };
    let mut v = serde_json::json!([
        src, d.x, d.y, d.w, d.h, d.flip_x, d.flip_y, d.alpha, d.cut, d.clip
    ]);
    if d.transform.is_some() || !d.lines.is_empty() {
        let a = v.as_array_mut().unwrap();
        a.push(serde_json::json!(d.transform));
        a.push(serde_json::json!(d.lines));
    }
    v
}

/// Plays `frames` frames with `input` in the page's module and in a native
/// runtime, holds every frame's draws of the one to the other's, and hands
/// each to `see`. Every line of `rules` must be read.
fn both(
    bundle: &[u8],
    rules: &str,
    frames: u32,
    input: &dyn Fn(u32) -> u8,
    see: &mut dyn FnMut(u32, &Spec, &World, &Art, &ArtFrame),
) {
    let mut page = Preview::load(bundle).unwrap();
    let b = Bundle::from_bytes(bundle).unwrap();
    let interp = Interp::from_bundle(&b).unwrap();
    let (exts, _) = gp_exts::registry(&interp.spec().name);
    let mut interp = interp.with_exts(std::sync::Arc::new(exts));
    let present = present(interp.spec());
    page.load_present(&gp_present::text::write(&present))
        .unwrap();
    page.load_art(rules).unwrap();
    let read = ArtRules::read(rules).unwrap();
    assert!(read.skipped.is_empty(), "{:?}", read.skipped);
    let art = Art::new(read, &present).unwrap();
    let mut anim = Animator::new();
    let mut viewer = gp_present::view::Viewer::default();
    viewer.options.sprite_limit = art.rules.limit && viewer.options.sprite_limit;
    let mut painter = Painter::new();
    for f in 0..frames {
        page.step(input(f), false).unwrap();
        let events = interp
            .advance(&InputFrame {
                buttons: input(f).into(),
                ..InputFrame::default()
            })
            .unwrap();
        let (spec, world) = (interp.spec(), interp.world());
        anim.step(&present, spec, world);
        anim.fired(&present, spec, world, &events);
        let scene = anim.scene(&present, spec, world);
        viewer.step(&present, world, &scene);
        painter.step(&art, &scene);
        let framed = viewer.frame(&present, spec, world, &scene, gp_present::view::SUB);
        let fields = |i: usize, n: &str| gp_interp::state::body_field(spec, world, i, n);
        let native = painter.frame_by(
            &art,
            &present,
            &framed,
            present.screen.visible()[3],
            &|_, _, _| false,
            &fields,
        );
        let json: serde_json::Value = serde_json::from_str(&page.art_frame().unwrap()).unwrap();
        let want: Vec<serde_json::Value> = native.draws.iter().map(json_of).collect();
        assert_eq!(json["draws"], serde_json::json!(want), "frame {f}");
        see(f, spec, world, &art, &native);
    }
}

/// The frame's art draws, by file, in the order painted.
fn arts<'a>(art: &'a Art, f: &'a ArtFrame) -> Vec<(&'a str, &'a ArtDraw)> {
    f.draws
        .iter()
        .filter_map(|d| match d.src {
            Src::Art(i) => Some((art.files[i as usize].as_str(), d)),
            _ => None,
        })
        .collect()
}

/// Right, with a hop now and then.
fn right(f: u32) -> u8 {
    if f % 40 < 8 { 0x81 } else { 0x80 }
}

/// GitHub issue 310: Moss Hop under an oblique view. Its bodies and its
/// piece are where the view puts their places, back to front, the same in
/// both painters.
#[test]
fn moss_hop_is_placed_by_an_oblique_view_in_both_painters() {
    let rules = "gp-art 1\nscale 6\nlimit off\n\
        pic player.png a/hero.png 16 20 0 -4\n\
        pic slug.png a/slug.png 16 16 0 0\n\
        #+ view oblique 8 60 1024 0 0 -8192 0 768 more 0 1\n\
        #+ place player.png 1 x y\n\
        #+ place slug.png 0 x field:y\n\
        #+ piece level.png post a/post.png 8 40 -4 -40 1 90 over\n";
    let mut in_front = std::collections::BTreeSet::new();
    both(&mosshop(), rules, 160, &right, &mut |_, _, w, art, f| {
        let a = arts(art, f);
        let at = |n: &str| a.iter().position(|(x, _)| *x == n).unwrap();
        let (hero, post) = (a[at("a/hero.png")].1, a[at("a/post.png")].1);
        // The hero's x is his picture's here, and the room does not
        // scroll before he is past the middle.
        let (x, y) = (w.bodies[0].x.floor(), w.bodies[0].y.floor());
        let foot = gp_present::place::round(y * 768, 1024) + 60;
        let scroll = post.x - (8 + 90 - 4) * 16;
        assert_eq!(hero.x - scroll, x * 16, "{x}");
        assert_eq!(hero.y, (foot - 20) * 16);
        // The slugs' lane is behind his.
        assert!(at("a/slug.png") < at("a/hero.png"));
        in_front.insert(at("a/hero.png") > at("a/post.png"));
    });
    assert_eq!(in_front.len(), 2, "he walks past the post");
}

/// The scratch game with its drifters at `at` in place of its one.
fn scratch(at: &[[i64; 2]]) -> Vec<u8> {
    let one = "[[levels.main.spawn]]\nentity = \"drifter\"\nx = 176\ny = 48\n";
    assert!(SCRATCH.contains(one));
    let all: String = at
        .iter()
        .map(|[x, y]| format!("[[levels.main.spawn]]\nentity = \"drifter\"\nx = {x}\ny = {y}\n\n"))
        .collect();
    bundle(
        &SCRATCH.replace(one, &all),
        include_str!("../../gp-exts/scratch/own_rule/asset-map.toml"),
        ("#", 4),
        16,
        &[],
    )
}

/// Six distances on two lanes: three bodies in the upper half of the
/// screen, on lane 0, and three in the lower, on lane 1.
const SIX: [[i64; 2]; 6] = [
    [8, 24],
    [40, 40],
    [72, 56],
    [104, 140],
    [136, 150],
    [168, 160],
];

/// GitHub issue 311: a camera at the left end of the scratch game looks
/// along it. In every frame of a run each of six bodies at six distances
/// on two lanes stands on its lane's line at the scale its distance gives,
/// the nearer in front, and the page draws what the native runtime does.
/// (Their pixels: crates/gp-look/tests/painters.rs, `camera`.)
#[test]
fn six_bodies_stand_on_a_camera_s_lanes_in_both_painters() {
    let rules = "gp-art 1\nscale 6\nlimit off\n\
        pic drifter.png a/d.png 16 16 0 0\n\
        also drifter.png a/hat.png 8 8 4 -8\n\
        #+ view perspective 128 80 100 60 -60 less\n\
        #+ track 0 -80\n#+ track 1 40\n\
        #+ place drifter.png band:y:-120:240:0,1 x 0\n";
    let (mut lanes, mut far) = (std::collections::BTreeSet::new(), [i64::MAX, 0]);
    both(
        &scratch(&SIX),
        rules,
        240,
        &|_| 0,
        &mut |n, spec, w, art, f| {
            let drifters: Vec<usize> = (0..w.bodies.len())
                .filter(|&i| spec.kinds[w.bodies[i].kind].name == "drifter")
                .collect();
            assert_eq!(drifters.len(), 6, "frame {n}");
            let mut order = Vec::new();
            for (d, hat) in arts(art, f).chunks(2).map(|c| {
                assert_eq!((c[0].0, c[1].0), ("a/d.png", "a/hat.png"));
                (c[0].1, c[1].1)
            }) {
                let i = d.by.unwrap();
                assert_eq!(hat.by, Some(i));
                order.push(i);
                let b = &w.bodies[i];
                let lane = i64::from(b.y.floor() >= 120);
                let z = b.x.floor() + 60;
                lanes.insert(lane);
                far = [far[0].min(z), far[1].max(z)];
                // Where the camera's sums put the foot, in game pixels.
                let scale = 100.0 / z as f64;
                let foot = [
                    128.0 + [-80.0, 40.0][lane as usize] * scale,
                    80.0 + 60.0 * scale,
                ];
                // A point of the draw's box, its transform done.
                let at = |d: &ArtDraw, px: f64, py: f64| {
                    let t = d.transform.unwrap_or(gp_present::place::IDENTITY);
                    let (hx, hy) = (px * d.w as f64 / 2.0, py * d.h as f64 / 2.0);
                    let mid = [d.x as f64 + d.w as f64 / 2.0, d.y as f64 + d.h as f64 / 2.0];
                    [0, 1].map(|k| {
                        (mid[k]
                            + (t[k] as f64 * hx + t[2 + k] as f64 * hy) / 1024.0
                            + t[4 + k] as f64)
                            / 16.0
                    })
                };
                let near = |a: [f64; 2], b: [f64; 2], what: &str| {
                    assert!(
                        (a[0] - b[0]).abs() < 0.1 && (a[1] - b[1]).abs() < 0.1,
                        "frame {n}, body {i}, {what}: {a:?}, not {b:?}"
                    );
                };
                near(at(d, 0.0, 1.0), foot, "foot");
                near(
                    at(d, -1.0, -1.0),
                    [foot[0] - 8.0 * scale, foot[1] - 16.0 * scale],
                    "corner",
                );
                // The hat is over his head, smaller with him.
                near(at(hat, 0.0, 1.0), [foot[0], foot[1] - 16.0 * scale], "hat");
            }
            // The far ones first.
            assert_eq!(order.len(), 6, "frame {n}");
            let z: Vec<i64> = order.iter().map(|&i| w.bodies[i].x.floor()).collect();
            assert!(z.windows(2).all(|p| p[0] >= p[1]), "frame {n}: {z:?}");
        },
    );
    assert_eq!(lanes.len(), 2);
    assert!(far[0] < 100 && far[1] > 200, "{far:?}");
}

/// A body behind the camera is not drawn, nor what is drawn with it, in
/// either painter; it is drawn again when it is past it.
#[test]
fn a_body_behind_the_camera_is_not_drawn() {
    let rules = "gp-art 1\nscale 6\nlimit off\n\
        pic drifter.png a/d.png 16 16 0 0\n\
        also drifter.png a/hat.png 8 8 4 -8\n\
        #+ view perspective 128 80 100 60 100 less\n\
        #+ track 0 0\n\
        #+ place drifter.png 0 x 0\n";
    let mut seen = std::collections::BTreeSet::new();
    both(
        &scratch(&[[40, 48]]),
        rules,
        120,
        &|_| 0,
        &mut |n, spec, w, art, f| {
            let b = w
                .bodies
                .iter()
                .find(|b| spec.kinds[b.kind].name == "drifter")
                .unwrap();
            // One step in front is nearer than the glass.
            let shown = b.x.floor() - 100 > 1;
            assert_eq!(arts(art, f).len(), if shown { 2 } else { 0 }, "frame {n}");
            seen.insert(shown);
        },
    );
    assert_eq!(seen.len(), 2, "it passes the camera");
}
