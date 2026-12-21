//! The scene player (feature `scene`, docs/scripted-scenes.md): one
//! system, `scenes`, that plays every scripted scene of a spec. A scene
//! is a list of steps and it plays while its game machine is in its
//! state, or while tests on counters hold (feature
//! `scene.while_counters`), or both; a scene with neither is callable, run
//! by another scene's `call`, a rule's `run:` action or a hook. A scene on
//! counters alone may be run that way too: the run plays from its first
//! step and leaves the place it keeps as it was.
//!
//! - Start: on the first frame the system runs with the machine in the
//!   scene's state and every counter test holding, its own actors appear
//!   as bodies of their own kinds (a copy of each actor's entity) and the
//!   scene is at its first step. A bound actor is a body the level already
//!   has.
//! - Each frame: from the step it is at, the scene runs steps in order
//!   until it meets a wait that hasn't ended. A step whose `when` fails is
//!   passed over. A wait is tested first; one that holds runs its `each`
//!   writes and counts the frame. A wait of `n` frames holds on `n`
//!   frames, from the frame it is reached. The step after a wait runs on
//!   the frame after the one the wait ends on, or on that frame with
//!   `same_frame`.
//! - End: after the last step the scene fires its `then` event, once. Its
//!   own actors stay while the state holds, and go when it is left. A
//!   scene that stops before its end starts again from its first step.
//! - A hook may take a scene's step for the frame in its own turn
//!   ([`step_now`]); the system then passes the scene over that frame.
//!
//! A spec with no scenes runs nothing here, and its world keeps an empty
//! list of scene runs.

use crate::fx::Fx;
use crate::spec::{EventKind, Spec};
use crate::systems::Frame;
use crate::world::{Body, World};

/// One scene as the simulation runs it, every name resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scene {
    pub name: String,
    /// The game machine and its state the scene plays in; none for a
    /// callable scene (feature `scene.call`).
    pub when: Option<(usize, usize)>,
    /// Feature `scene.while_counters`: tests on counters that all hold
    /// while the scene plays.
    pub counters: Vec<Test>,
    /// The event fired after the last step.
    pub then: Option<EventKind>,
    pub actors: Vec<Actor>,
    pub steps: Vec<Step>,
    /// The address each step cites (its `pc`), for a start in the middle
    /// ([`place`]).
    pub pcs: Vec<u32>,
    /// Feature `scene.enter`: where a start with no resume address enters
    /// the scene ([`entered`]), in order.
    pub enter: Vec<Enter>,
}

/// One way into a scene at a start: when every test holds, the scene is at
/// step `step` with its wait not yet counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Enter {
    pub when: Vec<Test>,
    pub step: usize,
}

impl Scene {
    /// Whether only a call runs the scene: it has no state and no counter
    /// tests.
    pub fn callable(&self) -> bool {
        self.when.is_none() && self.counters.is_empty()
    }
}

/// A body, or bodies, a scene drives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Actor {
    /// Bodies of a kind of the actor's own (an index into
    /// [`Spec::kinds`]), so a body of it is that actor and no other: made
    /// when the scene starts, `count` of them, or by `make` steps (`lazy`).
    Own {
        kind: usize,
        count: usize,
        lazy: bool,
    },
    /// Feature `scene.actors`: a body of an entity's kind that the level
    /// has, found on every step: the `nth` (default the first) of those
    /// that pass every test (feature `bodies.set_where`: any of a body's
    /// tests, not only `equals`). It is never removed by the scene. With
    /// `make`, one is made when none matches, its `equals` fields set.
    Bound {
        kind: usize,
        filter: Vec<BodyTest>,
        nth: Option<Value>,
        make: bool,
    },
    /// Feature `scene.caller_actor`: the body whose transition ran the
    /// scene ([`run_by`]); no body when something else runs it.
    Caller,
    /// Feature `scene.caller_actor`: the body that transition's reach
    /// reached.
    Other,
}

/// The bodies a scene run by a transition binds (feature
/// `scene.caller_actor`): the body whose transition it is, and the body
/// its reach reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct By {
    pub caller: Option<usize>,
    pub other: Option<usize>,
}

/// Which body of an actor a step means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Who {
    /// The actor, by index into [`Scene::actors`].
    pub actor: usize,
    /// Which of its bodies, in body order. Without it: a bound actor's
    /// `nth`, a lazy actor's newest body, else the first.
    pub index: Option<Box<Value>>,
    /// Every one of its bodies (a write only).
    pub all: bool,
}

impl Who {
    /// The actor's body, as a step with no `index` means it.
    pub fn of(actor: usize) -> Self {
        Self {
            actor,
            index: None,
            all: false,
        }
    }
}

/// A step, passed over on a frame its `when` fails.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub when: Option<Test>,
    pub does: Does,
}

impl Step {
    pub fn of(does: Does) -> Self {
        Self { when: None, does }
    }
}

