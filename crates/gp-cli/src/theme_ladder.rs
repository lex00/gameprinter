//! A ROM theme's ladder: `gp progress GAME/THEME` (docs/progress.md, "A
//! ROM theme's ladder"; GitHub issue 116, landing 2).
//!
//! Every stage is a question over the theme's catalogue
//! (crate::theme_catalogue, read as its JSON) and what the pose run
//! records of its characters' looks ([`gp_mcp::pose`]). Nothing is kept:
//! each call reads the theme and derives every count and the one next
//! step. A stage of the issue's ladder that nothing answers today is
//! listed as not measured yet, with what would measure it, and is never
//! guessed.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use gp_evidence::Paths;
use gp_mcp::pose;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Outcome;
use crate::ladder::{Ladder, Next, Stage, Who};

/// The ladder's kind, and its steps' journey in the loop.
pub(crate) const KIND: &str = "rom theme";

/// The stages, in order: key and name.
const STAGES: [(&str, &str); 12] = [
    ("catalogue", "Catalogue"),
    ("look", "Look"),
    // Actors (GitHub issue 169): the key stays `characters` until the
    // stage counts actors in place of characters.
    ("characters", "Actors"),
    ("recipes", "Recipes"),
    ("items", "Items"),
    ("blocks", "Building blocks"),
    ("stale", "Stale"),
    ("rebuilds", "Rebuilds"),
    ("sound", "Sound"),
    ("in_game", "In the game"),
    ("played", "Played"),
    ("published", "Published"),
];

fn name_of(key: &str) -> &'static str {
    STAGES
        .iter()
        .find(|(k, _)| *k == key)
        .map_or("", |(_, n)| n)
}

/// A catalogue row's source, as far as a stage asks.
#[derive(Debug, Default, Deserialize)]
struct Src {
    #[serde(default)]
    kind: String,
}

/// One picture of the catalogue's JSON: the fields the stages ask of.
#[derive(Debug, Deserialize)]
struct Pic {
    file: String,
    class: String,
    state: String,
    #[serde(default)]
    pose: Option<String>,
    #[serde(default)]
    element: Option<String>,
    #[serde(default)]
    character: String,
    #[serde(default)]
    source: Src,
    #[serde(default)]
    detail: Vec<String>,
    #[serde(default)]
    unknown: Vec<String>,
    #[serde(default)]
    stale: Vec<String>,
    #[serde(default)]
    untold: Vec<String>,
    #[serde(default)]
    approved: bool,
    #[serde(default)]
    lacks_only_gp: bool,
    /// A pose kept as approved by a decision that stands.
    #[serde(default)]
    kept_approved: bool,
    /// Such a pose whose recipe lacks only fields that say unknown: the
    /// decision settles it.
    #[serde(default)]
    recipe_kept: bool,
    /// What changed under such a pose before its decision.
    #[serde(default)]
    kept_stale: Vec<String>,
}

impl Pic {
    /// The picture with its owner, for a line of what is not done.
    fn named(&self) -> String {
        match (&self.pose, &self.element) {
            (Some(c), _) => format!("{} (pose {c})", self.file),
            (None, Some(e)) => format!("{} (element {e})", self.file),
            (None, None) => self.file.clone(),
        }
    }
}

