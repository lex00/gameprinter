//! An object table worked in slot order (docs/model.md, "An object table
//! in slot order"; `gp_model::objects`): the parts of a spec a game needs
//! when it keeps its moving things in numbered slots and works them slot
//! by slot. The `entity_states` system runs them
//! ([`crate::systems::entity_states`]): it takes the bodies in
//! [`body_order`], and for each moves it ([`byte_move`]) and tests its
//! transitions, a [`Reach`], a [`Past`] and a frame count read from a
//! field ([`AfterField`]) among them. A transition taken makes a body in
//! the first free slot ([`spawn`]) and runs its scene with the body bound
//! (feature `scene.caller_actor`, [`crate::scenes::run_by`]).
//!
//! A spec that uses none of these runs exactly as before: [`body_order`]
//! is body order, and nothing else here is reached.

use crate::fx::Fx;
use crate::scenes::Field;
use crate::spec::Spec;
use crate::systems::Frame;
use crate::world::{Body, World};

/// What an entity kind has of the object table (on [`crate::spec::Kind`]).
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Parts {
    /// Feature `bodies.slot_order`.
    pub order: Option<Order>,
    /// Feature `move.byte_wrap`.
    pub byte_move: Option<ByteMove>,
    /// Some part of the model reads or writes its bodies' words, with a
    /// hook or without one (`gp_model::words`). Nothing in the simulation
    /// reads this: it says only that the state by model path lists them.
    pub words: bool,
}

/// Without `words`: a spec's digest is of its debug form
/// ([`crate::save::spec_digest`]), and one that plays the same keeps its
/// digest, and with it its saves and its built module.
impl std::fmt::Debug for Parts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Parts")
            .field("order", &self.order)
            .field("byte_move", &self.byte_move)
            .finish()
    }
}

/// Feature `bodies.slot_order`: bodies taken by the slot number `field`
/// holds, lowest first, a body whose number is `empty` after the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order {
    pub field: Field,
    pub empty: i64,
}

/// Feature `move.byte_wrap`: an 8.8 speed (256 a pixel), plus `add`,
/// times `percent` over 100, by facing; x a byte, its fraction in
/// `fraction`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteMove {
    pub speed: Speed,
    pub add: i64,
    pub fraction: Field,
    pub percent: i64,
}

/// Where a [`ByteMove`]'s speed comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speed {
    /// A counter, by index.
    Counter(usize),
    Field(Field),
    Value(i64),
}

/// What a transition has of the object table (on
/// [`crate::spec::Transition`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Trigger {
    /// Feature `contact.reach`.
    pub reach: Option<Reach>,
    /// Feature `transition.past_bound`.
    pub past: Option<Past>,
    /// Feature `machine.after_from_word`: the frames from a field.
    pub after: Option<AfterField>,
    /// Feature `machine.after_from_word`: taken only while this field is
    /// above 0, and taking it lowers the field by one.
    pub count_down: Option<Field>,
    /// Feature `spawn.first_free_slot`.
    pub spawn: Option<Spawn>,
    /// Feature `bodies.set_where`: writes made as the transition is taken,
    /// before its actions, in an entity's machine or a game's.
    pub set_where: Vec<crate::scenes::SetWhere>,
}

/// Feature `contact.reach`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reach {
    /// The kind reached, by index.
    pub other: usize,
    /// `[across, down]`: both distances below these.
    pub within: Option<[i64; 2]>,
    /// `(below, plus)`: `(other x + plus - x) mod 256 < below`.
    pub ahead: Option<(i64, i64)>,
    /// Only an other in one of these states of its machine.
    pub states: Vec<usize>,
    /// Only an other whose fields equal the body's, under the masks.
    pub same: Vec<(Field, i64)>,
    pub remove: bool,
    /// The other's machine goes to this state.
    pub other_to: Option<usize>,
}

/// Feature `transition.past_bound`: the bound going right and going left,
/// each a table's column by row, the row from a field, a margin from one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Past {
    pub right: Option<Vec<i64>>,
    pub left: Option<Vec<i64>>,
    pub row: Field,
    pub margin: Option<Field>,
}

/// Feature `machine.after_from_word`: the frames are this field, of the
/// body or, with `of`, of the body of that kind whose slot number is the
/// body's `by` field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AfterField {
    pub field: Field,
    pub of: Option<(usize, Field)>,
}

/// Feature `spawn.first_free_slot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spawn {
    pub kind: usize,
    pub slots: u32,
    pub field: Field,
    pub at: [i64; 2],
}

/// A body's place in its kind's slot order: its slot number, an empty one
/// after every other.
fn key(o: &Order, b: &Body) -> (bool, i64) {
    let v = o.field.read(b);
    (v == o.empty, v)
}

/// The bodies' indices in the order the object table works them: body
/// order, but the places of the bodies of each kind with a `slot_order`
/// are taken by them in their slot order (the same slot, in body order).
pub fn body_order(spec: &Spec, w: &World) -> Vec<usize> {
    let mut order: Vec<usize> = (0..w.bodies.len()).collect();
    // The kinds the bodies are, each once: indexing notes only those
    // (crate::reads), as the systems' own reads of the bodies do.
    let mut kinds: Vec<usize> = w.bodies.iter().map(|b| b.kind).collect();
    kinds.sort_unstable();
    kinds.dedup();
    for k in kinds {
        let Some(o) = spec.kinds.get(k).and_then(|x| x.objects.order) else {
            continue;
        };
        let places: Vec<usize> = (0..w.bodies.len())
            .filter(|i| w.bodies[*i].kind == k)
            .collect();
        let mut sorted = places.clone();
        sorted.sort_by_key(|i| key(&o, &w.bodies[*i]));
        for (at, i) in places.into_iter().zip(sorted) {
            order[at] = i;
        }
    }
    order
}