/// What a step does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Does {
    Set(Set),
    Wait(Wait),
    /// Feature `scene.branch`: the scene goes on from this step, when the
    /// test holds; it takes no frame.
    Goto {
        to: usize,
        when: Option<Test>,
    },
    /// Feature `scene.counters`: the event fires.
    Emit(EventKind),
    /// Feature `scene.actors`: a body of a lazy actor is made, at the
    /// world's end.
    Make(usize),
    /// Feature `scene.actors`: every live body of the kind whose field
    /// holds the value leaves at once.
    Clear {
        kind: usize,
        filter: Option<(Field, Value)>,
    },
    /// Feature `scene.call`: the scene runs, its waits counted, and this
    /// one goes on after it.
    Call(Call),
    /// Feature `timer.list`: a call of a scene put off in a timer list
    /// ([`crate::work::schedule`]): list, scene, delay.
    Timer(usize, usize, Value),
    /// Feature `timer.list`: every entry of a timer list emptied.
    TimerClear(usize),
    /// Feature `sound.requests`: a request put in the sound queue
    /// ([`crate::work::ask`]).
    Ask(Value),
    /// Feature `sound.requests`: a byte written straight to each latch
    /// ([`crate::work::write`]).
    Write(Value, Vec<u8>),
    /// Feature `spawn.first_free_slot`: a body is made in the first free
    /// slot from the actor's body ([`crate::objects::spawn`]).
    Spawn(Who, crate::objects::Spawn),
    /// Feature `bodies.set_where`: every live body of a kind that passes
    /// the tests is written, in slot order ([`set_where`]).
    SetWhere(SetWhere),
}

/// Feature `bodies.set_where`: a write to every live body of `kind` that
/// passes every test, the bodies taken in the kind's slot order (body
/// order without one), each tested and written before the next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetWhere {
    pub kind: usize,
    pub tests: Vec<BodyTest>,
    pub field: Field,
    pub op: Op,
    pub value: Value,
}

/// The scene a call runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    Scene(usize),
    /// The scene whose case the value equals; none, the call does nothing.
    By(Value, Vec<(i64, usize)>),
}

/// A write of one field of an actor, or of a counter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set {
    pub to: Target,
    pub op: Op,
    pub value: Value,
}

/// What a write changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Field(Who, Field),
    /// Feature `scene.counters`: a counter, by index, put within its
    /// bounds and firing no event.
    Counter(usize),
    /// One of a family of counters (`row_{}`), by the value.
    CounterAt(Vec<usize>, Value),
}

/// How a write combines the value with what is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Put,
    Add,
    Sub,
    Xor,
    And,
    Or,
}

/// A wait: so many frames, until a test holds, or whichever comes first
/// (feature `scene.wait_either`), with writes made on each frame it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wait {
    pub frames: Option<Value>,
    pub until: Option<Test>,
    pub each: Vec<Set>,
    pub same_frame: bool,
}

/// A test of a value (an actor's field or a counter) against another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Test {
    pub on: Value,
    pub cmp: Cmp,
    pub value: Value,
    /// A mask put on the tested value first.
    pub bits: Option<i64>,
    /// Feature `test.any_body`: the test is on bodies in place of `on`,
    /// `cmp` and `value`.
    pub bodies: Option<Box<Bodies>>,
}

/// Feature `test.any_body`: some live body of `kind` passes every test
/// (or, with `none`, no body does).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bodies {
    pub kind: usize,
    pub tests: Vec<BodyTest>,
    pub none: bool,
}

/// A test on a body's field, under a mask, against a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BodyTest {
    pub field: Field,
    pub bits: Option<i64>,
    pub cmp: BodyCmp,
    pub value: Value,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyCmp {
    AtLeast,
    Below,
    Equals,
    NotEquals,
    /// The field less the value, either way, below this.
    Within(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmp {
    AtLeast,
    Below,
    Equals,
    NotEquals,
}

/// A value a step reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// A number: a byte of the ROM's code read by the compiler, or a
    /// number the model gives.
    Const(i64),
    /// An actor's field as it is when the step runs.
    Actor(Who, Field),
    /// A counter, by index.
    Counter(usize),
    /// One of a family of counters, by the value; outside it reads 0.
    CounterAt(Vec<usize>, Box<Value>),
    /// A row of a table's column, the row from a value. A row past the
    /// column reads 0.
    Table(Vec<i64>, Box<Value>),
    /// Feature `scene.ops`: a value worked on.
    Calc(Box<Calc>),
}

/// A value worked on, in this order: `signed` (the low byte read as -128
/// to 127), `times`, `div` (the whole quotient), `rem` (the remainder),
/// `plus` and `minus`, then `and`. A divisor of 0 gives 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calc {
    pub base: Value,
    pub signed: bool,
    pub times: Option<Value>,
    /// Feature `scene.divide`.
    pub div: Option<Value>,
    pub rem: Option<Value>,
    pub plus: Vec<Value>,
    pub minus: Vec<Value>,
    pub and: Option<Value>,
}

