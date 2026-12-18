//! `gp corpus import GAME`: a game's mechanic sessions
//! (`$GP_HOME/mechanics/GAME/`) as the clips of its corpus plan
//! (docs/formats/scoring-corpus.md, "Import"). Each clip of a session is
//! written as a recipe: its presses from power-on to its start in
//! `inputs/ID.start.presses`, and its own presses in `inputs/ID.presses`.
//! The version is recorded by the corpus's rules. A clip a person recorded
//! is `played`; one `gp mechanic probe --save` saved names its probe
//! (`probe = "ID"`) and is `generated`, with the probe in its name and why.
//!
//! | Left out | How it is known |
//! |---|---|
//! | Sealed runs | A session named `sealed*`; a clip whose inputs are a file's under `$GP_HOME/sealed/GAME/`, or that plays a sealed run's own presses |
//! | Rows out of scope | `scope = "out"` on the quest log's row |
//! | Anything else | `[import] exclude` in corpus.toml, a session or a clip by name, with why |
//!
//! A clip already in the plan whose recipe is unchanged is kept as it is,
//! with its name, so an import changes only what the sessions changed.
//!
//! An import never changes a clip already in the plan unless it is told
//! to (`--replace ID`, or a pattern with `*`). A clip whose session now
//! gives other presses, start or frames is held: kept as it is, and listed
//! in `held` with what would change, so a curated clip is never shortened
//! or rewritten by a session of the same ID. A clip `--replace` names gets
//! the session's presses, start and frames and keeps its other fields
//! (name, why, level and the rest) as they were.
//!
//! An import removes only the clips it is told to (`--remove ID`, or a
//! pattern with `*`). A clip whose session isn't in the home, or that the
//! sessions now leave out, stays in the plan as it is.
//!
//! `--write` edits corpus.toml in place ([`edit_in_place`]): new clips
//! after the last clip, changed and removed clips' blocks only, every other
//! byte kept; then the version and the recipe-set hash, with a changelog
//! entry. `--session NAME` imports only the named sessions.
//!
//! Ported from game-printer's corpus_import.rs, which wrote an older
//! `clips.toml` and measured new clips' curves in a capture run (`--run`).
//! A plan keeps no curves (they are derived from the ROM when the corpus is
//! scored), so there is no `--run`, and the version is recorded on the same
//! `--write`. A folder with an older `clips.toml` and no plan is refused.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use gp_evidence::Paths;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::Outcome;
use crate::clipset::{self as cs, Recipe};
use crate::corpus_score::FILE;

/// What `gp corpus import` was asked.
pub(crate) struct Args<'a> {
    pub game: &'a str,
    /// The game's folder (default: GAME in the games checkout).
    pub template: Option<&'a Path>,
    /// The home holding the sessions, their paths and the sealed runs
    /// (default: `$GP_HOME`).
    pub from: Option<&'a Path>,
    pub write: bool,
    pub says: Option<&'a str>,
    pub date: Option<&'a str>,
    /// The clips to remove: IDs, or patterns with `*`. No other clip is
    /// removed.
    pub remove: &'a [String],
    /// The clips the import may change: IDs, or patterns with `*`. A clip
    /// already in the plan whose recipe the sessions change is held, kept
    /// as it is, unless one of these names it.
    pub replace: &'a [String],
    /// The sessions to import (`--session`); empty: every session. A clip
    /// of a session not named is left as it is.
    pub sessions: &'a [String],
}

/// The plan's `[import]` table: how the import names and leaves out clips.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ImportRules {
    /// The clip IDs' first part: `hop` in `hop.walk.001`. Every clip whose ID
    /// starts with it and a dot, and is `played`, is the import's to add,
    /// change or remove. Blank: the game's name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prefix: String,
    /// A new clip's `why`, with `{session}` for its session's name. Blank:
    /// "a clip of the {session} mechanic session".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
    /// Sessions (`title`) and clips (`walk.006`) left out by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<Excluded>,
    /// The scripted presses a session's clip is scored on. With it, the
    /// person's recording only reaches the clip's start; the presses from
    /// there come from this recipe and a seed of the session's name and
    /// clip number, so two people's clips of a row press the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<Script>,
}

/// `[import.script]`: seeded presses from a clip's start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Script {
    /// The recipe's seed; the session's name and clip number are mixed in.
    pub seed: u64,
    /// The clip's own frames.
    pub frames: u64,
    /// The buttons it presses, one at a time, as spans name them
    /// (`left`, `a`; on an arcade set `tap`, `coin`).
    pub buttons: Vec<String>,
    /// How long a press is held, in frames: least and most.
    pub hold: [u64; 2],
    /// The frames between two presses: least and most.
    #[serde(default)]
    pub gap: [u64; 2],
    /// An arcade set's presses line, `SYSTEM COLUMNS` (`rooftop CSRLDUT`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub arcade: String,
}

/// The NES buttons a span names.
const NES_BUTTONS: [&str; 8] = ["right", "left", "down", "up", "start", "select", "b", "a"];

impl Script {
    /// The arcade layout its presses carry, and a refusal of a recipe that
    /// can't make presses.
    fn check(&self) -> Result<Option<gp_evidence::input_log::ArcadeLayout>> {
        let arcade = if self.arcade.trim().is_empty() {
            None
        } else {
            let mut w = self.arcade.split_whitespace();
            let (Some(system), Some(columns), None) = (w.next(), w.next(), w.next()) else {
                bail!(
                    "[import.script] arcade is `SYSTEM COLUMNS`: {}",
                    self.arcade
                );
            };
            Some(gp_evidence::input_log::ArcadeLayout {
                system: system.to_owned(),
                columns: columns.to_owned(),
            })
        };
        if self.frames == 0 {
            bail!("[import.script] frames is more than 0");
        }
        if self.buttons.is_empty() {
            bail!("[import.script] buttons names at least one button");
        }
        for b in &self.buttons {
            let known = match &arcade {
                Some(a) => a
                    .columns
                    .chars()
                    .any(|c| gp_evidence::input_log::arcade_button(c) == Some(b.as_str())),
                None => NES_BUTTONS.contains(&b.as_str()),
            };
            if !known {
                bail!("[import.script] presses no button `{b}` on this game's controls");
            }
        }
        if self.hold[0] == 0 || self.hold[0] > self.hold[1] || self.gap[0] > self.gap[1] {
            bail!(
                "[import.script] hold is [LEAST, MOST] with LEAST at least 1, and gap [LEAST, MOST]"
            );
        }
        Ok(arcade)
    }

    /// The presses of session `session`'s clip `n`: a press of a drawn
    /// button for a drawn hold, a drawn gap, again, to `frames`. The same
    /// recipe, session and number give the same spans on any machine.
    fn presses(&self, session: &str, n: u64) -> Spans {
        let mut h = blake3::Hasher::new();
        h.update(b"gp-import-script 1\n");
        h.update(&self.seed.to_le_bytes());
        h.update(session.as_bytes());
        h.update(&n.to_le_bytes());
        let seed: [u8; 8] = h.finalize().as_bytes()[..8].try_into().unwrap_or([0; 8]);
        let mut state = u64::from_le_bytes(seed);
        // splitmix64
        let mut next = || {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        };
        let mut draw = |[lo, hi]: [u64; 2]| lo + next() % (hi - lo + 1);
        let last = self.buttons.len() as u64 - 1;
        let mut spans = Vec::new();
        let mut t = 0;
        while t < self.frames {
            let b = &self.buttons[usize::try_from(draw([0, last])).unwrap_or(0)];
            let end = (t + draw(self.hold)).min(self.frames) - 1;
            spans.push(format!("{b}@{t}-{end}"));
            t = end + 1 + draw(self.gap);
        }
        (self.frames, spans)
    }
}

/// A session or a clip `gp corpus import` leaves out, and why.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Excluded {
    /// A session (`title`) or a session's clip (`walk.006`).
    pub what: String,
    /// Why, in a few words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
}

/// Frames and their spans.
type Spans = (u64, Vec<String>);

/// The arcade layout a clip's presses files name (none for NES buttons).
type Layout = Option<gp_evidence::input_log::ArcadeLayout>;

/// Spans as an NES `.presses` file's contents.
fn nes_presses(s: &Spans) -> cs::Presses {
    cs::Presses {
        frames: s.0,
        spans: s.1.clone(),
        arcade: None,
    }
}

/// One clip a session gives.
#[derive(Debug, Clone, PartialEq)]
struct Taken {
    id: String,
    session: String,
    n: u64,
    note: String,
    /// Frames from power-on to the start, and their spans.
    lead: Spans,
    /// The clip's own frames and spans.
    body: Spans,
    /// `played`, `generated` for a clip a probe saved, or `scripted` when
    /// its presses are `[import.script]`'s.
    source: &'static str,
    /// The probe that saved it (`probe` in the clip's `.toml`, written by
    /// `gp mechanic probe --save`); none for a person's clip.
    probe: Option<String>,
    /// The arcade layout both its presses files carry: the session log's,
    /// or a script's.
    arcade: Layout,
}

