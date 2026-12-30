//! A camera that moves and turns (GitHub issue 326), on the scratch game
//! `glide`: its hook flies a glider the stick steers, and the look's camera
//! is where the glider is. The run is the game's baseline; the page's module
//! (this crate) and a native runtime are run side by side. No ROM: its
//! pictures are from its authored assets.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use gp_interp::baseline::ModelBaseline;
use gp_interp::{Bundle, Interp, Lifted};
use gp_present::art::{Art, ArtDraw, ArtFrame, ArtRules, Painter, Src, cmp_holds};
use gp_present::view::Viewer;
use gp_present::{Animator, Present};
use gp_runtime::{InputFrame, Runtime};
use gp_sim::{Spec, World};
use gp_web::Preview;
use serde_json::json;

fn dir_of(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../gp-exts/scratch")
        .join(name)
}

struct Game {
    name: &'static str,
    bundle: Vec<u8>,
    present: Present,
    rules: String,
    run: ModelBaseline,
    input: Vec<InputFrame>,
}

fn game() -> Game {
    game_of("glide", "flight.txt")
}

/// The scratch game `name` with its look `look`.
fn game_of(name: &'static str, look: &str) -> Game {
    let dir = dir_of(name);
    let built = gp_assets::authored::Authored::load(&dir)
        .unwrap()
        .build()
        .unwrap();
    let map = gp_assets::AssetMap::parse(&built.map_text).unwrap();
    let (files, _) = gp_assets::lift(&built.image, &map, &built.map_text).unwrap();
    let out = tempfile::tempdir().unwrap();
    for f in &files {
        std::fs::write(out.path().join(&f.name), &f.bytes).unwrap();
    }
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
    let model = gp_model::Model::parse(&read("model.toml")).unwrap();
    let bundle = Bundle::new(&model, Lifted::read_dir(out.path(), &model).unwrap()).to_bytes();
    let interp = Interp::from_bundle(&Bundle::from_bytes(&bundle).unwrap()).unwrap();
    let art = gp_look::present::art(&model, interp.spec(), out.path()).unwrap();
    let run: ModelBaseline = toml::from_str(&read("baselines/main.toml")).unwrap();
    let input = run.input().unwrap();
    Game {
        name,
        bundle,
        present: art.present,
        rules: read(look),
        input: input.frames.iter().map(InputFrame::from).collect(),
        run,
    }
}

fn native(g: &Game) -> Interp {
    let interp = Interp::from_bundle(&Bundle::from_bytes(&g.bundle).unwrap()).unwrap();
    interp.with_exts(std::sync::Arc::new(gp_exts::registry(g.name).0))
}

/// What the page is given for a draw.
fn json_of(d: &ArtDraw) -> serde_json::Value {
    let src = match d.src {
        Src::Art(i) => json!(["art", i]),
        Src::Own(i) => json!(["own", i]),
        _ => panic!("{:?} is in no test here", d.src),
    };
    let mut v = json!([
        src, d.x, d.y, d.w, d.h, d.flip_x, d.flip_y, d.alpha, d.cut, d.clip
    ]);
    let a = v.as_array_mut().unwrap();
    if d.transform.is_some() || !d.slants.is_empty() {
        a.push(json!(d.transform));
        a.push(json!(d.lines));
    }
    if !d.slants.is_empty() {
        a.push(json!(d.slants));
    }
    // A body in a burst of light: how far toward white, the fourteenth.
    if d.white > 0 {
        let empty: [i64; 0] = [];
        for at in a.len()..13 {
            a.push(if at == 10 { json!(null) } else { json!(empty) });
        }
        a.push(json!(d.white));
    }
    v
}