/// The fields a step writes, as `gp_model::scene::FIELDS` names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Field {
    X,
    Y,
    Vx,
    Vy,
    /// Facing left when not 0.
    Facing,
    /// Drawn when not 0: a body not shown waits out of the level.
    Shown,
    /// A mechanic word, 0 to 3, which a sprite's clips pick pictures by.
    Word(usize),
    /// Feature `scene.byte_field`: one byte of a mechanic word, 0 the
    /// lowest; a write keeps the word's other bytes.
    Byte(usize, u32),
}

impl Field {
    /// The field of this name: `x`, `y`, `vx`, `vy`, `facing`, `shown`,
    /// `word0` to `word3`, or a word's byte, `word0.b0` to `word3.b7`.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "x" => Self::X,
            "y" => Self::Y,
            "vx" => Self::Vx,
            "vy" => Self::Vy,
            "facing" => Self::Facing,
            "shown" => Self::Shown,
            _ => {
                let (word, byte) = match name.split_once(".b") {
                    Some((w, b)) => (w, Some(b)),
                    None => (name, None),
                };
                let w = match word {
                    "word0" => 0,
                    "word1" => 1,
                    "word2" => 2,
                    "word3" => 3,
                    _ => return None,
                };
                match byte {
                    None => Self::Word(w),
                    Some(b) => match b.as_bytes() {
                        [d @ b'0'..=b'7'] => Self::Byte(w, u32::from(d - b'0')),
                        _ => return None,
                    },
                }
            }
        })
    }

    /// The field's value on a body.
    pub fn read(self, b: &Body) -> i64 {
        match self {
            Self::X => b.x.floor(),
            Self::Y => b.y.floor(),
            Self::Vx => b.vx.floor(),
            Self::Vy => b.vy.floor(),
            Self::Facing => i64::from(b.facing_left),
            Self::Shown => i64::from(!b.waiting),
            Self::Word(i) => b.ext[i],
            Self::Byte(i, n) => (b.ext[i] >> (8 * n)) & 0xff,
        }
    }

    /// Puts the field of a body at a value.
    pub fn put(self, b: &mut Body, v: i64) {
        self.write(b, v);
    }

    fn write(self, b: &mut Body, v: i64) {
        match self {
            Self::X => b.x = Fx::from_int(v),
            Self::Y => b.y = Fx::from_int(v),
            Self::Vx => b.vx = Fx::from_int(v),
            Self::Vy => b.vy = Fx::from_int(v),
            Self::Facing => b.facing_left = v != 0,
            Self::Shown => b.waiting = v == 0,
            Self::Word(i) => b.ext[i] = v,
            Self::Byte(i, n) => {
                let at = 8 * n;
                b.ext[i] = (b.ext[i] & !(0xff << at)) | ((v & 0xff) << at);
            }
        }
    }
}

/// A scene's place as the world runs it: in the canonical state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SceneRun {
    /// 0 not playing, 1 playing, 2 played to its end while its state holds.
    pub phase: u8,
    /// The step it is at, of the scene it is in.
    pub step: u32,
    /// The frames the wait it is at has held.
    pub wait: u32,
    /// Feature `scene.call`: the calls it is inside, outermost first: the
    /// scene called and the step of the caller to go on from. The scene it
    /// is in is the last one's, or its own.
    pub calls: Vec<(u32, u32)>,
}

/// Where a scene is, as a hook reads it ([`crate::ExtCx::scene`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SceneState {
    /// Not running: its state or its counter tests don't hold, or it is
    /// callable (a call runs it at once and keeps no place).
    Off,
    /// Running, at its own step `step` (from 0), whose wait has held
    /// `frames` frames. Inside a call, `called` is the innermost scene
    /// called (an index into [`Spec::scenes`]) and the step it is at; the
    /// step is then the call step and `frames` the called wait's.
    At {
        step: u32,
        frames: u32,
        called: Option<(usize, u32)>,
    },
    /// Played to its end, while its state or its counter tests still hold.
    Done,
}

impl SceneState {
    /// The state of a scene's run.
    pub fn of(run: &SceneRun) -> Self {
        match run.phase {
            1 => match run.calls.first() {
                None => Self::At {
                    step: run.step,
                    frames: run.wait,
                    called: None,
                },
                Some(first) => Self::At {
                    step: first.1.saturating_sub(1),
                    frames: run.wait,
                    called: run.calls.last().map(|c| (c.0 as usize, run.step)),
                },
            },
            2 => Self::Done,
            _ => Self::Off,
        }
    }
}

impl Spec {
    /// Whether bodies of `kind` are a scene's own actors: no spawn by the
    /// view and no despawn moves them.
    pub fn scene_actor(&self, kind: usize) -> bool {
        self.scenes.iter().any(|s| {
            s.actors
                .iter()
                .any(|a| matches!(a, Actor::Own { kind: k, .. } if *k == kind))
        })
    }
}

