//! Scripted scenes (feature `scene`, docs/scripted-scenes.md): a stretch
//! a script plays rather than the player, such as an attract demo or an
//! instruction scene, as model data. A scene is a list of steps, each a
//! wait or a write of one field of one actor, and each cites the
//! instruction it models by its address. Every number a step uses comes
//! from the person's ROM through the lift, by the address it is at, so the
//! model holds none of the ROM's numbers.
//!
//! `gp scene find` drafts a scene from the code a clip ran; this module is
//! its type and the checks [`check`] adds to [`crate::validate`].

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::Model;

/// One scene of the model (`scenes.NAME`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The routine the scene models, by address (`$C400`).
    pub routine: String,
    /// The rule state the scene plays in, `MACHINE.STATE`: it starts on
    /// the frame the state is entered.
    #[serde(rename = "while")]
    pub while_state: String,
    /// The model event fired after the last step, as the original's
    /// routine sets the next game state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub then: Option<String>,
    /// The `table` slots that lift the routine's code, which `imm` values
    /// are read from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub code: Vec<String>,
    /// The bodies the scene drives, by name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub actors: BTreeMap<String, Actor>,
    /// The steps, in the order the routine runs them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Step>,
}

/// A body a scene drives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Actor {
    /// The entity it is a body of.
    pub entity: String,
    /// The original's object slot it is, for a start in the middle and for
    /// `gp scene find`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<u16>,
    /// Feature `scene.free_actor`: the actor keeps its own components, for
    /// a scene that only sets where a body starts.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub free: bool,
}

/// One step: a write or a wait, citing its instruction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// The instruction the step models, by address.
    pub pc: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<Set>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<Wait>,
}

/// A write of one field of one actor: `from` a value, or `add` an amount.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Set {
    pub actor: String,
    /// `x`, `y`, `vx`, `vy`, `facing`, `shown` or `word0` to `word3`
    /// ([`FIELDS`]).
    pub field: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add: Option<Value>,
}

/// A wait: so many frames, or until a test holds, with writes made on
/// each frame it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Wait {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<Value>,
    /// Feature `scene.wait_until`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<Test>,
    /// Feature `scene.wait_each`: writes made on every frame of the wait.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub each: Vec<Set>,
    /// The step after the wait runs on the frame the wait ends, for a
    /// routine whose branch falls through into the next step.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub same_frame: bool,
}

/// A test on an actor's field or a counter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Test {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equals: Option<Value>,
}

/// A value a step uses: exactly one of its kinds.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Value {
    /// The byte at this address of the ROM's code (`$C40B`): the operand
    /// of an immediate load or compare, read from the scene's `code`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imm: Option<String>,
    /// Feature `scene.from_table`: a column of a `table` slot,
    /// `SLOT.COLUMN`, at `row` (or at the row `row_from` gives).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub row_from: Option<Box<Value>>,
    /// Feature `scene.from_actor`: another actor's field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// A counter of the model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<String>,
    /// A number the ROM doesn't hold as data (the 0 a clear stands for).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<i64>,
}

/// The system that plays the scenes, which `model.systems` lists in a
/// model with a scene, where the original runs its scene routines among
/// the frame's other work.
pub const SYSTEM: &str = "scenes";

