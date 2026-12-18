//! `gp clip play`: a general clip player, scored by the game's own
//! counters (docs/corpus.md, "Clips gp plays itself").
//!
//! It plays the original from a start, a move at a time. Before each move
//! it tries every sequence of `depth` moves from where it stands, each
//! followed by `horizon` frames of its last move again, and values each by
//! the game's counters at the end, read from the original through the
//! game's mapping: whether the `--until` goal was reached, then the lives
//! left, the level, the frames played before a life was lost, the score.
//! The best sequence's first move is played; ties keep the moves' order,
//! so a run is the same every time. When a life is lost it backs up `back`
//! frames and searches that stretch again one move deeper, `tries` times
//! at most, before it keeps the loss.
//!
//! What is the game's own is in its settings, `GAME/player.toml`: which
//! mapped paths (or selectors such as `ram[0x0400]`) are the lives, the
//! level and the score, the moves (a name, the buttons held and for how
//! many frames) and the search's sizes. With no file, the counters are the
//! mapped fields whose paths end in `lives`, `level` and `score`, and the
//! moves are no buttons and each of the platform's play buttons alone for 8
//! frames. The input from power-on is written as a log; `--write ID` saves
//! it as a corpus clip (as `gp clip presses` does), its `why` saying how it
//! was made: the player, the settings' hash and where it started. A play
//! that didn't reach its `--until` goal saves no clip: only its log.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use gp_evidence::{InputLog, Paths};
use gp_interp::mapping::Mapping;
use gp_runtime::Runtime as _;
use gp_runtime::select::Condition;
use serde::Deserialize;
use serde_json::json;

use crate::Outcome;
use crate::original::{OriginalRuntime, Platform};

/// The settings file in a game's folder.
pub(crate) const FILE: &str = "player.toml";

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct SettingsFile {
    #[serde(default)]
    player: PlayerSpec,
    #[serde(default, rename = "move")]
    moves: Vec<MoveSpec>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct PlayerSpec {
    #[serde(default)]
    lives: String,
    #[serde(default)]
    level: String,
    #[serde(default)]
    score: String,
    step: Option<usize>,
    horizon: Option<usize>,
    depth: Option<usize>,
    back: Option<usize>,
    tries: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MoveSpec {
    name: String,
    /// Buttons joined by `+` (`up+a`), or empty for none.
    #[serde(default)]
    press: String,
    frames: Option<usize>,
}

/// One move: a pad held for some frames.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Move {
    pub name: String,
    pub pad: u8,
    pub frames: usize,
}

/// The player's settings, the game's own parts and the search's sizes.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Settings {
    /// Where each counter is read: a mapped path, or a selector.
    pub lives: String,
    pub level: String,
    pub score: String,
    pub horizon: usize,
    pub depth: usize,
    pub back: usize,
    pub tries: usize,
    pub moves: Vec<Move>,
}

/// A pad from button names joined by `+`, in the platform's names: the
/// NES's a, b, select, start, up, down, left, right; an arcade board's
/// coin, start1, right, left, down, up, tap.
pub(crate) fn pad_of(press: &str, arcade: bool) -> Result<u8> {
    use gp_evidence::input_log::button;
    let mut pad = 0u8;
    for name in press.split('+').map(str::trim).filter(|n| !n.is_empty()) {
        let bit = if arcade {
            gp_explore::arcade::NAMES
                .iter()
                .find(|(_, n)| *n == name)
                .map(|(b, _)| *b)
        } else {
            match name {
                "a" => Some(button::A),
                "b" => Some(button::B),
                "select" => Some(button::SELECT),
                "start" => Some(button::START),
                "up" => Some(button::UP),
                "down" => Some(button::DOWN),
                "left" => Some(button::LEFT),
                "right" => Some(button::RIGHT),
                _ => None,
            }
        };
        pad |= bit.with_context(|| format!("no button {name:?} on this platform"))?;
    }
    Ok(pad)
}

/// A field's path in the mapping whose last part is `word`.
fn mapped_ending(mapping: &Mapping, word: &str) -> String {
    mapping
        .fields
        .iter()
        .map(|f| f.path.as_str())
        .find(|p| p.rsplit('.').next() == Some(word))
        .unwrap_or("")
        .to_owned()
}

