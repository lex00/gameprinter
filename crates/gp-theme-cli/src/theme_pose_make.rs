//! `gp theme pose make`: every pose of one new character of a theme, each
//! one paid call (docs/theme-kit.md, "A new character's poses").
//!
//! The rule. Every pose sends the original and its outline (`@orig`,
//! `@outline`) and nothing else: the original and its silhouette do the
//! work, and the character's words (his layer) keep his poses one
//! character. A reference picture goes only where a pose needs one, when
//! the owner asks: `--look CELL` then sends that pose's picture as
//! `@look` with every pose of the spec. It is never the default and
//! nothing here suggests it (the owner, 2026-12-03 and 2026-12-04:
//! "references are only when required, otherwise we let the model do the
//! work"). Nothing is approved here.
//!
//! The colour bank. A character whose sprite codes the board shows in
//! several colour banks shares them with other things, and a plain fit
//! of his pose would replace every bank's picture (GitHub issue 137).
//! `--bank K` says the bank the game draws him in and is kept on his
//! layer. The plan's line for each pose names the bank
//! [`editor::pose_bank_for`] decides, the same function APPROVE asks,
//! and a pose with no bank to go under stops the run before it pays.
//!
//! What it does, in order:
//!
//! 1. It plans in memory. For each cell of the spec it makes the record
//!    the pose editor's `CELL/own` would write ([`layers::with_own`]),
//!    the references `CELL/refs` would leave
//!    ([`editor::pose_sent_set`]) and the prompt the call would send
//!    ([`layers::compose`]). A dry run stops here and has written nothing.
//! 2. It refuses the whole run when any cell is approved, is being made,
//!    names a reference it does not send, has a prompt over the model's
//!    limit, or would send other references than the rule's.
//! 3. It writes, through the functions the editor's routes call: the
//!    character's layers ([`layers::save`]), each pose's own parts
//!    ([`layers::set_own`]) and its references
//!    ([`editor::pose_refs_change`]).
//! 4. It reads each pose back from the running gp serve and holds the
//!    reply against the plan.
//! 5. It asks that gp serve to GENERATE each pose, four at a time.
//!
//! The whole character in one run (`--look-first CELL`, GitHub issue
//! 225). The run is two of the above, one after the other:
//!
//! - CELL alone, with no look. A character's kept look goes first, and
//!   with `--redo` so do his look features and each look other poses'
//!   own references take from CELL, which would refuse the call (the
//!   look anchor's rule, GitHub issue 106).
//! - CELL's new picture becomes its pick and the character's kept look,
//!   with the hint sheet's form `figure` where he says none.
//! - Every other pose of the spec, each with CELL's picture as `@look`.
//!
//! `--first-only` stops after the second step and `--rest-only` does the
//! third alone, so the owner can look at the first pose before the rest
//! are paid for.
//!
//! What a pose kept from older work, in a `--look-first` run. Its own
//! references beyond the rule's (a face picture, its own picture, other
//! poses' originals, the run's pictures) refuse the run, and with
//! `--redo` the run takes them off, each named in the plan. Its own
//! wording of a shared part (its record's `replace`) stays and is named
//! in the plan, since it is sent with the pose, and `--drop-replaced`
//! takes it off so the theme's layers say that part.
//!
//! The hint sheet's form, pose by pose. Where the theme sends a hint
//! sheet as `@look` (`look_sheet`), a pose's form is what its spec says
//! (`"hint"`), else `colours` for a pose whose figure is small in a wide
//! frame ([`pose::small_in_wide`]: two parts or more and wider than
//! tall), else the character's and the theme's. A form the pose has for
//! itself is kept in its own references (`"hint"`), so the editor's
//! GENERATE sends the same sheet later.
//!
//! The description in a `--look-first` run. `--describe` is not saved as
//! the character's description, which ends empty: the hint sheet carries
//! who he is. Its words go only to the poses that have no figure to go
//! by, the first pose and each pose whose hint is `colours`, as that
//! pose's own wording of the character part (its record's `replace`).
//!
//! Why gp serve makes the calls. The editor's GENERATE keeps the poses
//! being made in a table in gp serve's own process, and gp theme generate
//! locks the run folder by process id. A call made in this process would
//! show in the editor as a GENERATE that died, and the two processes
//! would refuse each other's calls on the lock. So step 5 goes over gp
//! serve's HTTP API, the same route the editor's button posts to, and
//! the command fails before it writes when no gp serve runs for the home.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use gp_evidence::Paths;
use gp_mcp::{layers, pose};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_pose_editor as editor;
use crate::theme_runway as rw;

/// How many poses are being made at a time, as the page's remake has it.
pub const AT_ONCE: usize = 4;

/// One cell of the spec: the pose's own parts of its prompt.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CellSpec {
    /// The pose sentence.
    pub pose: String,
    /// The pose's own additions, sent last.
    #[serde(default)]
    pub extra: String,
    /// The thing in the pose the game draws itself, by its name.
    #[serde(default)]
    pub game_draws: String,
    /// Shared parts the pose leaves out.
    #[serde(default)]
    pub off: Vec<String>,
    /// The pose's scene, where the theme keeps several.
    #[serde(default)]
    pub scene: Option<String>,
    /// The form of the hint sheet the pose's `@look` is: `figure`, `head`
    /// or `colours`. With none, `colours` for a figure small in a wide
    /// frame, else the character's.
    #[serde(default)]
    pub hint: Option<String>,
}

/// The spec file's cells, in the order of their names. The file is JSON,
/// one object: `{"CELL": {"pose": "...", "extra": "...", "game_draws":
/// "...", "off": ["..."], "scene": "...", "hint": "..."}}`. Only `pose` is
/// required. A field left out is empty, so the spec is the whole of the
/// pose's own parts.
pub fn spec_of(text: &str) -> Result<BTreeMap<String, CellSpec>> {
    let spec: BTreeMap<String, CellSpec> = serde_json::from_str(text).map_err(|e| {
        anyhow!(
            "the spec is JSON, one object of cells, {{\"CELL\": {{\"pose\": \"...\", \"extra\": \"...\", \"game_draws\": \"...\", \"off\": [\"...\"]}}}}: {e}"
        )
    })?;
    if spec.is_empty() {
        bail!("the spec names no cell");
    }
    for (cell, s) in &spec {
        if cell.is_empty() || pose::safe(cell) != *cell {
            bail!("{cell:?} is no cell's name");
        }
        if let Some(h) = s.hint.as_deref().filter(|h| !pose::HINT_FORMS.contains(h)) {
            bail!(
                "{cell}: {h:?} is no hint sheet's form: one is {}",
                pose::HINT_FORMS.join(", ")
            );
        }
    }
    Ok(spec)
}

/// A call of the command.
#[derive(Clone, Copy)]
pub struct Make<'a> {
    pub game: &'a str,
    pub theme: &'a str,
    pub character: &'a str,
    pub describe: Option<&'a str>,
    pub spec: &'a BTreeMap<String, CellSpec>,
    /// What the look sentence names of the character.
    pub look_features: Option<&'a str>,
    pub look: Option<&'a str>,
    pub scene: Option<&'a str>,
    /// The colour bank the game draws the character in, kept on his
    /// layer.
    pub bank: Option<u8>,
    /// The ground his poses are sent and drawn on, kept on his layer
    /// (`layers::GROUNDS`).
    pub ground: Option<&'a str>,
    /// Make approved poses of the spec again: each is opened as the
    /// editor's UNLOCK opens it (its history and the theme's picture stay
    /// until another is approved). The owner's word only.
    pub redo: bool,
    /// The theme folder APPROVE fits the poses into, when the screen
    /// offers the theme; else the theme the run names.
    pub copy: Option<&'a Path>,
    /// The colour banks the board shows each sprite picture in.
    pub board: Option<&'a BTreeMap<String, BTreeSet<u8>>>,
    /// The whole character in one run: this cell first, kept as his
    /// look, then the others with it as `@look`.
    pub look_first: Option<&'a str>,
    /// How much of a `look_first` run is made.
    pub stage: Stage,
    /// Which step of a `look_first` run this call plans; [`run_first`]
    /// sets it.
    pub phase: Phase,
    /// In a `look_first` run: take off each pose's own wording of a
    /// shared part (its record's `replace`), so the theme's layers say it.
    pub drop_replaced: bool,
    /// The actor the poses are made for (`--actor`; GitHub issue 169): a
    /// cell that draws a sprite the actor does not is a problem, so a pose
    /// made for an actor can't land in another actor's bank.
    pub actor: Option<&'a gp_theme_records::actor::Actor>,
    /// Every actor of the theme, to name whose a sprite is.
    pub actors: &'a [gp_theme_records::actor::Actor],
}

