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

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../gp-exts/scratch/glide")
}

struct Game {
    bundle: Vec<u8>,
    present: Present,
    rules: String,
    run: ModelBaseline,
    input: Vec<InputFrame>,
}

fn game() -> Game {
    let dir = dir();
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
        bundle,
        present: art.present,
        rules: read("flight.txt"),
        input: input.frames.iter().map(InputFrame::from).collect(),
        run,
    }
}

fn native(g: &Game) -> Interp {
    let interp = Interp::from_bundle(&Bundle::from_bytes(&g.bundle).unwrap()).unwrap();
    interp.with_exts(std::sync::Arc::new(gp_exts::registry("glide").0))
}

/// What the page is given for a draw.
fn json_of(d: &ArtDraw) -> serde_json::Value {
    let src = match d.src {
        Src::Art(i) => json!(["art", i]),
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
/// ground's draw paints the spot `x`, `y` of the field, whose picture has a
/// pixel for a step and 0, 0 at its middle's bottom edge. The first is on the
/// ground as it is painted, in lines a game pixel high, each with one size
/// all through; the second between the middles of two lines, where the
/// ground is with no such steps.
fn off_spot(ground: &ArtDraw, at: [f64; 2], [x, y]: [i64; 2]) -> [f64; 2] {
    let b = in_box(ground, at);
    let right = (b[0] + ground.w as f64 / 2.0) / 16.0;
    let down = (b[1] + ground.h as f64 / 2.0 + ground.y as f64) / 16.0;
    let row = (down.floor() as i64).clamp(
        ground.slants[0][0],
        ground.slants[ground.slants.len() - 1][0],
    );
    let line = |row: i64| {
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
    let middle = |l: [f64; 7]| [l[1] + l[3] * right, l[2] + l[4] * right];
    let (here, next) = (
        middle(l),
        middle(line(row + if into < 0.0 { -1 } else { 1 })),
    );
    // The next line may start in another copy of the picture.
    let next = [0, 1].map(|k| here[k] + side(next[k] - here[k]));
    // The way from the one to the other as a camera sees it: a line's step is
    // as long as the line is far.
    let far_off = |l: [f64; 7]| l[3].hypot(l[4]);
    let (a, b) = (
        (1.0 - into.abs()) / far_off(l),
        into.abs() / far_off(line(row + if into < 0.0 { -1 } else { 1 })),
    );
    let between = [0, 1].map(|k| (here[k] * a + next[k] * b) / (a + b));
    let painted = [here[0] + l[5] * into, here[1] + l[6] * into];
    [
        far(painted, [l[5], l[6]]),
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
    let ([painted, painted_mean], [between, between_mean]) = (of(0), of(1));
    println!("frames: {}, feet measured: {}", g.input.len(), offs.len());
    println!("frames by posts on the window: {by_count:?}, posts behind: {behind}");
    println!("heading, nose, lean, high: {turned:?}");
    println!(
        "off its spot as painted, game pixels: {painted:.4} at most, {painted_mean:.4} on average"
    );
    println!("off its spot between the lines: {between:.4} at most, {between_mean:.4} on average");
    println!("sides seen: {sides:?}");
    assert!(offs.len() > 500, "{}", offs.len());
    assert!(by_count.get(&3).is_some_and(|n| *n > 60), "{by_count:?}");
    assert!(behind > 0);
    assert!(sides.len() >= 6, "{sides:?}");
    assert!(between < 0.2, "{between}");
    // The ground is painted in lines a game pixel high, each at one size, so
    // to the sides and near the horizon its picture goes in steps (GitHub
    // issue 360) and a foot is off by up to one.
    assert!(
        painted < 4.5 && painted_mean < 0.6,
        "{painted} {painted_mean}"
    );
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