impl Taken {
    /// The clip with its own presses from the script: its start stays the
    /// person's. A probe's clip keeps its own presses: the script is for
    /// people who press differently, and a probe presses as its block says.
    fn scripted(
        mut self,
        s: &Script,
        arcade: Option<&gp_evidence::input_log::ArcadeLayout>,
    ) -> Self {
        if self.probe.is_some() {
            return self;
        }
        self.body = s.presses(&self.session, self.n);
        self.source = "scripted";
        self.arcade = arcade.cloned();
        self
    }
}

/// A session or clip left out, and why.
#[derive(Debug, Clone, PartialEq)]
struct Left {
    what: String,
    why: String,
}

/// The game's quest log rows marked out of scope, with why, archived ones
/// too (crate::mechanic::archive).
fn out_of_scope(home: &Path, game: &str) -> BTreeMap<String, String> {
    let mut rows: Vec<serde_json::Value> =
        fs::read_to_string(home.join("mechanics").join(game).join("queue.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
    rows.extend(crate::mechanic::archive::read_archive(home, game));
    rows.iter()
        .filter(|r| r["scope"] == json!("out"))
        .filter_map(|r| {
            Some((
                r["mechanic"].as_str()?.to_owned(),
                r["scope_why"].as_str().unwrap_or("out of scope").to_owned(),
            ))
        })
        .collect()
}

/// Every sealed run's inputs from power-on, by hash: the logs under
/// `$GP_HOME/sealed/GAME/` and the page's sealed clips, each as a full log.
fn sealed_inputs(home: &Path, game: &str) -> HashSet<String> {
    let top = home.join("sealed").join(game);
    let mut out = HashSet::new();
    for e in fs::read_dir(&top).into_iter().flatten().flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "log")
            && let Ok(t) = fs::read_to_string(&p)
            && let Ok(l) = gp_evidence::InputLog::parse(&t)
        {
            out.insert(frames_key(&l.frames));
        }
    }
    let dir = top.join(crate::sealed::SEALED_ROW);
    for n in clip_numbers(&dir) {
        if let Ok((t, _)) = crate::mechanic::paths::full_log(home, &dir, n)
            && let Ok(l) = gp_evidence::InputLog::parse(&t)
        {
            out.insert(frames_key(&l.frames));
        }
    }
    out
}

fn frames_key(f: &[gp_evidence::InputFrame]) -> String {
    let mut h = blake3::Hasher::new();
    for x in f {
        h.update(&x.pads);
        h.update(&[u8::from(x.reset)]);
    }
    h.finalize().to_hex().to_string()
}

/// A session's clip numbers, from its `clips/NNN.toml` files, in order.
fn clip_numbers(dir: &Path) -> Vec<u64> {
    let mut v: Vec<u64> = fs::read_dir(dir.join("clips"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            name.strip_suffix(".toml")?.parse().ok()
        })
        .collect();
    v.sort_unstable();
    v
}

/// The clips the sessions give, and what was left out.
fn take(
    home: &Path,
    game: &str,
    prefix: &str,
    rules: &ImportRules,
    only: &[String],
) -> Result<(Vec<Taken>, Vec<Left>)> {
    let root = home.join("mechanics").join(game);
    if !root.is_dir() {
        bail!("no mechanic sessions for {game} in {}", root.display());
    }
    for s in only {
        if !root.join(s).join("clips").is_dir() {
            bail!("no session {s} with clips in {}", root.display());
        }
    }
    let excluded: BTreeMap<&str, &str> = rules
        .exclude
        .iter()
        .map(|e| (e.what.as_str(), e.why.as_str()))
        .collect();
    let scope = out_of_scope(home, game);
    let sealed_keys = crate::sealed::sealed_logs(home, game);
    let sealed_full = sealed_inputs(home, game);
    // Any clip that plays a sealed run's own frames, a part of one as well
    // as a copy.
    let sealed_runs = crate::sealed::runs(home, game);
    let mut sessions: Vec<String> = fs::read_dir(&root)?
        .flatten()
        .filter(|e| e.path().join("clips").is_dir())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|s| only.is_empty() || only.contains(s))
        .collect();
    sessions.sort();
    let (mut taken, mut left) = (Vec::new(), Vec::new());
    let why = |w: &str, d: &str| {
        if w.is_empty() {
            d.to_owned()
        } else {
            w.to_owned()
        }
    };
    for s in sessions {
        if s.starts_with("sealed") {
            left.push(Left {
                what: s,
                why: "a sealed run's session".into(),
            });
            continue;
        }
        if let Some(w) = scope.get(&s) {
            left.push(Left {
                what: s.clone(),
                why: format!("out of scope in the quest log: {w}"),
            });
            continue;
        }
        if let Some(w) = excluded.get(s.as_str()) {
            left.push(Left {
                what: s.clone(),
                why: why(w, "excluded by name"),
            });
            continue;
        }
        let dir = root.join(&s);
        for n in clip_numbers(&dir) {
            let what = format!("{s}.{n:03}");
            if let Some(w) = excluded.get(what.as_str()) {
                left.push(Left {
                    what,
                    why: why(w, "excluded by name"),
                });
                continue;
            }
            if crate::sealed::clip_key(&dir.join(format!("clips/{n:03}.log")))
                .is_some_and(|k| sealed_keys.contains(&k))
            {
                left.push(Left {
                    what,
                    why: "a sealed run's inputs".into(),
                });
                continue;
            }
            let meta: toml::Table = fs::read_to_string(dir.join(format!("clips/{n:03}.toml")))
                .ok()
                .and_then(|t| toml::from_str(&t).ok())
                .unwrap_or_default();
            let (log, start) = match crate::mechanic::paths::full_log(home, &dir, n) {
                Ok(x) => x,
                Err(e) => {
                    left.push(Left {
                        what,
                        why: format!("no input from power-on: {e:#}"),
                    });
                    continue;
                }
            };
            let log =
                gp_evidence::InputLog::parse(&log).map_err(|e| anyhow::anyhow!("{what}: {e}"))?;
            if sealed_full.contains(&frames_key(&log.frames)) {
                left.push(Left {
                    what,
                    why: "a sealed run's inputs".into(),
                });
                continue;
            }
            if crate::sealed::refuse_clip_in(home, &sealed_runs, &dir, n).is_err() {
                left.push(Left {
                    what,
                    why: "plays a sealed run's inputs".into(),
                });
                continue;
            }
            let start = start.min(log.frames.len());
            let own = log.frames.len() - start;
            let frames = meta
                .get("frames")
                .and_then(toml::Value::as_integer)
                .and_then(|f| usize::try_from(f).ok())
                .map_or(own, |f| f.min(own));
            if frames == 0 {
                left.push(Left {
                    what,
                    why: "no frames".into(),
                });
                continue;
            }
            // An arcade session's clip names its set's buttons and carries
            // its `arcade` line, so it plays on that set's board (the page's
            // player refuses NES presses there).
            let spans = |f: &[gp_evidence::InputFrame]| match &log.arcade {
                Some(a) => gp_evidence::input_log::arcade_spans_of(f, a),
                None => gp_evidence::input_log::spans_of(f),
            };
            let (Some(lead), Some(body)) = (
                spans(&log.frames[..start]),
                spans(&log.frames[start..start + frames]),
            ) else {
                left.push(Left {
                    what,
                    why: "presses reset, a third or fourth controller, or a column with no button"
                        .into(),
                });
                continue;
            };
            // A clip `gp mechanic probe --save` saved names its probe; a
            // clip recorded on the page has none.
            let probe = meta
                .get("probe")
                .and_then(toml::Value::as_str)
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(str::to_owned);
            taken.push(Taken {
                id: format!("{prefix}.{s}.{n:03}"),
                session: s.clone(),
                n,
                note: meta
                    .get("note")
                    .and_then(toml::Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                lead: (start as u64, lead),
                body: (frames as u64, body),
                source: if probe.is_some() {
                    "generated"
                } else {
                    "played"
                },
                probe,
                arcade: log.arcade.clone(),
            });
        }
    }
    Ok((taken, left))
}

/// A recipe's start presses and own presses as read from the game's folder,
/// with the arcade layout its start file names.
fn recipe_inputs(dir: &Path, r: &Recipe) -> Option<(Spans, Spans, Layout)> {
    let read = |p: &str| cs::parse_presses(&fs::read_to_string(dir.join(p)).ok()?).ok();
    let lead = read(r.start.presses_from_power_on.as_deref()?)?;
    let body = match &r.presses_file {
        Some(p) => read(p)?.spans,
        None => r.presses.clone(),
    };
    Some(((lead.frames, lead.spans), (r.frames, body), lead.arcade))
}

/// A played clip the plan already has on an arcade set, as the session
/// gives it on that set. A session log's `system` line names the set loaded
/// when the clip was saved (the page's picker's, or an older triage's), and
/// session.toml's `rom` only the set the session was first made on; the
/// plan's set is the one the clip is scored and played on, chosen when it
/// was imported or curated, so a log naming another set with the same
/// button columns doesn't move it. None when the sets agree, the clip is
/// scripted, or the columns differ (then the clip is held, saying so).
fn in_plan_set(t: &Taken, was: Option<&(Spans, Spans, Layout)>) -> Option<Taken> {
    let (Some(plan), Some(log)) = (was.and_then(|w| w.2.as_ref()), t.arcade.as_ref()) else {
        return None;
    };
    (t.source != "scripted" && plan.system != log.system && plan.columns == log.columns).then(
        || Taken {
            arcade: Some(plan.clone()),
            ..t.clone()
        },
    )
}

