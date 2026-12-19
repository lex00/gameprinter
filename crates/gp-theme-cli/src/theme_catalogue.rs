//! `gp theme catalogue`: one row for every picture a theme's art.txt
//! draws, joining what gp already keeps about it (docs/theme-kit.md,
//! "Catalogue"; GitHub issue 116, landing 1).
//!
//! The pictures and their classes are `gp theme element check`'s
//! ([`crate::theme_element::classified`]), a pose's record and recipe are
//! `gp theme pose recipe-check`'s ([`gp_mcp::pose::recipe_check`]), and the
//! prompt layers are [`gp_mcp::layers`]. Nothing is decided here that one
//! of those decides: the catalogue joins them into rows and counts them.
//! It reads only, and runs no script.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use clap::{Args, ValueEnum};
use gp_evidence::Paths;
use gp_mcp::element::{self, Record, Step};
use gp_mcp::{layers, pose};
use gp_theme::pix::Rgba;
use serde::{Deserialize, Serialize};

use crate::Outcome;
use crate::theme_element::{Classes, Classified, class};

/// What a picture is to the theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClassOf {
    /// A pose's picture: fitted from a pose's cell, or a fit's copy of one.
    Pose,
    /// A thing of the game with a look of its own, made by a prompt.
    Item,
    /// A building block: drawn, or made from other pictures by steps or
    /// a script.
    Block,
    /// Adopted as it ships, or with no record.
    Unknown,
}

impl ClassOf {
    const ALL: [ClassOf; 4] = [
        ClassOf::Pose,
        ClassOf::Item,
        ClassOf::Block,
        ClassOf::Unknown,
    ];

    /// The word `--class` and the JSON use.
    pub fn key(self) -> &'static str {
        match self {
            ClassOf::Pose => "pose",
            ClassOf::Item => "item",
            ClassOf::Block => "block",
            ClassOf::Unknown => "unknown",
        }
    }

    fn words(self) -> &'static str {
        match self {
            ClassOf::Block => "building block",
            other => other.key(),
        }
    }
}

/// Whether a picture can be made again from what is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// An approved pose whose recipe lacks nothing, or an element whose
    /// record, run again, gives the file.
    Complete,
    /// An approved pose whose recipe has unknown fields or names a
    /// picture the run no longer has.
    Incomplete,
    /// A record's hash is the file's and the record was not run.
    Recorded,
    /// A record gives other pixels, or its hash is not the file's.
    Differs,
    /// Kept as it ships: gp cannot make it again, and nothing records a
    /// decision to keep it so.
    Adopted,
    /// Adopted, and its record keeps the decision that it stays as it
    /// ships (`[kept]`): counted, not made again.
    Kept,
    /// No record, or a pose that is not approved.
    None,
}

impl State {
    const ALL: [State; 7] = [
        State::Complete,
        State::Incomplete,
        State::Recorded,
        State::Differs,
        State::Adopted,
        State::Kept,
        State::None,
    ];

    /// The word `--state` and the JSON use.
    fn key(self) -> &'static str {
        match self {
            State::Complete => "complete",
            State::Incomplete => "incomplete",
            State::Recorded => "recorded",
            State::Differs => "differs",
            State::Adopted => "adopted",
            State::Kept => "kept",
            State::None => "none",
        }
    }

    fn words(self) -> &'static str {
        match self {
            State::Recorded => "recorded, not rebuilt",
            State::Kept => "kept as shipped",
            other => other.key(),
        }
    }
}

/// What `--group-by` groups the rows by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupBy {
    Class,
    State,
    Scene,
    Character,
}

impl GroupBy {
    fn key(self) -> &'static str {
        match self {
            GroupBy::Class => "class",
            GroupBy::State => "state",
            GroupBy::Scene => "scene",
            GroupBy::Character => "character",
        }
    }
}

#[derive(Args)]
pub struct CatalogueArgs {
    /// The game, by its folder's name in the games checkout.
    game: String,
    /// The theme, by its folder's name in GAME/themes.
    theme: String,
    /// Only the pictures of this class.
    #[arg(long, value_enum, value_name = "CLASS")]
    class: Option<ClassOf>,
    /// Only the pictures in this recipe state.
    #[arg(long, value_enum, value_name = "STATE")]
    state: Option<State>,
    /// Only the pictures with a stale reason: something they were made
    /// from changed since.
    #[arg(long)]
    stale: bool,
    /// List the rows in groups, each with its count.
    #[arg(long, value_enum, value_name = "BY")]
    group_by: Option<GroupBy>,
    /// A copy of the theme's run folder to read the poses from, in place
    /// of $GP_HOME/work/theme-runs/GAME/THEME.
    #[arg(long, value_name = "DIR")]
    run: Option<PathBuf>,
    /// The theme's source folder, in place of GAME/themes/THEME-src.
    #[arg(long, value_name = "DIR")]
    src: Option<PathBuf>,
    /// The theme's theme/ folder (art.txt and the pictures), in place of
    /// GAME/themes/THEME/theme.
    #[arg(long, value_name = "DIR")]
    theme_dir: Option<PathBuf>,
}

/// Where a picture's pixels came from, as its record or recipe says.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Source {
    /// `prompt`, `script`, `steps`, `adopted` or `none`.
    kind: String,
    /// A prompt's model; `unknown` where nothing recorded it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    model: String,
    /// Whether a prompt's words are kept.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    prompt_kept: bool,
    /// A script step's run words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    script: String,
    /// How the picture starts (`drawn`, `derived`) and each closed step.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    steps: Vec<String>,
    /// Why an adopted picture can't be made again.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    why: String,
    /// What an adopted record says made it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    made_by: String,
}

impl Source {
    fn none() -> Self {
        Source {
            kind: "none".to_owned(),
            ..Source::default()
        }
    }

    fn words(&self) -> String {
        let steps = || self.steps.join(", ");
        match self.kind.as_str() {
            "prompt" => format!(
                "model {}, prompt {}{}",
                self.model,
                if self.prompt_kept { "kept" } else { "not kept" },
                if self.steps.is_empty() {
                    String::new()
                } else {
                    format!(", then {}", steps())
                }
            ),
            "script" => format!(
                "script `{}`{}",
                self.script,
                if self.steps.is_empty() {
                    String::new()
                } else {
                    format!(", with {}", steps())
                }
            ),
            "steps" => format!("steps only ({})", steps()),
            "adopted" => format!(
                "adopted ({}){}",
                self.why,
                if self.made_by.is_empty() {
                    String::new()
                } else {
                    format!(", made by {}", self.made_by)
                }
            ),
            _ => "none".to_owned(),
        }
    }
}

/// One picture file the theme's art.txt draws.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Row {
    file: String,
    /// Its width and height; None when the file is not there or is no
    /// picture gp reads.
    size: Option<[u32; 2]>,
    /// The file's sha256 now; None when the file is not there.
    sha256: Option<String>,
    class: ClassOf,
    /// What decided the class.
    class_by: String,
    /// The pose it is a picture of, by its cell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pose: Option<String>,
    /// The element whose record names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    element: Option<String>,
    /// The pose's character; empty for an element.
    character: String,
    /// The scene of the prompt layers the pose or the element belongs to.
    scene: String,
    source: Source,
    state: State,
    /// The class `gp theme element check` gives the file.
    check: String,
    /// What the state rests on, in words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    detail: Vec<String>,
    /// The fields of a recipe or a prompt source that say `unknown`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    unknown: Vec<String>,
    /// What changed since the picture was made or approved.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    stale: Vec<String>,
    /// What the catalogue could not tell about staleness, and why.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    untold: Vec<String>,
    /// What it is made from: inputs, references, layers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    made_from: Vec<String>,
    /// The art.txt lines that name it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    feeds: Vec<String>,
    /// The elements and poses that take it as an input or a reference.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    used_by: Vec<String>,
    approved: bool,
    /// When it was approved, in ms since the epoch; 0 when not kept.
    approved_ms: u64,
    /// An approved pose whose recipe lacks gp's version and nothing else
    /// ([`LACKS_ONLY_GP`]): still incomplete, and counted apart.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    lacks_only_gp: bool,
    /// An approved pose whose record keeps the decision that its approved
    /// picture stays (`[kept]`, `gp theme pose keep`), while the decision
    /// stands ([`pose::standing`]): `detail` has its words.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    kept_approved: bool,
    /// Such a pose whose recipe is incomplete only by fields that say
    /// `unknown` (more than gp's version): the decision settles them, so
    /// it is counted done where a stage asks for a complete recipe. Never
    /// one whose recipe names a picture the run no longer has.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    recipe_kept: bool,
    /// What changed under such a pose before its decision, which the
    /// decision was made against: what `stale` would hold without it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    kept_stale: Vec<String>,
}

/// How a pose's row begins the line of a decision that stands, as an
/// element kept as shipped has one.
pub const KEPT_AS_APPROVED: &str = "kept as approved by decision";

/// A pose's decision on its row, once the row's state and stale reasons
/// are read: while it stands its words are in `detail`, the stale reasons
/// it was made against move to `kept_stale`, and `recipe_kept` says
/// whether it settles the recipe (`missing`: the recipe names a picture
/// the run no longer has, which no decision settles). One that fell
/// because something changed after it puts that first in `stale`, saying
/// the decision was made against the earlier one; one about another
/// picture than the pose's approved one is said in `detail` and counts
/// for nothing.
fn pose_decision(row: &mut Row, s: Option<&pose::Standing>, missing: bool) {
    let Some(s) = s else {
        return;
    };
    let d = &s.decision;
    if s.stands() {
        row.detail
            .push(format!("{KEPT_AS_APPROVED}, {}", d.words()));
        row.kept_approved = true;
        row.recipe_kept = row.state == State::Incomplete && !row.lacks_only_gp && !missing;
        row.kept_stale = std::mem::take(&mut row.stale);
    } else if s.other_picture {
        row.detail.push(format!(
            "a decision to keep its approved picture, by {} on {}, no longer applies: {}",
            d.by,
            d.at,
            s.fallen.join("; ")
        ));
    } else {
        let mut stale: Vec<String> = s
            .fallen
            .iter()
            .map(|f| {
                format!(
                    "{f}; the decision by {} on {} to keep its approved picture was made against the earlier one, and no longer counts",
                    d.by, d.at
                )
            })
            .collect();
        stale.append(&mut row.stale);
        row.stale = stale;
    }
}

/// The note on a pose whose recipe has every field but gp's version and
/// still has every picture it names. A candidate made before gp kept its
/// version never recorded it and nothing can fill it in, while all the
/// call was sent is kept, so such a pose is counted as one that can be
/// made again, apart from the complete ones and with these words (GitHub
/// issue 116, landing 2; `gp progress GAME/THEME` counts by the same
/// rule).
pub(crate) const LACKS_ONLY_GP: &str = "its recipe lacks only gp's version, which a candidate made before gp kept it never recorded: counted as one that can be made again, apart from the complete ones";

/// One group of `--group-by`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Group {
    key: String,
    files: Vec<String>,
}

/// What `gp theme catalogue` says: its JSON, and all its text is made of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Report {
    theme: PathBuf,
    src: PathBuf,
    /// The run folder the poses were read from.
    run: Option<PathBuf>,
    /// Why no run folder was read, when none was.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    run_note: String,
    /// Where that run folder is: `source` (the theme's source folder's
    /// pose-run), `home` (the theme has none there) or `named` (--run).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    run_place: String,
    /// One line when the source's pose run was read and the home's run
    /// folder has more approved poses than it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    source_behind: String,
    /// How many pictures art.txt draws, before any filter.
    pictures: usize,
    by_class: BTreeMap<String, usize>,
    by_state: BTreeMap<String, usize>,
    /// How many can be made again from what is kept: the complete ones.
    remake: usize,
    /// How many more are poses whose recipe lacks only gp's version
    /// ([`LACKS_ONLY_GP`]).
    #[serde(default)]
    remake_noted: usize,
    /// How many are adopted pictures kept as shipped by a decision their
    /// record keeps ([`State::Kept`]): counted, and not made again.
    #[serde(default)]
    kept: usize,
    /// How many poses of the run have a record that keeps a decision that
    /// the approved picture stays (`[kept]`, `gp theme pose keep`),
    /// standing or not, whether or not art.txt draws a picture of theirs:
    /// 0 when no run folder was read.
    #[serde(default)]
    pose_decisions: usize,
    /// How many of those decisions no longer stand ([`pose::standing`]).
    #[serde(default)]
    pose_decisions_fallen: usize,
    /// The filters given, in words; empty with none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    filters: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    group_by: Option<GroupBy>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    groups: Vec<Group>,
    /// The rows the filters leave.
    rows: Vec<Row>,
    /// What is wrong with the element records, as `check` lists it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    problems: Vec<String>,
}

