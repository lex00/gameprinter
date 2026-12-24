//! An object table worked in slot order (docs/model.md, "An object table
//! in slot order"): the parts of the model a game needs when it keeps its
//! moving things in numbered slots and works them slot by slot, as many
//! arcade games do.
//!
//! - Feature `bodies.slot_order`: an entity's bodies taken in the order of
//!   a slot number one of their fields holds ([`SlotOrder`]).
//! - Feature `contact.reach`: a transition taken when another entity's body
//!   is within a distance, which can remove it or set its state ([`Reach`]).
//! - Feature `spawn.first_free_slot`: a body made in the first numbered
//!   slot no live body holds, from a transition or a scene ([`SlotSpawn`]).
//! - Feature `transition.past_bound`: a transition taken when the body's x
//!   passes a bound read from a table row ([`Past`]).
//! - Feature `machine.after_from_word`: a transition's frames from a field
//!   of the body or of a body related by slot, and a count kept in a field
//!   (`after_from.field`, `count_down`).
//! - Feature `test.any_body`: a test that some or no body of an entity has
//!   fields in ranges ([`AnyBody`], [`CountOf`]).
//! - Feature `move.byte_wrap`: a body moved by an 8.8 speed, its x a byte
//!   that wraps ([`ByteMove`]).
//! - Feature `scene.caller_actor`: a scene's actor bound to the body whose
//!   transition ran it (`scene::Bind::caller`, `scene::Bind::other`).
//! - Feature `bodies.set_where`: a write to every live body of an entity
//!   that passes tests, in slot order, from a scene's step or a transition
//!   ([`SetWhere`]); a bound actor's `where` takes the same tests.
//!
//! A body's fields are named as a scene names them: `x`, `y`, `word0` to
//! `word3`, or one byte of a word (`word2.b0`, [`crate::scene::is_field`]).
//! [`check`] adds these parts' problems to [`crate::validate`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::model::{Machine, Model, Transition};
use crate::scene::{Value, is_field};

/// Feature `bodies.slot_order`: the entity's bodies are taken in the order
/// of the slot number `field` holds, lowest first, a body whose field is
/// `empty` after every other, by the `entity_states` system (its moves, its
/// reaches and its transitions) and by any reach looking for one of them.
/// Bodies with the same number keep the order they were made in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SlotOrder {
    /// The field holding the slot number (`word3`, `word3.b0`).
    pub field: String,
    /// The number of an empty slot. Default 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub empty: i64,
}

/// Feature `move.byte_wrap`: each frame the world isn't frozen, before its
/// transitions are tested in `entity_states`, the body moves across by an
/// 8.8 speed (256 is a pixel): the speed plus `add`, times `percent` over
/// 100, to the left when it faces left. Its x is a byte, 0 to 255, that
/// wraps, and the fraction of a pixel is kept in `fraction`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ByteMove {
    pub speed: Speed,
    /// More speed, 8.8, that a state's `set` can give.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub add: i64,
    /// The field that keeps the fraction, 0 to 255 (`word1.b0`).
    pub fraction: String,
    /// The share of the speed moved, in percent; 100 when not given. A
    /// profile switch changes it where the model writes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<i64>,
}

/// Where a [`ByteMove`]'s speed comes from: exactly one of a counter, a
/// field of the body and a number.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Speed {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<i64>,
}

/// Feature `contact.reach`, an entity machine's trigger: the transition is
/// taken when a body of `other` is within reach, the first such body in
/// the other's slot order (body order without one). A body takes one
/// transition a frame, so it reaches one body a frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Reach {
    /// The entity reached.
    pub other: String,
    /// `[across, down]`: the other's x and y each nearer than this to the
    /// body's, in whole pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<[i64; 2]>,
    /// A one-sided distance across, in bytes: the other's x plus `plus`,
    /// less the body's x, taken mod 256, below `below`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ahead: Option<Ahead>,
    /// Only an other in one of these states of its machine.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<String>,
    /// Only an other whose fields equal the body's: a row both are on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub same: Vec<Same>,
    /// The other leaves the level.
    #[serde(default, skip_serializing_if = "is_false")]
    pub remove: bool,
    /// The other's machine goes to this state, its time from 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_to: Option<String>,
}