/// The catalogue's JSON, as far as the ladder reads it.
#[derive(Debug, Deserialize)]
pub(crate) struct Cat {
    pictures: usize,
    remake: usize,
    #[serde(default)]
    remake_noted: usize,
    /// How many are adopted pictures kept as shipped by decision.
    #[serde(default)]
    kept: usize,
    #[serde(default)]
    run: Option<PathBuf>,
    #[serde(default)]
    run_note: String,
    /// Where the run folder is: the theme's source, the home, or named.
    #[serde(default)]
    run_place: String,
    theme: PathBuf,
    rows: Vec<Pic>,
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The catalogue's state of a picture its record keeps as shipped by
/// decision (`[kept]`, written by `gp theme element keep`): the owner
/// 2026-12-02, a picture may be kept as it ships and counted, not remade.
/// Such a picture is done wherever a stage asks whether it can be made
/// again. One whose file changed since is `adopted` with a stale reason,
/// and is not this.
const KEPT: &str = "kept";

/// A stage's note for the kept pictures among the ones it counts done.
fn kept_note(n: usize) -> String {
    format!(
        "{} kept as shipped by decision, and counted done",
        plural(n, "is", "are")
    )
}

/// A stage's note for the poses kept as approved by a decision that
/// stands (`[kept]` in a pose's record, written by `gp theme pose keep`;
/// the owner 2026-12-02, after looking at remakes: for some poses the
/// approved picture stays), among the ones it counts done. `one` and
/// `many` say what is counted, with its verb.
fn kept_approved_note(n: usize, one: &str, many: &str) -> String {
    format!(
        "{} kept as approved by decision, and counted done",
        plural(n, one, many)
    )
}

/// The pose editor, as a place on the page.
fn editor(game: &str, theme: &str, cell: &str) -> String {
    format!("gp serve's page for {game} with the theme {theme} picked: POSES, pose {cell}")
}

/// Why a stage that needs the pose run is not measured without one.
fn no_run(cat: &Cat) -> String {
    format!(
        "no run folder was read ({}). The theme's run folder in the home, or the copy an approval keeps in its source folder (pose-run), would measure it.",
        cat.run_note
    )
}

/// Catalogue: every picture art.txt draws has a class other than unknown,
/// or a record.
fn catalogue(g: &str, t: &str, cat: &Cat) -> Stage {
    let q = "does every picture art.txt draws have a class other than unknown, or a record?";
    let none: Vec<&Pic> = cat
        .rows
        .iter()
        .filter(|r| r.class == "unknown" && r.element.is_none())
        .collect();
    let count = |c: &str| cat.rows.iter().filter(|r| r.class == c).count();
    let adopted = cat
        .rows
        .iter()
        .filter(|r| r.class == "unknown" && r.element.is_some())
        .count();
    Stage::counted(
        "catalogue",
        name_of("catalogue"),
        q,
        "pictures",
        cat.pictures,
        none.iter().map(|r| format!("{}: no record", r.file)).collect(),
    )
    .note(format!(
        "{} pose, {} item, {} building block, {} of unknown class with an adopted record",
        count("pose"),
        count("item"),
        count("block"),
        adopted
    ))
    .step(|| Next {
        who: Who::Agent,
        says: "Give each picture with no record one: an element's record gp can run again, or an adopted record for a picture kept as it ships.".into(),
        why: format!(
            "{} art.txt draws {} no record, so nothing says what made {}; the first is {}.",
            plural(none.len(), "picture", "pictures"),
            if none.len() == 1 { "has" } else { "have" },
            if none.len() == 1 { "it" } else { "them" },
            none[0].file
        ),
        cli: Some(format!(
            "gp theme element new {g} {t} ID --kind derived --out FILE --write, or gp theme element adopt {g} {t} FILE --write"
        )),
        page: None,
    })
}

/// Each character's poses, by cell, in the catalogue's order.
fn characters_of(cat: &Cat) -> BTreeMap<&str, Vec<&str>> {
    let mut out: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for r in cat.rows.iter().filter(|r| r.class == "pose") {
        if let (Some(c), false) = (r.pose.as_deref(), r.character.is_empty()) {
            let cells = out.entry(r.character.as_str()).or_default();
            if !cells.contains(&c) {
                cells.push(c);
            }
        }
    }
    out
}

/// Look: each character that has poses has a look anchor that is
/// approved. A character's anchors are the pose its character record
/// names as its look and every pose its poses name as theirs; a
/// character of one pose that names none is its own look.
fn look(g: &str, t: &str, cat: &Cat) -> Stage {
    let q = "does each character that has poses have a look anchor that is approved?";
    let Some(run) = cat.run.as_deref() else {
        return Stage::not_measured("look", name_of("look"), q, &no_run(cat));
    };
    let chars = characters_of(cat);
    // What is not done, with the pose the step is about (None: no anchor).
    let mut left: Vec<(String, &str, Option<String>)> = Vec::new();
    for (name, cells) in &chars {
        let mut anchors: BTreeSet<String> = BTreeSet::new();
        anchors.extend(pose::read_character(run, name).and_then(|c| c.look));
        anchors.extend(cells.iter().filter_map(|c| pose::look_of(run, c)));
        if anchors.is_empty() && cells.len() == 1 {
            anchors.insert(cells[0].to_owned());
        }
        if anchors.is_empty() {
            left.push((
                format!(
                    "{name}: {} poses and no look anchor (its character record names none, and none of its poses names a look)",
                    cells.len()
                ),
                name,
                None,
            ));
        } else if let Some(a) = anchors.iter().find(|a| !pose::approved(run, a)) {
            left.push((
                format!("{name}: its look anchor, pose {a}, is not approved"),
                name,
                Some(a.clone()),
            ));
        }
    }
    let unnamed = cat
        .rows
        .iter()
        .filter(|r| r.class == "pose" && r.character.is_empty())
        .count();
    // A pose the run folder keeps no record of names no character, so
    // nothing is known of its look. With no character known at all the
    // stage is not measured: an empty count would read as done.
    let no_record: BTreeSet<&str> = cat
        .rows
        .iter()
        .filter(|r| r.class == "pose")
        .filter_map(|r| r.pose.as_deref())
        .filter(|c| pose::read(run, c).is_none())
        .collect();
    if chars.is_empty() && !no_record.is_empty() {
        return Stage::not_measured(
            "look",
            name_of("look"),
            q,
            &format!(
                "{} drawn by art.txt {} no record in {}, so no character is known and nothing can be said of a look. The pose's record in that folder would measure it.",
                plural(no_record.len(), "pose", "poses"),
                if no_record.len() == 1 { "has" } else { "have" },
                run.display()
            ),
        );
    }
    let mut s = Stage::counted(
        "look",
        name_of("look"),
        q,
        "characters",
        chars.len(),
        left.iter().map(|(l, _, _)| l.clone()).collect(),
    );
    if unnamed > 0 {
        s = s.note(format!(
            "{} no character and {} not counted",
            plural(unnamed, "pose picture names", "pose pictures name"),
            if unnamed == 1 { "is" } else { "are" }
        ));
    }
    if !no_record.is_empty() {
        s = s.note(format!(
            "{} no record in the run folder read, so {} not measured here: {}",
            plural(no_record.len(), "pose has", "poses have"),
            if no_record.len() == 1 {
                "its look is"
            } else {
                "their looks are"
            },
            no_record.iter().copied().collect::<Vec<_>>().join(", ")
        ));
    }
    if chars.is_empty() {
        s = s.note("no pose names a character, so there is no look to ask for");
    }
    s.step(|| {
        let (_, name, anchor) = &left[0];
        let why = format!(
            "every other pose of {name} is sent its anchor's picked picture as @look, so the anchor is decided before them; {} of {} have an approved one.",
            chars.len() - left.len(),
            plural(chars.len(), "character", "characters")
        );
        match anchor {
            Some(a) => Next {
                who: Who::Person,
                says: format!(
                    "Approve {name}'s look anchor, pose {a}: GENERATE, pick a candidate, APPROVE."
                ),
                why,
                cli: None,
                page: Some(editor(g, t, a)),
            },
            None => Next {
                who: Who::Person,
                says: format!(
                    "Pick the pose of {name} the others copy, and name it as their look in the pose editor."
                ),
                why,
                cli: None,
                page: Some(editor(g, t, chars[name][0])),
            },
        }
    })
}

/// Characters: every pose's picture is approved.
fn characters(g: &str, t: &str, cat: &Cat) -> Stage {
    let q = "is every pose's picture approved?";
    if cat.run.is_none() {
        return Stage::not_measured("characters", name_of("characters"), q, &no_run(cat));
    }
    let poses: Vec<&Pic> = cat.rows.iter().filter(|r| r.class == "pose").collect();
    let open: Vec<&&Pic> = poses.iter().filter(|r| !r.approved).collect();
    Stage::counted(
        "characters",
        name_of("characters"),
        q,
        "pose pictures",
        poses.len(),
        open.iter()
            .map(|r| match &r.pose {
                Some(_) => format!("{}: not approved", r.named()),
                None => format!(
                    "{}: which pose it is a picture of could not be told",
                    r.file
                ),
            })
            .collect(),
    )
    .step(|| {
        let first = open[0];
        let why = format!(
            "{} of {} are approved; the first that is not is {}.",
            poses.len() - open.len(),
            plural(poses.len(), "pose picture", "pose pictures"),
            first.file
        );
        match &first.pose {
            Some(c) => Next {
                who: Who::Person,
                says: format!("Approve pose {c}: GENERATE, pick a candidate, APPROVE."),
                why,
                cli: None,
                page: Some(editor(g, t, c)),
            },
            None => Next {
                who: Who::Agent,
                says: format!(
                    "Find which pose {} is a picture of: made-from.txt names no cell for it.",
                    first.file
                ),
                why,
                cli: Some(format!(
                    "gp theme catalogue {g} {t} --class pose --state none"
                )),
                page: None,
            },
        }
    })
}

/// An actor's state on the Actors stage (research report 116, "Actors
/// stage per actor"; GitHub issue 169), from its poses, each whether it is
/// approved and how many candidates it has: `done` when every pose is
/// approved, `waiting for picks` when one not approved has a candidate to
/// pick, else `no look pose` (nothing made to pick from). An actor with no
/// pose is `done`: it has nothing to make. The pose workspace's rail shows
/// it as the actor's tag and computes none of its own.
pub(crate) fn actor_state(poses: &[(bool, usize)]) -> &'static str {
    if poses.iter().all(|(approved, _)| *approved) {
        "done"
    } else if poses.iter().any(|(approved, n)| !approved && *n > 0) {
        "waiting for picks"
    } else {
        "no look pose"
    }
}

