//! A behaviour: what an actor shows when something happens in the game
//! that the original doesn't show the same way (GitHub issue 169;
//! decisions 6 and 7 of issue 170). A glass that drains in a hand, a
//! fountain that rises and falls, a guest who comes to the front while he
//! drinks. Its record, `GAME/themes/THEME-src/behaviours/NAME.toml`
//! (`format = "gp-behaviour 1"`), says whose it is, what sets it off, its
//! frames and their timing, and what it adds to its actor's depth.
//!
//! It is presentation only: the game's rules, timing and hit boxes stay
//! the original's. The trigger is the board: a body showing the sprite
//! `sprite` (and, for its depth, the inputs `on` of the actor's figure).
//!
//! - `[[frame]]`: its pictures, each placed as a `pic` line places its art
//!   and shown for frames `from` to `to` of the body showing `sprite` (or
//!   of a repeat of `every` frames on the look's clock). Without `over`,
//!   each is a `timed` line (drawn in the body's place); with `over`, a
//!   `#+ also` line (drawn over the body).
//! - `entity` and `play`, in place of `sprite`: a pose sequence the game's
//!   hook starts by name on a body of that entity (GitHub issue 336). Its
//!   frames count from the start, which the game keeps in the body, and
//!   each is a `#+ play` line: how long the sequence is, is the theme's.
//! - A frame's `transform` squashes or leans its picture about its foot.
//! - `figure`, `on`, `depth`: while one of the figure's inputs `on` holds,
//!   the figure is drawn at its actor's depth plus `depth` (a
//!   `#+ sprite_depth` line in the figure's block).
//! - `verdict`: the person's approval after its clip, a verdict's id (the
//!   one verdict type, GitHub issue 209). The verdict names the clip, its
//!   frames and the record's [`hash`]; a change to the record makes a new
//!   hash, so the verdict no longer holds ([`approval`]).
//!
//! [`lines`] makes the behaviour's art.txt lines; `gp theme build` places
//! them by the plan's `behaviour NAME` entries (crate::build).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use gp_theme::record_format::{self, Kind};

use crate::actor::{Actor, DepthOn};

/// A behaviour's record.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Behaviour {
    /// Its name, the file's too: lower-case letters, digits, `-` and `_`.
    pub name: String,
    /// The actor it is of.
    pub actor: String,
    /// What it shows, in plain words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub what: String,
    /// The board's sprite whose body shows it (`NAME` or `NAME@BANK`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sprite: String,
    /// The entity and its pose sequence that shows it, by the names the
    /// model's `plays` gives (`#+ play`), in place of `sprite`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub entity: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub play: String,
    /// Drawn over the body (`#+ also`), not in its place (`timed`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub over: bool,
    /// A repeat of this many frames on the look's clock, 0 for none. With
    /// `play` it is counted from the sequence's start.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub every: u64,
    /// Only when the picture before was this one (`timed` only).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub after: String,
    /// Only once the body has shown `sprite` this long (`timed` only).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub wait: u64,
    /// The pose holds something: the `held` pictures by it aren't drawn
    /// (`timed` only).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide: bool,
    /// Its pictures, in order.
    #[serde(default, rename = "frame", skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<Frame>,
    /// The actor's figure whose depth it changes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub figure: String,
    /// The figure's inputs, one of which holding sets the depth.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<String>,
    /// What it adds to its actor's depth while `on` holds.
    #[serde(default, skip_serializing_if = "is_zero_i")]
    pub depth: i64,
    /// The verdict that approved it, by id (GitHub issue 209).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<String>,
}

/// One picture of a behaviour.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub art: String,
    pub size: [i64; 2],
    pub at: [i64; 2],
    /// The first frame it shows on (counted from 0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<u64>,
    /// The frame it stops on, not shown. Without it an `over` picture
    /// shows to the end; a `timed` one must have it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<u64>,
    /// A transform about the picture's foot, the middle of its bottom edge
    /// (a squash, a lean), turned round with a body that faces left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<crate::place::Transform>,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(n: &u64) -> bool {
    *n == 0
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero_i(n: &i64) -> bool {
    *n == 0
}