/// A one-sided distance across ([`Reach::ahead`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Ahead {
    pub below: i64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub plus: i64,
}

/// A field two bodies share ([`Reach::same`]), under a mask.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Same {
    pub field: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<i64>,
}

/// Feature `transition.past_bound`, an entity machine's trigger: taken on
/// the frame the body's x is past its bound. A body facing right is past
/// once its x is above `right`'s row plus the margin; one facing left once
/// its x is below `left`'s row less the margin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Past {
    /// The bound going right, a `table` slot's column (`SLOT.COLUMN`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<String>,
    /// The bound going left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<String>,
    /// The field whose value is the table's row (`word2.b1`).
    pub row: String,
    /// A field whose value is added to the bound's distance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin: Option<String>,
}

/// Feature `spawn.first_free_slot`: a body of `entity` made in the first of
/// the numbered slots 1 to `slots` that no live body of it holds, its
/// number written to `field`. A body of it removed this frame from that
/// slot is made again in its place with its words kept. It is placed at
/// the maker's x and y plus `at`, the x mirrored when the maker faces
/// left, and faces as the maker. With every slot held, nothing is made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SlotSpawn {
    pub entity: String,
    pub slots: u32,
    pub field: String,
    #[serde(default, skip_serializing_if = "is_origin")]
    pub at: [i64; 2],
    /// In a scene's step: the actor that makes it. A transition's maker is
    /// its own body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
}

/// Feature `test.any_body`, a scene's test (`any` or `none`): some, or no,
/// live body of `entity` passes every test of `where`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AnyBody {
    pub entity: String,
    #[serde(rename = "where", default, skip_serializing_if = "Vec::is_empty")]
    pub filter: Vec<BodyTest>,
}

/// Feature `test.any_body`, a counter that follows: the number of live
/// bodies of `entity` that pass every test of `where`, as the frame starts
/// (`at = "start"`, the default) or as it ends (`at = "end"`). Nothing else
/// changes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CountOf {
    pub entity: String,
    #[serde(rename = "where", default, skip_serializing_if = "Vec::is_empty")]
    pub filter: Vec<BodyTest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

/// One test on a body's field: exactly one of `at_least`, `below`,
/// `equals`, `not_equals` and `near` (with `within`: the field less the
/// value, either way, below `within`). The values are a scene's, so in a
/// scene they may read an actor's field.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BodyTest {
    pub field: String,
    /// A mask put on the field first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equals: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_equals: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub near: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub within: Option<i64>,
}

impl BodyTest {
    /// The comparison and its value, when the test has exactly one.
    #[must_use]
    pub fn cmp(&self) -> Option<(&'static str, &Value)> {
        let all: Vec<(&'static str, &Value)> = [
            ("at_least", &self.at_least),
            ("below", &self.below),
            ("equals", &self.equals),
            ("not_equals", &self.not_equals),
            ("near", &self.near),
        ]
        .into_iter()
        .filter_map(|(k, v)| v.as_ref().map(|v| (k, v)))
        .collect();
        match all.as_slice() {
            [one] => Some(*one),
            _ => None,
        }
    }
}

/// Feature `bodies.set_where`: a write to every live body of `entity` that
/// passes every test of `where`, from a scene's step or as a transition is
/// taken. The bodies are taken in the entity's slot order (body order
/// without one), each tested and written before the next, so any number of
/// them change in one frame. The write is one field, or one byte of a word
/// (`word1.b0`), `from` a value or combined with what is there by `add`,
/// `sub`, `xor`, `and` or `or`, as a scene's `set` takes them. A test's
/// value may read another actor's field plus or minus a number: in a scene
/// its actors', in an entity machine's transition `caller` (the body whose
/// machine it is) and `other` (the body its `reach` reached).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetWhere {
    pub entity: String,
    #[serde(rename = "where", default, skip_serializing_if = "Vec::is_empty")]
    pub filter: Vec<BodyTest>,
    /// The field written on each body that passes.
    pub field: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub add: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xor: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub and: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub or: Option<Value>,
}

