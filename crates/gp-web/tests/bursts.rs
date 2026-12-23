//! Bursts of particles an event starts (GitHub issue 337), on the scratch
//! game `cheer`: its hook fires `player.cheered` when the cheer's button is
//! pressed, and the model's effect on it names the emitter `confetti`. The
//! page's module (this crate) and a native runtime are run side by side.
//! No ROM.

use std::path::Path;

use gp_interp::baseline::{ModelBaseline, run_on};
use gp_interp::{Bundle, Interp, Lifted};
use gp_present::art::{Art, ArtFrame, ArtRules, Painter, Src};
use gp_present::particles::{Follow, Style, Styled};
use gp_present::{Animator, Present};
use gp_runtime::InputFrame;
use gp_web::Preview;
use serde_json::Value;

const UP: u8 = 1 << 4;
const RIGHT: u8 = 1 << 7;

/// The frame of a run the cheer's button is pressed on.
const PRESS: usize = 30;

/// Each particle lives 20 to 40 frames, thrown up and pulled down.
const CONFETTI: &str = "#+ emitter confetti 48 20 40 128 768 200 340 28 10 9 2 2 color=ffd040\n";

struct Game {
    bundle: Vec<u8>,
    present: Present,
}

fn dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../gp-exts/scratch/cheer")
}

/// The scratch game as `gp-web-prep` makes it, in a folder of the test's.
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
    let text = std::fs::read_to_string(dir().join("model.toml")).unwrap();
    let model = gp_model::Model::parse(&text).unwrap();
    let bundle = Bundle::new(&model, Lifted::read_dir(out.path(), &model).unwrap()).to_bytes();
    let interp = Interp::from_bundle(&Bundle::from_bytes(&bundle).unwrap()).unwrap();
    let art = gp_look::present::art(&model, interp.spec(), out.path()).unwrap();
    let present = gp_present::text::read(&art.present_text()).unwrap();
    assert_eq!(present, art.present);
    Game { bundle, present }
}

/// The game with the four styles of a theme's `particles` over it too.
fn styled(g: &Game) -> Game {
    let mut present = g.present.clone();
    present.emitters = Style::ALL
        .iter()
        .map(|&style| Follow {
            styled: Styled {
                style,
                color: [255, 208, 64],
                count: 6,
                seed: 3,
            },
            kinds: matches!(style, Style::Fireflies | Style::Sparks).then(|| vec![0]),
        })
        .collect();
    Game {
        bundle: g.bundle.clone(),
        present,
    }
}

fn page(g: &Game, rules: &str) -> Preview {
    let mut p = Preview::load(&g.bundle).unwrap();
    p.load_present(&gp_present::text::write(&g.present))
        .unwrap();
    p.load_art(rules).unwrap();
    p
}

/// The particles among the draws of a look's frame: their boxes and
/// strength.
fn dots(p: &Preview) -> Vec<[i64; 5]> {
    let f: Value = serde_json::from_str(&p.art_frame().unwrap()).unwrap();
    f["draws"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d[0][0] == "fill")
        .map(|d| [1, 2, 3, 4, 7].map(|i| d[i].as_i64().unwrap()))
        .collect()
}

fn dots_of(f: &ArtFrame) -> Vec<[i64; 5]> {
    f.draws
        .iter()
        .filter(|d| matches!(d.src, Src::Fill(_)))
        .map(|d| [d.x, d.y, d.w, d.h, d.alpha.into()])
        .collect()
}

/// A native runtime of the game with a look, from gp_present alone.
struct Native {
    interp: Interp,
    present: Present,
    art: Art,
    anim: Animator,
    painter: Painter,
}

impl Native {
    fn new(g: &Game, rules: &str) -> Self {
        let interp = Interp::from_bundle(&Bundle::from_bytes(&g.bundle).unwrap()).unwrap();
        let (exts, _) = gp_exts::registry("cheer");
        let art = Art::new(ArtRules::read(rules).unwrap(), &g.present).unwrap();
        assert!(art.rules.skipped.is_empty(), "{:?}", art.rules.skipped);
        Self {
            interp: interp.with_exts(std::sync::Arc::new(exts)),
            present: g.present.clone(),
            art,
            anim: Animator::new(),
            painter: Painter::new(),
        }
    }

    fn step(&mut self, held: u8) -> ArtFrame {
        let events = self
            .interp
            .advance(&InputFrame {
                buttons: held.into(),
                ..InputFrame::default()
            })
            .unwrap();
        let (p, spec, w) = (&self.present, self.interp.spec(), self.interp.world());
        self.anim.step(p, spec, w);
        self.anim.fired(p, spec, w, &events);
        let scene = self.anim.scene(p, spec, w);
        let holds = |_: &str, _: &str, _: i64| false;
        let fields = |i: usize, name: &str| gp_interp::state::body_field(spec, w, i, name);
        self.painter.step_by(&self.art, p, &scene, &holds, &fields);
        let sub = gp_present::view::SUB;
        let f = gp_present::view::Viewer::default().frame(p, spec, w, &scene, sub);
        let high = p.screen.visible()[3];
        self.painter
            .frame_by(&self.art, p, &f, high, &holds, &fields)
    }
}