/// The `scenes` system: each scene starts, steps or ends, unless a hook
/// stepped it already this frame ([`step_now`]).
pub fn scenes(spec: &Spec, w: &mut World, f: &mut Frame) {
    if spec.scenes.is_empty() {
        return;
    }
    if w.scenes.len() != spec.scenes.len() {
        w.scenes.resize(spec.scenes.len(), SceneRun::default());
    }
    // Feature `frame.order`: in the order the model names.
    for i in crate::work::order(&spec.work.scene_order, spec.scenes.len()) {
        step_now(spec, w, f, i);
    }
}

/// Scene `i` takes this frame's step, as the `scenes` system takes it: its
/// state and tests are read, and it starts, goes on from its place or
/// stops. A scene steps once a frame: a second call in the same frame, by
/// the system or a hook, does nothing. A callable scene keeps no place and
/// isn't stepped.
pub fn step_now(spec: &Spec, w: &mut World, f: &mut Frame, i: usize) {
    let Some(s) = spec.scenes.get(i) else {
        return;
    };
    if s.callable() || f.scenes_stepped.contains(&i) {
        return;
    }
    f.scenes_stepped.push(i);
    if w.scenes.len() != spec.scenes.len() {
        w.scenes.resize(spec.scenes.len(), SceneRun::default());
    }
    let holds = s
        .when
        .is_none_or(|(machine, state)| w.machines.get(machine).is_some_and(|m| m.state == state))
        && s.counters.iter().all(|t| test(w, s, By::default(), t));
    if !holds {
        if w.scenes[i].phase != 0 {
            for a in &s.actors {
                if let Actor::Own { kind, .. } = a {
                    for b in w.bodies.iter_mut().filter(|b| b.kind == *kind) {
                        b.alive = false;
                    }
                }
            }
            w.scenes[i] = SceneRun::default();
        }
        return;
    }
    if w.scenes[i].phase == 0 {
        w.scenes[i] = SceneRun {
            phase: 1,
            ..SceneRun::default()
        };
    }
    cast(spec, w, f, s, By::default());
    if w.scenes[i].phase == 1 {
        let mut run = std::mem::take(&mut w.scenes[i]);
        let ended = play(spec, w, f, i, &mut run, false, By::default());
        if ended {
            run.phase = 2;
        }
        // A step's event may have started a level or left the state; the
        // run is kept either way, and the next frame sorts it out.
        if w.scenes.len() == spec.scenes.len() {
            w.scenes[i] = run;
        }
        if ended && let Some(e) = s.then {
            crate::systems::emit(spec, w, f, e, None);
        }
    }
}

/// Each of a scene's actors has its bodies: an own actor's made at the
/// start, and again after a level start took them away; a bound actor
/// with `make` made when none matches.
fn cast(spec: &Spec, w: &mut World, f: &mut Frame, s: &Scene, by: By) {
    for (ai, a) in s.actors.iter().enumerate() {
        match a {
            Actor::Own { kind, count, lazy } => {
                if *lazy {
                    continue;
                }
                let have = w
                    .bodies
                    .iter()
                    .filter(|b| b.kind == *kind && b.alive)
                    .count();
                for _ in have..*count {
                    push(spec, w, f, *kind);
                }
            }
            Actor::Bound {
                kind, filter, make, ..
            } => {
                if *make && bodies(w, s, by, &Who::of(ai)).is_empty() {
                    let id = push(spec, w, f, *kind);
                    for t in filter.iter().filter(|t| t.cmp == BodyCmp::Equals) {
                        let v = value(w, s, by, &t.value);
                        t.field.write(&mut w.bodies[id], v);
                    }
                }
            }
            Actor::Caller | Actor::Other => {}
        }
    }
}

fn push(spec: &Spec, w: &mut World, f: &mut Frame, kind: usize) -> usize {
    let nb = crate::systems::new_body(spec, w, kind, Fx::ZERO, Fx::ZERO, false);
    w.bodies.push(nb);
    f.out.push(false);
    f.fresh_bodies.push(true);
    w.bodies.len() - 1
}

/// Runs a scene at once, for a rule's `run:` action and a hook: its steps
/// from the first up to its end or its first wait that holds. It keeps no
/// place: a scene on counters, which keeps one, keeps it as it was.
pub fn run_now(spec: &Spec, w: &mut World, f: &mut Frame, scene: usize) {
    run_by(spec, w, f, scene, By::default());
}

/// [`run_now`] for a transition of body `by.caller`'s machine (feature
/// `scene.caller_actor`): the scene's `caller` actor is that body and its
/// `other` actor the body its reach reached.
pub fn run_by(spec: &Spec, w: &mut World, f: &mut Frame, scene: usize, by: By) {
    let Some(s) = spec.scenes.get(scene) else {
        return;
    };
    cast(spec, w, f, s, by);
    let mut run = SceneRun {
        phase: 1,
        ..SceneRun::default()
    };
    if play(spec, w, f, scene, &mut run, true, by)
        && let Some(e) = s.then
    {
        crate::systems::emit(spec, w, f, e, None);
    }
}