fn short(sha: &str) -> &str {
    gp_mcp::pose::sha12(sha)
}

/// A time in ms since the epoch as `2026-12-02 14:05 UTC`.
pub(crate) fn when(ms: u64) -> String {
    let secs = ms / 1000;
    let (days, rest) = ((secs / 86_400) as i64, secs % 86_400);
    // Days since 1970-01-01 to a date of the Gregorian calendar.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, (mp + 2) % 12 + 1);
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        rest / 3600,
        rest % 3600 / 60
    )
}

/// The place a run folder read without `--run` is: the theme's source.
pub const PLACE_SOURCE: &str = "source";
/// The place a run folder read without `--run` is: the home.
pub const PLACE_HOME: &str = "home";
/// The place of a run folder `--run` names.
pub(crate) const PLACE_NAMED: &str = "named";

/// What a reader says when it read the poses in the home: the theme's
/// source keeps no pose run, so nothing read is in the games repo.
pub(crate) fn home_words(run: &Path, src_run: &Path) -> String {
    format!(
        "the poses were read in the home's run folder, {}: the theme's source keeps no pose run ({} is not there), so no pose of the theme has landed and none of this is in the games repo",
        run.display(),
        src_run.display()
    )
}

/// The run folder the poses are read from, with its place: the copy
/// named, else the one the theme's source folder keeps (`pose-run`),
/// which is the truth for approved poses and their decisions (GitHub
/// issue 129), else the home's, for a theme no pose of which has landed.
/// None, with why, when there is none.
pub(crate) fn run_of(
    paths: &Paths,
    game: &str,
    theme: &str,
    named: Option<&PathBuf>,
    src: &Path,
) -> (Option<PathBuf>, String, &'static str) {
    let there = |p: &Path| fs::exists(p).unwrap_or(false);
    if let Some(d) = named {
        return if there(d) {
            (Some(d.clone()), String::new(), PLACE_NAMED)
        } else {
            (None, format!("{} is not there", d.display()), "")
        };
    }
    let home = pose::run_dir(&paths.home, game, theme);
    let copy = pose::source_run(src);
    if pose::has_source_run(src) {
        (Some(copy), String::new(), PLACE_SOURCE)
    } else if there(&home) {
        (Some(home), String::new(), PLACE_HOME)
    } else {
        (
            None,
            format!("neither {} nor {} is there", copy.display(), home.display()),
            "",
        )
    }
}

/// The file of the theme an input's `from` names, when it names one.
fn theme_file(from: &str) -> Option<&str> {
    match from.split_once(':')? {
        ("theme", f) => Some(f),
        ("element", rest) => rest.split_once('#').map(|(_, f)| f),
        _ => None,
    }
}

/// The pose's cell an input's `from` names (`pose:CELL@SHA`).
fn pose_cell(from: &str) -> Option<&str> {
    from.strip_prefix("pose:")?.split_once('@').map(|(c, _)| c)
}

/// Every `from` a record takes a picture by: its derived inputs, its
/// prompt's references and its script steps' declared inputs.
pub fn froms(r: &Record) -> Vec<(String, &str)> {
    takes(r).into_iter().map(|(w, f, _)| (w, f)).collect()
}

/// [`froms`], each with the sha256 the record keeps for the picture it
/// took (`unknown` where it kept none).
pub fn takes(r: &Record) -> Vec<(String, &str, &str)> {
    let mut out: Vec<(String, &str, &str)> = Vec::new();
    match &r.source {
        element::Source::Derived(d) => out.extend(d.inputs.iter().map(|i| {
            (
                format!("input {}", i.name),
                i.from.as_str(),
                i.sha256.as_str(),
            )
        })),
        element::Source::Prompt(p) => out.extend(
            p.references
                .iter()
                .map(|x| (format!("@{}", x.tag), x.from.as_str(), x.sha256.as_str())),
        ),
        _ => {}
    }
    for s in &r.steps {
        if let Step::Script { inputs, .. } = s {
            out.extend(
                inputs
                    .iter()
                    .filter(|i| !i.from.starts_with("picture:"))
                    .map(|i| {
                        (
                            format!("script input {}", i.name),
                            i.from.as_str(),
                            i.sha256.as_str(),
                        )
                    }),
            );
        }
    }
    out
}

/// The source of an element's record, and the fields of a prompt source
/// that say `unknown`.
fn element_source(r: &Record) -> (Source, Vec<String>) {
    let script = r.steps.iter().find_map(|s| match s {
        Step::Script { run, .. } => Some(run.join(" ")),
        _ => None,
    });
    let closed = || {
        r.steps
            .iter()
            .filter(|s| !matches!(s, Step::Script { .. }))
            .map(|s| s.op().to_owned())
    };
    match &r.source {
        element::Source::Adopted(a) => (
            Source {
                kind: "adopted".to_owned(),
                why: a.why.word().to_owned(),
                made_by: a.made_by.clone(),
                ..Source::default()
            },
            Vec::new(),
        ),
        element::Source::Prompt(p) => {
            let fields = [
                ("model", &p.model),
                ("ratio", &p.ratio),
                ("quality", &p.quality),
                ("prompt", &p.prompt),
                ("call", &p.call),
                ("result", &p.result),
            ];
            (
                Source {
                    kind: "prompt".to_owned(),
                    model: p.model.clone(),
                    prompt_kept: p.prompt != element::UNKNOWN && !p.prompt.is_empty(),
                    steps: closed().collect(),
                    script: script.unwrap_or_default(),
                    ..Source::default()
                },
                fields
                    .iter()
                    .filter(|(_, v)| v.as_str() == element::UNKNOWN)
                    .map(|(n, _)| (*n).to_owned())
                    .collect(),
            )
        }
        other => (
            Source {
                kind: if script.is_some() { "script" } else { "steps" }.to_owned(),
                script: script.unwrap_or_default(),
                steps: std::iter::once(other.kind().to_owned())
                    .chain(closed())
                    .collect(),
                ..Source::default()
            },
            Vec::new(),
        ),
    }
}

/// An element's class: what its record says, else what its source is.
pub fn element_class(r: &Record) -> (ClassOf, String) {
    let said = |c: element::Class| match c {
        element::Class::Item => ClassOf::Item,
        element::Class::Block => ClassOf::Block,
    };
    match (r.class, &r.source) {
        (Some(c), _) => (said(c), "its record says so".to_owned()),
        (None, element::Source::Prompt(_)) => (ClassOf::Item, "its source is a prompt".to_owned()),
        (None, element::Source::Adopted(_)) => (
            ClassOf::Unknown,
            "adopted, and its record names no class".to_owned(),
        ),
        (None, s) => (ClassOf::Block, format!("its source is {}", s.kind())),
    }
}

/// What changed under an approved pose since its picture was made, and
/// what could not be told: each shared layer the recipe names by version
/// against the run's words now, and the look it was sent against the
/// picture that pose has picked now.
fn pose_stale(run: &Path, cell: &str, a: &pose::ApprovedRecipe) -> (Vec<String>, Vec<String>) {
    let (mut stale, mut untold) = (Vec::new(), Vec::new());
    match &a.layers {
        pose::Kept::Is(named) => {
            let now = layers::read(run);
            if now.is_none() && !named.is_empty() {
                untold.push(format!(
                    "whether a shared layer changed: {} keeps no prompt layers now (prompts/theme.toml)",
                    run.display()
                ));
            }
            for v in named {
                let Some(l) = &now else { break };
                let kept = layers::history(run, Some(&v.layer))
                    .iter()
                    .any(|h| h.sha256 == v.sha256 || pose::sha_of(h.text.trim()) == v.sha256);
                let kept = if kept {
                    "the layers' history keeps the recipe's words"
                } else {
                    "the layers' history does not keep the recipe's words"
                };
                match layers::text_of(l, &v.layer) {
                    Some(t) if pose::sha_of(t.trim()) == v.sha256 => {}
                    Some(t) => stale.push(format!(
                        "layer {} changed since its approved picture: the recipe names {}, now {}; {kept}",
                        v.layer,
                        short(&v.sha256),
                        short(&pose::sha_of(t.trim()))
                    )),
                    None => stale.push(format!(
                        "layer {} is no longer in the run's layers: the recipe names {}; {kept}",
                        v.layer,
                        short(&v.sha256)
                    )),
                }
            }
        }
        k if k.is_unknown() => {
            untold.push("whether a shared layer changed: the recipe's layers are unknown".into());
        }
        _ => {}
    }
    match &a.references {
        pose::Kept::Is(sent) => {
            for x in sent.iter().filter(|x| x.from == "look") {
                match pose::read(run, &x.pose).filter(|l| !l.picked.is_empty()) {
                    Some(l) if l.picked == x.candidate => {}
                    Some(l) => stale.push(format!(
                        "its look, pose {}, has another picked picture: the recipe names {}, now {}",
                        x.pose,
                        short(&x.candidate),
                        short(&l.picked)
                    )),
                    None => untold.push(format!(
                        "whether its look changed: the run keeps no picked picture of pose {}",
                        x.pose
                    )),
                }
                if let Some(now) = pose::look_of(run, cell).filter(|n| *n != x.pose) {
                    stale.push(format!(
                        "its look is now pose {now}: the recipe names pose {}",
                        x.pose
                    ));
                }
            }
        }
        k if k.is_unknown() => untold
            .push("whether its look anchor changed: the recipe's references are unknown".into()),
        _ => {}
    }
    (stale, untold)
}

/// A pose's row: its record, its recipe as `recipe-check` reads it, and
/// what changed since.
fn pose_row(
    row: &mut Row,
    run: Option<&Path>,
    run_note: &str,
    checked: &[pose::Checked],
    followers: &BTreeMap<String, Vec<String>>,
) {
    row.source = Source::none();
    row.state = State::None;
    let Some(cell) = row.pose.clone() else {
        row.untold.push(
            "which pose it is a copy of: made-from.txt names no cell for it, and no pose's picture has its bytes"
                .to_owned(),
        );
        return;
    };
    let Some(run) = run else {
        row.untold.push(format!(
            "anything of pose {cell}: no run folder was read ({run_note})"
        ));
        return;
    };
    let Some(r) = pose::read(run, &cell) else {
        row.detail
            .push(format!("the run keeps no record of pose {cell}"));
        return;
    };
    row.character = match &r.layers {
        Some(l) if !l.character.is_empty() => l.character.clone(),
        _ => r.character.clone(),
    };
    row.scene = r
        .layers
        .as_ref()
        .map(|l| l.scene.clone())
        .unwrap_or_default();
    row.used_by.extend(
        followers
            .get(&cell)
            .into_iter()
            .flatten()
            .map(|f| format!("pose {f} (takes its look)")),
    );
    if !r.approved {
        row.detail.push(format!("pose {cell} is not approved"));
        return;
    }
    row.approved = true;
    row.approved_ms = r.approved_ms;
    let decision = pose::standing(run, &r);
    let Some(a) = &r.approved_recipe else {
        row.state = State::Incomplete;
        row.source = Source {
            kind: "prompt".to_owned(),
            model: pose::UNKNOWN.to_owned(),
            prompt_kept: !r.approved_prompt.is_empty(),
            ..Source::default()
        };
        row.unknown
            .push("every field: the record has no recipe".to_owned());
        row.untold.push(
            "whether a shared layer or its look changed: its record keeps no recipe".to_owned(),
        );
        pose_decision(row, decision.as_ref(), false);
        return;
    };
    row.source = Source {
        kind: "prompt".to_owned(),
        model: a.model.clone(),
        prompt_kept: a.prompt != pose::UNKNOWN && !a.prompt.is_empty(),
        ..Source::default()
    };
    row.made_from.extend(
        a.references
            .get()
            .into_iter()
            .flatten()
            .map(pose::SentRef::words),
    );
    row.made_from.extend(
        a.layers
            .get()
            .into_iter()
            .flatten()
            .map(|v| format!("layer {} (sha256 {})", v.layer, short(&v.sha256))),
    );
    match checked.iter().find(|c| c.cell == cell) {
        Some(c) => {
            row.state = if c.complete() {
                State::Complete
            } else {
                State::Incomplete
            };
            row.unknown.clone_from(&c.unknown);
            row.detail
                .extend(c.missing.iter().map(|m| format!("no longer there: {m}")));
            row.lacks_only_gp = c.recipe && c.missing.is_empty() && c.unknown == ["gp"];
        }
        None => row.state = State::Incomplete,
    }
    let (stale, untold) = pose_stale(run, &cell, a);
    row.stale.extend(stale);
    row.untold.extend(untold);
    let missing = checked
        .iter()
        .any(|c| c.cell == cell && !c.missing.is_empty());
    pose_decision(row, decision.as_ref(), missing);
}