impl Settings {
    /// The settings from `text` (a player.toml, or empty for none), the
    /// counters it leaves out found in the mapping by their names.
    pub(crate) fn read(text: &str, mapping: &Mapping, arcade: bool) -> Result<Settings> {
        let f: SettingsFile = toml::from_str(text).context(FILE)?;
        let p = f.player;
        let step = p.step.unwrap_or(8).max(1);
        let pick = |given: String, word: &str| {
            if given.is_empty() {
                mapped_ending(mapping, word)
            } else {
                given
            }
        };
        let moves = if f.moves.is_empty() {
            let play: &[u8] = if arcade {
                gp_explore::arcade::PLAY
            } else {
                gp_explore::presses::PLAY
            };
            std::iter::once(Move {
                name: "wait".into(),
                pad: 0,
                frames: step,
            })
            .chain(play.iter().map(|&b| Move {
                name: format!("pad {b:#04x}"),
                pad: b,
                frames: step,
            }))
            .collect()
        } else {
            f.moves
                .into_iter()
                .map(|m| {
                    Ok(Move {
                        pad: pad_of(&m.press, arcade)
                            .with_context(|| format!("move {}", m.name))?,
                        name: m.name,
                        frames: m.frames.unwrap_or(step).max(1),
                    })
                })
                .collect::<Result<Vec<_>>>()?
        };
        let s = Settings {
            lives: pick(p.lives, "lives"),
            level: pick(p.level, "level"),
            score: pick(p.score, "score"),
            horizon: p.horizon.unwrap_or(120),
            depth: p.depth.unwrap_or(1).clamp(1, 3),
            back: p.back.unwrap_or(150),
            tries: p.tries.unwrap_or(3),
            moves,
        };
        if s.lives.is_empty() && s.level.is_empty() && s.score.is_empty() {
            bail!(
                "no counter to play by: the mapping has no field ending in lives, level or score, and there is no {FILE} naming them"
            );
        }
        Ok(s)
    }
}

/// The game's counters on a frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Counters {
    pub lives: i64,
    pub level: i64,
    pub score: i64,
}

/// What a run of the game can do for the player: go back to a saved
/// point, play a frame, read the counters and the goal.
pub(crate) trait Sim {
    fn snapshot(&self) -> Vec<u8>;
    fn restore(&mut self, snap: &[u8]) -> Result<(), String>;
    fn step(&mut self, pad: u8) -> Result<(), String>;
    fn counters(&self) -> Counters;
    /// Whether the goal (`--until`) holds now.
    fn reached(&self) -> bool;
}

/// A sequence's value, compared in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Value {
    pub reached: bool,
    pub lives: i64,
    pub level: i64,
    /// Frames played before a life was lost (the most there is when none
    /// was).
    pub survived: usize,
    pub score: i64,
}

/// Plays `seq` (move indexes) from `snap`, then `horizon` frames of its
/// last move, and values where it got.
fn rollout<S: Sim>(sim: &mut S, snap: &[u8], seq: &[usize], s: &Settings) -> Value {
    let worst = Value {
        reached: false,
        lives: i64::MIN,
        level: i64::MIN,
        survived: 0,
        score: i64::MIN,
    };
    if sim.restore(snap).is_err() {
        return worst;
    }
    let lives0 = sim.counters().lives;
    let mut frame = 0usize;
    let mut lost: Option<usize> = None;
    let last = seq.last().map(|&m| &s.moves[m]);
    let pads = seq
        .iter()
        .flat_map(|&m| std::iter::repeat_n(s.moves[m].pad, s.moves[m].frames))
        .chain(
            last.into_iter()
                .flat_map(|m| std::iter::repeat_n(m.pad, s.horizon)),
        );
    for pad in pads {
        if sim.step(pad).is_err() {
            break;
        }
        frame += 1;
        if sim.reached() {
            let c = sim.counters();
            return Value {
                reached: true,
                lives: c.lives,
                level: c.level,
                survived: usize::MAX - frame,
                score: c.score,
            };
        }
        if lost.is_none() && sim.counters().lives < lives0 {
            lost = Some(frame);
        }
    }
    let c = sim.counters();
    Value {
        reached: false,
        lives: c.lives,
        level: c.level,
        // A run with no life lost survived, however long its moves.
        survived: lost.unwrap_or(usize::MAX),
        score: c.score,
    }
}

/// Every sequence of `depth` moves out of `n`, in order.
fn sequences(n: usize, depth: usize) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = vec![Vec::new()];
    for _ in 0..depth {
        out = out
            .into_iter()
            .flat_map(|p| {
                (0..n).map(move |m| {
                    let mut q = p.clone();
                    q.push(m);
                    q
                })
            })
            .collect();
    }
    out
}

