//! Lanes at any angle (GitHub issue 342), on the scratch game `station`: six
//! walkers on six rows, which two made-up looks lay out as six lanes at 60
//! degrees round a centre. The run is the game's baseline; the page's module
//! (this crate) and a native runtime are run side by side. No ROM: its
//! pictures are from its authored assets.
//!
//! What should be in front of what is worked out here from the solids the
//! look stands for, in floating point and pixel by pixel, and not from the
//! rules the painter draws by.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use gp_interp::baseline::ModelBaseline;
use gp_interp::{Bundle, Interp, Lifted};
use gp_present::art::{Art, ArtDraw, ArtFrame, ArtRules, Painter, Src, cmp_holds};
use gp_present::view::Viewer;
use gp_present::{Animator, Present};
use gp_runtime::InputFrame;
use gp_sim::World;
use gp_web::Preview;
use serde_json::json;

struct Game {
    bundle: Vec<u8>,
    present: Present,
    run: ModelBaseline,
    input: Vec<InputFrame>,
}

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../gp-exts/scratch/station")
}

fn read(f: &str) -> String {
    std::fs::read_to_string(dir().join(f)).unwrap()
}

fn game() -> Game {
    let built = gp_assets::authored::Authored::load(&dir())
        .unwrap()
        .build()
        .unwrap();
    let map = gp_assets::AssetMap::parse(&built.map_text).unwrap();
    let (files, _) = gp_assets::lift(&built.image, &map, &built.map_text).unwrap();
    let out = tempfile::tempdir().unwrap();
    for f in &files {
        std::fs::write(out.path().join(&f.name), &f.bytes).unwrap();
    }
    let model = gp_model::Model::parse(&read("model.toml")).unwrap();
    let bundle = Bundle::new(&model, Lifted::read_dir(out.path(), &model).unwrap()).to_bytes();
    let interp = Interp::from_bundle(&Bundle::from_bytes(&bundle).unwrap()).unwrap();
    let art = gp_look::present::art(&model, interp.spec(), out.path()).unwrap();
    let run: ModelBaseline = toml::from_str(&read("baselines/main.toml")).unwrap();
    let input = run.input().unwrap();
    Game {
        bundle,
        present: art.present,
        input: input.frames.iter().map(InputFrame::from).collect(),
        run,
    }
}

fn native(g: &Game) -> Interp {
    let interp = Interp::from_bundle(&Bundle::from_bytes(&g.bundle).unwrap()).unwrap();
    interp.with_exts(std::sync::Arc::new(gp_exts::registry("station").0))
}

/// What the page is given for a draw.
fn json_of(d: &ArtDraw) -> serde_json::Value {
    let Src::Art(i) = d.src else {
        panic!("{:?} is in no test here", d.src)
    };
    let mut v = json!([
        ["art", i],
        d.x,
        d.y,
        d.w,
        d.h,
        d.flip_x,
        d.flip_y,
        d.alpha,
        d.cut,
        d.clip
    ]);
    if d.transform.is_some() {
        let a = v.as_array_mut().unwrap();
        a.push(json!(d.transform));
        a.push(json!(d.lines));
    }
    v
}

/// Plays the baseline under the look `rules` in the page's module and
/// natively, holds the two to one state and one list of draws on every
/// frame, and hands each to `see`.
fn both(g: &Game, rules: &str, see: &mut dyn FnMut(usize, &World, &Art, &ArtFrame)) {
    let mut page = Preview::load(&g.bundle).unwrap();
    page.load_present(&gp_present::text::write(&g.present))
        .unwrap();
    page.load_art(rules).unwrap();
    let rules = ArtRules::read(rules).unwrap();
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
        see(n, world, &art, &frame);
    }
}

/// The centre in the window, as the looks' view has it in the room.
const CENTRE: [f64; 2] = [128.0, 120.0];

/// A point of the ground `r` steps out along lane `k` and `s` to the left of
/// it, as one looks out, from the centre in game pixels.
fn ground(k: usize, r: f64, s: f64) -> [f64; 2] {
    let (sin, cos) = (k as f64 * 60.0).to_radians().sin_cos();
    [r * sin + s * cos, r * cos - s * sin]
}

/// A solid that stands on the ground: its outline there, and how tall it is.
struct Solid {
    name: String,
    outline: Vec<[f64; 2]>,
    tall: f64,
}