/// Plays the baseline in the page's module and natively, holds the two to
/// one state and one list of draws on every frame, and hands each to `see`.
fn both(g: &Game, see: &mut dyn FnMut(usize, &Spec, &World, &Art, &ArtFrame)) {
    let mut page = Preview::load(&g.bundle).unwrap();
    page.load_present(&gp_present::text::write(&g.present))
        .unwrap();
    page.load_art(&g.rules).unwrap();
    let rules = ArtRules::read(&g.rules).unwrap();
    assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
    let art = Art::new(rules, &g.present).unwrap();
    let mut game = native(g);
    let (mut anim, mut painter) = (Animator::new(), Painter::new());
    let mut viewer = Viewer::default();
    viewer.options.sprite_limit = art.rules.limit && viewer.options.sprite_limit;
    let p = &g.present;
    for (n, input) in g.input.iter().enumerate() {
        page.step_input(input).unwrap();
        let events = game.advance(input).unwrap();
        let (spec, world) = (game.spec(), game.world());
        assert!(page.state() == world.canonical(), "frame {n}'s state");
        anim.step(p, spec, world);
        anim.fired(p, spec, world, &events);
        let scene = anim.scene(p, spec, world);
        viewer.step(p, world, &scene);
        painter.step(&art, &scene);
        let framed = viewer.frame(p, spec, world, &scene, gp_present::view::SUB);
        let holds = |c: &str, cmp: &str, v: i64| {
            let at = spec.counters.names().position(|x| x == c);
            at.is_some_and(|i| cmp_holds(cmp, world.counters[i], v))
        };
        let fields = |i: usize, f: &str| gp_interp::state::body_field(spec, world, i, f);
        let frame = painter.frame_by(&art, p, &framed, p.screen.visible()[3], &holds, &fields);
        let got: serde_json::Value = serde_json::from_str(&page.art_frame().unwrap()).unwrap();
        let want: Vec<_> = frame.draws.iter().map(json_of).collect();
        assert_eq!(got["draws"], json!(want), "frame {n}'s draws");
        see(n, spec, world, &art, &frame);
    }
}

/// A point of a draw's box, from its middle in sixteenths, on the window.
fn on_window(d: &ArtDraw, at: [f64; 2]) -> [f64; 2] {
    let t = d
        .transform
        .unwrap_or([1024, 0, 0, 1024, 0, 0])
        .map(|v| v as f64);
    [
        (d.x as f64) + (d.w as f64) / 2.0 + (t[0] * at[0] + t[2] * at[1]) / 1024.0 + t[4],
        (d.y as f64) + (d.h as f64) / 2.0 + (t[1] * at[0] + t[3] * at[1]) / 1024.0 + t[5],
    ]
}

/// And the other way.
fn in_box(d: &ArtDraw, at: [f64; 2]) -> [f64; 2] {
    let t = d
        .transform
        .unwrap_or([1024, 0, 0, 1024, 0, 0])
        .map(|v| v as f64);
    let x = at[0] - d.x as f64 - d.w as f64 / 2.0 - t[4];
    let y = at[1] - d.y as f64 - d.h as f64 / 2.0 - t[5];
    let det = (t[0] * t[3] - t[1] * t[2]) / 1024.0;
    [(t[3] * x - t[2] * y) / det, (t[0] * y - t[1] * x) / det]
}

/// How far, in game pixels, the point `at` of the window is from where the
/// ground's draw has the spot `x`, `y` of the field, whose picture has a
/// pixel for a step and 0, 0 at its middle's bottom edge. The first is by the
/// line's own numbers, as the painters read them
/// ([`gp_present::place::Slant`]); the second is worked out between the
/// middles of two lines. What the painters put there is measured on their
/// pixels: `crates/gp-look/tests/ground.rs`, `scripts/web/page/ground.test.mjs`.
fn off_spot(ground: &ArtDraw, at: [f64; 2], [x, y]: [i64; 2]) -> [f64; 2] {
    let b = in_box(ground, at);
    let right = (b[0] + ground.w as f64 / 2.0) / 16.0;
    let down = (b[1] + ground.h as f64 / 2.0 + ground.y as f64) / 16.0;
    let row = (down.floor() as i64).clamp(
        ground.slants[0][0],
        ground.slants[ground.slants.len() - 1][0],
    );
    let line = |row: i64| -> [f64; 8] {
        let k = (row - ground.slants[0][0]).clamp(0, ground.slants.len() as i64 - 1);
        ground.slants[k as usize].map(|v| v as f64 / 65536.0)
    };
    let l = line(row);
    assert_eq!(l[0] * 65536.0, row as f64);
    let into = down - row as f64 - 0.5;
    let side = |v: f64| v - (v / 1024.0).round() * 1024.0;
    // How far a point of the picture is from the spot's, the picture
    // repeated, in game pixels: a step across is the line's, and `down` is a
    // step down there.
    let far = |[u, v]: [f64; 2], down: [f64; 2]| {
        let (u, v) = (side(x as f64 + 512.0 - u), side(-(y as f64) - v));
        let det = l[3] * down[1] - l[4] * down[0];
        ((u * down[1] - v * down[0]) / det).hypot((l[3] * v - l[4] * u) / det)
    };
    let middle = |l: [f64; 8]| [l[1] + l[3] * right, l[2] + l[4] * right];
    let (here, next) = (
        middle(l),
        middle(line(row + if into < 0.0 { -1 } else { 1 })),
    );
    // The next line may start in another copy of the picture.
    let next = [0, 1].map(|k| here[k] + side(next[k] - here[k]));
    // The way from the one to the other as a camera sees it: a line's step is
    // as long as the line is far.
    let far_off = |l: [f64; 8]| l[3].hypot(l[4]);
    let (a, b) = (
        (1.0 - into.abs()) / far_off(l),
        into.abs() / far_off(line(row + if into < 0.0 { -1 } else { 1 })),
    );
    let between = [0, 1].map(|k| (here[k] * a + next[k] * b) / (a + b));
    // The line's own steps, `into` rows from its middle.
    let near = l[7] / (l[7] + into);
    assert!(near > 0.0, "a foot over the horizon");
    let own = [1, 2].map(|k| l[k] + l[k + 4] * into * near + l[k + 2] * near * right);
    let down = [5, 6].map(|k| (l[k] - l[k - 2] * right / l[7]) * near * near);
    [
        far(own, down),
        far(between, [0, 1].map(|k| next[k] - here[k])),
    ]
}