/// Runs a scene at once on a world just loaded (feature `load.scenes`),
/// before its first frame is drawn: as [`run_now`], with no frame counted,
/// no input taken and no system run. The events its steps fire are
/// dropped, as nothing steps to handle them.
pub fn run_loaded(spec: &Spec, w: &mut World, scene: usize) {
    let mut f = Frame {
        out: vec![false; w.bodies.len()],
        fresh_bodies: vec![false; w.bodies.len()],
        fresh_rules: vec![false; spec.machines.len()],
        pad: w.held,
        ..Frame::default()
    };
    if w.scenes.len() != spec.scenes.len() {
        w.scenes.resize(spec.scenes.len(), SceneRun::default());
    }
    run_now(spec, w, &mut f, scene);
}

/// Runs scene `root`'s steps for this frame from `run`. True when it ran
/// past its last step. `once` stops at a wait that holds without counting
/// it.
fn play(
    spec: &Spec,
    w: &mut World,
    f: &mut Frame,
    root: usize,
    run: &mut SceneRun,
    once: bool,
    by: By,
) -> bool {
    let limit = 64
        * spec
            .scenes
            .iter()
            .map(|s| s.steps.len())
            .sum::<usize>()
            .max(1);
    let mut jumps = 0usize;
    loop {
        let at = run.calls.last().map_or(root, |c| c.0 as usize);
        let s = &spec.scenes[at];
        let Some(step) = s.steps.get(run.step as usize) else {
            match run.calls.pop() {
                Some((_, back)) => {
                    run.step = back;
                    continue;
                }
                None => return true,
            }
        };
        if let Some(t) = &step.when
            && !test(w, s, by, t)
        {
            run.step += 1;
            run.wait = 0;
            continue;
        }
        match &step.does {
            Does::Set(set) => {
                apply(spec, w, s, by, set);
                run.step += 1;
            }
            Does::Wait(wt) => {
                let ended = match (&wt.frames, &wt.until) {
                    (None, None) => true,
                    (n, t) => {
                        n.as_ref()
                            .is_some_and(|n| i64::from(run.wait) >= value(w, s, by, n))
                            || t.as_ref().is_some_and(|t| test(w, s, by, t))
                    }
                };
                if ended {
                    run.step += 1;
                    run.wait = 0;
                    if wt.same_frame {
                        continue;
                    }
                    return false;
                }
                if once {
                    return false;
                }
                for e in &wt.each {
                    apply(spec, w, s, by, e);
                }
                run.wait = run.wait.saturating_add(1);
                return false;
            }
            Does::Goto { to, when } => {
                jumps += 1;
                assert!(
                    jumps <= limit,
                    "scene `{}` jumped {jumps} times in one frame: a loop with no wait",
                    spec.scenes[root].name
                );
                if when.as_ref().is_none_or(|t| test(w, s, by, t)) {
                    run.step = *to as u32;
                } else {
                    run.step += 1;
                }
            }
            Does::Emit(e) => {
                run.step += 1;
                crate::systems::emit(spec, w, f, *e, None);
            }
            Does::Make(actor) => {
                if let Some(Actor::Own { kind, .. }) = s.actors.get(*actor) {
                    push(spec, w, f, *kind);
                }
                run.step += 1;
            }
            Does::Clear { kind, filter } => {
                let want = filter
                    .as_ref()
                    .map(|(field, v)| (*field, value(w, s, by, v)));
                for b in w.bodies.iter_mut().filter(|b| b.kind == *kind && b.alive) {
                    if want.is_none_or(|(field, v)| field.read(b) == v) {
                        b.alive = false;
                    }
                }
                run.step += 1;
            }
            Does::Call(call) => {
                let to = match call {
                    Call::Scene(t) => Some(*t),
                    Call::By(v, cases) => {
                        let v = value(w, s, by, v);
                        cases.iter().find(|c| c.0 == v).map(|c| c.1)
                    }
                };
                jumps += 1;
                assert!(
                    jumps <= limit,
                    "scene `{}` called {jumps} times in one frame: a call with no end",
                    spec.scenes[root].name
                );
                match to.filter(|t| *t < spec.scenes.len()) {
                    Some(t) => {
                        cast(spec, w, f, &spec.scenes[t], by);
                        run.calls.push((t as u32, run.step + 1));
                        run.step = 0;
                    }
                    None => run.step += 1,
                }
            }
            Does::Timer(list, scene, delay) => {
                let d = value(w, s, by, delay);
                crate::work::schedule(spec, w, *list, *scene, d);
                run.step += 1;
            }
            Does::TimerClear(list) => {
                crate::work::clear(w, *list);
                run.step += 1;
            }
            Does::Ask(v) => {
                let byte = value(w, s, by, v);
                crate::work::ask(spec, w, byte);
                run.step += 1;
            }
            Does::Write(v, latches) => {
                let byte = value(w, s, by, v);
                crate::work::write(spec, w, latches, byte);
                run.step += 1;
            }
            Does::Spawn(from, sp) => {
                if let Some(maker) = bodies(w, s, by, from).first() {
                    crate::objects::spawn(spec, w, f, *maker, sp);
                }
                run.step += 1;
            }
            Does::SetWhere(sw) => {
                write_where(spec, w, s, by, sw);
                run.step += 1;
            }
        }
    }
}