/// A walk to the right with the cheer on the way.
fn held(n: usize) -> u8 {
    let walk = if n < 60 { RIGHT } else { 0 };
    walk | if n == PRESS { UP } else { 0 }
}

/// The press throws the burst at the player's middle, from its frame until
/// the last particle is gone, and a second run and the native runtime have
/// the same draws in every frame.
#[test]
fn a_press_throws_a_burst_at_the_body_the_same_in_a_replay_and_natively() {
    let g = game();
    let rules = format!("gp-art 1\nscale 2\nlimit off\n{CONFETTI}");
    let (mut p, mut again) = (page(&g, &rules), page(&g, &rules));
    let mut native = Native::new(&g, &rules);
    let mut counts = Vec::new();
    for n in 0..100 {
        p.step(held(n), false).unwrap();
        again.step(held(n), false).unwrap();
        let own = native.step(held(n));
        assert_eq!(p.state(), native.interp.world().canonical(), "frame {n}");
        let d = dots(&p);
        assert_eq!(d, dots(&again), "frame {n}");
        assert_eq!(d, dots_of(&own), "frame {n}");
        if n == PRESS {
            let body = &native.interp.world().bodies[0];
            let v = g.present.screen.visible();
            // Each box is 2 by 2 about the middle of the 16 by 16 body.
            let at = [body.x.floor() + 7, body.y.floor() + 7 - i64::from(v[1])];
            assert!(at[0] > 50, "{at:?}");
            assert_eq!(d[0], [at[0] * 16, at[1] * 16, 32, 32, 255]);
        }
        counts.push(d.len());
    }
    assert!(counts[..PRESS].iter().all(|n| *n == 0));
    assert!(counts[PRESS..PRESS + 20].iter().all(|n| *n == 48));
    assert!(counts[PRESS + 39] > 0, "{counts:?}");
    assert!(counts[PRESS + 40..].iter().all(|n| *n == 0));
}

/// The run is the same with the emitters and without: the page's states in
/// every frame, and the game's kept baseline's digest.
#[test]
fn a_run_is_the_same_with_the_emitters_and_without() {
    let plain = game();
    let with = styled(&plain);
    let look = format!("gp-art 1\nscale 2\n{CONFETTI}");
    let kept = ModelBaseline::load(&dir().join("baselines/main.toml")).unwrap();
    let input = kept.input().unwrap();
    let (mut off, mut on) = (page(&plain, ""), page(&with, &look));
    let (mut drawn, mut over) = (0, 0);
    let mut native = Native::new(&with, &look);
    for (n, f) in input.frames.iter().enumerate() {
        off.step(f.pads[0], false).unwrap();
        on.step(f.pads[0], false).unwrap();
        native.step(f.pads[0]);
        assert_eq!(off.hash(), on.hash(), "frame {n}");
        assert_eq!(on.state(), native.interp.world().canonical(), "frame {n}");
        drawn += dots(&on).len();
        let s: Value = serde_json::from_str(&on.scene().unwrap()).unwrap();
        over += s["particles"].as_array().map_or(0, Vec::len);
        let s: Value = serde_json::from_str(&off.scene().unwrap()).unwrap();
        assert!(s.get("particles").is_none());
    }
    // Three cheers, and four styles of six over each frame.
    assert!(
        drawn > 3000 && over == input.frames.len() * 24,
        "{drawn} {over}"
    );
    let mut fresh = Native::new(&with, &look).interp;
    let run = run_on(&mut fresh, &input, &kept.expects).unwrap();
    assert_eq!(run.digest, kept.digest);
}

/// Under a camera the burst is at the point and the scale the player's
/// place has when it is thrown, in the page's module and natively.
#[test]
fn a_burst_under_a_camera_has_the_scale_of_its_place() {
    let g = game();
    let mut rules = String::from(
        "gp-art 1\nscale 2\nlimit off\n#+ view perspective 128 80 100 60 -100 less\n#+ track 0 0\n",
    );
    // The player's distance is how far along the floor it is.
    for f in g.present.pictures.iter().filter(|p| p.size == [16, 16]) {
        rules += &format!("#+ place {} 0 x 0\n", f.file);
    }
    rules += CONFETTI;
    let mut wide = Vec::new();
    // Thrown at the start and farther off.
    for walk in [0, 60] {
        let held = |n: usize| match n {
            n if n < walk => RIGHT,
            n if n == walk + 5 => UP,
            _ => 0,
        };
        let (mut p, mut native) = (page(&g, &rules), Native::new(&g, &rules));
        for n in 0..walk + 50 {
            p.step(held(n), false).unwrap();
            let own = native.step(held(n));
            let d = dots(&p);
            assert_eq!(d, dots_of(&own), "frame {n}");
            if n == walk + 5 {
                let x = native.interp.world().bodies[0].x.floor();
                // A focal length of 100 and the eye at -100.
                let want = 32.0 * 100.0 / (x as f64 + 100.0);
                assert_eq!(d.len(), 48);
                assert!((d[0][2] as f64 - want).abs() <= 1.0, "{x}: {:?}", d[0]);
                wide.push(d[0][2]);
            }
        }
    }
    assert!(wide[1] < wide[0] && wide[0] < 32, "{wide:?}");
}