/// The problems of making the cells of `spec` for `actor`: each cell whose
/// picture draws a sprite that is not the actor's.
pub fn actor_problems(
    run: &Path,
    spec: &BTreeMap<String, CellSpec>,
    actor: &gp_theme_records::actor::Actor,
    all: &[gp_theme_records::actor::Actor],
) -> Vec<String> {
    let mut out = Vec::new();
    for cell in spec.keys() {
        let draws = std::fs::read_to_string(pose::record_path(run, cell))
            .ok()
            .and_then(|t| gp_theme_records::picture::read_pose_text(&t).ok())
            .and_then(|p| p.draws);
        let Some(d) = draws else {
            out.push(format!(
                "{cell}: its record names no sprites ([draws]), so it can't be held to actor {}",
                actor.name
            ));
            continue;
        };
        if let Err(e) = actor.holds(&d.sprites(), all) {
            out.push(format!("{cell}: {e}"));
        }
    }
    out
}

/// How much of a `--look-first` run is made.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Stage {
    /// The first pose, then the others.
    #[default]
    Whole,
    /// The first pose, kept as the look, and no other (`--first-only`).
    FirstOnly,
    /// The others, from the look an earlier run kept (`--rest-only`).
    RestOnly,
}

/// A step of a `--look-first` run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Phase {
    /// No `--look-first`: the poses of the spec as they stand.
    #[default]
    Plain,
    /// The first pose alone, with no look.
    First,
    /// The other poses, with the first as their look. `assumed`: the
    /// first is not made yet (a plan made before it is), so the look is
    /// taken as kept and as having a picture.
    Rest { assumed: bool },
}

/// What a `--look-first` run takes off before its first pose is made.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Clears {
    /// The character's kept look.
    pub look: Option<String>,
    /// Whether his look features go.
    pub features: bool,
    /// The poses whose own references name the first pose as their look.
    pub followers: Vec<String>,
}

/// One pose as planned: what its call would send.
#[derive(Debug, Clone, Serialize)]
pub struct Planned {
    pub cell: String,
    /// How many parts the game draws the pose in; 1 for one picture.
    pub parts: usize,
    /// The references the call sends, by tag.
    pub refs: Vec<String>,
    /// The pose whose picture goes as `@look`.
    pub look: Option<String>,
    /// The form of the hint sheet its `@look` is, where the theme sends
    /// one: `figure`, `head` or `colours`.
    pub hint: Option<String>,
    /// Whether the pose sends `--describe`'s words as its own character
    /// part (a `--look-first` run's first pose and its `colours` poses).
    pub describes: bool,
    pub prompt_chars: usize,
    /// The longest prompt the model takes.
    pub limit: usize,
    /// gp's estimate of the call's cost.
    pub credits: u32,
    /// The colour bank its fit goes under, none for a plain fit.
    pub bank: Option<u8>,
    /// Why the pose can't be made as it stands.
    pub problems: Vec<String>,
    /// What to look at before paying, that stops nothing: words that name
    /// something out of the picture, and what the original's white pen
    /// allows of eyes and teeth (GitHub issue 224).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// The references its own record keeps beyond the rule's, which a
    /// `--look-first` run with `--redo` takes off, by tag.
    pub refs_off: Vec<String>,
    /// The shared parts the pose keeps its own wording of (its record's
    /// `replace`), which is sent in the theme's place.
    pub replaced: Vec<String>,
    /// The shared parts whose own wording the run takes off.
    pub replaced_off: Vec<String>,
    /// The whole prompt its call would send.
    pub prompt: String,
    #[serde(skip)]
    own: layers::Own,
    /// The form the pose's own references keep (`"hint"`); none for its
    /// character's.
    #[serde(skip)]
    hint_own: Option<String>,
}

/// The plan of a call.
pub struct Plan {
    /// The model the run's own calls go to.
    pub model: String,
    pub cells: Vec<Planned>,
    /// What is wrong with the call as a whole.
    pub problems: Vec<String>,
    /// Whether the character's layer would be written.
    pub saves_layer: bool,
    /// Whether the character's look features would be written.
    pub saves_features: bool,
    /// The description that would be saved, when `saves_layer`.
    pub description: Option<String>,
    /// The look features that would be saved, when `saves_features`.
    pub features: Option<String>,
    /// What a `--look-first` run takes off first.
    pub clears: Clears,
    /// The colour bank that would be kept for the character.
    pub saves_bank: Option<u8>,
    /// The ground that would be kept for the character.
    pub saves_ground: Option<String>,
    /// Whether the theme would be given gp's lighting words
    /// (`layers::LIGHTING`): it keeps none and this is its first
    /// character.
    pub saves_lighting: bool,
}

impl Plan {
    pub fn all_problems(&self) -> Vec<String> {
        let mut out = self.problems.clone();
        for c in &self.cells {
            out.extend(c.problems.iter().map(|p| format!("{}: {p}", c.cell)));
        }
        out
    }

    fn credits(&self) -> u32 {
        self.cells.iter().map(|c| c.credits).sum()
    }
}

/// The references the rule gives a pose ([`pose::REFERENCE_RULE`]): the
/// original and its outline, and the look when one is named.
fn wanted(look: Option<&str>) -> Vec<String> {
    pose::rule_refs(look.is_some())
}