/// Whether two clips' own presses hold the same buttons on every frame,
/// each read in its own layout: NES names and an arcade set's name the same
/// bits differently.
fn same_presses(a: &Spans, la: &Layout, b: &Spans, lb: &Layout) -> bool {
    let pads = |s: &Spans, l: &Layout| {
        let log = gp_evidence::InputLog::parse(&cs::log_of(s.0, &s.1, l.as_ref()).ok()?).ok()?;
        Some(log.frames.iter().map(|f| f.pads).collect::<Vec<_>>())
    };
    pads(a, la).is_some_and(|x| Some(x) == pads(b, lb))
}

/// A layout in words.
fn layout_words(l: &Layout) -> String {
    l.as_ref().map_or_else(
        || "NES buttons".to_owned(),
        |a| format!("the arcade set {}'s buttons ({})", a.system, a.columns),
    )
}

/// Whether a plan's clip is one the import makes: `played` or `scripted`,
/// its ID the prefix's.
fn owned(r: &Recipe, prefix: &str) -> bool {
    matches!(r.source.as_str(), "played" | "scripted") && r.id.starts_with(&format!("{prefix}."))
}

/// The session an owned clip's ID names: `walk` in `hop.walk.001`.
fn session_of<'a>(id: &'a str, prefix: &str) -> Option<&'a str> {
    id.strip_prefix(prefix)?
        .strip_prefix('.')?
        .rsplit_once('.')
        .map(|(s, _)| s)
}

/// A clip as the plan writes it.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct PlanClip {
    id: String,
    name: String,
    source: String,
    start: String,
    presses: String,
    frames: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    why: String,
}

/// The plan's clips after the import: each kept one by ID, the new or
/// changed ones' blocks, the files to write and the IDs added, changed and
/// removed.
struct Merged {
    /// The clip IDs in the plan's order after the import.
    order: Vec<String>,
    /// New and changed clips, to write.
    written: BTreeMap<String, PlanClip>,
    files: Vec<(String, String)>,
    added: Vec<String>,
    changed: Vec<String>,
    removed: Vec<String>,
    /// Clips the sessions would change that `--replace` doesn't name:
    /// kept as they are.
    held: Vec<Held>,
    /// Clips that keep the plan's arcade set though their session's log
    /// names another ([`in_plan_set`]): ID, the plan's set, the log's.
    other_set: Vec<(String, String, String)>,
    kept: usize,
    /// The plan's own clips no session gives, kept as they are.
    unsessioned: Vec<String>,
}

/// A clip already in the plan that the sessions would change, and how.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Held {
    id: String,
    name: String,
    /// Its own frames, in the plan and from the session.
    frames: [u64; 2],
    /// Frames from power-on to its start, in the plan and from the session
    /// (none when the plan's start presses can't be read).
    start: [Option<u64>; 2],
    /// Whether its own presses hold other buttons.
    presses_differ: bool,
    /// The layout its files would name, when it isn't the one they name
    /// (an arcade session's clip written with NES names, say).
    layout: Option<String>,
}

impl Held {
    fn new(r: &Recipe, old: Option<&(Spans, Spans, Layout)>, t: &Taken) -> Self {
        Held {
            id: r.id.clone(),
            name: r.name.clone(),
            frames: [r.frames, t.body.0],
            start: [old.map(|o| o.0.0), Some(t.lead.0)],
            presses_differ: old.is_none_or(|o| !same_presses(&o.1, &o.2, &t.body, &t.arcade)),
            layout: old
                .filter(|o| o.2 != t.arcade)
                .map(|_| layout_words(&t.arcade)),
        }
    }

    /// What would change, in words; `done` for a change being made.
    fn says_as(&self, done: bool) -> String {
        let (becomes, is, are) = if done {
            ("becomes", "is", "are")
        } else {
            ("would become", "would be", "would be")
        };
        let mut what = Vec::new();
        if self.frames[0] != self.frames[1] {
            what.push(format!(
                "its {} frames {becomes} {}",
                self.frames[0], self.frames[1]
            ));
        }
        match self.start {
            [Some(a), Some(b)] if a != b => what.push(format!(
                "its start, {a} frames from power-on, {becomes} {b}"
            )),
            [None, _] => what.push(format!("its start presses {are} written again")),
            _ => {}
        }
        if let Some(l) = &self.layout {
            what.push(format!("its presses files {are} written in {l}"));
        }
        if self.presses_differ {
            what.push(format!("its presses {are} other presses"));
        }
        if what.is_empty() {
            what.push(format!("its recipe {is} written again"));
        }
        let name = if self.name.is_empty() {
            String::new()
        } else {
            format!(" ({})", self.name)
        };
        format!("{}{name}: {}", self.id, what.join("; "))
    }

    fn says(&self) -> String {
        self.says_as(false)
    }
}

/// Whether `id` is named by one of the `--remove` patterns.
fn named(remove: &[String], id: &str) -> bool {
    remove.iter().any(|p| matches(p, id))
}

#[allow(clippy::too_many_arguments)]
fn merge(
    dir: &Path,
    old: &[Recipe],
    prefix: &str,
    why: &str,
    taken: &[Taken],
    remove: &[String],
    replace: &[String],
    only: &[String],
) -> Merged {
    let by_id: BTreeMap<&str, &Taken> = taken.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut m = Merged {
        order: Vec::new(),
        written: BTreeMap::new(),
        files: Vec::new(),
        added: Vec::new(),
        changed: Vec::new(),
        removed: Vec::new(),
        held: Vec::new(),
        other_set: Vec::new(),
        kept: 0,
        unsessioned: Vec::new(),
    };
    let clip = |t: &Taken, files: &mut Vec<(String, String)>| -> PlanClip {
        let key = cs::file_key(&t.id);
        let lead = format!("inputs/{key}.start.presses");
        // A clip's start and own presses name the same buttons: a script's
        // arcade line goes on both.
        let mut start = nes_presses(&t.lead);
        start.arcade.clone_from(&t.arcade);
        files.push((lead.clone(), cs::presses_text(&start)));
        let presses = format!("inputs/{key}.presses");
        let mut body = nes_presses(&t.body);
        body.arcade.clone_from(&t.arcade);
        files.push((presses.clone(), cs::presses_text(&body)));
        let note = if t.note.trim().is_empty() {
            t.session.as_str()
        } else {
            t.note.trim()
        };
        // A probe's clip is named and explained by its probe, not as a
        // person's recording of the session.
        let (name, why) = match &t.probe {
            Some(p) => (
                if note.starts_with(&format!("probe {p}")) {
                    note.to_owned()
                } else {
                    format!("probe {p}: {note}")
                },
                format!(
                    "made by gp mechanic probe {p} --save into the {} session",
                    t.session
                ),
            ),
            None => (
                format!("{} {:03}: {note}", t.session, t.n),
                why.replace("{session}", &t.session),
            ),
        };
        PlanClip {
            id: t.id.clone(),
            name: name.chars().take(160).collect(),
            source: t.source.into(),
            start: lead,
            presses,
            frames: t.body.0,
            why,
        }
    };
    let mut done = BTreeSet::new();
    for r in old {
        if named(remove, &r.id) {
            done.insert(r.id.clone());
            m.removed.push(r.id.clone());
            continue;
        }
        m.order.push(r.id.clone());
        // Another session's clip, when the import names its sessions, is
        // none of its business. A generated clip with a session clip's ID
        // (a probe's, or one relabelled generated by hand) is the import's
        // too, so it is kept or held, never added a second time.
        let mine =
            owned(r, prefix) || (r.source == "generated" && by_id.contains_key(r.id.as_str()));
        if !mine
            || (!only.is_empty()
                && !session_of(&r.id, prefix).is_some_and(|s| only.iter().any(|o| o == s)))
        {
            continue;
        }
        match by_id.get(r.id.as_str()) {
            None => m.unsessioned.push(r.id.clone()),
            Some(t) => {
                done.insert(r.id.clone());
                let was = recipe_inputs(dir, r);
                let other = in_plan_set(t, was.as_ref());
                if let Some(o) = &other {
                    m.other_set.push((
                        r.id.clone(),
                        o.arcade
                            .as_ref()
                            .map_or_else(String::new, |a| a.system.clone()),
                        t.arcade
                            .as_ref()
                            .map_or_else(String::new, |a| a.system.clone()),
                    ));
                }
                let t: &Taken = other.as_ref().unwrap_or(*t);
                if was == Some((t.lead.clone(), t.body.clone(), t.arcade.clone())) {
                    m.kept += 1;
                } else if !named(replace, &r.id) {
                    // A clip already in the plan changes only when the
                    // call names it: it stays as it is.
                    m.held.push(Held::new(r, was.as_ref(), t));
                } else {
                    let c = clip(t, &mut m.files);
                    m.written.insert(r.id.clone(), c);
                    m.changed.push(r.id.clone());
                }
            }
        }
    }
    // A new clip goes after the last one, so the file's other bytes stay
    // where they are.
    for t in taken {
        if done.contains(&t.id) || named(remove, &t.id) {
            continue;
        }
        let c = clip(t, &mut m.files);
        m.written.insert(t.id.clone(), c);
        m.order.push(t.id.clone());
        m.added.push(t.id.clone());
    }
    m
}

