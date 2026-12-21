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
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The routine the scene models, by address (`$C400`).
    pub routine: String,
    /// The rule state the scene plays in, `MACHINE.STATE`: it starts on
    /// the frame the state is entered. Without it (feature `scene.call`)
    /// the scene is callable: a `call` step, a rule's `run:` action or a
    /// hook runs it.
    #[serde(rename = "while", default, skip_serializing_if = "Option::is_none")]
    pub while_state: Option<String>,
    /// Feature `scene.while_counters`: tests on counters, all of which
    /// hold while the scene plays. It starts on the frame they come to
    /// hold, keeps its place, and stops on the frame one fails. With
    /// `while` too, the state must hold as well.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub while_counters: Vec<Test>,
    /// Feature `scene.enter`: where a start enters a scene that keeps its
    /// place, for a game that keeps no resume address. Read in order when a
    /// state is loaded through a mapping's `[[scenes]]` entry with no
    /// `place`: the first way whose tests all hold puts the scene at its
    /// step.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub enter: Vec<Enter>,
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

impl Scene {
    /// Whether the scene is callable (feature `scene.call`): it has no
    /// `while` and no `while_counters`, so only a call runs it.
    #[must_use]
    pub fn callable(&self) -> bool {
        self.while_state.is_none() && self.while_counters.is_empty()
    }

    /// Whether a `call` step or a rule's `run:` action may run the scene
    /// at once: it has no `while` and every actor of it is bound. A scene
    /// on counters run this way plays from its first step and leaves the
    /// place it keeps as it was.
    #[must_use]
    pub fn runnable(&self) -> bool {
        self.while_state.is_none() && self.actors.values().all(|a| a.bind.is_some())
    }
}

/// One way into a scene at a start (`enter`): when every test on counters
/// holds, the scene is at the step labelled `at`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Enter {
    /// Tests on counters, as `while_counters` takes them. None: the way
    /// always holds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<Test>,
    /// The label of the step the scene is at.
    pub at: String,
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
    /// Feature `scene.actors`: the actor is this many bodies, which a step
    /// or a value names by `index`, in the order they were made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// Feature `scene.actors`: no body is made when the scene starts; a
    /// `make` step makes each, and a step with no `index` means the newest.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lazy: bool,
    /// Feature `scene.actors`: the actor is a body of the entity that the
    /// level has, found on every step and never removed by the scene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bind: Option<Bind>,
}

/// Which of an entity's live bodies a bound actor is.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Bind {
    /// Only bodies whose field holds the value, or (feature
    /// `bodies.set_where`) a list of tests on a body's fields, each as a
    /// `where` of `test.any_body` takes it, all of which a body passes.
    #[serde(rename = "where", default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<BindWhere>,
    /// Which of them, in body order; the first without it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nth: Option<Value>,
    /// One is made, with the `where` field set, when none matches; its
    /// tests are then each `equals`, the fields it is made with.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub make: bool,
    /// Feature `scene.caller_actor`, in a callable scene: the body whose
    /// machine's transition ran the scene (`run:`), and no other.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub caller: bool,
    /// Feature `scene.caller_actor`, in a callable scene: the body that
    /// transition's `reach` reached.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub other: bool,
}

/// Which bodies a bound actor may be: one test, or (feature
/// `bodies.set_where`) a list of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum BindWhere {
    One(Box<crate::objects::BodyTest>),
    All(Vec<crate::objects::BodyTest>),
}

impl BindWhere {
    /// Its tests, in order.
    #[must_use]
    pub fn tests(&self) -> &[crate::objects::BodyTest] {
        match self {
            Self::One(t) => std::slice::from_ref(&**t),
            Self::All(ts) => ts,
        }
    }
}

/// A body's field holding a value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Where {
    pub field: String,
    pub equals: Value,
}