impl SetWhere {
    /// The write's value and how it combines, when it has exactly one.
    #[must_use]
    pub fn op(&self) -> Option<(&'static str, &Value)> {
        let all: Vec<(&'static str, &Value)> = [
            ("from", &self.from),
            ("add", &self.add),
            ("sub", &self.sub),
            ("xor", &self.xor),
            ("and", &self.and),
            ("or", &self.or),
        ]
        .into_iter()
        .filter_map(|(k, v)| v.as_ref().map(|v| (k, v)))
        .collect();
        match all.as_slice() {
            [one] => Some(*one),
            _ => None,
        }
    }

    /// Every value it reads, with those inside them.
    pub(crate) fn values<'a>(&'a self, out: &mut Vec<&'a Value>) {
        for t in &self.filter {
            t.values(out);
        }
        for v in [
            &self.from, &self.add, &self.sub, &self.xor, &self.and, &self.or,
        ]
        .into_iter()
        .flatten()
        {
            v.walk(out);
        }
    }
}

impl BodyTest {
    /// Every value it reads, with those inside them.
    pub(crate) fn values<'a>(&'a self, out: &mut Vec<&'a Value>) {
        for v in [
            &self.at_least,
            &self.below,
            &self.equals,
            &self.not_equals,
            &self.near,
        ]
        .into_iter()
        .flatten()
        {
            v.walk(out);
        }
    }
}

/// Feature `bodies.set_where`: one write's problems. `scene` holds the
/// actors its values may read.
pub(crate) fn set_where(
    model: &Model,
    scene: &crate::scene::Scene,
    sw: &SetWhere,
    at: &str,
    add: &mut dyn FnMut(String, &str),
) {
    if !model.entities.contains_key(&sw.entity) {
        add(format!("{at}.entity"), "no entity of that name");
    }
    if !is_field(&sw.field) {
        add(
            format!("{at}.field"),
            "isn't a field of a body: x, y, word0 to word3, or a word's byte (word2.b0)",
        );
    }
    for (i, t) in sw.filter.iter().enumerate() {
        body_test(model, Some(scene), t, &format!("{at}.where[{i}]"), add);
    }
    match sw.op() {
        None => add(
            at.to_owned(),
            "a write has one of `from`, `add`, `sub`, `xor`, `and` and `or`",
        ),
        Some((k, v)) => {
            let mut probs: Vec<(String, String)> = Vec::new();
            crate::scene::check_value(model, scene, v, &format!("{at}.{k}"), &mut |p, m| {
                probs.push((p, m));
            });
            for (p, m) in probs {
                add(p, &m);
            }
        }
    }
}