/// References as a prompt names them: `@face, @own`.
fn tags(refs: &[String]) -> String {
    refs.iter()
        .map(|t| format!("@{t}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Whether the run's sheets list `cell`.
fn in_sheets(run: &Path, cell: &str) -> bool {
    gp_theme_records::sheets::read_text(&gp_mcp::pose::real(&run.join("sheets/sheets.json")))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|v| {
            v["sheets"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|s| s["cells"].as_array().into_iter().flatten())
                .any(|c| c["cell"].as_str() == Some(cell))
        })
}

/// gp's estimate of one call of the run's model, as gp theme generate
/// counts an enhance call.
fn call_credits(a: &crate::theme_generate::GenerateArgs) -> u32 {
    let model = a.enhance_model.as_str();
    if model == "gpt_image_2" {
        return match a.quality.as_str() {
            "low" => 1,
            "medium" => 5,
            _ => 20,
        };
    }
    let ratio = crate::theme_generate::enhance_ratio(model, 1, 1);
    rw::credits(model, ratio, None, 1).unwrap_or(2)
}

/// The plan: each pose as its call would be after the command's writes,
/// made in memory. `making` says whether a pose is being made now. It
/// writes nothing.
pub fn plan(run: &Path, m: &Make, making: &dyn Fn(&str) -> bool) -> Plan {
    let mut problems = Vec::new();
    let args = editor::enhance_args(run);
    if let Err(e) = &args {
        problems.push(e.clone());
    }
    let model = args
        .as_ref()
        .map(|a| a.enhance_model.clone())
        .unwrap_or_default();
    let credits = args.as_ref().map_or(0, call_credits);
    let limit = rw::prompt_limit(&model);
    if let Some(a) = m.actor {
        problems.extend(actor_problems(run, m.spec, a, m.actors));
    }
    let key = format!("character:{}", m.character);
    let had = layers::read(run);
    if had.is_none() {
        problems.push("this theme has no prompt layers yet: migrate its prompts first (gp theme prompts migrate)".to_owned());
    }
    let had = had.unwrap_or_default();
    // A character may keep no description and a pose no sentence of its
    // own: the references carry who he is and how he stands, and words
    // are a correction where a picture came back wrong (the owner,
    // 2026-12-06; GitHub issue 220's last round: 18 of 18 held the
    // character and the body with neither, and what was lost was whether
    // the eyes are open). `--describe ""` takes a kept description off.
    let kept = had
        .characters
        .get(m.character)
        .map(|c| c.description.trim().to_owned());
    // In a --look-first run --describe's words are not his description,
    // which ends empty: they go with the poses that have no figure to go
    // by (below).
    let staged = m.phase != Phase::Plain;
    let first = m.look_first.unwrap_or("");
    let said = m.describe.map(str::trim);
    let target = if staged { said.map(|_| "") } else { said };
    let sentence: Option<String> = if staged {
        said.filter(|d| !d.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                // A run that goes on from a kept look: the words the first
                // pose was made with.
                matches!(m.phase, Phase::Rest { .. })
                    .then(|| pose::read(run, first))
                    .flatten()
                    .and_then(|r| r.layers)
                    .and_then(|p| p.replace.get("character").cloned())
            })
    } else {
        None
    };
    let mut saves_layer = false;
    let l = match (target, &kept) {
        (Some(d), k) if k.as_deref() != Some(d) => {
            let mut l = had.clone();
            l.characters
                .entry(m.character.to_owned())
                .or_insert_with(|| layers::Words {
                    name: m.character.to_owned(),
                    ..layers::Words::default()
                })
                .description = d.to_owned();
            saves_layer = true;
            l
        }
        (None, None) => {
            problems.push(format!(
                "the theme keeps no character {}: name him with --describe \"He is ...\", or --describe \"\" for none",
                m.character
            ));
            had.clone()
        }
        _ => had.clone(),
    };
    // What the look sentence names of him, saved when new or changed;
    // empty words take a kept list off (GitHub issue 225). A --look-first
    // run with --redo that names none takes them off too: they were
    // written for another look.
    let features = format!("{key}:look_features");
    let mut saves_features = false;
    let kept_features = had
        .characters
        .get(m.character)
        .map(|c| c.look_features.trim().to_owned());
    let features_said = match m.look_features.map(str::trim) {
        None if m.phase == Phase::First && m.redo => Some(""),
        f => f,
    };
    let mut clears = Clears::default();
    let l = match features_said {
        Some(f) if kept_features.as_deref().map_or(!f.is_empty(), |k| k != f) => {
            clears.features = f.is_empty();
            match layers::with_text(&l, &features, f) {
                Ok(with) => {
                    saves_features = true;
                    with
                }
                Err(e) => {
                    problems.push(e);
                    l
                }
            }
        }
        _ => l,
    };
    // His ground: this call's, else the one kept for him, else magenta.
    // The prompts below are composed with it, as a call would send them.
    let magenta = layers::GROUNDS[0].0;
    let kept_ground = had
        .characters
        .get(m.character)
        .map(|c| c.ground.trim().to_owned())
        .filter(|g| !g.is_empty())
        .unwrap_or_else(|| magenta.to_owned());
    let mut saves_ground = None;
    let mut l = l;
    // A theme's first character, in a theme that keeps no lighting: gp's
    // own words are its lighting layer from here on. A theme that has
    // characters already is left as it is.
    let saves_lighting = had.characters.is_empty()
        && had.theme.lighting.trim().is_empty()
        && !had.theme.global.trim().is_empty();
    if saves_lighting {
        l.theme.lighting = layers::LIGHTING.to_owned();
    }
    // A --look-first run's look. Before the first pose the character's
    // kept look goes, and the looks other poses' own references take
    // from the first pose, which would refuse its call. For the others
    // the first pose is his look.
    match m.phase {
        Phase::Plain => {}
        Phase::First => {
            if let Some(c) = l.characters.get_mut(m.character)
                && !c.look.trim().is_empty()
            {
                clears.look = Some(c.look.trim().to_owned());
                c.look.clear();
            }
            let mut other = Vec::new();
            for f in pose::followers(run, first) {
                let whose = layers::of(run, &f)
                    .map(|x| x.2.character)
                    .unwrap_or_default();
                let mine = whose.is_empty() || whose == m.character;
                let named = std::fs::read_to_string(pose::refs_path(run, &f))
                    .ok()
                    .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                    .is_some_and(|v| v["look"].as_str() == Some(first));
                if named && mine {
                    clears.followers.push(f);
                } else if !(mine && layers::look_of(run, &f).as_deref() == Some(first)) {
                    other.push(f);
                }
            }
            if !clears.followers.is_empty() && !m.redo {
                problems.push(format!(
                    "{first} is a look anchor: {} of {}'s poses name it as their look in their own references ({}), and its call would be refused. With --redo the run takes those looks off, and each pose then takes his kept look",
                    clears.followers.len(),
                    m.character,
                    clears.followers.join(", ")
                ));
            }
            if !other.is_empty() {
                problems.push(format!(
                    "{first} is a look anchor of poses this run does not change ({}): take their look off in the pose editor first",
                    other.join(", ")
                ));
            }
        }
        Phase::Rest { assumed } => {
            let keeps = l
                .characters
                .get(m.character)
                .map(|c| c.look.trim().to_owned())
                .unwrap_or_default();
            if assumed {
                if let Some(c) = l.characters.get_mut(m.character) {
                    first.clone_into(&mut c.look);
                    if c.look_form.trim().is_empty() {
                        c.look_form = "figure".to_owned();
                    }
                }
            } else if keeps != first {
                problems.push(format!(
                    "{first} is not {}'s kept look ({}): make it first, with --look-first {first} --first-only",
                    m.character,
                    if keeps.is_empty() {
                        "he keeps none".to_owned()
                    } else {
                        format!("he keeps {keeps}")
                    }
                ));
            } else if editor::picked_picture(run, first).is_none() {
                problems.push(format!(
                    "{first} has no picture: make it first, with --look-first {first} --first-only"
                ));
            }
        }
    }
    let assumed = m.phase == Phase::Rest { assumed: true };
    if let Some(g) = m.ground.map(str::trim) {
        if layers::ground_rgb(g).is_none() {
            problems.push(format!(
                "--ground {g}: a ground is {}",
                layers::GROUNDS.map(|x| x.0).join(", ")
            ));
        } else if g != kept_ground {
            saves_ground = Some(g.to_owned());
            if let Some(c) = l.characters.get_mut(m.character) {
                c.ground = g.to_owned();
            }
        }
    }
    let ground = saves_ground.clone().unwrap_or(kept_ground);
    // The colour bank: this call's, else the one kept for him.
    let kept_bank = had.characters.get(m.character).and_then(|c| c.bank);
    if let Some(k) = m.bank.filter(|k| *k > 3) {
        problems.push(format!(
            "--bank {k}: a colour bank is 0 to 3, the low two bits of the sprite's flags"
        ));
    }
    let bank = m.bank.filter(|k| *k <= 3);
    let saves_bank = bank.filter(|k| Some(*k) != kept_bank);
    let said_bank = bank.or(kept_bank);
    let copy: Option<PathBuf> = m
        .copy
        .map(Path::to_path_buf)
        .or_else(|| args.as_ref().ok().and_then(|a| a.theme.clone()));
    // The look: another pose with a picture to send. Its picked picture
    // goes, else its newest candidate, as the editor's route sends it.
    let mut look = m.look;
    if let Some(lk) = m.look {
        let why = if m.spec.contains_key(lk) {
            Some(
                "is a cell of the spec: make it first, in a run of its own, then the rest with it as their look",
            )
        } else if editor::picked_picture(run, lk).is_none() {
            Some("has no candidate in the run folder: a look is a pose that has a picture")
        } else {
            None
        };
        if let Some(why) = why {
            problems.push(format!("--look {lk} {why}"));
            look = None;
        }
    }
    // A look sentence that names his look features needs them.
    if look.is_some()
        && l.theme
            .refs
            .get("look")
            .is_some_and(|t| t.contains(layers::LOOK_FEATURES))
        && l.characters
            .get(m.character)
            .is_none_or(|c| c.look_features.trim().is_empty())
    {
        problems.push(format!(
            "the theme's look sentence names {}'s look features and he has none: give --look-features \"hat, face, colours\"",
            m.character
        ));
    }
    let only_scene = (l.scenes.len() == 1)
        .then(|| l.scenes.keys().next().cloned())
        .flatten();
    let mut cells = Vec::new();
    for (cell, s) in m.spec {
        let mut p = Planned {
            cell: cell.clone(),
            parts: 1,
            refs: Vec::new(),
            look: None,
            hint: None,
            describes: false,
            prompt_chars: 0,
            limit,
            credits,
            bank: None,
            problems: Vec::new(),
            notes: Vec::new(),
            refs_off: Vec::new(),
            replaced: Vec::new(),
            replaced_off: Vec::new(),
            prompt: String::new(),
            own: layers::Own::default(),
            hint_own: None,
        };
        if !in_sheets(run, cell) {
            p.problems
                .push("the run's sheets have no cell of that name".to_owned());
            cells.push(p);
            continue;
        }
        if making(cell) {
            p.problems.push("is being made now".to_owned());
        }
        // The bank its fit goes under, as APPROVE decides it. A pose
        // with none to go under is not made: it could not be fitted.
        if let Some(copy) = &copy {
            match editor::pose_bank_for(run, copy, cell, m.board, m.character, said_bank) {
                Ok(k) => p.bank = k,
                Err(e) => p.problems.push(e),
            }
        }
        // An approved pose is locked, unless the call says to redo it.
        let rec = pose::read(run, cell).map(|mut r| {
            r.approved &= !m.redo;
            r
        });
        // A cell that is another character's pose stays his: making it as
        // this one would move its record over (GitHub issue 144: AD05,
        // bluehoop's, made again as redhoop by mistake, was then shown and
        // fitted as redhoop's). The pose editor's CHARACTER moves a pose.
        if let Some(other) = rec
            .as_ref()
            .and_then(|r| r.layers.as_ref())
            .map(|p| p.character.as_str())
            .filter(|c| !c.is_empty() && *c != m.character)
        {
            p.problems.push(format!(
                "{cell} is {other}'s pose, not {}'s: making it as {} would move it to him. If it is his, choose {} as its CHARACTER in the pose editor first",
                m.character, m.character, m.character
            ));
        }
        p.parts = editor::pose_parts(run, cell)
            .0
            .as_array()
            .map_or(1, |a| a.len().max(1));
        // His kept look, where the call names none (the owner's pick in
        // the editor's CHARACTER section): never the pose itself.
        p.look = look.map(str::to_owned).or_else(|| {
            l.characters
                .get(m.character)
                .map(|c| c.look.trim().to_owned())
                .filter(|k| {
                    !k.is_empty()
                        && k != cell
                        && (assumed || editor::picked_picture(run, k).is_some())
                })
        });
        // The form of the hint sheet its @look is: the spec's, else the
        // colours alone for a figure small in a wide frame, else his.
        let sheet = p.look.is_some() && l.theme.look_sheet;
        if s.hint.is_some() && !sheet {
            p.problems.push(format!(
                "its spec says a hint and its call sends no hint sheet: {}",
                if p.look.is_none() {
                    "it sends no @look"
                } else {
                    "the theme's look_sheet is off"
                }
            ));
        }
        if sheet {
            p.hint_own = s
                .hint
                .clone()
                .or_else(|| pose::small_in_wide(run, cell).then(|| "colours".to_owned()));
            p.hint = Some(p.hint_own.clone().unwrap_or_else(|| {
                let f = l
                    .characters
                    .get(m.character)
                    .map(|c| c.look_form.trim())
                    .filter(|f| !f.is_empty())
                    .unwrap_or(l.theme.look_sheet_form.trim());
                match f {
                    "head" => "head",
                    "colours" | "colors" => "colours",
                    _ => "figure",
                }
                .to_owned()
            }));
        }
        // --describe's words in a --look-first run: the first pose's and
        // each colours pose's own character part, and no other's. Any
        // other part the pose words for itself stays, named in the plan,
        // unless the call says to take them off.
        let replace = staged.then(|| {
            let mut r = rec
                .as_ref()
                .and_then(|r| r.layers.as_ref())
                .map(|p| p.replace.clone())
                .unwrap_or_default();
            let wants = m.phase == Phase::First || p.hint.as_deref() == Some("colours");
            let says = sentence.as_ref().filter(|_| wants);
            if let Some(old) = r.remove("character")
                && says.is_none_or(|d| layers::plain(d) != layers::plain(&old))
            {
                p.replaced_off.push("character".to_owned());
            }
            if m.drop_replaced {
                p.replaced_off.extend(std::mem::take(&mut r).into_keys());
            } else {
                p.replaced.extend(r.keys().cloned());
            }
            if let Some(d) = says {
                p.describes = true;
                r.insert("character".to_owned(), d.clone());
            }
            r
        });
        let scene = s
            .scene
            .clone()
            .or_else(|| m.scene.map(str::to_owned))
            .or_else(|| {
                rec.as_ref()
                    .and_then(|r| r.layers.as_ref())
                    .map(|p| p.scene.clone())
                    .filter(|s| !s.is_empty())
            })
            .or_else(|| only_scene.clone());
        if scene.is_none() && !l.scenes.is_empty() {
            p.problems.push(format!(
                "the theme keeps {} scenes ({}): say which with --scene NAME",
                l.scenes.len(),
                l.scenes.keys().cloned().collect::<Vec<_>>().join(", ")
            ));
        }
        p.own = layers::Own {
            pose: Some(s.pose.clone()),
            extra: Some(s.extra.clone()),
            game_draws: Some(s.game_draws.clone()),
            off: Some(s.off.clone()),
            replace,
            scene,
            character: Some(m.character.to_owned()),
        };
        p.notes
            .extend(crate::theme_pose_facts::out_of_frame(&format!(
                "{} {}",
                s.pose, s.extra
            )));
        p.notes.extend(
            editor::pose_thumb(run, cell)
                .and_then(|b| gp_theme::pix::Rgba::from_png(&b).ok())
                .and_then(|i| crate::theme_pose_facts::whites(&i)),
        );
        let want = wanted(p.look.as_deref());
        p.refs = editor::pose_sent_set(run, cell, Some((true, p.look.as_deref())));
        // What its own references keep beyond the rule's. A --look-first
        // run with --redo takes them off; any other run is refused.
        let beyond: Vec<String> = p
            .refs
            .iter()
            .filter(|t| !want.contains(t))
            .cloned()
            .collect();
        if staged && m.redo {
            p.refs.retain(|t| want.contains(t));
            p.refs_off.clone_from(&beyond);
        }
        p.credits = credits + rw::reference_credits(&model, p.refs.len());
        if p.refs != want {
            p.problems.push(format!(
                "its call would send {}, and the rule gives it {} ({}): {}set its references in the pose editor",
                p.refs.join(", "),
                want.join(", "),
                pose::REFERENCE_RULE.trim_end_matches('.'),
                if staged && !beyond.is_empty() {
                    format!(
                        "with --redo the run takes {} off its own references, or ",
                        tags(&beyond)
                    )
                } else {
                    String::new()
                }
            ));
        }
        match layers::with_own(&l, rec, cell, &p.own) {
            Ok(r) => {
                let own = r.layers.unwrap_or_default();
                p.prompt = layers::compose(&l, &own, &p.refs).text;
                p.prompt_chars = p.prompt.chars().count();
                if p.prompt.trim().is_empty() {
                    p.problems.push("its prompt is empty".to_owned());
                }
                // A ground that is not magenta, and words that still say
                // magenta: the picture sent and the words would differ.
                if ground != magenta && p.prompt.to_lowercase().contains(magenta) {
                    p.problems.push(format!(
                        "its prompt says magenta and {}'s ground is {ground}: where the theme's words name the background, write {{ground}} (prompts/theme.toml's global, in the pose editor's PROMPTS), and take magenta out of his own words",
                        m.character
                    ));
                }
                p.problems
                    .extend(layers::ground_light_problem(&p.prompt, &ground));
                if p.prompt_chars > limit {
                    p.problems.push(format!(
                        "its prompt is {} characters and {model} takes {limit}",
                        p.prompt_chars
                    ));
                }
                let dangling = pose::dangling(&p.prompt, &p.refs);
                if !dangling.is_empty() {
                    p.problems.push(format!(
                        "its prompt names {} and the call does not send {}",
                        dangling
                            .iter()
                            .map(|t| format!("@{t}"))
                            .collect::<Vec<_>>()
                            .join(", "),
                        if dangling.len() == 1 { "it" } else { "them" }
                    ));
                }
            }
            Err(e) => p.problems.push(e),
        }
        cells.push(p);
    }
    Plan {
        model,
        cells,
        problems,
        saves_layer,
        saves_features,
        description: target.filter(|_| saves_layer).map(str::to_owned),
        features: features_said.filter(|_| saves_features).map(str::to_owned),
        clears,
        saves_bank,
        saves_ground,
        saves_lighting,
    }
}

/// The plan's writes, through the functions the pose editor's routes
/// call: `prompts/save` for the character's layer, then `CELL/own` and
/// `CELL/refs` for each pose.
pub fn write(run: &Path, m: &Make, plan: &Plan) -> Result<(), String> {
    if let Some(d) = &plan.description {
        let key = format!("character:{}", m.character);
        layers::save(run, &key, d, "person")?;
        layers::set_draft(run, &key, None, None)?;
    }
    if let Some(f) = &plan.features {
        let key = format!("character:{}:look_features", m.character);
        layers::save(run, &key, f, "person")?;
        layers::set_draft(run, &key, None, None)?;
    }
    // What a --look-first run takes off before its first pose: his kept
    // look, and the look each other pose's own references take from the
    // first pose (kept as taken off until the first is his look again).
    if plan.clears.look.is_some() {
        layers::set_cast(run, m.character, Some(""), None)?;
    }
    for f in &plan.clears.followers {
        editor::pose_refs_change(run, f, &json!({"look": null}))?;
    }
    if let Some(k) = plan.saves_bank {
        layers::set_bank(run, m.character, k)?;
    }
    if let Some(g) = &plan.saves_ground {
        layers::set_ground(run, m.character, g)?;
    }
    if plan.saves_lighting {
        layers::save(run, "lighting", layers::LIGHTING, "gp")?;
    }
    for c in &plan.cells {
        if m.redo
            && let Some(mut r) = pose::read(run, &c.cell).filter(|r| r.approved)
        {
            r.approved = false;
            pose::write(run, &r)?;
        }
        layers::set_own(run, &c.cell, &c.own)?;
        let mut refs = json!({"outline": true, "look": c.look, "hint": c.hint_own});
        if !c.refs_off.is_empty() {
            // Every reference of its own but the rule's goes: its face,
            // its own picture, other poses' originals, the run's pictures.
            refs["face"] = Value::Null;
            refs["own"] = json!(false);
            refs["poses"] = json!([]);
            refs["extra"] = json!([]);
            refs["run_refs"] = json!(false);
        }
        editor::pose_refs_change(run, &c.cell, &refs)?;
    }
    Ok(())
}

/// The pose editor as the command asks it: the running gp serve, or the
/// routes themselves in a test.
pub trait Editor: Sync {
    /// `GET api/poses/CELL`: the pose as the editor shows it.
    fn pose(&self, cell: &str) -> Result<Value, String>;
    /// `POST api/poses/CELL/generate` with no model named: one paid call
    /// on the run's own model, started in the editor's process.
    fn generate(&self, cell: &str) -> Result<Value, String>;
}

/// The running gp serve of the home, over HTTP on this machine.
pub(crate) struct Serve {
    pub port: u16,
    pub game: String,
    pub theme: String,
}

impl Serve {
    pub(crate) fn call(
        &self,
        method: &str,
        rest: &str,
        body: Option<&Value>,
    ) -> Result<Value, String> {
        let path = format!(
            "/mechanic/{}/api/poses/{rest}?look={}",
            self.game, self.theme
        );
        let body = body.map(Value::to_string);
        let at = format!("gp serve on port {}", self.port);
        let mut s = std::net::TcpStream::connect(("127.0.0.1", self.port))
            .map_err(|e| format!("{at} does not answer: {e}"))?;
        let _ = s.set_read_timeout(Some(Duration::from_secs(120)));
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n",
            self.port
        );
        if let Some(b) = &body {
            req.push_str(&format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                b.len()
            ));
        }
        req.push_str("\r\n");
        req.push_str(body.as_deref().unwrap_or(""));
        s.write_all(req.as_bytes())
            .map_err(|e| format!("{at}: {e}"))?;
        let mut reply = Vec::new();
        s.read_to_end(&mut reply)
            .map_err(|e| format!("{at}: {e}"))?;
        let cut = reply
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .ok_or_else(|| format!("{at} gave no HTTP reply"))?;
        let status: u16 = String::from_utf8_lossy(&reply[..cut])
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| format!("{at} gave no HTTP status"))?;
        let v: Value = serde_json::from_slice(&reply[cut + 4..]).unwrap_or(Value::Null);
        if status != 200 {
            return Err(v["error"].as_str().map_or_else(
                || format!("{at} answered HTTP {status}"),
                |e| format!("{e} (HTTP {status})"),
            ));
        }
        Ok(v)
    }
}