/// One step, citing its instruction: exactly one of `set`, `wait`,
/// `goto`, `emit`, `make`, `clear` and `call`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// The instruction the step models, by address.
    pub pc: String,
    /// Feature `scene.branch`: a name a `goto` jumps to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Feature `scene.branch`: the step is passed over on a frame this
    /// test fails; a wait passed over takes no frame.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<Test>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set: Option<Set>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<Wait>,
    /// Feature `scene.branch`: the scene goes on from a labelled step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goto: Option<Goto>,
    /// Feature `scene.counters`: a model event fires.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emit: Option<String>,
    /// Feature `scene.actors`: a body of this `lazy` actor is made, at the
    /// world's end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub make: Option<String>,
    /// Feature `scene.actors`: bodies of an entity leave at once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clear: Option<Clear>,
    /// Feature `scene.call`: a callable scene runs, its waits counted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<Call>,
    /// Feature `timer.list`: a call put off in a timer list, or the list
    /// emptied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timer: Option<crate::work::TimerStep>,
    /// Feature `sound.requests`: a request to the sound board, or a byte
    /// written straight to its latches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<crate::work::SoundStep>,
    /// Feature `spawn.first_free_slot`: a body is made in the first free
    /// slot, from the actor `from`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spawn: Option<crate::objects::SlotSpawn>,
    /// Feature `bodies.set_where`: a write to every live body of an entity
    /// that passes tests, in slot order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_where: Option<crate::objects::SetWhere>,
}

/// A jump to a labelled step, when the test holds; it takes no frame.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Goto {
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<Test>,
}

/// Every live body of an entity, or of one of the scene's own actors, or
/// those of them whose field holds a value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Clear {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    #[serde(rename = "where", default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<Where>,
}

/// A call: `scene`, or the scene whose case address `by` equals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Call {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<Value>,
    /// With `by`: a scene for each number, written as an address (`$563D`)
    /// or a decimal number. A value none names calls nothing.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cases: BTreeMap<String, String>,
}

/// A write of one field of one actor, or of a counter (feature
/// `scene.counters`): `from` a value, or the value combined with what is
/// there by `add`, or by `sub`, `xor`, `and` or `or` (feature `scene.ops`).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Set {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    /// `x`, `y`, `vx`, `vy`, `facing`, `shown`, `word0` to `word3`
    /// ([`FIELDS`]), or one byte of a word, `word0.b0` to `word3.b7`
    /// (feature `scene.byte_field`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// A counter in place of an actor's field. A name with `{}` is one of
    /// a family (`row_{}`: `row_0`, `row_1` and so on), picked by `index`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<String>,
    /// Which of an actor's bodies (feature `scene.actors`), or which of a
    /// family's counters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Value>,
    /// Every body of the actor.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub all: bool,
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

impl Set {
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
}

/// A wait: so many frames, until a test holds, or with both whichever
/// comes first (feature `scene.wait_either`), with writes made on each
/// frame it holds.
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
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Test {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<String>,
    /// Which of the actor's bodies or of the family's counters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Value>,
    /// Feature `scene.branch`: a mask put on the tested value first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bits: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at_least: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub below: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equals: Option<Value>,
    /// Feature `scene.branch`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_equals: Option<Value>,
    /// Feature `test.any_body`: the test holds when some live body of the
    /// entity passes its tests, in place of an actor's field or a counter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub any: Option<crate::objects::AnyBody>,
    /// Feature `test.any_body`: the test holds when no live body of the
    /// entity passes its tests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub none: Option<crate::objects::AnyBody>,
}

impl Test {
    /// The bodies' test it is (feature `test.any_body`), and whether it
    /// holds on none of them, when it is one.
    #[must_use]
    pub fn bodies(&self) -> Option<(&crate::objects::AnyBody, bool)> {
        match (&self.any, &self.none) {
            (Some(a), None) => Some((a, false)),
            (None, Some(a)) => Some((a, true)),
            _ => None,
        }
    }

