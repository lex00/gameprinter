//! A pose sequence a hook starts by name, played once (GitHub issue 336),
//! on the scratch game `cheer`: its own hook code, its pictures lifted from
//! its authored assets, no ROM. The page's module (this crate) and a native
//! runtime are run side by side.

use std::path::Path;

use gp_interp::{Bundle, Interp, Lifted};
use gp_present::art::{Art, ArtDraw, ArtRules, Painter, Src};
use gp_present::{Animator, Present};
use gp_runtime::InputFrame;
use gp_web::Preview;
use serde_json::{Value, json};

const UP: u8 = 1 << 4;
const DOWN: u8 = 1 << 5;
const LEFT: u8 = 1 << 6;
const RIGHT: u8 = 1 << 7;

/// The cheer is started on this frame of a run by [`cheered`].
const START: usize = 30;

struct Game {
    bundle: Vec<u8>,
    present: Present,
    /// The pictures' file names of the cheer's three, in order.
    cheer: [String; 3],
    /// And the one the player shows at rest.
    rest: String,
}

/// The scratch game as `gp-web-prep` makes it, in a folder of the test's.
fn game() -> Game {
    game_of(|text| text)
}

/// The same with its model's text changed.
fn game_of(edit: impl Fn(String) -> String) -> Game {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../gp-exts/scratch/cheer");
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
    let text = edit(std::fs::read_to_string(dir.join("model.toml")).unwrap());
    let model = gp_model::Model::parse(&text).unwrap();
    let bundle = Bundle::new(&model, Lifted::read_dir(out.path(), &model).unwrap()).to_bytes();
    let interp = Interp::from_bundle(&Bundle::from_bytes(&bundle).unwrap()).unwrap();
    let art = gp_look::present::art(&model, interp.spec(), out.path()).unwrap();
    // What the page is handed is the text.
    let present = gp_present::text::read(&art.present_text()).unwrap();
    assert_eq!(present, art.present);
    let look = present.kinds[0][0].clone().unwrap();
    let file = |id: u32| {
        let pic = present.frames[id as usize][0];
        present.pictures[pic as usize].file.clone()
    };
    let cheer = [0, 1, 2].map(|k| file(look.clips[0].frames[k].id));
    let rest = file(look.base.id);
    Game {
        bundle,
        present,
        cheer,
        rest,
    }
}

fn page(g: &Game, rules: &str) -> Preview {
    let mut p = Preview::load(&g.bundle).unwrap();
    p.load_present(&gp_present::text::write(&g.present))
        .unwrap();
    p.load_art(rules).unwrap();
    p
}

/// The game's own picture the player shows, by file name.
fn own(g: &Game, p: &Preview) -> String {
    let s: Value = serde_json::from_str(&p.scene().unwrap()).unwrap();
    let pic = s["bodies"][0][0].as_u64().unwrap();
    g.present.pictures[pic as usize].file.clone()
}

/// A look's draws of the frame, as the page is given them.
fn draws(p: &Preview) -> Vec<Value> {
    let f: Value = serde_json::from_str(&p.art_frame().unwrap()).unwrap();
    f["draws"].as_array().unwrap().clone()
}

/// The art files among the draws, in order.
fn files(rules: &str, p: &Preview) -> Vec<String> {
    let all = ArtRules::read(rules).unwrap().files();
    draws(p)
        .iter()
        .filter(|d| d[0][0] == "art")
        .map(|d| all[d[0][1].as_u64().unwrap() as usize].clone())
        .collect()
}

/// A run in which the cheer is pressed on frame [`START`].
fn cheered(n: usize) -> u8 {
    if n == START { UP } else { 0 }
}

/// Each picture and the frames it stayed, of a run of them.
fn runs<T: PartialEq + Clone>(all: &[T]) -> Vec<(T, usize)> {
    let mut out: Vec<(T, usize)> = Vec::new();
    for x in all {
        match out.last_mut() {
            Some((y, n)) if y == x => *n += 1,
            _ => out.push((x.clone(), 1)),
        }
    }
    out
}