/// What the look `station.txt` stands for.
fn solids() -> Vec<Solid> {
    let mut out = vec![Solid {
        name: "hub".into(),
        outline: (0..32)
            .map(|i| f64::from(i) * std::f64::consts::PI / 16.0)
            .map(|a| [14.0 * a.cos(), 14.0 * a.sin()])
            .collect(),
        tall: 22.0,
    }];
    for k in 0..6 {
        out.push(Solid {
            name: format!("bar-{k}"),
            outline: [(30.0, 9.0), (70.0, 9.0), (70.0, 17.0), (30.0, 17.0)]
                .map(|(r, s)| ground(k, r, s))
                .to_vec(),
            tall: 10.0,
        });
        let [x, y] = ground(k, 50.0, -12.0);
        out.push(Solid {
            name: format!("post-{k}"),
            outline: [(-2.0, -2.0), (2.0, -2.0), (2.0, 2.0), (-2.0, 2.0)]
                .map(|(a, b)| [x + a, y + b])
                .to_vec(),
            tall: 14.0,
        });
        // From this lane to the next one.
        let (p, q) = (ground(k, 88.0, 0.0), ground(k + 1, 88.0, 0.0));
        let n = [(q[1] - p[1]) / 88.0, (p[0] - q[0]) / 88.0];
        out.push(Solid {
            name: format!("rail-{k}"),
            outline: vec![
                [p[0] + n[0], p[1] + n[1]],
                [q[0] + n[0], q[1] + n[1]],
                [q[0] - n[0], q[1] - n[1]],
                [p[0] - n[0], p[1] - n[1]],
            ],
            tall: 8.0,
        });
    }
    out
}

impl Solid {
    /// The first and the last row of its outline in the column `x`.
    fn column(&self, x: f64) -> Option<[f64; 2]> {
        let n = self.outline.len();
        let mut rows: Option<[f64; 2]> = None;
        for i in 0..n {
            let (a, b) = (self.outline[i], self.outline[(i + 1) % n]);
            if (a[0] <= x) == (b[0] <= x) {
                continue;
            }
            let y = a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]);
            rows = Some(rows.map_or([y, y], |[l, h]| [l.min(y), h.max(y)]));
        }
        rows
    }

    /// The row of the ground under what of it shows at a point of the
    /// screen, from the centre: its top there, or its side, which stands on
    /// its outline's last row. None where it doesn't show.
    fn stands(&self, [x, y]: [f64; 2]) -> Option<f64> {
        let [first, last] = self.column(x)?;
        (first - self.tall..last)
            .contains(&y)
            .then(|| (y + self.tall).min(last))
    }
}

/// The game pixels a draw covers whole, `[x0, y0, x1, y1]`, cut to its clip.
fn cells(d: &ArtDraw) -> [i64; 4] {
    let b = [d.x, d.y, d.x + d.w, d.y + d.h];
    let c = d.clip.map_or(b, |[x, y, w, h]| [x, y, x + w, y + h]);
    let all = [
        b[0].max(c[0]),
        b[1].max(c[1]),
        b[2].min(c[2]),
        b[3].min(c[3]),
    ];
    assert!(all.iter().all(|v| v % 16 == 0), "{d:?}");
    all.map(|v| v / 16)
}

fn file<'a>(art: &'a Art, d: &ArtDraw) -> &'a str {
    match d.src {
        Src::Art(i) => &art.files[i as usize],
        _ => "",
    }
}

/// The lane of walker `i` and how far out it is.
fn lane_of(world: &World, i: usize) -> (usize, f64) {
    let b = &world.bodies[i];
    let lane = b.y.floor() / 32;
    (lane as usize, (b.x.floor() + 12) as f64)
}

