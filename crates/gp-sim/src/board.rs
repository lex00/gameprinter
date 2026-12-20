//! What an arcade board's picture plays, and the little the simulation
//! keeps for it: the clocks a sprite's clips go by, the blocks of sprite
//! entries bodies hold, and the step each colour cycle is at. None of it
//! changes how the game plays; it is kept in the world so a picture is
//! still made from one frame's state alone, and a start in the middle
//! loads it (docs/formats/board-art.md).

use crate::spec::{Guard, Spec};
use crate::world::{Body, World};

/// The board's play of a whole model, compiled from its `board_sprite`
/// tables and its `present.board`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Board {
    /// By the spec's kind index; empty for a model with no board sprite.
    pub kinds: Vec<KindBoard>,
    /// `present.board.entry_pools`, in name order.
    pub pools: Vec<Pool>,
    /// By the spec's level index: its cycles that are played.
    pub cycles: Vec<Vec<Cycle>>,
    /// `present.board.groups`.
    pub groups: Vec<Group>,
    /// `present.board.screen_by`.
    pub screen_by: Option<ScreenBy>,
}

/// One kind's clips and what its extra sprites play.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KindBoard {
    /// Its sprite's own picture and flags bytes, when the board plays
    /// (feature `sprite.board.values`). None: read from the model.
    pub picture: Option<Source>,
    pub flags: Option<Source>,
    pub clips: Vec<Clip>,
    /// As the model's `board_sprite.extra` lists them.
    pub extras: Vec<Extra>,
}

/// A byte of the game's state the picture reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteOf {
    /// A byte of the drawn body's `ext` word: (word, byte).
    Own(usize, u32),
    /// A byte of a word of the first live body of a kind (feature
    /// `sprite.board.from_entity`): (kind, word, byte). 0 with none.
    Body(usize, usize, u32),
    /// A byte of a counter's value (feature `sprite.board.from_counter`):
    /// (counter, byte).
    Counter(usize, u32),
}

fn byte_of(b: &Body, word: usize, byte: u32) -> u8 {
    b.ext
        .get(word)
        .map_or(0, |v| ((*v >> (8 * byte.min(7))) & 0xff) as u8)
}

impl ByteOf {
    #[must_use]
    pub fn read(self, w: &World, b: &Body) -> u8 {
        match self {
            Self::Own(word, k) => byte_of(b, word, k),
            Self::Body(kind, word, k) => w
                .bodies
                .iter()
                .find(|o| o.alive && !o.waiting && o.kind == kind)
                .map_or(0, |o| byte_of(o, word, k)),
            Self::Counter(c, k) => w
                .counters
                .get(c)
                .map_or(0, |v| ((*v >> (8 * k.min(7))) & 0xff) as u8),
        }
    }
}

/// A byte the picture reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    Const(u8),
    Byte(ByteOf),
    /// A column of a table, one value a row, at `row` plus a byte.
    Table {
        column: Vec<u8>,
        row: usize,
        row_from: Option<ByteOf>,
    },
}

impl Source {
    /// Its byte this frame, for body `b` of world `w`.
    #[must_use]
    pub fn read(&self, w: &World, b: &Body) -> u8 {
        match self {
            Self::Const(n) => *n,
            Self::Byte(of) => of.read(w, b),
            Self::Table {
                column,
                row,
                row_from,
            } => {
                let r = row + row_from.map_or(0, |of| usize::from(of.read(w, b)));
                column.get(r).copied().unwrap_or(0)
            }
        }
    }
}

/// An extra sprite's offset on one axis (feature `sprite.board.values`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Offset {
    Fixed(i32),
    From(Source),
}

impl Offset {
    #[must_use]
    pub fn read(&self, w: &World, b: &Body) -> i32 {
        match self {
            Self::Fixed(n) => *n,
            Self::From(s) => i32::from(s.read(w, b)),
        }
    }
}