    /// The comparison and its value, when the test has exactly one.
    #[must_use]
    pub fn cmp(&self) -> Option<(&'static str, &Value)> {
        let all: Vec<(&'static str, &Value)> = [
            ("at_least", &self.at_least),
            ("below", &self.below),
            ("equals", &self.equals),
            ("not_equals", &self.not_equals),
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

/// A value a step uses: exactly one of its kinds, then worked on (feature
/// `scene.ops`) in this order: `signed`, `times`, `div`, `rem`, `plus` and
/// `minus`, `and`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Value {
    /// The byte at this address of the ROM's code (`$C40B`): the operand
    /// of an immediate load or compare, read from the scene's `code`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imm: Option<String>,
    /// With `imm`: two bytes, the low one first, as a 16-bit load's
    /// operand.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub word: bool,
    /// Feature `scene.from_table`: a column of a `table` slot,
    /// `SLOT.COLUMN`, at `row` (or at the row `row_from` gives). Feature
    /// `scene.from_rows`: `SLOT` alone, a `rows` slot's bytes in row
    /// order, `row` the byte's place among them.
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
    /// A counter of the model, or with `{}` in its name one of a family.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter: Option<String>,
    /// Which of the actor's bodies or of the family's counters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Box<Value>>,
    /// A number the ROM doesn't hold as data (the 0 a clear stands for).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<i64>,
    /// The low byte read as a signed number, -128 to 127.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub signed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub times: Option<Box<Value>>,
    /// Feature `scene.divide`: the whole quotient by this value. A divisor
    /// of 0 gives 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub div: Option<Box<Value>>,
    /// Feature `scene.divide`: the remainder by this value, after `div`.
    /// A divisor of 0 gives 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rem: Option<Box<Value>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plus: Vec<Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub minus: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub and: Option<Box<Value>>,
}

impl Value {
    /// The values this one is made of, itself first.
    pub(crate) fn walk<'a>(&'a self, out: &mut Vec<&'a Value>) {
        out.push(self);
        for v in [
            &self.row_from,
            &self.index,
            &self.times,
            &self.div,
            &self.rem,
            &self.and,
        ]
        .into_iter()
        .flatten()
        {
            v.walk(out);
        }
        for v in self.plus.iter().chain(&self.minus) {
            v.walk(out);
        }
    }
}

/// The system that plays the scenes, which `model.systems` lists in a
/// model with a scene, where the original runs its scene routines among
/// the frame's other work.
pub const SYSTEM: &str = "scenes";

/// The rule action that runs a callable scene at once (feature
/// `scene.call`): `run:<scene>`.
pub const RUN: &str = "run:";

/// Every value of a scene, with those inside it.
fn values(s: &Scene) -> Vec<&Value> {
    fn of_test<'a>(t: &'a Test, out: &mut Vec<&'a Value>) {
        for v in [&t.index, &t.at_least, &t.below, &t.equals, &t.not_equals]
            .into_iter()
            .flatten()
        {
            v.walk(out);
        }
        for b in [&t.any, &t.none].into_iter().flatten() {
            for bt in &b.filter {
                for v in [
                    &bt.at_least,
                    &bt.below,
                    &bt.equals,
                    &bt.not_equals,
                    &bt.near,
                ]
                .into_iter()
                .flatten()
                {
                    v.walk(out);
                }
            }
        }
    }
    fn of_set<'a>(set: &'a Set, out: &mut Vec<&'a Value>) {
        for v in [
            &set.index, &set.from, &set.add, &set.sub, &set.xor, &set.and, &set.or,
        ]
        .into_iter()
        .flatten()
        {
            v.walk(out);
        }
    }
    fn of_where<'a>(w: &'a Option<Where>, out: &mut Vec<&'a Value>) {
        if let Some(w) = w {
            w.equals.walk(out);
        }
    }
    let mut out = Vec::new();
    for t in s
        .while_counters
        .iter()
        .chain(s.enter.iter().flat_map(|e| &e.when))
    {
        of_test(t, &mut out);
    }
    for a in s.actors.values() {
        if let Some(b) = &a.bind {
            for t in b.filter.iter().flat_map(BindWhere::tests) {
                t.values(&mut out);
            }
            if let Some(n) = &b.nth {
                n.walk(&mut out);
            }
        }
    }
    for step in &s.steps {
        if let Some(t) = &step.when {
            of_test(t, &mut out);
        }
        if let Some(set) = &step.set {
            of_set(set, &mut out);
        }
        if let Some(w) = &step.wait {
            if let Some(v) = &w.frames {
                v.walk(&mut out);
            }
            if let Some(t) = &w.until {
                of_test(t, &mut out);
            }
            for e in &w.each {
                of_set(e, &mut out);
            }
        }
        if let Some(t) = step.goto.as_ref().and_then(|g| g.when.as_ref()) {
            of_test(t, &mut out);
        }
        if let Some(c) = &step.clear {
            of_where(&c.filter, &mut out);
        }
        if let Some(sw) = &step.set_where {
            sw.values(&mut out);
        }
        if let Some(v) = step.call.as_ref().and_then(|c| c.by.as_ref()) {
            v.walk(&mut out);
        }
        for v in crate::work::step_values(step) {
            v.walk(&mut out);
        }
    }
    out
}