/// Recipes: every approved pose's recipe is complete. A recipe whose only
/// unknown field is gp's version counts, with a note
/// ([`crate::theme_catalogue::LACKS_ONLY_GP`]); any other unknown field,
/// or a picture the recipe names that the run no longer has, blocks,
/// unless the pose is kept as approved by a decision that stands, which
/// settles unknown fields (never a picture that is gone) and is counted
/// apart.
fn recipes(g: &str, t: &str, cat: &Cat) -> Stage {
    let q = "is every approved pose's recipe complete?";
    if cat.run.is_none() {
        return Stage::not_measured("recipes", name_of("recipes"), q, &no_run(cat));
    }
    // One row a pose: a pose drawn by several pictures is one recipe.
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let poses: Vec<&Pic> = cat
        .rows
        .iter()
        .filter(|r| r.class == "pose" && r.approved)
        .filter(|r| r.pose.as_deref().is_some_and(|c| seen.insert(c)))
        .collect();
    let strict = poses.iter().filter(|r| r.state == "complete").count();
    let noted = poses.iter().filter(|r| r.lacks_only_gp).count();
    let kept = poses.iter().filter(|r| r.recipe_kept).count();
    let left: Vec<&&Pic> = poses
        .iter()
        .filter(|r| r.state != "complete" && !r.lacks_only_gp && !r.recipe_kept)
        .collect();
    let lacks = |r: &Pic| {
        let mut parts = Vec::new();
        if !r.unknown.is_empty() {
            parts.push(format!("unknown {}", r.unknown.join(", ")));
        }
        parts.extend(r.detail.iter().cloned());
        if parts.is_empty() {
            parts.push("its recipe was not read".to_owned());
        }
        parts.join("; ")
    };
    let mut s = Stage::counted(
        "recipes",
        name_of("recipes"),
        q,
        "approved poses",
        poses.len(),
        left.iter()
            .map(|r| format!("pose {}: {}", r.pose.as_deref().unwrap_or("?"), lacks(r)))
            .collect(),
    );
    if kept > 0 {
        s = s.note(kept_approved_note(kept, "is", "are"));
    }
    s.note(format!(
        "strict, every field known: {strict} of {}; counting the {noted} whose only unknown field is gp's version: {} of {}",
        poses.len(),
        strict + noted,
        poses.len()
    ))
    .note("a recipe whose only unknown field is gp's version counts as done: a candidate made before gp kept its version never recorded it and nothing can fill it in. Any other unknown field, and a picture the recipe names that the run no longer has, blocks")
    .step(|| {
        let first = left[0];
        let cell = first.pose.as_deref().unwrap_or("?");
        let why = format!(
            "{} of {} lack more than gp's version; the first is pose {cell}: {}.",
            left.len(),
            plural(poses.len(), "approved pose's recipe", "approved poses' recipes"),
            lacks(first)
        );
        if first.unknown.is_empty() {
            Next {
                who: Who::Person,
                says: format!(
                    "Pose {cell}'s recipe names a picture the run no longer has, which nothing can bring back: make the pose again (REGENERATE... in its bar, pick, APPROVE)."
                ),
                why,
                cli: None,
                page: Some(editor(g, t, cell)),
            }
        } else {
            Next {
                who: Who::Gp,
                says: "Fill the recipes from what the run still records.".into(),
                why,
                cli: Some(format!("gp theme pose recipe-fill {g} {t} --write")),
                page: None,
            }
        }
    })
}

