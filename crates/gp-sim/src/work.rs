//! The order of a frame's work, the calls it puts off and its requests to
//! a sound board (gp_model::work, docs/model.md):
//!
//! - Feature `frame.order`: the order the `scenes` system steps its scenes
//!   and the `rules` system, and an event, takes its game machines
//!   ([`Work::scene_order`], [`Work::rule_order`]).
//! - Feature `timer.list`: lists of entries, each idle or the frames left
//!   before a scene is called. [`schedule`] takes a list's first idle
//!   entry, [`clear`] empties a list, and the `timers` system
//!   ([`timers`]) counts every busy entry down in the rule states its
//!   list names and calls each scene whose count reaches 0.
//! - Feature `sound.requests`: [`ask`] puts a request byte in a bounded
//!   queue, unless a rule state drops it; [`send`], as each frame starts,
//!   writes up to one byte a latch and turns the turn bit over; [`write`]
//!   writes a latch straight. The frame's writes are [`requests`].
//!
//! A spec without them keeps empty lists here and runs as before.

use crate::scenes::Value;
use crate::spec::{EventKind, Spec};
use crate::systems::Frame;
use crate::world::World;

/// What these features add to a spec. Empty for a model with none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Work {
    /// Feature `frame.order`: every scene's index, in the order the
    /// `scenes` system steps them. Empty: index order.
    pub scene_order: Vec<usize>,
    /// Feature `frame.order`: every game machine's index, in the order the
    /// `rules` system and an event take them. Empty: index order.
    pub rule_order: Vec<usize>,
    /// Feature `timer.list`, in name order.
    pub timers: Vec<TimerList>,
    /// Feature `sound.requests`.
    pub sound: Option<SoundBoard>,
}

/// One timer list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimerList {
    pub name: String,
    pub entries: usize,
    /// (game machine, state): the list counts while one of them is
    /// current. Empty: always.
    pub counts_in: Vec<(usize, usize)>,
}

/// A rule action's delay or request: a number, or a counter's value plus
/// a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Amount {
    Number(i64),
    Counter(usize, i64),
}

impl Amount {
    #[must_use]
    pub fn value(self, w: &World) -> i64 {
        match self {
            Self::Number(n) => n,
            Self::Counter(c, plus) => w.counters.get(c).copied().unwrap_or(0).wrapping_add(plus),
        }
    }
}

/// The game's sound board as the model asks it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SoundBoard {
    /// The latches a frame's bytes go to, in order.
    pub latches: Vec<u8>,
    /// The turn latch, its bit, and the counter that keeps the turn byte
    /// (none: the world keeps it).
    pub turn: Option<(u8, u8, Option<usize>)>,
    /// The queue's bound.
    pub queue: usize,
    /// (game machine, state) while which a request is dropped, unless it
    /// is one of `keep`.
    pub drop_while: Vec<(usize, usize)>,
    pub keep: Vec<Value>,
    /// The requests each event asks for.
    pub on: Vec<(EventKind, Vec<Value>)>,
}

/// What these features keep from frame to frame, in the canonical state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WorkState {
    /// Each timer list's entries: frames left and the scene's index plus
    /// 1, or 0 for an idle entry.
    pub timers: Vec<Vec<[u32; 2]>>,
    /// The sound requests not yet sent, the first first.
    pub queue: Vec<u8>,
    /// The turn byte, when no counter keeps it.
    pub turn: u8,
    /// This frame's latch writes, in order: (latch, byte).
    pub sent: Vec<(u8, u8)>,
}

impl WorkState {
    /// At power-on: every timer list's entries idle, the queue empty.
    #[must_use]
    pub fn power_on(spec: &Spec) -> Self {
        Self {
            timers: spec
                .work
                .timers
                .iter()
                .map(|t| vec![[0, 0]; t.entries])
                .collect(),
            ..Self::default()
        }
    }
}

/// `0..n` in the order given, or in index order when none is.
#[must_use]
pub fn order(given: &[usize], n: usize) -> Vec<usize> {
    if given.len() == n {
        given.to_vec()
    } else {
        (0..n).collect()
    }
}

fn current(w: &World, states: &[(usize, usize)]) -> bool {
    states
        .iter()
        .any(|(m, s)| w.machines.get(*m).is_some_and(|ms| ms.state == *s))
}