/// An element's row: its record's source, the state `check` gives the
/// file, and what changed since its build.
fn element_row(row: &mut Row, p: &Classified, r: &Record, c: &Classes) {
    let (source, unknown) = element_source(r);
    row.source = source;
    row.unknown = unknown;
    (row.class, row.class_by) = element_class(r);
    row.scene.clone_from(&r.scene);
    row.made_from = froms(r)
        .into_iter()
        .map(|(name, from)| format!("{name} from {from}"))
        .collect();
    let mine = format!("{}: ", r.id);
    let now = match &p.sha256 {
        Some(s) => short(s).to_owned(),
        None => "not there".to_owned(),
    };
    let recorded = short(p.recorded.as_deref().unwrap_or("")).to_owned();
    row.state = match p.class {
        class::RECIPE => State::Complete,
        class::DIFFERS => {
            row.detail.extend(p.differs.clone());
            State::Differs
        }
        // A script is not run here. Its record counts as one that gives
        // the file exactly while a run's proof holds (crate::theme_proof),
        // whatever hash the record keeps: the proof names the file's own.
        class::RECORDED | class::CHANGED if p.script_not_run && p.proved.is_some() => {
            row.detail.push(format!(
                "its script was not run here: a run of gp theme element check --run-scripts proved it equal {}, and its record, scripts, inputs and files are as they were then",
                p.proved.as_deref().unwrap_or_default()
            ));
            State::Complete
        }
        class::RECORDED => match p.script_not_run {
            true => {
                row.detail.push(
                    "its script was not run: gp theme element check --run-scripts runs it"
                        .to_owned(),
                );
                row.detail.extend(
                    p.proof_stale
                        .iter()
                        .map(|s| format!("its proof is stale: {s}")),
                );
                State::Recorded
            }
            false => {
                row.detail.push("its record could not be built".to_owned());
                State::Recorded
            }
        },
        class::CHANGED => {
            row.detail.push(format!(
                "the file's bytes are not the record's (recorded {recorded}, the file is {now}), and its record was not run"
            ));
            row.detail.extend(
                p.proof_stale
                    .iter()
                    .map(|s| format!("its proof is stale: {s}")),
            );
            State::Differs
        }
        class::ADOPTED_CHANGED => {
            row.stale.push(format!(
                "the file changed since it was adopted: recorded {recorded}, the file is {now}"
            ));
            State::Adopted
        }
        // The decision holds for the file as the record names it, which
        // `adopted` says it still is: a changed one is the arm above.
        class::ADOPTED => match &r.kept {
            Some(k) => {
                row.detail
                    .push(format!("kept as shipped by decision, {}", k.words()));
                State::Kept
            }
            None => State::Adopted,
        },
        _ => State::None,
    };
    row.detail.extend(
        c.problems
            .iter()
            .filter_map(|l| l.strip_prefix(&mine))
            .filter(|l| l.starts_with("can't be built"))
            .map(str::to_owned),
    );
    row.stale.extend(
        c.since
            .iter()
            .filter_map(|l| l.strip_prefix(&mine))
            .map(str::to_owned),
    );
    if let Some(a) = &r.approved {
        row.approved = true;
        row.approved_ms = a.at_ms;
        if let Some(o) = a.outputs.iter().find(|o| o.file == p.file)
            && p.sha256.as_deref() != Some(o.sha256.as_str())
        {
            row.stale.push(format!(
                "the file is not the approved one: approved {}, the file is {now}",
                short(&o.sha256)
            ));
        }
    }
}

/// Every row of a theme, unfiltered.
fn rows(c: &Classes, run: Option<&Path>, run_note: &str) -> Vec<Row> {
    let checked = run.map(pose::recipe_check).unwrap_or_default();
    // A fit's copy with no cell of its own is the pose's whose picture
    // has its bytes.
    let by_bytes: BTreeMap<&str, &str> = c
        .pictures
        .iter()
        .filter_map(|p| Some((p.sha256.as_deref()?, p.cell.as_deref()?)))
        .collect();
    let cell_of = |p: &Classified| -> Option<String> {
        p.cell.clone().or_else(|| {
            let sha = p.sha256.as_deref()?;
            by_bytes.get(sha).map(|c| (*c).to_owned())
        })
    };
    // Every look anchor of the run with its followers, read in one pass
    // (asked a pose at a time, each pose read every other pose's files:
    // GitHub issue 230).
    let followers: BTreeMap<String, Vec<String>> = run.map(pose::followers_all).unwrap_or_default();
    c.pictures
        .iter()
        .map(|p| {
            let mut row = Row {
                file: p.file.clone(),
                // From the file's header: no picture is decoded for it.
                size: Rgba::size_of(&c.theme.join(&p.file))
                    .ok()
                    .map(|(w, h)| [w, h]),
                sha256: p.sha256.clone(),
                class: ClassOf::Unknown,
                class_by: "no record".to_owned(),
                pose: None,
                element: p.element.clone(),
                character: String::new(),
                scene: String::new(),
                source: Source::none(),
                state: State::None,
                check: p.class.to_owned(),
                detail: Vec::new(),
                unknown: Vec::new(),
                stale: Vec::new(),
                untold: Vec::new(),
                made_from: Vec::new(),
                feeds: p.feeds.clone(),
                used_by: Vec::new(),
                approved: false,
                approved_ms: 0,
                lacks_only_gp: false,
                kept_approved: false,
                recipe_kept: false,
                kept_stale: Vec::new(),
            };
            let record = p
                .element
                .as_ref()
                .and_then(|id| c.records.iter().find(|r| &r.id == id));
            if p.class == class::POSE {
                row.class = ClassOf::Pose;
                row.class_by = "a pose's picture".to_owned();
                row.pose = cell_of(p);
                pose_row(&mut row, run, run_note, &checked, &followers);
            } else if let Some(r) = record {
                element_row(&mut row, p, r, c);
            }
            // The elements that take this picture, or its pose's, as an
            // input or a reference.
            for r in c
                .records
                .iter()
                .filter(|r| Some(&r.id) != p.element.as_ref())
            {
                let takes = froms(r).iter().any(|(_, from)| {
                    theme_file(from) == Some(p.file.as_str())
                        || (row.pose.is_some() && pose_cell(from) == row.pose.as_deref())
                });
                if takes {
                    row.used_by.push(format!("element {}", r.id));
                }
            }
            row
        })
        .collect()
}

/// A row's key in a grouping, and its place among the groups.
fn group_key(by: GroupBy, r: &Row) -> (usize, String) {
    let named = |s: &str, none: &str| {
        if s.is_empty() {
            (1, none.to_owned())
        } else {
            (0, s.to_owned())
        }
    };
    match by {
        GroupBy::Class => (r.class as usize, r.class.words().to_owned()),
        GroupBy::State => (r.state as usize, r.state.words().to_owned()),
        GroupBy::Scene => named(&r.scene, "no scene"),
        GroupBy::Character => named(&r.character, "no character"),
    }
}

fn groups(by: GroupBy, rows: &[Row]) -> Vec<Group> {
    let mut of: BTreeMap<(usize, String), Vec<String>> = BTreeMap::new();
    for r in rows {
        of.entry(group_key(by, r)).or_default().push(r.file.clone());
    }
    of.into_iter()
        .map(|((_, key), files)| Group { key, files })
        .collect()
}

/// One row as text: a line of the file, its size, class and state, then a
/// line for each thing known of it.
fn row_text(r: &Row) -> String {
    let mut t = format!(
        "{}  {}  {}  {}\n",
        r.file,
        match r.size {
            Some([w, h]) => format!("{w}x{h}"),
            None => "no picture".to_owned(),
        },
        r.class.words(),
        r.state.words()
    );
    let mut line = |label: &str, words: String| t.push_str(&format!("  {label}: {words}\n"));
    line(
        "sha256",
        match &r.sha256 {
            Some(s) => short(s).to_owned(),
            None => "the file is not there".to_owned(),
        },
    );
    line("class by", r.class_by.clone());
    let mut owner: Vec<String> = Vec::new();
    owner.extend(r.pose.iter().map(|c| format!("pose {c}")));
    owner.extend(r.element.iter().map(|e| format!("element {e}")));
    if !r.character.is_empty() {
        owner.push(format!("character {}", r.character));
    }
    if !r.scene.is_empty() {
        owner.push(format!("scene {}", r.scene));
    }
    line(
        "owner",
        if owner.is_empty() {
            "none".to_owned()
        } else {
            owner.join(", ")
        },
    );
    line("source", r.source.words());
    line("element check", r.check.clone());
    if !r.detail.is_empty() {
        line("state", r.detail.join("; "));
    }
    if !r.unknown.is_empty() {
        line("unknown", r.unknown.join(", "));
    }
    if r.lacks_only_gp {
        line("note", LACKS_ONLY_GP.to_owned());
    }
    line(
        "approved",
        match (r.approved, r.approved_ms) {
            (false, _) => "no".to_owned(),
            (true, 0) => "yes, when was not kept".to_owned(),
            (true, ms) => when(ms),
        },
    );
    if !r.made_from.is_empty() {
        line("made from", r.made_from.join("; "));
    }
    if !r.feeds.is_empty() {
        line("feeds", r.feeds.join("; "));
    }
    if !r.used_by.is_empty() {
        line("used by", r.used_by.join("; "));
    }
    for s in &r.stale {
        line("stale", s.clone());
    }
    for s in &r.kept_stale {
        line("decided against", s.clone());
    }
    for s in &r.untold {
        line("could not tell", s.clone());
    }
    t
}

/// The head line that counts the poses kept as approved by decision:
/// `all` poses whose record keeps one, and how many of those decisions
/// stand no longer (`fallen`).
fn pose_decisions_line(all: usize, fallen: usize) -> String {
    format!(
        "{all} {} kept as approved by decision; {fallen} of those decisions no longer {}\n",
        if all == 1 { "pose" } else { "poses" },
        if fallen == 1 { "stands" } else { "stand" }
    )
}

/// What `gp theme catalogue` prints.
fn text(rep: &Report) -> String {
    let n = |m: &BTreeMap<String, usize>, k: &str| m.get(k).copied().unwrap_or(0);
    let mut t = format!(
        "{} {} art.txt draws\n",
        rep.pictures,
        if rep.pictures == 1 {
            "picture"
        } else {
            "pictures"
        }
    );
    t.push_str(&format!(
        "by class: {}\n",
        ClassOf::ALL
            .iter()
            .map(|c| format!("{} {}", n(&rep.by_class, c.key()), c.words()))
            .collect::<Vec<_>>()
            .join("; ")
    ));
    t.push_str(&format!(
        "by recipe state: {}\n",
        State::ALL
            .iter()
            .map(|s| format!("{} {}", n(&rep.by_state, s.key()), s.words()))
            .collect::<Vec<_>>()
            .join("; ")
    ));
    t.push_str(&format!(
        "{} of {} pictures can be made again from what is kept\n",
        rep.remake, rep.pictures
    ));
    t.push_str(&format!(
        "{} of {} counting the {} whose recipe lacks only gp's version, which older candidates never recorded\n",
        rep.remake + rep.remake_noted,
        rep.pictures,
        match rep.remake_noted {
            1 => "1 pose's picture".to_owned(),
            n => format!("{n} poses' pictures"),
        }
    ));
    t.push_str(&format!("{} kept as shipped by decision\n", rep.kept));
    t.push_str(&pose_decisions_line(
        rep.pose_decisions,
        rep.pose_decisions_fallen,
    ));
    t.push_str(&match &rep.run {
        Some(run) if rep.run_place == PLACE_HOME => format!(
            "poses read from {}\n{}\n",
            run.display(),
            home_words(run, &pose::source_run(&rep.src))
        ),
        // The source is read though the home has approved more.
        Some(run) if !rep.source_behind.is_empty() => {
            format!("poses read from {}\n{}\n", run.display(), rep.source_behind)
        }
        Some(run) => format!("poses read from {}\n", run.display()),
        None => format!(
            "no run folder was read, so nothing is known of the poses: {}\n",
            rep.run_note
        ),
    });
    if !rep.filters.is_empty() {
        t.push_str(&format!(
            "showing {} of {}: {}\n",
            rep.rows.len(),
            rep.pictures,
            rep.filters.join(", ")
        ));
    }
    match rep.group_by {
        None => {
            for r in &rep.rows {
                t.push('\n');
                t.push_str(&row_text(r));
            }
        }
        Some(by) => {
            for g in &rep.groups {
                t.push_str(&format!("\n{} {}: {}\n", by.key(), g.key, g.files.len()));
                for r in rep.rows.iter().filter(|r| g.files.contains(&r.file)) {
                    t.push('\n');
                    t.push_str(&row_text(r));
                }
            }
        }
    }
    if !rep.problems.is_empty() {
        t.push_str("\nrecords with something wrong:\n");
        rep.problems
            .iter()
            .for_each(|l| t.push_str(&format!("  {l}\n")));
    }
    t
}

