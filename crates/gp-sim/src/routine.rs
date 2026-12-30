//! A routine a game plays (docs/moves.md, "A routine in a game"; GitHub
//! issue 440): actors standing in places, each doing one move for a turn
//! of a song and sliding to its next place over the turn's last frames. A
//! [`Chart`] is the routine in whole frames and pixels, as two of the
//! model's tables hold it, and [`Chart::stands`] says where an actor is on
//! a frame of the song and what it does there. [`Actor`] is the hook that
//! puts a body there: a game's hook crate gives it a name, and each body
//! of the entity that names it is one actor, in body order.
//!
//! The tables, each column an `ext_tables` entry of the actor's entity
//! under the column's name ([`COLUMNS`]):
//!
//! - The places, a row each, in the order the actors go round them: `x`
//!   and `y`, the feet in the level's pixels; `size`, a figure's height
//!   there in pixels; and how the place's actor comes in: `enter`, the
//!   move it plays once first (its number and one; 0 for none),
//!   `enter_frames`, how long that takes, and `enter_wait`, the frames
//!   it holds the move's first picture before it starts.
//! - The turns, a row for each place of each turn, the first turn's rows
//!   first and each turn's in the places' order, then one last row: `at`,
//!   the song's frame the turn starts on; `slide`, the frames at its end
//!   over which every actor goes to its next place; `step`, how many
//!   places on that is; `move`, what an actor in the row's place does, a
//!   number among its entity's `plays` names; and `round`, the frames the
//!   move takes to come round in this turn. The last row's `at` is the
//!   frame the routine ends on, and the rest of it is 0.
//!
//! A move played once over a turn has the turn's length as its `round`,
//! and one played faster a shorter `round`. A step back is the places
//! less it: the places go round.
//!
//! A burst of light (GitHub issue 447) is two more columns of the turns,
//! which a game may leave out ([`BURST`]): `burst`, the frames from a
//! turn's start over which every actor goes from white back to itself (0
//! for a turn that starts with none), and `burst_up`, the frames before
//! the turn's start over which it comes up to white. The first turn's are
//! each actor's own burst as it has come in ([`Chart::lit_in`]): a routine
//! whose actors come in has none on the first turn's start. [`Chart::lit`] says
//! how lit the actors are on a frame, the hook keeps that in the body's
//! word [`LIT`], and [`lit`] gives it to what draws the body.
//!
//! A routine may answer the player's presses (GitHub issues 450 and 460):
//! [`Judge`] judges them against a chart's taps and keeps a meter, and an
//! actor reads it. An actor whose entity says `ext_params.falls` falls out
//! of the routine while the meter is under that, and one whose entity
//! names the chart's columns ([`TAPS`]) starts a turn with a burst only
//! when the tap on the turn's start was hit ([`Actor`]).

mod judge;

pub use judge::{
    BURST as HIT, CHART, EVENTS, Grade, HITS, Judge, Judged, LANE, LANES, Lane, METER, MISSES, OFF,
    RUN, TAPS, Taps, Windows,
};

use crate::ext::{Ext, ExtCx};
use crate::fx::Fx;
use crate::mechanic::{Carrier, Param, Record, Table, TableKind};

/// The columns, by their `ext_tables` names: the places' six, then the
/// turns' five.
pub const COLUMNS: [&str; 11] = [
    "x",
    "y",
    "size",
    "enter",
    "enter_frames",
    "enter_wait",
    "at",
    "slide",
    "step",
    "move",
    "round",
];

/// The turns' columns of a burst, which a game may leave out.
pub const BURST: [&str; 2] = ["burst", "burst_up"];

/// The places' column that says whose each of the routine's actors is,
/// which a game may leave out (GitHub issue 464): a number an actor, and
/// an entity with `ext_params.cast` has the actors of its number, in
/// order, so its actors need not be next to each other.
pub const CAST: &str = "cast";

/// The counter of the model that holds the song's frame.
pub const SONG: &str = "song";

/// The word of an actor's body that holds a figure's height where it
/// stands, in whole pixels: a look with `#+ stands` draws the actor that
/// tall ([`size`]). Its entity's `plays` has another.
pub const SIZE: usize = 0;

/// The word of an actor's body that holds how lit it is, 0 for not at all
/// to 255 for a burst at its full, in a game whose actors' entity names the
/// column `burst`. Its entity's `plays` has another.
pub const LIT: usize = 1;