/// What a play gave.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Played {
    /// The pad of every frame played.
    pub pads: Vec<u8>,
    pub reached: bool,
    /// Lives lost and kept, after the tries ran out.
    pub lost: u32,
    /// Times it backed up after a loss.
    pub backed: u32,
    pub end: Counters,
}

/// Plays `frames` frames on `sim` from where it stands (or to the goal),
/// valuing each move's sequences on sims `make` gives (one a helper).
pub(crate) fn play<S: Sim>(
    sim: &mut S,
    make: impl Fn() -> S + Sync,
    s: &Settings,
    frames: usize,
    progress: &mut dyn FnMut(usize, Counters),
) -> Played {
    let mut pads: Vec<u8> = Vec::new();
    // A saved point after every move: (frames played, snapshot).
    let mut points: Vec<(usize, Vec<u8>)> = vec![(0, sim.snapshot())];
    let mut tries: std::collections::BTreeMap<usize, usize> = Default::default();
    let (mut lost, mut backed, mut deeper_to) = (0u32, 0u32, 0usize);
    let mut reached = sim.reached();
    while pads.len() < frames && !reached {
        let snap = sim.snapshot();
        let before = sim.counters();
        let depth = s.depth + usize::from(pads.len() < deeper_to);
        let seqs = sequences(s.moves.len(), depth);
        let values = crate::pool::map(
            &seqs,
            &make,
            |sim2, _, seq| rollout(sim2, &snap, seq, s),
            &mut |_| {},
        );
        let mut best = 0;
        for (i, v) in values.iter().enumerate() {
            if *v > values[best] {
                best = i;
            }
        }
        let m = &s.moves[seqs[best][0]];
        if sim.restore(&snap).is_err() {
            break;
        }
        for _ in 0..m.frames {
            if pads.len() >= frames || sim.step(m.pad).is_err() {
                break;
            }
            pads.push(m.pad);
            if sim.reached() {
                reached = true;
                break;
            }
        }
        points.push((pads.len(), sim.snapshot()));
        progress(pads.len(), sim.counters());
        if sim.counters().lives < before.lives && !reached {
            let to = pads.len().saturating_sub(s.back);
            let k = points.iter().rposition(|(f, _)| *f <= to).unwrap_or(0);
            let at = points[k].0;
            let t = tries.entry(at).or_default();
            if *t < s.tries {
                *t += 1;
                backed += 1;
                deeper_to = pads.len();
                points.truncate(k + 1);
                pads.truncate(at);
                if sim.restore(&points[k].1).is_err() {
                    break;
                }
                continue;
            }
            lost += 1;
        }
    }
    Played {
        pads,
        reached,
        lost,
        backed,
        end: sim.counters(),
    }
}

/// Where a counter is read on the original.
enum Read {
    None,
    /// The value's index in a mapping of the counters' fields alone.
    Field(usize),
    Selector(String),
}

/// The original as the player's [`Sim`].
struct Original {
    o: OriginalRuntime,
    mapping: Mapping,
    reads: [Read; 3],
    until: Option<Condition>,
}

impl Original {
    fn new(rom: &[u8], mapping: &Mapping, s: &Settings, until: Option<&Condition>) -> Result<Self> {
        let mut m = mapping.clone();
        m.fields
            .retain(|f| [&s.lives, &s.level, &s.score].contains(&&f.path));
        let read = |w: &str| {
            if w.is_empty() {
                Read::None
            } else if let Some(i) = m.fields.iter().position(|f| f.path == w) {
                Read::Field(i)
            } else {
                Read::Selector(w.to_owned())
            }
        };
        let reads = [read(&s.lives), read(&s.level), read(&s.score)];
        Ok(Original {
            o: OriginalRuntime::of_rom(rom).map_err(|e| anyhow::anyhow!("the ROM: {e}"))?,
            reads,
            mapping: m,
            until: until.cloned(),
        })
    }

    fn query(&self, sel: &str) -> i64 {
        self.o
            .query(sel)
            .ok()
            .and_then(|v| v.first().and_then(|e| e.value.as_int()))
            .unwrap_or(0)
    }
}

fn int_of(v: &gp_runtime::Value) -> i64 {
    match v {
        gp_runtime::Value::Int(n) => *n,
        gp_runtime::Value::Fixed(r) => r >> 16,
        gp_runtime::Value::Flag(b) => i64::from(*b),
        _ => 0,
    }
}