/// Every post's foot is on its spot of the ground in every frame it is
/// drawn in, as the camera flies, turns, leans and noses up and down; one
/// behind the camera is not drawn; and each side of a post is seen.
#[test]
fn a_post_s_foot_stays_on_its_spot_of_the_ground() {
    let g = game();
    let mut offs: Vec<[f64; 2]> = Vec::new();
    let (mut by_count, mut sides) = (BTreeMap::<usize, usize>::new(), BTreeSet::new());
    let mut turned = [[i64::MAX, i64::MIN]; 4];
    let mut behind = 0;
    both(&g, &mut |n, spec, world, art, f| {
        let of = |f: &ArtDraw| match f.src {
            Src::Art(i) => art.files[i as usize].clone(),
            _ => String::new(),
        };
        let counter = |name: &str| {
            let at = spec.counters.names().position(|x| x == name).unwrap();
            world.counters[at]
        };
        let now = ["heading", "nose", "lean", "high"].map(counter);
        for (k, v) in now.into_iter().enumerate() {
            turned[k] = [turned[k][0].min(v), turned[k][1].max(v)];
        }
        let ground = f.draws.iter().find(|d| of(d) == "art/field.png").unwrap();
        // The posts drawn, far to near, and the spots of those ahead.
        let posts: Vec<&ArtDraw> = f
            .draws
            .iter()
            .filter(|d| d.slants.is_empty() && !of(d).contains("hills"))
            .collect();
        let me = &world.bodies[0];
        let (hx, hy) = {
            let a = now[0] as f64 / 65536.0 * std::f64::consts::TAU;
            a.sin_cos()
        };
        let pitch = now[1] as f64 / 65536.0 * std::f64::consts::TAU;
        let mut ahead: Vec<(f64, [i64; 2])> = world.bodies[1..4]
            .iter()
            .map(|b| {
                let (x, y) = (b.x.floor(), b.y.floor());
                let (dx, dy) = ((x - me.x.floor()) as f64, (y - me.y.floor()) as f64);
                let level = dx * hx + dy * hy;
                (level * pitch.cos() - now[3] as f64 * pitch.sin(), [x, y])
            })
            .collect();
        // Sixty-four times its size is as near as a thing is drawn.
        ahead.retain(|(z, _)| *z > 160.0 / 64.0);
        behind += 3 - ahead.len();
        assert_eq!(posts.len(), ahead.len(), "frame {n}: {ahead:?}");
        ahead.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut on = 0;
        for (d, (_, spot)) in posts.iter().zip(ahead) {
            let foot = on_window(d, [0.0, d.h as f64 / 2.0]);
            if !(0.0..4096.0).contains(&foot[0]) || !(0.0..3584.0).contains(&foot[1]) {
                continue;
            }
            on += 1;
            sides.insert((of(d), d.flip_x));
            offs.push(off_spot(ground, foot, spot));
        }
        *by_count.entry(on).or_default() += 1;
    });
    let of = |k: usize| {
        let all = || offs.iter().map(|o| o[k]);
        [
            all().fold(0.0, f64::max),
            all().sum::<f64>() / offs.len() as f64,
        ]
    };
    let ([own, own_mean], [between, between_mean]) = (of(0), of(1));
    println!("frames: {}, feet measured: {}", g.input.len(), offs.len());
    println!("frames by posts on the window: {by_count:?}, posts behind: {behind}");
    println!("heading, nose, lean, high: {turned:?}");
    println!("off its spot by its line, game pixels: {own:.4} at most, {own_mean:.4} on average");
    println!("off its spot between the lines: {between:.4} at most, {between_mean:.4} on average");
    println!("sides seen: {sides:?}");
    assert!(offs.len() > 500, "{}", offs.len());
    assert!(by_count.get(&3).is_some_and(|n| *n > 60), "{by_count:?}");
    assert!(behind > 0);
    assert!(sides.len() >= 6, "{sides:?}");
    assert!(between < 0.2, "{between}");
    // A line has the plane's own steps all through (GitHub issue 362).
    assert!(own < 0.2, "{own}");
}