/// The word of an actor's body that holds the frames its move takes to
/// come round where it is played, doubled, and one more while the actor is
/// out of the routine (`ext_params.falls`). Its entity's `plays` has
/// another.
pub const OUT: usize = 2;

/// A figure's height where the routine's actor `body` stands, in pixels,
/// for what draws it (GitHub issue 465): its place's `size`, part of the
/// way to the next's while it slides there. None for a body that is no
/// routine's actor.
#[must_use]
pub fn size(spec: &crate::spec::Spec, body: &crate::world::Body) -> Option<i64> {
    let kind = spec.kinds.get(body.kind)?;
    (kind.ext_tables.contains_key("size") && kind.ext_tables.contains_key("round"))
        .then_some(body.ext[SIZE])
}

/// The frames the move `body` plays takes to come round, for what draws
/// it (GitHub issue 466): a clip of the move is shown over that many
/// frames, whatever its own length, so every round ends on its beat. None
/// for a body that is no routine's actor.
#[must_use]
pub fn round(spec: &crate::spec::Spec, body: &crate::world::Body) -> Option<u64> {
    let kind = spec.kinds.get(body.kind)?;
    let round = (body.ext[OUT] >> 1).max(0) as u64;
    (kind.ext_tables.contains_key("round") && round > 0).then_some(round)
}

/// How lit the body `body` of `world` is, 0 to 255, for what draws it:
/// None for a body whose entity names no column `burst`.
#[must_use]
pub fn lit(spec: &crate::spec::Spec, world: &crate::world::World, body: usize) -> Option<i64> {
    let b = world.bodies.get(body)?;
    let kind = spec.kinds.get(b.kind)?;
    (kind.ext_tables.contains_key(BURST[0])).then(|| b.ext[LIT].clamp(0, 255))
}

/// A routine as its tables hold it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chart<'a> {
    pub x: &'a [i64],
    pub y: &'a [i64],
    pub size: &'a [i64],
    pub enter: &'a [i64],
    pub enter_frames: &'a [i64],
    pub enter_wait: &'a [i64],
    pub at: &'a [i64],
    pub slide: &'a [i64],
    pub step: &'a [i64],
    pub mv: &'a [i64],
    pub round: &'a [i64],
    /// The burst's columns, empty for a routine with none.
    pub burst: &'a [i64],
    pub burst_up: &'a [i64],
    /// Whose each actor is, empty for a routine that does not say.
    pub cast: &'a [i64],
}

/// Where an actor is on a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stands {
    /// Its feet, in the level's pixels.
    pub x: Fx,
    pub y: Fx,
    /// A figure's height there, in pixels.
    pub size: Fx,
    /// Its move, a number among the entity's `plays` names.
    pub mv: usize,
    /// The frames into the move's round: it started that long ago.
    pub into: u64,
    /// The frames the move takes to come round here.
    pub round: u64,
}

impl<'a> Chart<'a> {
    /// The chart whose columns `column` gives by name ([`COLUMNS`], and
    /// [`BURST`], empty for a routine with none).
    pub fn of(mut column: impl FnMut(&str) -> &'a [i64]) -> Self {
        let [
            x,
            y,
            size,
            enter,
            enter_frames,
            enter_wait,
            at,
            slide,
            step,
            mv,
            round,
        ] = COLUMNS.map(&mut column);
        let [burst, burst_up] = BURST.map(&mut column);
        let cast = column(CAST);
        Self {
            x,
            y,
            size,
            enter,
            enter_frames,
            enter_wait,
            at,
            slide,
            step,
            mv,
            round,
            burst,
            burst_up,
            cast,
        }
    }

    /// The routine's actor that the body numbered `k` among its entity's
    /// is: with `cast`, the actor after `k` others of that number in the
    /// places' `cast`, and with none the actor `first + k`. None when the
    /// entity has more bodies than the routine has actors for it.
    #[must_use]
    pub fn actor(&self, cast: Option<i64>, first: usize, k: usize) -> Option<usize> {
        match cast.filter(|_| !self.cast.is_empty()) {
            Some(c) => (0..self.places()).filter(|p| self.cast[*p] == c).nth(k),
            None => Some(first + k),
        }
    }

    /// How many places it has, and so actors.
    #[must_use]
    pub fn places(&self) -> usize {
        self.x.len()
    }

    /// How many turns it has.
    #[must_use]
    pub fn turns(&self) -> usize {
        self.at.len().saturating_sub(1) / self.places().max(1)
    }