impl Editor for Serve {
    fn pose(&self, cell: &str) -> Result<Value, String> {
        self.call("GET", cell, None)
    }

    fn generate(&self, cell: &str) -> Result<Value, String> {
        self.call(
            "POST",
            &format!("{cell}/generate"),
            Some(&json!({"models": [], "origin": "make"})),
        )
    }
}

/// The port of the gp serve that runs for the home, when one does: the
/// one whose heartbeat is fresh, by the file it keeps of itself.
pub(crate) fn serve_port(home: &Path) -> Option<u16> {
    let pid = gp_cli_kit::servers::other_server(
        &gp_cli_kit::servers::beats(home),
        u64::from(std::process::id()),
        gp_mcp::proc::alive_since,
    )?;
    let own: Value = std::fs::read(gp_cli_kit::servers::file(home, pid as u32))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())?;
    own["port"].as_u64().and_then(|p| u16::try_from(p).ok())
}

/// One pose as it came out of its call.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Made {
    pub cell: String,
    /// `done`, `failed` (with why), `refused` (the editor started no
    /// call) or `unknown` (the editor stopped answering).
    pub state: String,
    pub why: Option<String>,
    /// The candidate the call added.
    pub sha256: Option<String>,
    pub round: Option<u64>,
    /// The share of the original's outline it keeps.
    pub outline: Option<f64>,
    /// The references the call sent, as the candidate's line records.
    pub refs: Vec<String>,
}