/// The sides of the picture the painters are measured with: a point of it is
/// as red as it is far across and as green as it is far down, so the colour of
/// a pixel says which point it shows.
const CHART: f64 = 256.0;
/// How many of its pixels a game pixel at the foot is, both ways.
const FINER: f64 = 8.0;

/// What a machine's math library makes of a sine or cosine: they agree only
/// to the last bit or so, which is all that can differ here (the rest is
/// plain arithmetic, the same everywhere, and the ground's lines are whole
/// numbers).
type Libm = fn(f64) -> f64;

/// A camera as it is, in floating point.
struct Eye {
    /// Across, along and up.
    at: [f64; 3],
    /// The sine and cosine of its heading, its pitch and its roll.
    turns: [(f64, f64); 3],
}

impl Eye {
    fn new(at: [i64; 3], turns: [i64; 3], libm: Libm) -> Self {
        Eye {
            at: at.map(|v| v as f64),
            turns: turns.map(|t| {
                let (s, c) = (t as f64 / 65536.0 * std::f64::consts::TAU).sin_cos();
                (libm(s), libm(c))
            }),
        }
    }

    /// Where a spot of the ground is on the window in game pixels, times how
    /// far ahead it is, and that.
    fn point(&self, [x, y]: [f64; 2]) -> [f64; 3] {
        let [(sh, ch), (sp, cp), (sr, cr)] = self.turns;
        let (dx, dy, dz) = (x - self.at[0], y - self.at[1], -self.at[2]);
        let (right, level) = (dx * ch - dy * sh, dx * sh + dy * ch);
        let (up, ahead) = (dz * cp - level * sp, level * cp + dz * sp);
        [
            128.0 * ahead + 160.0 * (right * cr - up * sr),
            96.0 * ahead - 160.0 * (right * sr + up * cr),
            ahead,
        ]
    }

    /// The spot of the ground at a point of the window before it leans.
    fn spot(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let [(sh, ch), (sp, cp), _] = self.turns;
        let (right, over) = (x - 128.0, 96.0 - y);
        let level = 160.0 * cp - over * sp;
        let far = -self.at[2] / (160.0 * sp + over * cp);
        [
            self.at[0] + far * (right * ch + level * sh),
            self.at[1] + far * (level * ch - right * sh),
        ]
    }
}