/// Items: every item's picture can be made again from its record by any
/// road, or is kept as shipped by decision. The roads: a prompt record
/// that is approved, and a record with no prompt that, run again, gives
/// the file (the catalogue's state complete: a drawn or derived record,
/// or a script record whose proof holds, [`crate::theme_proof`]). A
/// prompt record counts by its approval alone, as it did.
fn items(g: &str, t: &str, cat: &Cat) -> Stage {
    let q = "can every item's picture be made again from its record, or is it kept by decision?";
    let all: Vec<&Pic> = cat.rows.iter().filter(|r| r.class == "item").collect();
    let kept = all.iter().filter(|r| r.state == KEPT).count();
    let lacks = |r: &Pic| {
        let detail = || {
            if r.detail.is_empty() {
                String::new()
            } else {
                format!(": {}", r.detail.join("; "))
            }
        };
        match (r.source.kind.as_str(), r.approved) {
            _ if r.state == KEPT => String::new(),
            ("prompt", true) => String::new(),
            ("prompt", false) => "its prompt record is not approved".to_owned(),
            _ if r.state == "complete" => String::new(),
            ("adopted" | "none", _) => {
                format!("its record's source is {}, not a prompt", r.source.kind)
            }
            _ => format!("its record is {}{}", r.state, detail()),
        }
    };
    let left: Vec<&&Pic> = all.iter().filter(|r| !lacks(r).is_empty()).collect();
    let proved = all
        .iter()
        .filter(|r| r.state == "complete" && r.source.kind != "prompt")
        .count();
    let mut s = Stage::counted(
        "items",
        name_of("items"),
        q,
        "item pictures",
        all.len(),
        left.iter()
            .map(|r| format!("{}: {}", r.named(), lacks(r)))
            .collect(),
    );
    if all.is_empty() {
        s = s.note("no picture is classed item");
    }
    if proved > 0 {
        s = s.note(format!(
            "{} made by a record with no prompt that, run again, gives the file, and counted done",
            plural(proved, "is", "are")
        ));
    }
    if kept > 0 {
        s = s.note(kept_note(kept));
    }
    s.step(|| {
        let first = left[0];
        let id = first.element.as_deref().unwrap_or("ID");
        let why = format!(
            "{} of {} can be made again or are kept by decision; the first that is neither is {}: {}.",
            all.len() - left.len(),
            plural(all.len(), "item picture", "item pictures"),
            first.file,
            lacks(first)
        );
        // Made on a model and approved, as a pose is: the paid call asks
        // for the person's yes, and --write on approve takes a candidate
        // into the theme.
        let make = format!(
            "gp theme element generate {g} {t} {id}, then gp theme element candidates {g} {t} {id}, then gp theme element approve {g} {t} {id} --write"
        );
        match (first.source.kind.as_str(), first.state.as_str()) {
            ("prompt", _) => Next {
                who: Who::Agent,
                says: format!(
                    "Make item {id} from its prompt record and approve a candidate. The paid call asks for the person's yes."
                ),
                why,
                cli: Some(make),
                page: None,
            },
            ("script", "recorded") => Next {
                who: Who::Agent,
                says: format!(
                    "Run item {id}'s record with its script, so the check can say whether it still gives the file and keep the proof. The call asks for the person's yes, since it runs a program."
                ),
                why,
                cli: Some(format!(
                    "gp theme element check {g} {t} --only {id} --run-scripts"
                )),
                page: None,
            },
            ("script" | "steps", _) => Next {
                who: Who::Agent,
                says: format!(
                    "See how item {id}'s record differs from its file, then fix the record, or write the record's result with --write."
                ),
                why,
                cli: Some(format!("gp theme element build {g} {t} {id}")),
                page: None,
            },
            _ => Next {
                who: Who::Agent,
                says: format!(
                    "Give item {id} a prompt record in place of the one it has (gp refuses an id that has a record, so take that one away first), then make it and approve a candidate. The paid call asks for the person's yes."
                ),
                why,
                cli: Some(format!(
                    "gp theme element new {g} {t} {id} --kind prompt --like {} --write, then {make}",
                    first.file
                )),
                page: None,
            },
        }
    })
}

/// Building blocks: every block's record, run again, gives its file, or
/// the block is kept as shipped by decision.
fn blocks(g: &str, t: &str, cat: &Cat) -> Stage {
    let q = "does every building block's record, run again, give its file?";
    let all: Vec<&Pic> = cat.rows.iter().filter(|r| r.class == "block").collect();
    let kept = all.iter().filter(|r| r.state == KEPT).count();
    let left: Vec<&&Pic> = all
        .iter()
        .filter(|r| r.state != "complete" && r.state != KEPT)
        .collect();
    let lacks = |r: &Pic| {
        if r.detail.is_empty() {
            r.state.clone()
        } else {
            format!("{}: {}", r.state, r.detail.join("; "))
        }
    };
    let mut s = Stage::counted(
        "blocks",
        name_of("blocks"),
        q,
        "building block pictures",
        all.len(),
        left.iter()
            .map(|r| format!("{}: {}", r.named(), lacks(r)))
            .collect(),
    );
    if all.is_empty() {
        s = s.note("no picture is classed building block");
    }
    if kept > 0 {
        s = s.note(kept_note(kept));
    }
    s.step(|| {
        let first = left[0];
        let id = first.element.as_deref().unwrap_or("ID");
        let why = format!(
            "{} of {} rebuild; the first that does not is {}: {}.",
            all.len() - left.len(),
            plural(all.len(), "building block picture", "building block pictures"),
            first.file,
            lacks(first)
        );
        if first.state == "recorded" {
            Next {
                who: Who::Agent,
                says: format!(
                    "Run element {id}'s record with its script, so the check can say whether it still gives the file and keep the proof. The call asks for the person's yes, since it runs a program."
                ),
                why,
                cli: Some(format!("gp theme element check {g} {t} --only {id} --run-scripts")),
                page: None,
            }
        } else {
            Next {
                who: Who::Agent,
                says: format!(
                    "See how element {id}'s record differs from its file, then fix the record, or write the record's result with --write."
                ),
                why,
                cli: Some(format!("gp theme element build {g} {t} {id}")),
                page: None,
            }
        }
    })
}