/// The asset slots a model's scenes read: each scene's `code` and the
/// slot of each `table` value. The simulation reads them, so a stub keeps
/// them.
pub fn slots(model: &Model) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for s in model.scenes.values() {
        out.extend(s.code.iter().map(String::as_str));
        for v in values(s) {
            if let Some(t) = &v.table {
                out.push(t.split_once('.').map_or(t.as_str(), |(s, _)| s));
            }
        }
    }
    // Feature `sound.requests`: its code and the tables its values read.
    if let Some(s) = &model.sound_requests {
        out.extend(s.code.iter().map(String::as_str));
        let mut vs = Vec::new();
        for v in s.keep.iter().chain(s.on.iter().flat_map(|o| &o.ask)) {
            v.walk(&mut vs);
        }
        for v in vs {
            if let Some(t) = &v.table {
                out.push(t.split_once('.').map_or(t.as_str(), |(s, _)| s));
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The fields a step writes; each word also by one byte, `word0.b0` to
/// `word3.b7` ([`is_field`]).
pub const FIELDS: &[&str] = &[
    "x", "y", "vx", "vy", "facing", "shown", "word0", "word1", "word2", "word3",
];

/// Whether `name` is a field a step writes: one of [`FIELDS`], or a byte
/// of a word (feature `scene.byte_field`).
#[must_use]
pub fn is_field(name: &str) -> bool {
    FIELDS.contains(&name)
        || name.split_once(".b").is_some_and(|(w, b)| {
            w.starts_with("word") && FIELDS.contains(&w) && matches!(b.as_bytes(), [b'0'..=b'7'])
        })
}

/// The counters a name means: itself, or with `{}` in it the family, the
/// names with 0, 1, 2 and so on in its place, as far as the model has
/// them. Empty when the model has none.
#[must_use]
pub fn counters<'a>(model: &'a Model, name: &str) -> Vec<&'a str> {
    if !name.contains("{}") {
        return model
            .counters
            .get_key_value(name)
            .map(|(k, _)| k.as_str())
            .into_iter()
            .collect();
    }
    (0..)
        .map_while(|i| {
            model
                .counters
                .get_key_value(&name.replace("{}", &i.to_string()))
                .map(|(k, _)| k.as_str())
        })
        .collect()
}

/// A case of a `call` as a number: an address (`$563D`) or a decimal.
#[must_use]
pub fn case_number(s: &str) -> Option<i64> {
    match s.strip_prefix('$') {
        Some(h) => i64::from_str_radix(h, 16).ok(),
        None => s.parse().ok(),
    }
}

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
        if let Some(w) = &s.while_state {
            let state_ok = w.split_once('.').is_some_and(|(m, st)| {
                model
                    .rules
                    .get(m)
                    .is_some_and(|mm| mm.states.contains_key(st))
            });
            if !state_ok {
                add(
                    format!("{at}.while"),
                    format!("`{w}` isn't a rule state (MACHINE.STATE of model.rules)"),
                );
            }
        }
        for (i, t) in s.while_counters.iter().enumerate() {
            let tat = format!("{at}.while_counters[{i}]");
            check_counter_test(model, s, t, &tat, "a `while_counters`", &mut add);
        }
        if !s.enter.is_empty() && s.callable() {
            add(
                format!("{at}.enter"),
                "a callable scene keeps no place to enter: give it `while` or `while_counters`"
                    .into(),
            );
        }
        for (i, e) in s.enter.iter().enumerate() {
            let eat = format!("{at}.enter[{i}]");
            for (j, t) in e.when.iter().enumerate() {
                let tat = format!("{eat}.when[{j}]");
                check_counter_test(model, s, t, &tat, "an `enter`", &mut add);
            }
            if !s
                .steps
                .iter()
                .any(|st| st.label.as_deref() == Some(e.at.as_str()))
            {
                add(
                    format!("{eat}.at"),
                    format!("the scene has no step labelled `{}`", e.at),
                );
            }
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
            let aat = format!("{at}.actors.{a}");
            if !model.entities.contains_key(&actor.entity) {
                add(
                    format!("{aat}.entity"),
                    format!("no entity `{}`", actor.entity),
                );
            }
            if actor.count == Some(0) {
                add(
                    format!("{aat}.count"),
                    "an actor is at least one body".into(),
                );
            }
            match &actor.bind {
                Some(b) => {
                    if actor.count.is_some() || actor.lazy || actor.free {
                        add(
                            aat.clone(),
                            "a bound actor is a body the level has: no `count`, `lazy` or `free`"
                                .into(),
                        );
                    }
                    if b.caller || b.other {
                        if b.caller && b.other {
                            add(
                                format!("{aat}.bind"),
                                "`caller` or `other`, not both".into(),
                            );
                        }
                        if b.filter.is_some() || b.nth.is_some() || b.make {
                            add(
                                format!("{aat}.bind"),
                                "the body that ran the scene is the actor: no `where`, `nth` or `make`".into(),
                            );
                        }
                        if !s.callable() {
                            add(
                                format!("{aat}.bind"),
                                "only a callable scene, run by a transition, has a caller".into(),
                            );
                        }
                    }
                    if let Some(w) = &b.filter {
                        let wat = format!("{aat}.bind.where");
                        let one = matches!(w, BindWhere::One(_));
                        for (i, t) in w.tests().iter().enumerate() {
                            let tat = if one {
                                wat.clone()
                            } else {
                                format!("{wat}[{i}]")
                            };
                            crate::objects::body_test(model, Some(s), t, &tat, &mut |p, m| {
                                add(p, m.into());
                            });
                            if b.make && (t.equals.is_none() || t.bits.is_some()) {
                                add(
                                    tat,
                                    "a bound actor with `make` is made with its `where` fields: each test is `equals`, with no `bits`".into(),
                                );
                            }
                        }
                    }
                    if let Some(n) = &b.nth {
                        check_value(model, s, n, &format!("{aat}.bind.nth"), &mut add);
                    }
                }
                None => {
                    if s.callable() {
                        add(
                            aat.clone(),
                            "a callable scene's actors are bound (`bind`): it has no state to make its own in".into(),
                        );
                    }
                    if actor.lazy && actor.count.is_some() {
                        add(
                            aat.clone(),
                            "a `lazy` actor's bodies are made by `make` steps: no `count`".into(),
                        );
                    }
                }
            }
        }
        if s.steps.is_empty() {
            add(
                format!("{at}.steps"),
                "a scene has at least one step".into(),
            );
        }
        let mut labels: Vec<&str> = Vec::new();
        for (i, step) in s.steps.iter().enumerate() {
            if let Some(l) = &step.label {
                if labels.contains(&l.as_str()) {
                    add(
                        format!("{at}.steps[{i}].label"),
                        format!("the scene has two steps labelled `{l}`"),
                    );
                }
                labels.push(l);
            }
        }
        for (i, step) in s.steps.iter().enumerate() {
            let sat = format!("{at}.steps[{i}]");
            if !is_address(&step.pc) {
                add(
                    format!("{sat}.pc"),
                    format!("`{}` isn't an address ($ and hex digits)", step.pc),
                );
            }
            if let Some(t) = &step.when {
                check_test(model, s, t, &format!("{sat}.when"), &mut add);
            }
            let kinds = [
                step.set.is_some(),
                step.wait.is_some(),
                step.goto.is_some(),
                step.emit.is_some(),
                step.make.is_some(),
                step.clear.is_some(),
                step.call.is_some(),
                step.timer.is_some(),
                step.sound.is_some(),
                step.spawn.is_some(),
                step.set_where.is_some(),
            ];
            if kinds.iter().filter(|k| **k).count() != 1 {
                add(
                    sat,
                    "a step is one of `set`, `wait`, `goto`, `emit`, `make`, `clear`, `call`, `timer`, `sound`, `spawn` and `set_where`"
                        .into(),
                );
                continue;
            }
            crate::work::check_step(model, s, step, &sat, &mut add);
            if let Some(sp) = &step.spawn {
                let pat = format!("{sat}.spawn");
                crate::objects::slot_spawn(model, &pat, sp, &mut |p, m| add(p, m.into()));
                match &sp.from {
                    Some(a) if s.actors.contains_key(a) => {}
                    Some(_) => add(
                        format!("{pat}.from"),
                        "the scene has no actor of that name".into(),
                    ),
                    None => add(
                        format!("{pat}.from"),
                        "a scene's spawn names the actor that makes it (`from`)".into(),
                    ),
                }
            }
            if let Some(set) = &step.set {
                check_set(model, s, set, &format!("{sat}.set"), &mut add);
            }
            if let Some(sw) = &step.set_where {
                crate::objects::set_where(
                    model,
                    s,
                    sw,
                    &format!("{sat}.set_where"),
                    &mut |p, m| {
                        add(p, m.into());
                    },
                );
            }
            if let Some(w) = &step.wait {
                let wat = format!("{sat}.wait");
                if w.frames.is_none() && w.until.is_none() {
                    add(wat.clone(), "a wait has `frames`, `until` or both".into());
                }
                if let Some(v) = &w.frames {
                    check_value(model, s, v, &format!("{wat}.frames"), &mut add);
                }
                if let Some(t) = &w.until {
                    check_test(model, s, t, &format!("{wat}.until"), &mut add);
                }
                for (j, e) in w.each.iter().enumerate() {
                    check_set(model, s, e, &format!("{wat}.each[{j}]"), &mut add);
                }
            }
            if let Some(g) = &step.goto {
                if !labels.contains(&g.to.as_str()) {
                    add(
                        format!("{sat}.goto.to"),
                        format!("the scene has no step labelled `{}`", g.to),
                    );
                }
                if let Some(t) = &g.when {
                    check_test(model, s, t, &format!("{sat}.goto.when"), &mut add);
                }
            }
            if let Some(e) = &step.emit
                && !model.model.events.iter().any(|x| x == e)
            {
                add(
                    format!("{sat}.emit"),
                    format!("`{e}` isn't one of model.events"),
                );
            }
            if let Some(a) = &step.make {
                match s.actors.get(a) {
                    Some(actor) if actor.lazy => {}
                    Some(_) => add(
                        format!("{sat}.make"),
                        format!("`{a}` isn't a `lazy` actor, whose bodies steps make"),
                    ),
                    None => add(
                        format!("{sat}.make"),
                        format!("the scene has no actor `{a}`"),
                    ),
                }
            }
            if let Some(c) = &step.clear {
                match (&c.entity, &c.actor) {
                    (Some(e), None) => {
                        if !model.entities.contains_key(e) {
                            add(format!("{sat}.clear.entity"), format!("no entity `{e}`"));
                        }
                    }
                    (None, Some(a)) => match s.actors.get(a) {
                        Some(actor) if actor.bind.is_none() => {}
                        Some(_) => add(
                            format!("{sat}.clear.actor"),
                            format!("`{a}` is bound: clear its `entity`"),
                        ),
                        None => add(
                            format!("{sat}.clear.actor"),
                            format!("the scene has no actor `{a}`"),
                        ),
                    },
                    _ => add(
                        format!("{sat}.clear"),
                        "a clear names an `entity` or one of the scene's own actors (`actor`)"
                            .into(),
                    ),
                }
                if let Some(w) = &c.filter {
                    check_where(model, s, w, &format!("{sat}.clear.where"), &mut add);
                }
            }
            if let Some(c) = &step.call {
                let cat = format!("{sat}.call");
                match (&c.scene, &c.by) {
                    (Some(n), None) if c.cases.is_empty() => {
                        if let Some(why) = not_runnable(model, n) {
                            add(format!("{cat}.scene"), why);
                        }
                    }
                    (None, Some(v)) if !c.cases.is_empty() => {
                        check_value(model, s, v, &format!("{cat}.by"), &mut add);
                        for (k, n) in &c.cases {
                            if case_number(k).is_none() {
                                add(
                                    format!("{cat}.cases"),
                                    format!("`{k}` isn't an address or a number"),
                                );
                            }
                            if let Some(why) = not_runnable(model, n) {
                                add(format!("{cat}.cases"), why);
                            }
                        }
                    }
                    _ => add(cat, "a call has `scene`, or `by` with `cases`".into()),
                }
            }
        }
    }
    out
}