/// The behaviours folder of a theme's source folder.
pub fn dir(src: &Path) -> PathBuf {
    src.join("behaviours")
}

/// A behaviour's record file.
pub fn path(src: &Path, name: &str) -> PathBuf {
    dir(src).join(format!("{name}.toml"))
}

/// A behaviour's record from its text.
pub fn from_text(text: &str) -> Result<Behaviour, String> {
    record_format::read_toml(Kind::Behaviour, text)
}

/// A behaviour's record as its file's text.
pub fn to_text(b: &Behaviour) -> Result<String, String> {
    record_format::toml_text(Kind::Behaviour, b)
}

/// Every behaviour of the theme whose source folder is `src`, by name,
/// and a line for each file that can't be read as one.
pub fn read_all(src: &Path) -> (Vec<Behaviour>, Vec<String>) {
    let mut files: Vec<PathBuf> = fs::read_dir(dir(src))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    files.sort();
    let (mut out, mut bad) = (Vec::new(), Vec::new());
    for f in files {
        match fs::read_to_string(&f)
            .map_err(|e| e.to_string())
            .and_then(|t| from_text(&t))
        {
            Ok(b) => out.push(b),
            Err(e) => bad.push(format!("{}: {e}", f.display())),
        }
    }
    (out, bad)
}

/// Writes a behaviour's record.
pub fn write(src: &Path, b: &Behaviour) -> Result<PathBuf, String> {
    if !crate::actor::name_ok(&b.name) {
        return Err(format!(
            "{:?} can't name a behaviour: lower-case letters, digits, `-` and `_`",
            b.name
        ));
    }
    let d = dir(src);
    fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    let f = path(src, &b.name);
    fs::write(&f, to_text(b)?).map_err(|e| format!("writing {}: {e}", f.display()))?;
    Ok(f)
}

/// The record's hash, the one its verdict names: the sha256 of its text
/// with no verdict, so approving it does not change it and any other
/// change does.
pub fn hash(b: &Behaviour) -> String {
    let bare = Behaviour {
        verdict: None,
        ..b.clone()
    };
    crate::element::sha_of(to_text(&bare).unwrap_or_default().as_bytes())
}

/// Where a behaviour stands with the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Approval {
    /// No verdict yet: its clip waits for the person.
    Waiting,
    /// Approved by the verdict named, on this record as it is.
    Approved(String),
    /// The verdict named approved the record before a change: its clip
    /// waits for the person again.
    Ended(String),
}

impl Approval {
    pub fn word(&self) -> &'static str {
        match self {
            Approval::Waiting => "waiting",
            Approval::Approved(_) => "approved",
            Approval::Ended(_) => "changed since approved",
        }
    }
}

/// Where `b` stands: `verdict_hash` gives the record hash a verdict by
/// its id approved (None for a verdict it can't find, which holds as
/// given until the verdict record can be read).
pub fn approval(b: &Behaviour, verdict_hash: &dyn Fn(&str) -> Option<String>) -> Approval {
    let Some(id) = &b.verdict else {
        return Approval::Waiting;
    };
    match verdict_hash(id) {
        Some(h) if h != hash(b) => Approval::Ended(id.clone()),
        _ => Approval::Approved(id.clone()),
    }
}