/// Puts a call of scene `scene` off by `delay` frames in list `list`'s
/// first idle entry; with none idle the call isn't made. A delay below 1
/// is 1: the next count calls it.
pub fn schedule(spec: &Spec, w: &mut World, list: usize, scene: usize, delay: i64) {
    let Some(t) = spec.work.timers.get(list) else {
        return;
    };
    if w.work.timers.len() != spec.work.timers.len() {
        w.work.timers = WorkState::power_on(spec).timers;
    }
    let entries = &mut w.work.timers[list];
    entries.resize(t.entries, [0, 0]);
    if let Some(e) = entries.iter_mut().find(|e| e[1] == 0) {
        *e = [
            u32::try_from(delay.max(1)).unwrap_or(u32::MAX),
            scene as u32 + 1,
        ];
    }
}

/// Empties every entry of list `list`.
pub fn clear(w: &mut World, list: usize) {
    if let Some(entries) = w.work.timers.get_mut(list) {
        entries.fill([0, 0]);
    }
}

/// The `timers` system: each list that counts in a current rule state (or
/// in every state) takes a frame off each busy entry; then the entries
/// that reached 0 are emptied and their scenes run at once, list by list
/// and entry by entry. A call put off by one of those scenes is counted
/// from the next frame.
pub fn timers(spec: &Spec, w: &mut World, f: &mut Frame) {
    let mut due = Vec::new();
    for (l, t) in spec.work.timers.iter().enumerate() {
        if !t.counts_in.is_empty() && !current(w, &t.counts_in) {
            continue;
        }
        let Some(entries) = w.work.timers.get_mut(l) else {
            continue;
        };
        for e in entries.iter_mut().filter(|e| e[1] != 0) {
            e[0] = e[0].saturating_sub(1);
            if e[0] == 0 {
                due.push(e[1] as usize - 1);
                *e = [0, 0];
            }
        }
    }
    for scene in due {
        crate::scenes::run_now(spec, w, f, scene);
    }
}

/// Puts the request `byte` in the sound queue: dropped while a
/// `drop_while` state is current and it is none of `keep`, and lost when
/// the queue is full.
pub fn ask(spec: &Spec, w: &mut World, byte: i64) {
    let Some(b) = &spec.work.sound else { return };
    let byte = (byte & 0xff) as u8;
    if current(w, &b.drop_while)
        && !b
            .keep
            .iter()
            .any(|k| (crate::scenes::eval(w, k) & 0xff) as u8 == byte)
    {
        return;
    }
    if w.work.queue.len() < b.queue {
        w.work.queue.push(byte);
    }
}

/// Writes `byte` to each of `latches` now, past the queue.
pub fn write(spec: &Spec, w: &mut World, latches: &[u8], byte: i64) {
    if spec.work.sound.is_none() {
        return;
    }
    for l in latches {
        w.work.sent.push((*l, (byte & 0xff) as u8));
    }
}

/// The requests event `kind` asks for, in order.
pub fn on_event(spec: &Spec, w: &mut World, kind: EventKind) {
    let Some(b) = &spec.work.sound else { return };
    for (_, asks) in b.on.iter().filter(|(e, _)| *e == kind) {
        for v in asks {
            let byte = crate::scenes::eval(w, v);
            ask(spec, w, byte);
        }
    }
}

/// As a frame starts, before any system: last frame's writes are
/// forgotten, and with requests waiting, the first of them go to the
/// latches in order (0 to a latch with none left), then the turn byte,
/// its bit turned over.
pub fn send(spec: &Spec, w: &mut World) {
    let Some(b) = &spec.work.sound else { return };
    w.work.sent.clear();
    if w.work.queue.is_empty() {
        return;
    }
    let n = b.latches.len().min(w.work.queue.len());
    for (i, l) in b.latches.iter().enumerate() {
        let byte = if i < n { w.work.queue[i] } else { 0 };
        w.work.sent.push((*l, byte));
    }
    w.work.queue.drain(..n);
    if let Some((latch, bit, counter)) = b.turn {
        let now = match counter {
            Some(c) => (w.counters.get(c).copied().unwrap_or(0) & 0xff) as u8,
            None => w.work.turn,
        } ^ bit;
        match counter {
            Some(c) => {
                if let Some(v) = w.counters.get_mut(c) {
                    *v = i64::from(now);
                }
            }
            None => w.work.turn = now,
        }
        w.work.sent.push((latch, now));
    }
}

/// The latch writes the model made on the frame that led to `w`: each the
/// latch and the byte, in order (feature `sound.requests`).
#[must_use]
pub fn requests(w: &World) -> Vec<(u8, u8)> {
    w.work.sent.clone()
}