/// A foot at `at` (sixteenths of a game pixel on the window) that stands on
/// `spot`, as the painters are measured with it: the ground's draw, its
/// picture the chart ([`CHART`]) laid with its middle on the spot and
/// [`FINER`] pixels to a game pixel there, and `to`, the way from a point of
/// the chart to the window. A picture laid another way is the same lines with
/// their numbers for that picture. None where the ground has no line, or only
/// its smoothed edge.
fn foot(ground: &ArtDraw, eye: &Eye, at: [f64; 2], spot: [i64; 2]) -> Option<serde_json::Value> {
    let b = in_box(ground, at);
    let right = (b[0] + ground.w as f64 / 2.0) / 16.0;
    let down = (b[1] + ground.h as f64 / 2.0 + ground.y as f64) / 16.0;
    let row = down.floor() as i64;
    let left = ground.x as f64 / 16.0;
    let l = ground.slants.iter().find(|l| l[0] == row)?;
    let f = |k: usize| l[k] as f64 / 65536.0;
    // The far edge of one that leans is smoothed into what is behind it.
    if ground.transform.is_some() && row == ground.slants[0][0] {
        return None;
    }
    // A game pixel right and one down at the foot, in the field's pixels, and
    // the way back from those to the chart's.
    let a = [f(3), f(4)];
    let d = match l[7] {
        // Straight down: the same all through.
        0 => [f(5), f(6)],
        _ => [5, 6].map(|k| f(k) - f(k - 2) * right / f(7)),
    };
    let det = a[0] * d[1] - a[1] * d[0];
    let to_chart = |[u, v]: [f64; 2]| {
        [
            FINER * (d[1] * u - d[0] * v) / det,
            FINER * (a[0] * v - a[1] * u) / det,
        ]
    };
    // One that leans is smoothed over the lines beside it.
    let beside = if ground.transform.is_some() { 2 } else { 0 };
    let lines: Vec<[i64; 8]> = ground
        .slants
        .iter()
        .filter(|l| (l[0] - row).abs() <= beside)
        .map(|l| {
            let f = |k: usize| l[k] as f64 / 65536.0;
            // What the line shows over the foot, from the spot, in the
            // field's pixels: the copy of the field by the camera's own.
            let eyes = eye.spot([left + right, l[0] as f64 + 0.5]);
            let near = |v: f64, to: f64| v + ((to - v) / 1024.0).round() * 1024.0;
            let from = [
                near(f(1) + f(3) * right - 512.0, eyes[0]) - spot[0] as f64,
                near(f(2) + f(4) * right, -eyes[1]) + spot[1] as f64,
            ];
            let start = to_chart([from[0] - f(3) * right, from[1] - f(4) * right]);
            let [across, step] = [to_chart([f(3), f(4)]), to_chart([f(5), f(6)])];
            let fine = |v: f64| (v * 65536.0).round() as i64;
            let on = start.map(|v| fine((v + CHART / 2.0).rem_euclid(CHART)));
            [
                l[0],
                on[0],
                on[1],
                fine(across[0]),
                fine(across[1]),
                fine(step[0]),
                fine(step[1]),
                l[7],
            ]
        })
        .collect();
    // The same for each point of the chart: the three of a corner say it all.
    let back = |[u, v]: [f64; 2]| {
        let (u, v) = (u / FINER, v / FINER);
        eye.point([
            spot[0] as f64 + a[0] * u + d[0] * v,
            spot[1] as f64 - a[1] * u - d[1] * v,
        ])
    };
    let mid = -CHART / 2.0;
    let [o, u, v] = [[mid, mid], [mid + 1.0, mid], [mid, mid + 1.0]].map(back);
    let ahead = back([0.0, 0.0])[2];
    let to: Vec<f64> = (0..3)
        .flat_map(|k| [u[k] - o[k], v[k] - o[k], o[k]])
        .map(|v| format!("{:.6e}", v / ahead).parse().unwrap())
        .collect();
    Some(json!({
        "foot": at.map(|v| v / 16.0), "row": row, "to": to,
        "draw": [["art", 0], ground.x, ground.y, ground.w, ground.h, false, false, 255, [], null, ground.transform, [], lines],
    }))
}

/// How far a line's own numbers, in 65536ths of a pixel of the chart, may be
/// from the kept ones on another machine: a 4096th of a pixel.
const LINE_OFF: i64 = 16;
/// How far a foot worked out from `to` may be from the kept one's, in game
/// pixels. The painters are held to one whole pixel.
const TO_OFF: f64 = 0.001;

/// Where two lists of feet differ by more than another machine's math does
/// (GitHub issue 370), or None: everything is the same but a line's numbers,
/// to [`LINE_OFF`], and `to`, which has each corner of the chart on the
/// window to [`TO_OFF`].
fn feet_differ(kept: &serde_json::Value, made: &serde_json::Value) -> Option<String> {
    let list = |v: &serde_json::Value| v.as_array().cloned().unwrap_or_default();
    let (a, b) = (list(kept), list(made));
    if a.len() != b.len() {
        return Some(format!("{} feet kept, {} made", a.len(), b.len()));
    }
    // The foot without the numbers that are compared by how near they are.
    let rest = |f: &serde_json::Value| {
        let mut f = f.clone();
        f["to"] = json!(null);
        for l in f["draw"][12].as_array_mut().into_iter().flatten() {
            for k in 1..7 {
                l[k] = json!(null);
            }
        }
        f
    };
    let lines = |f: &serde_json::Value| -> Vec<[i64; 8]> {
        serde_json::from_value(f["draw"][12].clone()).unwrap()
    };
    let corners = |f: &serde_json::Value| -> Vec<[f64; 2]> {
        let to: Vec<f64> = serde_json::from_value(f["to"].clone()).unwrap();
        // About the foot: far from it the way there may pass the horizon.
        let mid = CHART / 2.0;
        [[-8.0, -8.0], [8.0, -8.0], [-8.0, 8.0], [8.0, 8.0]]
            .map(|[u, v]| {
                let [x, y, z] =
                    [0, 3, 6].map(|k| to[k] * (mid + u) + to[k + 1] * (mid + v) + to[k + 2]);
                [x / z, y / z]
            })
            .to_vec()
    };
    let round = (CHART * 65536.0) as i64;
    for (n, (a, b)) in a.iter().zip(&b).enumerate() {
        if rest(a) != rest(b) {
            return Some(format!("foot {n}: {a} kept, {b} made"));
        }
        for (la, lb) in lines(a).iter().zip(&lines(b)) {
            for k in 1..7 {
                let mut off = (la[k] - lb[k]).abs();
                // Where a line starts goes round the chart.
                if k < 3 {
                    off = off.min(round - off);
                }
                if off > LINE_OFF {
                    return Some(format!("foot {n}: line {la:?} kept, {lb:?} made"));
                }
            }
        }
        for (ca, cb) in corners(a).iter().zip(&corners(b)) {
            let off = (ca[0] - cb[0]).hypot(ca[1] - cb[1]);
            if off.is_nan() || off > TO_OFF {
                return Some(format!("foot {n}: {} kept, {} made", a["to"], b["to"]));
            }
        }
    }
    None
}