/// Tests of the game and of one body: all must hold.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Cond {
    /// (game machine, the states it may be in).
    pub rules: Vec<(usize, Vec<usize>)>,
    /// The states the body's own machine may be in; empty for any.
    pub states: Vec<usize>,
    pub bytes: Vec<ByteTest>,
    pub counters: Vec<Guard>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ByteTest {
    pub of: ByteOf,
    /// Some bit of it is set.
    pub mask: Option<u8>,
    /// Every bit of it is clear (feature `sprite.board.when_clear`).
    pub clear: Option<u8>,
    pub at_least: Option<u8>,
    pub below: Option<u8>,
    pub equals: Option<u8>,
}

/// Whether every counter test holds.
#[must_use]
pub fn guards(w: &World, tests: &[Guard]) -> bool {
    tests.iter().all(|g| {
        g.cmp
            .holds(w.counters.get(g.counter).copied().unwrap_or(0), g.value)
    })
}

impl Cond {
    #[must_use]
    pub fn holds(&self, w: &World, b: &Body) -> bool {
        self.rules.iter().all(|(m, states)| {
            w.machines
                .get(*m)
                .is_some_and(|ms| states.contains(&ms.state))
        }) && (self.states.is_empty() || self.states.contains(&b.state))
            && self.bytes.iter().all(|t| {
                let v = t.of.read(w, b);
                t.mask.is_none_or(|m| v & m != 0)
                    && t.clear.is_none_or(|m| v & m == 0)
                    && t.at_least.is_none_or(|n| v >= n)
                    && t.below.is_none_or(|n| v < n)
                    && t.equals.is_none_or(|n| v == n)
            })
            && guards(w, &self.counters)
    }
}

/// Pictures a body's sprite takes in turn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    pub when: Cond,
    pub frames: Vec<Frame>,
    /// The frames each picture lasts.
    pub every: Source,
    /// Counted by the body's place in the list of bodies, not the body.
    pub slot_clock: bool,
    /// The frame it starts on (feature `sprite.board.clips.from_byte`).
    pub first: Option<Source>,
    /// The count that picks the frame, in place of the clock.
    pub count: Option<Source>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub picture: Source,
    pub flags: Option<Source>,
    pub flip: bool,
}

impl KindBoard {
    /// The picture body `i` shows this frame by its clips: the first clip
    /// that holds, at the frame its clock is on. None with no clip.
    #[must_use]
    pub fn frame(&self, w: &World, i: usize) -> Option<&Frame> {
        let b = w.bodies.get(i)?;
        let clip = self.clips.iter().find(|c| c.when.holds(w, b))?;
        let t = match &clip.count {
            Some(c) => u32::from(c.read(w, b)),
            None => {
                let clock = w.board.clocks.get(i).copied().unwrap_or([0; 2]);
                // The clock counts from 1 on the body's first frame.
                clock[usize::from(clip.slot_clock)].saturating_sub(1)
            }
        };
        let every = u32::from(clip.every.read(w, b)).max(1);
        let first = clip.first.as_ref().map_or(0, |f| usize::from(f.read(w, b)));
        clip.frames
            .get((first + (t / every) as usize) % clip.frames.len().max(1))
    }
}