    /// The frame turn `i` starts on; for one past the last, the routine's
    /// end.
    fn starts(&self, i: usize) -> u64 {
        self.at[i * self.places()] as u64
    }

    /// The first thing wrong with it, for a game whose actors' entity has
    /// `plays` names: None for a chart [`Chart::stands`] can read.
    #[must_use]
    pub fn fault(&self, plays: usize) -> Option<String> {
        let (n, turns) = (self.places(), self.turns());
        let places = [
            self.y,
            self.size,
            self.enter,
            self.enter_frames,
            self.enter_wait,
        ];
        let rows = [self.slide, self.step, self.mv, self.round];
        if n == 0
            || places.iter().any(|c| c.len() != n)
            || (!self.cast.is_empty() && self.cast.len() != n)
        {
            return Some("the places' columns have one length, a place at least".into());
        }
        if turns == 0
            || self.at.len() != turns * n + 1
            || rows.iter().any(|c| c.len() != self.at.len())
        {
            return Some(format!(
                "the turns' columns have a row for each of the {n} places of each turn and one last row for the end"
            ));
        }
        let all = [self.x]
            .into_iter()
            .chain(places)
            .chain([self.at])
            .chain(rows);
        if let Some((name, _)) = (COLUMNS.iter().zip(all)).find(|(_, c)| c.iter().any(|v| *v < 0)) {
            return Some(format!("the column `{name}` has a number below 0"));
        }
        for i in 0..turns {
            let row = i * n..(i + 1) * n;
            let same = |c: &[i64]| c[row.clone()].iter().all(|v| *v == c[i * n]);
            if !same(self.at) || !same(self.slide) || !same(self.step) {
                return Some(format!(
                    "turn {}: its rows have one `at`, `slide` and `step`",
                    i + 1
                ));
            }
            if self.starts(i + 1) <= self.starts(i) {
                return Some(format!("turn {} ends no later than it starts", i + 1));
            }
            if let Some(m) = self.mv[row.clone()].iter().find(|m| **m as usize >= plays) {
                return Some(format!(
                    "turn {}: the move {m} is past the entity's {plays} `plays` names",
                    i + 1
                ));
            }
            if self.round[row].contains(&0) {
                return Some(format!(
                    "turn {}: a move's `round` is a frame at least",
                    i + 1
                ));
            }
        }
        let lights = [self.burst, self.burst_up];
        if lights.iter().any(|c| !c.is_empty())
            && lights
                .iter()
                .any(|c| c.len() != self.at.len() || c.iter().any(|v| *v < 0))
        {
            return Some(
                "the columns `burst` and `burst_up` have a row for each of the turns' rows, none below 0"
                    .into(),
            );
        }
        if let Some(e) = self.enter.iter().find(|e| **e as usize > plays) {
            return Some(format!(
                "the entering move {} is past the entity's {plays} `plays` names",
                e - 1
            ));
        }
        None
    }

    /// The turn `frame` of the song is in: the first before it starts and
    /// the last from the routine's end.
    #[must_use]
    pub fn turn_at(&self, frame: u64) -> usize {
        (1..self.turns())
            .take_while(|i| self.starts(*i) <= frame)
            .count()
    }

    /// How lit the actors are on `frame` of the song, 0 to 255: up to the
    /// full over the `burst_up` frames before a turn starts, full on the
    /// frame it starts, and back to nothing over its `burst` frames.
    #[must_use]
    pub fn lit(&self, frame: u64) -> i64 {
        self.lit_but(frame, &|_| false)
    }

    /// [`Chart::lit`] with no burst on the starts of the turns `held`
    /// names: those a press sets off ([`Chart::lit_from`]).
    #[must_use]
    pub fn lit_but(&self, frame: u64, held: &dyn Fn(usize) -> bool) -> i64 {
        if self.burst.is_empty() {
            return 0;
        }
        let (n, i) = (self.places(), self.turn_at(frame));
        // What is left of a burst `gone` frames from its full, of `of`.
        let left = |gone: u64, of: i64| {
            if (gone as i64) < of {
                255 - 255 * gone as i64 / of
            } else {
                0
            }
        };
        // The first turn's burst is each actor's own, as it has come in.
        let going = if held(i) || (i == 0 && self.enter.iter().any(|e| *e > 0)) {
            0
        } else {
            left(frame.saturating_sub(self.starts(i)), self.burst[i * n])
        };
        let coming = if i + 1 < self.turns() && !held(i + 1) {
            let next = self.starts(i + 1);
            left(next.saturating_sub(frame), self.burst_up[(i + 1) * n])
        } else {
            0
        };
        if frame < self.starts(i) {
            coming
        } else {
            going.max(coming)
        }
    }