/// The actors a transition's `set_where` reads: `caller`, the body whose
/// machine it is, and with a `reach`, `other`, the body reached. A game's
/// machine has none.
pub fn transition_actors(t: &Transition, entity: Option<&str>) -> crate::scene::Scene {
    let mut s = crate::scene::Scene::default();
    let bound = |e: &str, caller: bool| crate::scene::Actor {
        entity: e.to_owned(),
        slot: None,
        free: false,
        count: None,
        lazy: false,
        bind: Some(crate::scene::Bind {
            caller,
            other: !caller,
            ..crate::scene::Bind::default()
        }),
    };
    if let Some(e) = entity {
        s.actors.insert("caller".into(), bound(e, true));
        if let Some(r) = &t.reach {
            s.actors.insert("other".into(), bound(&r.other, false));
        }
    }
    s
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero(n: &i64) -> bool {
    *n == 0
}

fn is_origin(p: &[i64; 2]) -> bool {
    *p == [0, 0]
}

/// The slots these parts read, which the simulation reads, so a stub keeps
/// them: a `past`'s columns, and the `table` of every value of a
/// transition's `set_where`, in an entity's machine or a game's, and of a
/// counter's `count_of`. A scene's are [`crate::scene::slots`]'.
pub fn slots(model: &Model) -> Vec<&str> {
    let slot = |c: &'_ str| c.split_once('.').map_or(c.len(), |(s, _)| s.len());
    let mut out: Vec<&str> = Vec::new();
    let mut values: Vec<&Value> = Vec::new();
    let machines = model
        .entities
        .values()
        .filter_map(|e| e.core.machine.as_ref())
        .chain(model.rules.values());
    for m in machines {
        for t in m.states.values().flat_map(|s| &s.transition) {
            if let Some(p) = &t.past {
                for c in [&p.right, &p.left].into_iter().flatten() {
                    out.push(&c[..slot(c)]);
                }
            }
            for sw in &t.set_where {
                sw.values(&mut values);
            }
        }
    }
    for k in model.counters.values().filter_map(|c| c.count_of.as_ref()) {
        for t in &k.filter {
            t.values(&mut values);
        }
    }
    out.extend(
        values
            .iter()
            .filter_map(|v| v.table.as_ref())
            .map(|t| &t[..slot(t)]),
    );
    out.sort_unstable();
    out.dedup();
    out
}

/// The problems of these parts in a model, each as a path and a message,
/// for [`crate::validate`].
pub fn check(model: &Model) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut add = |at: String, m: &str| out.push((at, m.to_owned()));
    let field = |f: &str, at: String, add: &mut dyn FnMut(String, &str)| {
        if !is_field(f) {
            add(
                at,
                "isn't a field of a body: x, y, word0 to word3, or a word's byte (word2.b0)",
            );
        }
    };
    for (name, e) in &model.entities {
        let at = format!("entities.{name}");
        if let Some(o) = &e.core.slot_order {
            field(&o.field, format!("{at}.slot_order.field"), &mut add);
        }
        let mut moves: Vec<(String, ByteMove)> = Vec::new();
        if let Some(b) = &e.core.byte_move {
            moves.push((format!("{at}.byte_move"), b.clone()));
        }
        for (s, st) in e.core.machine.iter().flat_map(|m| &m.states) {
            if st.set.contains_key("byte_move")
                && let Ok(x) = e.in_state(s)
                && let Some(b) = x.core.byte_move
            {
                moves.push((format!("{at}.machine.states.{s}.set.byte_move"), b));
            }
        }
        for (bat, b) in &moves {
            let given = [
                b.speed.counter.is_some(),
                b.speed.field.is_some(),
                b.speed.value.is_some(),
            ];
            if given.iter().filter(|g| **g).count() != 1 {
                add(
                    format!("{bat}.speed"),
                    "one of `counter`, `field` and `value`",
                );
            }
            if let Some(c) = &b.speed.counter
                && !model.counters.contains_key(c)
            {
                add(format!("{bat}.speed.counter"), "no counter of that name");
            }
            if let Some(f) = &b.speed.field {
                field(f, format!("{bat}.speed.field"), &mut add);
            }
            field(&b.fraction, format!("{bat}.fraction"), &mut add);
            if b.percent.is_some_and(|p| p < 0) {
                add(format!("{bat}.percent"), "a share is 0 or more");
            }
        }
        if let Some(m) = &e.core.machine {
            machine(model, &format!("{at}.machine"), m, Some(name), &mut add);
        }
    }
    for (name, m) in &model.rules {
        machine(model, &format!("rules.{name}"), m, None, &mut add);
    }
    for (name, c) in &model.counters {
        if let Some(k) = &c.count_of {
            let at = format!("counters.{name}.count_of");
            if !model.entities.contains_key(&k.entity) {
                add(format!("{at}.entity"), "no entity of that name");
            }
            if k.at.as_deref().is_some_and(|a| a != "start" && a != "end") {
                add(format!("{at}.at"), "`start` or `end`");
            }
            for (i, t) in k.filter.iter().enumerate() {
                body_test(model, None, t, &format!("{at}.where[{i}]"), &mut add);
            }
            if !c.change.is_empty() {
                add(
                    format!("counters.{name}.change"),
                    "a counter that follows bodies (`count_of`) has no `change`",
                );
            }
        }
    }
    out
}