pub fn run(a: &CatalogueArgs, paths: &Paths) -> Result<Outcome> {
    let c =
        crate::theme_element::classified(&a.game, &a.theme, a.theme_dir.as_ref(), a.src.as_ref())?;
    let (run, run_note, run_place) = run_of(paths, &a.game, &a.theme, a.run.as_ref(), &c.src);
    let all = rows(&c, run.as_deref(), &run_note);
    let source_behind = match &run {
        Some(r) if run_place == PLACE_SOURCE => {
            pose::source_behind_words(r, &pose::run_dir(&paths.home, &a.game, &a.theme))
                .unwrap_or_default()
        }
        _ => String::new(),
    };
    let decisions = run.as_deref().map(pose::decisions).unwrap_or_default();
    let by_class = ClassOf::ALL
        .iter()
        .map(|k| {
            (
                k.key().to_owned(),
                all.iter().filter(|r| r.class == *k).count(),
            )
        })
        .collect();
    let by_state = State::ALL
        .iter()
        .map(|k| {
            (
                k.key().to_owned(),
                all.iter().filter(|r| r.state == *k).count(),
            )
        })
        .collect();
    let mut filters = Vec::new();
    filters.extend(a.class.map(|k| format!("class {}", k.words())));
    filters.extend(a.state.map(|s| format!("state {}", s.words())));
    filters.extend(a.stale.then(|| "stale".to_owned()));
    let shown: Vec<Row> = all
        .iter()
        .filter(|r| a.class.is_none_or(|k| r.class == k))
        .filter(|r| a.state.is_none_or(|s| r.state == s))
        .filter(|r| !a.stale || !r.stale.is_empty())
        .cloned()
        .collect();
    let rep = Report {
        theme: c.theme.clone(),
        src: c.src.clone(),
        run,
        run_note,
        run_place: run_place.to_owned(),
        source_behind,
        pictures: all.len(),
        by_class,
        by_state,
        remake: all.iter().filter(|r| r.state == State::Complete).count(),
        remake_noted: all.iter().filter(|r| r.lacks_only_gp).count(),
        kept: all.iter().filter(|r| r.state == State::Kept).count(),
        pose_decisions: decisions.len(),
        pose_decisions_fallen: decisions.iter().filter(|(_, s)| !s.stands()).count(),
        filters,
        group_by: a.group_by,
        groups: a.group_by.map(|by| groups(by, &shown)).unwrap_or_default(),
        rows: shown,
        problems: c.problems.clone(),
    };
    let text = text(&rep);
    Ok(Outcome::ok(serde_json::to_value(&rep)?, text))
}

/// The whole catalogue of a theme as its JSON, no filter and no grouping,
/// from the folders named: what a reader inside gp asks its questions of
/// (crate::theme_ladder). `run` None finds the run folder as the command
/// does.
pub fn read(
    paths: &Paths,
    game: &str,
    theme: &str,
    theme_dir: &Path,
    src: &Path,
    run: Option<&Path>,
) -> Result<serde_json::Value> {
    let a = CatalogueArgs {
        game: game.to_owned(),
        theme: theme.to_owned(),
        class: None,
        state: None,
        stale: false,
        group_by: None,
        run: run.map(Path::to_owned),
        src: Some(src.to_owned()),
        theme_dir: Some(theme_dir.to_owned()),
    };
    Ok(self::run(&a, paths)?.json)
}

#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
pub mod tests {
    use std::collections::BTreeMap;

    use gp_mcp::element::{Adopted, Approved, ApprovedOutput, Derived, Input, Output, Prompt};
    use gp_mcp::layers::LayerVersion;
    use gp_mcp::pose::{ApprovedRecipe, Kept, Placed, SentRef};

    use super::*;
    use crate::theme_element::ElementCmd;

    pub(crate) fn paths(d: &Path) -> Paths {
        let home = d.join("home");
        Paths {
            store: home.join("store"),
            roms: home.join("roms"),
            home,
        }
    }

    /// A PNG of one colour, `w` by `h`; its bytes' sha256.
    pub(crate) fn png(p: &Path, w: u32, h: u32, c: [u8; 4]) -> String {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        let mut img = Rgba::new(w, h);
        img.pixels.iter_mut().for_each(|x| *x = c);
        let bytes = img.png();
        fs::write(p, &bytes).unwrap();
        element::sha_of(&bytes)
    }

    pub(crate) const GLOBAL: &str = "Bright pixel art.";

    /// An approved pose in the run with a candidate's picture and a
    /// recipe that lacks nothing; `edit` changes the recipe before it is
    /// written. Gives the candidate's sha256.
    pub(crate) fn approved_pose(
        run: &Path,
        cell: &str,
        character: &str,
        shade: u8,
        edit: &dyn Fn(&mut ApprovedRecipe),
    ) -> String {
        let f = run.join("poses").join(cell).join("made.png");
        let sha = png(&f, 4, 4, [shade, 0, 0, 255]);
        fs::rename(&f, pose::picture(run, cell, &sha)).unwrap();
        let mut recipe = ApprovedRecipe {
            candidate: sha.clone(),
            model_version: String::new(),
            seed: None,
            model: "seedream5.5".into(),
            prompt: format!("{GLOBAL} Draw the {character}."),
            call: format!("call-{cell}"),
            task: format!("task-{cell}"),
            gp: "0.1.11".into(),
            made_ms: Kept::Is(1_796_000_000_000),
            approved_ms: 1_796_083_200_000,
            outline: Kept::Is(0.9),
            figure_box: Kept::none(),
            settings: Kept::Is(BTreeMap::from([("ratio".to_owned(), "1:1".to_owned())])),
            paste: Kept::Is(Placed {
                rect: [0, 0, 4, 4],
                ..Placed::default()
            }),
            references: Kept::Is(vec![SentRef {
                tag: "orig".into(),
                sha256: "a".repeat(64),
                from: "orig".into(),
                ..SentRef::default()
            }]),
            layers: Kept::Is(vec![LayerVersion {
                layer: "global".into(),
                sha256: pose::sha_of(GLOBAL),
            }]),
            own: Kept::none(),
        };
        edit(&mut recipe);
        let r = pose::Record {
            cell: cell.to_owned(),
            model: "seedream5.5".into(),
            picked: sha.clone(),
            approved: true,
            character: character.to_owned(),
            approved_ms: recipe.approved_ms,
            approved_prompt: recipe.prompt.clone(),
            approved_recipe: Some(recipe),
            ..pose::Record::default()
        };
        pose::write(run, &r).unwrap();
        sha
    }