    /// How lit the actor `who` is on `frame` by its own burst as it has
    /// come in: full on the frame its entering move ends and its turn's
    /// move begins, coming up and going over the first turn's `burst_up`
    /// and `burst` frames. 0 for an actor that does not come in.
    #[must_use]
    pub fn lit_in(&self, who: usize, frame: u64) -> i64 {
        let here = who % self.places().max(1);
        if self.burst.is_empty() || self.enter[here] == 0 {
            return 0;
        }
        let at = self.starts(0) + (self.enter_wait[here] + self.enter_frames[here]) as u64;
        let (gone, of) = if frame < at {
            (at - frame, self.burst_up[0])
        } else {
            (frame - at, self.burst[0])
        };
        let gone = gone as i64;
        if gone < of { 255 - 255 * gone / of } else { 0 }
    }

    /// How lit the actors are on `frame` by a burst a press set off on
    /// the frame `hit`: full on that frame, and back to nothing over the
    /// `burst` frames of the turn whose start is nearest it.
    #[must_use]
    pub fn lit_from(&self, hit: u64, frame: u64) -> i64 {
        if self.burst.is_empty() || frame < hit {
            return 0;
        }
        let i = self.turn_at(hit);
        let next = (i + 1).min(self.turns() - 1);
        let far = |t: usize| self.starts(t).abs_diff(hit);
        let of = self.burst[if far(next) < far(i) { next } else { i } * self.places()];
        let gone = (frame - hit) as i64;
        if gone < of { 255 - 255 * gone / of } else { 0 }
    }

    /// Whether turn `i` starts on a frame the chart `chart` of `taps` has
    /// a tap on: its burst is that tap's to set off.
    #[must_use]
    pub fn tapped(&self, taps: &Taps<'_>, chart: i64, i: usize) -> bool {
        let at = self.starts(i) as i64;
        (taps.at.iter().zip(taps.chart)).any(|(a, c)| *a == at && *c == chart)
    }

    /// The moves the actor `who` shows on `frame` of the song or starts
    /// within `frames` frames of it, each once by its number among the
    /// entity's `plays` names (GitHub issue 448): its place's move in the
    /// turn that is on and in every turn that starts by then, and its
    /// entering move while that plays.
    #[must_use]
    pub fn moves_ahead(&self, who: usize, frame: u64, frames: u64) -> Vec<usize> {
        let (n, turns) = (self.places(), self.turns());
        let frame = frame.min(self.starts(turns).saturating_sub(1));
        let mut out = vec![self.stands(who, frame).mv];
        let mut place = who % n.max(1);
        for i in 0..turns {
            if self.starts(i) <= frame + frames && self.starts(i + 1) > frame {
                let mv = self.mv[i * n + place] as usize;
                if !out.contains(&mv) {
                    out.push(mv);
                }
            }
            place = (place as i64 + self.step[i * n]).rem_euclid(n as i64) as usize;
        }
        out
    }

    /// Where the actor `who` (counted from 0, as many as the places) is on
    /// `frame` of the song. Before the first turn it holds that turn's
    /// first frame, and from the routine's end its last.
    ///
    /// # Panics
    /// On a chart with a [`Chart::fault`].
    #[must_use]
    pub fn stands(&self, who: usize, frame: u64) -> Stands {
        let (n, turns) = (self.places(), self.turns());
        let frame = frame.min(self.starts(turns).saturating_sub(1));
        let i = self.turn_at(frame);
        // The place it has in a turn: the steps of the turns before on.
        let place = |turn: usize| {
            let gone: i64 = (0..turn).map(|j| self.step[j * n]).sum();
            (who as i64 + gone).rem_euclid(n as i64) as usize
        };
        let (here, next) = (place(i), place(i + 1));
        let (from, to) = (self.starts(i), self.starts(i + 1));
        let since = frame.saturating_sub(from);
        let row = i * n + here;
        let mut mv = self.mv[row] as usize;
        let mut round = self.round[row].max(1) as u64;
        let mut into = since % round;
        // Coming in: its entering move once, after its wait, held at its
        // first frame till then.
        if i == 0 && self.enter[here] > 0 {
            let done = since.saturating_sub(self.enter_wait[here] as u64);
            if done < self.enter_frames[here] as u64 {
                (mv, into) = (self.enter[here] as usize - 1, done);
                round = self.enter_frames[here] as u64;
            }
        }
        // The slide: over the turn's last frames, eased, to the next place.
        let (slide, left) = (self.slide[i * n] as u64, to - frame);
        let s = if i + 1 < turns && left < slide {
            let x = Fx::from_int((slide - left) as i64).div(Fx::from_int(slide as i64));
            x.mul(x).mul(Fx::from_int(3).sub(x.add(x)))
        } else {
            Fx::ZERO
        };
        let mix = |c: &[i64]| {
            let (a, b) = (Fx::from_int(c[here]), Fx::from_int(c[next]));
            a.add(b.sub(a).mul(s))
        };
        Stands {
            x: mix(self.x),
            y: mix(self.y),
            size: mix(self.size),
            mv,
            into,
            round,
        }
    }
}