fn candidates(v: &Value) -> &[Value] {
    v["candidates"].as_array().map_or(&[], Vec::as_slice)
}

/// One pose made: GENERATE, then the pose asked for every `poll` until
/// it is no longer being made, for at most `patience`.
fn make_one(ed: &dyn Editor, cell: &str, poll: Duration, patience: Duration) -> Made {
    let mut made = Made {
        cell: cell.to_owned(),
        state: "refused".to_owned(),
        why: None,
        sha256: None,
        round: None,
        outline: None,
        refs: Vec::new(),
    };
    let before = match ed.pose(cell) {
        Ok(v) => candidates(&v).len(),
        Err(e) => {
            made.why = Some(e);
            return made;
        }
    };
    if let Err(e) = ed.generate(cell) {
        made.why = Some(e);
        return made;
    }
    let start = Instant::now();
    let mut last_error = None;
    let v = loop {
        std::thread::sleep(poll);
        match ed.pose(cell) {
            // Ended when the editor says a state other than making. A
            // reply with no state was read while the state's file was
            // being written, and ends the wait only with a new candidate.
            Ok(v)
                if v["making"]["state"]
                    .as_str()
                    .map_or(candidates(&v).len() > before, |s| s != "making") =>
            {
                break Some(v);
            }
            Ok(_) => last_error = None,
            Err(e) => last_error = Some(e),
        }
        if start.elapsed() > patience {
            break None;
        }
    };
    let Some(v) = v else {
        made.state = "unknown".to_owned();
        made.why = Some(last_error.unwrap_or_else(|| {
            format!(
                "still being made after {} minutes: look at it in the pose editor",
                patience.as_secs() / 60
            )
        }));
        return made;
    };
    // Asked once more: a reply reads the pose's candidates before its
    // state, so the one that first says the call ended can list the
    // candidates as they were a moment before it did.
    let v = ed.pose(cell).unwrap_or(v);
    made.state = v["making"]["state"].as_str().unwrap_or("done").to_owned();
    made.why = v["making"]["why"].as_str().map(str::to_owned);
    let all = candidates(&v);
    if let Some(c) = all.last().filter(|_| all.len() > before) {
        made.sha256 = c["sha256"].as_str().map(str::to_owned);
        made.round = c["round"].as_u64();
        made.outline = c["outline"].as_f64();
        made.refs = c["refs"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|r| r.as_str().map(str::to_owned))
            .collect();
    } else if made.state == "done" {
        made.state = "failed".to_owned();
        made.why = Some("the call ended and added no candidate".to_owned());
    }
    made
}

/// Every pose made, at most [`AT_ONCE`] at a time, in the order given.
pub(crate) fn make_all(
    ed: &dyn Editor,
    cells: &[String],
    poll: Duration,
    patience: Duration,
) -> Vec<Made> {
    let next = AtomicUsize::new(0);
    let out: Mutex<Vec<Option<Made>>> = Mutex::new(vec![None; cells.len()]);
    std::thread::scope(|s| {
        for _ in 0..AT_ONCE.min(cells.len()) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    let Some(cell) = cells.get(i) else { break };
                    let made = make_one(ed, cell, poll, patience);
                    eprintln!("{}", made_line(&made));
                    out.lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)[i] = Some(made);
                }
            });
        }
    });
    out.into_inner()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .into_iter()
        .flatten()
        .collect()
}

