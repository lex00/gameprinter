//! A song that follows its counter (GitHub issues 440 and 449), on the
//! scratch game `routine`: its role `song` is a music role with `follows`,
//! on the counter of the frames the game has played, and its sound is the
//! game's own `song.tune`, rendered here. The run is the game's baseline,
//! played in the page's module (this crate) with a native runtime beside it
//! for the counter. No ROM.

use std::path::{Path, PathBuf};

use gp_interp::baseline::ModelBaseline;
use gp_interp::{Bundle, Interp, Lifted};
use gp_present::sound::{ROLE_FRAME, ROLE_RATE};
use gp_runtime::{InputFrame, Runtime};
use gp_web::Preview;

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../gp-exts/scratch/routine")
}

struct Game {
    page: Preview,
    native: Interp,
    /// The counter `song`'s index.
    counter: usize,
    /// The song's samples as the page plays them.
    song: Vec<i16>,
    input: Vec<InputFrame>,
}

impl Game {
    /// One frame in both; the counter after it and the frame's samples.
    fn step(&mut self, n: usize) -> (i64, Vec<i16>) {
        let input = &self.input[n % self.input.len()];
        self.page.step_input(input).unwrap();
        self.native.advance(input).unwrap();
        assert!(self.page.state() == self.native.world().canonical());
        (self.counter(), self.page.audio().to_vec())
    }

    fn counter(&self) -> i64 {
        self.native.world().counters[self.counter]
    }

    /// The samples of the frame the song plays while the counter is `c`:
    /// the counter less one, and nothing before its start or past its end.
    fn at(&self, c: i64) -> Vec<i16> {
        let from = usize::try_from(c - 1).map_or(usize::MAX, |f| f * ROLE_FRAME);
        match self.song.get(from..) {
            Some(s) if c > 0 && !s.is_empty() => {
                let mut s = s[..s.len().min(ROLE_FRAME)].to_vec();
                s.resize(ROLE_FRAME, 0);
                s
            }
            _ => vec![0; ROLE_FRAME],
        }
    }

    /// A state put back in both, as the page's shell does on a load.
    fn load(&mut self, state: &[u8]) {
        self.page.load_state(state).unwrap();
        self.native.load_state(state).unwrap();
    }
}

/// The scratch game as `gp-web-prep` makes it, with its song as its role's
/// sound.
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
    let native = Interp::from_bundle(&Bundle::from_bytes(&bundle).unwrap()).unwrap();
    let native = native.with_exts(std::sync::Arc::new(gp_exts::registry("routine").0));
    let sound = gp_look::sound::art(
        &model,
        native.spec(),
        &Default::default(),
        &gp_theme::Resolved::default(),
        &[],
    )
    .unwrap();
    assert!(sound.notes.is_empty(), "{:?}", sound.notes);
    let role = &sound.cues.roles[0];
    assert!(role.name == "song" && role.music && role.follows);
    let tune = gp_theme::tune::Tune::parse(&read("song.tune")).unwrap();
    assert_eq!(tune.frames(), 1200, "forty beats of 30 frames");
    let song = gp_theme::tune::resample(
        &gp_theme::tune::render(&tune),
        gp_theme::tune::RATE,
        ROLE_RATE,
    );
    assert_eq!(song.len(), 1200 * ROLE_FRAME);
    let mut page = Preview::load(&bundle).unwrap();
    page.load_sound(&gp_look::sound::web_bundle(&sound))
        .unwrap();
    assert!(
        page.set_sound_role("song", &gp_theme::tune::wav(&song, ROLE_RATE))
            .unwrap()
    );
    let run: ModelBaseline = toml::from_str(&read("baselines/main.toml")).unwrap();
    let input = run.input().unwrap();
    let counter = (native.spec().counters.names())
        .position(|c| c == "song")
        .unwrap();
    Game {
        page,
        counter,
        native,
        song,
        input: input.frames.iter().map(InputFrame::from).collect(),
    }
}

/// Over the game's baseline, and on to two seconds past the song's end,
/// every frame's sound is the song's frame the counter says, from its
/// first to its last, and nothing after.
#[test]
fn the_baseline_plays_the_song_where_its_counter_is() {
    let mut g = game();
    // The routine's hook says the moves to come (GitHub issue 448): over
    // the whole song, every move of each entity, with the soloist's calm.
    let ahead = g.page.art_ahead(1200);
    for play in ["actor sway", "actor hop", "actor rise", "soloist hop"] {
        assert!(ahead.contains(play), "{play} is not in {ahead}");
    }
    assert!(
        !g.page.art_ahead(0).contains("actor hop"),
        "hop is a turn on"
    );
    let (mut sounded, mut after) = (0, 0);
    for n in 0..g.input.len().max(1200 + 120) {
        let (c, heard) = g.step(n);
        assert!(heard == g.at(c), "frame {n}, the counter at {c}");
        if heard.iter().any(|s| *s != 0) {
            sounded += 1;
        } else if c > 1200 {
            after += 1;
        }
    }
    assert!(sounded > 1180, "{sounded} frames of the song sounded");
    assert!(after >= 100, "{after} silent frames past the song's end");
    // Its first and last frames were among them.
    assert!(g.at(1).iter().any(|s| *s != 0) && g.at(1200).iter().any(|s| *s != 0));
}

/// A state put back (`Preview::load_state`, which a load and each step of a
/// rewind go through): the song is where the counter is from the next frame,
/// also when that frame's counter is the one the last frame played, which
/// only `RolePlayer::jumped` tells from a counter that stands.
#[test]
fn a_state_put_back_plays_the_song_where_its_counter_is() {
    let mut g = game();
    g.page.ring_reset(60.0);
    let mut kept = Vec::new();
    for n in 0..200 {
        g.step(n);
        g.page.ring_note();
        if n == 99 || n == 198 {
            kept.push((g.page.state(), g.page.save_record("normal")));
        }
    }
    let last = g.counter();
    // A state of one frame before: the next frame's counter is the one
    // just played, and it sounds.
    g.load(&kept[1].0);
    assert_eq!(g.counter(), last - 1);
    let (c, heard) = g.step(200);
    assert_eq!(c, last);
    assert!(heard == g.at(c) && heard.iter().any(|s| *s != 0));
    // A save loaded from far back.
    g.page.load_record(&kept[0].1).unwrap();
    g.native.load_state(&kept[0].0).unwrap();
    let (c, heard) = g.step(201);
    assert!(c < 110 && heard == g.at(c) && heard.iter().any(|s| *s != 0));
    // On for a while, then held rewind: each step puts an earlier state
    // back, and the frame after the last is where that state's counter is.
    for n in 0..150 {
        g.step(n);
        g.page.ring_note();
    }
    let before = g.counter();
    let mut steps = 0;
    while steps < 30 && g.page.ring_back().unwrap() {
        steps += 1;
    }
    assert!(steps > 0, "the ring holds states to go back to");
    let state = g.page.state();
    g.native.load_state(&state).unwrap();
    assert!(g.counter() < before, "the rewind went back");
    let (c, heard) = g.step(0);
    assert!(heard == g.at(c) && heard.iter().any(|s| *s != 0), "{c}");
    // And it plays on from there.
    let (c, heard) = g.step(1);
    assert!(heard == g.at(c) && heard.iter().any(|s| *s != 0), "{c}");
}