impl Sim for Original {
    fn snapshot(&self) -> Vec<u8> {
        self.o.snapshot()
    }
    fn restore(&mut self, snap: &[u8]) -> Result<(), String> {
        self.o.restore(snap)
    }
    fn step(&mut self, pad: u8) -> Result<(), String> {
        self.o
            .step(&[gp_runtime::InputFrame::pads([pad, 0, 0, 0])])
            .map(|_| ())
    }
    fn counters(&self) -> Counters {
        let vals = if self.mapping.fields.is_empty() {
            Vec::new()
        } else {
            gp_interp::translate::read_original(&self.o, &self.mapping).unwrap_or_default()
        };
        let one = |r: &Read| match r {
            Read::None => 0,
            Read::Field(i) => vals.get(*i).map_or(0, int_of),
            Read::Selector(s) => self.query(s),
        };
        Counters {
            lives: one(&self.reads[0]),
            level: one(&self.reads[1]),
            score: one(&self.reads[2]),
        }
    }
    fn reached(&self) -> bool {
        self.until.as_ref().is_some_and(|c| {
            c.eval(&mut |sel| {
                self.o
                    .query(&sel.to_string())?
                    .first()
                    .and_then(|e| e.value.as_int())
                    .ok_or_else(|| format!("{sel} isn't a number"))
            })
            .unwrap_or(false)
        })
    }
}

/// The settings' hash, for the clip's record of how it was made.
fn settings_hash(text: &str) -> String {
    gp_evidence::Hash::of(text.as_bytes()).to_string()[..16].to_owned()
}

/// Why `--write ID` saves no clip: the play had a goal (`--until`) and
/// didn't reach it, so it is no clip of the goal. None when it saves. The
/// log is written all the same (`--out`).
fn write_refused(id: &str, until: Option<&str>, reached: bool) -> Option<String> {
    let goal = until.filter(|_| !reached)?;
    Some(format!(
        "not saved as clip {id}: the goal {goal} was not reached, so the play is no clip of it; the log above is kept"
    ))
}

/// `gp clip play`'s arguments.
pub(crate) struct Args<'a> {
    pub game: &'a Path,
    pub from: Option<&'a str>,
    pub start: Option<&'a Path>,
    pub frames: u64,
    pub until: Option<&'a str>,
    pub settings: Option<&'a Path>,
    pub out: Option<&'a Path>,
    pub write: Option<&'a str>,
    pub name: Option<&'a str>,
    pub rom: Option<&'a Path>,
}