fn made_line(m: &Made) -> String {
    let mut l = format!("{}  {}", m.cell, m.state);
    if let Some(s) = &m.sha256 {
        l.push_str(&format!("  {}", pose::sha12(s)));
    }
    if let Some(r) = m.round {
        l.push_str(&format!("  round {r}"));
    }
    if let Some(o) = m.outline {
        l.push_str(&format!("  outline {o:.3}"));
    }
    if !m.refs.is_empty() {
        l.push_str(&format!("  sent {}", m.refs.join(", ")));
    }
    if let Some(w) = &m.why {
        l.push_str(&format!("  {w}"));
    }
    l
}

/// The plan as lines: each pose with its references, its prompt's length
/// and its credits, then the total.
fn plan_text(m: &Make, plan: &Plan) -> String {
    let mut t = format!(
        "{} {}, character {}: {} pose{} on {}\n",
        m.game,
        m.theme,
        m.character,
        plan.cells.len(),
        if plan.cells.len() == 1 { "" } else { "s" },
        if plan.model.is_empty() {
            "no model"
        } else {
            &plan.model
        }
    );
    for c in &plan.cells {
        let mut sends = c.refs.join(", ");
        match (&c.look, &c.hint) {
            (Some(l), Some(h)) => sends.push_str(&format!(" ({l}'s hint sheet, {h})")),
            (Some(l), None) => sends.push_str(&format!(" ({l}'s picture)")),
            _ => {}
        }
        if c.describes {
            sends.push_str(", with --describe's words");
        }
        t.push_str(&format!(
            "  {}  {}  sends {}  prompt {} of {} characters  {} credits{}\n",
            c.cell,
            if c.parts >= 2 {
                format!("{} parts", c.parts)
            } else {
                "one picture".to_owned()
            },
            if sends.is_empty() { "nothing" } else { &sends },
            c.prompt_chars,
            c.limit,
            c.credits,
            c.bank
                .map_or_else(String::new, |k| format!("  fitted under colour bank {k}"))
        ));
        if !c.refs_off.is_empty() {
            t.push_str(&format!(
                "      --redo takes {} off its own references\n",
                tags(&c.refs_off)
            ));
        }
        if !c.replaced.is_empty() {
            t.push_str(&format!(
                "      keeps its own wording of {} in the theme's place (its record's replace): --drop-replaced takes it off\n",
                c.replaced.join(", ")
            ));
        }
        if !c.replaced_off.is_empty() {
            t.push_str(&format!(
                "      its own wording of {} is taken off: the theme's layers say {}\n",
                c.replaced_off.join(", "),
                if c.replaced_off.len() == 1 {
                    "it"
                } else {
                    "them"
                }
            ));
        }
    }
    let total = plan.credits();
    t.push_str(&format!(
        "{} call{}, {total} credits ({}) by gp's estimate\n",
        plan.cells.len(),
        if plan.cells.len() == 1 { "" } else { "s" },
        crate::theme_generate::dollars(total)
    ));
    t
}

fn plan_json(m: &Make, run: &Path, plan: &Plan) -> Value {
    let total = plan.credits();
    json!({
        "game": m.game,
        "theme": m.theme,
        "character": m.character,
        "run": run,
        "model": plan.model,
        "cells": plan.cells,
        "saves_layer": plan.saves_layer,
        "saves_features": plan.saves_features,
        "clears": plan.clears,
        "saves_bank": plan.saves_bank,
        "saves_ground": plan.saves_ground,
        "saves_lighting": plan.saves_lighting,
        "to_make": plan.cells.len(),
        "credits": total,
        "dollars": f64::from(total) * rw::DOLLARS_PER_CREDIT,
        "problems": plan.all_problems(),
    })
}

/// The commands after a run: the sheet, then the approvals the owner
/// gave, tried dry first.
fn next_commands(m: &Make, plan: &Plan) -> Vec<String> {
    let cells: Vec<&str> = plan.cells.iter().map(|c| c.cell.as_str()).collect();
    let cells = cells.join(" ");
    vec![
        format!(
            "gp theme pose sheet {} {} {cells} -o FILE.png",
            m.game, m.theme
        ),
        format!(
            "gp theme pose approve {} {} {cells} --dry-run",
            m.game, m.theme
        ),
        format!(
            "gp theme pose approve {} {} {cells} --land --commit \"MESSAGE\"",
            m.game, m.theme
        ),
    ]
}

/// The steps after a run, as the command prints them: the sheet, the
/// owner's look at it, and their approvals entered with gp theme pose
/// approve, which fits each pose into the theme (under its colour bank,
/// as the plan's line says) and lands it with a commit.
pub fn next_steps(m: &Make, plan: &Plan) -> String {
    let next = next_commands(m, plan);
    format!(
        "Next:\n  {}, and check each pose against its original. Make a wrong one again in a spec of that cell alone.\n  Show the owner the sheet and say what still differs from the originals.\n  After the owner approves, for the cells they named and no other: {}, then {} (skill character-poses).\nNothing is approved: the owner picks.\n",
        next[0], next[1], next[2]
    )
}

fn stopped(mut json: Value, mut text: String, problems: &[String], wrote: bool) -> Outcome {
    text.push_str(&format!(
        "Stopped before paying, {}:\n",
        if wrote {
            "with the poses' words and references written"
        } else {
            "and nothing was written"
        }
    ));
    for p in problems {
        text.push_str(&format!("  {p}\n"));
    }
    json["problems"] = json!(problems);
    json["written"] = json!(wrote);
    json["sent"] = json!(false);
    Outcome {
        json,
        text,
        exit: 1,
    }
}

/// How the paid part of a run goes: who is asked, how often and for how
/// long.
pub struct Paid<'a> {
    pub editor: &'a dyn Editor,
    pub poll: Duration,
    pub patience: Duration,
}

/// How each ground suits a character, by hue (`layers::ground_fits`),
/// read from the originals the run keeps of the poses planned, and the
/// ground the theme prefers. None when the character keeps a ground or no
/// original is there.
fn ground_fits(
    run: &Path,
    character: &str,
    plan: &Plan,
) -> Option<(Vec<layers::GroundFit>, String)> {
    let l = layers::read(run)?;
    let kept = l
        .characters
        .get(character)
        .map(|c| c.ground.trim().to_owned())
        .unwrap_or_default();
    if !kept.is_empty() {
        return None;
    }
    let mut pixels: Vec<[u8; 4]> = Vec::new();
    for c in &plan.cells {
        let Ok(img) = gp_theme::pix::Rgba::load(&pose::original_path(run, &c.cell)) else {
            continue;
        };
        pixels.extend(
            img.pixels
                .iter()
                .filter(|p| p[3] >= 128 && p[..3] != [255, 0, 255]),
        );
    }
    if pixels.is_empty() {
        return None;
    }
    Some((
        layers::ground_fits_of(&pixels),
        l.theme.ground.trim().to_owned(),
    ))
}