/// Why a `call` step or a `run:` action can't run the scene named, or
/// None when it can ([`Scene::runnable`]).
#[must_use]
pub fn not_runnable(model: &Model, name: &str) -> Option<String> {
    match model.scenes.get(name) {
        None => Some(format!("there's no scene `{name}`")),
        // A callable scene's own actors are refused where they are.
        Some(s) if s.callable() => None,
        Some(s) if s.while_state.is_some() => Some(format!(
            "`{name}` plays in a rule state (`while`): only a scene with no `while` is run at once"
        )),
        Some(s) if !s.runnable() => Some(format!(
            "`{name}` has actors of its own: a scene run at once has bound actors only (`bind`)"
        )),
        Some(_) => None,
    }
}

/// A test on counters alone, as `while_counters` and `enter` take one.
fn check_counter_test(
    model: &Model,
    s: &Scene,
    t: &Test,
    at: &str,
    whose: &str,
    add: &mut impl FnMut(String, String),
) {
    if t.counter.is_none() || t.actor.is_some() || t.field.is_some() {
        add(
            at.to_owned(),
            format!("{whose} test reads a `counter`, not an actor's field"),
        );
        return;
    }
    let mut inner = Vec::new();
    for v in [&t.index, &t.at_least, &t.below, &t.equals, &t.not_equals]
        .into_iter()
        .flatten()
    {
        v.walk(&mut inner);
    }
    if inner.iter().any(|v| v.actor.is_some()) {
        add(
            at.to_owned(),
            format!("{whose} test reads counters and numbers, not an actor's field"),
        );
        return;
    }
    check_test(model, s, t, at, add);
}