/// The live bodies an actor reference means: one, or with `all` every one.
fn bodies(w: &World, s: &Scene, by: By, who: &Who) -> Vec<usize> {
    let Some(a) = s.actors.get(who.actor) else {
        return Vec::new();
    };
    let (found, default): (Vec<usize>, Option<i64>) = match a {
        Actor::Own { kind, lazy, .. } => {
            let found: Vec<usize> = (0..w.bodies.len())
                .filter(|i| w.bodies[*i].kind == *kind && w.bodies[*i].alive)
                .collect();
            let last = found.len().checked_sub(1).map(|n| n as i64);
            (found, if *lazy { last } else { Some(0) })
        }
        Actor::Bound {
            kind, filter, nth, ..
        } => {
            let wants: Vec<(&BodyTest, i64)> = filter
                .iter()
                .map(|t| (t, value(w, s, by, &t.value)))
                .collect();
            let found: Vec<usize> = (0..w.bodies.len())
                .filter(|i| {
                    let b = &w.bodies[*i];
                    b.kind == *kind && b.alive && wants.iter().all(|(t, v)| passes(b, t, *v))
                })
                .collect();
            (found, Some(nth.as_ref().map_or(0, |n| value(w, s, by, n))))
        }
        Actor::Caller | Actor::Other => {
            let at = if matches!(a, Actor::Caller) {
                by.caller
            } else {
                by.other
            };
            let found = at
                .filter(|i| w.bodies.get(*i).is_some_and(|b| b.alive))
                .into_iter()
                .collect();
            (found, Some(0))
        }
    };
    if who.all {
        return found;
    }
    let index = who.index.as_ref().map(|v| value(w, s, by, v)).or(default);
    index
        .and_then(|i| usize::try_from(i).ok())
        .and_then(|i| found.get(i).copied())
        .into_iter()
        .collect()
}

fn combine(op: Op, old: i64, v: i64) -> i64 {
    match op {
        Op::Put => v,
        Op::Add => old.wrapping_add(v),
        Op::Sub => old.wrapping_sub(v),
        Op::Xor => old ^ v,
        Op::And => old & v,
        Op::Or => old | v,
    }
}

fn apply(spec: &Spec, w: &mut World, s: &Scene, by: By, set: &Set) {
    let v = value(w, s, by, &set.value);
    match &set.to {
        Target::Field(who, field) => {
            for b in bodies(w, s, by, who) {
                let v = combine(set.op, field.read(&w.bodies[b]), v);
                field.write(&mut w.bodies[b], v);
            }
        }
        Target::Counter(c) => put_counter(spec, w, *c, set.op, v),
        Target::CounterAt(family, at) => {
            let c = usize::try_from(value(w, s, by, at))
                .ok()
                .and_then(|i| family.get(i));
            if let Some(c) = c {
                put_counter(spec, w, *c, set.op, v);
            }
        }
    }
}

/// A counter put at a value as `set:` puts it: within its bounds, firing
/// no event, a counter that keeps its high raised.
fn put_counter(spec: &Spec, w: &mut World, c: usize, op: Op, v: i64) {
    let (Some(k), Some(old)) = (spec.counters.get(c), w.counters.get(c).copied()) else {
        return;
    };
    let lo = k.min.unwrap_or(i64::MIN);
    let hi = k.max.unwrap_or(i64::MAX);
    w.counters[c] = combine(op, old, v).clamp(lo, hi);
    for (j, h) in spec.counters.iter().enumerate() {
        if h.high_of == Some(c) && w.counters[j] < w.counters[c] {
            w.counters[j] = w.counters[c];
        }
    }
}

/// A value read outside a scene (a sound board's `keep` and `on`): one
/// that reads no actor.
#[must_use]
pub fn eval(w: &World, v: &Value) -> i64 {
    let bare = Scene {
        name: String::new(),
        when: None,
        counters: Vec::new(),
        then: None,
        actors: Vec::new(),
        steps: Vec::new(),
        pcs: Vec::new(),
        enter: Vec::new(),
    };
    value(w, &bare, By::default(), v)
}

fn value(w: &World, s: &Scene, by: By, v: &Value) -> i64 {
    match v {
        Value::Const(n) => *n,
        Value::Actor(who, field) => bodies(w, s, by, who)
            .first()
            .map_or(0, |b| field.read(&w.bodies[*b])),
        Value::Counter(c) => w.counters.get(*c).copied().unwrap_or(0),
        Value::CounterAt(family, at) => usize::try_from(value(w, s, by, at))
            .ok()
            .and_then(|i| family.get(i))
            .and_then(|c| w.counters.get(*c))
            .copied()
            .unwrap_or(0),
        Value::Table(column, row) => usize::try_from(value(w, s, by, row))
            .ok()
            .and_then(|r| column.get(r))
            .copied()
            .unwrap_or(0),
        Value::Calc(c) => {
            let mut n = value(w, s, by, &c.base);
            if c.signed {
                n = i64::from(n as u8 as i8);
            }
            if let Some(t) = &c.times {
                n = n.wrapping_mul(value(w, s, by, t));
            }
            if let Some(d) = &c.div {
                n = n.checked_div(value(w, s, by, d)).unwrap_or(0);
            }
            if let Some(d) = &c.rem {
                n = n.checked_rem(value(w, s, by, d)).unwrap_or(0);
            }
            for p in &c.plus {
                n = n.wrapping_add(value(w, s, by, p));
            }
            for m in &c.minus {
                n = n.wrapping_sub(value(w, s, by, m));
            }
            if let Some(a) = &c.and {
                n &= value(w, s, by, a);
            }
            n
        }
    }
}

