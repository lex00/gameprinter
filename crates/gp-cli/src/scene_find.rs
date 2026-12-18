//! `gp scene find`: a scripted scene's draft from the code a clip ran
//! (docs/scripted-scenes.md, "Finding a scene"). Over a window of frames
//! of one clip it finds the scene's routine (a routine called on every
//! frame of the window and on none of the frames before it), its waits (a
//! branch of the routine held one way frame after frame, then the other
//! way once, with the counter it counted down and the load that set it),
//! the object slots it writes (the state mapping's `[slots]` fields) and
//! where each value comes from (an address of the ROM's code, another
//! slot's field, a plain number). It prints the draft as `scenes.NAME`
//! for model.toml (gp_model::scene) and writes nothing: the agent puts it
//! in with `model_edit` or by hand, then runs `gp model check`.
//!
//! The analysis ([`find`]) reads a [`Trace`], a frame-by-frame list of the
//! routine-level things the CPU did; [`z80_trace`] makes one from an
//! arcade board's instruction trace and access log. A reply never holds a
//! value of the ROM: each value read from the ROM is the address it is at.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::PathBuf;

use anyhow::{Context as _, Result, bail};
use clap::{Args, Subcommand};
use gp_arcade::board::{AccessKind, Board, Controls, Trace as Z80Trace};
use gp_evidence::Paths;
use serde_json::{Value as Json, json};

use crate::Outcome;

#[derive(Subcommand, Debug)]
pub enum SceneCmd {
    /// Draft a scripted scene from the code one clip ran over a window of
    /// frames (docs/scripted-scenes.md): the scene's routine (called on
    /// every frame of the window and on none of the frames before it),
    /// its waits (a branch held one way, then the other once, with the
    /// counter and the load that set its length), the object slots it
    /// writes by the state mapping's `[slots]`, and where each value comes
    /// from, by address. Prints the draft as `scenes.NAME` for model.toml
    /// and writes nothing. An arcade romset's main CPU or an iNES ROM's
    /// 6502
    Find(FindArgs),
    /// Hold a model's scene to a clip of the original: each step's frame
    /// in the original (the first run of the instruction its `pc` names,
    /// after the step before it) beside the frame the scene player ran it
    /// on, both from the scene's first step. Names the first step that
    /// differs by its `pc`, so a wait a frame long or short shows as the
    /// step after it. Writes nothing
    Check(crate::scene_check::CheckArgs),
}

#[derive(Args, Debug)]
pub struct FindArgs {
    /// The ROM: an arcade romset (a MAME zip) or an iNES image.
    pub rom: PathBuf,
    /// The clip set (clips.toml, or a game's corpus.toml) holding the clip.
    #[arg(long = "clips", visible_alias = "clip", value_name = "SET")]
    pub clips: Vec<PathBuf>,
    /// The clip, by its ID.
    #[arg(long, value_name = "ID")]
    pub only: String,
    /// The frames the scene runs in, numbered from power-on: `A..B`
    /// without B, `A..=B` with it.
    #[arg(long, value_name = "A..B")]
    pub frames: String,
    /// The scene's routine, by address, instead of the one found.
    #[arg(long, value_name = "ADDR")]
    pub routine: Option<String>,
    /// The game's state mapping, whose `[slots]` say where each object
    /// slot's fields are (default: mapping.toml beside the clip set).
    #[arg(long)]
    pub mapping: Option<PathBuf>,
    /// The scene's name in the draft.
    #[arg(long, default_value = "scene")]
    pub name: String,
    /// The rule state it plays in, MACHINE.STATE, for the draft's `while`.
    #[arg(long = "while", value_name = "MACHINE.STATE")]
    pub while_state: Option<String>,
    /// How many frames before the window a candidate routine must not
    /// have run in.
    #[arg(long, default_value_t = 60)]
    pub before: u64,
}

pub fn run(cmd: &SceneCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
        SceneCmd::Find(a) => find_cmd(a, paths),
        SceneCmd::Check(a) => crate::scene_check::check_cmd(a, paths),
    }
}

/// What one run of an instruction did, as the analysis reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op {
    /// A call (or an interrupt) into the routine at this address.
    Call(u16),
    /// A return from the routine.
    Return,
    /// A conditional branch, taken or not.
    Branch(bool),
    /// A byte written, its value and where the value came from.
    Write { addr: u16, value: u8, from: From },
}

/// Where a written value came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum From {
    /// The byte at this address of the ROM: an immediate operand or a
    /// table's row.
    Rom(u16),
    /// The byte at this address of RAM.
    Ram(u16),
    /// The byte the write changes, plus this amount.
    Add(i64),
    /// A number the code makes (the 0 of `xor a`).
    Value(i64),
    /// Not followed.
    Unknown,
}

/// One instruction's run: where, and what it did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Run {
    pub pc: u16,
    pub op: Op,
}

/// The runs of each frame, from frame `first` on (numbered from
/// power-on), and the first frame of the window.
#[derive(Debug, Clone, Default)]
pub(crate) struct Trace {
    pub first: u64,
    pub window: u64,
    pub frames: Vec<Vec<Run>>,
}

/// An object slot's field at an address: the slot and the field's name
/// in a scene (`x`, `word0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SlotField {
    pub slot: u16,
    pub field: &'static str,
}

/// Where a slot's object ID is: the slot, the ID's address, and the
/// entity each ID is.
pub(crate) type SlotId = (u16, u16, BTreeMap<u8, String>);

/// A write of the routine's own: frame, place in the frame, pc, address,
/// value and where the value came from.
type OwnWrite = (u64, usize, u16, u16, u8, From);

/// A routine weighed as the scene's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Candidate {
    pub routine: u16,
    /// Frames of the window it was called on.
    pub ran: u64,
    /// Frames before the window it was called on.
    pub before: u64,
    /// The least call depth it was called at.
    pub depth: usize,
}

/// One step of the draft.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Draft {
    Set {
        pc: u16,
        frame: u64,
        slot: u16,
        field: &'static str,
        from: Val,
        /// `from` is an amount added to the field, not its value.
        add: bool,
        ran: u64,
    },
    Wait {
        pc: u16,
        frame: u64,
        /// The frames it held, the end's included.
        frames: u64,
        length: Val,
        /// The writes made on each frame it held: slot, field, amount.
        each: Vec<(u16, &'static str, i64)>,
    },
}