/// In every frame of the run every walker is on its lane, in front of each
/// piece it stands before and behind each it stands behind, at every pixel
/// both cover; walkers are over one another by their feet; and each pixel of
/// a piece is painted once however it is cut.
#[test]
fn every_walker_is_between_the_pieces_behind_it_and_before_it() {
    let g = game();
    let all = solids();
    // Pixels a walker is over a piece at, under one at, and pixels whose row
    // is the foot's own to a pixel and a half, which tell nothing.
    let (mut over, mut under, mut level) = (0usize, 0usize, 0usize);
    let mut wrong: Vec<String> = Vec::new();
    let (mut pairs, mut both_ways) = (BTreeSet::new(), BTreeSet::new());
    let (mut draws, mut most) = (0, 0);
    let (mut off, mut cut_frames) = (0f64, 0);
    let mut sides = BTreeSet::new();
    both(&g, &read("station.txt"), &mut |n, world, art, f| {
        draws += f.draws.len();
        most = most.max(f.draws.len());
        let bodies: Vec<(usize, &ArtDraw)> = f
            .draws
            .iter()
            .enumerate()
            .filter(|(_, d)| d.by.is_some())
            .collect();
        assert_eq!(bodies.len(), 6, "frame {n}");
        let mut cut = false;
        // Each piece's draws, and every pixel of it in one of them alone.
        let pieces: Vec<Vec<(usize, [i64; 4])>> = all
            .iter()
            .map(|s| {
                let name = format!("art/{}.png", s.name);
                let of: Vec<_> = f
                    .draws
                    .iter()
                    .enumerate()
                    .filter(|(_, d)| file(art, d) == name)
                    .map(|(i, d)| (i, cells(d)))
                    .collect();
                let d = &f.draws[of[0].0];
                cut |= of.len() > 1;
                let area = |c: &[i64; 4]| (c[2] - c[0]) * (c[3] - c[1]);
                let sum: i64 = of.iter().map(|(_, c)| area(c)).sum();
                assert_eq!(sum, d.w / 16 * (d.h / 16), "frame {n}, {name}");
                for (i, (_, a)) in of.iter().enumerate() {
                    for (_, b) in &of[i + 1..] {
                        let apart = a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1];
                        assert!(apart, "frame {n}, {name}: {a:?} {b:?}");
                    }
                }
                of
            })
            .collect();
        cut_frames += usize::from(cut);
        let mut feet = Vec::new();
        for (z, d) in &bodies {
            let i = d.by.unwrap();
            let (lane, out) = lane_of(world, i);
            let [x, y] = ground(lane, out, 0.0);
            let foot = [(d.x + d.w / 2) as f64 / 16.0, (d.y + d.h) as f64 / 16.0];
            off = off
                .max((foot[0] - x - CENTRE[0]).abs())
                .max((foot[1] - y - CENTRE[1]).abs());
            sides.insert((
                lane,
                world.bodies[i].vx.raw() < 0,
                file(art, d).to_owned(),
                d.flip_x,
            ));
            feet.push((y, *z, cells(d)));
            let [x0, y0, x1, y1] = cells(d);
            for (s, of) in all.iter().zip(&pieces) {
                let (mut seen_over, mut seen_under) = (false, false);
                for py in y0..y1 {
                    for px in x0..x1 {
                        let at = [px as f64 + 0.5 - CENTRE[0], py as f64 + 0.5 - CENTRE[1]];
                        let Some(row) = s.stands(at) else { continue };
                        if (row - y).abs() < 1.5 {
                            level += 1;
                            continue;
                        }
                        let (at, _) = of
                            .iter()
                            .find(|(_, c)| (c[0]..c[2]).contains(&px) && (c[1]..c[3]).contains(&py))
                            .unwrap_or_else(|| panic!("{} has no pixel {px},{py}", s.name));
                        let (is, should) = (z > at, y > row);
                        if should {
                            over += 1;
                            seen_over = true;
                        } else {
                            under += 1;
                            seen_under = true;
                        }
                        if is != should {
                            wrong.push(format!(
                                "frame {n}, lane {lane} at {out}: {} at {px},{py} stands on {row:.1}, the foot on {y:.1}",
                                s.name
                            ));
                        }
                    }
                }
                if seen_over || seen_under {
                    pairs.insert((lane, s.name.clone()));
                }
                if seen_over && seen_under {
                    both_ways.insert((lane, s.name.clone()));
                }
            }
        }
        for (i, a) in feet.iter().enumerate() {
            for b in &feet[i + 1..] {
                let apart =
                    a.2[2] <= b.2[0] || b.2[2] <= a.2[0] || a.2[3] <= b.2[1] || b.2[3] <= a.2[1];
                assert!(
                    apart || (a.0 - b.0).abs() < 1.0 || (a.0 < b.0) == (a.1 < b.1),
                    "frame {n}"
                );
            }
        }
    });
    println!(
        "frames: {}, draws: {draws}, most in one: {most}",
        g.input.len()
    );
    println!("frames with a piece cut: {cut_frames}");
    println!("foot off its lane's line, game pixels: {off:.3} at most");
    println!(
        "pixels over a piece: {over}, under one: {under}, on the foot's own row: {level}, wrong: {}",
        wrong.len()
    );
    println!("walkers and pieces that overlap: {pairs:?}");
    println!("of them before and behind one piece in one frame: {both_ways:?}");
    assert!(wrong.is_empty(), "{:#?}", &wrong[..wrong.len().min(20)]);
    assert!(over > 10_000 && under > 10_000, "{over} {under}");
    // Its own whole pixel is half a pixel off at most.
    assert!(off <= 0.51, "{off}");
    assert!(cut_frames > 100 && !both_ways.is_empty());
    // Out and back on each lane, each its lane's picture.
    assert_eq!(sides.len(), 12, "{sides:?}");
    for (lane, back, art, flip) in sides {
        let seen = (lane * 60 + if back { 180 } else { 0 }) % 360;
        let (own, turned) = if seen > 180 {
            (360 - seen, true)
        } else {
            (seen, false)
        };
        assert_eq!((art, flip), (format!("art/walk-{own}.png"), turned));
    }
}