pub(crate) fn run(paths: &Paths, a: &Args) -> Result<Outcome> {
    let game = a.game;
    let rom = crate::clip_score::rom_of(paths, game, a.rom)?;
    let arcade = Platform::of_file(&rom) == Platform::Arcade;
    let mfile = game.join(gp_interp::mapping::MAPPING_FILE);
    let mapping = Mapping::parse(
        &fs::read_to_string(&mfile).with_context(|| format!("reading {}", mfile.display()))?,
    )
    .map_err(|e| anyhow::anyhow!("{}: {e}", mfile.display()))?;
    let sfile = a
        .settings
        .map_or_else(|| game.join(FILE), Path::to_path_buf);
    let stext = fs::read_to_string(&sfile).unwrap_or_default();
    let s = Settings::read(&stext, &mapping, arcade)?;
    let until = a
        .until
        .map(|u| Condition::parse(u).map_err(|e| anyhow::anyhow!("--until: {e}")))
        .transpose()?;

    // The input to the start, from power-on.
    let (mut log, from_words) = match (a.from, a.start) {
        (Some(id), None) => {
            let (mut log, start) = crate::clip_score::corpus_clip(game, id)?.log()?;
            log.frames.truncate(start);
            (log, format!("clip {id}'s start"))
        }
        (None, Some(f)) => {
            let p = crate::clipset::parse_presses(
                &fs::read_to_string(f).with_context(|| format!("reading {}", f.display()))?,
            )?;
            let log = InputLog::parse(&crate::clipset::log_of_presses(&p)?)
                .map_err(|e| anyhow::anyhow!("{}: {e}", f.display()))?;
            (log, format!("the end of {}", f.display()))
        }
        _ => bail!("give --from CLIP (a corpus clip's start) or --start FILE (a .presses file)"),
    };
    let start = log.frames.len();
    let mut sim = Original::new(&rom, &mapping, &s, until.as_ref())?;
    sim.o
        .step(&crate::run::frames(&log))
        .map_err(anyhow::Error::msg)?;
    let played = play(
        &mut sim,
        || Original::new(&rom, &mapping, &s, until.as_ref()).expect("the ROM opened once already"),
        &s,
        usize::try_from(a.frames)?,
        &mut |f, c| {
            if f % 600 < 8 {
                eprintln!(
                    "play: frame {f}: lives {}, level {}, score {}",
                    c.lives, c.level, c.score
                );
            }
        },
    );
    if played.pads.is_empty() {
        bail!("nothing was played: the goal held at the start, or the original stopped");
    }
    log.frames
        .extend(gp_explore::presses::log_frames(&played.pads));
    let out: PathBuf = a.out.map_or_else(
        || {
            paths.home.join("work").join("clip-play").join(format!(
                "{}-{}.log",
                game.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                a.write.unwrap_or("play")
            ))
        },
        Path::to_path_buf,
    );
    if let Some(d) = out.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(&out, log.to_text())?;
    let why = format!(
        "made by gp clip play from {from_words}: settings {} ({}), depth {}, horizon {}{}",
        settings_hash(&stext),
        if stext.is_empty() {
            "the defaults"
        } else {
            FILE
        },
        s.depth,
        s.horizon,
        a.until.map(|u| format!(", until {u}")).unwrap_or_default()
    );
    let mut j = json!({
        "log": out,
        "start": start,
        "frames": played.pads.len(),
        "reached": played.reached,
        "lives_lost": played.lost,
        "backed_up": played.backed,
        "end": {"lives": played.end.lives, "level": played.end.level, "score": played.end.score},
        "why": why,
    });
    let mut lines = vec![
        format!(
            "played {} frames from {from_words} (frame {start}): lives {}, level {}, score {} at the end; {} lives lost, backed up {} times{}",
            played.pads.len(),
            played.end.lives,
            played.end.level,
            played.end.score,
            played.lost,
            played.backed,
            match (a.until, played.reached) {
                (Some(_), true) => ", the goal reached",
                (Some(_), false) => ", the goal NOT reached",
                _ => "",
            }
        ),
        format!("wrote {}", out.display()),
    ];
    if let Some(why) = a
        .write
        .and_then(|id| write_refused(id, a.until, played.reached))
    {
        lines.push(why);
        j["saved"] = serde_json::Value::Null;
    } else if let Some(id) = a.write {
        let name = a.name.unwrap_or(id);
        let saved = crate::clip_presses::run(
            paths,
            game,
            id,
            &crate::clip_presses::From::Log {
                file: &out,
                start: start as u64,
                frames: None,
            },
            &crate::clip_presses::About {
                name,
                why: &why,
                level: "",
                source: "generated",
            },
            a.rom,
        )?;
        lines.push(saved.text);
        j["saved"] = saved.json;
    }
    let exit = u8::from(a.until.is_some() && !played.reached);
    Ok(Outcome {
        json: j,
        text: lines.join("\n"),
        exit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up game: a runner on a track of 64 cells. Each frame he
    /// moves by the pad (bit 0 right, bit 1 left); a pit at cell 20 costs a
    /// life and puts him back at 0 unless he jumps (bit 2) over it; cell 40
    /// is the next level, and every cell further right scores one.
    #[derive(Clone, Default)]
    struct Track {
        x: i64,
        lives: i64,
        level: i64,
        score: i64,
        goal: Option<i64>,
    }

    impl Sim for Track {
        fn snapshot(&self) -> Vec<u8> {
            [self.x, self.lives, self.level, self.score]
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect()
        }
        fn restore(&mut self, s: &[u8]) -> Result<(), String> {
            let v = |i: usize| i64::from_le_bytes(s[i * 8..i * 8 + 8].try_into().unwrap());
            (self.x, self.lives, self.level, self.score) = (v(0), v(1), v(2), v(3));
            Ok(())
        }
        fn step(&mut self, pad: u8) -> Result<(), String> {
            let was = self.x;
            if pad & 1 != 0 {
                self.x += 1;
            }
            if pad & 2 != 0 && self.x > 0 {
                self.x -= 1;
            }
            if self.x == 20 && pad & 4 == 0 {
                self.lives -= 1;
                self.x = 0;
            }
            if self.x > was && self.x > self.score {
                self.score = self.x;
            }
            if self.x >= 40 && self.level == 0 {
                self.level = 1;
            }
            Ok(())
        }
        fn counters(&self) -> Counters {
            Counters {
                lives: self.lives,
                level: self.level,
                score: self.score,
            }
        }
        fn reached(&self) -> bool {
            self.goal.is_some_and(|g| self.x >= g)
        }
    }

    fn settings() -> Settings {
        let mv = |name: &str, pad: u8| Move {
            name: name.into(),
            pad,
            frames: 2,
        };
        Settings {
            lives: "lives".into(),
            level: "level".into(),
            score: "score".into(),
            horizon: 4,
            depth: 1,
            back: 6,
            tries: 3,
            moves: vec![
                mv("wait", 0),
                mv("left", 2),
                mv("right", 1),
                mv("jump right", 5),
            ],
        }
    }

    #[test]
    fn the_player_plays_by_the_game_s_counters() {
        let s = settings();
        let mut t = Track {
            lives: 3,
            ..Track::default()
        };
        let p = play(&mut t, Track::default, &s, 60, &mut |_, _| {});
        assert_eq!(p.pads.len(), 60);
        assert_eq!(p.lost, 0, "the pit is jumped: {p:?}");
        assert_eq!(p.end.level, 1, "past cell 40");
        assert!(p.end.score >= 40, "{p:?}");
        // The same every time.
        let mut t2 = Track {
            lives: 3,
            ..Track::default()
        };
        assert_eq!(play(&mut t2, Track::default, &s, 60, &mut |_, _| {}), p);
    }

    /// GitHub issue 289: a play that didn't reach its goal saves no clip,
    /// and says so; one that did, or had none, saves.
    #[test]
    fn a_play_short_of_its_goal_saves_no_clip() {
        let why = write_refused("c9", Some("level=2"), false).unwrap();
        assert!(why.contains("not saved as clip c9"), "{why}");
        assert!(why.contains("level=2 was not reached"), "{why}");
        assert_eq!(write_refused("c9", Some("level=2"), true), None);
        assert_eq!(write_refused("c9", None, false), None);
    }

    #[test]
    fn the_player_stops_at_the_goal() {
        let s = settings();
        let mut t = Track {
            lives: 3,
            goal: Some(10),
            ..Track::default()
        };
        let make = || Track {
            goal: Some(10),
            ..Track::default()
        };
        let p = play(&mut t, make, &s, 600, &mut |_, _| {});
        assert!(p.reached);
        assert_eq!(t.x, 10);
        assert!(p.pads.len() <= 12, "{}", p.pads.len());
    }

    #[test]
    fn a_loss_the_look_ahead_sees_is_never_played() {
        // No look past the move itself: the pit is seen one frame ahead,
        // and jumped.
        let mut s = settings();
        s.horizon = 0;
        s.moves[3].frames = 1;
        s.moves[2].frames = 1;
        let mut t = Track {
            lives: 3,
            ..Track::default()
        };
        let p = play(&mut t, Track::default, &s, 30, &mut |_, _| {});
        assert_eq!((p.lost, p.backed), (0, 0), "{p:?}");
        assert!(t.x > 20, "past the pit: {}", t.x);
    }

    #[test]
    fn settings_read_the_game_s_counters_and_moves() {
        let mapping =
            Mapping::parse(include_str!("../../../templates/mosshop/mapping.toml")).unwrap();
        let s = Settings::read("", &mapping, false).unwrap();
        assert_eq!(s.lives, "counters.lives", "found by its name");
        assert_eq!(s.score, "", "Moss Hop maps no score");
        assert_eq!(s.moves[0].pad, 0);
        assert_eq!(s.moves.len(), 1 + gp_explore::presses::PLAY.len());
        let s = Settings::read(
            "[player]\nlevel = \"ram[0x0050]\"\ndepth = 2\n\n[[move]]\nname = \"run and jump\"\npress = \"right+a\"\nframes = 12\n",
            &mapping,
            false,
        )
        .unwrap();
        assert_eq!(s.level, "ram[0x0050]");
        assert_eq!(s.depth, 2);
        assert_eq!(
            s.moves,
            vec![Move {
                name: "run and jump".into(),
                pad: gp_evidence::input_log::button::RIGHT | gp_evidence::input_log::button::A,
                frames: 12
            }]
        );
        assert!(
            Settings::read("[[move]]\nname = \"x\"\npress = \"tap\"\n", &mapping, false).is_err()
        );
        assert_eq!(
            pad_of("up+tap", true).unwrap(),
            gp_explore::arcade::UP | gp_explore::arcade::TAP
        );
    }

    #[test]
    fn sequences_are_every_choice_in_order() {
        assert_eq!(
            sequences(2, 2),
            vec![vec![0, 0], vec![0, 1], vec![1, 0], vec![1, 1]]
        );
    }
}