/// What an extra sprite plays, beside its picture and flags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extra {
    /// Its picture byte: 0 draws nothing.
    pub picture: Source,
    pub flags: Option<Source>,
    pub offset: [Offset; 2],
    pub when: Cond,
    pub hidden_states: Vec<usize>,
    pub y: Option<Source>,
    pub offset_facing_left: Option<[Offset; 2]>,
    /// (the states, the offset added in them).
    pub nudge: Vec<(Vec<usize>, [i32; 2])>,
    pub repeat: Option<Repeat>,
    pub anchor: Option<Anchor>,
    /// Its pool, by index in [`Board::pools`].
    pub pool: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repeat {
    pub count: Source,
    pub max: u32,
    pub step: [i32; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anchor {
    pub kind: usize,
    pub index_from: Source,
}

impl Extra {
    /// The body the extra is placed from: its own, or its anchor's.
    #[must_use]
    pub fn placed_from(&self, w: &World, i: usize) -> Option<usize> {
        let Some(a) = &self.anchor else {
            return Some(i);
        };
        let nth = usize::from(a.index_from.read(w, w.bodies.get(i)?));
        w.bodies
            .iter()
            .enumerate()
            .filter(|(_, b)| b.alive && !b.waiting && b.kind == a.kind)
            .nth(nth)
            .map(|(j, _)| j)
    }

    /// How many times the extra of body `i` is drawn this frame: 0 when
    /// its test fails, its state hides it, its picture or its y is 0, or
    /// its anchor is no body.
    #[must_use]
    pub fn count(&self, w: &World, i: usize) -> usize {
        let Some(b) = w.bodies.get(i) else {
            return 0;
        };
        if !self.when.holds(w, b)
            || self.hidden_states.contains(&b.state)
            || self.picture.read(w, b) == 0
            || self.y.as_ref().is_some_and(|y| y.read(w, b) == 0)
            || self.placed_from(w, i).is_none()
        {
            return 0;
        }
        match &self.repeat {
            Some(r) => usize::from(r.count.read(w, b)).min(r.max as usize),
            None => 1,
        }
    }

    /// The extra's offset from the body it is placed from, for body `b`.
    #[must_use]
    pub fn offset(&self, w: &World, b: &Body) -> [i32; 2] {
        let pair = match &self.offset_facing_left {
            Some(left) if b.facing_left => left,
            _ => &self.offset,
        };
        let mut o = [pair[0].read(w, b), pair[1].read(w, b)];
        for (states, by) in &self.nudge {
            if states.contains(&b.state) {
                o = [o[0] + by[0], o[1] + by[1]];
            }
        }
        o
    }
}

/// Blocks of sprite entries: `blocks` of `size` from entry `first`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pool {
    pub first: usize,
    pub size: usize,
    pub blocks: usize,
}

/// A colour cycle that is played.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cycle {
    pub when: Vec<Guard>,
    /// Each step: the frames it waits, the palette RAM address it writes
    /// and the colour byte.
    pub steps: Vec<[u32; 3]>,
}

impl Cycle {
    /// The writes that stand at `state` (step, wait, gone round), oldest
    /// first: (palette RAM address, colour byte).
    pub fn writes(&self, state: [i64; 3]) -> impl Iterator<Item = (u32, u8)> + '_ {
        let n = self.steps.len();
        let at = usize::try_from(state[0]).ok().filter(|s| *s < n);
        let order: Vec<usize> = match at {
            None => Vec::new(),
            Some(s) if state[2] != 0 => (s + 1..n).chain(0..=s).collect(),
            Some(s) => (0..=s).collect(),
        };
        order
            .into_iter()
            .map(move |k| (self.steps[k][1], self.steps[k][2] as u8))
    }
}

/// Objects drawn that are no body, each a sprite entry's four bytes (y,
/// flags, picture, x).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// The kind they are drawn and named as.
    pub kind: usize,
    /// The first sprite entry they take.
    pub entry: usize,
    pub when: Vec<Guard>,
    /// The counter that picks the row; None for a fixed row, `rows[0]`.
    pub counter: Option<usize>,
    /// By the counter's value: the row's objects, None where its address
    /// is no row.
    pub rows: Vec<Option<Vec<[u8; 4]>>>,
}

impl Group {
    /// The objects drawn this frame.
    #[must_use]
    pub fn objects(&self, w: &World) -> &[[u8; 4]] {
        if !guards(w, &self.when) {
            return &[];
        }
        let row = match self.counter {
            Some(c) => usize::try_from(w.counters.get(c).copied().unwrap_or(0)).ok(),
            None => Some(0),
        };
        row.and_then(|r| self.rows.get(r))
            .and_then(Option::as_deref)
            .unwrap_or(&[])
    }
}

/// The screen a counter picks, by its address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenBy {
    pub counter: usize,
    /// By the counter's value: the screen's address.
    pub words: Vec<u32>,
    pub when: Vec<Guard>,
}

impl ScreenBy {
    /// The address of the screen picked this frame.
    #[must_use]
    pub fn address(&self, w: &World) -> Option<u32> {
        if !guards(w, &self.when) {
            return None;
        }
        let v = usize::try_from(w.counters.get(self.counter).copied().unwrap_or(0)).ok()?;
        self.words.get(v).copied()
    }
}