/// The feet both painters are measured on, in `scripts/web/page/feet.json`:
/// each post's over the flight, and points all over the window from cameras
/// that look every way. After a change of the ground's lines write it again:
/// `GP_WRITE_PAINTERS=1 cargo test -p gp-web --test camera`. The kept ones
/// are held to by how near they are, since a sine's last bit is the
/// machine's own; sines moved by that bit both ways keep to it too.
#[test]
fn the_feet_are_as_kept_for_the_painters() {
    let g = game();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/web/page/feet.json");
    let made = feet(&g, |v| v);
    if std::env::var_os("GP_WRITE_PAINTERS").is_some() {
        let text = made.to_string().replace("},{\"draw\"", "},\n{\"draw\"") + "\n";
        std::fs::write(&path, text).unwrap();
    }
    let kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let differ = |made: &serde_json::Value| {
        for k in ["note", "size", "chart"] {
            assert_eq!(kept[k], made[k], "{k}");
        }
        ["flight", "window"].into_iter().find_map(|part| {
            Some(format!(
                "{part}, {}",
                feet_differ(&kept[part], &made[part])?
            ))
        })
    };
    if let Some(what) = differ(&made) {
        panic!(
            "the feet are other than {} has them ({what}): write it again with GP_WRITE_PAINTERS=1, then run crates/gp-look/tests/ground.rs and scripts/web/page/ground.test.mjs",
            path.display()
        );
    }
    // Another machine's sines: the text is another, and the feet hold.
    for libm in [f64::next_up as Libm, f64::next_down] {
        let other = feet(&g, libm);
        assert_ne!(other, made, "a sine's last bit shows in the text");
        assert_eq!(differ(&other), None);
    }
    // What the comparison holds is there to be seen: sines a thousandth too
    // long are another ground.
    assert!(differ(&feet(&g, |v| v * 1.001)).is_some());
}

/// `feet.json` as this code makes it, with a machine's sines.
fn feet(g: &Game, libm: Libm) -> serde_json::Value {
    let mut flight = Vec::new();
    both(g, &mut |_, spec, world, art, f| {
        let file = |d: &ArtDraw| match d.src {
            Src::Art(i) => art.files[i as usize].clone(),
            _ => String::new(),
        };
        let counter = |name: &str| {
            let at = spec.counters.names().position(|x| x == name).unwrap();
            world.counters[at]
        };
        let ground = f.draws.iter().find(|d| file(d) == "art/field.png").unwrap();
        let me = &world.bodies[0];
        let eye = Eye::new(
            [me.x.floor(), me.y.floor(), counter("high")],
            ["heading", "nose", "lean"].map(counter),
            libm,
        );
        for d in &f.draws {
            if !d.slants.is_empty() || file(d).contains("hills") {
                continue;
            }
            let at = on_window(d, [0.0, d.h as f64 / 2.0]);
            if !(0.0..4096.0).contains(&at[0]) || !(0.0..3584.0).contains(&at[1]) {
                continue;
            }
            // The post it is a picture of.
            let off = |post: &[i64; 2]| {
                let [x, y, z] = eye.point(post.map(|v| v as f64));
                if z <= 0.0 {
                    return f64::MAX;
                }
                (x / z - at[0] / 16.0).hypot(y / z - at[1] / 16.0)
            };
            let spot = world.bodies[1..4]
                .iter()
                .map(|b| [b.x.floor(), b.y.floor()])
                .min_by(|a, b| off(a).total_cmp(&off(b)))
                .unwrap();
            assert!(off(&spot) < 0.3, "{}", off(&spot));
            flight.push(foot(ground, &eye, at, spot).expect("no line under a post"));
        }
    });
    assert_eq!(flight.len(), 845);
    let (window, looks) = grid(libm);
    println!("{} feet of the window, from {looks} cameras", window.len());
    json!({
        "note": "Written by crates/gp-web/tests/camera.rs",
        "size": [256, 224], "chart": CHART, "flight": flight, "window": window,
    })
}