/// One machine's transitions: the triggers and actions here belong to an
/// entity's machine (`entity` is its name).
fn machine(
    model: &Model,
    at: &str,
    m: &Machine,
    entity: Option<&str>,
    add: &mut dyn FnMut(String, &str),
) {
    for (sname, s) in &m.states {
        for (i, t) in s.transition.iter().enumerate() {
            let tat = format!("{at}.states.{sname}.transition[{i}]");
            transition(model, &tat, t, entity, add);
        }
    }
}

fn transition(
    model: &Model,
    tat: &str,
    t: &Transition,
    entity: Option<&str>,
    add: &mut dyn FnMut(String, &str),
) {
    let only_entity = |key: &str, add: &mut dyn FnMut(String, &str)| {
        if entity.is_none() {
            add(format!("{tat}.{key}"), "belongs to an entity's machine");
        }
    };
    let field = |f: &str, at: String, add: &mut dyn FnMut(String, &str)| {
        if !is_field(f) {
            add(
                at,
                "isn't a field of a body: x, y, word0 to word3, or a word's byte (word2.b0)",
            );
        }
    };
    let triggers = [
        t.on.is_some(),
        t.below.is_some(),
        t.reach.is_some(),
        t.past.is_some(),
        t.pressed.is_some() || t.held.is_some(),
    ];
    if (t.reach.is_some() || t.past.is_some()) && triggers.iter().filter(|x| **x).count() > 1 {
        add(
            tat.to_owned(),
            "a transition has one trigger: `reach` and `past` go without `on`, `below`, `pressed` and `held`",
        );
    }
    if let Some(r) = &t.reach {
        only_entity("reach", add);
        let rat = format!("{tat}.reach");
        let other = model.entities.get(&r.other);
        if other.is_none() {
            add(format!("{rat}.other"), "no entity of that name");
        }
        if r.within.is_some() == r.ahead.is_some() {
            add(rat.clone(), "one of `within` and `ahead`");
        }
        if r.within.is_some_and(|w| w.iter().any(|d| *d <= 0))
            || r.ahead.as_ref().is_some_and(|a| a.below <= 0)
        {
            add(rat.clone(), "a reach is a distance above 0");
        }
        let states = other.and_then(|o| o.core.machine.as_ref());
        for (key, names) in [
            ("states", r.states.iter().collect::<Vec<_>>()),
            ("other_to", r.other_to.iter().collect()),
        ] {
            for n in names {
                if other.is_some() && !states.is_some_and(|m| m.states.contains_key(n)) {
                    add(
                        format!("{rat}.{key}"),
                        "isn't a state of the other entity's machine",
                    );
                }
            }
        }
        for (j, sm) in r.same.iter().enumerate() {
            field(&sm.field, format!("{rat}.same[{j}].field"), add);
        }
        if r.remove && r.other_to.is_some() {
            add(rat, "`remove` or `other_to`, not both");
        }
    }
    if let Some(p) = &t.past {
        only_entity("past", add);
        let pat = format!("{tat}.past");
        if p.right.is_none() && p.left.is_none() {
            add(pat.clone(), "a bound `right`, `left` or both");
        }
        for (key, c) in [("right", &p.right), ("left", &p.left)] {
            let Some(c) = c else { continue };
            let ok = c.split_once('.').is_some_and(|(slot, _)| {
                model
                    .assets
                    .get(slot)
                    .is_some_and(|a| a.kind == crate::model::AssetKind::Table)
            });
            if !ok {
                add(
                    format!("{pat}.{key}"),
                    "isn't SLOT.COLUMN of a `table` asset slot of the model",
                );
            }
        }
        field(&p.row, format!("{pat}.row"), add);
        if let Some(f) = &p.margin {
            field(f, format!("{pat}.margin"), add);
        }
    }
    if let Some(f) = &t.count_down {
        only_entity("count_down", add);
        field(f, format!("{tat}.count_down"), add);
    }
    if let Some(sp) = &t.spawn {
        only_entity("spawn", add);
        slot_spawn(model, &format!("{tat}.spawn"), sp, add);
        if sp.from.is_some() {
            add(
                format!("{tat}.spawn.from"),
                "a transition's spawn is made from its own body: `from` is a scene's",
            );
        }
    }
    // Feature `bodies.set_where`.
    let actors = transition_actors(t, entity);
    for (i, sw) in t.set_where.iter().enumerate() {
        let sat = format!("{tat}.set_where[{i}]");
        set_where(model, &actors, sw, &sat, add);
        let mut vs = Vec::new();
        sw.values(&mut vs);
        if vs.iter().any(|v| {
            v.actor
                .as_ref()
                .is_some_and(|a| !actors.actors.contains_key(a))
        }) {
            add(
                sat.clone(),
                "a transition's write reads the actors `caller` (an entity's machine) and, with a `reach`, `other`",
            );
        }
        if vs.iter().any(|v| v.imm.is_some()) {
            add(
                sat,
                "a transition's write reads no `imm`, which only a scene's `code` holds",
            );
        }
    }
    if let Some(af) = &t.after_from {
        let fat = format!("{tat}.after_from");
        if let Some(f) = &af.field {
            only_entity("after_from.field", add);
            field(f, format!("{fat}.field"), add);
        }
        match (&af.of, &af.by) {
            (None, None) => {}
            (Some(of), Some(by)) => {
                if af.field.is_none() {
                    add(fat.clone(), "`of` and `by` read a `field` of another body");
                }
                match model.entities.get(of) {
                    None => add(format!("{fat}.of"), "no entity of that name"),
                    Some(o) if o.core.slot_order.is_none() => add(
                        format!("{fat}.of"),
                        "a body related by slot is of an entity with `slot_order`",
                    ),
                    Some(_) => {}
                }
                field(by, format!("{fat}.by"), add);
            }
            _ => add(fat, "`of` and `by` go together"),
        }
    }
}