/// Three pictures of eight frames, once, from the frame of the press, then
/// the picture before; the same in a second run, after a save and load on
/// any frame of it, and after a rewind.
#[test]
fn a_sequence_plays_once_and_a_load_shows_the_same_picture() {
    let g = game();
    let mut p = page(&g, "");
    let (mut seen, mut saves) = (Vec::new(), Vec::new());
    // What the page reads the pictures of ahead (GitHub issue 448): the
    // sequence a body plays, by the words of a look's `#+ play` lines,
    // from the frame it starts on. No hook here says what is to come.
    let mut ahead = Vec::new();
    for n in 0..80 {
        p.step(cheered(n), false).unwrap();
        seen.push(own(&g, &p));
        saves.push((p.save_record(""), p.state()));
        ahead.push(p.art_ahead(300));
    }
    assert_eq!(ahead[START - 1], "[]");
    assert_eq!(ahead[START], r#"["player cheer"]"#);
    let [a, b, c] = g.cheer.clone();
    assert_eq!(
        runs(&seen),
        [
            (g.rest.clone(), START),
            (a, 8),
            (b, 8),
            (c, 8),
            (g.rest.clone(), 80 - START - 24)
        ]
    );
    let mut again = page(&g, "");
    for (n, want) in seen.iter().enumerate() {
        again.step(cheered(n), false).unwrap();
        assert_eq!(
            (own(&g, &again), again.state()),
            (want.clone(), saves[n].1.clone())
        );
    }
    for at in START - 1..START + 26 {
        // A save opened in a page of its own, and a rewind in this one.
        let mut other = page(&g, "");
        other.load_record(&saves[at].0).unwrap();
        again.load_state(&saves[at].1).unwrap();
        assert_eq!(own(&g, &other), seen[at], "loaded at {at}");
        assert_eq!(own(&g, &again), seen[at], "rewound to {at}");
        for (n, want) in seen.iter().enumerate().skip(at + 1) {
            for q in [&mut other, &mut again] {
                q.step(cheered(n), false).unwrap();
                assert_eq!(own(&g, q), *want, "frame {n} from {at}");
                assert_eq!(q.state(), saves[n].1);
            }
        }
    }
}

/// The cheer started again before it is over starts at its first picture,
/// and the wave goes round until its button is let go.
#[test]
fn a_sequence_starts_over_and_a_loop_stops() {
    let g = game();
    let mut p = page(&g, "");
    let mut seen = Vec::new();
    for n in 0..70 {
        let held = match n {
            10 | 22 => UP,
            50..=61 => DOWN,
            _ => 0,
        };
        p.step(held, false).unwrap();
        seen.push(own(&g, &p));
    }
    let [a, b, c] = g.cheer.clone();
    let rest = g.rest.clone();
    assert_eq!(
        runs(&seen[..50]),
        [
            (rest.clone(), 10),
            (a.clone(), 8),
            (b.clone(), 4),
            (a, 8),
            (b.clone(), 8),
            (c, 8),
            (rest.clone(), 4)
        ]
    );
    // The wave's second picture is the one at rest.
    assert_eq!(
        runs(&seen[50..]),
        [(b.clone(), 5), (rest.clone(), 5), (b, 2), (rest, 8)]
    );
}

/// A look that draws the cheer in three pictures of its own, each for
/// `each` frames, the first squashed.
fn cheer_look(g: &Game, each: usize) -> String {
    let rest = &g.rest;
    let (one, two, three) = (each, 2 * each, 3 * each);
    format!(
        "gp-art 1\nscale 2\nlimit off\npic {rest} a/rest.png 16 20 0 -4\n\
         #+ play player cheer 0 {one} a/1.png 16 20 0 -4 transform=1280,0,256,768,0,0\n\
         #+ play player cheer {one} {two} a/2.png 16 20 0 -4\n\
         #+ play player cheer {two} {three} a/3.png 16 20 0 -4\n\
         #+ play player cheer {one} {three} a/spark.png 8 8 12 -12 over\n"
    )
}

/// GitHub issue 355: the cheer's three pictures each with a length of its
/// own, and no `every` on the clip.
#[test]
fn a_clip_plays_by_its_pictures_own_lengths_alone() {
    let g = game_of(|text| {
        let mut text = text.replacen("every = 8\nonce", "once", 1);
        for (tiles, n) in [("4, 5, 20, 21", 3), ("1, 1, 1, 1", 9), ("6, 6, 6, 6", 5)] {
            let line = format!("tiles = [{tiles}]\n");
            text = text.replacen(&line, &format!("every = {n}\n{line}"), 1);
        }
        let model = gp_model::Model::parse(&text).unwrap();
        assert!(gp_model::validate::validate(&model).is_empty());
        text
    });
    let mut p = Preview::load(&g.bundle).unwrap();
    p.load_present(&gp_present::text::write(&g.present))
        .unwrap();
    let mut seen = Vec::new();
    for n in 0..60 {
        p.step(cheered(n), false).unwrap();
        seen.push(own(&g, &p));
    }
    let [one, two, three] = g.cheer.clone();
    assert_eq!(
        runs(&seen),
        [
            (g.rest.clone(), START),
            (one, 3),
            (two, 9),
            (three, 5),
            (g.rest.clone(), 60 - START - 17)
        ]
    );
}

/// Two looks give the cheer their own lengths, one shorter than the
/// game's and one longer, and the run's states are the same in both; a
/// load in the middle shows the same draws.
#[test]
fn two_looks_give_a_sequence_their_own_lengths_and_the_run_is_the_same() {
    let g = game();
    let mut states: Vec<Vec<[u8; 32]>> = Vec::new();
    for each in [4, 20] {
        let look = cheer_look(&g, each);
        let mut p = page(&g, &look);
        let (mut seen, mut all, mut saves) = (Vec::new(), Vec::new(), Vec::new());
        let mut hashes = Vec::new();
        for n in 0..110 {
            p.step(cheered(n), false).unwrap();
            seen.push(files(&look, &p));
            all.push(draws(&p));
            saves.push(p.state());
            hashes.push(p.hash());
        }
        let f = |names: &[&str]| -> Vec<String> {
            names.iter().map(|n| format!("a/{n}.png")).collect()
        };
        assert_eq!(
            runs(&seen),
            [
                (f(&["rest"]), START),
                (f(&["1"]), each),
                (f(&["2", "spark"]), each),
                (f(&["3", "spark"]), each),
                (f(&["rest"]), 110 - START - 3 * each)
            ],
            "{each} frames each"
        );
        for at in [START, START + each, START + 2 * each + 1, START + 3 * each] {
            let mut q = page(&g, &look);
            q.load_state(&saves[at]).unwrap();
            assert_eq!(draws(&q), all[at], "loaded at {at}");
            for (n, want) in all.iter().enumerate().skip(at + 1) {
                q.step(cheered(n), false).unwrap();
                assert_eq!(draws(&q), *want, "frame {n} from {at}");
            }
        }
        states.push(hashes);
    }
    // And the run with no look at all.
    let mut p = page(&g, "");
    let plain: Vec<[u8; 32]> = (0..110)
        .map(|n| {
            p.step(cheered(n), false).unwrap();
            p.hash()
        })
        .collect();
    assert_eq!(states, [plain.clone(), plain]);
}

/// A sequence the game shows until its button is let go goes round at the
/// look's own length, in more pictures than the game's clip has (GitHub
/// issue 379).
#[test]
fn a_look_plays_a_loop_in_more_pictures_than_the_games_clip() {
    let g = game();
    let mut look = format!(
        "gp-art 1\nscale 2\nlimit off\npic {} a/rest.png 16 16 0 0\n",
        g.rest
    );
    for k in 0..7 {
        let (from, to) = (3 * k, 3 * k + 3);
        look.push_str(&format!(
            "#+ play player wave {from} {to} a/{k}.png 16 16 0 0 every=21\n"
        ));
    }
    let mut p = page(&g, &look);
    let seen: Vec<Vec<String>> = (0..70)
        .map(|n| {
            p.step(if (5..55).contains(&n) { DOWN } else { 0 }, false)
                .unwrap();
            files(&look, &p)
        })
        .collect();
    let want: Vec<Vec<String>> = (0..70)
        .map(|n| {
            vec![if (5..55).contains(&n) {
                format!("a/{}.png", (n - 5) % 21 / 3)
            } else {
                "a/rest.png".to_owned()
            }]
        })
        .collect();
    assert_eq!(seen, want);
}

/// The page's module and a native runtime give the same draws of a
/// sequence, walking either way; a squash keeps its foot on the ground and
/// a lean is turned round with the body.
#[test]
fn a_sequence_is_the_same_in_both_painters_and_turns_with_the_body() {
    let g = game();
    let look = cheer_look(&g, 6);
    let mut p = page(&g, &look);
    let interp = Interp::from_bundle(&Bundle::from_bytes(&g.bundle).unwrap()).unwrap();
    let (exts, _) = gp_exts::registry("cheer");
    let mut native = interp.with_exts(std::sync::Arc::new(exts));
    let art = Art::new(ArtRules::read(&look).unwrap(), &g.present).unwrap();
    assert!(art.rules.skipped.is_empty(), "{:?}", art.rules.skipped);
    let (mut anim, mut painter) = (Animator::new(), Painter::new());
    let mut leans = std::collections::BTreeSet::new();
    for n in 0..120 {
        let held = match n {
            0..=40 => RIGHT,
            60..=100 => LEFT,
            _ => 0,
        } | if n == 20 || n == 80 { UP } else { 0 };
        p.step(held, false).unwrap();
        native
            .advance(&InputFrame {
                buttons: held.into(),
                ..InputFrame::default()
            })
            .unwrap();
        let (spec, world) = (native.spec(), native.world());
        assert_eq!(p.state(), world.canonical());
        anim.step(&g.present, spec, world);
        let scene = anim.scene(&g.present, spec, world);
        painter.step(&art, &scene);
        let f = gp_present::view::Viewer::default().frame(
            &g.present,
            spec,
            world,
            &scene,
            gp_present::view::SUB,
        );
        let own = painter.frame(&art, &g.present, &f, g.present.screen.visible()[3]);
        let of = |d: &ArtDraw| match d.src {
            Src::Art(i) => Some(json!([
                ["art", i],
                d.x,
                d.y,
                d.w,
                d.h,
                d.flip_x,
                d.transform
            ])),
            _ => None,
        };
        let want: Vec<Value> = own.draws.iter().filter_map(of).collect();
        let got: Vec<Value> = draws(&p)
            .iter()
            .filter(|d| d[0][0] == "art")
            .map(|d| json!([d[0], d[1], d[2], d[3], d[4], d[5], d[10]]))
            .collect();
        assert_eq!(got, want, "frame {n}");
        if let Some(t) = own.draws.iter().find_map(|d| d.transform) {
            // The foot, half the picture's 20 pixels under its middle, is
            // where the picture's own is.
            let arm = 160;
            assert_eq!(
                (t[2] * arm / 1024 + t[4], t[3] * arm / 1024 + t[5]),
                (0, arm)
            );
            leans.insert((t[2], world.bodies[0].facing_left));
        }
    }
    assert_eq!(
        leans.into_iter().collect::<Vec<_>>(),
        [(-256, true), (256, false)]
    );
}

/// What a load does to the ages the presentation keeps beside the world,
/// which is why a sequence's start is in it: a `timed` rule's count, from
/// the frame a body first showed its picture, starts over.
#[test]
fn a_timed_rule_starts_over_on_a_load_and_a_sequence_does_not() {
    let g = game();
    let look = format!(
        "gp-art 1\nscale 2\nlimit off\npic {0} a/rest.png 16 16 0 0\ntimed {0} 0 40 a/new.png 16 16 0 0\n",
        g.rest
    );
    let mut p = page(&g, &look);
    let mut state = Vec::new();
    for n in 0..60 {
        p.step(0, false).unwrap();
        let want = if n < 40 { "a/new.png" } else { "a/rest.png" };
        assert_eq!(files(&look, &p), [want], "frame {n}");
        state = p.state();
    }
    p.load_state(&state).unwrap();
    // The page keeps its painter through a load: a rewind of the same page.
    let rewound = files(&look, &p);
    let mut q = page(&g, &look);
    q.load_state(&state).unwrap();
    assert_eq!(
        (rewound, files(&look, &q)),
        (vec!["a/rest.png".to_owned()], vec!["a/new.png".to_owned()])
    );
}
