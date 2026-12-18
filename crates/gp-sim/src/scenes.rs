//! The scene player (feature `scene`, docs/scripted-scenes.md): one
//! system, `scenes`, that plays every scripted scene of a spec. A scene
//! is a list of steps, each a write of one field of one actor or a wait,
//! and it plays while its game machine is in its state.
//!
//! - Start: on the first frame the system runs with the machine in the
//!   scene's state, its actors appear as bodies of their own kinds (a copy
//!   of each actor's entity, [`Scene::actors`]) and the scene is at its
//!   first step.
//! - Each frame: from the step it is at, the scene runs steps in order
//!   until it meets a wait that hasn't ended. A wait is tested first; one
//!   that holds runs its `each` writes and counts the frame. A wait of `n`
//!   frames holds on `n` frames, from the frame it is reached. The step
//!   after a wait runs on the frame after the one the wait ends on, or on
//!   that frame with `same_frame`.
//! - End: after the last step the scene fires its `then` event, once. Its
//!   actors stay while the state holds, and go when it is left.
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
    /// The game machine and its state the scene plays in.
    pub machine: usize,
    pub state: usize,
    /// The event fired after the last step.
    pub then: Option<EventKind>,
    /// Each actor's kind, by index into [`Spec::kinds`]: a kind of the
    /// actor's own, so a body of it is that actor and no other.
    pub actors: Vec<usize>,
    pub steps: Vec<Step>,
}

/// A step: a write or a wait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    Set(Set),
    Wait(Wait),
}

/// A write of one field of one actor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Set {
    /// The actor, by index into [`Scene::actors`].
    pub actor: usize,
    pub field: Field,
    pub value: Value,
    /// The value is added to the field instead of put in it.
    pub add: bool,
}

/// A wait: so many frames, or until a test holds, with writes made on
/// each frame it holds.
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmp {
    AtLeast,
    Below,
    Equals,
}

/// A value a step reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// A number: a byte of the ROM's code read by the compiler, or a
    /// number the model gives.
    Const(i64),
    /// An actor's field as it is when the step runs.
    Actor(usize, Field),
    /// A counter, by index.
    Counter(usize),
    /// A row of a table's column, the row from a value. A row past the
    /// column reads 0.
    Table(Vec<i64>, Box<Value>),
}

/// The fields a step writes, as `gp_model::scene::FIELDS` names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
}

impl Field {
    /// The field of this name: `x`, `y`, `vx`, `vy`, `facing`, `shown` or
    /// `word0` to `word3`.
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "x" => Self::X,
            "y" => Self::Y,
            "vx" => Self::Vx,
            "vy" => Self::Vy,
            "facing" => Self::Facing,
            "shown" => Self::Shown,
            "word0" => Self::Word(0),
            "word1" => Self::Word(1),
            "word2" => Self::Word(2),
            "word3" => Self::Word(3),
            _ => return None,
        })
    }

    fn read(self, b: &Body) -> i64 {
        match self {
            Self::X => b.x.floor(),
            Self::Y => b.y.floor(),
            Self::Vx => b.vx.floor(),
            Self::Vy => b.vy.floor(),
            Self::Facing => i64::from(b.facing_left),
            Self::Shown => i64::from(!b.waiting),
            Self::Word(i) => b.ext[i],
        }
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
        }
    }
}

/// A scene's place as the world runs it: in the canonical state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SceneRun {
    /// 0 not playing, 1 playing, 2 played to its end while its state holds.
    pub phase: u8,
    /// The step it is at.
    pub step: u32,
    /// The frames the wait it is at has held.
    pub wait: u32,
}

impl Spec {
    /// Whether bodies of `kind` are a scene's actors: no spawn by the view
    /// and no despawn moves them.
    pub fn scene_actor(&self, kind: usize) -> bool {
        self.scenes.iter().any(|s| s.actors.contains(&kind))
    }
}

/// The `scenes` system: each scene starts, steps or ends.
pub fn scenes(spec: &Spec, w: &mut World, f: &mut Frame) {
    if spec.scenes.is_empty() {
        return;
    }
    if w.scenes.len() != spec.scenes.len() {
        w.scenes.resize(spec.scenes.len(), SceneRun::default());
    }
    for i in 0..spec.scenes.len() {
        let s = &spec.scenes[i];
        let holds = w
            .machines
            .get(s.machine)
            .is_some_and(|m| m.state == s.state);
        if !holds {
            if w.scenes[i].phase != 0 {
                for &k in &s.actors {
                    for b in w.bodies.iter_mut().filter(|b| b.kind == k) {
                        b.alive = false;
                    }
                }
                w.scenes[i] = SceneRun::default();
            }
            continue;
        }
        if w.scenes[i].phase == 0 {
            w.scenes[i] = SceneRun {
                phase: 1,
                step: 0,
                wait: 0,
            };
        }
        // Each actor has its body: made at the start, and again after a
        // level start took the bodies away.
        for &k in &s.actors {
            if !w.bodies.iter().any(|b| b.kind == k && b.alive) {
                let nb = crate::systems::new_body(spec, w, k, Fx::ZERO, Fx::ZERO, false);
                w.bodies.push(nb);
                f.out.push(false);
                f.fresh_bodies.push(true);
            }
        }
        if w.scenes[i].phase == 1 {
            play(spec, w, f, i);
        }
    }
}