/// The whole command on a run folder. With no `paid` it is a dry run:
/// the plan, the first pose's whole prompt, and nothing written or sent.
pub fn run_on(run: &Path, m: &Make, paid: Option<&Paid>) -> Outcome {
    // A pose is being made when the editor says so. With no editor to
    // ask, none is: only the editor's process makes one.
    let making = |cell: &str| {
        paid.is_some_and(|p| {
            p.editor
                .pose(cell)
                .is_ok_and(|v| v["making"]["state"] == "making")
        })
    };
    let plan = plan(run, m, &making);
    let mut json = plan_json(m, run, &plan);
    let mut text = plan_text(m, &plan);
    let problems = plan.all_problems();
    let Some(paid) = paid else {
        if plan.saves_layer {
            text.push_str(&format!(
                "would save the character's layer, character:{}{}\n",
                m.character,
                if plan.description.as_deref() == Some("") {
                    ", with no description"
                } else {
                    ""
                }
            ));
        }
        if plan.saves_features {
            text.push_str(&format!(
                "would {} his look features, character:{}:look_features\n",
                if plan.clears.features {
                    "take off"
                } else {
                    "save"
                },
                m.character
            ));
        }
        if let Some(k) = &plan.clears.look {
            text.push_str(&format!(
                "would take off {}'s kept look, {k}\n",
                m.character
            ));
        }
        if !plan.clears.followers.is_empty() && m.redo {
            text.push_str(&format!(
                "would take the look {} off the own references of {}: each then takes his kept look\n",
                m.look_first.unwrap_or(""),
                plan.clears.followers.join(", ")
            ));
        }
        if let Some(k) = plan.saves_bank {
            text.push_str(&format!(
                "would keep colour bank {k} for {}, for the fit of his poses\n",
                m.character
            ));
        }
        if let Some(g) = &plan.saves_ground {
            text.push_str(&format!(
                "would keep the ground {g} for {}: his poses are sent and drawn on flat {g}\n",
                m.character
            ));
        }
        if plan.saves_lighting {
            text.push_str(&format!(
                "would give the theme gp's lighting words as its layer `lighting`, since it keeps none and {} is its first character: {}\n",
                m.character,
                layers::LIGHTING
            ));
        }
        // A character with no ground kept and none given: the ground the
        // theme prefers when his colours allow it, else the one farthest
        // from them in hue, proposed (GitHub issues 223 and 379).
        if m.ground.is_none()
            && let Some((fits, prefer)) = ground_fits(run, m.character, &plan)
        {
            let g = layers::proposed_ground(&fits, Some(prefer.as_str()).filter(|p| !p.is_empty()));
            let ruled_out = (!prefer.is_empty() && prefer != g.name).then(|| {
                format!(
                    "; the theme prefers {prefer}, which his colours rule out ({})",
                    fits.iter()
                        .find(|f| f.name == prefer)
                        .map(layers::GroundFit::words)
                        .unwrap_or_default()
                )
            });
            text.push_str(&format!(
                "{} keeps no ground, so his poses go on magenta; by the hues of his originals gp proposes {} ({}){}{}\n  {}\n",
                m.character,
                g.name,
                g.words(),
                ruled_out.unwrap_or_default(),
                if g.name == layers::GROUNDS[0].0 {
                    ", so magenta stays".to_owned()
                } else {
                    format!(": --ground {} keeps it", g.name)
                },
                layers::ground_check(&fits, layers::GROUNDS[0].0)
            ));
            json["proposed_ground"] = json!(g.name);
            json["grounds"] = json!(fits);
        }
        if let Some(c) = plan.cells.iter().find(|c| !c.prompt.is_empty()) {
            text.push_str(&format!(
                "\nThe prompt {} would send:\n{}\n\n",
                c.cell, c.prompt
            ));
            json["first_prompt"] = json!({"cell": c.cell, "prompt": c.prompt});
        }
        if plan.cells.iter().any(|c| !c.notes.is_empty()) {
            text.push_str("To check against each original before paying (these stop nothing):\n");
            for c in &plan.cells {
                for n in &c.notes {
                    text.push_str(&format!("  {}: {n}\n", c.cell));
                }
            }
        }
        if !problems.is_empty() {
            text.push_str("Problems, and no paid run starts until they are fixed:\n");
            for p in &problems {
                text.push_str(&format!("  {p}\n"));
            }
        }
        text.push_str("dry run: nothing sent, nothing written\n");
        json["dry_run"] = json!(true);
        json["written"] = json!(false);
        json["sent"] = json!(false);
        return Outcome {
            json,
            text,
            exit: u8::from(!problems.is_empty()),
        };
    };
    if !problems.is_empty() {
        return stopped(json, text, &problems, false);
    }
    if let Err(e) = write(run, m, &plan) {
        return stopped(json, text, &[e], true);
    }
    // Each pose read back from the editor that will make it, and held
    // against the plan.
    let mut differs = Vec::new();
    for c in &plan.cells {
        let v = match paid.editor.pose(&c.cell) {
            Ok(v) => v,
            Err(e) => {
                differs.push(format!("{}: {e}", c.cell));
                continue;
            }
        };
        let mut bad = |why: String| differs.push(format!("{}: the pose editor {why}", c.cell));
        if v["approved"] == true {
            bad("says it is approved".to_owned());
        }
        if v["making"]["state"] == "making" {
            bad("says it is being made".to_owned());
        }
        if v["refs"] != json!(c.refs) {
            bad(format!(
                "would send {}, and the plan is {}",
                v["refs"],
                json!(c.refs)
            ));
        }
        // A form the pose has for itself: a gp serve from before poses
        // kept one would send his character's sheet in its place.
        if let Some(h) = c.hint_own.as_ref().filter(|h| v["hint"] != json!(h)) {
            bad(format!(
                "would send the hint sheet as {}, and the plan is {h}: a gp serve from before a pose kept its own hint does not read it. Let gp serve move onto the published build",
                v["hint"]
            ));
        }
        if v["dangling"].as_array().is_some_and(|d| !d.is_empty()) {
            bad(format!(
                "says the prompt names references the call does not send: {}",
                v["dangling"]
            ));
        }
        if v["layered"]["character"] != json!(m.character) {
            bad(format!("has it as a pose of {}", v["layered"]["character"]));
        }
        if layers::plain(v["prompt"].as_str().unwrap_or("")) != layers::plain(&c.prompt) {
            bad("composes another prompt than the plan's: is it gp serve of this home?".to_owned());
        }
    }
    if !differs.is_empty() {
        return stopped(json, text, &differs, true);
    }
    let cells: Vec<String> = plan.cells.iter().map(|c| c.cell.clone()).collect();
    let made = make_all(paid.editor, &cells, paid.poll, paid.patience);
    for m in &made {
        text.push_str(&made_line(m));
        text.push('\n');
    }
    let failed = made.iter().filter(|m| m.state != "done").count();
    text.push_str(&format!("{} made, {failed} not\n", made.len() - failed));
    text.push_str(&next_steps(m, &plan));
    json["made"] = json!(made);
    json["written"] = json!(true);
    json["sent"] = json!(true);
    json["next"] = json!(next_commands(m, &plan));
    Outcome {
        json,
        text,
        exit: u8::from(failed > 0),
    }
}

/// The command on a run folder: the whole character with `--look-first`,
/// else the poses of the spec as they stand.
pub fn go(run: &Path, m: &Make, paid: Option<&Paid>) -> Outcome {
    if m.look_first.is_some() {
        run_first(run, m, paid)
    } else {
        run_on(run, m, paid)
    }
}

/// The first pose's new picture made its pick and the character's kept
/// look, with the hint sheet's form `figure` where he says none. What it
/// did comes back as a line.
fn keep_first(run: &Path, m: &Make, first: &str) -> Result<String, String> {
    // The look is the picture this run just made, not one picked before
    // it: a pose made again keeps its older pick until told, and the
    // hint sheet would be cut from that.
    let newest = pose::candidates(run, first)
        .pop()
        .ok_or_else(|| format!("{first} has no picture, so no look"))?;
    if let Some(mut r) = pose::read(run, first).filter(|r| r.picked != newest.sha256) {
        r.picked.clone_from(&newest.sha256);
        pose::write(run, &r)?;
    }
    if editor::picked_picture(run, first).is_none() {
        return Err(format!("{first} has no picture, so no look"));
    }
    layers::set_look(run, first, true)?;
    let form = layers::read(run)
        .and_then(|l| l.characters.get(m.character).map(|c| c.look_form.clone()))
        .unwrap_or_default();
    if form.trim().is_empty() {
        layers::set_cast(run, m.character, None, Some("figure"))?;
    }
    Ok(format!(
        "kept {first} ({}) as {}'s look, its hint sheet's form {}\n",
        pose::sha12(&newest.sha256),
        m.character,
        if form.trim().is_empty() {
            "figure"
        } else {
            form.trim()
        }
    ))
}