/// Stale: no picture was made from something that changed since. A
/// picture kept as shipped by decision is made from nothing gp reads, and
/// is done; one whose file changed since it was adopted is not kept.
fn stale(g: &str, t: &str, cat: &Cat) -> Stage {
    let q = "is every picture made from what its inputs are now?";
    let left: Vec<&Pic> = cat
        .rows
        .iter()
        .filter(|r| !r.stale.is_empty() && r.state != KEPT)
        .collect();
    let kept = cat.rows.iter().filter(|r| r.state == KEPT).count();
    // A pose kept as approved: what changed before its decision is what
    // the decision was made against (the catalogue's `kept_stale`), and a
    // change after it is in `stale` again.
    let kept_poses = cat
        .rows
        .iter()
        .filter(|r| r.kept_approved && !r.kept_stale.is_empty() && r.stale.is_empty())
        .count();
    let untold = cat.rows.iter().filter(|r| !r.untold.is_empty()).count();
    let mut s = Stage::counted(
        "stale",
        name_of("stale"),
        q,
        "pictures",
        cat.pictures,
        left.iter()
            .map(|r| {
                format!(
                    "{}: {}{}",
                    r.named(),
                    r.stale[0],
                    match r.stale.len() {
                        1 => String::new(),
                        n => format!(" (and {} more)", n - 1),
                    }
                )
            })
            .collect(),
    );
    if kept > 0 {
        s = s.note(kept_note(kept));
    }
    if kept_poses > 0 {
        s = s.note(format!(
            "{} kept as approved by decision against what changed before it, and counted not stale",
            plural(kept_poses, "pose picture is", "pose pictures are")
        ));
    }
    if untold > 0 {
        s = s.note(format!(
            "for {} the catalogue could not tell whether something changed, and {} counted as not stale (gp theme catalogue {g} {t} says why under `could not tell`)",
            plural(untold, "picture", "pictures"),
            if untold == 1 { "it is" } else { "they are" }
        ));
    }
    s.step(|| {
        let first = left[0];
        let why = format!(
            "{} made from something that changed since; the first is {}: {}.",
            plural(left.len(), "picture was", "pictures were"),
            first.file,
            first.stale[0]
        );
        match (&first.pose, &first.element) {
            (Some(c), _) => Next {
                who: Who::Person,
                says: format!(
                    "Make pose {c} again with its words and look as they are now, and approve the result."
                ),
                why,
                // The command that makes it again (GitHub issue 179): its
                // dry run says the call and its cost.
                cli: Some(regenerate(g, t, c)),
                page: Some(editor(g, t, c)),
            },
            (None, Some(e)) if first.source.kind == "prompt" => Next {
                who: Who::Agent,
                says: format!(
                    "Make element {e} again from its record, see its derived pictures old against new, and approve the result."
                ),
                why,
                cli: Some(regenerate(g, t, e)),
                page: None,
            },
            (None, Some(e)) => Next {
                who: Who::Agent,
                says: format!(
                    "Build element {e} again from its inputs as they are now; --write makes the file the record's result."
                ),
                why,
                cli: Some(format!("gp theme element build {g} {t} {e}")),
                page: None,
            },
            (None, None) => Next {
                who: Who::Agent,
                says: "List the stale pictures with what changed under each.".into(),
                why,
                cli: Some(format!("gp theme catalogue {g} {t} --stale")),
                page: None,
            },
        }
    })
}

/// The command that makes a picture with a record again, as a dry run
/// first (GitHub issue 179).
fn regenerate(g: &str, t: &str, id: &str) -> String {
    format!("gp theme picture regenerate {g} {t} {id} --dry-run")
}