/// The hook of a routine's actor. Each frame it stands its body where
/// the chart says for the song's frame, the model's counter [`SONG`] and
/// the frames its `ext_params.lead` gives, if any: its feet at the middle
/// of its box's bottom, a figure's height there in its word [`SIZE`], and
/// the move started as far back as it is into its round, so the picture
/// is the round's, and the round's frames in its word [`OUT`], so a clip
/// of another length is shown over them ([`round`]). The actor a body is, is its number among its kind's
/// bodies, counted from its `ext_params.first` if it has one: a game whose
/// actors are of several entities, each with its own pictures, gives each
/// entity the tables and the number of its first actor. Or, for actors
/// that are not next to each other, the places' column [`CAST`] says whose
/// each actor is and the entity its number, `ext_params.cast`
/// ([`Chart::actor`]).
///
/// In a game with a [`Judge`], each optional:
///
/// - An entity that names the chart's columns ([`TAPS`]) has no burst by
///   itself on a turn whose start the chart played has a tap on: the
///   judge's counter `tap_burst` says the frame that tap was hit, and the
///   burst goes from there. A tap missed, the turn starts with none.
/// - An entity with `ext_params.falls` has its actors fall out of the
///   routine while the counter `tap_meter` is under it, and come back in
///   once the meter is `ext_params.back` or more (`falls` with none said).
///   `ext_params.each` is added to both for each actor before this one, so
///   the actors go one by one. An actor that is out keeps its place and
///   plays `ext_params.calm`, a move's number among the `plays` names and
///   one, coming round in `ext_params.calm_round` frames; with none it
///   stands, held at its move's first picture. Its word [`OUT`] is odd.
pub struct Actor;

impl Ext for Actor {
    /// The moves the actor's place has now and in the turns that start
    /// within `frames` frames, and the calm move of an actor that may
    /// fall out, so a page has their pictures before they show.
    fn plays_ahead(
        &self,
        spec: &crate::spec::Spec,
        world: &crate::world::World,
        id: usize,
        frames: u64,
    ) -> Vec<usize> {
        let me = &world.bodies[id];
        let kind = spec.kind(me);
        let column = |name: &str| kind.ext_tables.get(name).map_or(&[][..], |c| &c[..]);
        let chart = Chart::of(column);
        let Some(song) = spec.counters.index_of(SONG).map(|c| world.counters[c]) else {
            return Vec::new();
        };
        if COLUMNS.iter().any(|c| column(c).is_empty()) || chart.turns() == 0 {
            return Vec::new();
        }
        let whole = |name: &str| kind.ext_params.get(name).map(|p| p.floor());
        let k = (world.bodies[..id].iter())
            .filter(|b| b.kind == me.kind && b.active())
            .count();
        let first = whole("first").unwrap_or(0).max(0) as usize;
        let Some(who) = chart.actor(whole(CAST), first, k) else {
            return Vec::new();
        };
        let now = (song + whole("lead").unwrap_or(0)).max(0) as u64;
        let mut out = chart.moves_ahead(who, now, frames);
        let calm = whole("falls").and(whole("calm")).filter(|c| *c > 0);
        if let Some(c) = calm.map(|c| c as usize - 1).filter(|c| !out.contains(c)) {
            out.push(c);
        }
        out
    }