/// Runs scene `i`'s steps for this frame.
fn play(spec: &Spec, w: &mut World, f: &mut Frame, i: usize) {
    let s = &spec.scenes[i];
    loop {
        let run = w.scenes[i];
        let Some(step) = s.steps.get(run.step as usize) else {
            w.scenes[i].phase = 2;
            if let Some(e) = s.then {
                crate::systems::emit(spec, w, f, e, None);
            }
            return;
        };
        match step {
            Step::Set(set) => {
                apply(w, s, set);
                w.scenes[i].step += 1;
            }
            Step::Wait(wt) => {
                let ended = match (&wt.frames, &wt.until) {
                    (Some(n), _) => i64::from(run.wait) >= value(w, s, n),
                    (None, Some(t)) => test(w, s, t),
                    (None, None) => true,
                };
                if ended {
                    w.scenes[i].step += 1;
                    w.scenes[i].wait = 0;
                    if wt.same_frame {
                        continue;
                    }
                    return;
                }
                for e in &wt.each {
                    apply(w, s, e);
                }
                w.scenes[i].wait = run.wait.saturating_add(1);
                return;
            }
        }
    }
}

fn body(w: &World, s: &Scene, actor: usize) -> Option<usize> {
    let k = *s.actors.get(actor)?;
    w.bodies.iter().position(|b| b.kind == k && b.alive)
}

fn apply(w: &mut World, s: &Scene, set: &Set) {
    let v = value(w, s, &set.value);
    let Some(b) = body(w, s, set.actor) else {
        return;
    };
    let v = if set.add {
        set.field.read(&w.bodies[b]).wrapping_add(v)
    } else {
        v
    };
    set.field.write(&mut w.bodies[b], v);
}

fn value(w: &World, s: &Scene, v: &Value) -> i64 {
    match v {
        Value::Const(n) => *n,
        Value::Actor(a, field) => body(w, s, *a).map_or(0, |b| field.read(&w.bodies[b])),
        Value::Counter(c) => w.counters.get(*c).copied().unwrap_or(0),
        Value::Table(column, row) => usize::try_from(value(w, s, row))
            .ok()
            .and_then(|r| column.get(r))
            .copied()
            .unwrap_or(0),
    }
}

fn test(w: &World, s: &Scene, t: &Test) -> bool {
    let (a, b) = (value(w, s, &t.on), value(w, s, &t.value));
    match t.cmp {
        Cmp::AtLeast => a >= b,
        Cmp::Below => a < b,
        Cmp::Equals => a == b,
    }
}

/// Plays scene `i` alone from `w`, for `gp scene check`: the scene's
/// machine is put in its state, and the world is stepped with no input
/// until the scene has run its last step or `limit` frames have passed.
/// Gives, for each step, the frame it first ran on, counted from 0 for the
/// scene's first frame: a set on the frame it wrote, a wait on the frame
/// it was reached. A step never reached is None.
pub fn timeline(spec: &Spec, w: &mut World, i: usize, limit: u32) -> Vec<Option<u32>> {
    let s = &spec.scenes[i];
    let mut out = vec![None; s.steps.len()];
    if let Some(m) = w.machines.get_mut(s.machine) {
        m.state = s.state;
        m.time = 0;
    }
    if w.scenes.len() != spec.scenes.len() {
        w.scenes.resize(spec.scenes.len(), SceneRun::default());
    }
    w.scenes[i] = SceneRun::default();
    for frame in 0..limit {
        let from = w.scenes[i].step as usize;
        crate::systems::step(spec, w, 0);
        let run = w.scenes[i];
        if run.phase == 0 {
            continue;
        }
        // The steps that ran this frame: up to the step it is at, and that
        // one too when it is a wait that held (its count went up) or the
        // scene ran to its end. A step it moved to as a wait ended runs on
        // the next frame.
        let end = if run.phase == 2 {
            s.steps.len()
        } else if run.wait > 0 {
            run.step as usize + 1
        } else {
            run.step as usize
        };
        for slot in out.iter_mut().take(end).skip(from) {
            slot.get_or_insert(frame);
        }
        if run.phase == 2 {
            break;
        }
    }
    out
}