    /// A made-up theme of eight pictures with its source folder and its
    /// run: `theme/`, `src/` and `run/` under `d`.
    ///
    /// - art/hero.png: pose R01, approved, a recipe that lacks nothing.
    /// - art/guest.png: pose R02, approved, its recipe's gp and settings
    ///   unknown; it was sent R01's picture as its look.
    /// - art/lamp.png: an item, a prompt whose result is kept: a recipe.
    /// - art/tile.png: a building block made from a swatch that changed
    ///   since, and from the lamp.
    /// - art/sign.png: a building block a script makes, which is not run.
    /// - art/wall.png: adopted. art/shelf.png: adopted, and its record
    ///   says it is an item. art/cup.png: no record.
    pub(crate) fn made_up(d: &Path) -> (PathBuf, PathBuf, PathBuf) {
        let (theme, src, run) = (d.join("theme"), d.join("src"), d.join("run"));
        let names = [
            "hero", "guest", "lamp", "tile", "sign", "wall", "shelf", "cup",
        ];
        let mut art = "gp-art 1\nscale 4\n".to_owned();
        let mut sha: BTreeMap<&str, String> = BTreeMap::new();
        for (n, name) in names.iter().enumerate() {
            art.push_str(&format!("pic frame-{n}-0.png art/{name}.png 16 16 0 0\n"));
            let file = theme.join(format!("art/{name}.png"));
            sha.insert(name, png(&file, 8, 8, [n as u8 * 30, 10, 10, 255]));
        }
        fs::write(theme.join("art.txt"), art).unwrap();
        fs::write(
            theme.join(crate::theme_fit_large::MADE_FROM),
            "gp-made-from 1\nsheets sheets.json\ncell sheet-01 R01 frame-0-0.png\ncell sheet-01 R02 frame-1-0.png\n",
        )
        .unwrap();
        // The run: the global words, and the two poses, the second of
        // which takes its look from the first.
        layers::save(&run, "global", GLOBAL, "person").unwrap();
        let look = approved_pose(&run, "R01", "hero", 200, &|_| {});
        approved_pose(&run, "R02", "guest", 100, &|a| {
            a.gp = pose::UNKNOWN.into();
            a.settings = Kept::unknown();
            if let Kept::Is(refs) = &mut a.references {
                refs.push(SentRef {
                    tag: "look".into(),
                    sha256: look.clone(),
                    from: "look".into(),
                    pose: "R01".into(),
                    candidate: look.clone(),
                    ..SentRef::default()
                });
            }
        });
        fs::write(pose::refs_path(&run, "R02"), r#"{"look": "R01"}"#).unwrap();
        // The elements.
        let out = |name: &str, from: &str| Output {
            file: format!("art/{name}.png"),
            from: from.to_owned(),
            size: [8, 8],
            sha256: sha[name].clone(),
            feeds: vec![format!(
                "pic frame-{}-0.png",
                names.iter().position(|n| *n == name).unwrap()
            )],
        };
        let record = |id: &str, source, steps, from: &str| Record {
            id: id.to_owned(),
            scene: String::new(),
            note: String::new(),
            class: None,
            source,
            steps,
            outputs: vec![out(id, from)],
            fit: None,
            approved: None,
            shown_with: Vec::new(),
            kept: None,
            turned_down: Vec::new(),
            hand: Vec::new(),
            optional: Default::default(),
        };
        fs::create_dir_all(element::kept(&src)).unwrap();
        fs::copy(
            theme.join("art/lamp.png"),
            element::kept(&src).join(format!("{}.png", sha["lamp"])),
        )
        .unwrap();
        let mut lamp = record(
            "lamp",
            element::Source::Prompt(Prompt {
                model_version: String::new(),
                seed: None,
                model: "gen4_image".into(),
                ratio: "1:1".into(),
                quality: "high".into(),
                prompt: "A brass lamp.".into(),
                call: "call-lamp".into(),
                result: sha["lamp"].clone(),
                own: BTreeMap::new(),
                layers: Vec::new(),
                references: Vec::new(),
                nudge: None,
            }),
            Vec::new(),
            element::SOURCE,
        );
        lamp.scene = "bar".into();
        lamp.approved = Some(Approved {
            at_ms: 1_796_169_600_000,
            gp: String::new(),
            outputs: vec![ApprovedOutput {
                file: "art/lamp.png".into(),
                sha256: sha["lamp"].clone(),
            }],
        });
        // The tile is the swatch flipped: the swatch as the tile is.
        fs::copy(theme.join("art/tile.png"), src.join("swatch.png")).unwrap();
        let tile = record(
            "tile",
            element::Source::Derived(Derived {
                inputs: vec![
                    Input {
                        name: "swatch".into(),
                        sha256: sha["tile"].clone(),
                        from: "file:swatch.png".into(),
                    },
                    Input {
                        name: "lamp".into(),
                        sha256: sha["lamp"].clone(),
                        from: "element:lamp#art/lamp.png".into(),
                    },
                ],
            }),
            vec![Step::Flip {
                on: "swatch".into(),
                name: "tile".into(),
                across: element::Across::X,
            }],
            "tile",
        );
        let script = src.join("scripts/sign/make.sh");
        fs::create_dir_all(script.parent().unwrap()).unwrap();
        fs::write(&script, "#!/bin/sh\nexit 1\n").unwrap();
        let sign = record(
            "sign",
            element::Source::Derived(Derived { inputs: Vec::new() }),
            vec![Step::Script {
                run: vec!["sh".into(), "scripts/sign/make.sh".into()],
                script_sha256: element::sha_of(&fs::read(&script).unwrap()),
                timeout_s: None,
                env: BTreeMap::new(),
                inputs: Vec::new(),
                outputs: vec![element::ScriptOutput {
                    name: "sign".into(),
                    file: "sign.png".into(),
                }],
            }],
            "sign",
        );
        let adopted = |id: &str| {
            record(
                id,
                element::Source::Adopted(Adopted {
                    why: element::Why::Hand,
                    made_by: String::new(),
                    script_sha256: String::new(),
                    near: None,
                }),
                Vec::new(),
                element::SHIPPED,
            )
        };
        let mut shelf = adopted("shelf");
        shelf.class = Some(element::Class::Item);
        for r in [lamp, tile, sign, adopted("wall"), shelf] {
            assert_eq!(element::problems(&r), Vec::<String>::new(), "{}", r.id);
            element::write(&src, &r).unwrap();
        }
        // The swatch changed after the tile was built.
        png(&src.join("swatch.png"), 8, 8, [1, 2, 3, 255]);
        (theme, src, run)
    }

    fn args(theme: &Path, src: &Path, run: &Path) -> CatalogueArgs {
        CatalogueArgs {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            class: None,
            state: None,
            stale: false,
            group_by: None,
            run: Some(run.to_owned()),
            src: Some(src.to_owned()),
            theme_dir: Some(theme.to_owned()),
        }
    }

    fn row<'a>(rep: &'a Report, name: &str) -> &'a Row {
        let file = format!("art/{name}.png");
        rep.rows
            .iter()
            .find(|r| r.file == file)
            .unwrap_or_else(|| panic!("{file} in {rep:?}"))
    }

    fn report(o: &Outcome) -> Report {
        serde_json::from_value(o.json.clone()).unwrap()
    }

    fn files(rep: &Report) -> Vec<&str> {
        rep.rows
            .iter()
            .map(|r| r.file.trim_start_matches("art/").trim_end_matches(".png"))
            .collect()
    }

    /// GitHub issue 101, landing 3: a prompt record through its states. One
    /// written by `gp theme element new --kind prompt` is an item because
    /// its record says so, and before an approval its row says no
    /// candidate was approved; an approved one whose kept result and steps
    /// give the file is complete; and with the approved candidate's kept
    /// picture gone its row is recorded, with that said.
    #[test]
    fn a_prompt_record_is_an_item_whose_row_follows_its_approval_and_its_kept_picture() {
        let d = tempfile::tempdir().unwrap();
        let (theme, src, run) = made_up(d.path());
        let a = args(&theme, &src, &run);
        fs::remove_file(element::record_path(&src, "wall")).unwrap();
        crate::theme_element::run(
            &ElementCmd::New {
                game: "mosshop".into(),
                theme: "hilltop".into(),
                id: "wall".into(),
                kind: crate::theme_element::KindArg::Prompt,
                out: Vec::new(),
                like: Some("art/wall.png".into()),
                outline: false,
                shown_with: Vec::new(),
                write: true,
                src: Some(src.clone()),
                theme_dir: Some(theme.clone()),
            },
            &paths(d.path()),
        )
        .unwrap();
        let text = fs::read_to_string(element::record_path(&src, "wall")).unwrap();
        assert!(text.contains("id = \"wall\"\nclass = \"item\"\n"), "{text}");
        let rep = report(&super::run(&a, &paths(d.path())).unwrap());
        let wall = row(&rep, "wall");
        assert_eq!(
            (
                wall.class,
                wall.class_by.as_str(),
                wall.state,
                wall.approved
            ),
            (ClassOf::Item, "its record says so", State::Differs, false)
        );
        assert_eq!(
            wall.unknown,
            ["quality", "prompt", "call", "result"],
            "{wall:?}"
        );
        assert!(
            wall.detail
                .iter()
                .any(|l| l.starts_with("can't be built: it has no approved candidate yet")),
            "{:?}",
            wall.detail
        );
        // The lamp is approved and its kept result gives the file.
        let lamp = row(&rep, "lamp");
        assert_eq!((lamp.state, lamp.approved), (State::Complete, true));
        // Its kept picture deleted: recorded, and the row says which
        // picture is gone.
        let lamp_sha = element::sha_of(&fs::read(theme.join("art/lamp.png")).unwrap());
        fs::remove_file(element::kept_path(&src, &lamp_sha)).unwrap();
        let rep = report(&super::run(&a, &paths(d.path())).unwrap());
        let lamp = row(&rep, "lamp");
        assert_eq!((lamp.state, lamp.approved), (State::Recorded, true));
        assert!(
            lamp.detail.iter().any(
                |l| l.starts_with("can't be built: its approved candidate's picture is gone: ")
            ),
            "{:?}",
            lamp.detail
        );
    }

    /// GitHub issue 101, kept as shipped (the owner 2026-12-02): an
    /// adopted picture whose record keeps the decision has the state
    /// kept, which is neither adopted nor none nor incomplete, with the
    /// decision in its row; the totals count it and the count line says
    /// how many are kept by decision, apart from how many can be made
    /// again; --state kept lists it alone. The picture changed since its
    /// record is adopted again, with its stale reason, and counts as kept
    /// nowhere.
    #[test]
    fn a_kept_adopted_picture_has_the_state_kept_and_its_own_count_line() {
        let d = tempfile::tempdir().unwrap();
        let (theme, src, run) = made_up(d.path());
        let p = paths(d.path());
        let keep = |ids: &[&str]| {
            crate::theme_element::run(
                &ElementCmd::Keep {
                    game: "mosshop".into(),
                    theme: "hilltop".into(),
                    ids: ids.iter().map(|i| (*i).to_owned()).collect(),
                    why: Some("They stay as they ship.".into()),
                    by: None,
                    at: Some("2026-12-02".into()),
                    plan: None,
                    write: true,
                    src: Some(src.clone()),
                    theme_dir: Some(theme.clone()),
                },
                &p,
            )
            .unwrap()
        };
        assert_eq!(keep(&["wall", "shelf"]).exit, 0);
        let a = args(&theme, &src, &run);
        let o = super::run(&a, &p).unwrap();
        let rep = report(&o);
        let head: Vec<&str> = o.text.lines().take(6).collect();
        assert_eq!(
            head,
            [
                "8 pictures art.txt draws",
                "by class: 2 pose; 2 item; 2 building block; 2 unknown",
                "by recipe state: 2 complete; 1 incomplete; 1 recorded, not rebuilt; 1 differs; 0 adopted; 2 kept as shipped; 1 none",
                "2 of 8 pictures can be made again from what is kept",
                "2 of 8 counting the 0 poses' pictures whose recipe lacks only gp's version, which older candidates never recorded",
                "2 kept as shipped by decision",
            ],
            "{}",
            o.text
        );
        assert_eq!((rep.kept, rep.remake, rep.remake_noted), (2, 2, 0));
        assert_eq!((rep.by_state["kept"], rep.by_state["adopted"]), (2, 0));
        let wall = row(&rep, "wall");
        assert_eq!(
            (wall.state, wall.class, wall.check.as_str()),
            (State::Kept, ClassOf::Unknown, "adopted")
        );
        assert_eq!(
            wall.detail,
            ["kept as shipped by decision, by owner on 2026-12-02: They stay as they ship."]
        );
        assert!(wall.stale.is_empty() && wall.unknown.is_empty());
        let shelf = row(&rep, "shelf");
        assert_eq!((shelf.state, shelf.class), (State::Kept, ClassOf::Item));
        assert!(
            o.text
                .contains("art/wall.png  8x8  unknown  kept as shipped\n"),
            "{}",
            o.text
        );
        assert_eq!(o.json["rows"][5]["state"], "kept");
        // --state kept lists the two alone, and --state adopted none.
        let only = |state| {
            let o = super::run(
                &CatalogueArgs {
                    state: Some(state),
                    ..args(&theme, &src, &run)
                },
                &p,
            )
            .unwrap();
            files(&report(&o))
                .into_iter()
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        assert_eq!(only(State::Kept), ["wall", "shelf"]);
        assert_eq!(only(State::Adopted), Vec::<String>::new());

        // The wall's file changed since: adopted and stale, not kept.
        png(&theme.join("art/wall.png"), 8, 8, [9, 9, 9, 255]);
        let o = super::run(&a, &p).unwrap();
        let rep = report(&o);
        let wall = row(&rep, "wall");
        assert_eq!(
            (wall.state, wall.check.as_str()),
            (State::Adopted, "adopted, changed")
        );
        assert_eq!(wall.stale.len(), 1, "{:?}", wall.stale);
        assert!(
            !wall.detail.iter().any(|l| l.contains("kept as shipped")),
            "{:?}",
            wall.detail
        );
        assert_eq!(
            (rep.kept, rep.by_state["kept"], rep.by_state["adopted"]),
            (1, 1, 1)
        );
        assert!(
            o.text.contains("\n1 kept as shipped by decision\n"),
            "{}",
            o.text
        );
        // And keep refuses to mark it again while it is changed.
        assert_eq!(only(State::Kept), ["shelf"]);
    }

    /// GitHub issue 116, landing 1: a made-up theme with an approved pose
    /// whose recipe lacks nothing, one with unknown fields, an item with
    /// a recipe, a building block whose input changed, a script's
    /// picture, two adopted pictures and one with no record gives each
    /// row its class, source, state and stale reason, the totals and the
    /// line of how many can be made again.
    #[test]
    fn each_picture_of_a_theme_is_a_row_with_its_class_source_state_and_stale_reason() {
        let d = tempfile::tempdir().unwrap();
        let (theme, src, run) = made_up(d.path());
        let o = super::run(&args(&theme, &src, &run), &paths(d.path())).unwrap();
        assert_eq!(o.exit, 0);
        let rep = report(&o);
        let head: Vec<&str> = o.text.lines().take(6).collect();
        assert_eq!(
            head[..5],
            [
                "8 pictures art.txt draws",
                "by class: 2 pose; 2 item; 2 building block; 2 unknown",
                "by recipe state: 2 complete; 1 incomplete; 1 recorded, not rebuilt; 1 differs; 2 adopted; 0 kept as shipped; 1 none",
                "2 of 8 pictures can be made again from what is kept",
                "2 of 8 counting the 0 poses' pictures whose recipe lacks only gp's version, which older candidates never recorded",
            ],
            "{}",
            o.text
        );
        assert_eq!(head[5], "0 kept as shipped by decision");
        assert_eq!(rep.kept, 0);
        let head: Vec<&str> = o.text.lines().skip(1).take(7).collect();
        assert_eq!(
            head[5],
            "0 poses kept as approved by decision; 0 of those decisions no longer stand"
        );
        assert_eq!((rep.pose_decisions, rep.pose_decisions_fallen), (0, 0));
        assert_eq!(head[6], format!("poses read from {}", run.display()));
        assert_eq!((rep.remake, rep.remake_noted), (2, 0));
        assert_eq!(rep.by_class["block"], 2);
        assert_eq!(rep.by_state["recorded"], 1);
        // In art.txt's order.
        assert_eq!(
            files(&rep),
            [
                "hero", "guest", "lamp", "tile", "sign", "wall", "shelf", "cup"
            ]
        );
        let none: Vec<String> = Vec::new();

        let hero = row(&rep, "hero");
        assert_eq!(
            (hero.class, hero.state, hero.pose.as_deref()),
            (ClassOf::Pose, State::Complete, Some("R01"))
        );
        assert_eq!(hero.character, "hero");
        assert_eq!(hero.size, Some([8, 8]));
        assert_eq!(hero.source.words(), "model seedream5.5, prompt kept");
        assert_eq!(
            (&hero.unknown, &hero.stale, &hero.untold),
            (&none, &none, &none)
        );
        assert_eq!((hero.approved, hero.approved_ms), (true, 1_796_083_200_000));
        assert_eq!(hero.feeds, ["pic frame-0-0.png"]);
        assert_eq!(hero.used_by, ["pose R02 (takes its look)"]);
        assert!(
            o.text.contains(&format!(
                "art/hero.png  8x8  pose  complete\n  sha256: {}\n  class by: a pose's picture\n  owner: pose R01, character hero\n  source: model seedream5.5, prompt kept\n  element check: pose\n  approved: 2026-12-01 00:00 UTC\n  made from: @orig: the original's frame (sha256 aaaaaaaaaaaa); layer global (sha256 {})\n  feeds: pic frame-0-0.png\n  used by: pose R02 (takes its look)\n",
                short(hero.sha256.as_deref().unwrap()),
                short(&pose::sha_of(GLOBAL)),
            )),
            "{}",
            o.text
        );

        let guest = row(&rep, "guest");
        assert_eq!(
            (guest.class, guest.state, guest.pose.as_deref()),
            (ClassOf::Pose, State::Incomplete, Some("R02"))
        );
        assert_eq!(guest.unknown, ["settings", "gp"]);
        assert_eq!((&guest.stale, &guest.untold), (&none, &none));
        assert!(o.text.contains("  unknown: settings, gp\n"), "{}", o.text);

        let lamp = row(&rep, "lamp");
        assert_eq!(
            (lamp.class, lamp.state, lamp.element.as_deref()),
            (ClassOf::Item, State::Complete, Some("lamp"))
        );
        assert_eq!(lamp.class_by, "its source is a prompt");
        assert_eq!(lamp.source.words(), "model gen4_image, prompt kept");
        assert_eq!(
            (lamp.check.as_str(), lamp.scene.as_str()),
            ("recipe", "bar")
        );
        assert_eq!((lamp.approved, lamp.approved_ms), (true, 1_796_169_600_000));
        assert_eq!(lamp.used_by, ["element tile"]);
        assert_eq!(lamp.stale, none);

        let tile = row(&rep, "tile");
        assert_eq!((tile.class, tile.state), (ClassOf::Block, State::Differs));
        assert_eq!(tile.class_by, "its source is derived");
        assert_eq!(tile.source.words(), "steps only (derived, flip)");
        assert_eq!(tile.detail.len(), 1, "{:?}", tile.detail);
        assert!(
            tile.detail[0].starts_with("64 pixels differ (100%), mean "),
            "{:?}",
            tile.detail
        );
        assert_eq!(tile.stale.len(), 1, "{:?}", tile.stale);
        assert!(
            tile.stale[0]
                .starts_with("input swatch (file:swatch.png) changed since the build: recorded "),
            "{:?}",
            tile.stale
        );
        assert_eq!(
            tile.made_from,
            [
                "input swatch from file:swatch.png",
                "input lamp from element:lamp#art/lamp.png"
            ]
        );
        assert!(!tile.approved);
        assert!(
            o.text.contains(&format!(
                "  approved: no\n  made from: input swatch from file:swatch.png; input lamp from element:lamp#art/lamp.png\n  feeds: pic frame-3-0.png\n  stale: {}\n",
                tile.stale[0]
            )),
            "{}",
            o.text
        );

        let sign = row(&rep, "sign");
        assert_eq!((sign.class, sign.state), (ClassOf::Block, State::Recorded));
        assert_eq!(
            sign.source.words(),
            "script `sh scripts/sign/make.sh`, with derived"
        );
        assert_eq!(
            sign.detail,
            ["its script was not run: gp theme element check --run-scripts runs it"]
        );

        let wall = row(&rep, "wall");
        assert_eq!((wall.class, wall.state), (ClassOf::Unknown, State::Adopted));
        assert_eq!(wall.class_by, "adopted, and its record names no class");
        assert_eq!(wall.source.words(), "adopted (hand)");

        let cup = row(&rep, "cup");
        assert_eq!((cup.class, cup.state), (ClassOf::Unknown, State::None));
        assert_eq!(
            (cup.class_by.as_str(), cup.source.words()),
            ("no record", "none".to_owned())
        );
        assert_eq!((cup.element.as_deref(), cup.pose.as_deref()), (None, None));
        assert!(
            o.text.contains("art/cup.png  8x8  unknown  none\n"),
            "{}",
            o.text
        );
        assert!(o.text.contains("  owner: none\n"), "{}", o.text);
        assert_eq!(rep.problems, none);
    }

    /// The class an element's record names is the picture's class,
    /// whatever its source: an adopted picture is unknown until its
    /// record says item, and a prompt's item is a building block when
    /// its record says block.
    #[test]
    fn a_class_written_in_a_record_overrides_the_default() {
        let d = tempfile::tempdir().unwrap();
        let (theme, src, run) = made_up(d.path());
        let p = paths(d.path());
        let rep = report(&super::run(&args(&theme, &src, &run), &p).unwrap());
        let shelf = row(&rep, "shelf");
        assert_eq!((shelf.class, shelf.state), (ClassOf::Item, State::Adopted));
        assert_eq!(shelf.class_by, "its record says so");
        assert_eq!(row(&rep, "wall").class, ClassOf::Unknown);
        // The record's text says it, and one without it reads as before.
        let text = fs::read_to_string(element::record_path(&src, "shelf")).unwrap();
        assert!(text.contains("\nclass = \"item\"\n"), "{text}");
        let back = element::from_text(&text).unwrap();
        assert_eq!(element::to_text(&back).unwrap(), text);
        let wall = fs::read_to_string(element::record_path(&src, "wall")).unwrap();
        assert!(!wall.contains("class"), "{wall}");
        let mut lamp = element::read(&src, "lamp").unwrap();
        assert_eq!(lamp.class, None);
        lamp.class = Some(element::Class::Block);
        element::write(&src, &lamp).unwrap();
        let mut wall = element::read(&src, "wall").unwrap();
        wall.class = Some(element::Class::Block);
        element::write(&src, &wall).unwrap();
        let o = super::run(&args(&theme, &src, &run), &p).unwrap();
        let rep = report(&o);
        assert_eq!(
            (row(&rep, "lamp").class, row(&rep, "lamp").state),
            (ClassOf::Block, State::Complete)
        );
        assert_eq!(row(&rep, "wall").class, ClassOf::Block);
        assert_eq!(
            o.text.lines().nth(1),
            Some("by class: 2 pose; 1 item; 4 building block; 1 unknown")
        );
        // A class outside the two is refused by name.
        let bad = text.replace("class = \"item\"", "class = \"pose\"");
        let e = element::from_text(&bad).unwrap_err();
        assert!(e.contains("pose") && e.contains("item"), "{e}");
    }

    /// --class, --state and --stale each leave only their rows while
    /// the totals stay the whole theme's, and --group-by lists the rows
    /// under each group with its count.
    #[test]
    fn the_filters_narrow_the_rows_and_group_by_lists_them_in_groups() {
        let d = tempfile::tempdir().unwrap();
        let (theme, src, run) = made_up(d.path());
        let p = paths(d.path());
        let with = |edit: &dyn Fn(&mut CatalogueArgs)| {
            let mut a = args(&theme, &src, &run);
            edit(&mut a);
            let o = super::run(&a, &p).unwrap();
            (report(&o), o.text)
        };
        let (rep, text) = with(&|a| a.class = Some(ClassOf::Block));
        assert_eq!(files(&rep), ["tile", "sign"]);
        assert_eq!((rep.pictures, rep.remake), (8, 2));
        assert!(
            text.contains("\nshowing 2 of 8: class building block\n"),
            "{text}"
        );
        assert!(
            text.contains("\nby class: 2 pose; 2 item; 2 building block; 2 unknown\n"),
            "{text}"
        );
        let (rep, _) = with(&|a| a.state = Some(State::Adopted));
        assert_eq!(files(&rep), ["wall", "shelf"]);
        let (rep, text) = with(&|a| {
            a.state = Some(State::Adopted);
            a.class = Some(ClassOf::Item);
        });
        assert_eq!(files(&rep), ["shelf"]);
        assert!(
            text.contains("\nshowing 1 of 8: class item, state adopted\n"),
            "{text}"
        );
        let (rep, text) = with(&|a| a.stale = true);
        assert_eq!(files(&rep), ["tile"]);
        assert!(text.contains("\nshowing 1 of 8: stale\n"), "{text}");
        let (rep, _) = with(&|a| {
            a.stale = true;
            a.class = Some(ClassOf::Pose);
        });
        assert_eq!(files(&rep), Vec::<&str>::new());

        let keys = |rep: &Report| -> Vec<(String, usize)> {
            rep.groups
                .iter()
                .map(|g| (g.key.clone(), g.files.len()))
                .collect()
        };
        let want = |pairs: &[(&str, usize)]| -> Vec<(String, usize)> {
            pairs.iter().map(|(k, n)| ((*k).to_owned(), *n)).collect()
        };
        let (rep, text) = with(&|a| a.group_by = Some(GroupBy::Class));
        assert_eq!(
            keys(&rep),
            want(&[
                ("pose", 2),
                ("item", 2),
                ("building block", 2),
                ("unknown", 2)
            ])
        );
        assert_eq!(rep.rows.len(), 8);
        // Each group's heading, then its rows.
        let at = |s: &str| text.find(s).unwrap_or_else(|| panic!("{s} in {text}"));
        assert!(at("\nclass item: 2\n") < at("art/lamp.png  8x8"));
        assert!(at("art/lamp.png  8x8") < at("art/shelf.png  8x8"));
        assert!(at("art/shelf.png  8x8") < at("\nclass building block: 2\n"));
        assert!(at("\nclass building block: 2\n") < at("art/tile.png  8x8"));
        let (rep, _) = with(&|a| a.group_by = Some(GroupBy::State));
        assert_eq!(
            keys(&rep),
            want(&[
                ("complete", 2),
                ("incomplete", 1),
                ("recorded, not rebuilt", 1),
                ("differs", 1),
                ("adopted", 2),
                ("none", 1)
            ])
        );
        let (rep, text) = with(&|a| a.group_by = Some(GroupBy::Scene));
        assert_eq!(keys(&rep), want(&[("bar", 1), ("no scene", 7)]));
        assert!(text.contains("\nscene bar: 1\n"), "{text}");
        let (rep, _) = with(&|a| a.group_by = Some(GroupBy::Character));
        assert_eq!(
            keys(&rep),
            want(&[("guest", 1), ("hero", 1), ("no character", 6)])
        );
        // A group holds only the rows the filters leave.
        let (rep, _) = with(&|a| {
            a.group_by = Some(GroupBy::Class);
            a.state = Some(State::Complete);
        });
        assert_eq!(keys(&rep), want(&[("pose", 1), ("item", 1)]));
    }

    /// GitHub issue 116, landing 2: an approved pose whose recipe lacks
    /// gp's version and nothing else is still incomplete, and is counted
    /// apart on a second line as one that can be made again, with the
    /// note on its row. Another unknown field, or a picture the recipe
    /// names that the run no longer has, takes it out of that count.
    #[test]
    fn a_pose_that_lacks_only_gps_version_is_counted_apart_with_a_note() {
        let d = tempfile::tempdir().unwrap();
        let (theme, src, run) = made_up(d.path());
        let p = paths(d.path());
        let counts = || {
            let o = super::run(&args(&theme, &src, &run), &p).unwrap();
            let lines: Vec<String> = o.text.lines().skip(3).take(2).map(str::to_owned).collect();
            (report(&o), o.text.clone(), lines)
        };
        let recipe = |edit: &dyn Fn(&mut ApprovedRecipe)| {
            let mut r = pose::read(&run, "R02").unwrap();
            edit(r.approved_recipe.as_mut().unwrap());
            pose::write(&run, &r).unwrap();
        };
        // The guest's settings and gp are unknown: not the note's case.
        let (rep, text, _) = counts();
        assert!(!row(&rep, "guest").lacks_only_gp);
        assert!(!text.contains("  note: "), "{text}");
        // Its settings known: only gp's version is unknown.
        recipe(&|a| a.settings = Kept::Is(BTreeMap::new()));
        let (rep, text, lines) = counts();
        let guest = row(&rep, "guest");
        assert_eq!(guest.state, State::Incomplete);
        assert_eq!(guest.unknown, ["gp"]);
        assert!(guest.lacks_only_gp);
        assert_eq!((rep.remake, rep.remake_noted), (2, 1));
        assert_eq!(
            lines,
            [
                "2 of 8 pictures can be made again from what is kept",
                "3 of 8 counting the 1 pose's picture whose recipe lacks only gp's version, which older candidates never recorded",
            ]
        );
        assert!(
            text.contains(&format!("  unknown: gp\n  note: {LACKS_ONLY_GP}\n")),
            "{text}"
        );
        assert_eq!(rep.by_state["complete"], 2, "the strict count is unchanged");
        // The text is still written from the JSON alone.
        let o = super::run(&args(&theme, &src, &run), &p).unwrap();
        assert_eq!(super::text(&report(&o)), o.text);
        // Its model unknown too: more than gp's version.
        recipe(&|a| a.model = pose::UNKNOWN.into());
        let (rep, _, lines) = counts();
        assert!(!row(&rep, "guest").lacks_only_gp);
        assert_eq!(rep.remake_noted, 0);
        assert!(
            lines[1].starts_with("2 of 8 counting the 0 poses' pictures"),
            "{lines:?}"
        );
        // Only gp unknown again, and its approved picture gone.
        recipe(&|a| a.model = "seedream5.5".into());
        assert_eq!(counts().0.remake_noted, 1);
        let sha = pose::read(&run, "R02").unwrap().picked;
        fs::remove_file(pose::picture(&run, "R02", &sha)).unwrap();
        let (rep, _, _) = counts();
        assert!(!row(&rep, "guest").lacks_only_gp);
        assert_eq!((rep.remake, rep.remake_noted), (2, 0));
    }

    /// The JSON is the report the text is written from: read back from
    /// the JSON alone, it prints the same text, with every filter and
    /// grouping, so no word of the text is missing from the JSON.
    #[test]
    fn the_json_holds_every_field_of_the_text() {
        let d = tempfile::tempdir().unwrap();
        let (theme, src, run) = made_up(d.path());
        // A stale pose too.
        layers::save(&run, "global", "Dim pixel art.", "person").unwrap();
        let p = paths(d.path());
        let mut all = vec![args(&theme, &src, &run)];
        for by in [
            GroupBy::Class,
            GroupBy::State,
            GroupBy::Scene,
            GroupBy::Character,
        ] {
            let mut a = args(&theme, &src, &run);
            a.group_by = Some(by);
            a.stale = by == GroupBy::Scene;
            all.push(a);
        }
        // And rows with something not told.
        let mut no_run = args(&theme, &src, &run);
        no_run.run = Some(d.path().join("no-such-run"));
        all.push(no_run);
        for a in &all {
            let o = super::run(a, &p).unwrap();
            let back: Report = serde_json::from_value(o.json.clone()).unwrap();
            assert_eq!(text(&back), o.text);
            assert!(o.text.contains("  stale: "), "{}", o.text);
        }
        // The fields a reader of the JSON asks for, by name.
        let o = super::run(&all[0], &p).unwrap();
        let hero = &o.json["rows"][0];
        for key in [
            "file",
            "size",
            "sha256",
            "class",
            "class_by",
            "pose",
            "character",
            "scene",
            "source",
            "state",
            "check",
            "stale",
            "made_from",
            "feeds",
            "used_by",
            "approved",
            "approved_ms",
        ] {
            assert!(!hero[key].is_null(), "{key} in {hero}");
        }
        assert_eq!(hero["class"], "pose");
        assert_eq!(hero["source"]["kind"], "prompt");
        assert_eq!(o.json["rows"][3]["class"], "block");
        assert_eq!(o.json["rows"][4]["state"], "recorded");
        assert_eq!(o.json["by_state"]["complete"], 2);
        assert_eq!(o.json["pictures"], 8);
    }

    /// GitHub issue 101: an approved pose kept as approved by decision
    /// says so on its row, by whom, when and why. What changed before the
    /// decision is what it was made against, listed apart and not stale.
    /// A change after it makes the pose stale again, saying the decision
    /// was made against the earlier one; and a pose approved with another
    /// picture has a decision that no longer applies, which is said and
    /// counts for nothing. A pose with no decision reads as before.
    #[test]
    fn a_pose_kept_as_approved_says_so_and_a_later_change_makes_it_stale_again() {
        let d = tempfile::tempdir().unwrap();
        let (theme, src, run) = made_up(d.path());
        let p = paths(d.path());
        let cat = || super::run(&args(&theme, &src, &run), &p).unwrap();
        let keep = |cell: &str| {
            pose::keep(
                &run,
                &[cell.to_owned()],
                "owner",
                "2026-12-02",
                "The approved one reads better.",
                true,
            )
            .unwrap();
        };
        // The look's pose picks another picture: the guest is stale.
        let mut look = pose::read(&run, "R01").unwrap();
        let first = std::mem::replace(&mut look.picked, "b".repeat(64));
        pose::write(&run, &look).unwrap();
        let before = cat();
        let guest = row(&report(&before), "guest").clone();
        assert_eq!(guest.stale.len(), 1, "{:?}", guest.stale);
        assert!(!guest.kept_approved && !guest.recipe_kept);
        assert!(guest.kept_stale.is_empty());
        assert!(
            !before.text.contains("kept as approved by decision, by"),
            "{}",
            before.text
        );

        // Kept as approved, against that: its row says the decision, the
        // stale reason is what it was decided against, and its state and
        // unknown fields are as they were.
        keep("R02");
        let o = cat();
        let rep = report(&o);
        let kept = row(&rep, "guest");
        assert_eq!(kept.state, State::Incomplete);
        assert_eq!(kept.unknown, guest.unknown);
        assert!(kept.kept_approved && kept.recipe_kept);
        assert_eq!(kept.stale, Vec::<String>::new());
        assert_eq!(kept.kept_stale, guest.stale);
        assert_eq!(
            kept.detail.last().map(String::as_str),
            Some(
                "kept as approved by decision, by owner on 2026-12-02: The approved one reads better."
            )
        );
        assert!(
            o.text.contains(
                "kept as approved by decision, by owner on 2026-12-02: The approved one reads better.\n"
            ),
            "{}",
            o.text
        );
        assert!(
            o.text
                .contains("  decided against: its look, pose R01, has another picked picture: "),
            "{}",
            o.text
        );
        // --stale no longer lists it; the hero, with no decision, reads
        // as before, and the text is the JSON's.
        let mut a = args(&theme, &src, &run);
        a.stale = true;
        assert_eq!(files(&report(&super::run(&a, &p).unwrap())), ["tile"]);
        assert_eq!(row(&rep, "hero"), row(&report(&before), "hero"));
        assert_eq!(text(&rep), o.text);

        // The look's pose picks yet another picture, after the decision:
        // stale again, the change first, with what the decision was made
        // against.
        look.picked = "c".repeat(64);
        pose::write(&run, &look).unwrap();
        let rep = report(&cat());
        let again = row(&rep, "guest");
        assert!(!again.kept_approved && !again.recipe_kept);
        assert!(again.kept_stale.is_empty());
        assert_eq!(again.stale.len(), 2, "{:?}", again.stale);
        assert_eq!(
            again.stale[0],
            "its look, pose R01, has another picked picture than when the decision was made: the decision names bbbbbbbbbbbb, now cccccccccccc; the decision by owner on 2026-12-02 to keep its approved picture was made against the earlier one, and no longer counts"
        );
        assert!(again.stale[1].ends_with(", now cccccccccccc"));
        assert!(!again.detail.iter().any(|l| l.starts_with(KEPT_AS_APPROVED)));

        // The same for a layer's words: kept again, then the global
        // words change.
        look.picked = first;
        pose::write(&run, &look).unwrap();
        pose::unkeep(&run, &["R02".to_owned()], true).unwrap();
        keep("R02");
        let rep = report(&cat());
        let fresh = row(&rep, "guest");
        assert!(fresh.kept_approved && fresh.recipe_kept);
        assert!(fresh.stale.is_empty() && fresh.kept_stale.is_empty());
        layers::save(&run, "global", "Dim pixel art.", "person").unwrap();
        let rep = report(&cat());
        let again = row(&rep, "guest");
        assert!(!again.kept_approved && !again.recipe_kept);
        assert_eq!(again.stale.len(), 2, "{:?}", again.stale);
        assert!(
            again.stale[0].starts_with(
                "layer global changed since the decision was made: the decision names the words "
            ) && again.stale[0].ends_with(
                "; the decision by owner on 2026-12-02 to keep its approved picture was made against the earlier one, and no longer counts"
            ),
            "{:?}",
            again.stale
        );
        assert!(again.stale[1].starts_with("layer global changed since its approved picture: "));

        // Approved with another picture: the decision is about the
        // earlier one, which is said, and nothing is counted by it.
        layers::save(&run, "global", GLOBAL, "person").unwrap();
        assert!(row(&report(&cat()), "guest").kept_approved);
        let mut r = pose::read(&run, "R02").unwrap();
        let was = r.picked.clone();
        r.picked = "d".repeat(64);
        pose::write(&run, &r).unwrap();
        let rep = report(&cat());
        let other = row(&rep, "guest");
        assert!(!other.kept_approved && !other.recipe_kept);
        assert_eq!(
            other.detail.last().cloned(),
            Some(format!(
                "a decision to keep its approved picture, by owner on 2026-12-02, no longer applies: it was made about the approved picture {}, and the pose's approved picture is now dddddddddddd",
                short(&was)
            ))
        );
        assert_eq!(other.stale, Vec::<String>::new());
    }

    /// GitHub issue 128: a head line counts the poses whose record keeps
    /// the decision that the approved picture stays, and how many of
    /// those decisions no longer stand, over the whole run whatever the
    /// filters; the JSON has the two numbers, and both are 0 when no run
    /// folder is read.
    #[test]
    fn the_head_counts_the_poses_kept_as_approved_and_the_decisions_that_fell() {
        let d = tempfile::tempdir().unwrap();
        let (theme, src, run) = made_up(d.path());
        let p = paths(d.path());
        let counted = |a: &CatalogueArgs, line: &str, all: u64, fallen: u64| {
            let o = super::run(a, &p).unwrap();
            assert!(o.text.contains(&format!("\n{line}\n")), "{}", o.text);
            assert_eq!(o.json["pose_decisions"], all, "{}", o.text);
            assert_eq!(o.json["pose_decisions_fallen"], fallen, "{}", o.text);
            assert_eq!(text(&report(&o)), o.text);
        };
        let a = args(&theme, &src, &run);
        let keep = |cell: &str| {
            pose::keep(
                &run,
                &[cell.to_owned()],
                "owner",
                "2026-12-02",
                "The approved one reads better.",
                true,
            )
            .unwrap();
        };
        counted(
            &a,
            "0 poses kept as approved by decision; 0 of those decisions no longer stand",
            0,
            0,
        );
        keep("R02");
        counted(
            &a,
            "1 pose kept as approved by decision; 0 of those decisions no longer stand",
            1,
            0,
        );
        keep("R01");
        counted(
            &a,
            "2 poses kept as approved by decision; 0 of those decisions no longer stand",
            2,
            0,
        );
        // The line is of the whole run, whatever the filters leave.
        let mut stale = args(&theme, &src, &run);
        stale.stale = true;
        counted(
            &stale,
            "2 poses kept as approved by decision; 0 of those decisions no longer stand",
            2,
            0,
        );
        // R01 picks another picture: its own decision is about the
        // earlier one, and R02's was made against R01's earlier pick.
        let mut look = pose::read(&run, "R01").unwrap();
        look.picked = "b".repeat(64);
        pose::write(&run, &look).unwrap();
        counted(
            &a,
            "2 poses kept as approved by decision; 2 of those decisions no longer stand",
            2,
            2,
        );
        pose::unkeep(&run, &["R01".to_owned()], true).unwrap();
        counted(
            &a,
            "1 pose kept as approved by decision; 1 of those decisions no longer stands",
            1,
            1,
        );
        // R02 opened again: its record still holds the table, and it is
        // no pose kept as approved, so it is counted nowhere, as
        // recipe-check lists no pose that is not approved.
        let mut open = pose::read(&run, "R02").unwrap();
        assert!(open.kept.is_some());
        open.approved = false;
        pose::write(&run, &open).unwrap();
        counted(
            &a,
            "0 poses kept as approved by decision; 0 of those decisions no longer stand",
            0,
            0,
        );
        assert!(
            pose::recipe_check(&run)
                .iter()
                .all(|c| c.cell != "R02" && c.kept.is_none() && c.kept_fallen.is_none())
        );
        // No run folder: nothing is known of the poses, and none is
        // counted.
        let none = args(&theme, &src, &d.path().join("no-such-run"));
        counted(
            &none,
            "0 poses kept as approved by decision; 0 of those decisions no longer stand",
            0,
            0,
        );
    }

    /// GitHub issue 289 (issue 123's third line): no approved picture
    /// whose inputs are as they were is flagged stale, and every flag
    /// says what changed. Before and after the inputs of two poses
    /// change, the approved element whose inputs did not change stays
    /// clean, and every stale line, in the rows and in the text, is a
    /// reason that names what changed.
    #[test]
    fn no_approved_picture_with_its_inputs_unchanged_is_stale_and_each_flag_says_why() {
        let d = tempfile::tempdir().unwrap();
        let (theme, src, run) = made_up(d.path());
        let p = paths(d.path());
        let check = |o: &Outcome| {
            let rep = report(o);
            for r in &rep.rows {
                for s in &r.stale {
                    assert!(
                        s.contains(" changed")
                            || s.contains(" no longer ")
                            || s.contains(" has another ")
                            || s.contains(" is now "),
                        "{}: a stale flag that names no change: {s:?}",
                        r.file
                    );
                }
            }
            for l in o.text.lines().filter(|l| l.starts_with("  stale:")) {
                assert!(l.len() > "  stale: ".len() + 10, "{l:?}");
            }
            // --stale lists the rows with a reason, and only them.
            let mut a = args(&theme, &src, &run);
            a.stale = true;
            let only = report(&super::run(&a, &p).unwrap());
            let with: Vec<&str> = rep
                .rows
                .iter()
                .filter(|r| !r.stale.is_empty())
                .map(|r| r.file.as_str())
                .collect();
            assert_eq!(
                only.rows
                    .iter()
                    .map(|r| r.file.as_str())
                    .collect::<Vec<_>>(),
                with
            );
            rep
        };
        let rep = check(&super::run(&args(&theme, &src, &run), &p).unwrap());
        let approved: Vec<&Row> = rep.rows.iter().filter(|r| r.approved).collect();
        assert_eq!(
            approved.iter().map(|r| r.file.as_str()).collect::<Vec<_>>(),
            ["art/hero.png", "art/guest.png", "art/lamp.png"]
        );
        for r in &approved {
            assert_eq!(r.stale, Vec::<String>::new(), "{}", r.file);
        }
        // The tile is not approved, and its swatch changed: stale, saying so.
        assert_eq!(row(&rep, "tile").stale.len(), 1);

        layers::save(&run, "global", "Dim pixel art.", "person").unwrap();
        let mut look = pose::read(&run, "R01").unwrap();
        look.picked = "b".repeat(64);
        pose::write(&run, &look).unwrap();
        let rep = check(&super::run(&args(&theme, &src, &run), &p).unwrap());
        assert_eq!(row(&rep, "hero").stale.len(), 1);
        assert_eq!(row(&rep, "guest").stale.len(), 2);
        assert_eq!(row(&rep, "lamp").stale, Vec::<String>::new());
    }

    /// An approved pose is stale when a shared layer its recipe names
    /// has other words now, or the pose it took its look from has
    /// another picked picture; and what the catalogue can't tell, it
    /// says: a recipe with unknown layers or references, a record with
    /// no recipe, and a theme whose run folder is not there.
    #[test]
    fn a_poses_changed_layer_and_look_are_stale_and_what_cant_be_told_is_said() {
        let d = tempfile::tempdir().unwrap();
        let (theme, src, run) = made_up(d.path());
        let p = paths(d.path());
        let then = pose::sha_of(GLOBAL);
        // The global words saved again, and the look's pose picks another.
        layers::save(&run, "global", "Dim pixel art.", "person").unwrap();
        let mut look = pose::read(&run, "R01").unwrap();
        look.picked = "b".repeat(64);
        pose::write(&run, &look).unwrap();
        let rep = report(&super::run(&args(&theme, &src, &run), &p).unwrap());
        let layer = format!(
            "layer global changed since its approved picture: the recipe names {}, now {}; the layers' history keeps the recipe's words",
            short(&then),
            short(&pose::sha_of("Dim pixel art."))
        );
        let hero = row(&rep, "hero");
        assert_eq!(hero.stale, std::slice::from_ref(&layer));
        // Its recipe is as complete as it was: stale is not a state.
        assert_eq!(hero.state, State::Complete);
        let guest = row(&rep, "guest");
        assert_eq!(guest.stale.len(), 2, "{:?}", guest.stale);
        assert_eq!(guest.stale[0], layer);
        assert!(
            guest.stale[1]
                .starts_with("its look, pose R01, has another picked picture: the recipe names ")
                && guest.stale[1].ends_with(", now bbbbbbbbbbbb"),
            "{:?}",
            guest.stale
        );
        // --stale now lists the two poses beside the tile.
        let mut a = args(&theme, &src, &run);
        a.stale = true;
        let o = super::run(&a, &p).unwrap();
        assert_eq!(files(&report(&o)), ["hero", "guest", "tile"]);

        // A recipe that kept neither its layers nor its references, and
        // a pose approved before the recipe was kept.
        let mut r = pose::read(&run, "R01").unwrap();
        let recipe = r.approved_recipe.as_mut().unwrap();
        recipe.layers = Kept::unknown();
        recipe.references = Kept::unknown();
        pose::write(&run, &r).unwrap();
        let mut r = pose::read(&run, "R02").unwrap();
        r.approved_recipe = None;
        pose::write(&run, &r).unwrap();
        let o = super::run(&args(&theme, &src, &run), &p).unwrap();
        let rep = report(&o);
        let hero = row(&rep, "hero");
        assert_eq!(hero.stale, Vec::<String>::new());
        assert_eq!(
            hero.untold,
            [
                "whether a shared layer changed: the recipe's layers are unknown",
                "whether its look anchor changed: the recipe's references are unknown"
            ]
        );
        assert_eq!(hero.state, State::Incomplete);
        assert!(
            o.text.contains(
                "  could not tell: whether a shared layer changed: the recipe's layers are unknown\n"
            ),
            "{}",
            o.text
        );
        let guest = row(&rep, "guest");
        assert_eq!(guest.state, State::Incomplete);
        assert_eq!(guest.unknown, ["every field: the record has no recipe"]);
        assert_eq!(
            guest.untold,
            ["whether a shared layer or its look changed: its record keeps no recipe"]
        );
        assert_eq!(guest.source.words(), "model unknown, prompt kept");

        // No run folder: the poses are rows still, with nothing known.
        let mut a = args(&theme, &src, &run);
        a.run = Some(d.path().join("no-such-run"));
        let o = super::run(&a, &p).unwrap();
        let rep = report(&o);
        assert_eq!(rep.run, None);
        let hero = row(&rep, "hero");
        assert_eq!((hero.class, hero.state), (ClassOf::Pose, State::None));
        assert_eq!(hero.pose.as_deref(), Some("R01"));
        assert_eq!(hero.untold.len(), 1);
        assert!(
            hero.untold[0].starts_with("anything of pose R01: no run folder was read ("),
            "{:?}",
            hero.untold
        );
        assert!(
            o.text
                .contains("\nno run folder was read, so nothing is known of the poses: "),
            "{}",
            o.text
        );
        // The elements are as they were.
        assert_eq!(row(&rep, "lamp").state, State::Complete);
        assert_eq!(
            o.text.lines().nth(3),
            Some("1 of 8 pictures can be made again from what is kept")
        );
        // With no --run, the home's run folder is read for a theme whose
        // source keeps no pose run, and the text says so; the source's
        // pose run is read when it is there, whatever the home has
        // (GitHub issue 129).
        let mut a = args(&theme, &src, &run);
        a.run = None;
        let rep = report(&super::run(&a, &p).unwrap());
        assert_eq!(rep.run, None);
        let home = pose::run_dir(&p.home, "mosshop", "hilltop");
        fs::create_dir_all(&home).unwrap();
        let o = super::run(&a, &p).unwrap();
        let rep = report(&o);
        assert_eq!((rep.run, rep.run_place.as_str()), (Some(home), PLACE_HOME));
        assert!(
            o.text.contains(
                "\nthe poses were read in the home's run folder, "
            ) && o.text.contains(
                "is not there), so no pose of the theme has landed and none of this is in the games repo\n"
            ),
            "{}",
            o.text
        );
        // A folder with no pose's record is no pose run: the home is
        // still read.
        let copy = pose::source_run(&src);
        fs::create_dir_all(copy.join("poses")).unwrap();
        fs::write(copy.join(".keep"), "").unwrap();
        assert_eq!(report(&super::run(&a, &p).unwrap()).run_place, PLACE_HOME);
        fs::write(copy.join("poses/Z99.toml"), "cell = \"Z99\"\n").unwrap();
        let o = super::run(&a, &p).unwrap();
        let rep = report(&o);
        assert_eq!(
            (rep.run, rep.run_place.as_str()),
            (Some(copy), PLACE_SOURCE)
        );
        assert!(!o.text.contains("home's run folder"), "{}", o.text);
    }

    /// `gp theme element check` on the same theme prints what it printed
    /// before the catalogue: the lifted reader changes nothing of it,
    /// and neither does a class in a record.
    #[test]
    fn checks_output_on_the_same_theme_is_byte_for_byte_what_it_was() {
        let d = tempfile::tempdir().unwrap();
        let (theme, src, run) = made_up(d.path());
        let p = paths(d.path());
        let check = |no_build: bool| {
            let cmd = ElementCmd::Check {
                game: "mosshop".into(),
                theme: "hilltop".into(),
                only: None,
                strict: false,
                records: false,
                no_build,
                run_scripts: false,
                src: Some(src.clone()),
                theme_dir: Some(theme.clone()),
            };
            crate::theme_element::run(&cmd, &p).unwrap()
        };
        let before = (check(false), check(true));
        assert_eq!(before.0.text, CHECK_TEXT, "{}", before.0.text);
        assert_eq!(before.1.text, CHECK_TEXT_BY_HASH, "{}", before.1.text);
        // The catalogue run between two checks changes nothing, on disk
        // or in what check says.
        let snapshot = |dir: &Path| -> Vec<(String, Vec<u8>)> {
            crate::theme_look::files_under(dir)
                .into_iter()
                .map(|f| {
                    let bytes = fs::read(dir.join(&f)).unwrap();
                    (f, bytes)
                })
                .collect()
        };
        let was = (snapshot(&theme), snapshot(&src), snapshot(&run));
        super::run(&args(&theme, &src, &run), &p).unwrap();
        assert!(was == (snapshot(&theme), snapshot(&src), snapshot(&run)));
        let after = (check(false), check(true));
        assert_eq!(after.0.text, before.0.text);
        assert_eq!(after.0.json, before.0.json);
        assert_eq!(after.1.text, before.1.text);
        // The shelf's record without its class: the same words.
        let f = element::record_path(&src, "shelf");
        let text = fs::read_to_string(&f).unwrap();
        fs::write(&f, text.replace("class = \"item\"\n", "")).unwrap();
        assert_eq!(element::read(&src, "shelf").unwrap().class, None);
        assert_eq!(check(false).text, before.0.text);
        assert_eq!(check(true).text, before.1.text);
    }

    /// What `gp theme element check` printed for [`made_up`]'s theme, less
    /// the shelf's class, from gp as it was before the catalogue (built
    /// at the commit before it and run on the same files).
    const CHECK_TEXT: &str = "\
        8 pictures art.txt draws: 2 pose; 1 recipe; 1 differs; 1 recorded; 0 changed; 2 adopted; 0 adopted, changed; 1 none\n\
        recipe (its record, run again, gives the file):\n\
        \x20\x20art/lamp.png  element lamp\n\
        differs (its record, run again, gives other pixels):\n\
        \x20\x20art/tile.png  element tile: 64 pixels differ (100%), mean 26 a channel\n\
        \x20\x20\x20\x20input swatch (file:swatch.png) changed since the build: recorded cac997535805, now feac0bbc9430\n\
        recorded (the record's hash is the file's; its record was not run: it could not be built, or it has a script step, see below):\n\
        \x20\x20art/sign.png  element sign: its script was not run (--run-scripts runs it)\n\
        adopted (kept as it ships: gp can't make it again):\n\
        \x20\x20art/wall.png  element wall\n\
        \x20\x20art/shelf.png  element shelf\n\
        none (no record: gp theme element adopt gives it one):\n\
        \x20\x20art/cup.png\n\
        changed since the record was built:\n\
        \x20\x20tile: input swatch (file:swatch.png) changed since the build: recorded cac997535805, now feac0bbc9430\n\
        scripts not run (gp theme element check --run-scripts runs them, each in a folder of its own):\n\
        \x20\x20sign: step 1 runs scripts/sign/make.sh (sha256 275239824e00e61b0a220e61a41791c7e9b4bd726f8b0c27077a338f8131c9dc)\n\
    ";
    /// The same with `--no-build`.
    const CHECK_TEXT_BY_HASH: &str = "\
        8 pictures art.txt draws: 2 pose; 3 recorded; 0 changed; 2 adopted; 0 adopted, changed; 1 none\n\
        recorded (the record's hash is the file's; no record was run):\n\
        \x20\x20art/lamp.png  element lamp\n\
        \x20\x20art/tile.png  element tile\n\
        \x20\x20art/sign.png  element sign\n\
        adopted (kept as it ships: gp can't make it again):\n\
        \x20\x20art/wall.png  element wall\n\
        \x20\x20art/shelf.png  element shelf\n\
        none (no record: gp theme element adopt gives it one):\n\
        \x20\x20art/cup.png\n\
    ";

    #[test]
    fn a_time_is_printed_as_a_date() {
        assert_eq!(when(0), "1970-01-01 00:00 UTC");
        assert_eq!(when(951_782_400_000 + 3_660_000), "2000-02-29 01:01 UTC");
        assert_eq!(when(1_796_083_200_000), "2026-12-01 00:00 UTC");
    }
}