    fn step(&self, cx: &mut ExtCx<'_>) {
        let kind = cx.spec.kind(cx.me);
        let chart = Chart::of(|name| match kind.ext_tables.get(name) {
            Some(c) => c,
            None if BURST.contains(&name) || name == CAST => &[],
            None => panic!(
                "the model gives entity `{}`'s ext hook no `ext_tables.{name}`",
                kind.name
            ),
        });
        let song = cx.counter(SONG).unwrap_or_else(|| {
            panic!("the model has no counter `{SONG}`: a routine's actor reads the song's frame from it")
        });
        let lead = if cx.has_param("lead") {
            cx.param("lead").floor()
        } else {
            0
        };
        let first = if cx.has_param("first") {
            cx.param("first").floor().max(0) as usize
        } else {
            0
        };
        let k = (cx.world.bodies[..cx.id].iter())
            .filter(|b| b.kind == cx.me.kind && b.active())
            .count();
        let cast = cx.has_param(CAST).then(|| cx.param(CAST).floor());
        let who = chart.actor(cast, first, k).unwrap_or_else(|| {
            panic!(
                "entity `{}` has more bodies than the routine's `cast` has actors for it",
                kind.name
            )
        });
        let now = (song + lead).max(0) as u64;
        let mut s = chart.stands(who, now);
        // The burst: a turn's own, or the one a tap on its start set off.
        let lit = if kind.ext_tables.contains_key(TAPS[0]) {
            let taps = Taps::of(|name| cx.table(name));
            let played = cx.counter(CHART).unwrap_or(0);
            let own = chart.lit_but(now, &|i| chart.tapped(&taps, played, i));
            let hit = cx.counter(HIT).unwrap_or(0);
            own.max(if hit > 0 {
                chart.lit_from(hit as u64 - 1, now)
            } else {
                0
            })
        } else {
            chart.lit(now)
        }
        .max(chart.lit_in(who, now));
        // Out of the routine while the meter is low: a calmer move, or
        // standing.
        let whole = |name: &str| cx.has_param(name).then(|| cx.param(name).floor());
        let out = whole("falls").map(|falls| {
            let each = whole("each").unwrap_or(0) * who as i64;
            let back = whole("back").unwrap_or(falls).max(falls);
            let under = if cx.me.ext[OUT] & 1 == 0 { falls } else { back };
            cx.counter(METER).unwrap_or(100) < under + each
        });
        if out == Some(true) {
            (s.mv, s.into, s.round) = match whole("calm").filter(|c| *c > 0) {
                Some(c) => {
                    let round = whole("calm_round").unwrap_or(1).max(1) as u64;
                    (c as usize - 1, now % round, round)
                }
                None => (s.mv, 0, s.round),
            };
        }
        let plays = crate::plays::of(cx.spec, cx.me).unwrap_or_else(|| {
            panic!(
                "the model gives entity `{}` no `plays`: a routine's moves are its names",
                kind.name
            )
        });
        assert!(
            s.mv < plays.names.len() && plays.word != SIZE,
            "entity `{}`: the routine's move {} is one of its `plays` names, whose word is not {SIZE}",
            kind.name,
            s.mv
        );
        let me = &mut *cx.me;
        me.x = s.x.sub(Fx(kind.size[0].0 / 2));
        me.y = s.y.sub(kind.size[1]);
        (me.vx, me.vy) = (Fx::ZERO, Fx::ZERO);
        me.ext[SIZE] = s.size.floor();
        if !chart.burst.is_empty() {
            assert!(
                plays.word != LIT,
                "entity `{}`: its `plays` word is not {LIT}, which holds how lit a burst has it",
                kind.name
            );
            me.ext[LIT] = lit;
        }
        assert!(
            plays.word != OUT,
            "entity `{}`: its `plays` word is not {OUT}, which holds the move's round and whether the actor is out of the routine",
            kind.name
        );
        me.ext[OUT] = s.round as i64 * 2 + i64::from(out == Some(true));
        // In the game's first frames a round may have started before them:
        // it is then shown from the game's first frame.
        me.ext[plays.word] = crate::plays::word(s.mv, cx.frame.saturating_sub(s.into));
    }