/// One `[[clip]]` block, with one newline at its end.
fn render(c: &PlanClip) -> Result<String> {
    #[derive(Serialize)]
    struct Clips<'a> {
        clip: [&'a PlanClip; 1],
    }
    let s = toml::to_string(&Clips { clip: [c] })?;
    Ok(format!("{}\n", s.trim_end()))
}

/// A clip's block with its recipe (source, start, presses and frames)
/// taken from `c`, every other line kept as it was: its name, why, level
/// and the rest stay. A key the block lacks goes after its last line. When
/// a recipe key's value spans lines, the block is written again from its
/// fields, the others as they were.
fn replace_recipe(block: &str, c: &PlanClip) -> Result<String> {
    #[derive(Deserialize, Serialize)]
    struct Clips {
        clip: Vec<toml::Table>,
    }
    let recipe: [(&str, toml::Value); 4] = [
        ("source", toml::Value::String(c.source.clone())),
        ("start", toml::Value::String(c.start.clone())),
        ("presses", toml::Value::String(c.presses.clone())),
        ("frames", toml::Value::Integer(i64::try_from(c.frames)?)),
    ];
    let old: Clips = toml::from_str(block)?;
    let mut want = old.clip.first().cloned().unwrap_or_default();
    for (k, v) in &recipe {
        want.insert((*k).to_owned(), v.clone());
    }
    let mut out = String::new();
    let mut seen = BTreeSet::new();
    for l in block.split_inclusive('\n') {
        let key = l
            .split_once('=')
            .map(|(k, _)| k.trim())
            .filter(|_| !l.trim_start().starts_with('#'));
        match key.and_then(|k| recipe.iter().find(|(n, _)| *n == k)) {
            Some((k, v)) => {
                out.push_str(&format!("{k} = {v}\n"));
                seen.insert(*k);
            }
            None => out.push_str(l),
        }
    }
    let missing: String = recipe
        .iter()
        .filter(|(k, _)| !seen.contains(k))
        .map(|(k, v)| format!("{k} = {v}\n"))
        .collect();
    if !missing.is_empty() {
        let body = out.trim_end_matches('\n').len();
        let tail = out[body..].to_owned();
        out.truncate(body);
        out.push('\n');
        out.push_str(&missing);
        out.push_str(tail.strip_prefix('\n').unwrap_or(&tail));
    }
    let same = toml::from_str::<Clips>(&out)
        .ok()
        .is_some_and(|n| n.clip.len() == 1 && n.clip[0] == want);
    if same {
        return Ok(out);
    }
    let s = toml::to_string(&Clips { clip: vec![want] })?;
    Ok(format!("{}\n", s.trim_end()))
}

/// `text`, a plan, with the import made in place: a changed clip's block
/// written again, a removed one's block gone, and new clips after the last
/// clip (or before the first changelog entry, or at the end). Every other
/// byte stays as it was.
fn edit_in_place(text: &str, m: &Merged) -> Result<String> {
    #[derive(Deserialize)]
    struct Clips {
        clip: Vec<toml::Table>,
    }
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let tabs = crate::plan::tables(&lines);
    let new: Vec<&PlanClip> = m.added.iter().filter_map(|id| m.written.get(id)).collect();
    // Where new clips go: after the last clip block, else before the first
    // changelog entry, else at the end.
    let insert_at = tabs
        .iter()
        .filter(|(n, _, _)| n == "clip")
        .map(|(_, _, e)| *e)
        .next_back()
        .or_else(|| {
            tabs.iter()
                .find(|(n, _, _)| n == "changelog")
                .map(|(_, s, _)| *s)
        });
    let mut added = String::new();
    for c in &new {
        added.push('\n');
        added.push_str(&render(c)?);
    }
    let (mut out, mut at) = (String::new(), 0);
    let push_added = |out: &mut String, before_table: bool| {
        if added.is_empty() {
            return;
        }
        if before_table {
            // Before the changelog: the clips, then a blank line.
            out.push_str(added.trim_start_matches('\n'));
            out.push('\n');
        } else {
            out.push_str(&added);
        }
    };
    let mut inserted = false;
    for (name, from, to) in &tabs {
        if insert_at == Some(*from) && !inserted && name != "clip" {
            out.extend(lines[at..*from].iter().copied());
            at = *from;
            push_added(&mut out, true);
            inserted = true;
        }
        out.extend(lines[at..*from].iter().copied());
        at = *to;
        let block: String = lines[*from..*to].concat();
        if name == "clip" {
            let old: Clips = toml::from_str(&block).with_context(|| format!("reading {block}"))?;
            let id = old
                .clip
                .first()
                .and_then(|t| t.get("id"))
                .and_then(toml::Value::as_str)
                .unwrap_or_default()
                .to_owned();
            if m.removed.contains(&id) {
                // A blank line beside it goes with it.
                if lines.get(at).is_some_and(|l| l.trim().is_empty()) {
                    at += 1;
                } else if out.ends_with("\n\n") {
                    out.pop();
                }
            } else if let Some(c) = m.written.get(&id).filter(|_| m.changed.contains(&id)) {
                out.push_str(&replace_recipe(&block, c)?);
            } else {
                out.push_str(&block);
            }
        } else {
            out.push_str(&block);
        }
        if insert_at == Some(*to) && !inserted && name == "clip" {
            push_added(&mut out, false);
            inserted = true;
        }
    }
    out.extend(lines[at..].iter().copied());
    if !inserted && !added.is_empty() {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&added);
    }
    Ok(out)
}

/// Whether the folder's state mapping reads and maps no field and no slot,
/// as `gp game new` writes it.
fn measures_nothing(dir: &Path) -> bool {
    fs::read_to_string(dir.join("mapping.toml"))
        .ok()
        .and_then(|t| gp_interp::mapping::Mapping::parse(&t).ok())
        .is_some_and(|m| m.fields.is_empty() && m.slots.is_none())
}

/// The game's folder: `--template`, else GAME in the games checkout.
fn game_dir(a: &Args<'_>) -> Result<PathBuf> {
    if let Some(t) = a.template {
        return Ok(t.to_owned());
    }
    let games = crate::roms_cmd::games_dir(None)
        .context("no games checkout found: give --template, or set GP_GAMES_DIR")?;
    crate::labels::game_folder(&games, a.game)
        .with_context(|| format!("no game {} in {}: give --template", a.game, games.display()))
}