/// What the world keeps for the board's play.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BoardState {
    /// By body index: the frames this body has been in play, and the
    /// frames any body has been in play at this index. Empty for a model
    /// with no clip.
    pub clocks: Vec<[u32; 2]>,
    /// By pool, by block: the body that holds it, its index plus 1, or 0.
    pub pools: Vec<Vec<u32>>,
    /// By the level's played cycle: the step showing (-1 before the
    /// first), the frames it still waits, and 1 once it has gone round.
    pub cycles: Vec<[i64; 3]>,
}

/// A cycle's state before its first step.
pub const CYCLE_START: [i64; 3] = [-1, 0, 0];

impl Board {
    fn clocked(&self) -> bool {
        self.kinds.iter().any(|k| !k.clips.is_empty())
    }

    /// Whether body `i` draws an extra sprite in pool `p` this frame.
    fn shows_in(&self, w: &World, i: usize, p: usize) -> bool {
        let b = &w.bodies[i];
        b.alive
            && !b.waiting
            && self.kinds.get(b.kind).is_some_and(|k| {
                k.extras
                    .iter()
                    .any(|e| e.pool == Some(p) && e.count(w, i) > 0)
            })
    }

    /// The first entry of the block body `i` holds in pool `p`.
    #[must_use]
    pub fn block_of(&self, w: &World, i: usize, p: usize) -> Option<usize> {
        let pool = self.pools.get(p)?;
        let k = w
            .board
            .pools
            .get(p)?
            .iter()
            .position(|h| *h as usize == i + 1)?;
        Some(pool.first + k * pool.size)
    }
}

/// Counts a frame of the board's play, as the frame ends: the clip
/// clocks, the blocks of each pool (a body that shows nothing in a pool
/// gives its block up, then each body that shows and holds none takes the
/// first free, in body order) and the level's cycles.
pub fn tick(spec: &Spec, w: &mut World) {
    let board = &spec.board;
    if board.clocked() {
        w.board.clocks.resize(w.bodies.len(), [0; 2]);
        for i in 0..w.bodies.len() {
            let b = &w.bodies[i];
            let c = &mut w.board.clocks[i];
            if b.alive && !b.waiting {
                c[0] = c[0].saturating_add(1);
                c[1] = c[1].saturating_add(1);
            } else {
                c[0] = 0;
            }
        }
    }
    if !board.pools.is_empty() {
        w.board.pools.resize(board.pools.len(), Vec::new());
        for (p, pool) in board.pools.iter().enumerate() {
            let mut held = std::mem::take(&mut w.board.pools[p]);
            held.resize(pool.blocks, 0);
            for h in &mut held {
                let i = *h as usize;
                if i > 0 && !(i <= w.bodies.len() && board.shows_in(w, i - 1, p)) {
                    *h = 0;
                }
            }
            for i in 0..w.bodies.len() {
                if board.shows_in(w, i, p)
                    && !held.contains(&(i as u32 + 1))
                    && let Some(free) = held.iter().position(|h| *h == 0)
                {
                    held[free] = i as u32 + 1;
                }
            }
            w.board.pools[p] = held;
        }
    }
    let Some(cycles) = board.cycles.get(w.level).filter(|c| !c.is_empty()) else {
        return;
    };
    w.board.cycles.resize(cycles.len(), CYCLE_START);
    for (c, st) in cycles.iter().zip(&mut w.board.cycles) {
        if c.steps.is_empty() || !guards_of(&w.counters, &c.when) {
            continue;
        }
        st[1] -= 1;
        if st[1] < 0 {
            let mut next = st[0] + 1;
            if next as usize >= c.steps.len() {
                next = 0;
                st[2] = 1;
            }
            st[0] = next;
            st[1] = i64::from(c.steps[next as usize][0]);
        }
    }
}

fn guards_of(counters: &[i64], tests: &[Guard]) -> bool {
    tests.iter().all(|g| {
        g.cmp
            .holds(counters.get(g.counter).copied().unwrap_or(0), g.value)
    })
}