/// A spawn into the first free slot, from a transition or a scene.
pub(crate) fn slot_spawn(
    model: &Model,
    at: &str,
    sp: &SlotSpawn,
    add: &mut dyn FnMut(String, &str),
) {
    match model.entities.get(&sp.entity) {
        None => add(format!("{at}.entity"), "no entity of that name"),
        Some(e) if e.core.role == "player" => {
            add(format!("{at}.entity"), "a slot's body isn't the player")
        }
        Some(_) => {}
    }
    if sp.slots == 0 {
        add(format!("{at}.slots"), "at least one slot");
    }
    if !is_field(&sp.field) {
        add(
            format!("{at}.field"),
            "isn't a field of a body: x, y, word0 to word3, or a word's byte (word2.b0)",
        );
    }
}

/// One test on a body's field. `scene` is the scene it is in, whose actors
/// its values may read; a counter's reads counters and numbers only.
pub(crate) fn body_test(
    model: &Model,
    scene: Option<&crate::scene::Scene>,
    t: &BodyTest,
    at: &str,
    add: &mut dyn FnMut(String, &str),
) {
    if !is_field(&t.field) {
        add(
            format!("{at}.field"),
            "isn't a field of a body: x, y, word0 to word3, or a word's byte (word2.b0)",
        );
    }
    match t.cmp() {
        None => add(
            at.to_owned(),
            "a body's test has one of `at_least`, `below`, `equals`, `not_equals` and `near`",
        ),
        Some((k, v)) => {
            if (k == "near") != t.within.is_some() {
                add(at.to_owned(), "`near` goes with `within`, a distance");
            }
            let mut probs: Vec<(String, String)> = Vec::new();
            let vat = format!("{at}.{k}");
            let mut push = |p: String, m: String| probs.push((p, m));
            match scene {
                Some(s) => crate::scene::check_value(model, s, v, &vat, &mut push),
                None => {
                    let mut inner = Vec::new();
                    v.walk(&mut inner);
                    if inner.iter().any(|x| x.actor.is_some()) {
                        push(
                            vat,
                            "a counter's test reads counters and numbers, not an actor's field"
                                .into(),
                        );
                    } else {
                        let none = crate::scene::Scene::default();
                        crate::scene::check_value(model, &none, v, &vat, &mut push);
                    }
                }
            }
            for (p, m) in probs {
                add(p, &m);
            }
        }
    }
}
