//! The element dossier (.claude/skills/element-extraction, "Output"),
//! written by `gp element inputs` and `gp element explain` as they run
//! (row element-run-dossier), so the skill's rules hold without a session
//! keeping them.
//!
//! Each run on an element adds what it found to
//! `$GP_HOME/work/elements/GAME/ELEMENT.json` (the record, schema
//! [`SCHEMA`]) and writes `ELEMENT.md` beside it: the skill's six tables
//! (Assets, Routines, Inputs, Model, Clips, Gaps) and the checks the record
//! can answer. A run that finds a routine, an input or a gap the record
//! hadn't got appends one row to `$GP_HOME/work/elements/notes-log.md`, the
//! skill's notes log (docs/research/deterministic-inference.md's is a
//! snapshot from game-printer). The record holds no dates, so the same runs
//! give the same dossier; only the notes log is dated.
//!
//! "Code before clips" is a mark on each clip's run: a check when every
//! routine the run asked about (the writer of the byte or measure, what
//! drew and moved the thing at a spot) was in the record before it, read
//! from code by an earlier run; a sample when this run found one of them.
//! A routine with no check is listed: no clip has been chosen for it yet.

use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result};
use clap::Args;
use gp_evidence::Paths;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The JSON shape of a dossier's record. A change to it bumps this.
pub const SCHEMA: &str = "gp element dossier 1";

/// How a run names its element's dossier, shared by `gp element inputs`
/// and `gp element explain`.
#[derive(Args, Clone, Default, Debug)]
pub struct DossierArgs {
    /// The element this run is about, whose dossier it adds to
    /// ($GP_HOME/work/elements/GAME/ELEMENT.md). Default: --entity, the
    /// measure's kind (bodies.KIND[n].f, entities.KIND[n].f), or the
    /// object at the spot; with none, no dossier is written.
    #[arg(long)]
    pub element: Option<String>,
    /// Write no dossier and no notes-log row.
    #[arg(long)]
    pub no_dossier: bool,
}

