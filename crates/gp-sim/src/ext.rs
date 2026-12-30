//! The `ext` boundary: hand-written behavior for what a model's components
//! can't say, as Rust that implements [`Ext`]. The interpreter and a
//! generated build link the same hook crate, which depends on `gp-sim`
//! only, and find hooks by the name the model's `ext` gives, in an
//! [`Exts`] registry passed to [`crate::systems::step_with_ext`].
//!
//! A hook runs once a frame for each active instance of an entity that
//! names it, in that entity's system (`platformer.player` for a player,
//! `platformer.enemies` for the rest), after its components. It gets the
//! instance's body to change, the rest of the world to read, and the
//! world's random number generator; it asks for anything else (firing an
//! event, spawning or removing an entity) through requests, applied in
//! order when it returns. Hooks follow the simulation's rules: fixed-point
//! only, no clock, no state outside the world (a body's `ext` words hold a
//! hook's own counters, and the game's block whatever else it keeps,
//! [`crate::block`]), no iteration over a hash map.
//!
//! For sines, a slide, a spring or a bounce, a hook calls [`crate::trig`]
//! and [`crate::motion`] (docs/game-maths.md).

use std::collections::BTreeMap;

use crate::fx::Fx;
use crate::rng::Rng;
use crate::spec::{EventKind, Spec, Tile};
use crate::world::{Body, World};