/// The behaviour's own lines of art.txt: a `timed` line (or with `over`,
/// a `#+ also` line) a frame, or for a sequence a hook starts a `#+ play`
/// line. A note above them is its actor's, as a figure's is.
pub fn lines(b: &Behaviour) -> Vec<String> {
    let mut out = Vec::new();
    for f in &b.frames {
        let [w, h] = f.size;
        let [dx, dy] = f.at;
        let turn = f.transform.filter(|t| !t.is_identity()).map(|t| {
            let n = t.0.map(|n| n.to_string());
            format!(" transform={}", n.join(","))
        });
        let turn = turn.unwrap_or_default();
        if !b.play.is_empty() {
            out.push(format!(
                "#+ play {} {} {} {} {} {w} {h} {dx} {dy}{}{}{turn}",
                b.entity,
                b.play,
                f.from.unwrap_or(0),
                f.to.unwrap_or(0),
                f.art,
                if b.over { " over" } else { "" },
                if b.every > 0 {
                    format!(" every={}", b.every)
                } else {
                    String::new()
                },
            ));
            continue;
        }
        let mut l = if b.over {
            let mut l = format!("#+ also {} {} {w} {h} {dx} {dy}", b.sprite, f.art);
            if let Some(n) = f.from {
                l.push_str(&format!(" from={n}"));
            }
            if let Some(n) = f.to {
                l.push_str(&format!(" to={n}"));
            }
            l
        } else {
            // On a line an older page passes over, when it has a word one
            // can't read.
            format!(
                "{}timed {} {} {} {} {w} {h} {dx} {dy}",
                if turn.is_empty() { "" } else { "#+ " },
                b.sprite,
                f.from.unwrap_or(0),
                f.to.unwrap_or(0),
                f.art
            )
        };
        if b.every > 0 {
            l.push_str(&format!(" every={}", b.every));
        }
        if !b.over {
            if !b.after.is_empty() {
                l.push_str(&format!(" after={}", b.after));
            }
            if b.wait > 0 {
                l.push_str(&format!(" wait={}", b.wait));
            }
            if b.hide {
                l.push_str(" hide");
            }
        }
        l.push_str(&turn);
        out.push(l);
    }
    out
}

/// Whether the behaviour makes lines of its own (it has frames).
pub fn has_lines(b: &Behaviour) -> bool {
    !b.frames.is_empty()
}

/// The `#+ sprite_depth` facts the behaviours of figure `figure` of actor
/// `actor` add to its own, in the behaviours' order.
pub fn depths_of(behaviours: &[Behaviour], actor: &str, figure: &str) -> Vec<DepthOn> {
    behaviours
        .iter()
        .filter(|b| b.actor == actor && b.figure == figure && !b.on.is_empty())
        .map(|b| DepthOn {
            depth: b.depth,
            on: b.on.clone(),
        })
        .collect()
}