/// Rebuilds: the catalogue's count of pictures that can be made again
/// from what is kept, strict and with the gp-version note, and with them
/// the pictures kept as shipped by decision, which are done here and
/// counted apart: the note always prints both numbers. A pose kept as
/// approved by a decision that stands, whose recipe lacks only fields
/// that say unknown, is done here too, with a note of its own.
fn rebuilds(g: &str, t: &str, cat: &Cat) -> Stage {
    let q = "can every picture be made again from what is kept?";
    let left: Vec<&Pic> = cat
        .rows
        .iter()
        .filter(|r| r.state != "complete" && !r.lacks_only_gp && r.state != KEPT && !r.recipe_kept)
        .collect();
    let adopted = left.iter().filter(|r| r.state == "adopted").count();
    let kept_poses = cat.rows.iter().filter(|r| r.recipe_kept).count();
    let mut s = Stage::counted(
        "rebuilds",
        name_of("rebuilds"),
        q,
        "pictures",
        cat.pictures,
        left.iter()
            .map(|r| format!("{}: {}", r.named(), r.state))
            .collect(),
    )
    .note(format!(
        "strict, as the catalogue counts complete: {} of {}; counting the {} whose recipe lacks only gp's version: {} of {}",
        cat.remake,
        cat.pictures,
        plural(cat.remake_noted, "pose's picture", "poses' pictures"),
        cat.remake + cat.remake_noted,
        cat.pictures
    ))
    .note(format!(
        "{} of {} can be made again; {} more {} kept as shipped by decision",
        cat.remake + cat.remake_noted,
        cat.pictures,
        cat.kept,
        if cat.kept == 1 { "is" } else { "are" }
    ));
    if kept_poses > 0 {
        s = s.note(kept_approved_note(
            kept_poses,
            "pose picture is",
            "pose pictures are",
        ));
    }
    if adopted > 0 {
        s = s.note(format!(
            "{} adopted with no decision recorded, which gp cannot make again: each counts as not done until it has a record gp can run, or gp theme element keep records the decision that it stays as it ships",
            plural(adopted, "picture is", "pictures are")
        ));
    }
    s.step(|| {
        let first = left[0];
        let make = format!(
            "gp theme catalogue {g} {t} --state {}, then gp theme element new {g} {t} ID --kind derived --out FILE --write, then gp theme element build {g} {t} ID --write",
            first.state
        );
        let why = format!(
            "{} of {} are done ({} can be made again, {} kept as shipped by decision{}); the first that is not is {}: {}.",
            cat.pictures - left.len(),
            plural(cat.pictures, "picture", "pictures"),
            cat.remake + cat.remake_noted,
            cat.kept,
            match kept_poses {
                0 => String::new(),
                n => format!(", {n} kept as approved by decision"),
            },
            first.file,
            first.state
        );
        if let (Some(id), "prompt") = (
            first.pose.as_ref().or(first.element.as_ref()),
            first.source.kind.as_str(),
        ) {
            // A picture made by a call whose record lacks what makes it
            // again: a regenerate's new candidate, approved, records it
            // (GitHub issue 179).
            Next {
                who: Who::Agent,
                says: format!(
                    "Make {id} again from its record with today's gp, which records all a remake needs, and approve the result."
                ),
                why,
                cli: Some(regenerate(g, t, id)),
                page: None,
            }
        } else if first.state == "adopted" {
            Next {
                who: Who::Agent,
                says: "List the pictures in state adopted and give each a record gp can run again, then build it. Where the owner decided a picture stays as it ships, write that decision into its record with gp theme element keep, which asks for the person's yes.".into(),
                why,
                cli: Some(format!(
                    "{make}; or gp theme element keep {g} {t} {} --why TEXT --write",
                    first.element.as_deref().unwrap_or("ID")
                )),
                page: None,
            }
        } else {
            Next {
                who: Who::Agent,
                says: format!(
                    "List the pictures in state {} and give each a record gp can run again, then build it.",
                    first.state
                ),
                why,
                cli: Some(make),
                page: None,
            }
        }
    })
}

/// The ladder of theme `t` of game `g`, from its catalogue.
pub(crate) fn ladder(g: &str, t: &str, cat: &Cat) -> Ladder {
    let nm = |key: &str, q: &str, why: &str| Stage::not_measured(key, name_of(key), q, why);
    let stages = vec![
        catalogue(g, t, cat),
        look(g, t, cat),
        characters(g, t, cat),
        recipes(g, t, cat),
        items(g, t, cat),
        blocks(g, t, cat),
        stale(g, t, cat),
        rebuilds(g, t, cat),
        nm(
            "sound",
            "does every sound role have a file with a recipe?",
            "nothing records what made a theme's sound files: no sound has a record or a recipe. A record with a recipe for each sound role would measure it (GitHub issue 116, section 2.2, T5).",
        ),
        nm(
            "in_game",
            "do the theme's checks in the game all pass, on checks that were graded?",
            "the frame checks and gp theme look check exist, and nothing says which of them agree with the owner's own picks, so their pass or fail decides nothing yet. Checks graded against the approved poses' candidates would measure it (GitHub issue 116, section 3.5).",
        ),
        nm(
            "played",
            "did the owner play the theme and accept this version, with no report open?",
            "nothing records the owner's acceptance of a theme as played: no report is kept as data and no accept names a theme version. Reports as records and an ACCEPT on a version, the hash of art.txt and its files, would measure it (GitHub issue 116, section 2.4).",
        ),
        nm(
            "published",
            "does the page offer this version of the theme?",
            "this ladder does not read the game's theme index, so it cannot say whether the version that is here is the one published. A read of the index against the theme's files would measure it.",
        ),
    ];
    let mut read = vec![format!("the catalogue of {}", cat.theme.display())];
    read.push(match &cat.run {
        // The home is read only for a theme no pose of which has landed.
        Some(r) if cat.run_place == crate::theme_catalogue::PLACE_HOME => format!(
            "the poses of {}, the home's run folder: the theme's source keeps no pose run, so none of them is in the games repo",
            r.display()
        ),
        Some(r) => format!("the poses of {}", r.display()),
        None => format!("no run folder ({})", cat.run_note),
    });
    Ladder::of(&format!("{g}/{t}"), KIND, stages, read)
}

/// The folders of theme `t` of game `g` in the games checkout: its
/// theme/ folder and its source folder.
fn folders(games: &Path, g: &str, t: &str) -> (PathBuf, PathBuf) {
    let themes = games.join(g).join("themes");
    (
        themes.join(t).join("theme"),
        themes.join(format!("{t}-src")),
    )
}