pub(crate) fn run(a: &Args<'_>, paths: &Paths) -> Result<Outcome> {
    let game = a.game;
    if !crate::mechanic::name_ok(game) {
        bail!("a game name is lower-case letters, digits and dashes: {game}");
    }
    let dir = game_dir(a)?;
    if !dir.is_dir() {
        bail!("no corpus folder {}", dir.display());
    }
    let home = a.from.unwrap_or(&paths.home);
    let Some(plan) = crate::plan::load(&dir)? else {
        bail!(
            "{} has no corpus plan ({FILE} at format {}): gp corpus import writes a plan's clips",
            dir.display(),
            crate::plan::FORMAT
        );
    };
    let rules: ImportRules = match &plan.set.import {
        Some(v) => v
            .clone()
            .try_into()
            .with_context(|| format!("{}/{FILE}: [import]", dir.display()))?,
        None => ImportRules::default(),
    };
    let prefix = if rules.prefix.is_empty() {
        game.to_owned()
    } else {
        rules.prefix.clone()
    };
    let (mut taken, left) = take(home, game, &prefix, &rules, a.sessions)?;
    if let Some(s) = &rules.script {
        let arcade = s.check()?;
        taken = taken
            .into_iter()
            .map(|t| t.scripted(s, arcade.as_ref()))
            .collect();
    }
    let why = if rules.why.is_empty() {
        "a clip of the {session} mechanic session"
    } else {
        rules.why.as_str()
    };
    let m = merge(
        &dir,
        &plan.set.clips,
        &prefix,
        why,
        &taken,
        a.remove,
        a.replace,
        a.sessions,
    );
    let step = if !m.removed.is_empty() || !m.changed.is_empty() {
        "major"
    } else if !m.added.is_empty() {
        "minor"
    } else {
        "none"
    };
    let mut text: Vec<String> = Vec::new();
    for id in &m.added {
        text.push(format!("added    {id}"));
    }
    for id in &m.changed {
        text.push(format!(
            "changed  {id}  (its presses, start and frames, from the session; --replace)"
        ));
    }
    for h in &m.held {
        text.push(format!(
            "held     {}  (kept as it is; --replace {} would change it)",
            h.says(),
            h.id
        ));
    }
    if !m.other_set.is_empty() {
        let each: Vec<String> = m
            .other_set
            .iter()
            .map(|(id, plan, log)| format!("{id} ({plan}; its log {log})"))
            .collect();
        text.push(format!(
            "{} clip{} keep the plan's arcade set, though the session's log names the set loaded when it was saved: {}",
            m.other_set.len(),
            if m.other_set.len() == 1 { "" } else { "s" },
            each.join(", ")
        ));
    }
    let left_of = |id: &str| {
        left.iter().find(|l| {
            id.ends_with(&format!(".{}", l.what)) || id.split('.').nth(1) == Some(l.what.as_str())
        })
    };
    for id in &m.removed {
        let why = left_of(id).map_or("named by --remove", |l| l.why.as_str());
        text.push(format!("removed  {id}  ({why}; --remove)"));
    }
    // The plan's clips the sessions don't give stay. Those the import rules
    // leave out (a sealed run, an exclude) are named, since only --remove
    // takes them out.
    for id in &m.unsessioned {
        if let Some(l) = left_of(id) {
            text.push(format!(
                "kept     {id}  (the sessions leave it out: {}; --remove {id} removes it)",
                l.why
            ));
        }
    }
    text.push(format!(
        "{} clips from the sessions: {} as they were, {} added, {} changed, {} removed, {} held; {} kept with no session; {} left out. A {step} step.",
        taken.len(),
        m.kept,
        m.added.len(),
        m.changed.len(),
        m.removed.len(),
        m.held.len(),
        m.unsessioned.len(),
        left.len()
    ));
    // What this call changes or removes of the clips already in the
    // plan, in the shape gp_run's plan reads (`replaces`).
    let mut replaces: Vec<serde_json::Value> = Vec::new();
    for id in &m.changed {
        let h = plan
            .set
            .clips
            .iter()
            .find(|r| &r.id == id)
            .zip(taken.iter().find(|t| &t.id == id))
            .map(|(r, t)| {
                let was = recipe_inputs(&dir, r);
                let other = in_plan_set(t, was.as_ref());
                Held::new(r, was.as_ref(), other.as_ref().unwrap_or(t))
            });
        let says = h.map_or_else(
            || format!("{id}: its recipe is written again"),
            |h| h.says_as(true),
        );
        replaces.push(json!({"what": id, "says": format!("changes clip {says}")}));
    }
    for id in &m.removed {
        replaces
            .push(json!({"what": id, "says": format!("removes clip {id} and its presses files")}));
    }
    let mut v = json!({
        "game": game, "dir": dir, "from": home, "prefix": prefix,
        "added": m.added, "changed": m.changed, "removed": m.removed, "kept": m.kept,
        "held": m.held.iter().map(|h| json!({
            "id": h.id, "name": h.name, "frames": h.frames, "start": h.start,
            "presses_differ": h.presses_differ, "layout": h.layout, "says": h.says(),
        })).collect::<Vec<_>>(),
        "replaces": replaces,
        "other_set": m.other_set.iter().map(|(id, plan, log)| json!({
            "id": id, "plan": plan, "log": log,
        })).collect::<Vec<_>>(),
        "kept_without_session": m.unsessioned,
        "left_out": left.iter().map(|l| json!({"what": l.what, "why": l.why})).collect::<Vec<_>>(),
        "step": step, "written": false,
    });
    if a.write && step != "none" && measures_nothing(&dir) {
        bail!(
            "{}'s mapping.toml maps no field yet: a clip scored over nothing agrees on every frame, and the play check would hold every clip to that. Add the player's place first",
            dir.display()
        );
    }
    let held_words = (!m.held.is_empty()).then(|| {
        format!(
            "{} clip{} already in the plan {} kept as {} {}: an import changes a clip already in the plan only when --replace names it.",
            m.held.len(),
            if m.held.len() == 1 { "" } else { "s" },
            if m.held.len() == 1 { "is" } else { "are" },
            if m.held.len() == 1 { "it" } else { "they" },
            if m.held.len() == 1 { "is" } else { "are" },
        )
    });
    if !a.write {
        if step != "none" {
            text.push("Nothing written: --write writes the clips and records the version.".into());
        }
        text.extend(held_words);
        return Ok(Outcome::ok(v, text.join("\n")));
    }
    if step == "none" {
        text.push(match held_words {
            Some(w) => format!("Nothing written. {w}"),
            None => "The corpus has every clip of the sessions already.".into(),
        });
        return Ok(Outcome::ok(v, text.join("\n")));
    }
    text.extend(held_words);
    // The plan, edited in place, and the presses files.
    let file = dir.join(FILE);
    fs::create_dir_all(dir.join("inputs"))?;
    for (p, t) in &m.files {
        fs::write(dir.join(p), t)?;
    }
    // The presses files of removed clips go with them.
    for id in &m.removed {
        if let Some(r) = plan.set.clips.iter().find(|c| &c.id == id) {
            for p in [&r.start.presses_from_power_on, &r.presses_file]
                .into_iter()
                .flatten()
            {
                if !m.files.iter().any(|(q, _)| q == p) {
                    let _ = fs::remove_file(dir.join(p));
                }
            }
        }
    }
    let before = fs::read_to_string(&file)?;
    fs::write(&file, edit_in_place(&before, &m)?)?;
    v["written"] = json!(true);
    text.push(format!("Wrote {}.", file.display()));

    // The version: against the plan before the import when that was the
    // recorded version, else against the plan git has at HEAD.
    let known = (plan.hash == plan.manifest.corpus.hash).then_some(&plan.recipes);
    let says = a.says.map_or_else(
        || {
            let mut parts = Vec::new();
            for (n, w) in [
                (&m.added, "added"),
                (&m.changed, "changed"),
                (&m.removed, "removed"),
            ] {
                if !n.is_empty() {
                    parts.push(format!("{w} {}", n.join(", ")));
                }
            }
            format!(
                "gp corpus import from the mechanic sessions: {}.",
                parts.join("; ")
            )
        },
        str::to_owned,
    );
    let o = crate::corpus_score::plan_bump(&dir, true, Some(&says), a.date, known)?;
    text.push(o.text.clone());
    v["corpus"] = o.json;
    Ok(Outcome::ok(v, text.join("\n")))
}