fn test(w: &World, s: &Scene, by: By, t: &Test) -> bool {
    if let Some(any) = &t.bodies {
        return (count(w, s, by, any) > 0) != any.none;
    }
    let (mut a, b) = (value(w, s, by, &t.on), value(w, s, by, &t.value));
    if let Some(m) = t.bits {
        a &= m;
    }
    match t.cmp {
        Cmp::AtLeast => a >= b,
        Cmp::Below => a < b,
        Cmp::Equals => a == b,
        Cmp::NotEquals => a != b,
    }
}

/// Feature `test.any_body`: how many live bodies of the kind pass every
/// test, the values read in scene `s`.
fn count(w: &World, s: &Scene, by: By, any: &Bodies) -> usize {
    let wants: Vec<(BodyTest, i64)> = any
        .tests
        .iter()
        .map(|t| (t.clone(), value(w, s, by, &t.value)))
        .collect();
    w.bodies
        .iter()
        .filter(|b| b.kind == any.kind && b.active())
        .filter(|b| wants.iter().all(|(t, v)| passes(b, t, *v)))
        .count()
}

/// Whether body `b` passes test `t`, its value `v` read.
fn passes(b: &Body, t: &BodyTest, v: i64) -> bool {
    let mut a = t.field.read(b);
    if let Some(m) = t.bits {
        a &= m;
    }
    match t.cmp {
        BodyCmp::AtLeast => a >= v,
        BodyCmp::Below => a < v,
        BodyCmp::Equals => a == v,
        BodyCmp::NotEquals => a != v,
        BodyCmp::Within(d) => (a - v).abs() < d,
    }
}

/// Feature `bodies.set_where`: each live body of the kind, in its slot
/// order, tested and, when it passes every test, written; its values read
/// as that body comes, so an earlier write is seen by a later test.
fn write_where(spec: &Spec, w: &mut World, s: &Scene, by: By, sw: &SetWhere) {
    for i in crate::objects::of_kind(spec, w, sw.kind) {
        let ok = sw
            .tests
            .iter()
            .all(|t| passes(&w.bodies[i], t, value(w, s, by, &t.value)));
        if !ok {
            continue;
        }
        let v = value(w, s, by, &sw.value);
        let v = combine(sw.op, sw.field.read(&w.bodies[i]), v);
        sw.field.write(&mut w.bodies[i], v);
    }
}

/// Feature `bodies.set_where` from a transition as it is taken: its values
/// read the body whose machine it is (`caller`, the actor at 0) and the
/// body its reach reached (`other`, at 1); a game's machine reads neither.
pub fn set_where(spec: &Spec, w: &mut World, by: By, sw: &SetWhere) {
    let s = Scene {
        name: String::new(),
        when: None,
        counters: Vec::new(),
        then: None,
        actors: vec![Actor::Caller, Actor::Other],
        steps: Vec::new(),
        pcs: Vec::new(),
        enter: Vec::new(),
    };
    write_where(spec, w, &s, by, sw);
}

/// Feature `test.any_body`, a counter's `count_of`: how many live bodies
/// pass every test, whose values read counters and numbers.
pub fn count_of(w: &World, any: &Bodies) -> i64 {
    let none = Scene {
        name: String::new(),
        when: None,
        counters: Vec::new(),
        then: None,
        actors: Vec::new(),
        steps: Vec::new(),
        pcs: Vec::new(),
        enter: Vec::new(),
    };
    count(w, &none, By::default(), any) as i64
}