/// A value of the draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Val {
    Imm(u16),
    Actor(u16, &'static str),
    Number(i64),
}

/// The draft: the routine, the steps in order and what wasn't explained.
#[derive(Debug, Clone, Default)]
pub(crate) struct Found {
    pub candidates: Vec<Candidate>,
    pub routine: u16,
    pub steps: Vec<Draft>,
    /// A write the mapping names no field for: pc, address, first and
    /// last frame.
    pub unexplained: Vec<(u16, u16, u64, u64)>,
    /// What the draft leaves to the person or the agent.
    pub todo: Vec<String>,
}

impl Draft {
    fn frame(&self) -> u64 {
        match self {
            Self::Set { frame, .. } | Self::Wait { frame, .. } => *frame,
        }
    }
}

/// The routines called on frames of the trace, each with how often it
/// ran in the window and before it, the likeliest scene routine first: on
/// every frame of the window and none before, called least deep, run
/// most, lowest address.
pub(crate) fn candidates(t: &Trace) -> Vec<Candidate> {
    let mut by: BTreeMap<u16, Candidate> = BTreeMap::new();
    for (i, runs) in t.frames.iter().enumerate() {
        let n = t.first + i as u64;
        let mut depth = 0usize;
        let mut seen = BTreeSet::new();
        for r in runs {
            match r.op {
                Op::Call(to) => {
                    let c = by.entry(to).or_insert(Candidate {
                        routine: to,
                        ran: 0,
                        before: 0,
                        depth: usize::MAX,
                    });
                    c.depth = c.depth.min(depth);
                    if seen.insert(to) {
                        if n >= t.window {
                            c.ran += 1;
                        } else {
                            c.before += 1;
                        }
                    }
                    depth += 1;
                }
                Op::Return => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }
    let mut v: Vec<Candidate> = by.into_values().filter(|c| c.ran > 0).collect();
    let window = t.frames.len() as u64 - t.window.saturating_sub(t.first);
    v.sort_by_key(|c| {
        (
            !(c.ran == window && c.before == 0),
            c.depth,
            std::cmp::Reverse(c.ran),
            c.routine,
        )
    });
    v
}

/// The runs of each window frame made by `routine` itself (not by what it
/// calls), with a flag for a call it makes.
fn own_runs(t: &Trace, routine: u16) -> Vec<(u64, Vec<Run>)> {
    let mut out = Vec::new();
    for (i, runs) in t.frames.iter().enumerate() {
        let n = t.first + i as u64;
        if n < t.window {
            continue;
        }
        let mut own = Vec::new();
        let mut depth = 0usize;
        let mut inside: Option<usize> = None;
        for r in runs {
            match r.op {
                Op::Call(to) => {
                    if inside.is_none() && to == routine {
                        inside = Some(depth + 1);
                    } else if inside == Some(depth) {
                        own.push(*r);
                    }
                    depth += 1;
                }
                Op::Return => {
                    if inside == Some(depth) {
                        inside = None;
                    }
                    depth = depth.saturating_sub(1);
                }
                _ => {
                    if inside == Some(depth) {
                        own.push(*r);
                    }
                }
            }
        }
        out.push((n, own));
    }
    out
}

/// The scene in `t`: its routine (`routine`, else the first candidate
/// that ran on every frame of the window and none before), its waits and
/// sets in order, by `fields` (the slot field at each address).
pub(crate) fn find(
    t: &Trace,
    routine: Option<u16>,
    fields: &BTreeMap<u16, SlotField>,
) -> Result<Found> {
    let candidates = candidates(t);
    let window = t.frames.len() as u64 - t.window.saturating_sub(t.first);
    let routine = match routine {
        Some(r) => r,
        None => candidates
            .iter()
            .find(|c| c.ran == window && c.before == 0)
            .map(|c| c.routine)
            .with_context(|| {
                format!(
                    "no routine was called on every frame of the window and on none before it: give --routine ({})",
                    candidates
                        .iter()
                        .take(5)
                        .map(|c| format!("${:04X} ran {} of {window}, {} before", c.routine, c.ran, c.before))
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })?,
    };
    let own = own_runs(t, routine);

    // The waits: each branch of the routine, its way on each frame (the
    // last time it ran in the frame), held one way and then the other.
    let mut ways: BTreeMap<u16, Vec<(u64, bool)>> = BTreeMap::new();
    for (n, runs) in &own {
        let mut last: BTreeMap<u16, bool> = BTreeMap::new();
        for r in runs {
            if let Op::Branch(taken) = r.op {
                last.insert(r.pc, taken);
            }
        }
        for (pc, w) in last {
            ways.entry(pc).or_default().push((*n, w));
        }
    }
    // The frames each wait held, by its first frame: (pc, first, last
    // held, end).
    let mut held: Vec<(u16, u64, u64, u64)> = Vec::new();
    for (&pc, v) in &ways {
        let taken = v.iter().filter(|(_, w)| *w).count();
        let hold = taken * 2 >= v.len();
        let mut start: Option<u64> = None;
        let mut prev: Option<u64> = None;
        for &(n, w) in v {
            let next_frame = prev.is_some_and(|p| p + 1 == n);
            if w == hold {
                if start.is_none() || !next_frame {
                    start = Some(n);
                }
            } else if let (Some(s), true) = (start, next_frame) {
                held.push((pc, s, n - 1, n));
                start = None;
            } else {
                start = None;
            }
            prev = Some(n);
        }
    }
    let in_wait = |n: u64| held.iter().any(|&(_, s, _, end)| (s..=end).contains(&n));

    let mut found = Found {
        candidates,
        routine,
        ..Found::default()
    };
    // Every own write, in order, with its frame.
    let writes: Vec<OwnWrite> = own
        .iter()
        .flat_map(|(n, runs)| {
            runs.iter()
                .enumerate()
                .filter_map(move |(k, r)| match r.op {
                    Op::Write { addr, value, from } => Some((*n, k, r.pc, addr, value, from)),
                    _ => None,
                })
        })
        .collect();

    // The counters: a byte counted down by one on the frames a wait held.
    let mut counters = BTreeSet::new();
    for &(pc, s, l, end) in &held {
        let counter = writes
            .iter()
            .filter(|w| (s..=end).contains(&w.0) && w.5 == From::Add(-1))
            .map(|w| w.3)
            .find(|a| !fields.contains_key(a));
        let each: Vec<(u16, &'static str, i64)> = {
            let mut e: Vec<(u16, &'static str, i64)> = Vec::new();
            for w in writes.iter().filter(|w| (s..=l).contains(&w.0)) {
                if let (Some(f), From::Add(by)) = (fields.get(&w.3), w.5)
                    && !e.iter().any(|x| x.0 == f.slot && x.1 == f.field)
                {
                    e.push((f.slot, f.field, by));
                }
            }
            e
        };
        let frames = end - s + 1;
        let length = match counter {
            Some(c) => {
                counters.insert(c);
                // The load that set the counter before the wait began.
                match writes
                    .iter()
                    .rev()
                    .find(|w| w.0 < s && w.3 == c && !matches!(w.5, From::Add(_)))
                    .map(|w| w.5)
                {
                    Some(From::Rom(at)) => Val::Imm(at),
                    Some(From::Value(v)) => Val::Number(v),
                    _ => {
                        found.todo.push(format!(
                            "the wait at ${pc:04X} counts ${c:04X} down: where its length comes from wasn't followed, so the draft has the {frames} frames it held"
                        ));
                        Val::Number(frames as i64)
                    }
                }
            }
            None => {
                if each.is_empty() {
                    found.todo.push(format!(
                        "the wait at ${pc:04X} counts no byte down and moves no slot: the draft has the {frames} frames it held"
                    ));
                }
                Val::Number(frames as i64)
            }
        };
        found.steps.push(Draft::Wait {
            pc,
            frame: s,
            frames,
            length,
            each,
        });
    }

    // The sets: writes of a slot's field on a frame no wait held.
    let mut sets: BTreeMap<(u16, u16), (u64, usize, Draft)> = BTreeMap::new();
    let mut other: BTreeMap<(u16, u16), (u64, u64)> = BTreeMap::new();
    for &(n, k, pc, addr, value, from) in &writes {
        if counters.contains(&addr) {
            continue;
        }
        let Some(f) = fields.get(&addr) else {
            let e = other.entry((pc, addr)).or_insert((n, n));
            e.1 = n;
            continue;
        };
        if in_wait(n) && matches!(from, From::Add(_)) {
            continue;
        }
        if let Some(e) = sets.get_mut(&(pc, addr)) {
            if let Draft::Set { ran, .. } = &mut e.2 {
                *ran += 1;
            }
            continue;
        }
        let val = match from {
            From::Rom(at) => Val::Imm(at),
            From::Ram(a) => match fields.get(&a) {
                Some(g) => Val::Actor(g.slot, g.field),
                None => {
                    found.todo.push(format!(
                        "${pc:04X} writes slot {}'s {} from RAM ${a:04X}, which no slot field is: the draft has the {value} it wrote",
                        f.slot, f.field
                    ));
                    Val::Number(i64::from(value))
                }
            },
            From::Value(v) => Val::Number(v),
            From::Add(by) => {
                sets.insert(
                    (pc, addr),
                    (
                        n,
                        k,
                        Draft::Set {
                            pc,
                            frame: n,
                            slot: f.slot,
                            field: f.field,
                            from: Val::Number(by),
                            add: true,
                            ran: 1,
                        },
                    ),
                );
                continue;
            }
            From::Unknown => {
                found.todo.push(format!(
                    "${pc:04X} writes slot {}'s {}: where the value comes from wasn't followed, so the draft has the {value} it wrote",
                    f.slot, f.field
                ));
                Val::Number(i64::from(value))
            }
        };
        sets.insert(
            (pc, addr),
            (
                n,
                k,
                Draft::Set {
                    pc,
                    frame: n,
                    slot: f.slot,
                    field: f.field,
                    from: val,
                    add: false,
                    ran: 1,
                },
            ),
        );
    }
    let mut ordered: Vec<(u64, usize, Draft)> = sets.into_values().collect();
    // A wait goes where its branch ran in its first frame.
    for d in std::mem::take(&mut found.steps) {
        let Draft::Wait { pc, frame, .. } = &d else {
            continue;
        };
        let k = own
            .iter()
            .find(|(n, _)| n == frame)
            .and_then(|(_, runs)| runs.iter().rposition(|r| r.pc == *pc))
            .unwrap_or(usize::MAX);
        ordered.push((*frame, k, d));
    }
    ordered.sort_by_key(|(n, k, d)| (*n, *k, d.frame()));
    found.steps = ordered.into_iter().map(|(_, _, d)| d).collect();
    found.unexplained = other
        .into_iter()
        .map(|((pc, addr), (a, b))| (pc, addr, a, b))
        .collect();
    Ok(found)
}

/// `$C40B`.
pub(crate) fn hex(a: u16) -> String {
    format!("${a:04X}")
}

/// The actors of a draft: one for each slot a step names, named for its
/// entity (`slot3` when the mapping says none), with the entity.
fn actors(found: &Found, entities: &BTreeMap<u16, String>) -> BTreeMap<u16, (String, String)> {
    let mut slots = BTreeSet::new();
    for d in &found.steps {
        match d {
            Draft::Set { slot, from, .. } => {
                slots.insert(*slot);
                if let Val::Actor(s, _) = from {
                    slots.insert(*s);
                }
            }
            Draft::Wait { each, .. } => slots.extend(each.iter().map(|e| e.0)),
        }
    }
    let mut out = BTreeMap::new();
    let mut taken: BTreeMap<String, usize> = BTreeMap::new();
    for s in &slots {
        if let Some(e) = entities.get(s) {
            *taken.entry(e.clone()).or_default() += 1;
        }
    }
    for s in slots {
        let entity = entities.get(&s).cloned().unwrap_or_default();
        let name = if entity.is_empty() || taken.get(&entity).copied().unwrap_or(0) > 1 {
            format!("slot{s}")
        } else {
            entity.clone()
        };
        out.insert(s, (name, entity));
    }
    out
}

fn val_toml(v: &Val, actors: &BTreeMap<u16, (String, String)>) -> String {
    match v {
        Val::Imm(a) => format!("{{ imm = \"{}\" }}", hex(*a)),
        Val::Actor(s, f) => format!("{{ actor = \"{}\", field = \"{f}\" }}", actors[s].0),
        Val::Number(n) => format!("{{ value = {n} }}"),
    }
}

fn val_json(v: &Val, actors: &BTreeMap<u16, (String, String)>) -> Json {
    match v {
        Val::Imm(a) => json!({ "imm": hex(*a) }),
        Val::Actor(s, f) => json!({ "actor": actors[s].0, "field": f }),
        Val::Number(n) => json!({ "value": n }),
    }
}

/// The draft as model.toml text and as JSON: `scenes.NAME` with its
/// actors, its steps and an evidence entry naming the clip and frames.
pub(crate) fn draft(
    found: &Found,
    name: &str,
    while_state: &str,
    entities: &BTreeMap<u16, String>,
    clip: &str,
    frames: &str,
) -> (String, Json) {
    let actors = actors(found, entities);
    let mut t = String::new();
    let _ = writeln!(t, "[scenes.{name}]");
    let _ = writeln!(t, "routine = \"{}\"", hex(found.routine));
    let _ = writeln!(t, "while = \"{while_state}\"");
    for (slot, (a, entity)) in &actors {
        let _ = writeln!(t, "\n[scenes.{name}.actors.{a}]");
        let _ = writeln!(t, "entity = \"{entity}\"");
        let _ = writeln!(t, "slot = {slot}");
    }
    let mut steps = Vec::new();
    for d in &found.steps {
        let _ = writeln!(t, "\n[[scenes.{name}.steps]]");
        match d {
            Draft::Set {
                pc,
                frame,
                slot,
                field,
                from,
                add,
                ran,
            } => {
                let _ = writeln!(t, "pc = \"{}\"", hex(*pc));
                let a = &actors[slot].0;
                let kind = if *add { "add" } else { "from" };
                let _ = writeln!(
                    t,
                    "set = {{ actor = \"{a}\", field = \"{field}\", {kind} = {} }}",
                    val_toml(from, &actors)
                );
                steps.push(json!({
                    "pc": hex(*pc), "frame": frame, "kind": "set", "actor": a,
                    "field": field, kind: val_json(from, &actors), "ran": ran,
                }));
            }
            Draft::Wait {
                pc,
                frame,
                frames,
                length,
                each,
            } => {
                let _ = writeln!(t, "pc = \"{}\"", hex(*pc));
                let each_toml: Vec<String> = each
                    .iter()
                    .map(|(s, f, by)| {
                        format!(
                            "{{ actor = \"{}\", field = \"{f}\", add = {{ value = {by} }} }}",
                            actors[s].0
                        )
                    })
                    .collect();
                let each_json: Vec<Json> = each
                    .iter()
                    .map(|(s, f, by)| json!({ "actor": actors[s].0, "field": f, "add": { "value": by } }))
                    .collect();
                if each.is_empty() {
                    let _ = writeln!(t, "wait = {{ frames = {} }}", val_toml(length, &actors));
                } else {
                    let _ = writeln!(
                        t,
                        "wait = {{ frames = {}, each = [{}] }}",
                        val_toml(length, &actors),
                        each_toml.join(", ")
                    );
                }
                steps.push(json!({
                    "pc": hex(*pc), "frame": frame, "kind": "wait",
                    "frames": val_json(length, &actors), "ran": frames, "each": each_json,
                }));
            }
        }
    }
    let _ = writeln!(t, "\n[evidence.\"scenes.{name}\"]");
    let _ = writeln!(t, "source = \"observed\"");
    let _ = writeln!(t, "confidence = 50");
    let _ = writeln!(t, "refs = [{{ at = \"{clip}\" }}]");
    let _ = writeln!(
        t,
        "note = \"drafted by gp scene find from the code clip {clip} ran over frames {frames}\""
    );
    let doc = json!({
        "routine": hex(found.routine),
        "frames": frames,
        "candidates": found.candidates.iter().take(8).map(|c| json!({
            "routine": hex(c.routine), "ran": c.ran, "before": c.before,
        })).collect::<Vec<_>>(),
        "actors": actors.iter().map(|(s, (a, e))| json!({ "actor": a, "slot": s, "entity": e })).collect::<Vec<_>>(),
        "steps": steps,
        "unexplained": found.unexplained.iter().map(|(pc, addr, a, b)| json!({
            "pc": hex(*pc), "writes": hex(*addr), "frames": format!("{a}..={b}"),
            "why": format!("the state mapping names no slot field at {}", hex(*addr)),
        })).collect::<Vec<_>>(),
        "todo": found.todo,
        "toml": t,
        "next": "Put the draft into model.toml (model_edit or by hand), then gp model check and gp picture --sprites over the clip",
    });
    (t, doc)
}

/// The slot field at each address the mapping's `[slots]` (and its
/// groups) name, for `count` slots each, and the address of each slot's
/// object ID with the entity each ID is.
pub(crate) fn slot_fields(
    m: &gp_interp::mapping::Mapping,
) -> (BTreeMap<u16, SlotField>, Vec<SlotId>) {
    let mut fields = BTreeMap::new();
    let mut ids = Vec::new();
    let Some(s) = &m.slots else {
        return (fields, ids);
    };
    let mut first = 0u16;
    for g in std::iter::once(s).chain(s.groups.iter()) {
        for f in &g.fields {
            let Some(name) = scene_field(&f.path) else {
                continue;
            };
            let Some(&at) = f.ram.first() else {
                continue;
            };
            let stride = f.stride.unwrap_or(1);
            for i in 0..g.count {
                fields.insert(
                    at.wrapping_add(i.wrapping_mul(stride)),
                    SlotField {
                        slot: first + i,
                        field: name,
                    },
                );
            }
        }
        if let Some(id) = g.id {
            let kinds: BTreeMap<u8, String> = g
                .kinds
                .iter()
                .flat_map(|k| k.ids.iter().map(|&i| (i, k.entity.clone())))
                .collect();
            for i in 0..g.count {
                ids.push((first + i, id.wrapping_add(i), kinds.clone()));
            }
        }
        first += g.count;
    }
    (fields, ids)
}

/// A mapping's slot field path as a scene's field.
fn scene_field(path: &str) -> Option<&'static str> {
    Some(match path {
        "x" => "x",
        "y" => "y",
        "vx" => "vx",
        "vy" => "vy",
        "facing" => "facing",
        "ext[0]" => "word0",
        "ext[1]" => "word1",
        "ext[2]" => "word2",
        "ext[3]" => "word3",
        _ => return None,
    })
}

/// The registers a Z80 trace follows, by their number in an opcode (B C
/// D E H L - A).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Regs([Option<From>; 8]);

impl Regs {
    fn clear(&mut self) {
        self.0 = [None; 8];
    }
}

/// One instruction of a Z80 trace as the analysis's runs: its call,
/// return or branch (from where control went next), and each byte it
/// wrote with where the value came from, by the registers' loads before it
/// in the frame. `rom` says whether an address is the program's.
pub(crate) fn z80_runs(
    e: &Z80Trace,
    next_pc: Option<u16>,
    writes: &[(u16, u8)],
    regs: &mut Regs,
    rom: &dyn Fn(u16) -> bool,
) -> Vec<Run> {
    let pc = e.pc;
    let mut out = Vec::new();
    if e.interrupt.is_some() {
        regs.clear();
        out.push(Run {
            pc,
            op: Op::Call(pc),
        });
        return out;
    }
    let b = e.bytes;
    let went = |len: u16| next_pc.is_some_and(|n| n != pc.wrapping_add(len));
    let word = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let from_mem = |a: u16| {
        if rom(a) { From::Rom(a) } else { From::Ram(a) }
    };
    let indexed = |base: u16, d: u8| base.wrapping_add(i16::from(d as i8) as u16);
    // Where a stored register's value came from, and the write's source
    // for this instruction.
    let mut store: Option<From> = None;
    match b[0] {
        0xcd => {
            regs.clear();
            out.push(Run {
                pc,
                op: Op::Call(word(1)),
            });
        }
        0xc4 | 0xcc | 0xd4 | 0xdc | 0xe4 | 0xec | 0xf4 | 0xfc => {
            if next_pc == Some(word(1)) {
                regs.clear();
                out.push(Run {
                    pc,
                    op: Op::Call(word(1)),
                });
            }
        }
        op @ (0xc7 | 0xcf | 0xd7 | 0xdf | 0xe7 | 0xef | 0xf7 | 0xff) => {
            regs.clear();
            out.push(Run {
                pc,
                op: Op::Call(u16::from(op & 0x38)),
            });
        }
        0xc9 => {
            regs.clear();
            out.push(Run { pc, op: Op::Return });
        }
        0xc0 | 0xc8 | 0xd0 | 0xd8 | 0xe0 | 0xe8 | 0xf0 | 0xf8 => {
            let taken = went(1);
            out.push(Run {
                pc,
                op: Op::Branch(taken),
            });
            if taken {
                regs.clear();
                out.push(Run { pc, op: Op::Return });
            }
        }
        0x10 | 0x20 | 0x28 | 0x30 | 0x38 => out.push(Run {
            pc,
            op: Op::Branch(went(2)),
        }),
        0xc2 | 0xca | 0xd2 | 0xda | 0xe2 | 0xea | 0xf2 | 0xfa => out.push(Run {
            pc,
            op: Op::Branch(went(3)),
        }),
        // ld r,n
        op @ (0x06 | 0x0e | 0x16 | 0x1e | 0x26 | 0x2e | 0x3e) => {
            regs.0[usize::from((op >> 3) & 7)] = Some(From::Rom(pc.wrapping_add(1)));
        }
        // ld (hl),n
        0x36 => store = Some(From::Rom(pc.wrapping_add(1))),
        // ld a,(nn)
        0x3a => regs.0[7] = Some(from_mem(word(1))),
        // ld a,(bc), ld a,(de), ld a,(hl)
        0x0a => regs.0[7] = Some(from_mem(e.bc)),
        0x1a => regs.0[7] = Some(from_mem(e.de)),
        // inc (hl), dec (hl)
        0x34 => store = Some(From::Add(1)),
        0x35 => store = Some(From::Add(-1)),
        // ld (bc),a, ld (de),a, ld (nn),a
        0x02 | 0x12 | 0x32 => store = Some(regs.0[7].unwrap_or(From::Unknown)),
        0xaf => regs.0[7] = Some(From::Value(0)),
        // ld r,r' and ld r,(hl), ld (hl),r
        op @ 0x40..=0x7f if op != 0x76 => {
            let (dst, src) = (usize::from((op >> 3) & 7), usize::from(op & 7));
            if dst == 6 {
                store = Some(regs.0[src].unwrap_or(From::Unknown));
            } else if src == 6 {
                regs.0[dst] = Some(from_mem(e.hl));
            } else {
                regs.0[dst] = regs.0[src];
            }
        }
        0xdd | 0xfd => {
            let base = if b[0] == 0xdd { e.ix } else { e.iy };
            match b[1] {
                0x36 => store = Some(From::Rom(pc.wrapping_add(3))),
                0x34 => store = Some(From::Add(1)),
                0x35 => store = Some(From::Add(-1)),
                op @ 0x70..=0x77 if op != 0x76 => {
                    store = Some(regs.0[usize::from(op & 7)].unwrap_or(From::Unknown));
                }
                op @ (0x46 | 0x4e | 0x56 | 0x5e | 0x66 | 0x6e | 0x7e) => {
                    regs.0[usize::from((op >> 3) & 7)] = Some(from_mem(indexed(base, b[2])));
                }
                _ => regs.clear(),
            }
        }
        // inc r, dec r
        op @ (0x04 | 0x05 | 0x0c | 0x0d | 0x14 | 0x15 | 0x1c | 0x1d | 0x24 | 0x25 | 0x2c | 0x2d
        | 0x3c | 0x3d) => regs.0[usize::from((op >> 3) & 7)] = None,
        // ld rr,nn
        0x01 => (regs.0[0], regs.0[1]) = (None, None),
        0x11 => (regs.0[2], regs.0[3]) = (None, None),
        0x21 => (regs.0[4], regs.0[5]) = (None, None),
        // Compares and jumps leave the registers; other arithmetic on A
        // loses it; prefixed and the rest lose all.
        0xb8..=0xbf | 0xfe | 0xc3 | 0x18 | 0x00 | 0x31 | 0xc5 | 0xd5 | 0xe5 | 0xf5 => {}
        0x80..=0xb7
        | 0x07
        | 0x0f
        | 0x17
        | 0x1f
        | 0x27
        | 0x2f
        | 0xc6
        | 0xce
        | 0xd6
        | 0xde
        | 0xe6
        | 0xee
        | 0xf6 => regs.0[7] = None,
        _ => regs.clear(),
    }
    for &(addr, value) in writes {
        // A stack write (a push, a call's return address) isn't a step.
        if addr < e.sp && addr >= e.sp.wrapping_sub(4) {
            continue;
        }
        out.push(Run {
            pc,
            op: Op::Write {
                addr,
                value,
                from: store.unwrap_or(From::Unknown),
            },
        });
    }
    out
}

/// A reader of the memory as the frame before a scene's window left it.
pub(crate) type Peek = Box<dyn Fn(u16) -> u8>;

/// The window `first..=last` of one clip's input as a [`Trace`] of the
/// program the ROM runs, from `before` frames before the window: an
/// arcade romset's main CPU (a MAME zip) or an iNES ROM's 6502
/// ([`crate::scene_nes`]). With it, the memory as the window starts.
pub(crate) fn trace_of(
    rom: &[u8],
    clip: &crate::reach::ClipInput,
    window: (u64, u64),
    before: u64,
) -> Result<(Trace, Peek)> {
    if gp_arcade::romset::looks_like_zip(rom) {
        let set = gp_arcade::Romset::from_zip(rom)?;
        let (trace, board) = z80_trace(&set, &clip.inputs, window, before)?;
        return Ok((trace, Box::new(move |a| board.peek(a))));
    }
    if gp_nes::harvest::ines_prg(rom).is_some() {
        return crate::scene_nes::nes_trace(rom, clip.power_on, &clip.inputs, window, before);
    }
    bail!("the ROM is neither an arcade romset (a MAME zip) nor an iNES image")
}

/// The window `first..=last` of one clip's input on an arcade board, as a
/// [`Trace`] of its main CPU from `before` frames before the window, and
/// the board after the frame before the window (the slots' IDs as the
/// scene begins).
fn z80_trace(
    set: &gp_arcade::Romset,
    inputs: &[gp_evidence::input_log::InputFrame],
    (first, last): (u64, u64),
    before: u64,
) -> Result<(Trace, Box<dyn Board>)> {
    let mut t = gp_arcade::board::power_on(set);
    let spec = t.spec();
    let main = spec.cpus[0].tag;
    let rom = move |a: u16| {
        spec.memory
            .iter()
            .any(|r| r.cpu == main && r.what == "rom" && (r.start..=r.end).contains(&a))
    };
    let from = first.saturating_sub(before).max(1);
    let mut trace = Trace {
        first: from,
        window: first,
        frames: Vec::new(),
    };
    let mut at_start: Option<Box<dyn Board>> = None;
    for (i, f) in inputs.iter().enumerate().take(last as usize) {
        let n = i as u64 + 1;
        let bits = f.buttons_word();
        if bits > 0xff || f.reset {
            bail!("frame {n}: an arcade input frame holds bits 0 to 7 and no reset");
        }
        let c = Controls::from_bits(bits);
        if n == first {
            at_start = Some(t.clone_board());
        }
        if n < from {
            t.step(c);
            continue;
        }
        t.set_trace(true);
        t.set_accesses(true);
        t.step(c);
        let mut tr: Vec<Z80Trace> = t.take_trace().into_iter().filter(|e| e.cpu == 0).collect();
        tr.sort_by_key(|e| e.time);
        let mut acc: Vec<_> = t
            .take_accesses()
            .into_iter()
            .filter(|a| a.cpu == 0 && a.kind == AccessKind::Write)
            .collect();
        acc.sort_by_key(|a| a.time);
        let mut runs = Vec::new();
        let mut regs = Regs::default();
        let mut k = 0usize;
        for (j, e) in tr.iter().enumerate() {
            let end = tr.get(j + 1).map(|x| x.time);
            let mut writes = Vec::new();
            while k < acc.len() && end.is_none_or(|end| acc[k].time < end) {
                if acc[k].pc == e.pc {
                    writes.push((acc[k].addr, acc[k].value));
                }
                k += 1;
            }
            runs.extend(z80_runs(
                e,
                tr.get(j + 1).map(|x| x.pc),
                &writes,
                &mut regs,
                &rom,
            ));
        }
        trace.frames.push(runs);
    }
    t.set_trace(false);
    t.set_accesses(false);
    if (trace.frames.len() as u64) < last.saturating_sub(from) + 1 {
        bail!(
            "the clip has {} frames: the window ends past it",
            inputs.len()
        );
    }
    Ok((
        trace,
        at_start.context("the window starts past the clip's end")?,
    ))
}

fn find_cmd(a: &FindArgs, paths: &Paths) -> Result<Outcome> {
    let rom = std::fs::read(&a.rom).with_context(|| format!("reading {}", a.rom.display()))?;
    if a.clips.is_empty() {
        bail!("give --clips SET, the clip set holding the clip");
    }
    let clips = crate::reach::clip_inputs(&a.clips, paths)?;
    let clip = crate::code::select(clips, std::slice::from_ref(&a.only))?
        .into_iter()
        .next()
        .with_context(|| format!("no clip {}", a.only))?;
    let w = crate::code::parse_window(&a.frames)?;
    let last = w.last.min(clip.inputs.len() as u64);
    if w.first < 1 || w.first > last {
        bail!(
            "--frames {}: the window holds no frame of the clip",
            a.frames
        );
    }
    let mapping_path = a.mapping.clone().unwrap_or_else(|| {
        a.clips[0]
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .join("mapping.toml")
    });
    let mapping_text = std::fs::read_to_string(&mapping_path)
        .with_context(|| format!("reading {} (give --mapping)", mapping_path.display()))?;
    let mapping = gp_interp::mapping::Mapping::parse(&mapping_text).map_err(anyhow::Error::msg)?;
    let (fields, ids) = slot_fields(&mapping);
    if fields.is_empty() {
        bail!(
            "{}: [slots] names no field a scene writes (x, y, vx, vy, facing, ext[0] to ext[3])",
            mapping_path.display()
        );
    }
    let routine = a
        .routine
        .as_deref()
        .map(|r| {
            u16::from_str_radix(r.trim_start_matches('$').trim_start_matches("0x"), 16)
                .with_context(|| format!("--routine {r} isn't an address"))
        })
        .transpose()?;
    let (trace, start) = trace_of(&rom, &clip, (w.first, last), a.before)?;
    let found = find(&trace, routine, &fields)?;
    let entities: BTreeMap<u16, String> = ids
        .iter()
        .filter_map(|(slot, at, kinds)| kinds.get(&start(*at)).map(|e| (*slot, e.clone())))
        .collect();
    let frames = format!("{}..={last}", w.first);
    let while_state = a.while_state.as_deref().unwrap_or("MACHINE.STATE");
    let (toml, mut doc) = draft(&found, &a.name, while_state, &entities, &clip.id, &frames);
    let mut todo = found.todo.clone();
    if a.while_state.is_none() {
        todo.push("name the rule state the scene plays in: its `while`".into());
    }
    doc["todo"] = json!(todo);
    let mut text = format!(
        "gp scene find: {} over frames {frames} of {}: routine {} ({} steps, {} writes unexplained)\n\n{toml}",
        a.name,
        clip.id,
        hex(found.routine),
        found.steps.len(),
        found.unexplained.len()
    );
    for (pc, addr, f0, f1) in &found.unexplained {
        let _ = writeln!(
            text,
            "unexplained: {} writes {} (frames {f0}..={f1}): the state mapping names no slot field there",
            hex(*pc),
            hex(*addr)
        );
    }
    for t in &todo {
        let _ = writeln!(text, "to do: {t}");
    }
    text.push_str("\nNext: put the draft into model.toml, then gp model check and gp picture --sprites over the clip.");
    Ok(Outcome::ok(doc, text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(pc: u16, to: u16) -> Run {
        Run {
            pc,
            op: Op::Call(to),
        }
    }
    fn ret(pc: u16) -> Run {
        Run { pc, op: Op::Return }
    }
    fn branch(pc: u16, taken: bool) -> Run {
        Run {
            pc,
            op: Op::Branch(taken),
        }
    }
    fn write(pc: u16, addr: u16, value: u8, from: From) -> Run {
        Run {
            pc,
            op: Op::Write { addr, value, from },
        }
    }

    /// A made-up game's frames: a main loop at $0100 that calls $0200 on
    /// every frame, and from frame 10 the scene routine $C400, a step at a
    /// time: on frame 10 it puts slot 0's x from an immediate ($C40B) and
    /// loads a wait of 8 frames ($C411) into $E010; then it counts $E010
    /// down and returns while it isn't 0 ($C42A taken) until frame 18,
    /// where it falls through and copies slot 0's x into slot 1's ($C440),
    /// and writes a sound byte $E800 the mapping doesn't name. On frames 19
    /// and 20 the byte goes on down past 0, as a byte does ($FF, $FE).
    fn made_up() -> (Trace, BTreeMap<u16, SlotField>) {
        let mut frames = Vec::new();
        for n in 1..=20u64 {
            let mut f = vec![call(0x0100, 0x0200), ret(0x0210)];
            if n >= 10 {
                f.push(call(0x0104, 0xc400));
                if n == 10 {
                    f.push(write(0xc40c, 0xe100, 0x20, From::Rom(0xc40b)));
                    f.push(write(0xc412, 0xe010, 8, From::Rom(0xc411)));
                } else {
                    f.push(write(0xc420, 0xe010, (18 - n as i64) as u8, From::Add(-1)));
                    f.push(call(0xc425, 0x0300));
                    // A routine it calls writes a field: not the scene's.
                    f.push(write(0x0302, 0xe101, 1, From::Unknown));
                    f.push(ret(0x0305));
                    f.push(branch(0xc42a, n < 18));
                    if n == 18 {
                        f.push(write(0xc440, 0xe101, 0x20, From::Ram(0xe100)));
                        f.push(write(0xc446, 0xe800, 3, From::Rom(0xc445)));
                    }
                }
                f.push(ret(0xc450));
            }
            frames.push(f);
        }
        let mut fields = BTreeMap::new();
        fields.insert(
            0xe100,
            SlotField {
                slot: 0,
                field: "x",
            },
        );
        fields.insert(
            0xe101,
            SlotField {
                slot: 1,
                field: "x",
            },
        );
        (
            Trace {
                first: 1,
                window: 10,
                frames,
            },
            fields,
        )
    }

    #[test]
    fn the_scenes_routine_is_the_one_on_every_frame_of_the_window_and_none_before() {
        let (t, _) = made_up();
        let c = candidates(&t);
        assert_eq!(c[0].routine, 0xc400);
        assert_eq!((c[0].ran, c[0].before), (11, 0));
        // $0200 ran on every frame, before the window too.
        let main = c.iter().find(|c| c.routine == 0x0200).unwrap();
        assert_eq!((main.ran, main.before), (11, 9));
    }

    #[test]
    fn the_draft_has_the_set_the_wait_and_the_copy_in_order_each_by_address() {
        let (t, fields) = made_up();
        let found = find(&t, None, &fields).unwrap();
        assert_eq!(found.routine, 0xc400);
        assert_eq!(
            found.steps,
            vec![
                Draft::Set {
                    pc: 0xc40c,
                    frame: 10,
                    slot: 0,
                    field: "x",
                    from: Val::Imm(0xc40b),
                    add: false,
                    ran: 1,
                },
                Draft::Wait {
                    pc: 0xc42a,
                    frame: 11,
                    frames: 8,
                    length: Val::Imm(0xc411),
                    each: vec![],
                },
                Draft::Set {
                    pc: 0xc440,
                    frame: 18,
                    slot: 1,
                    field: "x",
                    from: Val::Actor(0, "x"),
                    add: false,
                    ran: 1,
                },
            ]
        );
        assert_eq!(found.unexplained, vec![(0xc446, 0xe800, 18, 18)]);
        let entities: BTreeMap<u16, String> =
            [(0, "cat".to_owned()), (1, "pigeon".to_owned())].into();
        let (toml, doc) = draft(
            &found,
            "demo",
            "title.demo",
            &entities,
            "title.003",
            "10..=20",
        );
        let model = format!(
            "[model]\nschema = \"0.4\"\nname = \"m\"\ntitle = \"M\"\nview = \"side\"\nframe_rate = \"60\"\n\n{toml}"
        );
        let m = gp_model::Model::parse(&model).unwrap();
        let s = &m.scenes["demo"];
        assert_eq!(s.routine, "$C400");
        assert_eq!(s.actors["cat"].slot, Some(0));
        assert_eq!(s.steps[1].pc, "$C42A");
        assert_eq!(
            s.steps[1]
                .wait
                .as_ref()
                .unwrap()
                .frames
                .as_ref()
                .unwrap()
                .imm
                .as_deref(),
            Some("$C411")
        );
        assert_eq!(
            s.steps[2]
                .set
                .as_ref()
                .unwrap()
                .from
                .as_ref()
                .unwrap()
                .actor
                .as_deref(),
            Some("cat")
        );
        // No value of the ROM: each is the address it is at.
        assert!(!doc.to_string().contains("\"value\":32"), "{doc}");
        assert_eq!(doc["unexplained"][0]["writes"], "$E800");
    }

    #[test]
    fn a_wait_that_moves_a_slot_each_frame_keeps_its_writes() {
        let mut frames = Vec::new();
        for n in 1..=8u64 {
            let mut f = Vec::new();
            if n >= 4 {
                f.push(call(0x0104, 0xc400));
                f.push(write(0xc420, 0xe100, n as u8, From::Add(1)));
                f.push(branch(0xc428, n < 8));
                f.push(ret(0xc430));
            }
            frames.push(f);
        }
        let t = Trace {
            first: 1,
            window: 4,
            frames,
        };
        let fields: BTreeMap<u16, SlotField> = [(
            0xe100,
            SlotField {
                slot: 0,
                field: "x",
            },
        )]
        .into();
        let found = find(&t, None, &fields).unwrap();
        assert_eq!(
            found.steps,
            vec![Draft::Wait {
                pc: 0xc428,
                frame: 4,
                frames: 5,
                length: Val::Number(5),
                each: vec![(0, "x", 1)],
            }]
        );
    }

    #[test]
    fn a_z80_store_takes_its_value_from_the_load_before_it() {
        let rom = |a: u16| a < 0xe000;
        let at = |pc: u16, bytes: [u8; 4]| Z80Trace {
            cpu: 0,
            time: gp_arcade::attotime::Attotime::ZERO,
            pc,
            af: 0,
            bc: 0,
            de: 0,
            hl: 0xe100,
            ix: 0xe200,
            iy: 0,
            sp: 0xe7f0,
            r: 0,
            r2: 0,
            i: 0,
            bytes,
            cycles: 0,
            prev_pc: 0,
            interrupt: None,
        };
        let mut regs = Regs::default();
        // ld a,$20 ; ld ($E100),a
        assert!(
            z80_runs(
                &at(0xc40a, [0x3e, 0x20, 0, 0]),
                Some(0xc40c),
                &[],
                &mut regs,
                &rom
            )
            .is_empty()
        );
        let r = z80_runs(
            &at(0xc40c, [0x32, 0x00, 0xe1, 0]),
            Some(0xc40f),
            &[(0xe100, 0x20)],
            &mut regs,
            &rom,
        );
        assert_eq!(r, vec![write(0xc40c, 0xe100, 0x20, From::Rom(0xc40b))]);
        // ld (ix+3),$08
        let r = z80_runs(
            &at(0xc410, [0xdd, 0x36, 0x03, 0x08]),
            Some(0xc414),
            &[(0xe203, 8)],
            &mut regs,
            &rom,
        );
        assert_eq!(r, vec![write(0xc410, 0xe203, 8, From::Rom(0xc413))]);
        // dec (hl) ; ret nz, taken
        let r = z80_runs(
            &at(0xc420, [0x35, 0, 0, 0]),
            Some(0xc421),
            &[(0xe100, 7)],
            &mut regs,
            &rom,
        );
        assert_eq!(r, vec![write(0xc420, 0xe100, 7, From::Add(-1))]);
        let r = z80_runs(
            &at(0xc421, [0xc0, 0, 0, 0]),
            Some(0x0107),
            &[],
            &mut regs,
            &rom,
        );
        assert_eq!(r, vec![branch(0xc421, true), ret(0xc421)]);
        // call $0300, its return address pushed: no write of the scene's
        let r = z80_runs(
            &at(0xc425, [0xcd, 0x00, 0x03, 0]),
            Some(0x0300),
            &[(0xe7ef, 0xc4), (0xe7ee, 0x28)],
            &mut regs,
            &rom,
        );
        assert_eq!(r, vec![call(0xc425, 0x0300)]);
        // ld a,(ix+1) from RAM, then ld (hl),a: another slot's field
        let mut regs = Regs::default();
        z80_runs(
            &at(0xc440, [0xdd, 0x7e, 0x01, 0]),
            Some(0xc443),
            &[],
            &mut regs,
            &rom,
        );
        let r = z80_runs(
            &at(0xc443, [0x77, 0, 0, 0]),
            Some(0xc444),
            &[(0xe100, 5)],
            &mut regs,
            &rom,
        );
        assert_eq!(r, vec![write(0xc443, 0xe100, 5, From::Ram(0xe201))]);
    }
}
