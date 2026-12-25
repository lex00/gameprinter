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
        Src::Fill(c) => serde_json::json!(["fill", c]),
        _ => panic!("{:?} is in no test here", d.src),
    };
    let mut v = serde_json::json!([
        src, d.x, d.y, d.w, d.h, d.flip_x, d.flip_y, d.alpha, d.cut, d.clip
    ]);
    if d.transform.is_some() || !d.lines.is_empty() || !d.slants.is_empty() {
        let a = v.as_array_mut().unwrap();
        a.push(serde_json::json!(d.transform));
        a.push(serde_json::json!(d.lines));
        if !d.slants.is_empty() {
            a.push(serde_json::json!(d.slants));
        }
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
    both_of(bundle, &present, rules, frames, input, see);
}

/// [`both`] with the game's pictures as `present` makes them.
fn both_of(
    bundle: &[u8],
    present: &dyn Fn(&Spec) -> Present,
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

/// GitHub issue 329: a floor and a ceiling from one camera on the scratch
/// game. At every distance a body is at in the run its foot is on the
/// floor's line for that distance, and over the part of the picture that is
/// under its lane; a higher or lower camera moves the floor's lines and the
/// foot together; the page has the lines the native runtime has.
#[test]
fn a_body_s_foot_stays_on_the_floor_s_line() {
    let mut seen = Vec::new();
    for camera in [60i64, 35] {
        let rules = format!(
            "gp-art 1\nscale 6\nlimit off\n\
             pic drifter.png a/d.png 16 16 0 0\n\
             #+ view perspective 128 80 100 {camera} -60 less\n\
             #+ track 0 -80\n#+ track 1 40\n\
             #+ place drifter.png band:y:-120:240:0,1 x 0\n\
             #+ plane - floor a/floor.png 512 4096 0 4096 256\n\
             #+ plane - sky a/sky.png 64 64 110 64 64\n"
        );
        let mut far = std::collections::BTreeSet::new();
        let mut first = Vec::new();
        both(
            &scratch(&SIX),
            &rules,
            240,
            &|_| 0,
            &mut |n, spec, w, art, f| {
                let a = arts(art, f);
                // The two planes are behind every body.
                assert_eq!([a[0].0, a[1].0], ["a/floor.png", "a/sky.png"]);
                assert_eq!(a.len(), 8, "frame {n}");
                let (floor, sky) = (&a[0].1.lines, &a[1].1.lines);
                let rows = |l: &[[i64; 4]]| (l[0][0], l[l.len() - 1][0]);
                let bottom = i64::from(f.size[1]) - 1;
                assert_eq!((rows(floor), rows(sky)), ((80, bottom), (0, 79)));
                for (_, d) in &a[2..] {
                    let b = &w.bodies[d.by.unwrap()];
                    assert_eq!(spec.kinds[b.kind].name, "drifter");
                    let t = d.transform.unwrap_or(gp_present::place::IDENTITY);
                    // The foot: the middle of the box's bottom edge.
                    let foot = [
                        (d.x + d.w / 2 + t[4]) as f64 / 16.0,
                        (d.y + d.h / 2 + t[5]) as f64 / 16.0 + (t[3] * d.h) as f64 / 32768.0,
                    ];
                    let across = if b.y.floor() >= 120 { 40.0 } else { -80.0 };
                    far.insert(b.x.floor());
                    // The line's own distance is its row of the picture, a
                    // step to a pixel from the bottom up; the one nearest the
                    // body's is the body's line, and of the pictures across it the
                    // one under the foot.
                    let line = floor
                        .iter()
                        .min_by_key(|l| {
                            let off = (128 * 16 + l[3] - (foot[0] * 16.0) as i64).abs();
                            (((4096 * 16 - 1 - l[1]) - 16 * b.x.floor()).abs(), off)
                        })
                        .unwrap();
                    let by = foot[1] - (line[0] as f64 + 0.5);
                    assert!(by.abs() <= 0.6, "frame {n}: {foot:?} on {line:?}");
                    // Two pixels of the picture to a step across, its middle at
                    // 0; under the foot is the lane's place.
                    let at =
                        (foot[0] - 128.0 - line[3] as f64 / 16.0) * 1024.0 / line[2] as f64 / 2.0;
                    let half = 0.6 * across / (line[0] as f64 + 0.5 - 80.0);
                    assert!(
                        (at - across).abs() <= half.abs() + 1.0,
                        "frame {n}: {at}, not {across}"
                    );
                    if n == 0 {
                        first.push(foot[1]);
                    }
                }
                if n == 0 {
                    seen.push((first.clone(), floor.clone()));
                }
            },
        );
        assert!(far.len() > 150, "{} distances", far.len());
        assert!(far.first().unwrap() < &40 && far.last().unwrap() > &200);
    }
    // The lower camera: every foot is nearer the horizon, and so is the
    // floor's every line.
    let (high, low) = (&seen[0], &seen[1]);
    assert!(high.0.iter().zip(&low.0).all(|(h, l)| h > l));
    let src = |l: &[[i64; 4]], row| l.iter().find(|l| l[0] == row).unwrap()[1];
    // (Down to where the lower one's distances are under 0.)
    assert!((90..135).all(|r| src(&high.1, r) < src(&low.1, r)));
}

/// GitHub issue 341: the ground turned by a body's own field, as the page's
/// module and a native runtime both have it: round and round while the
/// player walks, the same lines for the same place, and nothing else of the
/// frame turned.
#[test]
fn a_ground_turns_with_a_body_s_field_in_both_painters() {
    let rules = "gp-art 1\nscale 6\nlimit off\n\
        pic drifter.png a/d.png 16 16 0 0\n\
        #+ view perspective 128 80 100 60 -60 less\n\
        #+ track 0 0\n\
        #+ place drifter.png 0 x 0\n\
        #+ plane - ground a/ground.png 256 512 0 256 128 turn field:x 60\n\
        #+ plane - sky a/sky.png 64 64 110 64 64\n";
    let mut turns = std::collections::BTreeMap::new();
    both(
        &scratch(&SIX),
        rules,
        200,
        &right,
        &mut |n, _, w, art, f| {
            let a = arts(art, f);
            assert_eq!([a[0].0, a[1].0], ["a/ground.png", "a/sky.png"]);
            let (ground, sky) = (a[0].1, a[1].1);
            assert!(ground.lines.is_empty() && sky.slants.is_empty() && !sky.lines.is_empty());
            let bottom = i64::from(f.size[1]) - 1;
            assert_eq!(
                (ground.slants[0][0], ground.slants.last().unwrap()[0]),
                (80, bottom)
            );
            let at = w.bodies[0].x.floor().rem_euclid(60);
            let seen = turns.entry(at).or_insert_with(|| ground.slants.clone());
            assert_eq!(*seen, ground.slants, "frame {n}, {at} of 60");
        },
    );
    assert!(turns.len() > 50, "{} of 60 turns", turns.len());
    // Each turn has lines of its own.
    let lines: std::collections::BTreeSet<_> = turns.values().collect();
    assert_eq!(lines.len(), turns.len());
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

const AIM: &str = include_str!("../../gp-exts/scratch/aim/model.toml");

/// A view for the ball of the scratch game aim, whose level is 512 by 240.
struct Aimed {
    rules: &'static str,
    /// The lane, distance and height of the ball at `x`, `y`.
    place: fn(i64, i64) -> [i64; 3],
    /// How many steps of distance a pixel of the page is, `z` steps from
    /// the start and at a scale; 0 where a pixel is a step.
    grain: fn(i64, i64) -> i64,
    /// Whether the ball's lanes are ground: its row is no more than a lane.
    ground: bool,
}

const AIMED: [Aimed; 3] = [
    // Three lanes of ground, going right and down as they go.
    Aimed {
        rules: "gp-art 1\nscale 6\nlimit off\n\
            pic player.png a/ball.png 16 16 0 0\n\
            #+ view oblique 20 200 1024 0 12288 -40960 0 -1024 more 2 1 0\n\
            #+ place player.png band:y:0:64:2,1,0 x 0\n",
        place: |x, y| [2 - y / 64, x, 0],
        grain: |_, _| 0,
        ground: true,
    },
    // A wall: the ball's row is its height on one lane.
    Aimed {
        rules: "gp-art 1\nscale 6\nlimit off\n\
            pic player.png a/ball.png 16 16 0 0\n\
            #+ view oblique 8 20 1024 0 0 -8192 0 1024 more 0 1\n\
            #+ place player.png 1 x y\n",
        place: |x, y| [1, x, y],
        grain: |_, _| 0,
        ground: false,
    },
    // A camera at the left end over two lanes.
    Aimed {
        rules: "gp-art 1\nscale 6\nlimit off\n\
            pic player.png a/ball.png 16 16 0 0\n\
            #+ view perspective 128 80 100 60 -60 less\n\
            #+ track 0 -80\n#+ track 1 40\n\
            #+ place player.png band:y:0:120:0,1 x 0\n",
        place: |x, y| [y / 120, x, 0],
        // The row is 60 * 100 / z under the horizon.
        grain: |x, scale| (x + 60).pow(2) / (6000 * scale) + 1,
        ground: true,
    },
];

/// GitHub issue 330: a press on the ball's drawn foot is the ball's own
/// place, and a press on a drawn place sends the ball there, under an
/// oblique view and a camera, at two scales; the page's module and a native
/// runtime read the same place, and the run recorded plays again natively
/// to the state the page had on every frame.
#[test]
fn a_press_under_a_view_that_places_is_the_place_it_shows() {
    use gp_present::art::depth::Where;
    use gp_present::art::ground::Under;
    use gp_present::place::At;
    use gp_web::pointer::{PLACE_ONE, spot_in};
    let bundle = bundle(
        AIM,
        include_str!("../../gp-exts/scratch/aim/asset-map.toml"),
        ("#", 4),
        32,
        &[],
    );
    let b = Bundle::from_bytes(&bundle).unwrap();
    for (scale, a) in [1i64, 3]
        .into_iter()
        .flat_map(|s| AIMED.iter().map(move |a| (s, a)))
    {
        let native = || {
            let i = Interp::from_bundle(&b).unwrap();
            let (exts, _) = gp_exts::registry("aim");
            i.with_exts(std::sync::Arc::new(exts))
        };
        let mut game = native();
        let mut present = present(game.spec());
        present.pictures[0].size = [512, 240];
        let art = Art::new(ArtRules::read(a.rules).unwrap(), &present).unwrap();
        assert!(art.rules.skipped.is_empty(), "{:?}", art.rules.skipped);
        let view = art.rules.depth.placing.clone().unwrap();
        let mut page = Preview::load(&bundle).unwrap();
        page.load_present(&gp_present::text::write(&present))
            .unwrap();
        page.load_art(a.rules).unwrap();
        let mut run = Vec::new();
        let mut states = Vec::new();
        // Both runtimes, one frame, to one state.
        let mut step = |page: &mut Preview, game: &mut Interp, at: Option<[i32; 2]>| {
            let input = InputFrame {
                pointer: at.map(|[x, y]| gp_runtime::Pointer { x, y, down: true }),
                ..InputFrame::default()
            };
            page.step_input(&input).unwrap();
            game.advance(&input).unwrap();
            assert_eq!(
                page.state(),
                game.world().canonical(),
                "frame {}",
                run.len()
            );
            run.push(input);
            states.push(page.state());
        };
        step(&mut page, &mut game, None);
        // The spot under a point of the window, in sixteenths: the page's
        // pixel it is in, as gp-controls hands it over.
        let spot = |[x, y]: [i64; 2], [w, h]: [u32; 2]| {
            [(x, w), (y, h)].map(|(v, size)| {
                let px = (v * scale).div_euclid(16);
                let size = i64::from(size) * scale;
                u32::try_from((px * i64::from(PLACE_ONE) + size - 1) / size).unwrap()
            })
        };
        // What a native runtime draws of the state.
        let framed = |game: &Interp| {
            let (spec, world) = (game.spec(), game.world());
            let mut anim = Animator::new();
            anim.step(&present, spec, world);
            let scene = anim.scene(&present, spec, world);
            gp_present::view::Viewer::default().frame(
                &present,
                spec,
                world,
                &scene,
                gp_present::view::SUB,
            )
        };
        let fields = |_: usize, _: &str| None;
        let none = |_: &str, _: &str, _: i64| false;
        let near = |[x, y]: [i32; 2], [bx, by]: [i64; 2], what: &str| {
            // The pixel is a foot's: the ball's is 8 across and 16 down.
            let (gx, gy) = (i64::from(x) - 8, i64::from(y) - 16);
            let (got, want) = ((a.place)(gx, gy), (a.place)(bx, by));
            assert_eq!((got[0], got[2]), (want[0], want[2]), "{what}: {x} {y}");
            let off = (gx - bx).abs();
            assert!(off <= (a.grain)(bx, scale), "{what}: {gx}, not {bx}");
        };
        let mut pressed = 0;
        for (tx, ty) in [
            (200, 40),
            (90, 150),
            (24, 100),
            (150, 10),
            (300, 170),
            (12, 70),
        ] {
            // A press where the view draws the place.
            let f = framed(&game);
            let [lane, distance, height] = (a.place)(tx, ty);
            let to = view
                .point(At {
                    lane,
                    distance,
                    height,
                    ..At::default()
                })
                .unwrap()
                .unwrap();
            let room = if view.on_window() {
                [0, 0]
            } else {
                [f.window.x * 16, f.window.y * 16]
            };
            let size = [f.window.w, f.window.h];
            let at = [to.x - room[0], to.y - room[1]];
            if (0..2).any(|k| at[k] < 0 || at[k] >= i64::from(size[k]) * 16) {
                continue;
            }
            pressed += 1;
            let s = spot(at, size);
            let got = page.place(s[0], s[1]).unwrap();
            near(got, [tx, ty], "the spot pressed");
            let painter = Painter::new();
            let under = painter.under(&art, &present, &f, spot_in(size, s), &none, &fields);
            assert_eq!(under, Under::At(got.map(i64::from)), "natively");
            step(&mut page, &mut game, Some(got));
            for _ in 0..260 {
                step(&mut page, &mut game, None);
            }
            // The ball is there: its middle on the pixel.
            let ball = &game.world().bodies[0];
            let ball = [ball.x.floor(), ball.y.floor()];
            assert_eq!(ball, [i64::from(got[0]) - 8, i64::from(got[1]) - 8]);
            if a.ground {
                assert_eq!((a.place)(ball[0], ball[1])[0], lane, "its lane");
            }
            // And its own drawn foot is its place.
            let f = framed(&game);
            let puts = painter.puts(&art, &present, &f, &none, &fields);
            let Where::At(foot) = puts[0].unwrap().to else {
                panic!("the ball is not drawn");
            };
            let s = spot([foot.x, foot.y], [f.window.w, f.window.h]);
            near(page.place(s[0], s[1]).unwrap(), ball, "its foot");
        }
        assert!(pressed >= 4, "{pressed} presses");
        // The recorded run, with no picture at all.
        let mut again = native();
        for (n, (input, state)) in run.iter().zip(&states).enumerate() {
            again.advance(input).unwrap();
            assert!(again.world().canonical() == *state, "frame {n} differs");
        }
    }
}

/// A spot that is no place of the game is no pointer: the sky over a
/// camera's horizon, beside the lanes, past the level's end, and over an
/// oblique view's back lane. With no such view the pixel is the flat one.
#[test]
fn a_spot_with_no_place_is_no_pointer() {
    let bundle = bundle(
        AIM,
        include_str!("../../gp-exts/scratch/aim/asset-map.toml"),
        ("#", 4),
        32,
        &[],
    );
    let mut page = Preview::load(&bundle).unwrap();
    let mut present = present(
        Interp::from_bundle(&Bundle::from_bytes(&bundle).unwrap())
            .unwrap()
            .spec(),
    );
    present.pictures[0].size = [512, 240];
    page.load_present(&gp_present::text::write(&present))
        .unwrap();
    page.step(0, false).unwrap();
    let at = |page: &Preview, x: u32, y: u32| {
        let one = |v: u32, size: u32| ((u64::from(v) << 24).div_ceil(size.into())) as u32;
        page.place(one(x, 256), one(y, 240))
    };
    assert_eq!(at(&page, 128, 40), Some([128, 40]));
    page.load_art(AIMED[2].rules).unwrap();
    assert_eq!(at(&page, 128, 40), None, "the sky");
    assert_eq!(at(&page, 128, 80), None, "the horizon");
    // 60 rows down a step across is a pixel; the ground is -140 to 100.
    assert!(at(&page, 220, 140).is_some());
    assert_eq!(at(&page, 230, 140), None, "beside the lanes");
    // Ten rows down is 600 steps off, past the 512 of the level.
    assert_eq!(at(&page, 128, 90), None, "past the level's end");
    assert!(at(&page, 128, 92).is_some());
    page.load_art(AIMED[0].rules).unwrap();
    assert_eq!(at(&page, 128, 95), None, "over the back lane");
    assert!(at(&page, 128, 120).is_some());
    // The wall is all of the level, and the picture past it no place.
    page.load_art(AIMED[1].rules).unwrap();
    assert_eq!(at(&page, 128, 100), Some([120 + 8, 80 + 16]));
}

/// Two kinds with place rules of their own: a press on the drawn foot of
/// either is that one's place, by its own rule (a field of it too), and a
/// press on neither is read by the rule the theme gives first.
#[test]
fn a_press_on_a_body_is_read_by_its_own_rule() {
    use gp_present::art::depth::Where;
    use gp_present::art::ground::Under;
    let rules = "gp-art 1\nscale 6\nlimit off\n\
        pic player.png a/p.png 16 16 0 0\npic drifter.png a/d.png 16 16 0 0\n\
        #+ view oblique 8 20 1024 0 0 -8192 0 1024 more 0 1\n\
        #+ place player.png 1 x y\n#+ place drifter.png 0 x field:y\n";
    let b = Bundle::from_bytes(&scratch(&SIX)).unwrap();
    let interp = Interp::from_bundle(&b).unwrap();
    let (spec, world) = (interp.spec(), interp.world());
    let present = present(spec);
    let art = Art::new(ArtRules::read(rules).unwrap(), &present).unwrap();
    let mut anim = Animator::new();
    anim.step(&present, spec, world);
    let scene = anim.scene(&present, spec, world);
    let f = gp_present::view::Viewer::default().frame(
        &present,
        spec,
        world,
        &scene,
        gp_present::view::SUB,
    );
    let fields = |i: usize, n: &str| gp_interp::state::body_field(spec, world, i, n);
    let none = |_: &str, _: &str, _: i64| false;
    let painter = Painter::new();
    let under = |at| painter.under(&art, &present, &f, at, &none, &fields);
    let mut kinds = std::collections::BTreeSet::new();
    for (i, put) in painter
        .puts(&art, &present, &f, &none, &fields)
        .iter()
        .enumerate()
    {
        let (Some(put), Some(b)) = (put, f.scene.bodies[i]) else {
            continue;
        };
        let Where::At(foot) = put.to else {
            panic!("body {i} is not drawn");
        };
        assert_eq!(under([foot.x, foot.y]), Under::At([b.x + 8, b.y + 16]));
        kinds.insert(put.at.lane);
    }
    assert_eq!(kinds.len(), 2, "both kinds are drawn");
    // On no body: 200 across and 100 down is 192 along and 80 down lane 1.
    assert_eq!(under([200 * 16, 100 * 16]), Under::At([200, 96]));
}

/// GitHub issue 357: where every rule's height is a field of the body's
/// own, a press on no body is read at the ground, as by a rule whose height
/// is 0; and one whose distance is a field too reads no open ground.
#[test]
fn a_press_is_read_at_the_ground_when_every_height_is_a_field() {
    let bundle = bundle(
        AIM,
        include_str!("../../gp-exts/scratch/aim/asset-map.toml"),
        ("#", 4),
        32,
        &[],
    );
    let mut page = Preview::load(&bundle).unwrap();
    let mut present = present(
        Interp::from_bundle(&Bundle::from_bytes(&bundle).unwrap())
            .unwrap()
            .spec(),
    );
    present.pictures[0].size = [512, 240];
    page.load_present(&gp_present::text::write(&present))
        .unwrap();
    page.step(0, false).unwrap();
    let spots = [[128, 80], [128, 92], [220, 140], [230, 140], [100, 200]];
    let mut places = |rules: &str| {
        page.load_art(rules).unwrap();
        spots.map(|s| {
            let [x, y] = [(s[0], 256u32), (s[1], 240)]
                .map(|(v, size)| (u64::from(v as u32) << 24).div_ceil(size.into()) as u32);
            page.place(x, y)
        })
    };
    let rules = AIMED[2].rules;
    let line = rules.lines().find(|l| l.contains("#+ place")).unwrap();
    let to = |tail: &str| {
        let (head, _) = line.trim_end().rsplit_once(' ').unwrap();
        rules.replace(line, &format!("{head} {tail}"))
    };
    let want = places(rules);
    assert!(line.trim_end().ends_with(" 0"), "{line}");
    assert!(want[0].is_none() && want[1].is_some() && want[4].is_some());
    assert_eq!(places(&to("field:vy")), want);
    let far = to("0").replace(" x 0", " field:vx 0");
    assert_ne!(far, rules);
    assert_eq!(places(&far), [None; 5]);
}

/// Moss Hop with its own level (templates/mosshop/level-data).
fn mosshop_level() -> Vec<u8> {
    let model = gp_model::Model::parse(MOSSHOP).unwrap();
    let files = [
        ("assets.toml", include_str!("../../../assets/mosshop.toml")),
        (
            "metatiles.toml",
            include_str!("../../../templates/mosshop/level-data/metatiles.toml"),
        ),
        (
            "level.toml",
            include_str!("../../../templates/mosshop/level-data/level.toml"),
        ),
        (
            "slugs.toml",
            include_str!("../../../templates/mosshop/level-data/slugs.toml"),
        ),
    ];
    let files = files.map(|(k, v)| (k.to_owned(), v.to_owned())).into();
    Bundle::new(&model, Lifted { files }).to_bytes()
}

/// GitHub issue 338: a far layer at half rate behind Moss Hop's level. Over
/// a recorded walk (a baseline, its input as gp plays it) it slides half as
/// far as the level, covers the window from edge to edge, and shows where a
/// coin was taken; both painters have the same draws in every frame.
/// Without its line, the frames are as they were.
#[test]
fn a_far_layer_slides_half_as_far_as_moss_hop_s_level_in_both_painters() {
    let walk = gp_interp::baseline::ModelBaseline {
        format: "0.1.0".into(),
        model: "mosshop".into(),
        level: "main".into(),
        description: None,
        recorded: "hand".into(),
        frames: 420,
        holds: [
            "right@20-419",
            "a@48-56",
            "a@93-112",
            "a@139-150",
            "a@191-203",
            "a@259-287",
            "a@325-332",
            "a@336-357",
            "a@376-391",
        ]
        .map(str::to_owned)
        .into(),
        digest: String::new(),
        expects: Default::default(),
    };
    let held: Vec<u8> = walk
        .input()
        .unwrap()
        .frames
        .iter()
        .map(|f| u8::try_from(InputFrame::from(f).buttons).unwrap())
        .collect();
    let frames = held.len() as u32;
    let input = |f: u32| held[f as usize];
    // The emptied cell's picture, and the next with its backdrop clear.
    let empty = std::cell::Cell::new(0);
    let pictures = |spec: &Spec| {
        let mut p = present(spec);
        p.pictures[0].size = [512, 240];
        let n = p.pictures.len() as u32;
        empty.set(n);
        for f in ["sky.png", "sky-clear.png"] {
            p.pictures.push(Picture {
                file: f.into(),
                size: [16, 16],
            });
        }
        p.levels[0].cells = Some(gp_present::CellLook {
            kinds: vec![(gp_sim::spec::Tile::Empty as u8, n, n + 1)],
            ..Default::default()
        });
        p
    };
    let plain = "gp-art 1\nscale 6\nlimit off\npic level.png a/level.png 512 240 0 0\n\
        pic player.png a/hero.png 16 20 0 -4\n";
    let far = format!(
        "{plain}#+ far_layer level.png hills a/hills.png 96 64 0 120 512 1024 along behind\n"
    );
    // Each frame of the walk: the level's left edge and a copy's, then the
    // frame with neither the layer nor what stands on it.
    let (mut slid, mut without, mut emptied) = (Vec::new(), Vec::new(), 0);
    let bundle = mosshop_level();
    both_of(
        &bundle,
        &pictures,
        &far,
        frames,
        &input,
        &mut |n, _, _, art, f| {
            let is = |d: &ArtDraw, file: &str| matches!(d.src, Src::Art(i) if art.files[i as usize] == file);
            let level = f.draws.iter().position(|d| is(d, "a/level.png")).unwrap();
            let copies = &f.draws[..level];
            assert!(copies.iter().all(|d| is(d, "a/hills.png")), "frame {n}");
            // Edge to edge, each against the next.
            let (first, last) = (&copies[0], &copies[copies.len() - 1]);
            assert!(first.x <= 0 && last.x + last.w >= 256 * 16, "frame {n}");
            assert!(copies.windows(2).all(|c| c[0].x + c[0].w == c[1].x));
            slid.push([f.draws[level].x / 16, first.x / 16]);
            let clear = Src::Own(empty.get() + 1);
            emptied = emptied.max(f.draws.iter().filter(|d| d.src == clear).count());
            let mut rest = f.draws.clone();
            rest.retain(|d| !is(d, "a/hills.png") && !matches!(d.src, Src::Fill(_)));
            for d in rest.iter_mut().filter(|d| d.src == clear) {
                d.src = Src::Own(empty.get());
            }
            without.push(rest);
        },
    );
    // On every frame the layer is where half the level's way puts it,
    // whichever of its copies is at the window's edge.
    for [level, hills] in &slid {
        assert_eq!((hills + (-level).div_euclid(2)).rem_euclid(96), 0);
    }
    // Its own way, a frame's step at a time, is half the level's.
    let step = |w: &[[i64; 2]]| (w[1][1] - w[0][1] + 48).rem_euclid(96) - 48;
    let went = [
        slid[slid.len() - 1][0] - slid[0][0],
        slid.windows(2).map(step).sum(),
    ];
    assert_eq!(went, [-256, -128]);
    assert!(emptied > 0, "the walk takes a coin");
    let mut at = 0;
    both_of(
        &bundle,
        &pictures,
        plain,
        frames,
        &input,
        &mut |n, _, _, _, f| {
            assert_eq!(f.draws, without[at], "frame {n}");
            at += 1;
        },
    );
}