/// Feet all over the window, out to its edges and up to the horizon, and how
/// many cameras saw them.
fn grid(libm: Libm) -> (Vec<serde_json::Value>, usize) {
    use gp_present::place::{Camera, World as Spot};
    let turn = |deg: i64| (deg * 65536 / 360).rem_euclid(65536);
    let plane = gp_present::place::Plane {
        height: 0,
        along: 1024,
        across: 1024,
        size: [1024, 1024],
    };
    let (mut out, mut looks) = (Vec::new(), 0);
    for (heading, pitch, roll) in [
        (0, 0, 0),
        (37, 0, 0),
        (123, -14, 0),
        (290, 6, 0),
        (45, -90, 0),
        (200, -4, 19),
        (78, -30, -64),
    ] {
        let turns = [heading, pitch, roll].map(turn);
        let [heading, pitch, roll] = turns.map(gp_sim::Fx::from_raw);
        let c = Camera {
            vanish: [128, 96],
            focal: 160,
            at: Spot {
                across: 40,
                along: -70,
                up: 48,
            },
            heading,
            pitch,
            roll,
            tracks: Vec::new(),
        };
        let eye = Eye::new([40, -70, 48], turns, libm);
        let seen = c.plane(&plane, [256, 224]).unwrap();
        let ground = ArtDraw {
            src: Src::Art(0),
            x: seen.cover[0] * 16,
            y: seen.cover[1] * 16,
            w: seen.cover[2] * 16,
            h: seen.cover[3] * 16,
            flip_x: false,
            flip_y: false,
            alpha: 255,
            cut: Vec::new(),
            clip: None,
            transform: seen.transform,
            white: 0,
            lines: Vec::new(),
            slants: seen.lines,
            of: gp_present::art::Of::Other,
            by: None,
        };
        let had = out.len();
        for y in [3, 40, 80, 94, 97, 98, 99, 101, 104, 110, 125, 150, 185, 221] {
            for x in [2, 45, 90, 128, 170, 212, 253] {
                let at = [x * 16, y * 16 + (x + y) % 16];
                let Some((_, spot)) = c.meet(at, [None, None, Some(0)]) else {
                    continue;
                };
                // The thing's own place, on whole steps.
                let Some(p) = c.point(spot) else { continue };
                if !(0..4096).contains(&p.x) || !(0..3584).contains(&p.y) {
                    continue;
                }
                let at = [p.x as f64, p.y as f64];
                out.extend(foot(&ground, &eye, at, [spot.across, spot.along]));
            }
        }
        assert!(out.len() > had + 20, "{heading:?} {pitch:?} {roll:?}");
        looks += 1;
    }
    (out, looks)
}

/// The run replays to the baseline's digest natively, twice, and the page's
/// module has the same state on every frame.
#[test]
fn the_flight_replays_to_one_digest() {
    let g = game();
    let input = g.run.input().unwrap();
    for _ in 0..2 {
        let run = gp_interp::baseline::run_on(&mut native(&g), &input, &g.run.expects).unwrap();
        assert_eq!(run.digest, g.run.digest);
    }
    let mut page = Preview::load(&g.bundle).unwrap();
    let mut game = native(&g);
    for (n, i) in g.input.iter().enumerate() {
        page.step_input(i).unwrap();
        game.step(std::slice::from_ref(i)).unwrap();
        assert!(page.state() == game.world().canonical(), "frame {n}");
    }
}