/// The active bodies of kind `k`, in its slot order.
pub fn of_kind(spec: &Spec, w: &World, k: usize) -> Vec<usize> {
    let mut found: Vec<usize> = (0..w.bodies.len())
        .filter(|i| w.bodies[*i].kind == k && w.bodies[*i].active())
        .collect();
    if let Some(o) = spec.kinds.get(k).and_then(|x| x.objects.order.as_ref()) {
        found.sort_by_key(|i| key(o, &w.bodies[*i]));
    }
    found
}

/// Feature `move.byte_wrap`: body `i` moves across by its kind's byte move.
pub fn byte_move(spec: &Spec, w: &mut World, i: usize) {
    let Some(m) = spec.kind(&w.bodies[i]).objects.byte_move else {
        return;
    };
    let b = &w.bodies[i];
    let speed = match m.speed {
        Speed::Counter(c) => w.counters.get(c).copied().unwrap_or(0),
        Speed::Field(f) => f.read(b),
        Speed::Value(v) => v,
    };
    let size = (speed + m.add).wrapping_mul(m.percent) / 100;
    let step = if b.facing_left { -size } else { size };
    let at = (b.x.floor().rem_euclid(256) << 8) | (m.fraction.read(b) & 0xFF);
    let to = (at + step).rem_euclid(256 << 8);
    let b = &mut w.bodies[i];
    b.x = Fx::from_int(to >> 8);
    m.fraction.put(b, to & 0xFF);
}

/// Feature `contact.reach`: the first body of the other kind, in its slot
/// order, that body `i` reaches.
pub fn reached(spec: &Spec, w: &World, i: usize, r: &Reach) -> Option<usize> {
    let me = &w.bodies[i];
    let (x, y) = (me.x.floor(), me.y.floor());
    of_kind(spec, w, r.other).into_iter().find(|&j| {
        let o = &w.bodies[j];
        if j == i {
            return false;
        }
        let near = match (r.within, r.ahead) {
            (Some([a, d]), _) => (o.x.floor() - x).abs() < a && (o.y.floor() - y).abs() < d,
            (None, Some((below, plus))) => (o.x.floor() + plus - x).rem_euclid(256) < below,
            (None, None) => false,
        };
        near && (r.states.is_empty() || r.states.contains(&o.state))
            && r.same
                .iter()
                .all(|(f, mask)| f.read(o) & mask == f.read(me) & mask)
    })
}

/// Feature `transition.past_bound`: whether body `b` is past its bound.
pub fn past(b: &Body, p: &Past) -> bool {
    let row = usize::try_from(p.row.read(b)).ok();
    let margin = p.margin.map_or(0, |f| f.read(b));
    let bound = |c: &Option<Vec<i64>>| c.as_ref().and_then(|c| row.and_then(|r| c.get(r)).copied());
    let x = b.x.floor();
    if b.facing_left {
        bound(&p.left).is_some_and(|l| x < l - margin)
    } else {
        bound(&p.right).is_some_and(|r| x > r + margin)
    }
}

/// Feature `machine.after_from_word`: the frames body `i`'s transition
/// waits, from its field or its related body's; 0 with no related body.
pub fn after(spec: &Spec, w: &World, i: usize, a: &AfterField) -> u32 {
    let b = &w.bodies[i];
    let from = match a.of {
        None => Some(b),
        Some((k, by)) => {
            let want = by.read(b);
            let order = spec.kinds.get(k).and_then(|x| x.objects.order);
            order.and_then(|o| {
                of_kind(spec, w, k)
                    .into_iter()
                    .map(|j| &w.bodies[j])
                    .find(|r| o.field.read(r) == want)
            })
        }
    };
    from.map_or(0, |r| {
        u32::try_from(a.field.read(r).max(0)).unwrap_or(u32::MAX)
    })
}

/// Feature `spawn.first_free_slot`: a body made from body `maker` in the
/// first slot no live body holds, its index; none with every slot held. A
/// removed body of the kind that held the slot and is still in the world's
/// list gives the new one its words.
pub fn spawn(spec: &Spec, w: &mut World, f: &mut Frame, maker: usize, s: &Spawn) -> Option<usize> {
    let held: Vec<i64> = w
        .bodies
        .iter()
        .filter(|b| b.kind == s.kind && b.alive)
        .map(|b| s.field.read(b))
        .collect();
    let n = (1..=i64::from(s.slots)).find(|n| !held.contains(n))?;
    let m = *w.bodies.get(maker)?;
    let dx = if m.facing_left { -s.at[0] } else { s.at[0] };
    let x = m.x.add(Fx::from_int(dx));
    let y = m.y.add(Fx::from_int(s.at[1]));
    let mut nb = crate::systems::new_body(spec, w, s.kind, x, y, m.facing_left);
    if let Some(old) = w
        .bodies
        .iter()
        .rev()
        .find(|b| b.kind == s.kind && !b.alive && s.field.read(b) == n)
    {
        nb.ext = old.ext;
    }
    s.field.put(&mut nb, n);
    w.bodies.push(nb);
    f.out.push(false);
    f.fresh_bodies.push(true);
    Some(w.bodies.len() - 1)
}