/// Whether clip `id` matches `pattern`: the id itself, or a pattern with
/// `*` standing for any run of characters.
pub(crate) fn matches(pattern: &str, id: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return pattern == id;
    }
    let mut rest = id;
    for (i, p) in parts.iter().enumerate() {
        if i == 0 {
            let Some(r) = rest.strip_prefix(p) else {
                return false;
            };
            rest = r;
        } else if i == parts.len() - 1 {
            return rest.ends_with(p);
        } else {
            let Some(at) = rest.find(p) else {
                return false;
            };
            rest = &rest[at + p.len()..];
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_paths as paths;
    use gp_evidence::input_log::generate;

    /// A session clip from power-on (no stored path): `start` frames of
    /// nothing, then the spans.
    fn clip(home: &Path, session: &str, n: u64, start: u64, spans: &[&str], frames: u64) {
        let dir = home.join("mechanics/g").join(session);
        fs::create_dir_all(dir.join("clips")).unwrap();
        fs::write(
            dir.join("session.toml"),
            format!("game = \"g\"\nmechanic = \"{session}\"\nrom = \"ab\"\n"),
        )
        .unwrap();
        let shifted: Vec<String> = spans
            .iter()
            .map(|s| {
                let (b, r) = s.split_once('@').unwrap();
                let (x, y) = r.split_once('-').unwrap();
                let (x, y): (u64, u64) = (x.parse().unwrap(), y.parse().unwrap());
                format!("{b}@{}-{}", x + start, y + start)
            })
            .collect();
        let refs: Vec<&str> = shifted.iter().map(String::as_str).collect();
        let log = generate((start + frames) as usize, &refs).unwrap();
        fs::write(dir.join(format!("clips/{n:03}.log")), log.to_text()).unwrap();
        fs::write(
            dir.join(format!("clips/{n:03}.toml")),
            format!("by = \"player\"\nstart = {start}\nframes = {frames}\nnote = \"clip {n}\"\n"),
        )
        .unwrap();
    }

    fn args<'a>(dir: &'a Path, home: &'a Path, write: bool) -> Args<'a> {
        Args {
            game: "g",
            template: Some(dir),
            from: Some(home),
            write,
            says: None,
            date: Some("2026-11-02"),
            remove: &[],
            replace: &[],
            sessions: &[],
        }
    }

    const MAPPING: &str = "schema = 22\nmodel = \"m\"\nsource = \"s\"\nalign = \"polled\"\n[[field]]\npath = \"entities.player[0].x\"\nram = [0x86]\n";

    /// A plan with no clips, as `gp game new` writes it, an `[import]`
    /// table laid out by hand, a changelog and a comment.
    fn plan(dir: &Path, import: &str) -> String {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("mapping.toml"), MAPPING).unwrap();
        let empty = crate::plan::recipe_set_hash(&BTreeMap::new());
        let text = format!(
            "# The corpus plan.\n\n[corpus]\nformat = \"1.0.0\"\nname = \"g\"\nversion = \"1.0.0\"\nrecipes = \"{empty}\"\n\n\
             [target]\ngame = \"g\"\nrom = \"ab\"\n\n{import}\
             [[changelog]]\nversion = \"1.0.0\"\ndate = \"2026-11-01\"\nsays = \"First version: 0 clips.\"\n"
        );
        fs::write(dir.join(FILE), &text).unwrap();
        text
    }

    /// Sealed sessions, a sealed run filed under the game, rows out of
    /// scope and clips excluded by name stay out; the rest become recipes
    /// in inputs/, and the version is recorded on the same --write.
    #[test]
    fn sessions_become_recipes_and_sealed_and_out_of_scope_clips_stay_out() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let tpl = d.path().join("tpl");
        clip(&home, "walk", 1, 10, &["right@0-19"], 30);
        clip(&home, "walk", 2, 12, &["left@2-5", "a@6-8"], 20);
        clip(&home, "walk", 3, 40, &["right@0-99"], 100);
        clip(&home, "jump", 1, 5, &["a@0-9"], 15);
        clip(&home, "sealed-run", 1, 3, &["right@0-9"], 10);
        clip(&home, "title", 1, 0, &["start@0-0"], 5);
        clip(&home, "blind-farm", 1, 0, &["a@0-3"], 5);
        // walk 3 was sealed after it was handed off.
        let sealed = home.join("sealed/g");
        fs::create_dir_all(&sealed).unwrap();
        fs::copy(
            home.join("mechanics/g/walk/clips/003.log"),
            sealed.join("run-1.log"),
        )
        .unwrap();
        fs::write(
            home.join("mechanics/g/queue.json"),
            r#"[{"mechanic": "blind-farm", "status": "next", "scope": "out", "scope_why": "the blind farm"}]"#,
        )
        .unwrap();
        plan(
            &tpl,
            "[import]\nprefix = \"g\"\n\n[[import.exclude]]\nwhat = \"title\"\nwhy = \"title demos\"\n\n",
        );
        let p = paths(&home);
        let o = run(&args(&tpl, &home, false), &p).unwrap();
        assert_eq!(
            o.json["added"],
            json!(["g.jump.001", "g.walk.001", "g.walk.002"])
        );
        assert_eq!(o.json["step"], "minor");
        assert_eq!(o.json["written"], false);
        let left: Vec<(String, String)> = o.json["left_out"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| {
                (
                    l["what"].as_str().unwrap().into(),
                    l["why"].as_str().unwrap().into(),
                )
            })
            .collect();
        assert!(left.contains(&("sealed-run".into(), "a sealed run's session".into())));
        assert!(left.contains(&("title".into(), "title demos".into())));
        assert!(left.contains(&("walk.003".into(), "a sealed run's inputs".into())));
        assert!(
            left.iter()
                .any(|(w, y)| w == "blind-farm" && y.contains("the blind farm"))
        );
        assert!(!tpl.join("inputs").exists(), "a dry run writes nothing");

        let o = run(&args(&tpl, &home, true), &p).unwrap();
        assert_eq!(o.json["written"], true);
        assert_eq!(o.json["corpus"]["suggests"], "1.1.0");
        let after = fs::read_to_string(tpl.join(FILE)).unwrap();
        assert!(after.starts_with("# The corpus plan.\n"), "{after}");
        assert!(
            after.contains("[[import.exclude]]\nwhat = \"title\""),
            "{after}"
        );
        let loaded = crate::plan::load(&tpl).unwrap().unwrap();
        assert_eq!(loaded.hash, loaded.manifest.corpus.hash, "{after}");
        assert_eq!(loaded.manifest.corpus.version, "1.1.0");
        let w2 = loaded
            .set
            .clips
            .iter()
            .find(|c| c.id == "g.walk.002")
            .unwrap();
        assert_eq!(w2.frames, 20);
        assert_eq!(w2.start.frame, 12);
        assert_eq!(
            fs::read_to_string(tpl.join("inputs/g.walk.002.start.presses")).unwrap(),
            "gp-presses 0\nframes 12\n"
        );
        assert_eq!(
            fs::read_to_string(tpl.join("inputs/g.walk.002.presses")).unwrap(),
            "gp-presses 0\nframes 20\nleft@2-5\na@6-8\n"
        );
        // The clips go before the changelog, which gets the new entry.
        let clips_at = after.find("[[clip]]").unwrap();
        assert!(clips_at < after.find("[[changelog]]").unwrap(), "{after}");
        assert!(after.trim_end().ends_with("\"g.walk.002\"]"), "{after}");

        // Nothing new: nothing changes.
        let o = run(&args(&tpl, &home, true), &p).unwrap();
        assert_eq!(o.json["step"], "none");
        assert_eq!(o.json["kept"], 3);
        assert_eq!(fs::read_to_string(tpl.join(FILE)).unwrap(), after);

        // A new clip goes after the last one: a minor step.
        clip(&home, "jump", 2, 7, &["a@0-4"], 9);
        let o = run(&args(&tpl, &home, true), &p).unwrap();
        assert_eq!(o.json["added"], json!(["g.jump.002"]));
        assert_eq!(o.json["corpus"]["suggests"], "1.2.0");
        let ids: Vec<String> = crate::plan::load(&tpl)
            .unwrap()
            .unwrap()
            .set
            .clips
            .iter()
            .map(|c| c.id.clone())
            .collect();
        assert_eq!(
            ids,
            ["g.jump.001", "g.walk.001", "g.walk.002", "g.jump.002"]
        );

        // A changed clip is a major step; --remove takes a clip and its
        // files out.
        clip(&home, "walk", 1, 10, &["right@0-25"], 30);
        let remove = ["g.jump.*".to_owned()];
        let replace = ["g.walk.001".to_owned()];
        let o = run(
            &Args {
                remove: &remove,
                replace: &replace,
                ..args(&tpl, &home, true)
            },
            &p,
        )
        .unwrap();
        assert_eq!(o.json["changed"], json!(["g.walk.001"]));
        assert_eq!(o.json["removed"], json!(["g.jump.001", "g.jump.002"]));
        assert_eq!(o.json["corpus"]["suggests"], "2.0.0");
        assert!(!tpl.join("inputs/g.jump.001.start.presses").exists());
        let loaded = crate::plan::load(&tpl).unwrap().unwrap();
        assert_eq!(loaded.hash, loaded.manifest.corpus.hash);
        assert_eq!(loaded.set.clips.len(), 2);
        let m = fs::read_to_string(tpl.join(FILE)).unwrap();
        assert!(
            m.contains("removed = [\"g.jump.001\", \"g.jump.002\"]"),
            "{m}"
        );
    }

    /// The row import-says-who-made-a-clip (2026-11-27): a clip
    /// `gp mechanic probe --save` saved is the probe's, not a person's. Its
    /// `.toml` says so (`by = "agent"` and `probe = "ID"`, the probe's
    /// block), and the import carries that into the plan as source
    /// `generated` with the probe's name in its why; a clip recorded on the
    /// page (`by = "player"`) stays `played` with the plan's why. A second
    /// import keeps both as they are, and so does one after a played clip
    /// was relabelled generated by hand in the plan.
    #[test]
    fn a_probes_clip_is_imported_as_generated_and_a_played_clip_as_played() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let tpl = d.path().join("tpl");
        clip(&home, "tunnel", 1, 10, &["right@0-19"], 30);
        clip(&home, "tunnel", 2, 12, &["a@2-5"], 20);
        // Clip 2 as probe --save writes it.
        fs::write(
            home.join("mechanics/g/tunnel/clips/002.toml"),
            "by = \"agent\"\nprobe = \"tunnel-cells\"\nstart = 12\nframes = 20\nnote = \"probe tunnel-cells: a=3 the mug in the tunnel\"\n",
        )
        .unwrap();
        plan(&tpl, "[import]\nprefix = \"g\"\n\n");
        let p = paths(&home);
        let o = run(&args(&tpl, &home, true), &p).unwrap();
        assert_eq!(o.json["added"], json!(["g.tunnel.001", "g.tunnel.002"]));
        let loaded = crate::plan::load(&tpl).unwrap().unwrap();
        assert_eq!(loaded.hash, loaded.manifest.corpus.hash);
        let by_id = |id: &str| {
            loaded
                .set
                .clips
                .iter()
                .find(|c| c.id == id)
                .unwrap()
                .clone()
        };
        let played = by_id("g.tunnel.001");
        assert_eq!(played.source, "played", "{played:?}");
        assert!(!played.why.contains("probe"), "{played:?}");
        let probed = by_id("g.tunnel.002");
        assert_eq!(probed.source, "generated", "{probed:?}");
        assert!(probed.why.contains("tunnel-cells"), "{probed:?}");
        assert!(probed.why.contains("probe"), "{probed:?}");
        assert!(probed.name.starts_with("probe tunnel-cells"), "{probed:?}");
        let after = fs::read_to_string(tpl.join(FILE)).unwrap();
        let o = run(&args(&tpl, &home, true), &p).unwrap();
        assert_eq!(o.json["step"], "none", "{}", o.json);
        assert_eq!(o.json["kept"], 2, "{}", o.json);
        assert_eq!(fs::read_to_string(tpl.join(FILE)).unwrap(), after);
        // Clip 1 relabelled generated in the plan; its session still says
        // a person played it.
        let relabelled = after.replacen("source = \"played\"", "source = \"generated\"", 1);
        assert_ne!(relabelled, after);
        fs::write(tpl.join(FILE), &relabelled).unwrap();
        let o = run(&args(&tpl, &home, true), &p).unwrap();
        assert_eq!(o.json["step"], "none", "{}", o.json);
        assert_eq!(o.json["kept"], 2, "{}", o.json);
        assert_eq!(fs::read_to_string(tpl.join(FILE)).unwrap(), relabelled);
    }

    /// With `[import.script]`, two people who pressed differently on a row
    /// get the same scored presses: each keeps their own start, and the
    /// clip's presses are the recipe's, with the arcade line it names.
    #[test]
    fn a_script_gives_two_people_the_same_presses() {
        let d = tempfile::tempdir().unwrap();
        let script = "[import]\nprefix = \"g\"\n\n[import.script]\nseed = 7\nframes = 120\n\
                      buttons = [\"left\", \"right\", \"tap\"]\nhold = [2, 10]\ngap = [0, 5]\n\
                      arcade = \"rooftop CSRLDUT\"\n\n";
        let mut presses = Vec::new();
        for (who, start, spans) in [("a", 10, ["right@0-19"]), ("b", 14, ["left@3-9"])] {
            let home = d.path().join(who).join("home");
            let tpl = d.path().join(who).join("tpl");
            clip(&home, "pour", 1, start, &spans, 30);
            plan(&tpl, script);
            let o = run(&args(&tpl, &home, true), &paths(&home)).unwrap();
            assert_eq!(o.json["added"], json!(["g.pour.001"]), "{}", o.text);
            let loaded = crate::plan::load(&tpl).unwrap().unwrap();
            let c = &loaded.set.clips[0];
            assert_eq!(c.source, "scripted");
            assert_eq!(c.frames, 120);
            assert_eq!(c.start.frame, start);
            presses.push(fs::read_to_string(tpl.join("inputs/g.pour.001.presses")).unwrap());
            // Again: nothing changes.
            let o = run(&args(&tpl, &home, true), &paths(&home)).unwrap();
            assert_eq!(o.json["step"], "none");
        }
        assert_eq!(presses[0], presses[1]);
        let p = cs::parse_presses(&presses[0]).unwrap();
        assert_eq!(p.frames, 120);
        assert_eq!(p.arcade.unwrap().system, "rooftop");
        assert!(p.spans.len() > 5, "{presses:?}");
        let named = |s: &String| ["left@", "right@", "tap@"].iter().any(|b| s.starts_with(b));
        assert!(p.spans.iter().all(named), "{presses:?}");

        // A button the controls don't have is refused.
        let home = d.path().join("a/home");
        let tpl = d.path().join("c");
        plan(&tpl, &script.replace("\"tap\"", "\"jump\""));
        let Err(e) = run(&args(&tpl, &home, false), &paths(&home)) else {
            panic!("a button the controls don't have was taken");
        };
        assert!(format!("{e:#}").contains("`jump`"), "{e:#}");
    }

    /// A clip of an arcade session is written in its set's buttons with the
    /// `arcade` line on both files, so the page's arcade player takes it; a
    /// clip an older import wrote with NES names is held, saying so, and
    /// --replace writes it again with the same buttons held on every frame.
    #[test]
    fn an_arcade_sessions_clip_keeps_its_set_and_buttons() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let tpl = d.path().join("tpl");
        let dir = home.join("mechanics/g/clear");
        fs::create_dir_all(dir.join("clips")).unwrap();
        fs::write(
            dir.join("session.toml"),
            "game = \"g\"\nmechanic = \"clear\"\nrom = \"ab\"\n",
        )
        .unwrap();
        // Coin, start, then tap and up held together, from frame 20.
        fs::write(
            dir.join("clips/001.log"),
            "gp-arcade-input 0\nsystem madeupa\ncolumns CSRLDUT\n4 .......\n3 C......\n5 .......\n2 .S.....\n6 .......\n4 .....UT\n6 .......\n",
        )
        .unwrap();
        fs::write(
            dir.join("clips/001.toml"),
            "by = \"player\"\nstart = 20\nframes = 10\nnote = \"the end\"\n",
        )
        .unwrap();
        plan(&tpl, "");
        let p = paths(&home);
        let o = run(&args(&tpl, &home, true), &p).unwrap();
        assert_eq!(o.json["added"], json!(["g.clear.001"]), "{}", o.text);
        let start = fs::read_to_string(tpl.join("inputs/g.clear.001.start.presses")).unwrap();
        let own = fs::read_to_string(tpl.join("inputs/g.clear.001.presses")).unwrap();
        assert_eq!(
            start,
            "gp-presses 0\nframes 20\narcade madeupa CSRLDUT\ncoin@4-6\nstart1@12-13\n"
        );
        assert_eq!(
            own,
            "gp-presses 0\nframes 10\narcade madeupa CSRLDUT\nup+tap@0-3\n"
        );
        // The page plays it: the log the corpus gives is an arcade log of
        // the set.
        let loaded = crate::plan::load(&tpl).unwrap().unwrap();
        let (log, at) = cs::recipe_log(&tpl, &loaded.set.clips[0]).unwrap().unwrap();
        assert_eq!(at, 20);
        assert_eq!(log.arcade.as_ref().unwrap().system, "madeupa");
        assert_eq!(log.frames[20].pads[0], 0b110_0000);

        // An older import's files: NES names for the same bits, no line.
        fs::write(
            tpl.join("inputs/g.clear.001.start.presses"),
            "gp-presses 0\nframes 20\na@4-6\nb@12-13\n",
        )
        .unwrap();
        fs::write(
            tpl.join("inputs/g.clear.001.presses"),
            "gp-presses 0\nframes 10\nleft+down@0-3\n",
        )
        .unwrap();
        let o = run(&args(&tpl, &home, false), &p).unwrap();
        let held = &o.json["held"][0];
        assert_eq!(held["id"], "g.clear.001", "{}", o.text);
        assert_eq!(held["presses_differ"], false, "{held}");
        assert!(
            held["says"]
                .as_str()
                .unwrap()
                .contains("would be written in the arcade set madeupa's buttons (CSRLDUT)"),
            "{held}"
        );
        let replace = ["g.clear.*".to_owned()];
        let o = run(
            &Args {
                replace: &replace,
                ..args(&tpl, &home, true)
            },
            &p,
        )
        .unwrap();
        assert_eq!(o.json["changed"], json!(["g.clear.001"]), "{}", o.text);
        assert_eq!(
            fs::read_to_string(tpl.join("inputs/g.clear.001.start.presses")).unwrap(),
            start
        );
        assert_eq!(
            fs::read_to_string(tpl.join("inputs/g.clear.001.presses")).unwrap(),
            own
        );
    }

    /// A session made on one set whose clip was saved with another loaded
    /// (the page's picker, an older triage) gives a log naming that other
    /// set. A clip the plan already has on its own set keeps it: a plain
    /// import keeps the clip as it is, not held, and names the log's set;
    /// --replace writes the session's new presses on the plan's set. A log
    /// on a set with other button columns is held, saying so.
    #[test]
    fn a_clip_saved_on_another_set_keeps_the_plans_set() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let tpl = d.path().join("tpl");
        let dir = home.join("mechanics/g/clear");
        fs::create_dir_all(dir.join("clips")).unwrap();
        // The session was made on the scored set, ab.
        fs::write(
            dir.join("session.toml"),
            "game = \"g\"\nmechanic = \"clear\"\nrom = \"ab\"\n",
        )
        .unwrap();
        let log = |system: &str, columns: &str, last: &str| {
            fs::write(
                dir.join("clips/001.log"),
                format!(
                    "gp-arcade-input 0\nsystem {system}\ncolumns {columns}\n4 .......\n3 C......\n13 .......\n{last}\n6 .......\n"
                ),
            )
            .unwrap();
        };
        fs::write(
            dir.join("clips/001.toml"),
            "by = \"tools\"\nstart = 20\nframes = 10\nnote = \"the end\"\n",
        )
        .unwrap();
        // First imported while the log said madeupa: the plan's set.
        log("madeupa", "CSRLDUT", "4 .....UT");
        plan(&tpl, "");
        let p = paths(&home);
        let o = run(&args(&tpl, &home, true), &p).unwrap();
        assert_eq!(o.json["added"], json!(["g.clear.001"]), "{}", o.text);
        let own = fs::read_to_string(tpl.join("inputs/g.clear.001.presses")).unwrap();
        assert_eq!(
            own,
            "gp-presses 0\nframes 10\narcade madeupa CSRLDUT\nup+tap@0-3\n"
        );

        // The clip's log now names madeupb, the set loaded when it was
        // saved: the plan's madeupa stays, and nothing is held.
        log("madeupb", "CSRLDUT", "4 .....UT");
        let o = run(&args(&tpl, &home, false), &p).unwrap();
        assert_eq!(o.json["held"], json!([]), "{}", o.text);
        assert_eq!(o.json["kept"], 1, "{}", o.text);
        assert_eq!(
            o.json["other_set"],
            json!([{"id": "g.clear.001", "plan": "madeupa", "log": "madeupb"}])
        );
        assert!(
            o.text.contains("g.clear.001 (madeupa; its log madeupb)"),
            "{}",
            o.text
        );

        // New presses from the session, replaced: still on madeupa.
        log("madeupb", "CSRLDUT", "4 ......T");
        let replace = ["g.clear.001".to_owned()];
        let o = run(
            &Args {
                replace: &replace,
                ..args(&tpl, &home, true)
            },
            &p,
        )
        .unwrap();
        assert_eq!(o.json["changed"], json!(["g.clear.001"]), "{}", o.text);
        let says = o.json["replaces"][0]["says"].as_str().unwrap();
        assert!(!says.contains("written in"), "{says}");
        assert_eq!(
            fs::read_to_string(tpl.join("inputs/g.clear.001.presses")).unwrap(),
            "gp-presses 0\nframes 10\narcade madeupa CSRLDUT\ntap@0-3\n"
        );
        assert!(
            fs::read_to_string(tpl.join("inputs/g.clear.001.start.presses"))
                .unwrap()
                .contains("arcade madeupa CSRLDUT\n")
        );

        // A set with other button columns is another board: held.
        log("madeupc", "CSRLDTU", "4 .....T.");
        let o = run(&args(&tpl, &home, false), &p).unwrap();
        assert_eq!(o.json["other_set"], json!([]), "{}", o.text);
        let held = &o.json["held"][0];
        assert_eq!(held["id"], "g.clear.001", "{}", o.text);
        assert!(
            held["says"]
                .as_str()
                .unwrap()
                .contains("would be written in the arcade set madeupc's buttons (CSRLDTU)"),
            "{held}"
        );
    }

    /// Clips whose sessions aren't in the home are kept, and an import of
    /// one session leaves the others' clips alone.
    #[test]
    fn clips_without_a_session_are_kept_unless_named() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let tpl = d.path().join("tpl");
        clip(&home, "walk", 1, 10, &["right@0-19"], 30);
        clip(&home, "jump", 1, 5, &["a@0-9"], 15);
        plan(&tpl, "");
        let p = paths(&home);
        let only = ["walk".to_owned()];
        let o = run(
            &Args {
                sessions: &only,
                ..args(&tpl, &home, true)
            },
            &p,
        )
        .unwrap();
        assert_eq!(o.json["added"], json!(["g.walk.001"]));
        // The walk session goes from the home: its clip stays.
        let moved = d.path().join("walk-elsewhere");
        fs::rename(home.join("mechanics/g/walk"), &moved).unwrap();
        let o = run(&args(&tpl, &home, true), &p).unwrap();
        assert_eq!(o.json["added"], json!(["g.jump.001"]));
        assert_eq!(o.json["kept_without_session"], json!(["g.walk.001"]));
        assert_eq!(o.json["removed"], json!([]));
    }

    /// A clip already in the plan, curated by hand (its name, why and
    /// level), that a session of the same ID would make shorter is held:
    /// a dry run says what would change, --write adds the new clips and
    /// leaves it byte for byte, and only --replace changes it, keeping its
    /// name, why and level.
    #[test]
    fn a_clip_already_in_the_plan_changes_only_when_replace_names_it() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let tpl = d.path().join("tpl");
        clip(&home, "walk", 1, 10, &["right@0-39"], 40);
        plan(&tpl, "");
        let p = paths(&home);
        run(&args(&tpl, &home, true), &p).unwrap();
        // The clip is curated by hand: a name, a why and a level of its own.
        let file = tpl.join(FILE);
        let t = fs::read_to_string(&file).unwrap();
        let t = t.replacen(
            "name = \"walk 001: clip 1\"",
            "name = \"The whole walk\"\nlevel = \"meadow\"",
            1,
        );
        let t = t.replacen(
            "why = \"a clip of the walk mechanic session\"",
            "why = \"the walk to the end of the meadow\"",
            1,
        );
        fs::write(&file, &t).unwrap();
        let rec = crate::plan::load(&tpl).unwrap().unwrap();
        crate::corpus_score::plan_bump(
            &tpl,
            true,
            Some("curated"),
            Some("2026-11-03"),
            Some(&rec.recipes),
        )
        .unwrap();
        let curated = fs::read_to_string(&file).unwrap();
        let presses = fs::read_to_string(tpl.join("inputs/g.walk.001.presses")).unwrap();

        // The session's clip of the same ID is now shorter, and there is a
        // new one.
        clip(&home, "walk", 1, 10, &["right@0-19"], 20);
        clip(&home, "walk", 2, 3, &["a@0-4"], 9);
        let o = run(&args(&tpl, &home, false), &p).unwrap();
        assert_eq!(o.json["added"], json!(["g.walk.002"]));
        assert_eq!(o.json["changed"], json!([]));
        assert_eq!(o.json["replaces"], json!([]));
        let held = &o.json["held"][0];
        assert_eq!(held["id"], "g.walk.001");
        assert_eq!(held["frames"], json!([40, 20]));
        let says = held["says"].as_str().unwrap();
        assert!(
            says.contains("The whole walk") && says.contains("40 frames would become 20"),
            "{says}"
        );
        assert!(o.text.contains("held     g.walk.001"), "{}", o.text);

        // --write adds the new clip and leaves the curated one alone.
        let o = run(&args(&tpl, &home, true), &p).unwrap();
        assert_eq!(o.json["added"], json!(["g.walk.002"]));
        assert_eq!(o.json["changed"], json!([]));
        assert_eq!(
            o.json["corpus"]["suggests"], "1.2.0",
            "a minor step: {}",
            o.json
        );
        let after = fs::read_to_string(&file).unwrap();
        let block = |t: &str| {
            let at = t.find("id = \"g.walk.001\"").unwrap();
            t[at..at + t[at..].find("\n\n").unwrap()].to_owned()
        };
        assert_eq!(block(&after), block(&curated));
        assert_eq!(
            fs::read_to_string(tpl.join("inputs/g.walk.001.presses")).unwrap(),
            presses
        );
        // With nothing new, the held clip still writes nothing.
        let o = run(&args(&tpl, &home, true), &p).unwrap();
        assert_eq!(o.json["written"], false);
        assert!(
            o.text
                .contains("Nothing written. 1 clip already in the plan is kept"),
            "{}",
            o.text
        );
        assert_eq!(fs::read_to_string(&file).unwrap(), after);

        // --replace changes it: the session's presses and frames, its own
        // name, why and level kept.
        let replace = ["g.walk.*".to_owned()];
        let o = run(
            &Args {
                replace: &replace,
                ..args(&tpl, &home, false)
            },
            &p,
        )
        .unwrap();
        assert_eq!(o.json["changed"], json!(["g.walk.001"]));
        let r = o.json["replaces"][0]["says"].as_str().unwrap();
        assert!(
            r.starts_with("changes clip g.walk.001 (The whole walk): its 40 frames becomes 20"),
            "{r}"
        );
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            after,
            "a dry run writes nothing"
        );
        let o = run(
            &Args {
                replace: &replace,
                ..args(&tpl, &home, true)
            },
            &p,
        )
        .unwrap();
        assert_eq!(o.json["changed"], json!(["g.walk.001"]));
        let loaded = crate::plan::load(&tpl).unwrap().unwrap();
        assert_eq!(loaded.hash, loaded.manifest.corpus.hash);
        let w = loaded
            .set
            .clips
            .iter()
            .find(|c| c.id == "g.walk.001")
            .unwrap();
        assert_eq!(w.frames, 20);
        assert_eq!(w.name, "The whole walk");
        assert_eq!(w.why, "the walk to the end of the meadow");
        let replaced = fs::read_to_string(&file).unwrap();
        assert!(
            block(&replaced).contains("level = \"meadow\""),
            "{replaced}"
        );
    }

    #[test]
    fn a_replaced_block_keeps_its_lines_and_takes_the_recipe() {
        let c = PlanClip {
            id: "g.a.001".into(),
            name: "a 001: x".into(),
            source: "played".into(),
            start: "inputs/g.a.001.start.presses".into(),
            presses: "inputs/g.a.001.presses".into(),
            frames: 12,
            why: "w".into(),
        };
        let block =
            "[[clip]]\nid = \"g.a.001\"\nname = \"Mine\"\n# a note\nframes = 99\nlevel = \"x\"\n";
        let out = replace_recipe(block, &c).unwrap();
        assert!(out.starts_with("[[clip]]\nid = \"g.a.001\"\nname = \"Mine\"\n# a note\nframes = 12\nlevel = \"x\"\n"), "{out}");
        assert!(
            out.contains("start = \"inputs/g.a.001.start.presses\"\n"),
            "{out}"
        );
        // A value over several lines: the block is written from its fields.
        let block = "[[clip]]\nid = \"g.a.001\"\nname = \"Mine\"\npresses = [\n  \"a@0-1\",\n]\nframes = 99\n";
        let out = replace_recipe(block, &c).unwrap();
        let t: toml::Table = toml::from_str(&out).unwrap();
        let clip = &t["clip"].as_array().unwrap()[0];
        assert_eq!(clip["presses"].as_str(), Some("inputs/g.a.001.presses"));
        assert_eq!(clip["name"].as_str(), Some("Mine"));
        assert_eq!(clip["frames"].as_integer(), Some(12));
    }

    #[test]
    fn an_older_clip_set_is_refused_and_a_mapping_with_no_field_measures_nothing() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        clip(&home, "walk", 1, 10, &["right@0-19"], 30);
        let tpl = d.path().join("tpl");
        fs::create_dir_all(&tpl).unwrap();
        let e = run(&args(&tpl, &home, false), &paths(&home)).err().unwrap();
        assert!(e.to_string().contains("no corpus plan"), "{e}");
        assert!(!measures_nothing(&tpl), "no mapping at all");
        let head = "schema = 22\nmodel = \"m\"\nsource = \"s\"\nalign = \"polled\"\n";
        fs::write(tpl.join("mapping.toml"), format!("{head}field = []\n")).unwrap();
        assert!(measures_nothing(&tpl));
    }
}