/// The other look: one picture of a walker and one of a bar, turned with each
/// lane by its angle, about the point each stands on.
#[test]
fn a_turned_look_lays_one_picture_along_each_lane() {
    let g = game();
    let (mut far, mut angle, mut count) = (0f64, 0f64, 0);
    both(&g, &read("turned.txt"), &mut |n, world, art, f| {
        let mut bars: Vec<&ArtDraw> = Vec::new();
        let mut check = |d: &ArtDraw, lane: usize, from: [f64; 2], stands: [f64; 2]| {
            let t = d.transform.unwrap_or([1024, 0, 0, 1024, 0, 0]);
            let at = |k: usize| {
                let [m, o] = [
                    [d.x as f64 + d.w as f64 / 2.0, t[4] as f64],
                    [d.y as f64 + d.h as f64 / 2.0, t[5] as f64],
                ][k];
                m + o + (t[k] as f64 * from[0] + t[k + 2] as f64 * from[1]) / 1024.0
            };
            for k in 0..2 {
                far = far.max((at(k) / 16.0 - CENTRE[k] - stands[k]).abs());
            }
            // Down the picture is out along the lane.
            let (sin, cos) = (lane as f64 * 60.0).to_radians().sin_cos();
            let off = [cos, -sin, sin, cos]
                .into_iter()
                .zip(&t[..4])
                .map(|(w, g)| (w - *g as f64 / 1024.0).abs());
            angle = off.fold(angle, f64::max);
            count += 1;
        };
        for d in &f.draws {
            if let Some(i) = d.by {
                let (lane, out) = lane_of(world, i);
                let foot = [0.0, d.h as f64 / 2.0];
                check(d, lane, foot, ground(lane, out, 0.0));
            } else if file(art, d) == "art/bar.png"
                && !bars.iter().any(|b| b.transform == d.transform)
            {
                bars.push(d);
            }
        }
        assert_eq!(bars.len(), 6, "frame {n}");
        bars.sort_by_key(|d| {
            let t = d.transform.unwrap_or([1024, 0, 0, 1024, 0, 0]);
            let a = (t[2] as f64)
                .atan2(t[3] as f64)
                .to_degrees()
                .rem_euclid(360.0);
            a.round() as i64 % 360
        });
        for (lane, d) in bars.into_iter().enumerate() {
            let near = [0.0, -d.h as f64 / 2.0];
            check(d, lane, near, ground(lane, 30.0, 13.0));
        }
    });
    println!(
        "draws: {count}, off their place {far:.3} game pixels at most, off their angle {angle:.5} at most"
    );
    assert_eq!(count, 600 * 12);
    assert!(far < 0.6, "{far}");
    assert!(angle < 0.001, "{angle}");
}

/// The run replays to the baseline's digest natively, twice.
#[test]
fn the_walk_replays_to_one_digest() {
    let g = game();
    let input = g.run.input().unwrap();
    for _ in 0..2 {
        let run = gp_interp::baseline::run_on(&mut native(&g), &input, &g.run.expects).unwrap();
        assert_eq!(run.digest, g.run.digest);
    }
}