/// `--look-first CELL` on a run folder: CELL alone with no look, its new
/// picture kept as the character's look, then every other pose of the
/// spec with it as `@look`. With no `paid` it is a dry run of both steps,
/// the second planned as if the first were made, and nothing is written.
pub(crate) fn run_first(run: &Path, m: &Make, paid: Option<&Paid>) -> Outcome {
    let first = m.look_first.unwrap_or("");
    let split = |keep: bool| -> BTreeMap<String, CellSpec> {
        m.spec
            .iter()
            .filter(|(c, _)| (c.as_str() == first) == keep)
            .map(|(c, s)| (c.clone(), s.clone()))
            .collect()
    };
    let (one, rest) = (split(true), split(false));
    // A spec without the first pose goes on from the kept look.
    let stage = if one.is_empty() && m.stage == Stage::Whole {
        Stage::RestOnly
    } else {
        m.stage
    };
    let refuse = |why: String| Outcome {
        json: json!({"problems": [why], "written": false, "sent": false}),
        text: format!("{why}\nnothing sent, nothing written\n"),
        exit: 1,
    };
    if one.is_empty() && stage == Stage::FirstOnly {
        return refuse(format!("--look-first {first}: the spec has no such cell"));
    }
    if rest.is_empty() && stage == Stage::RestOnly {
        return refuse(format!(
            "--rest-only: the spec has no cell but {first}, so there is nothing to make"
        ));
    }
    let first_of = Make {
        spec: &one,
        phase: Phase::First,
        ..*m
    };
    // The others take the look, so they name none and no look features
    // of an older look come back.
    let rest_of = |assumed: bool| Make {
        spec: &rest,
        phase: Phase::Rest { assumed },
        ..*m
    };
    let does_first = stage != Stage::RestOnly;
    let does_rest = stage != Stage::FirstOnly && !rest.is_empty();
    let Some(paid) = paid else {
        let a = does_first.then(|| run_on(run, &first_of, None));
        let b = does_rest.then(|| run_on(run, &rest_of(does_first), None));
        let mut text = String::new();
        if a.is_some() {
            text.push_str(&format!(
                "--look-first: {first} is made first, with no look, and kept as {}'s look\n",
                m.character
            ));
        }
        for (o, head) in [
            (&a, String::new()),
            (
                &b,
                format!(
                    "{} with {first} as their look:\n",
                    if does_first {
                        "Then the others,"
                    } else {
                        "The others,"
                    }
                ),
            ),
        ] {
            if let Some(o) = o {
                text.push_str(&head);
                text.push_str(&o.text);
            }
        }
        if does_first && !does_rest && !rest.is_empty() {
            text.push_str(&format!(
                "--first-only: the other {} of the spec are not made in this run\n",
                rest.len()
            ));
        }
        let credits: u64 = [&a, &b]
            .into_iter()
            .flatten()
            .filter_map(|o| o.json["credits"].as_u64())
            .sum();
        let problems: Vec<Value> = [&a, &b]
            .into_iter()
            .flatten()
            .flat_map(|o| o.json["problems"].as_array().cloned().unwrap_or_default())
            .collect();
        if a.is_some() && b.is_some() {
            text.push_str(&format!(
                "In all {credits} credits ({}) by gp's estimate\n",
                crate::theme_generate::dollars(credits as u32)
            ));
        }
        // Which step the problems are in: the first pose can be made
        // while the others still have some.
        let count = |o: &Option<Outcome>| {
            o.as_ref()
                .and_then(|o| o.json["problems"].as_array().map(Vec::len))
                .unwrap_or(0)
        };
        let (in_first, in_rest) = (count(&a), count(&b));
        if a.is_some() && b.is_some() {
            let others = |n: usize| format!("{n} problem{}", if n == 1 { "" } else { "s" });
            match (in_first, in_rest) {
                (0, 0) => {}
                (0, n) => text.push_str(&format!(
                    "{first} has no problem and can be made now, with --first-only. The {} listed above {} in the other poses: the whole run and --rest-only are refused until {} fixed\n",
                    others(n),
                    if n == 1 { "is" } else { "are" },
                    if n == 1 { "it is" } else { "they are" }
                )),
                (n, 0) => text.push_str(&format!(
                    "The {} listed above {} in the first pose, {first}. The other poses have none\n",
                    others(n),
                    if n == 1 { "is" } else { "are" }
                )),
                (n, k) => text.push_str(&format!(
                    "{first}, the first pose, has {} and the other poses have {}: each list is under its own plan above\n",
                    others(n),
                    others(k)
                )),
            }
        }
        let exit = [&a, &b]
            .into_iter()
            .flatten()
            .map(|o| o.exit)
            .max()
            .unwrap_or(0);
        return Outcome {
            json: json!({
                "look_first": first,
                "first": a.map(|o| o.json),
                "rest": b.map(|o| o.json),
                "credits": credits,
                "problems": problems,
                "first_problems": in_first,
                "rest_problems": in_rest,
                "dry_run": true,
                "written": false,
                "sent": false,
            }),
            text,
            exit,
        };
    };
    let mut text = String::new();
    let mut first_json = Value::Null;
    if does_first {
        // The others' plan first, as if the first were made: a problem
        // of theirs stops the run before the first pose is paid for.
        if does_rest {
            let ahead = plan(run, &rest_of(true), &|_| false);
            let problems = ahead.all_problems();
            if !problems.is_empty() {
                let mut o = stopped(
                    plan_json(&rest_of(true), run, &ahead),
                    plan_text(&rest_of(true), &ahead),
                    &problems,
                    false,
                );
                o.text.push_str(&format!(
                    "These are problems of the other poses, found before {first} was paid for. {first} can be made alone with --first-only\n"
                ));
                return o;
            }
        }
        let o = run_on(run, &first_of, Some(paid));
        if o.exit != 0 {
            return o;
        }
        text.push_str(&o.text);
        first_json = o.json;
        match keep_first(run, m, first) {
            Ok(kept) => text.push_str(&kept),
            Err(e) => {
                text.push_str(&format!("{e}: the rest was not made\n"));
                return Outcome {
                    json: json!({"look_first": first, "first": first_json, "rest": null}),
                    text,
                    exit: 1,
                };
            }
        }
        if !does_rest {
            if !rest.is_empty() {
                text.push_str(&format!(
                    "--first-only: the other {} of the spec are not made. Look at {first} (gp theme pose sheet {} {} {first} -o FILE.png) and at the sheet the others are sent (gp theme pose hint {} {} {first} -o FILE.png), then run this again with --rest-only in place of --first-only\n",
                    rest.len(),
                    m.game,
                    m.theme,
                    m.game,
                    m.theme
                ));
            }
            return Outcome {
                json: json!({"look_first": first, "first": first_json, "rest": null}),
                text,
                exit: 0,
            };
        }
    }
    let more = run_on(run, &rest_of(false), Some(paid));
    text.push_str(&more.text);
    Outcome {
        json: json!({"look_first": first, "first": first_json, "rest": more.json}),
        text,
        exit: more.exit,
    }
}

/// `gp theme pose make`.
pub fn run(paths: &Paths, m: &Make, dry_run: bool, yes: bool) -> Result<Outcome> {
    for (what, name) in [
        ("game", m.game),
        ("theme", m.theme),
        ("character", m.character),
    ] {
        if name.is_empty() || pose::safe(name) != name {
            bail!("{name:?} is no {what}'s name");
        }
    }
    let run = pose::run_dir(&paths.home, m.game, m.theme);
    // Where APPROVE would fit these poses and the board's colour banks,
    // both read as its route reads them.
    let (copy, board) = editor::approve_target(paths, m.game, m.theme);
    let m = &Make {
        copy: copy.as_deref(),
        board: board.as_ref(),
        ..*m
    };
    if dry_run {
        // A dry run makes no run folder from the theme's source: that
        // would be a write.
        if !std::fs::exists(&run).unwrap_or(false) {
            bail!(
                "{} is not there: no run of that theme in this home. A dry run writes nothing, so it does not make one from the theme's source; gp theme pose show {} {} CELL does",
                run.display(),
                m.game,
                m.theme
            );
        }
        return Ok(go(&run, m, None));
    }
    // A paid run: the yes first, as gp theme generate holds it.
    let spend = crate::theme_generate::spend_gate(yes, crate::theme_generate::Person::here())?;
    let Some(port) = serve_port(&paths.home) else {
        bail!(
            "no gp serve runs for this home ({}), and a pose's call is made by the running gp serve: it keeps the table of the poses being made and the run folder's lock. Start gp serve and run this again. Nothing was written and nothing was sent",
            paths.home.display()
        );
    };
    let seeded = crate::theme_pose::seeded(paths, m.game, m.theme, None);
    if !std::fs::exists(&run).unwrap_or(false) {
        bail!("{} is not there: no run of that theme", run.display());
    }
    let serve = Serve {
        port,
        game: m.game.to_owned(),
        theme: m.theme.to_owned(),
    };
    if let crate::theme_generate::Spend::Ask(_) = spend {
        // A person at a terminal: the plan, then their yes.
        let dry = go(&run, m, None);
        if dry.exit != 0 {
            eprint!("{}", dry.text);
            bail!("the plan has problems, and nothing was sent");
        }
        spend.confirm(
            &dry.text,
            &format!(
                "Spend about {} credits ({})?",
                dry.json["credits"],
                crate::theme_generate::dollars(dry.json["credits"].as_u64().unwrap_or(0) as u32)
            ),
        )?;
    }
    let mut o = go(
        &run,
        m,
        Some(&Paid {
            editor: &serve,
            poll: Duration::from_secs(5),
            patience: Duration::from_secs(30 * 60),
        }),
    );
    if let Some(s) = seeded {
        o.text.push_str(&s.words());
        o.text.push('\n');
        o.json["seeded"] = json!(s);
    }
    Ok(o)
}