/// Where scene `root` is when the original is at the wait whose
/// instruction is at `pc` with `left` frames of it to go (feature
/// `mapping.scenes`): the wait step of that address in the scene, or in
/// the first scene it calls that has one, with the calls that lead there.
/// A wait of a fixed length has held its frames less `left`. None when no
/// wait cites the address.
pub fn place(spec: &Spec, root: usize, pc: u32, left: u32) -> Option<SceneRun> {
    fn find(spec: &Spec, at: usize, pc: u32, depth: u32) -> Option<(Vec<(u32, u32)>, u32)> {
        let s = spec.scenes.get(at)?;
        let here = s
            .steps
            .iter()
            .enumerate()
            .position(|(j, st)| matches!(st.does, Does::Wait(_)) && s.pcs.get(j) == Some(&pc));
        if let Some(j) = here {
            return Some((Vec::new(), j as u32));
        }
        if depth == 0 {
            return None;
        }
        for (j, st) in s.steps.iter().enumerate() {
            let Does::Call(call) = &st.does else { continue };
            let targets: Vec<usize> = match call {
                Call::Scene(t) => vec![*t],
                Call::By(_, cases) => cases.iter().map(|c| c.1).collect(),
            };
            for t in targets {
                if let Some((mut calls, step)) = find(spec, t, pc, depth - 1) {
                    calls.insert(0, (t as u32, j as u32 + 1));
                    return Some((calls, step));
                }
            }
        }
        None
    }
    let (calls, step) = find(spec, root, pc, 8)?;
    let at = calls.last().map_or(root, |c| c.0 as usize);
    let wait = match &spec.scenes[at].steps[step as usize].does {
        Does::Wait(Wait {
            frames: Some(Value::Const(n)),
            ..
        }) => u32::try_from((*n).max(0)).unwrap_or(0).saturating_sub(left),
        _ => 0,
    };
    Some(SceneRun {
        phase: 1,
        step,
        wait,
        calls,
    })
}

/// Where scene `root` is entered at a start with no resume address
/// (feature `scene.enter`): at the step of the first of its `enter` ways
/// whose tests all hold, its wait not yet counted and inside no call. None
/// when no way holds.
pub fn entered(spec: &Spec, w: &World, root: usize) -> Option<SceneRun> {
    let s = spec.scenes.get(root)?;
    let e = s
        .enter
        .iter()
        .find(|e| e.when.iter().all(|t| test(w, s, By::default(), t)))?;
    Some(SceneRun {
        phase: 1,
        step: e.step as u32,
        wait: 0,
        calls: Vec::new(),
    })
}

/// Puts each counter a scene's counter tests read where they all hold,
/// for a scene played alone: the least number from 0 to 65535 within the
/// counter's bounds that passes every test of it. A counter no such number
/// fits is left as it is.
fn make_hold(spec: &Spec, w: &mut World, s: &Scene) {
    for t in &s.counters {
        let Value::Counter(c) = t.on else { continue };
        let (Some(k), Some(&old)) = (spec.counters.get(c), w.counters.get(c)) else {
            continue;
        };
        let of_c: Vec<&Test> = s
            .counters
            .iter()
            .filter(|t| t.on == Value::Counter(c))
            .collect();
        if of_c.iter().all(|t| test(w, s, By::default(), t)) {
            continue;
        }
        let lo = k.min.unwrap_or(0).max(0);
        let hi = k.max.unwrap_or(0xFFFF).min(0xFFFF);
        w.counters[c] = old;
        for v in lo..=hi {
            w.counters[c] = v;
            if of_c.iter().all(|t| test(w, s, By::default(), t)) {
                break;
            }
            w.counters[c] = old;
        }
    }
}

/// Plays scene `i` alone from `w`, for `gp scene check`: the scene's
/// machine is put in its state, each counter its tests read is put where
/// they hold ([`make_hold`]), and the world is stepped with no input
/// until the scene has run its last step or `limit` frames have passed.
/// Gives, for each step, the frame it first ran on, counted from 0 for the
/// scene's first frame: a set on the frame it wrote, a wait on the frame
/// it was reached. A step never reached is None, as is every step of a
/// callable scene. Frames spent inside a call count for the caller's
/// later steps only.
pub fn timeline(spec: &Spec, w: &mut World, i: usize, limit: u32) -> Vec<Option<u32>> {
    let s = &spec.scenes[i];
    let mut out = vec![None; s.steps.len()];
    if s.callable() {
        return out;
    }
    if let Some((machine, state)) = s.when
        && let Some(m) = w.machines.get_mut(machine)
    {
        m.state = state;
        m.time = 0;
    }
    make_hold(spec, w, s);
    if w.scenes.len() != spec.scenes.len() {
        w.scenes.resize(spec.scenes.len(), SceneRun::default());
    }
    w.scenes[i] = SceneRun::default();
    let mut from = 0usize;
    for frame in 0..limit {
        crate::systems::step(spec, w, 0);
        let run = w.scenes[i].clone();
        if run.phase == 0 {
            continue;
        }
        // The caller's own step: the step a call goes on from, less one,
        // while it is inside the call.
        let (step, inside) = match run.calls.first() {
            Some(c) => (c.1.saturating_sub(1) as usize, true),
            None => (run.step as usize, false),
        };
        // The steps that ran this frame: up to the step it is at, and that
        // one too when it is a wait that held (its count went up), a call
        // it is inside, or the scene ran to its end. A step it moved to as
        // a wait ended runs on the next frame.
        let end = if run.phase == 2 {
            s.steps.len()
        } else if inside || run.wait > 0 {
            step + 1
        } else {
            step
        };
        for slot in out.iter_mut().take(end).skip(from.min(end)) {
            slot.get_or_insert(frame);
        }
        from = step;
        if run.phase == 2 {
            break;
        }
    }
    out
}