/// The ladder of a theme in the games checkout `games`, derived now. `run`
/// names the run folder; None finds it as the catalogue does.
pub(crate) fn derive(
    paths: &Paths,
    games: &Path,
    g: &str,
    t: &str,
    run: Option<&Path>,
) -> Result<Ladder> {
    let (theme_dir, src) = folders(games, g, t);
    if !theme_dir.join("art.txt").is_file() {
        bail!(
            "no theme {t} of {g}: {} has no art.txt",
            theme_dir.display()
        );
    }
    let v = crate::theme_catalogue::read(paths, g, t, &theme_dir, &src, run)?;
    let mut cat: Cat = serde_json::from_value(v).context("reading the catalogue's JSON")?;
    // Approvals are read from the theme's verdicts when it has them
    // (GitHub issue 209), and Played is the owner's verdict on the theme.
    let vs = verdicts::apply(&mut cat, &src);
    let mut l = ladder(g, t, &cat);
    if let Some(vs) = &vs {
        let mut stages = std::mem::take(&mut l.stages);
        for s in &mut stages {
            if s.key == "played" {
                *s = verdicts::played(g, t, &theme_dir.join("art.txt"), vs);
            }
        }
        let mut read = std::mem::take(&mut l.read);
        read.push(format!(
            "the verdicts of {}: a pose or element is approved when a verdict that stands approves it",
            gp_theme_records::verdict::path(&src).display()
        ));
        l = Ladder::of(&l.subject, KIND, stages, read);
    }
    // The home's run when it is not linked to the theme's source (GitHub
    // issues 129 and 141). A note only: no stage's count reads it.
    let home = pose::run_dir(&paths.home, g, t);
    // The source is read though the home has approved more: one line.
    if run.is_none()
        && pose::has_source_run(&src)
        && let Some(words) = pose::source_behind_words(&pose::source_run(&src), &home)
    {
        l.read.push(words);
    }
    Ok(l)
}

/// The themes of game `g` that have a ladder: each folder of GAME/themes
/// with a theme/art.txt and a source folder beside it (NAME-src).
pub(crate) fn themes_in(games: &Path, g: &str) -> Vec<String> {
    let dir = games.join(g).join("themes");
    let mut out: Vec<String> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|t| {
            let (theme_dir, src) = folders(games, g, t);
            theme_dir.join("art.txt").is_file() && src.is_dir()
        })
        .collect();
    out.sort();
    out
}

/// The ladder's first unfinished stage as the loop's answer, with its
/// step open (crate::steps): one derived step a theme, touching
/// `theme:GAME/THEME`, whose commands are the ones its command line
/// names. None when no measured stage has anything left.
pub(crate) fn answer(l: &Ladder) -> Option<crate::next::Answer> {
    use crate::next as n;
    let (stage, next) = (l.first()?, l.next.as_ref()?);
    let mut s = n::step(
        match next.who {
            Who::Gp => n::Who::Tools,
            Who::Agent => n::Who::Agent,
            Who::Person => n::Who::Person,
        },
        next.says.clone(),
    )
    .touch(format!("theme:{}", l.subject));
    if let Some(c) = &next.cli {
        s = s.cli(c.clone());
    }
    if let Some(p) = &next.page {
        s = s.page(p.clone());
    }
    // The id holds while every stage's count does.
    let facts = json!({
        "stages": l.stages.iter().map(|s| json!({
            "key": s.key,
            "measured": s.measured,
            "done": s.done,
            "total": s.total,
        })).collect::<Vec<_>>(),
    });
    let mut steps = [s];
    let open = crate::steps::settle(KIND, Some(&l.subject), &facts, &mut steps);
    let [next_step] = steps;
    Some(n::Answer {
        version: n::VERSION,
        journey: KIND,
        subject: Some(l.subject.clone()),
        stage: n::StageId {
            id: stage.key.clone(),
            n: u8::try_from(stage.n).unwrap_or(u8::MAX),
            of: u8::try_from(l.stages.len()).unwrap_or(u8::MAX),
            name: name_of(&stage.key),
        },
        stands: format!("{} {}", crate::ladder::stands(l), next.why),
        next: next_step,
        also: Vec::new(),
        open,
        halted: None,
        running: Vec::new(),
        waits_for_yes: Vec::new(),
        clue: None,
        changes: 0,
        page_changes: 0,
        facts,
        steps: Vec::new(),
        copies: Vec::new(),
    })
}

/// Every theme's answer in the games checkout, for `gp loop steps`: each
/// game's themes that have a source folder, in the games' order.
pub(crate) fn answers(paths: &Paths, games: &Path, all: &[String]) -> Vec<crate::next::Answer> {
    let mut out = Vec::new();
    for g in all {
        for t in themes_in(games, g) {
            out.extend(kept_answer(paths, games, g, &t));
        }
    }
    out
}