#[derive(Args, Clone, Debug)]
pub struct ShowArgs {
    /// The game's package folder (games/GAME).
    #[arg(long)]
    pub run: PathBuf,
    /// The element, as its dossier is named.
    #[arg(long)]
    pub element: String,
    /// The model folder whose entity fills the Model table; by default the
    /// game's own.
    #[arg(long)]
    pub model: Option<PathBuf>,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Dossier {
    pub schema: String,
    pub game: String,
    pub element: String,
    pub assets: Vec<Asset>,
    pub routines: Vec<Routine>,
    pub inputs: Vec<Input>,
    pub clips: Vec<ClipRun>,
    pub gaps: Vec<GapRow>,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Asset {
    /// slot, object, picture or tile.
    pub what: String,
    pub name: String,
    pub from: String,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Routine {
    pub name: String,
    /// What the runs saw it do ("writes ENEMY_X+x", "draws", "moves").
    pub roles: Vec<String>,
    pub called_from: Vec<String>,
    /// The clip whose run found it.
    pub found_on: String,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Input {
    /// The routine that read it.
    pub routine: String,
    pub label: String,
    /// random, timer, player state, tile data... (empty where the run
    /// gives none).
    pub role: String,
    /// value, index, pointer or branch.
    pub how: String,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct ClipRun {
    pub clip: String,
    pub frame: u64,
    /// What the run asked about: a measure, a byte or a spot.
    pub asked: String,
    /// The command that ran.
    pub by: String,
    /// The routines it asked about (the writers, what drew and moved it).
    pub routines: Vec<String>,
    /// The branches the slice took, "ROUTINE PC taken" or "not taken".
    pub branches: Vec<String>,
    /// check or sample ("Code before clips").
    pub mark: String,
    /// The routines this run found first (a sample's reason).
    pub found: Vec<String>,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct GapRow {
    pub says: String,
    pub clip: String,
    pub frame: u64,
}

/// What one run found, before it is added to a record.
#[derive(Default, Debug, Clone)]
pub struct Finding {
    pub clip: String,
    pub frame: u64,
    pub asked: String,
    pub by: String,
    pub assets: Vec<Asset>,
    /// The routines the run asked about, each with its role and caller.
    pub asked_routines: Vec<(String, String, Option<String>)>,
    /// Other routines it named (feeds, earlier writes), with their roles.
    pub other_routines: Vec<(String, String, Option<String>)>,
    pub inputs: Vec<Input>,
    pub branches: Vec<String>,
    pub gaps: Vec<String>,
}

/// What adding a finding changed.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Added {
    pub mark: String,
    pub new_routines: Vec<String>,
    pub new_inputs: Vec<Input>,
    pub new_gaps: Vec<String>,
    /// The clip's run was in the record already: nothing marked again.
    pub again: bool,
}

fn s(v: &Value) -> Option<String> {
    match v {
        Value::String(x) if !x.is_empty() => Some(x.clone()),
        Value::Number(n) => n.as_u64().map(|a| format!("${a:04X}")),
        _ => None,
    }
}

fn arr(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn push_unique<T: PartialEq>(v: &mut Vec<T>, x: T) -> bool {
    if v.contains(&x) {
        false
    } else {
        v.push(x);
        true
    }
}

/// A byte's writer routine: the NES slice's `routine`, the Z80's
/// `routine_name` (its `routine` is the entry address).
fn writer_of(b: &Value) -> Option<String> {
    s(&b["writer"]["routine_name"])
        .filter(|n| n != "?")
        .or_else(|| s(&b["writer"]["routine"]))
}

/// The reads and branches of one slice (a byte's, a feed's) as inputs.
fn slice_inputs(f: &mut Finding, b: &Value, writer: &str) {
    for r in arr(&b["reads"]) {
        let Some(label) = s(&r["name"]) else { continue };
        let routine = s(&r["by"]).unwrap_or_else(|| writer.to_owned());
        push_unique(
            &mut f.inputs,
            Input {
                routine,
                label,
                role: s(&r["role"]).unwrap_or_default(),
                how: s(&r["how"]).unwrap_or_default(),
            },
        );
    }
    for br in arr(&b["branches"]) {
        let routine = s(&br["routine"]).unwrap_or_else(|| writer.to_owned());
        let pc = s(&br["pc"]).unwrap_or_default();
        let way = match (&br["taken"], &br["fell"]) {
            (Value::Bool(true), _) => "taken".to_owned(),
            (Value::Bool(false), _) => "not taken".to_owned(),
            (t, fl) => format!("taken {} fell {}", t, fl),
        };
        push_unique(&mut f.branches, format!("{routine} {pc} {way}"));
    }
    for g in arr(&b["gaps"]) {
        if let Some(says) = s(&g["says"]) {
            push_unique(&mut f.gaps, says);
        }
    }
}

/// One byte of `gp element inputs` (or the slice of an explain hop).
fn byte_finding(f: &mut Finding, b: &Value, asked: bool) {
    if b["written"] == false {
        if let Some(note) = s(&b["note"]) {
            push_unique(
                &mut f.gaps,
                format!("{}: {note}", s(&b["name"]).unwrap_or_default()),
            );
        }
        return;
    }
    let Some(w) = writer_of(b) else { return };
    let role = format!(
        "writes {}",
        s(&b["name"]).or_else(|| s(&b["addr"])).unwrap_or_default()
    );
    let entry = (w.clone(), role, s(&b["writer"]["call"]));
    if asked {
        push_unique(&mut f.asked_routines, entry);
    } else {
        push_unique(&mut f.other_routines, entry);
    }
    slice_inputs(f, b, &w);
    for fd in arr(&b["feeds"]) {
        if let Some(fw) = writer_of(fd) {
            let through = s(&fd["through"]).unwrap_or_default();
            push_unique(
                &mut f.other_routines,
                (
                    fw.clone(),
                    format!("sets {through} earlier in the frame"),
                    s(&fd["writer"]["call"]),
                ),
            );
            slice_inputs(f, fd, &fw);
        }
    }
    for e in arr(&b["earlier"]) {
        if let Some(ew) = writer_of(e) {
            let through = s(&e["through"]).unwrap_or_default();
            push_unique(
                &mut f.other_routines,
                (
                    ew,
                    format!("sets {through} on an earlier frame"),
                    s(&e["writer"]["call"]),
                ),
            );
        }
    }
}

/// What `gp element inputs`'s JSON says about its element.
pub fn from_inputs(v: &Value) -> Finding {
    let frame = v["frame"].as_u64().unwrap_or(0);
    let asked = match (s(&v["measure"]), arr(&v["bytes"])) {
        (Some(m), _) => format!("measure {m}"),
        (None, bytes) => format!(
            "byte {}",
            bytes
                .iter()
                .filter_map(|b| s(&b["name"]).or_else(|| s(&b["addr"])))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    let mut f = Finding {
        clip: s(&v["clip"]).unwrap_or_default(),
        frame,
        asked: format!("{asked} on frame {frame}"),
        by: "gp element inputs".into(),
        ..Finding::default()
    };
    if let (Some(k), Some(sl)) = (
        s(&v["entity"]).or_else(|| s(&v["measure"])),
        v["slot"].as_u64(),
    ) {
        push_unique(
            &mut f.assets,
            Asset {
                what: "slot".into(),
                name: format!("{} slot {sl}", kind_of(&k).unwrap_or(k)),
                from: "the lockstep's pairing".into(),
            },
        );
    }
    for b in arr(&v["bytes"]) {
        byte_finding(&mut f, b, true);
    }
    for r in arr(&v["entity_routines"]) {
        if let Some(n) = s(r) {
            push_unique(
                &mut f.other_routines,
                (n, "writes the entity's bytes".into(), None),
            );
        }
    }
    for g in arr(&v["gaps"]) {
        if let Some(says) = s(&g["says"]) {
            push_unique(&mut f.gaps, says);
        }
    }
    f
}

/// What `gp element explain`'s JSON says about the thing at its spot.
pub fn from_explain(v: &Value) -> Finding {
    let frame = v["frame"].as_u64().unwrap_or(0);
    let spot = match &v["spot"] {
        Value::Null => String::new(),
        x => x
            .as_object()
            .map(|o| {
                ["x", "y", "w", "h"]
                    .iter()
                    .filter_map(|k| o.get(*k).and_then(Value::as_i64))
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_else(|| x.to_string()),
    };
    let mut f = Finding {
        clip: s(&v["clip"]).unwrap_or_default(),
        frame,
        asked: format!("spot {spot} on frame {frame}"),
        by: "gp element explain".into(),
        ..Finding::default()
    };
    let o = &v["object"];
    if let Some(thing) = s(&o["thing"]) {
        let name = match o["slot"].as_u64() {
            Some(n) => format!("{thing} slot {n}"),
            None => thing,
        };
        push_unique(
            &mut f.assets,
            Asset {
                what: "object".into(),
                name,
                from: s(&o["from"]).unwrap_or_default(),
            },
        );
    }
    for sp in arr(&v["drawn"]["sprites"]) {
        if let Some(p) = sp["picture"]
            .as_u64()
            .map(|p| format!("{p:#04x}"))
            .or_else(|| s(&sp["picture"]))
        {
            push_unique(
                &mut f.assets,
                Asset {
                    what: "picture".into(),
                    name: p,
                    from: format!("sprite {} as drawn", sp["index"]),
                },
            );
        }
    }
    if let Some(t) = v["drawn"]["tile"].as_object()
        && let Some(n) = t.get("name").and_then(s)
    {
        push_unique(
            &mut f.assets,
            Asset {
                what: "tile".into(),
                name: n,
                from: "the model's lifted metatiles".into(),
            },
        );
    }
    let hop = |f: &mut Finding, h: &Value, role: &str| {
        if h["written"] != true {
            return;
        }
        let Some(r) = s(&h["routine"]) else { return };
        push_unique(&mut f.asked_routines, (r.clone(), role.to_owned(), None));
        slice_inputs(f, &h["slice"], &r);
        for fd in arr(&h["slice"]["feeds"]) {
            if let Some(fw) = writer_of(fd) {
                let through = s(&fd["through"]).unwrap_or_default();
                push_unique(
                    &mut f.other_routines,
                    (
                        fw.clone(),
                        format!("sets {through} earlier in the frame"),
                        None,
                    ),
                );
                slice_inputs(f, fd, &fw);
            }
        }
    };
    if !v["drawn_by"].is_null() {
        hop(&mut f, &v["drawn_by"], "draws");
    }
    for h in arr(&v["moved_by"]) {
        hop(&mut f, h, "moves");
    }
    for u in arr(&v["unknown"]) {
        if let Some(says) = s(u)
            && !says.starts_with("the model's side: not run")
        {
            push_unique(&mut f.gaps, format!("not determined: {says}"));
        }
    }
    f
}

/// The kind in a measure's path: `bodies.walker[1].vy` and
/// `entities.walker[0].x` are the walker's.
pub fn kind_of(measure: &str) -> Option<String> {
    let rest = measure
        .strip_prefix("bodies.")
        .or_else(|| measure.strip_prefix("entities."))?;
    let k = rest.split(['[', '.']).next()?;
    (!k.is_empty()).then(|| k.to_owned())
}

impl Dossier {
    pub fn new(game: &str, element: &str) -> Dossier {
        Dossier {
            schema: SCHEMA.into(),
            game: game.into(),
            element: element.into(),
            ..Dossier::default()
        }
    }

    /// Adds one run's finding. A clip's run already in the record (the
    /// same clip, frame and question) keeps its mark.
    pub fn add(&mut self, f: &Finding) -> Added {
        let mut out = Added::default();
        let known = |d: &Dossier, n: &str| d.routines.iter().any(|r| r.name == n);
        let asked: Vec<String> = f.asked_routines.iter().map(|r| r.0.clone()).collect();
        let found: Vec<String> = asked.iter().filter(|n| !known(self, n)).cloned().collect();
        for (name, role, call) in f.asked_routines.iter().chain(&f.other_routines) {
            match self.routines.iter_mut().find(|r| &r.name == name) {
                Some(r) => {
                    push_unique(&mut r.roles, role.clone());
                    if let Some(c) = call {
                        push_unique(&mut r.called_from, c.clone());
                    }
                }
                None => {
                    self.routines.push(Routine {
                        name: name.clone(),
                        roles: vec![role.clone()],
                        called_from: call.iter().cloned().collect(),
                        found_on: f.clip.clone(),
                    });
                    out.new_routines.push(name.clone());
                }
            }
        }
        for a in &f.assets {
            if !self
                .assets
                .iter()
                .any(|x| x.what == a.what && x.name == a.name)
            {
                self.assets.push(a.clone());
            }
        }
        for i in &f.inputs {
            let same = |x: &Input| x.routine == i.routine && x.label == i.label && x.how == i.how;
            if !self.inputs.iter().any(same) {
                self.inputs.push(i.clone());
                out.new_inputs.push(i.clone());
            }
        }
        for g in &f.gaps {
            if !self.gaps.iter().any(|x| &x.says == g) {
                self.gaps.push(GapRow {
                    says: g.clone(),
                    clip: f.clip.clone(),
                    frame: f.frame,
                });
                out.new_gaps.push(g.clone());
            }
        }
        match self
            .clips
            .iter_mut()
            .find(|c| c.clip == f.clip && c.frame == f.frame && c.asked == f.asked)
        {
            Some(c) => {
                out.mark = c.mark.clone();
                out.again = true;
                for b in &f.branches {
                    push_unique(&mut c.branches, b.clone());
                }
            }
            None => {
                let mark = if asked.is_empty() || !found.is_empty() {
                    "sample"
                } else {
                    "check"
                };
                out.mark = mark.into();
                self.clips.push(ClipRun {
                    clip: f.clip.clone(),
                    frame: f.frame,
                    asked: f.asked.clone(),
                    by: f.by.clone(),
                    routines: asked,
                    branches: f.branches.clone(),
                    mark: mark.into(),
                    found,
                });
            }
        }
        out
    }

    /// The routines no clip marked check has asked about: no clip was
    /// chosen for them from the code yet.
    pub fn unchecked(&self) -> Vec<String> {
        self.routines
            .iter()
            .filter(|r| {
                !self
                    .clips
                    .iter()
                    .any(|c| c.mark == "check" && c.routines.contains(&r.name))
            })
            .map(|r| r.name.clone())
            .collect()
    }

    /// The dossier as the skill's six tables and its checks.
    pub fn markdown(&self, model: &[(String, String)], model_from: &str) -> String {
        let mut o = format!(
            "# {} of {}\n\nWritten by gp element ({SCHEMA}) as its runs go; the record is {}.json beside this file.\n\n",
            self.element, self.game, self.element
        );
        let cell = |x: &str| {
            if x.is_empty() {
                "-".to_owned()
            } else {
                x.replace('|', "\\|").replace('\n', " ")
            }
        };
        let table =
            |o: &mut String, title: &str, head: &[&str], rows: Vec<Vec<String>>, none: &str| {
                o.push_str(&format!("## {title}\n\n"));
                if rows.is_empty() {
                    o.push_str(none);
                    o.push_str("\n\n");
                    return;
                }
                o.push_str(&format!(
                    "| {} |\n|{}\n",
                    head.join(" | "),
                    "---|".repeat(head.len())
                ));
                for r in rows {
                    o.push_str(&format!(
                        "| {} |\n",
                        r.iter().map(|c| cell(c)).collect::<Vec<_>>().join(" | ")
                    ));
                }
                o.push('\n');
            };
        table(
            &mut o,
            "Assets",
            &["What", "Name", "From"],
            self.assets
                .iter()
                .map(|a| vec![a.what.clone(), a.name.clone(), a.from.clone()])
                .collect(),
            "None found yet: a run of gp element explain on a spot where it is drawn names its pictures and slot.",
        );
        table(
            &mut o,
            "Routines",
            &["Name", "Role", "Called from", "Found on"],
            self.routines
                .iter()
                .map(|r| {
                    vec![
                        r.name.clone(),
                        r.roles.join("; "),
                        r.called_from.join(", "),
                        r.found_on.clone(),
                    ]
                })
                .collect(),
            "None yet.",
        );
        table(
            &mut o,
            "Inputs",
            &["Routine", "Label", "Role", "How"],
            self.inputs
                .iter()
                .map(|i| {
                    vec![
                        i.routine.clone(),
                        i.label.clone(),
                        i.role.clone(),
                        i.how.clone(),
                    ]
                })
                .collect(),
            "None yet.",
        );
        table(
            &mut o,
            "Model",
            &["Component", "Params", "Inputs it reads"],
            model
                .iter()
                .map(|(c, p)| {
                    vec![
                        c.clone(),
                        p.clone(),
                        "not determined: step 4, compare with Inputs".into(),
                    ]
                })
                .collect(),
            &format!("{model_from}."),
        );
        if !model.is_empty() {
            o.push_str(&format!("From {model_from}.\n\n"));
        }
        table(
            &mut o,
            "Clips",
            &[
                "Clip", "Frame", "Asked", "Routines", "Branches", "Mark", "Score",
            ],
            self.clips
                .iter()
                .map(|c| {
                    let mark = if c.found.is_empty() {
                        c.mark.clone()
                    } else {
                        format!("{} (found {})", c.mark, c.found.join(", "))
                    };
                    vec![
                        c.clip.clone(),
                        c.frame.to_string(),
                        format!("{} ({})", c.asked, c.by),
                        c.routines.join(", "),
                        c.branches.join("; "),
                        mark,
                        format!("gp clip score {} {}", self.game, c.clip),
                    ]
                })
                .collect(),
            "None yet.",
        );
        table(
            &mut o,
            "Gaps",
            &["Says", "Clip", "Frame"],
            self.gaps
                .iter()
                .map(|g| vec![g.says.clone(), g.clip.clone(), g.frame.to_string()])
                .collect(),
            "None the tools stated.",
        );
        o.push_str("## Checks\n\n");
        let unchecked = self.unchecked();
        if unchecked.is_empty() && !self.routines.is_empty() {
            o.push_str("- Code before clips: every routine has a clip chosen for it from the code (marked check).\n");
        } else if !unchecked.is_empty() {
            o.push_str(&format!(
                "- Code before clips: no clip was chosen for {} yet; each clip that ran it was a sample. Make one that runs it from the code (step 5), then ask gp element about it there.\n",
                unchecked.join(", ")
            ));
        }
        o.push_str(&format!(
            "- Gaps: {} the tools stated; each is a step to do by hand or a tool to fix.\n",
            self.gaps.len()
        ));
        o.push_str("- Notes log: each new routine, input or gap is a row of ../notes-log.md.\n");
        o
    }
}

/// The notes log's row for what a run added, or none when it added
/// nothing: `| DATE | GAME ELEMENT | FINDING | FOUND BY |`.
pub fn notes_row(date: &str, d: &Dossier, f: &Finding, a: &Added) -> Option<String> {
    if a.new_routines.is_empty() && a.new_inputs.is_empty() && a.new_gaps.is_empty() {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    let mut by_routine: Vec<(String, Vec<String>)> = Vec::new();
    for i in &a.new_inputs {
        let what = if i.role.is_empty() {
            format!("{} ({})", i.label, i.how)
        } else {
            format!("{} ({}, {})", i.label, i.role, i.how)
        };
        match by_routine.iter_mut().find(|(r, _)| r == &i.routine) {
            Some((_, v)) => v.push(what),
            None => by_routine.push((i.routine.clone(), vec![what])),
        }
    }
    for r in &a.new_routines {
        if !by_routine.iter().any(|(n, _)| n == r) {
            let role = d
                .routines
                .iter()
                .find(|x| &x.name == r)
                .map(|x| x.roles.join("; "))
                .unwrap_or_default();
            parts.push(format!("{r} ({role})"));
        }
    }
    for (r, reads) in by_routine {
        parts.push(format!("{r} reads {}", reads.join(", ")));
    }
    for g in &a.new_gaps {
        parts.push(format!("gap: {g}"));
    }
    let step = if f.by == "gp element explain" {
        "steps 1 to 3"
    } else {
        "steps 2 and 3"
    };
    let cell = |x: &str| x.replace('|', "\\|").replace('\n', " ");
    Some(format!(
        "| {date} | {} {} | {} | {step}, {} on {} ({}), a {} |\n",
        cell(&d.game),
        cell(&d.element),
        cell(&parts.join("; ")),
        f.by,
        cell(&f.clip),
        cell(&f.asked),
        a.mark
    ))
}

const NOTES_HEAD: &str = "# Element notes log\n\nWritten by gp element (row element-run-dossier): one row a run that found a routine, an input or a gap its element's dossier hadn't got. The element-extraction skill's notes log.\n\n| Date | Element | Finding | Found by |\n|---|---|---|---|\n";

/// The elements' folder in the home's work area.
pub fn elements_dir(home: &Path) -> PathBuf {
    home.join("work").join("elements")
}

/// A name as a file name: what isn't a letter, digit, `-`, `_` or `.`
/// is `_`.
fn file_name(n: &str) -> String {
    let n: String = n
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    n.trim_start_matches('.').to_owned()
}

/// The game's name: its package folder's.
fn game_name(game: &Path) -> String {
    game.file_name()
        .map_or_else(|| "game".to_owned(), |n| n.to_string_lossy().into_owned())
}

fn dossier_path(home: &Path, game: &str, element: &str) -> PathBuf {
    elements_dir(home)
        .join(file_name(game))
        .join(format!("{}.json", file_name(element)))
}

/// The model's entity as the Model table's rows (each component and its
/// params; the entity's own params first), and where they came from.
pub fn model_rows(model_dir: &Path, element: &str) -> (Vec<(String, String)>, String) {
    let file = gp_model::parts::main_file(model_dir);
    let Ok(text) = gp_model::parts::read_text(model_dir) else {
        return (
            Vec::new(),
            format!("No model.toml in {} to read", model_dir.display()),
        );
    };
    let Ok(t) = text.parse::<toml::Table>() else {
        return (Vec::new(), format!("{} doesn't parse", file.display()));
    };
    let Some(e) = t
        .get("entities")
        .and_then(|x| x.get(element))
        .and_then(toml::Value::as_table)
    else {
        return (
            Vec::new(),
            format!("The model ({}) has no entity {element}", file.display()),
        );
    };
    let params = |tb: &toml::Table| {
        tb.iter()
            .filter(|(_, v)| !v.is_table())
            .map(|(k, v)| format!("{k} = {v}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut rows = Vec::new();
    let own = params(e);
    if !own.is_empty() {
        rows.push(("(the entity)".to_owned(), own));
    }
    for (k, v) in e {
        if let Some(tb) = v.as_table() {
            rows.push((k.clone(), params(tb)));
        }
    }
    (rows, format!("{} [entities.{element}]", file.display()))
}

/// Adds a run's finding to its element's dossier, writes the record and
/// its tables, and appends the notes log's row. Returns what the output
/// says about it.
pub fn record(
    home: &Path,
    game: &Path,
    model_dir: &Path,
    element: &str,
    f: &Finding,
    date: &str,
) -> Result<Value> {
    let gname = game_name(game);
    let path = dossier_path(home, &gname, element);
    let mut d = match std::fs::read_to_string(&path) {
        Ok(t) => serde_json::from_str(&t).with_context(|| format!("reading {}", path.display()))?,
        Err(_) => Dossier::new(&gname, element),
    };
    let added = d.add(f);
    std::fs::create_dir_all(path.parent().expect("a folder"))
        .with_context(|| format!("making {}", path.display()))?;
    std::fs::write(&path, serde_json::to_string_pretty(&d)? + "\n")
        .with_context(|| format!("writing {}", path.display()))?;
    let (rows, from) = model_rows(model_dir, element);
    let md = path.with_extension("md");
    std::fs::write(&md, d.markdown(&rows, &from))
        .with_context(|| format!("writing {}", md.display()))?;
    let log = elements_dir(home).join("notes-log.md");
    let row = notes_row(date, &d, f, &added);
    if let Some(r) = &row {
        let mut text = std::fs::read_to_string(&log).unwrap_or_else(|_| NOTES_HEAD.to_owned());
        text.push_str(r);
        std::fs::write(&log, text).with_context(|| format!("writing {}", log.display()))?;
    }
    Ok(json!({
        "element": element,
        "file": md,
        "record": path,
        "mark": added.mark,
        "again": added.again,
        "found": d.clips.iter().find(|c| c.clip == f.clip && c.frame == f.frame && c.asked == f.asked).map(|c| c.found.clone()),
        "unchecked": d.unchecked(),
        "notes_log": row.map(|_| log),
    }))
}

/// The output's line about the dossier a run wrote, or why it wrote none.
pub fn line(v: &Value) -> String {
    match v {
        Value::Null => "dossier: none written (name the element with --element)".to_owned(),
        Value::String(why) => format!("dossier: none written ({why})"),
        v => {
            let found = arr(&v["found"]).iter().filter_map(s).collect::<Vec<_>>();
            let mark = match (v["mark"].as_str().unwrap_or(""), found.is_empty()) {
                ("sample", false) => format!(
                    "a sample: it found {} (make a clip chosen for it from the code)",
                    found.join(", ")
                ),
                ("sample", true) => "a sample: it named no routine".to_owned(),
                (m, _) => format!("a {m}: its routines were read from code first"),
            };
            format!(
                "dossier: {} ({} {}){}",
                v["file"].as_str().unwrap_or(""),
                if v["again"] == true {
                    "this clip's run, already in it, was"
                } else {
                    "this clip's run is"
                },
                mark,
                if v["notes_log"].is_null() {
                    String::new()
                } else {
                    "; a row in the notes log".to_owned()
                }
            )
        }
    }
}

/// `gp element dossier`: an element's dossier as its tables, and the
/// record with its checks as JSON.
pub fn show(paths: &Paths, a: &ShowArgs) -> Result<Value> {
    let gname = game_name(&a.run);
    let path = dossier_path(&paths.home, &gname, &a.element);
    let text = std::fs::read_to_string(&path).with_context(|| {
        format!(
            "no dossier for {} of {gname} ({}): gp element inputs or explain with --element {} writes it",
            a.element,
            path.display(),
            a.element
        )
    })?;
    let d: Dossier =
        serde_json::from_str(&text).with_context(|| format!("reading {}", path.display()))?;
    let model_dir = a.model.clone().unwrap_or_else(|| a.run.clone());
    let (rows, from) = model_rows(&model_dir, &a.element);
    let words = d.markdown(&rows, &from);
    Ok(json!({
        "schema": SCHEMA,
        "file": path.with_extension("md"),
        "record": path,
        "dossier": d,
        "model": rows.iter().map(|(c, p)| json!({"component": c, "params": p})).collect::<Vec<_>>(),
        "model_from": from,
        "unchecked": d.unchecked(),
        "words": words,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up `gp element inputs` run on rooftop: move_walker wrote the
    /// walker's x from itself after testing FRAMES and its direction; a feed
    /// from think_walker.
    fn inputs_run(clip: &str, frame: u64, writer: &str) -> Value {
        json!({
            "schema": "gp element inputs 1", "clip": clip, "frame": frame,
            "measure": "bodies.walker[1].x", "entity": null, "slot": 2,
            "bytes": [{
                "name": "WALKER_X+x", "addr": "$0302", "written": true,
                "writer": {"routine": writer, "pc": "$C120", "call": "main_loop"},
                "reads": [
                    {"name": "WALKER_X+x", "role": "state", "how": "value", "by": writer},
                    {"name": "FRAMES", "role": "frame counter", "how": "branch", "by": writer},
                    {"name": "WALKER_DIR+x", "role": "state", "how": "branch", "by": writer},
                ],
                "branches": [{"routine": writer, "pc": "$C110", "taken": true}],
                "feeds": [{"through": "WALKER_DIR+x", "writer": {"routine": "think_walker", "call": "main_loop"},
                           "reads": [{"name": "RANDOM", "role": "random", "how": "value", "by": "think_walker"}],
                           "branches": [], "gaps": []}],
                "earlier": [], "gaps": [],
            }],
            "entity_routines": [],
            "gaps": [],
        })
    }

    /// A made-up `gp element explain` at a spot where the walker is drawn.
    fn explain_run(clip: &str, frame: u64) -> Value {
        json!({
            "schema": "gp element explain 1", "clip": clip, "frame": frame,
            "spot": {"x": 100, "y": 180, "w": 1, "h": 1},
            "drawn": {"sprites": [{"index": 4, "picture": 33}], "tile": null},
            "object": {"thing": "walkers", "entity": "walker", "slot": 1, "from": "the state mapping reads $0302 for bodies.walker[1].x"},
            "drawn_by": {"written": true, "routine": "draw_walkers", "slice": {"reads": [{"name": "WALKER_X+x", "how": "value", "role": "state", "by": "draw_walkers"}]}},
            "moved_by": [{"written": true, "routine": "move_walker", "slice": {"reads": [{"name": "FRAMES", "how": "branch", "role": "frame counter", "by": "move_walker"}]}}],
            "unknown": ["who drew the background tile: the port", "the model's side: not run (--no-model)"],
        })
    }

    const MODEL: &str =
        "[entities.walker]\nkind = \"body\"\n\n[entities.walker.walk]\nspeed = 1\nevery = 2\n";

    /// The measure: the dossier's six tables, the notes log's rows and
    /// each clip marked check or sample, as the runs go.
    #[test]
    fn a_run_writes_the_dossier_the_notes_log_and_the_clips_marks() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let game = dir.path().join("games/rooftop");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("model.toml"), MODEL).unwrap();

        // The first run finds move_walker from a clip: a sample.
        let f1 = from_inputs(&inputs_run("rooftop.walk.001", 25, "move_walker"));
        let v1 = record(&home, &game, &game, "walker", &f1, "2026-01-02").unwrap();
        assert_eq!(v1["mark"], "sample", "{v1}");
        assert_eq!(v1["found"], json!(["move_walker"]));
        assert!(
            line(&v1).contains("a sample: it found move_walker"),
            "{}",
            line(&v1)
        );
        let md_path = home.join("work/elements/rooftop/walker.md");
        let md = std::fs::read_to_string(&md_path).unwrap();
        for section in [
            "## Assets",
            "## Routines",
            "## Inputs",
            "## Model",
            "## Clips",
            "## Gaps",
            "## Checks",
        ] {
            assert!(md.contains(section), "{section} in\n{md}");
        }
        assert!(
            md.contains("| move_walker | writes WALKER_X+x | main_loop | rooftop.walk.001 |"),
            "{md}"
        );
        assert!(
            md.contains("| think_walker | RANDOM | random | value |"),
            "{md}"
        );
        assert!(md.contains("| walk | every = 2, speed = 1 |"), "{md}");
        assert!(md.contains("| (the entity) | kind = \"body\" |"), "{md}");
        assert!(
            md.contains("no clip was chosen for move_walker, think_walker yet"),
            "{md}"
        );
        let log = std::fs::read_to_string(home.join("work/elements/notes-log.md")).unwrap();
        assert!(log.starts_with("# Element notes log"), "{log}");
        assert!(
            log.contains("| 2026-01-02 | rooftop walker | move_walker reads WALKER_X+x (state, value), FRAMES (frame counter, branch), WALKER_DIR+x (state, branch); think_walker reads RANDOM (random, value) | steps 2 and 3, gp element inputs on rooftop.walk.001 (measure bodies.walker[1].x on frame 25), a sample |"),
            "{log}"
        );

        // The same run again changes nothing and logs nothing.
        let rec = std::fs::read_to_string(home.join("work/elements/rooftop/walker.json")).unwrap();
        let again = record(&home, &game, &game, "walker", &f1, "2026-01-03").unwrap();
        assert_eq!(
            (again["mark"].as_str(), again["again"].as_bool()),
            (Some("sample"), Some(true))
        );
        assert!(again["notes_log"].is_null());
        assert_eq!(
            std::fs::read_to_string(home.join("work/elements/rooftop/walker.json")).unwrap(),
            rec
        );
        assert_eq!(
            std::fs::read_to_string(home.join("work/elements/notes-log.md")).unwrap(),
            log
        );

        // A second clip that runs move_walker, known from the code first: a check.
        let f2 = from_inputs(&inputs_run("rooftop.turn.002", 40, "move_walker"));
        let v2 = record(&home, &game, &game, "walker", &f2, "2026-01-04").unwrap();
        assert_eq!(v2["mark"], "check", "{v2}");
        assert_eq!(v2["unchecked"], json!(["think_walker"]));
        assert!(v2["notes_log"].is_null(), "nothing new: no row");

        // explain at a spot finds draw_walkers (a sample), its picture and slot.
        let f3 = from_explain(&explain_run("rooftop.walk.001", 30));
        let v3 = record(&home, &game, &game, "walker", &f3, "2026-01-05").unwrap();
        assert_eq!(
            (v3["mark"].as_str(), &v3["found"]),
            (Some("sample"), &json!(["draw_walkers"]))
        );
        let md = std::fs::read_to_string(&md_path).unwrap();
        assert!(
            md.contains("| picture | 0x21 | sprite 4 as drawn |"),
            "{md}"
        );
        assert!(md.contains("| object | walkers slot 1 |"), "{md}");
        assert!(
            md.contains("| move_walker | writes WALKER_X+x; moves |"),
            "{md}"
        );
        assert!(
            md.contains("not determined: who drew the background tile: the port"),
            "{md}"
        );
        assert!(!md.contains("not run (--no-model)"), "{md}");
        assert!(md.contains("| rooftop.turn.002 | 40 | measure bodies.walker[1].x on frame 40 (gp element inputs) | move_walker | move_walker $C110 taken | check |"), "{md}");
        let log = std::fs::read_to_string(home.join("work/elements/notes-log.md")).unwrap();
        assert_eq!(
            log.lines().filter(|l| l.starts_with("| 2026")).count(),
            2,
            "{log}"
        );
        assert!(log.contains("steps 1 to 3, gp element explain on rooftop.walk.001 (spot 100,180,1,1 on frame 30), a sample"), "{log}");

        // gp element dossier shows the same tables.
        let paths = Paths {
            home: home.clone(),
            store: home.join("store"),
            roms: home.join("roms"),
        };
        let shown = show(
            &paths,
            &ShowArgs {
                run: game.clone(),
                element: "walker".into(),
                model: None,
            },
        )
        .unwrap();
        assert_eq!(shown["words"].as_str().unwrap(), md);
        assert_eq!(shown["unchecked"], json!(["think_walker", "draw_walkers"]));
    }

    #[test]
    fn a_measure_names_its_kind() {
        assert_eq!(kind_of("bodies.walker[1].vy").as_deref(), Some("walker"));
        assert_eq!(kind_of("entities.hero[0].facing").as_deref(), Some("hero"));
        assert_eq!(kind_of("score"), None);
        assert_eq!(file_name("../a b"), "_a_b");
    }
}