/// A hook. `step` must give the same result for the same inputs on every
/// runtime and platform.
pub trait Ext: Send + Sync {
    fn step(&self, cx: &mut ExtCx<'_>);

    /// Runs in place of `step` on the frame a level's `appear_still` holds
    /// the instance still, for a game that sets an object up on the frame
    /// it appears and moves it from the next. The default does nothing.
    fn appear(&self, _cx: &mut ExtCx<'_>) {}

    /// Runs at the start of every frame, before the first system, frozen
    /// or not, for an entity with core `entity.hook_frame_start`
    /// ([`crate::systems::begin_frame_ext`]): what a game's NMI runs before
    /// anything else, such as its sound driver taking the requests the
    /// last frame made. The default does nothing.
    fn frame_start(&self, _cx: &mut ExtCx<'_>) {}

    /// Runs once on a state loaded into the model (a clip's start, a
    /// resync, a saved state), for each active hooked instance in body
    /// order, before the loaded frame is drawn and before any frame steps
    /// ([`crate::systems::loaded_hooks`]): a hook sets up what it derives
    /// from loaded values and nothing loads, such as a presentation counter
    /// it looks up from a loaded counter in a lifted table, so the first
    /// frame shows it. It should only derive: a state loaded twice gives
    /// the same world. `cx.frame` is the loaded frame. The default does
    /// nothing.
    fn loaded(&self, _cx: &mut ExtCx<'_>) {}

    /// The version of the game's own block this hook reads and writes
    /// ([`crate::block`]), 1 or more; 0, the default, is a hook with none.
    /// Every hook of a game that has one gives the same number. Raise it
    /// when what the bytes mean changes: a save holding a block of another
    /// version is then refused in words.
    fn block_version(&self) -> u32 {
        0
    }

    /// The mechanics this hook is, as records (crate::mechanic), so the
    /// hook isn't opaque to `gp model mechanics`, composition and the
    /// clean-room check. Usually one; a hook that is several mechanics
    /// chosen by a parameter (a lift's routines) may give more. The default
    /// is none: the hook is then reported as opaque.
    fn describe(&self) -> Vec<crate::mechanic::Record> {
        Vec::new()
    }

    /// The APU register writes, each as its offset from $4000 and the
    /// value in the order made, that this instance's hook makes on the
    /// frame after `world`. It's for presentation: a hook that keeps a
    /// game's sound driver as state (a ladder game's sound hook) gives the
    /// writes its next step makes, worked out on a copy, so a runtime
    /// plays the game's own sound data through gp-sound's APU
    /// ([`hook_apu`]). It never changes the world. The default makes none.
    fn apu(&self, _spec: &Spec, _world: &World, _id: usize) -> Vec<(u8, u8)> {
        Vec::new()
    }

    /// [`Self::apu`], for a hook whose writes read a soft draw site
    /// ([`ExtCx::draw_soft`]): `peek` gives the byte the next frame's
    /// draw at a site will take, as [`crate::DrawScript::peek`] says, or
    /// `None`. The default ignores it.
    fn apu_peek(
        &self,
        spec: &Spec,
        world: &World,
        id: usize,
        _peek: &dyn Fn(&str) -> Option<u8>,
    ) -> Vec<(u8, u8)> {
        self.apu(spec, world, id)
    }

    /// The sound requests this instance's hook made on the frame that led
    /// to `world`, in the order made: for an arcade game, each the latch of
    /// the sound board the main CPU wrote (0 to 3) and the byte, as the
    /// original's `latch-write` events give them (gp_arcade::protocol). A
    /// hook keeps them in its body's words as it steps and reads them back
    /// here. It's for presentation, a page playing the board's own sound
    /// from the requests ([`hook_sound_requests`]); it never changes the
    /// world. The default makes none.
    fn sound_requests(&self, _spec: &Spec, _world: &World, _id: usize) -> Vec<(u8, u8)> {
        Vec::new()
    }

    /// The pose sequences this instance will start within `frames` frames
    /// of `world`, each by its number among its entity's `plays` names, as
    /// far as the hook can say: one that starts them from a table (a
    /// routine's turns) reads the rows to come. It's for presentation: a
    /// page reads a sequence's pictures before the frame that first shows
    /// them and lets go of those no longer played, so it never holds a
    /// whole theme ([`hook_plays_ahead`]; GitHub issue 448). It never
    /// changes the world, and a sequence it leaves out is only read late.
    /// The default says none.
    fn plays_ahead(&self, _spec: &Spec, _world: &World, _id: usize, _frames: u64) -> Vec<usize> {
        Vec::new()
    }
}

/// The pose sequences shown now or soon, each once as its body's kind and
/// its number among the kind's `plays` names: the one every active body
/// plays on `world`'s frame, then those every hooked instance says it
/// starts within `frames` frames ([`Ext::plays_ahead`]), in body order.
pub fn hook_plays_ahead(
    spec: &Spec,
    world: &World,
    exts: &Exts,
    frames: u64,
) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut add = |kind: usize, n: usize| {
        if !out.contains(&(kind, n)) {
            out.push((kind, n));
        }
    };
    for (i, b) in world.bodies.iter().enumerate() {
        if !b.active() {
            continue;
        }
        let Some(has) = crate::plays::of(spec, b) else {
            continue;
        };
        let now = (b.ext.get(has.word)).and_then(|w| crate::plays::read(*w, world.frame));
        if let Some((n, _)) = now {
            add(b.kind, n);
        }
        if let Some(h) = spec.kind(b).ext.as_ref().and_then(|n| exts.get(n)) {
            for n in h.plays_ahead(spec, world, i, frames) {
                add(b.kind, n);
            }
        }
    }
    out
}

/// The sound requests made on the frame that led to `world`: the model's
/// own first (feature `sound.requests`, [`crate::work::requests`]), then
/// every hooked instance's ([`Ext::sound_requests`]), in body order.
pub fn hook_sound_requests(spec: &Spec, world: &World, exts: &Exts) -> Vec<(u8, u8)> {
    let mut out = crate::work::requests(world);
    for (i, b) in world.bodies.iter().enumerate() {
        if !b.active() {
            continue;
        }
        if let Some(h) = spec.kind(b).ext.as_ref().and_then(|n| exts.get(n)) {
            out.extend(h.sound_requests(spec, world, i));
        }
    }
    out
}

/// The APU writes every hooked instance makes on the frame after `world`
/// ([`Ext::apu`]), in body order: what a runtime plays for a model whose
/// sound is a game's driver kept as state.
pub fn hook_apu(spec: &Spec, world: &World, exts: &Exts) -> Vec<(u8, u8)> {
    hook_apu_peek(spec, world, exts, &|_| None)
}

/// [`hook_apu`], with the soft draws the next frame will take
/// ([`Ext::apu_peek`]): a lockstep's model, which runs with the original's
/// draws script, hears what its next frame plays.
pub fn hook_apu_peek(
    spec: &Spec,
    world: &World,
    exts: &Exts,
    peek: &dyn Fn(&str) -> Option<u8>,
) -> Vec<(u8, u8)> {
    let mut out = Vec::new();
    for (i, b) in world.bodies.iter().enumerate() {
        if !b.active() {
            continue;
        }
        if let Some((n, h)) = spec
            .kind(b)
            .ext
            .as_ref()
            .and_then(|n| exts.get(n).map(|h| (n, h)))
        {
            crate::reads::note_hook(n);
            out.extend(h.apu_peek(spec, world, i, peek));
        }
    }
    out
}

/// Hooks by the name a model's `ext` gives them.
pub type Exts = BTreeMap<String, Box<dyn Ext>>;

/// What a hook asks for, applied in order when it returns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Run a scene at once from its first step, by index (feature
    /// `scene.call`). A scene that keeps its place keeps it.
    RunScene(usize),
    /// Step a scene that keeps its place now, by index, as the `scenes`
    /// system would ([`ExtCx::step_scene`]).
    StepScene(usize),
    /// Fire an event, handled as the components' events are.
    Fire(EventKind, Option<usize>),
    /// Add an entity of this kind at this position.
    Spawn {
        kind: usize,
        x: Fx,
        y: Fx,
        facing_left: bool,
        /// It starts at its whole place plus the fractions its numbered
        /// slot's last body left (`slot_rest`).
        slot_fraction: bool,
    },
    /// Take an entity out of the level.
    Remove(usize),
    /// Change the tile at a level pixel until the level is placed again.
    SetTile { x: i64, y: i64, tile: Tile },
    /// As `SetTile`, kept as a change even when it is the built kind.
    WriteTile { x: i64, y: i64, tile: Tile },
    /// Replace another body, as a pair moved by one routine needs. Players
    /// standing on it are placed on it again.
    SetBody(usize, Body),
    /// Set a numbered slot's word.
    SetSlotWord { slot: usize, word: i64 },
    /// Set a counter, by its index in the model's, firing no events.
    SetCounter { counter: usize, value: i64 },
    /// Replace the controller bits in `mask` with `bits` for the rest of
    /// this frame ([`ExtCx::hold`]).
    Hold { mask: u8, bits: u8 },
}

/// What a hook gets for one instance on one frame.
pub struct ExtCx<'a> {
    pub spec: &'a Spec,
    pub frame: u64,
    /// This instance's ID: its index in the world's bodies.
    pub id: usize,
    /// This instance, which the hook may change. It's written back when the
    /// hook returns.
    pub me: &'a mut Body,
    /// The world as it stands, read only. This instance and the random
    /// number generator in it are as they were before the hook ran; use
    /// `me` and `rng`.
    pub world: &'a World,
    /// The world's random number generator, the only randomness allowed.
    pub rng: &'a mut Rng,
    /// Whether a state stops the `counters` system this frame, as a game's
    /// frame timers stop for a frame the enemies still move on.
    pub counters_stopped: bool,
    /// Whether a state stops the system this hook runs in this frame, so it
    /// runs only for core `entity.hook_through_stops`: a game's frame
    /// timers that count while the routine that resets them doesn't run.
    pub system_stopped: bool,
    /// The run's random draws script, if it has one: [`Self::draw`].
    pub(crate) draws: Option<&'a mut crate::draws::DrawScript>,
    pub(crate) requests: Vec<Request>,
    /// The game's own block, the world's while the hook runs, with the
    /// hook's name and the version it gives.
    pub(crate) block: &'a mut crate::block::Block,
    pub(crate) hook: (&'a str, u32),
    /// Core `cost.frame`: the frame's CPU cycles so far.
    pub(crate) cycles: i64,
    /// Core `cost.frame`: the counters and the machines' states as the
    /// frame started ([`Self::counter_at_start`], [`Self::state_at_start`]).
    /// Empty without `cost`.
    pub(crate) start_counters: &'a [i64],
    pub(crate) start_states: &'a [usize],
}

impl ExtCx<'_> {
    /// The game's own block as it stands ([`crate::block`]): empty in a new
    /// world. It is one block for every hook of the game, and gp never
    /// clears it: a new level and a life lost keep it.
    pub fn block(&self) -> &[u8] {
        self.block.bytes()
    }

    /// The block's bytes, to change in place.
    pub fn block_mut(&mut self) -> &mut [u8] {
        let len = self.block.bytes().len();
        self.resize_block(len)
    }

    /// Makes the block `len` bytes, new ones 0 and the rest as they were,
    /// and gives them to change. Panics, naming the hook, past
    /// [`crate::block::LIMIT`] and for a hook that gives no
    /// [`Ext::block_version`].
    pub fn resize_block(&mut self, len: usize) -> &mut [u8] {
        self.block.sized(self.hook.0, self.hook.1, len)
    }

    /// Puts `bytes` in place of the whole block, with
    /// [`Self::resize_block`]'s limit.
    pub fn set_block(&mut self, bytes: &[u8]) {
        self.resize_block(bytes.len()).copy_from_slice(bytes);
    }

    /// Core `cost.frame`: adds `n` cycles to the frame's cost, for a hook
    /// that runs a routine of the original's and knows the branches it
    /// took.
    pub fn add_cycles(&mut self, n: i64) {
        self.cycles += n;
    }

    /// Core `cost.frame`: the frame's cost so far, the model's terms
    /// (summed before the `hook_last` hooks) and what hooks added, or
    /// `None` when the model has no `cost`.
    pub fn frame_cycles(&self) -> Option<i64> {
        self.spec.cost.as_ref().map(|_| self.cycles)
    }

    /// A random byte for the draw site `site`, as the original reads one of
    /// its random bytes there: the run's random draws script's, when it
    /// has one and hasn't desynced ([`crate::draws`]), else the low byte of
    /// the generator's next number. A hook tests the byte as the original
    /// does (a ladder game's ladder choice: `byte & 0x88 == 0`), so the odds
    /// are the original's too.
    pub fn draw(&mut self, site: &str) -> u8 {
        if let Some(v) = self.scripted_draw(site) {
            return v;
        }
        (self.rng.next_u64() & 0xFF) as u8
    }

    /// The run's random draws script's byte for the draw site `site`, as
    /// [`Self::draw`] takes it, or None when the run has no script or it
    /// has none here. A hook whose game keeps its random register as model
    /// state reads the register then (a ladder game's $18-$1F, stepped by its
    /// idle loop) in place of the generator.
    pub fn scripted_draw(&mut self, site: &str) -> Option<u8> {
        self.draws
            .as_deref_mut()
            .and_then(|d| d.take(self.frame, site))
    }

    /// The draws script's byte for the soft draw site `site` on this frame
    /// ([`crate::DrawScript::soft`]), or `None` without one: a byte read
    /// only for presentation, such as a sound driver's random pitch, which
    /// takes nothing from the generator.
    pub fn draw_soft(&mut self, site: &str) -> Option<u8> {
        self.draws.as_deref_mut()?.take(self.frame, site)
    }

    /// An event by the name the model uses, such as `player.hurt`.
    pub fn event(&self, name: &str) -> Option<EventKind> {
        self.spec
            .events
            .iter()
            .position(|e| e == name)
            .map(EventKind)
    }

    /// A number the model gives this instance's hook, by name, from its
    /// entity's `ext_params` as its state makes them. Panics on a name the
    /// model doesn't give, so a hook and a model that disagree fail loudly
    /// rather than run with a made-up number.
    pub fn param(&self, name: &str) -> Fx {
        let kind = self.spec.kind(self.me);
        *kind.ext_params.get(name).unwrap_or_else(|| {
            panic!(
                "the model gives entity `{}`'s ext hook no `ext_params.{name}`",
                kind.name
            )
        })
    }

    /// A table the model gives this instance's hook, by name, from its
    /// entity's `ext_tables`: a column of a lifted table, one number a row.
    /// Panics on a name the model doesn't give, as [`ExtCx::param`] does.
    pub fn table(&self, name: &str) -> &[i64] {
        let kind = self.spec.kind(self.me);
        kind.ext_tables.get(name).unwrap_or_else(|| {
            panic!(
                "the model gives entity `{}`'s ext hook no `ext_tables.{name}`",
                kind.name
            )
        })
    }

    /// Starts the pose sequence `name` on this instance at its first
    /// picture, on this frame ([`crate::plays`]): one of the names its
    /// entity's `plays` gives, whose word then holds it. One already
    /// playing starts again. Panics on a name the model doesn't give, as
    /// [`ExtCx::param`] does.
    pub fn play(&mut self, name: &str) {
        crate::plays::start(self.spec, self.me, name, self.frame);
    }

    /// Ends the pose sequence this instance plays: its next picture is what
    /// it would show with none.
    pub fn stop_play(&mut self) {
        if let Some(p) = crate::plays::of(self.spec, self.me) {
            self.me.ext[p.word] = 0;
        }
    }

    /// The pose sequence last started on this instance and the frames since,
    /// 0 on the frame it started; None once stopped. It is still given when
    /// its pictures have run out: how long they show is the presentation's
    /// (a theme may take longer), so a rule that needs a time counts these
    /// frames against a number of its own.
    pub fn played(&self) -> Option<(&str, u64)> {
        let p = crate::plays::of(self.spec, self.me)?;
        let (n, since) = crate::plays::read(self.me.ext[p.word], self.frame)?;
        Some((p.names.get(n)?, since))
    }

    /// Whether the model gives this instance's hook the number `name`.
    pub fn has_param(&self, name: &str) -> bool {
        self.spec.kind(self.me).ext_params.contains_key(name)
    }

    /// The byte `at` bits up in the shift counter `name`, as it will be at
    /// the end of this frame in the counters system (a register the game
    /// steps before its enemies run). None when the model has no such
    /// counter.
    pub fn shift_byte(&self, name: &str, at: u32) -> Option<u8> {
        let counter = self.spec.counters.index_of(name)?;
        self.spec.counters[counter].shift.as_ref()?;
        Some(crate::systems::shift_byte(
            self.spec, self.world, counter, at,
        ))
    }

    /// A counter's value by its name in the model, None if it has no such
    /// counter.
    pub fn counter(&self, name: &str) -> Option<i64> {
        let counter = self.spec.counters.index_of(name)?;
        Some(self.world.counters[counter])
    }

    /// Core `cost.frame`: a counter's value as the frame started, for a
    /// hook that costs a routine of the original's reading it before the
    /// frame changes it. The value now without `cost`, None if the model
    /// has no such counter.
    pub fn counter_at_start(&self, name: &str) -> Option<i64> {
        let counter = self.spec.counters.index_of(name)?;
        Some(
            self.start_counters
                .get(counter)
                .copied()
                .unwrap_or(self.world.counters[counter]),
        )
    }

    /// Whether the machine `machine` was in its state `state` as the frame
    /// started (core `cost.frame`; as it stands now without `cost`).
    pub fn state_at_start(&self, machine: &str, state: &str) -> bool {
        self.spec.machines.iter().enumerate().any(|(i, m)| {
            m.name == machine
                && self
                    .start_states
                    .get(i)
                    .copied()
                    .or(self.world.machines.get(i).map(|s| s.state))
                    .and_then(|s| m.states.get(s))
                    .is_some_and(|st| st.name == state)
        })
    }

    /// Sets a counter by its name in the model, for a value a game keeps
    /// apart from any object. Does nothing without such a counter.
    pub fn set_counter(&mut self, name: &str, value: i64) {
        if let Some(counter) = self.spec.counters.index_of(name) {
            self.requests.push(Request::SetCounter { counter, value });
        }
    }

    /// This instance's numbered slot, if it has one.
    pub fn slot(&self) -> Option<usize> {
        let id = self.id as u32 + 1;
        self.world.slots.iter().position(|s| s.body == id)
    }

    /// Sets this instance's numbered slot's word, which stays for the
    /// slot's next body. Does nothing without a slot.
    pub fn set_slot_word(&mut self, word: i64) {
        if let Some(slot) = self.slot() {
            self.requests.push(Request::SetSlotWord { slot, word });
        }
    }

    /// An entity kind by its name in the model.
    pub fn kind(&self, name: &str) -> Option<usize> {
        self.spec.kinds.index_of(name)
    }

    /// Whether an input action, by name, is held this frame, or newly
    /// pressed.
    pub fn held(&self, action: &str) -> bool {
        self.action(action)
            .is_some_and(|a| self.world.held(self.spec, a))
    }

    pub fn pressed(&self, action: &str) -> bool {
        self.action(action)
            .is_some_and(|a| self.world.pressed(self.spec, a))
    }

    /// An analog axis this frame, by its name ([`crate::input::AXES`]):
    /// `left_x` is -127 (left) to 127 (right), `left_y` -127 (up) to 127
    /// (down), a trigger 0 to 127. The dead zone is applied already: a
    /// stick let go is 0. 0 for an axis the model doesn't declare
    /// (`input.axes`).
    pub fn axis(&self, name: &str) -> i64 {
        crate::input::AXES
            .iter()
            .position(|a| *a == name)
            .map_or(0, |k| self.world.analog.now.axes[k].into())
    }

    /// The pointer this frame, a mouse or a finger, at its place in the
    /// game's own units: the level's pixels, or the screen's when the
    /// model's `input.pointer` says so. None when it isn't on the picture,
    /// and for a model that declares none.
    pub fn pointer(&self) -> Option<crate::input::Pointer> {
        self.world.analog.now.pointer
    }

    /// Whether the pointer is pressed this frame and wasn't the frame
    /// before.
    pub fn pointer_pressed(&self) -> bool {
        self.world.analog.pressed()
    }

    /// What made the newest press: the keyboard, a gamepad or a finger
    /// ([`crate::input::Kind`]), keys with no device. For what the hook
    /// has shown only, a button's name say: it is not in the state or its
    /// hash and no recording holds it, so a game changed by it doesn't
    /// replay.
    pub fn input_kind(&self) -> crate::input::Kind {
        self.world.input_kind
    }

    /// Holds an input action, by name, for the rest of this frame, or lets
    /// it go: the systems after this hook see the pad so, and the next
    /// frame counts it as held on this one. A game that plays itself, as
    /// a ladder game's attract demo puts its script's direction where the
    /// player's routine reads the pad ($EBDA), with core
    /// `entity.hook_first` so it runs before the player moves. Does
    /// nothing for an action the model hasn't.
    pub fn hold(&mut self, action: &str, on: bool) {
        if let Some(a) = self.action(action) {
            let mask = self.spec.actions[a].mask;
            let bits = if on { mask } else { 0 };
            self.requests.push(Request::Hold { mask, bits });
        }
    }

    fn action(&self, name: &str) -> Option<usize> {
        self.spec.actions.iter().position(|a| a.name == name)
    }

    /// Whether the level pixel at `x`, `y` is in a solid tile, with the
    /// tiles changed so far.
    pub fn solid_at(&self, x: i64, y: i64) -> bool {
        self.world.tile_at(self.spec, x, y).solid()
    }

    /// The kind of the tile at a level pixel, with the tiles changed so
    /// far.
    pub fn tile_at(&self, x: i64, y: i64) -> Tile {
        self.world.tile_at(self.spec, x, y)
    }

    /// Asks for the tile at a level pixel to become `tile`, as pulling a
    /// vegetable clears its grass.
    pub fn set_tile(&mut self, x: i64, y: i64, tile: Tile) {
        self.requests.push(Request::SetTile { x, y, tile });
    }

    /// As `set_tile`, for a game that writes the cell's picture: the cell stays
    /// a change even when `tile` is its built kind, so presentation draws it by
    /// that kind (`present.cells.kinds`) in place of its built picture. A
    /// ladder game's last stage's ending blanks the prizes, built as empty
    /// cells, and lays girder over the rivets' places.
    pub fn write_tile(&mut self, x: i64, y: i64, tile: Tile) {
        self.requests.push(Request::WriteTile { x, y, tile });
    }

    /// Fires one of the model's own events (`model.events`) for this
    /// instance only, so a hook moves its own machine by a transition the
    /// model names. Returns false when the model has no event of that name.
    pub fn fire_own(&mut self, name: &str) -> bool {
        match self.event(name) {
            Some(e) => {
                let id = self.id;
                self.fire(e, Some(id));
                true
            }
            None => false,
        }
    }

    pub fn fire(&mut self, kind: EventKind, entity: Option<usize>) {
        self.requests.push(Request::Fire(kind, entity));
    }

    pub fn spawn(&mut self, kind: usize, x: Fx, y: Fx, facing_left: bool) {
        self.requests.push(Request::Spawn {
            kind,
            x,
            y,
            facing_left,
            slot_fraction: false,
        });
    }

    /// [`Self::spawn`], with the new body at its whole place plus the
    /// fractions its numbered slot's last body left, for a game that copies
    /// only the whole pixels to a slot.
    pub fn spawn_in_slot(&mut self, kind: usize, x: Fx, y: Fx, facing_left: bool) {
        self.requests.push(Request::Spawn {
            kind,
            x,
            y,
            facing_left,
            slot_fraction: true,
        });
    }

    pub fn remove(&mut self, id: usize) {
        self.requests.push(Request::Remove(id));
    }

    /// Where the model's scene of this name is, as the world stands
    /// (feature `scene`): not running, at a step with the frames its wait
    /// has held, or played to its end. None when the model has no scene
    /// of that name. A hook that runs before the `scenes` system sees the
    /// place the scene ended the last frame at.
    pub fn scene(&self, name: &str) -> Option<crate::scenes::SceneState> {
        let i = self.spec.scenes.iter().position(|s| s.name == name)?;
        Some(self.world.scenes.get(i).map_or(
            crate::scenes::SceneState::Off,
            crate::scenes::SceneState::of,
        ))
    }

    /// Asks for the model's scene of this name to run at once, in its turn
    /// among this hook's requests (feature `scene.call`): its steps from
    /// the first up to its end or its first wait that holds. A scene that
    /// keeps its place (`while_counters`) keeps it: this run neither
    /// starts it, moves it nor stops it. Returns false when the model has
    /// no scene of that name.
    pub fn run_scene(&mut self, name: &str) -> bool {
        match self.spec.scenes.iter().position(|s| s.name == name) {
            Some(i) => {
                self.requests.push(Request::RunScene(i));
                true
            }
            None => false,
        }
    }

    /// Asks for the model's scene of this name to take this frame's step
    /// now, in its turn among this hook's requests, as the `scenes` system
    /// would take it: its tests are read, and it starts, goes on from its
    /// place or stops. Its place is kept from frame to frame as ever. The
    /// `scenes` system then passes it over this frame, and a hook that asks
    /// after the system has stepped it this frame changes nothing. For a
    /// hook that runs before `scenes` and needs the scene's writes this
    /// same frame. Returns false when the model has no scene of that name
    /// or the scene keeps no place (it is callable).
    pub fn step_scene(&mut self, name: &str) -> bool {
        match self.spec.scenes.iter().position(|s| s.name == name) {
            Some(i) if !self.spec.scenes[i].callable() => {
                self.requests.push(Request::StepScene(i));
                true
            }
            _ => false,
        }
    }

    /// Asks for body `id` to become `body`, a changed copy of it from the
    /// world, for a hook that moves two bodies as one.
    pub fn set_body(&mut self, id: usize, body: Body) {
        self.requests.push(Request::SetBody(id, body));
    }

    /// The requests so far, in order.
    pub fn requests(&self) -> &[Request] {
        &self.requests
    }
}