fn check_where(
    model: &Model,
    s: &Scene,
    w: &Where,
    at: &str,
    add: &mut impl FnMut(String, String),
) {
    if !is_field(&w.field) {
        add(
            format!("{at}.field"),
            format!("`{}` isn't a field of a body", w.field),
        );
    }
    check_value(model, s, &w.equals, &format!("{at}.equals"), add);
}

fn check_counter(
    model: &Model,
    name: &str,
    indexed: bool,
    at: &str,
    add: &mut impl FnMut(String, String),
) {
    if counters(model, name).is_empty() {
        add(format!("{at}.counter"), format!("no counter `{name}`"));
    }
    if name.contains("{}") != indexed {
        add(
            at.to_owned(),
            "a counter with `{}` in its name takes an `index`, and no other does".into(),
        );
    }
}

fn check_set(model: &Model, s: &Scene, set: &Set, at: &str, add: &mut impl FnMut(String, String)) {
    match (&set.actor, &set.field, &set.counter) {
        (Some(a), Some(f), None) => check_actor_field(s, a, f, at, add),
        (None, None, Some(c)) => {
            check_counter(model, c, set.index.is_some(), at, add);
            if set.all {
                add(at.to_owned(), "`all` is every body of an actor".into());
            }
        }
        _ => add(
            at.to_owned(),
            "a set writes an actor's field (`actor` and `field`) or a `counter`".into(),
        ),
    }
    if let Some(i) = &set.index {
        check_value(model, s, i, &format!("{at}.index"), add);
    }
    match set.op() {
        Some((k, v)) => check_value(model, s, v, &format!("{at}.{k}"), add),
        None => add(
            at.to_owned(),
            "a set has one of `from`, `add`, `sub`, `xor`, `and` and `or`".into(),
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
    if !is_field(field) {
        add(
            format!("{at}.field"),
            format!(
                "`{field}` isn't a field a scene writes: one of {}, or a word's byte (word0.b0)",
                FIELDS.join(", ")
            ),
        );
    }
}

fn check_test(model: &Model, s: &Scene, t: &Test, at: &str, add: &mut impl FnMut(String, String)) {
    if t.any.is_some() || t.none.is_some() {
        // Feature `test.any_body`.
        let alone = t.bodies().is_some()
            && t.actor.is_none()
            && t.field.is_none()
            && t.counter.is_none()
            && t.index.is_none()
            && t.bits.is_none()
            && t.cmp().is_none();
        if !alone {
            add(
                at.to_owned(),
                "a test on bodies is `any` or `none` alone".into(),
            );
            return;
        }
        let (b, none) = t.bodies().expect("checked above");
        let bat = format!("{at}.{}", if none { "none" } else { "any" });
        if !model.entities.contains_key(&b.entity) {
            add(format!("{bat}.entity"), format!("no entity `{}`", b.entity));
        }
        for (i, bt) in b.filter.iter().enumerate() {
            crate::objects::body_test(
                model,
                Some(s),
                bt,
                &format!("{bat}.where[{i}]"),
                &mut |p, m| add(p, m.into()),
            );
        }
        return;
    }
    match (&t.actor, &t.field, &t.counter) {
        (Some(a), Some(f), None) => check_actor_field(s, a, f, at, add),
        (None, None, Some(c)) => check_counter(model, c, t.index.is_some(), at, add),
        _ => add(
            at.to_owned(),
            "a test reads an actor's field (`actor` and `field`) or a `counter`".into(),
        ),
    }
    if let Some(i) = &t.index {
        check_value(model, s, i, &format!("{at}.index"), add);
    }
    match t.cmp() {
        Some((k, v)) => check_value(model, s, v, &format!("{at}.{k}"), add),
        None => add(
            at.to_owned(),
            "a test has one of `at_least`, `below`, `equals` and `not_equals`".into(),
        ),
    }
}

pub(crate) fn check_value(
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
    if v.word && v.imm.is_none() {
        add(
            format!("{at}.word"),
            "`word` is an `imm` of two bytes".into(),
        );
    }
    if let Some(t) = &v.table {
        let slot = t.split_once('.').map_or(t.as_str(), |(s, _)| s);
        if !model.assets.contains_key(slot) {
            add(
                format!("{at}.table"),
                format!("`{t}` isn't SLOT.COLUMN of an asset slot of the model"),
            );
        } else if !t.contains('.') && model.assets[slot].kind != crate::model::AssetKind::Rows {
            // Feature `scene.from_rows`.
            add(
                format!("{at}.table"),
                format!("`{t}` names no column, and only a rows slot is read whole"),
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
    if let Some(c) = &v.counter {
        check_counter(model, c, v.index.is_some(), at, add);
    }
    if v.index.is_some() && v.actor.is_none() && v.counter.is_none() {
        add(
            format!("{at}.index"),
            "`index` picks one of an actor's bodies or of a family's counters".into(),
        );
    }
    for (k, x) in [
        ("index", &v.index),
        ("times", &v.times),
        ("div", &v.div),
        ("rem", &v.rem),
        ("and", &v.and),
    ] {
        if let Some(x) = x {
            check_value(model, s, x, &format!("{at}.{k}"), add);
        }
    }
    for (k, list) in [("plus", &v.plus), ("minus", &v.minus)] {
        for (j, x) in list.iter().enumerate() {
            check_value(model, s, x, &format!("{at}.{k}[{j}]"), add);
        }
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
        assert_eq!(s.while_state.as_deref(), Some("game.playing"));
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

    #[test]
    fn a_scene_on_counters_and_a_divide_parse_and_name_their_features() {
        let text = DEMO
            .replace(
                "while = \"game.playing\"",
                "while_counters = [{ counter = \"deaths\", bits = 4, not_equals = { value = 0 } }, { counter = \"deaths\", below = { value = 9 } }]",
            )
            .replace(
                "from = { actor = \"hero\", field = \"x\" }",
                "from = { actor = \"hero\", field = \"x\", div = { value = 8 }, rem = { value = 4 } }",
            );
        let m = Model::parse(&with_scene(&text)).unwrap();
        let s = &m.scenes["demo"];
        assert_eq!(s.while_counters.len(), 2);
        assert!(!s.callable());
        assert_eq!(Model::parse(&m.to_toml()).unwrap(), m);
        let problems: Vec<_> = crate::validate::validate(&m)
            .into_iter()
            .filter(|p| p.path.starts_with("scenes"))
            .collect();
        assert!(problems.is_empty(), "{problems:?}");
        let used = m.features_used();
        for f in ["scene.while_counters", "scene.divide"] {
            assert!(used.contains(f), "{f}: {used:?}");
        }
        assert!(
            !Model::parse(&with_scene(DEMO))
                .unwrap()
                .features_used()
                .contains("scene.divide")
        );
        // A counter the model doesn't declare is refused by its path.
        let m = Model::parse(&with_scene(
            &text.replace("counter = \"deaths\", below", "counter = \"lives\", below"),
        ))
        .unwrap();
        let problems: Vec<(String, String)> = crate::validate::validate(&m)
            .into_iter()
            .map(|p| (p.path, p.message))
            .collect();
        assert!(
            problems
                .iter()
                .any(|(at, why)| at == "scenes.demo.while_counters[1].counter"
                    && why == "no counter `lives`"),
            "{problems:?}"
        );
    }

    #[test]
    fn an_enter_parses_writes_back_and_names_its_feature() {
        let text = DEMO
            .replace(
                "while = \"game.playing\"",
                "while_counters = [{ counter = \"deaths\", below = { value = 9 } }]\nenter = [{ when = [{ counter = \"deaths\", equals = { value = 2 } }], at = \"hold\" }, { at = \"walk\" }]",
            )
            .replace("pc = \"$C42A\"", "pc = \"$C42A\"\nlabel = \"walk\"")
            .replace("pc = \"$C452\"", "pc = \"$C452\"\nlabel = \"hold\"");
        let m = Model::parse(&with_scene(&text)).unwrap();
        let s = &m.scenes["demo"];
        assert_eq!(s.enter.len(), 2);
        assert_eq!(s.enter[1].at, "walk");
        assert!(s.enter[1].when.is_empty());
        let again = Model::parse(&m.to_toml()).unwrap();
        assert_eq!(again, m);
        assert_eq!(again.to_toml(), m.to_toml());
        let problems: Vec<_> = crate::validate::validate(&m)
            .into_iter()
            .filter(|p| p.path.starts_with("scenes"))
            .collect();
        assert!(problems.is_empty(), "{problems:?}");
        assert!(m.features_used().contains("scene.enter"));
        assert!(
            !Model::parse(&with_scene(DEMO))
                .unwrap()
                .features_used()
                .contains("scene.enter")
        );
        // A scene with no `while` and only bound actors is run at once; one
        // with an actor of its own isn't.
        assert!(!s.runnable());
        assert!(super::not_runnable(&m, "demo").is_some_and(|w| w.contains("actors of its own")));
        assert!(super::not_runnable(&m, "ghost").is_some());
    }
}