    fn describe(&self) -> Vec<Record> {
        const TABLES: [Table; 18] = {
            let mut out = [Table {
                name: CAST,
                kind: TableKind::Content,
            }; 18];
            let mut i = 0;
            while i < 11 {
                out[i].name = COLUMNS[i];
                i += 1;
            }
            out[11].name = BURST[0];
            out[12].name = BURST[1];
            i = 0;
            while i < 4 {
                out[13 + i].name = TAPS[i];
                i += 1;
            }
            out
        };
        const PARAMS: [Param; 8] = [
            Param::new("lead", "frames", "frames").optional(),
            Param::new("first", "count", "").optional(),
            Param::new("cast", "count", "").optional(),
            Param::new("falls", "count", "").optional(),
            Param::new("back", "count", "").optional(),
            Param::new("each", "count", "").optional(),
            Param::new("calm", "count", "").optional(),
            Param::new("calm_round", "frames", "frames").optional(),
        ];
        vec![Record {
            name: "routine.actor",
            version: crate::SIM_API,
            carrier: Carrier::Entity,
            system: "platformer.enemies",
            class: "mover",
            implementation: "gp_sim::routine::Actor",
            about: "Stands a body where a routine's chart says for the song's frame, doing the place's move",
            like: "routine",
            params: &PARAMS,
            tables: &TABLES,
            state: &["ext[0]", "ext[1]", "ext[2]", "ext[plays.word]"],
            reads: &[
                "counters.song",
                "counters.chart",
                "counters.tap_meter",
                "counters.tap_burst",
            ],
            writes: &["self.x", "self.y", "self.vx", "self.vy"],
            ..Record::EMPTY
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three places and three turns of 240 frames, a slide of 30 and a step
    /// of one place; the second turn steps back. The moves: 0 comes round
    /// in 120 frames, 1 in 180 (90 in the second turn), 2 is the entering
    /// move of 30 frames, each actor 15 after the one before, the third
    /// place's first.
    /// The third turn starts with a burst: 4 frames up and 15 going.
    /// The first and third actors are one entity's, the second another's.
    fn chart() -> [Vec<i64>; 14] {
        let turn = |at: i64, slide: i64, step: i64, moves: [(i64, i64); 3]| {
            moves.map(|(m, round)| [at, slide, step, m, round])
        };
        let rows: Vec<[i64; 5]> = [
            turn(0, 30, 1, [(0, 120), (0, 120), (1, 180)]).as_slice(),
            turn(240, 30, 2, [(1, 90), (1, 90), (0, 60)]).as_slice(),
            turn(480, 30, 0, [(0, 120), (0, 120), (1, 180)]).as_slice(),
            &[[720, 0, 0, 0, 0]],
        ]
        .concat();
        let col = |k: usize| rows.iter().map(|r| r[k]).collect::<Vec<i64>>();
        [
            vec![50, 200, 128],
            vec![100, 100, 200],
            vec![60, 60, 100],
            vec![3, 3, 3],
            vec![30, 30, 30],
            vec![15, 30, 0],
            col(0),
            col(1),
            col(2),
            col(3),
            col(4),
            rows.iter()
                .map(|r| if r[0] == 480 { 15 } else { 0 })
                .collect(),
            rows.iter()
                .map(|r| if r[0] == 480 { 4 } else { 0 })
                .collect(),
            vec![0, 1, 0],
        ]
    }

    fn column(n: &str) -> usize {
        (COLUMNS.iter().chain(&BURST).chain(&[CAST]))
            .position(|x| *x == n)
            .unwrap()
    }

    fn stands(who: usize, frame: u64) -> (i64, i64, i64, usize, u64) {
        let c = chart();
        let chart = Chart::of(|n| &c[column(n)]);
        assert_eq!(chart.fault(3), None);
        let s = chart.stands(who, frame);
        (s.x.floor(), s.y.floor(), s.size.floor(), s.mv, s.into)
    }

    #[test]
    fn an_actor_does_its_places_move_round_by_round() {
        assert_eq!(stands(0, 60), (50, 100, 60, 0, 60));
        assert_eq!(stands(0, 130), (50, 100, 60, 0, 10), "its second round");
        assert_eq!(stands(2, 100), (128, 200, 100, 1, 100));
    }

    #[test]
    fn an_actor_slides_to_its_next_place_and_takes_its_move() {
        // Half way through the slide it is half way there, eased.
        assert_eq!(stands(1, 225), (164, 150, 80, 0, 105));
        assert_eq!(stands(1, 240), (128, 200, 100, 0, 0));
        // The last turn has no slide, and the end holds its last frame.
        assert_eq!(stands(1, 719), (200, 100, 60, 0, 119));
        assert_eq!(stands(1, 9000), stands(1, 719));
    }

    #[test]
    fn the_moves_to_come_are_those_of_the_turns_that_start_soon() {
        let c = chart();
        let chart = Chart::of(|n| &c[column(n)]);
        let ahead = |who, frame, frames| {
            let mut m = chart.moves_ahead(who, frame, frames);
            m.sort_unstable();
            m
        };
        let all = |who| ahead(who, 0, 10_000);
        for who in 0..3 {
            // What it shows now is among them, and with no frames ahead
            // the turn that is on is all there is.
            for frame in [0, 10, 100, 300, 500] {
                let now = chart.stands(who, frame).mv;
                assert!(
                    ahead(who, frame, 0).contains(&now),
                    "actor {who} on {frame}"
                );
                assert!(ahead(who, frame, 0).len() <= 2);
            }
            // A turn about to start adds its move, and no more than every
            // turn's.
            let (near, far) = (ahead(who, 230, 5), ahead(who, 230, 10));
            assert!(near.iter().all(|m| far.contains(m)));
            assert!(far.iter().all(|m| all(who).contains(m)));
            assert!(
                far.contains(&chart.stands(who, 240).mv),
                "the turn 10 frames on"
            );
        }
        // Coming in, the entering move and the first turn's own.
        let first = chart.stands(2, 100).mv;
        assert_eq!(ahead(2, 5, 0), {
            let mut m = vec![chart.stands(2, 5).mv, first];
            m.sort_unstable();
            m.dedup();
            m
        });
    }

    #[test]
    fn an_entity_s_actors_are_those_of_its_number() {
        let c = chart();
        let chart = Chart::of(|n| &c[column(n)]);
        let whose = |cast, k| chart.actor(Some(cast), 0, k);
        assert_eq!(
            [whose(0, 0), whose(0, 1), whose(1, 0), whose(1, 1)],
            [Some(0), Some(2), Some(1), None]
        );
        // With none said, an entity's actors are in a row from its first.
        assert_eq!(chart.actor(None, 2, 0), Some(2));
    }

    #[test]
    fn a_step_says_which_way_the_actors_go_round() {
        // One place on in the first turn: the first actor to the second
        // place, and the third round to the first.
        assert_eq!(stands(0, 300), (200, 100, 60, 1, 60));
        assert_eq!(stands(2, 300), (50, 100, 60, 1, 60));
        // The second turn's step of two is one back: in the third turn
        // each is where it began.
        assert_eq!(stands(0, 600), (50, 100, 60, 0, 0));
    }

    #[test]
    fn an_actor_comes_in_after_its_wait() {
        assert_eq!(stands(2, 10), (128, 200, 100, 2, 10), "the first in");
        assert_eq!(stands(1, 10), (200, 100, 60, 2, 0), "still waiting");
        assert_eq!(stands(1, 45), (200, 100, 60, 2, 15));
        // Once in, its move is as far round as the turn is.
        assert_eq!(stands(1, 70), (200, 100, 60, 0, 70));
    }

    #[test]
    fn a_burst_comes_up_to_a_turn_s_start_and_goes() {
        let c = chart();
        let chart = Chart::of(|n| &c[column(n)]);
        assert_eq!(chart.fault(3), None);
        let lit = [240, 475, 477, 480, 485, 494, 495].map(|f| chart.lit(f));
        assert_eq!(lit, [0, 0, 64, 255, 170, 17, 0]);
        // A routine with no such columns has no burst.
        let plain = Chart::of(|n| {
            if BURST.contains(&n) || n == CAST {
                &[]
            } else {
                &c[column(n)]
            }
        });
        assert_eq!((plain.fault(3), plain.lit(480)), (None, 0));
        // A turn whose start has a tap has no burst by itself: the tap's
        // hit sets it off, early or late, on the frame of the hit.
        let cols = [vec![480], vec![0], vec![0], vec![0]];
        let taps = Taps::of(|n| &cols[TAPS.iter().position(|x| *x == n).unwrap()]);
        let held = |i: usize| chart.tapped(&taps, 0, i);
        assert_eq!(
            [held(1), held(2), chart.tapped(&taps, 1, 2)],
            [false, true, false]
        );
        assert_eq!([477, 480].map(|f| chart.lit_but(f, &held)), [0, 0]);
        assert_eq!(
            [476, 477, 485, 492].map(|f| chart.lit_from(477, f)),
            [0, 255, 119, 0]
        );
    }
}