/// What a theme's derivation reads, as one number: every file and folder
/// under the theme's folder (`GAME/themes/THEME`), its source folder
/// (`THEME-src`, which holds the pose run), the home's run folder, and
/// the pose run that one is linked to when it is another place, each by
/// its path, its size and when it was last written. A landing, an
/// approval, a make and an edit by hand each write a file under one of
/// these, so the number changes. With it comes the newest time of writing
/// among them: a file system keeps that time only so finely, so a file
/// written twice within a moment at the same size can keep one time, and
/// an answer derived within [`SETTLE`] of the newest write is not kept
/// (as git does not trust a file as old as its index). What the number
/// cannot see: a file changed at the same size with its time of writing
/// set back by hand (`touch -r`).
fn stamp(paths: &Paths, games: &Path, g: &str, t: &str) -> (u64, Option<std::time::SystemTime>) {
    use std::hash::{Hash, Hasher};
    type Seen = (
        std::collections::hash_map::DefaultHasher,
        Option<std::time::SystemTime>,
    );
    fn walk(d: &Path, depth: usize, seen: &mut Seen) {
        let mut all: Vec<_> = std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .collect();
        all.sort_by_key(std::fs::DirEntry::file_name);
        for e in all {
            e.file_name().hash(&mut seen.0);
            // A link is followed: what it names is what is read.
            let Ok(m) = std::fs::metadata(e.path()) else {
                0u8.hash(&mut seen.0);
                continue;
            };
            m.len().hash(&mut seen.0);
            m.modified().ok().hash(&mut seen.0);
            seen.1 = seen.1.max(m.modified().ok());
            if m.is_dir() && depth < 24 {
                1u8.hash(&mut seen.0);
                walk(&e.path(), depth + 1, seen);
                2u8.hash(&mut seen.0);
            }
        }
    }
    let home = pose::run_dir(&paths.home, g, t);
    let themes = games.join(g).join("themes");
    let mut roots = vec![
        themes.join(t),
        themes.join(format!("{t}-src")),
        home.clone(),
    ];
    if let Some(linked) = pose::linked_source(&home).filter(|l| !l.starts_with(&roots[1])) {
        roots.push(linked);
    }
    let mut seen: Seen = (std::collections::hash_map::DefaultHasher::new(), None);
    for r in &roots {
        r.hash(&mut seen.0);
        let m = std::fs::metadata(r).ok();
        m.as_ref()
            .map(|m| (m.len(), m.modified().ok()))
            .hash(&mut seen.0);
        seen.1 = seen.1.max(m.and_then(|m| m.modified().ok()));
        walk(r, 0, &mut seen);
    }
    (seen.0.finish(), seen.1)
}

/// How long after the newest write an answer is derived again on each
/// ask before it is kept ([`stamp`]).
const SETTLE: std::time::Duration = std::time::Duration::from_secs(2);

/// A theme's answer as last derived, with the [`stamp`] it was derived at
/// and how many times it has been derived in this process.
#[derive(Default)]
struct KeptAnswer {
    at: Option<u64>,
    /// Whether the newest write was at least [`SETTLE`] before the stamp
    /// was taken: only then is the answer given again.
    settled: bool,
    answer: Option<crate::next::Answer>,
    derived: u64,
}

type KeptKey = (PathBuf, PathBuf, String, String);

fn kept_of(
    paths: &Paths,
    games: &Path,
    g: &str,
    t: &str,
) -> std::sync::Arc<std::sync::Mutex<KeptAnswer>> {
    static KEPT: std::sync::Mutex<BTreeMap<KeptKey, std::sync::Arc<std::sync::Mutex<KeptAnswer>>>> =
        std::sync::Mutex::new(BTreeMap::new());
    let key = (
        paths.home.clone(),
        games.to_path_buf(),
        g.to_owned(),
        t.to_owned(),
    );
    KEPT.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .entry(key)
        .or_default()
        .clone()
}

/// The theme's answer for `gp loop steps`: the one kept from the last
/// derivation in this process while nothing the derivation reads has
/// changed since ([`stamp`]), else derived now and kept. gp serve asks
/// every few seconds, for the page and for its runner, and a derivation
/// of a large theme takes seconds (GitHub issue 230). Two asks at once
/// wait for one derivation: the second finds the first's answer kept.
/// The stamp is taken before the derivation, so a write made while it
/// runs is seen by the next ask, and an answer derived within [`SETTLE`]
/// of the newest write is derived again on the next ask.
fn kept_answer(paths: &Paths, games: &Path, g: &str, t: &str) -> Option<crate::next::Answer> {
    let kept = kept_of(paths, games, g, t);
    let mut k = kept
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let taken = std::time::SystemTime::now();
    let (now, newest) = stamp(paths, games, g, t);
    if k.at != Some(now) || !k.settled {
        // One read of each folder's link file for the whole derivation.
        k.answer = pose::links_read_once(|| derive(paths, games, g, t, None))
            .ok()
            .and_then(|l| answer(&l));
        k.at = Some(now);
        k.settled = newest.is_none_or(|n| n + SETTLE <= taken);
        k.derived += 1;
    }
    k.answer.clone()
}

/// How many times the theme's answer has been derived in this process.
#[cfg(test)]
fn derivations(paths: &Paths, games: &Path, g: &str, t: &str) -> u64 {
    kept_of(paths, games, g, t)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .derived
}

/// `GAME/THEME` as a ladder's subject: two names with one slash between
/// them. A folder that holds a game's model is a game, whatever its path.
pub(crate) fn subject(s: &str) -> Option<(&str, &str)> {
    let name = |n: &str| {
        !n.is_empty()
            && n.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    if Path::new(s).join("model.toml").is_file() {
        return None;
    }
    s.split_once('/').filter(|(g, t)| name(g) && name(t))
}

/// `gp progress GAME/THEME [--next]`.
pub(crate) fn run(paths: &Paths, g: &str, t: &str, next: bool) -> Result<Outcome> {
    let games = crate::roms_cmd::games_dir(None)
        .context("no games checkout found: run it there, or set GP_GAMES_DIR")?;
    let l = derive(paths, &games, g, t, None)?;
    if !next {
        return Ok(Outcome::ok(
            serde_json::to_value(&l)?,
            crate::ladder::text(&l),
        ));
    }
    // The step as the loop lists it, so the id here is the one gp loop
    // steps and gp_run's `step` know.
    let text = crate::ladder::next_text(&l);
    let mut v: Value = match answer(&l) {
        Some(mut a) => {
            crate::wrong::apply_home(&paths.home, &mut a);
            crate::next::json_of(&a)
        }
        None => json!({
            "version": crate::next::VERSION,
            "journey": KIND,
            "subject": l.subject,
            "stands": crate::ladder::stands(&l),
            "next": null,
            "open": [],
        }),
    };
    v["why"] = json!(l.next.as_ref().map(|n| n.why.clone()));
    v["text"] = json!(text);
    Ok(Outcome::ok(v, text))
}

#[cfg(test)]
mod tests;
mod verdicts;