/// What is wrong with the theme's behaviours: one of an actor that is not
/// there, a sprite its actor does not draw, a figure or an input its actor
/// has not got, a `timed` frame with no end, one that does nothing, two of
/// one name.
pub fn problems(behaviours: &[Behaviour], actors: &[Actor]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for b in behaviours {
        let n = &b.name;
        if !crate::actor::name_ok(n) {
            out.push(format!("{n:?} can't name a behaviour"));
        }
        if !seen.insert(n.as_str()) {
            out.push(format!("two behaviours are named {n}"));
        }
        let Some(a) = actors.iter().find(|a| a.name == b.actor) else {
            out.push(format!(
                "behaviour {n} is of actor {}, and there is no such actor",
                b.actor
            ));
            continue;
        };
        if b.frames.is_empty() && b.on.is_empty() {
            out.push(format!(
                "behaviour {n} has no frame and no depth: it does nothing"
            ));
        }
        if b.play.is_empty() != b.entity.is_empty() {
            out.push(format!(
                "behaviour {n}: a sequence the game starts is named by both `entity` and `play`"
            ));
        }
        if !b.play.is_empty() {
            if !b.sprite.is_empty() || !b.after.is_empty() || b.wait > 0 || b.hide {
                out.push(format!(
                    "behaviour {n}: with `play` its frames count from the sequence's start: no `sprite`, `after`, `wait` or `hide`"
                ));
            }
            for (k, f) in b.frames.iter().enumerate() {
                if f.to.is_none_or(|to| to <= f.from.unwrap_or(0)) {
                    out.push(format!(
                        "behaviour {n}: frame {k} of a sequence needs a `to` past its `from`"
                    ));
                }
                if b.every > 0 && f.to.is_some_and(|to| to > b.every) {
                    out.push(format!(
                        "behaviour {n}: frame {k} runs past its repeat of {} frames",
                        b.every
                    ));
                }
            }
        }
        if !b.frames.is_empty() && b.play.is_empty() {
            if b.sprite.is_empty() {
                out.push(format!(
                    "behaviour {n} has frames and no sprite to show them on"
                ));
            } else if !a.draws(&b.sprite)
                && !a
                    .sprites
                    .iter()
                    .chain(&a.shares)
                    .any(|s| crate::actor::bank_of(s).0 == b.sprite)
            {
                out.push(format!(
                    "behaviour {n} shows on {}, which actor {} does not draw",
                    b.sprite, a.name
                ));
            }
        }
        if !b.over && b.play.is_empty() && b.frames.iter().any(|f| f.to.is_none()) {
            out.push(format!(
                "behaviour {n}: a frame drawn in the body's place needs a `to`"
            ));
        }
        if b.over && (!b.after.is_empty() || b.wait > 0 || b.hide) {
            out.push(format!(
                "behaviour {n}: `after`, `wait` and `hide` are for frames in the body's place, not `over`"
            ));
        }
        if !b.on.is_empty() || !b.figure.is_empty() {
            match a.figures.iter().find(|f| f.name == b.figure) {
                None => out.push(format!(
                    "behaviour {n}: actor {} has no figure {:?}",
                    a.name, b.figure
                )),
                Some(f) => {
                    if b.on.is_empty() {
                        out.push(format!(
                            "behaviour {n}: a depth on figure {} needs the inputs it holds `on`",
                            f.name
                        ));
                    }
                    for i in &b.on {
                        if !f.inputs.iter().any(|x| &x.name == i) {
                            out.push(format!("behaviour {n}: figure {} has no input {i}", f.name));
                        }
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::{Figure, Input};

    fn frog() -> Vec<Actor> {
        vec![Actor {
            name: "frog".into(),
            depth: 2,
            sprites: vec!["sprite-frog-1f@0".into()],
            figures: vec![Figure {
                name: "frog-sip".into(),
                anchors: vec!["sprite-frog-1f@0".into()],
                inputs: vec![Input {
                    name: "sipping".into(),
                    kind: "pose".into(),
                    builds: vec!["sprite-frog-1f@0".into()],
                    ..Input::default()
                }],
                ..Figure::default()
            }],
            ..Actor::default()
        }]
    }

    fn drain() -> Behaviour {
        Behaviour {
            name: "frog-drain".into(),
            actor: "frog".into(),
            what: "the frog's cup drains while he sips".into(),
            sprite: "sprite-frog-1f@0".into(),
            over: true,
            frames: vec![
                Frame {
                    art: "art/cup-2.png".into(),
                    size: [16, 16],
                    at: [0, 0],
                    from: Some(0),
                    to: Some(4),
                    transform: None,
                },
                Frame {
                    art: "art/cup-1.png".into(),
                    size: [16, 16],
                    at: [0, 0],
                    from: Some(4),
                    to: None,
                    transform: None,
                },
            ],
            ..Behaviour::default()
        }
    }

    #[test]
    fn a_behaviours_frames_are_its_lines() {
        let b = drain();
        assert_eq!(
            lines(&b),
            [
                "#+ also sprite-frog-1f@0 art/cup-2.png 16 16 0 0 from=0 to=4",
                "#+ also sprite-frog-1f@0 art/cup-1.png 16 16 0 0 from=4",
            ]
        );
        let t = Behaviour {
            name: "frog-drain-timed".into(),
            over: false,
            after: "sprite-frog-1e@0".into(),
            hide: true,
            frames: vec![Frame {
                to: Some(9),
                ..b.frames[0].clone()
            }],
            ..b.clone()
        };
        assert_eq!(
            lines(&t),
            ["timed sprite-frog-1f@0 0 9 art/cup-2.png 16 16 0 0 after=sprite-frog-1e@0 hide"]
        );
        assert_eq!(problems(&[b.clone(), t], &frog()), Vec::<String>::new());
        // The record reads and writes the same.
        assert_eq!(from_text(&to_text(&b).unwrap()).unwrap(), b);
    }

    /// GitHub issue 336: a sequence the game's hook starts, and a frame
    /// squashed.
    #[test]
    fn a_sequence_a_hook_starts_is_play_lines() {
        let squash = Some(crate::place::Transform([1280, 0, 0, 768, 0, 0]));
        let mut b = Behaviour {
            sprite: String::new(),
            entity: "frog".into(),
            play: "cheer".into(),
            over: false,
            ..drain()
        };
        b.frames[0].transform = squash;
        b.frames[1].to = Some(30);
        assert_eq!(
            lines(&b),
            [
                "#+ play frog cheer 0 4 art/cup-2.png 16 16 0 0 transform=1280,0,0,768,0,0",
                "#+ play frog cheer 4 30 art/cup-1.png 16 16 0 0",
            ]
        );
        assert_eq!(problems(&[b.clone()], &frog()), Vec::<String>::new());
        assert_eq!(from_text(&to_text(&b).unwrap()).unwrap(), b);
        // The painter reads each line it makes.
        let text = |b: &Behaviour| format!("gp-art 1\n{}\n", lines(b).join("\n"));
        let rules = gp_present::art::ArtRules::read(&text(&b)).unwrap();
        assert_eq!((rules.plays.len(), rules.skipped.len()), (2, 0));
        // A frame on a board's sprite takes one too.
        let mut t = drain();
        t.over = false;
        t.frames.truncate(1);
        t.frames[0].transform = squash;
        let rules = gp_present::art::ArtRules::read(&text(&t)).unwrap();
        assert_eq!(rules.timed[0].art.transform, squash.map(|t| t.0));
        t.over = true;
        let rules = gp_present::art::ArtRules::read(&text(&t)).unwrap();
        assert_eq!(rules.also[0].art.transform, squash.map(|t| t.0));
        // Round and round, at the look's own length (GitHub issue 379).
        let round = Behaviour {
            every: 30,
            ..b.clone()
        };
        assert_eq!(
            lines(&round)[1],
            "#+ play frog cheer 4 30 art/cup-1.png 16 16 0 0 every=30"
        );
        assert_eq!(
            problems(std::slice::from_ref(&round), &frog()),
            Vec::<String>::new()
        );
        let rules = gp_present::art::ArtRules::read(&text(&round)).unwrap();
        assert_eq!((rules.plays[1].every, rules.skipped.len()), (30, 0));
        b.every = 9;
        assert_eq!(problems(&[b.clone()], &frog()).len(), 1);
        b.frames[1].to = None;
        b.after = "sprite-frog-1e@0".into();
        b.entity.clear();
        assert_eq!(problems(&[b], &frog()).len(), 3);
    }

    #[test]
    fn a_behaviour_adds_to_its_actors_depth_on_its_figures_inputs() {
        let b = Behaviour {
            name: "frog-front".into(),
            actor: "frog".into(),
            figure: "frog-sip".into(),
            on: vec!["sipping".into()],
            depth: 3,
            ..Behaviour::default()
        };
        assert!(problems(std::slice::from_ref(&b), &frog()).is_empty());
        let actors = frog();
        let extra = depths_of(std::slice::from_ref(&b), "frog", "frog-sip");
        let lines = crate::actor::figure_lines_with(&actors[0].figures[0], actors[0].depth, &extra);
        assert!(
            lines.contains(&"#+ sprite_depth frog-sip 5 on sipping".to_owned()),
            "{lines:?}"
        );
        // An input the figure hasn't got is a problem.
        let bad = Behaviour {
            on: vec!["hopping".into()],
            ..b
        };
        let p = problems(&[bad], &frog());
        assert!(p.iter().any(|x| x.contains("no input hopping")), "{p:?}");
    }

    #[test]
    fn a_verdict_holds_until_the_record_changes() {
        let mut b = drain();
        assert_eq!(approval(&b, &|_| None), Approval::Waiting);
        let h = hash(&b);
        b.verdict = Some("v-1".into());
        // Approving changes no hash.
        assert_eq!(hash(&b), h);
        let found = |id: &str| (id == "v-1").then(|| h.clone());
        assert_eq!(approval(&b, &found), Approval::Approved("v-1".into()));
        b.frames[0].to = Some(5);
        assert_eq!(approval(&b, &found), Approval::Ended("v-1".into()));
    }

    #[test]
    fn a_behaviour_of_no_actor_or_a_sprite_not_its_is_a_problem() {
        let mut b = drain();
        b.sprite = "sprite-toad-1f@0".into();
        let p = problems(std::slice::from_ref(&b), &frog());
        assert!(p.iter().any(|x| x.contains("does not draw")), "{p:?}");
        b.actor = "toad".into();
        let p = problems(&[b], &frog());
        assert!(p.iter().any(|x| x.contains("no such actor")), "{p:?}");
    }
}