/// The asset slots a model's scenes read: each scene's `code` and the
/// slot of each `table` value. The simulation reads them, so a stub keeps
/// them.
pub fn slots(model: &Model) -> Vec<&str> {
    fn of<'a>(v: &'a Value, out: &mut Vec<&'a str>) {
        if let Some(t) = &v.table {
            out.push(t.split_once('.').map_or(t.as_str(), |(s, _)| s));
        }
        if let Some(r) = &v.row_from {
            of(r, out);
        }
    }
    let mut out: Vec<&str> = Vec::new();
    for s in model.scenes.values() {
        out.extend(s.code.iter().map(String::as_str));
        let mut sets: Vec<&Set> = Vec::new();
        for step in &s.steps {
            if let Some(set) = &step.set {
                sets.push(set);
            }
            if let Some(w) = &step.wait {
                sets.extend(&w.each);
                for v in [&w.frames].into_iter().flatten().chain(
                    w.until
                        .iter()
                        .flat_map(|t| [&t.at_least, &t.below, &t.equals].into_iter().flatten()),
                ) {
                    of(v, &mut out);
                }
            }
        }
        for set in sets {
            for v in [&set.from, &set.add].into_iter().flatten() {
                of(v, &mut out);
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The fields a step writes.
pub const FIELDS: &[&str] = &[
    "x", "y", "vx", "vy", "facing", "shown", "word0", "word1", "word2", "word3",
];

/// Whether `s` is an address as a step cites one: `$` and 1 to 4 hex
/// digits.
#[must_use]
pub fn is_address(s: &str) -> bool {
    s.strip_prefix('$')
        .is_some_and(|h| (1..=4).contains(&h.len()) && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// The problems of a model's scenes: each as a path and a message, for
/// [`crate::validate`].
pub fn check(model: &Model) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut add = |at: String, m: String| out.push((at, m));
    for (name, s) in &model.scenes {
        let at = format!("scenes.{name}");
        if !crate::path::is_name(name) {
            add(
                at.clone(),
                format!("`{name}` can't be a name in a model path"),
            );
        }
        if !is_address(&s.routine) {
            add(
                format!("{at}.routine"),
                format!("`{}` isn't an address ($ and hex digits)", s.routine),
            );
        }
        let state_ok = s.while_state.split_once('.').is_some_and(|(m, st)| {
            model
                .rules
                .get(m)
                .is_some_and(|mm| mm.states.contains_key(st))
        });
        if !state_ok {
            add(
                format!("{at}.while"),
                format!(
                    "`{}` isn't a rule state (MACHINE.STATE of model.rules)",
                    s.while_state
                ),
            );
        }
        if let Some(t) = &s.then
            && !model.model.events.iter().any(|e| e == t)
        {
            add(
                format!("{at}.then"),
                format!("`{t}` isn't one of model.events"),
            );
        }
        for c in &s.code {
            if !model.assets.contains_key(c) {
                add(format!("{at}.code"), format!("no asset slot `{c}`"));
            }
        }
        for (a, actor) in &s.actors {
            if !model.entities.contains_key(&actor.entity) {
                add(
                    format!("{at}.actors.{a}.entity"),
                    format!("no entity `{}`", actor.entity),
                );
            }
        }
        if s.steps.is_empty() {
            add(
                format!("{at}.steps"),
                "a scene has at least one step".into(),
            );
        }
        for (i, step) in s.steps.iter().enumerate() {
            let sat = format!("{at}.steps[{i}]");
            if !is_address(&step.pc) {
                add(
                    format!("{sat}.pc"),
                    format!("`{}` isn't an address ($ and hex digits)", step.pc),
                );
            }
            match (&step.set, &step.wait) {
                (Some(set), None) => check_set(model, s, set, &format!("{sat}.set"), &mut add),
                (None, Some(w)) => {
                    let wat = format!("{sat}.wait");
                    match (&w.frames, &w.until) {
                        (Some(v), None) => {
                            check_value(model, s, v, &format!("{wat}.frames"), &mut add)
                        }
                        (None, Some(t)) => {
                            check_test(model, s, t, &format!("{wat}.until"), &mut add)
                        }
                        _ => add(
                            wat.clone(),
                            "a wait has `frames` or `until`, one of them".into(),
                        ),
                    }
                    for (j, e) in w.each.iter().enumerate() {
                        check_set(model, s, e, &format!("{wat}.each[{j}]"), &mut add);
                    }
                }
                _ => add(sat, "a step is a `set` or a `wait`, one of them".into()),
            }
        }
    }
    out
}

fn check_set(model: &Model, s: &Scene, set: &Set, at: &str, add: &mut impl FnMut(String, String)) {
    check_actor_field(s, &set.actor, &set.field, at, add);
    match (&set.from, &set.add) {
        (Some(v), None) => check_value(model, s, v, &format!("{at}.from"), add),
        (None, Some(v)) => check_value(model, s, v, &format!("{at}.add"), add),
        _ => add(
            at.to_owned(),
            "a set has `from` or `add`, one of them".into(),
        ),
    }
}

fn check_actor_field(
    s: &Scene,
    actor: &str,
    field: &str,
    at: &str,
    add: &mut impl FnMut(String, String),
) {
    if !s.actors.contains_key(actor) {
        add(
            format!("{at}.actor"),
            format!("the scene has no actor `{actor}`"),
        );
    }
    if !FIELDS.contains(&field) {
        add(
            format!("{at}.field"),
            format!(
                "`{field}` isn't a field a scene writes: one of {}",
                FIELDS.join(", ")
            ),
        );
    }
}

fn check_test(model: &Model, s: &Scene, t: &Test, at: &str, add: &mut impl FnMut(String, String)) {
    match (&t.actor, &t.field, &t.counter) {
        (Some(a), Some(f), None) => check_actor_field(s, a, f, at, add),
        (None, None, Some(c)) => {
            if !model.counters.contains_key(c) {
                add(format!("{at}.counter"), format!("no counter `{c}`"));
            }
        }
        _ => add(
            at.to_owned(),
            "a test reads an actor's field (`actor` and `field`) or a `counter`".into(),
        ),
    }
    let tests: Vec<(&str, &Value)> = [
        ("at_least", t.at_least.as_ref()),
        ("below", t.below.as_ref()),
        ("equals", t.equals.as_ref()),
    ]
    .into_iter()
    .filter_map(|(k, v)| v.map(|v| (k, v)))
    .collect();
    match tests.as_slice() {
        [(k, v)] => check_value(model, s, v, &format!("{at}.{k}"), add),
        _ => add(
            at.to_owned(),
            "a test has one of `at_least`, `below` and `equals`".into(),
        ),
    }
}

fn check_value(
    model: &Model,
    s: &Scene,
    v: &Value,
    at: &str,
    add: &mut impl FnMut(String, String),
) {
    let kinds = [
        v.imm.is_some(),
        v.table.is_some(),
        v.actor.is_some(),
        v.counter.is_some(),
        v.value.is_some(),
    ];
    if kinds.iter().filter(|k| **k).count() != 1 {
        add(
            at.to_owned(),
            "a value is one of `imm`, `table`, `actor` with `field`, `counter` and `value`".into(),
        );
        return;
    }
    if let Some(i) = &v.imm
        && !is_address(i)
    {
        add(
            format!("{at}.imm"),
            format!("`{i}` isn't an address ($ and hex digits)"),
        );
    }
    if let Some(t) = &v.table {
        let slot = t.split_once('.').map_or(t.as_str(), |(s, _)| s);
        if !t.contains('.') || !model.assets.contains_key(slot) {
            add(
                format!("{at}.table"),
                format!("`{t}` isn't SLOT.COLUMN of an asset slot of the model"),
            );
        }
        match (&v.row, &v.row_from) {
            (Some(_), None) => {}
            (None, Some(r)) => check_value(model, s, r, &format!("{at}.row_from"), add),
            _ => add(
                at.to_owned(),
                "a table value has `row` or `row_from`, one of them".into(),
            ),
        }
    }
    if let Some(a) = &v.actor {
        match &v.field {
            Some(f) => check_actor_field(s, a, f, at, add),
            None => add(at.to_owned(), "an actor's value names its `field`".into()),
        }
    }
    if let Some(c) = &v.counter
        && !model.counters.contains_key(c)
    {
        add(format!("{at}.counter"), format!("no counter `{c}`"));
    }
}

#[cfg(test)]
mod tests {
    use crate::Model;

    /// The small model with a scene: the hero walks in while a blob waits.
    fn with_scene(scene: &str) -> String {
        let small = crate::tests::SMALL
            .replace("systems = [", "events = [\"demo.over\"]\nsystems = [")
            .replace("\"camera\"]", "\"camera\", \"scenes\"]");
        format!("{small}\n{scene}")
    }

    const DEMO: &str = r#"
[scenes.demo]
routine = "$C400"
while = "game.playing"
then = "demo.over"

[scenes.demo.actors.hero]
entity = "hero"
slot = 0

[scenes.demo.actors.blob]
entity = "blob"
slot = 1

[[scenes.demo.steps]]
pc = "$C40C"
set = { actor = "hero", field = "x", from = { imm = "$C40B" } }

[[scenes.demo.steps]]
pc = "$C42A"
wait = { until = { actor = "hero", field = "x", at_least = { imm = "$C427" } }, each = [{ actor = "hero", field = "x", add = { imm = "$C421" } }] }

[[scenes.demo.steps]]
pc = "$C440"
set = { actor = "blob", field = "x", from = { actor = "hero", field = "x" } }

[[scenes.demo.steps]]
pc = "$C452"
wait = { frames = { imm = "$C44D" } }

[evidence.scenes]
source = "observed"
confidence = 90
refs = [{ at = "title.003" }]
"#;

    #[test]
    fn a_scene_parses_writes_back_the_same_and_checks() {
        let m = Model::parse(&with_scene(DEMO)).unwrap();
        let s = &m.scenes["demo"];
        assert_eq!(s.routine, "$C400");
        assert_eq!(s.while_state, "game.playing");
        assert_eq!(s.steps.len(), 4);
        let again = Model::parse(&m.to_toml()).unwrap();
        assert_eq!(again, m);
        let problems = crate::validate::validate(&m);
        assert!(
            problems
                .iter()
                .all(|p| !p.path.starts_with("scenes") && p.path != "model.systems"),
            "{problems:?}"
        );
        assert_eq!(super::slots(&m), Vec::<&str>::new());
        let used = m.features_used();
        for f in [
            "scene",
            "scene.wait_until",
            "scene.wait_each",
            "scene.from_actor",
        ] {
            assert!(used.contains(f), "{f}: {used:?}");
        }
        assert!(!used.contains("scene.from_table"));
    }

    #[test]
    fn a_scene_naming_what_the_model_hasnt_is_refused_by_path() {
        let bad = DEMO
            .replace("entity = \"blob\"", "entity = \"ghost\"")
            .replace("while = \"game.playing\"", "while = \"game.attract\"")
            .replace("then = \"demo.over\"", "then = \"demo.done\"")
            .replace("field = \"x\", from = { imm", "field = \"z\", from = { imm")
            .replace(
                "{ frames = { imm = \"$C44D\" } }",
                "{ frames = { imm = \"C44D\" } }",
            );
        let m = Model::parse(&with_scene(&bad)).unwrap();
        let problems: Vec<String> = crate::validate::validate(&m)
            .into_iter()
            .filter(|p| p.path.starts_with("scenes"))
            .map(|p| p.path)
            .collect();
        for want in [
            "scenes.demo.actors.blob.entity",
            "scenes.demo.while",
            "scenes.demo.then",
            "scenes.demo.steps[0].set.field",
            "scenes.demo.steps[3].wait.frames.imm",
        ] {
            assert!(problems.iter().any(|p| p == want), "{want}: {problems:?}");
        }
    }

    #[test]
    fn a_step_is_one_thing_and_a_value_one_kind() {
        let bad = DEMO.replace(
            "set = { actor = \"blob\", field = \"x\", from = { actor = \"hero\", field = \"x\" } }",
            "set = { actor = \"blob\", field = \"x\", from = { value = 3, imm = \"$C401\" } }\nwait = { frames = { value = 2 } }",
        );
        let m = Model::parse(&with_scene(&bad)).unwrap();
        let problems: Vec<String> = crate::validate::validate(&m)
            .into_iter()
            .map(|p| p.path)
            .collect();
        assert!(
            problems.iter().any(|p| p == "scenes.demo.steps[2]"),
            "{problems:?}"
        );
        assert!(super::is_address("$C40B"));
        assert!(!super::is_address("$C40B0"));
        assert!(!super::is_address("C40B"));
    }
}