/// A routine's actors drawn at their places' sizes (GitHub issue 465), on
/// the scratch game `routine` with its look that has no camera: each
/// actor's picture is as tall as its place's `size` in the table, its
/// foot on the place's feet, and half way through a slide between rows it
/// is between. The page is given the same draws.
#[test]
fn a_routine_s_actor_is_drawn_at_its_place_s_size() {
    let g = game_of("routine", "flat.txt");
    both(&g, &mut |n, _, _, _, frame| {
        // An actor's foot on the window and its height, in game pixels.
        let seen = |body: usize| {
            let d = frame.draws.iter().find(|d| d.by == Some(body)).unwrap();
            [(d.x + d.w / 2) / 16, (d.y + d.h) / 16, d.h / 16]
        };
        match n {
            120 => assert_eq!(
                [seen(1), seen(2), seen(3)],
                [[48, 112, 48], [208, 112, 48], [128, 208, 96]]
            ),
            226 => assert_eq!(seen(2)[2], 72, "half way from the back row to the front"),
            _ => {}
        }
    });
}

/// A routine's actors drawn by their depth (GitHub issue 440), on the
/// scratch game `routine`: its look's camera stands in front of the stage
/// with the centre place straight ahead. An actor in the front place is
/// drawn at its picture's own size under the vanishing point's column, and
/// those at the back at half of it, the game's left one on the left, as far
/// from the middle as each other; one sliding between rows is between.
///
/// Its third turn starts with a burst of light (GitHub issue 447): on that
/// frame each actor is drawn 92 hundredths of the way to white, and before
/// it its halo, all white, 14 hundredths larger about its middle and half
/// as strong. The page is given the same draws.
#[test]
fn a_routine_s_back_row_is_drawn_smaller_than_its_front() {
    let g = game_of("routine", "stage.txt");
    let mut swayed = 0;
    both(&g, &mut |n, _, world, art, frame| {
        // The look's clip of sway is 100 frames and sway comes round in
        // 120 (GitHub issue 466): its second picture shows from the
        // round's half, 60 frames in, not from the clip's own 50.
        let word = world.bodies[1].ext[3];
        if let (Some((0, since)), 100..230) = (gp_sim::plays::read(word, world.frame), n) {
            let own = frame
                .draws
                .iter()
                .find(|d| d.by == Some(1) && d.white < 255);
            let Some(Src::Art(file)) = own.map(|d| d.src) else {
                panic!("frame {n}: the first actor is drawn by the look's clip");
            };
            let second = art.files[file as usize].ends_with("sway/1.png");
            assert_eq!(second, since % 120 >= 60, "frame {n}, {since} frames in");
        }
        // The soloist has no clip of its own and the look gives it the
        // actors' (GitHub issue 464): while it sways it is drawn by theirs.
        if let Some((0, _)) = gp_sim::plays::read(world.bodies[3].ext[3], world.frame) {
            let by = |d: &&ArtDraw| d.by == Some(3) && d.white < 255;
            let Some(Src::Art(file)) = frame.draws.iter().find(by).map(|d| d.src) else {
                panic!("frame {n}: the soloist is drawn by the actors' clip");
            };
            assert!(art.files[file as usize].contains("clips/sway/"));
            swayed += 1;
        }
        // Each actor's middle across the window in game pixels and its
        // scale in 1024ths, the farthest first; the one who watches is
        // drawn after them.
        let seen: Vec<(i64, i64)> = (frame.draws[..3].iter())
            .map(|d| (d.x / 16 + 8, d.transform.map_or(1024, |t| t[0])))
            .collect();
        match n {
            120 => {
                assert!(
                    world.bodies[1].x < world.bodies[2].x,
                    "the first is on the left"
                );
                assert_eq!(seen, [(88, 512), (168, 512), (128, 1024)]);
            }
            // Half way through the slide one stays at the back, one goes
            // back and one comes forward: both half way.
            226 => assert_eq!(
                seen.iter().map(|s| s.1).collect::<Vec<_>>(),
                [512, 683, 683]
            ),
            // The burst at its full: a halo, then the actor.
            // (An actor's own burst as it comes in is earlier.)
            _ if n > 400 && world.bodies[1].ext[gp_sim::routine::LIT] == 255 => {
                let (halo, actor) = (&frame.draws[0], &frame.draws[1]);
                assert_eq!(
                    (halo.white, halo.alpha, actor.white, actor.alpha),
                    (255, 127, 234, 255)
                );
                assert_eq!(
                    [halo.w, halo.x - actor.x, halo.y - actor.y],
                    [actor.w * 114 / 100, -actor.w * 7 / 100, -actor.h * 7 / 100]
                );
                assert_eq!((halo.src, halo.transform), (actor.src, actor.transform));
                let lit = frame.draws.iter().filter(|d| d.white > 0).count();
                assert_eq!(lit, 6, "three actors and their halos, not the watcher");
            }
            _ => {}
        }
    });
    assert!(swayed > 0, "the soloist swayed in the run");
}
