//! Judging the player's presses against a routine's chart (docs/moves.md,
//! "A routine that answers presses"; GitHub issues 450 and 460). A chart
//! is the taps a routine wants: each in a lane, one lane a button, on a
//! frame of the song, and for a held one how long. [`Taps`] is the charts
//! as one of the model's tables holds them, a chart for each difficulty,
//! and [`Taps::judge`] says what a frame of one lane's button comes to.
//! [`Judge`] is the hook that does it for every lane, keeps the count in
//! the model's counters and fires the model's events, so a game's rules,
//! words and sounds answer a press with no code of the game's own.
//! Nothing fails: a miss empties the meter, and the routine's actors read
//! the meter ([`super::Actor`]).
//!
//! The table, each column an `ext_tables` entry under its name ([`TAPS`]),
//! a row a tap, each chart's in time order: `tap_at`, the song's frame it
//! is wanted on; `tap_lane`, its lane from 0; `tap_hold`, the frames it is
//! held, 0 for a tap; and `tap_chart`, which chart it is of, from 0.
//!
//! A press is judged on the frame the game reads it, against the next tap
//! of its lane not yet judged: within `perfect` frames of the tap's it is
//! perfect, within `good` good, early or late; outside that it is no
//! tap's, and counts for nothing. A tap `good` frames gone with no press
//! is a miss. A held tap is judged at both ends: its press as a tap's, and
//! its end as perfect when the button is still down on its last frame, by
//! how early it was let go within `good` frames of that, and a miss
//! earlier.

use crate::ext::{Ext, ExtCx};
use crate::mechanic::{Carrier, Param, Record, Table, TableKind};

/// The table's columns, by their `ext_tables` names.
pub const TAPS: [&str; 4] = ["tap_at", "tap_lane", "tap_hold", "tap_chart"];

/// The most lanes a [`Judge`] has: it keeps a lane in each of its body's
/// four words.
pub const LANES: usize = 4;

/// The counter that says which chart is played, from 0: the game's to set,
/// before the song starts. A model with none plays chart 0.
pub const CHART: &str = "chart";
/// The counters a judge keeps, each only in a model that has it: the taps
/// hit and missed, the hits in a row, and the meter, 0 to 100.
pub const HITS: &str = "tap_hits";
pub const MISSES: &str = "tap_misses";
pub const RUN: &str = "tap_run";
pub const METER: &str = "tap_meter";
/// The last judgement's lane, and how many frames late it was: below 0
/// for early.
pub const LANE: &str = "tap_lane";
pub const OFF: &str = "tap_off";
/// The song's frame and one of the last hit of a tap that sits on a turn's
/// start, 0 for none yet: the turn's burst is set off by it.
pub const BURST: &str = "tap_burst";
/// The model's counters that are the windows, perfect and good, in place
/// of the `ext_params` while the model has them and they are over 0: a
/// game sets them as a level is picked, so a harder level asks for a
/// closer press (GitHub issue 488).
pub const WINDOWS: [&str; 2] = ["tap_perfect", "tap_good"];

/// The model's events a judge fires, each only in a model that names it,
/// for the grades in [`Grade`]'s order.
pub const EVENTS: [&str; 3] = ["tap.perfect", "tap.good", "tap.miss"];

/// How near a press was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grade {
    Perfect,
    Good,
    Miss,
}

/// One judgement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Judged {
    /// The tap, by its row in the table.
    pub tap: usize,
    pub grade: Grade,
    /// The frames late: below 0 for early.
    pub off: i64,
    /// Of a held tap's end, not its press.
    pub end: bool,
}

/// How near counts, in frames either side of a tap's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Windows {
    pub perfect: u64,
    pub good: u64,
}

impl Windows {
    /// The windows, perfect and good: each its counter's ([`WINDOWS`])
    /// when the model has it over 0, else the entity's param.
    #[must_use]
    pub fn of(params: [i64; 2], counters: [Option<i64>; 2]) -> Self {
        let pick = |k: usize| counters[k].filter(|v| *v > 0).unwrap_or(params[k]).max(0) as u64;
        Windows {
            perfect: pick(0),
            good: pick(1),
        }
    }
}

/// Where a lane is in its chart: how many of its taps are judged, and
/// whether the next is being held. A body's word holds one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Lane {
    pub done: usize,
    pub held: bool,
}

impl Lane {
    #[must_use]
    pub fn of(word: i64) -> Self {
        Lane {
            done: (word.max(0) / 2) as usize,
            held: word & 1 == 1,
        }
    }

    #[must_use]
    pub fn word(self) -> i64 {
        self.done as i64 * 2 + i64::from(self.held)
    }
}

/// A routine's charts as their table holds them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Taps<'a> {
    pub at: &'a [i64],
    pub lane: &'a [i64],
    pub hold: &'a [i64],
    pub chart: &'a [i64],
}

impl<'a> Taps<'a> {
    /// The charts whose columns `column` gives by name ([`TAPS`]).
    pub fn of(mut column: impl FnMut(&str) -> &'a [i64]) -> Self {
        let [at, lane, hold, chart] = TAPS.map(&mut column);
        Self {
            at,
            lane,
            hold,
            chart,
        }
    }

    /// The first thing wrong with them: None for a table [`Taps::judge`]
    /// can read. The columns have one length and nothing below 0, a lane
    /// is below [`LANES`], and a chart's taps of one lane are in time
    /// order, each after the end of the one before.
    #[must_use]
    pub fn fault(&self) -> Option<String> {
        let all = [self.at, self.lane, self.hold, self.chart];
        if all.iter().any(|c| c.len() != self.at.len()) {
            return Some("the taps' columns have one length".into());
        }
        if let Some((name, _)) = (TAPS.iter().zip(all)).find(|(_, c)| c.iter().any(|v| *v < 0)) {
            return Some(format!("the column `{name}` has a number below 0"));
        }
        if let Some(l) = self.lane.iter().find(|l| **l as usize >= LANES) {
            return Some(format!("lane {l} is past the {LANES} a judge has"));
        }
        for a in 0..self.at.len() {
            let same = |b: &usize| self.chart[*b] == self.chart[a] && self.lane[*b] == self.lane[a];
            if let Some(b) = (a + 1..self.at.len()).find(same)
                && self.at[b] <= self.at[a] + self.hold[a]
            {
                return Some(format!(
                    "chart {}, lane {}: the tap on frame {} is no later than the end of the one on frame {}",
                    self.chart[a], self.lane[a], self.at[b], self.at[a]
                ));
            }
        }
        None
    }

    /// One frame of one lane of the chart `chart`: the song is on `now`,
    /// the lane's button is `down`, and `pressed` when it was not the
    /// frame before. `lane` is where the lane stood and is left where it
    /// stands; the judgements made come back, in order.
    pub fn judge(
        &self,
        (chart, of): (i64, usize),
        lane: &mut Lane,
        now: u64,
        (mut pressed, down): (bool, bool),
        w: Windows,
    ) -> Vec<Judged> {
        let now = now as i64;
        let (perfect, good) = (w.perfect as i64, w.good.max(w.perfect) as i64);
        let grade = |off: i64| {
            if off.abs() <= perfect {
                Grade::Perfect
            } else {
                Grade::Good
            }
        };
        let mut mine = (0..self.at.len())
            .filter(|t| self.chart[*t] == chart && self.lane[*t] as usize == of)
            .skip(lane.done);
        let mut out = Vec::new();
        let mut next = mine.next();
        while let Some(tap) = next {
            let (at, end) = (self.at[tap], self.at[tap] + self.hold[tap]);
            let judged = |grade, off, end| Judged {
                tap,
                grade,
                off,
                end,
            };
            if lane.held {
                // Held to its last frame, or let go: near it, or too soon.
                if now < end && down {
                    break;
                }
                let off = (now - end).min(0);
                out.push(match () {
                    () if -off <= good => judged(grade(off), off, true),
                    () => judged(Grade::Miss, off, true),
                });
                lane.held = false;
            } else if pressed && (now - at).abs() <= good {
                out.push(judged(grade(now - at), now - at, false));
                pressed = false;
                if end > at {
                    lane.held = true;
                    continue;
                }
            } else if now > at + good {
                out.push(judged(Grade::Miss, now - at, false));
            } else {
                break;
            }
            lane.done += 1;
            next = mine.next();
        }
        out
    }
}

/// The hook that judges the player's presses: one body of an entity that
/// names it, with the table's columns in its `ext_tables` and, to know
/// which taps sit on a turn's start, the turns' `at`. Its lanes are the
/// model's input actions it is made with, a lane each in order, and its
/// body's four words are theirs.
///
/// Every frame it reads the song's frame as an actor does (the counter
/// `song` and its `ext_params.lead`), judges each lane, and for each
/// judgement adds to the counters and fires the event of its grade
/// ([`EVENTS`]) for its own body. The meter rises `rise` for a perfect
/// and half that for a good, falls `fall` for a miss, and stays in 0 to
/// 100. Its `ext_params`, each optional: `perfect` and `good` (frames;
/// 3 and 6), `rise` and `fall` (10 and 20), `lead`.
pub struct Judge {
    lanes: &'static [&'static str],
}

impl Judge {
    /// The four lanes' input actions with no other said: `lane_0` to
    /// `lane_3`.
    pub const PLAIN: [&'static str; LANES] = ["lane_0", "lane_1", "lane_2", "lane_3"];

    /// A judge whose lanes are the model's input actions `lanes`, in
    /// order.
    ///
    /// # Panics
    /// With more than [`LANES`].
    #[must_use]
    pub fn new(lanes: &'static [&'static str]) -> Self {
        assert!(lanes.len() <= LANES, "a judge has {LANES} lanes at most");
        Judge { lanes }
    }
}

impl Default for Judge {
    fn default() -> Self {
        Judge::new(&Self::PLAIN)
    }
}

impl Ext for Judge {
    fn step(&self, cx: &mut ExtCx<'_>) {
        let kind = cx.spec.kind(cx.me);
        let taps = Taps::of(|name| {
            kind.ext_tables
                .get(name)
                .map(Vec::as_slice)
                .unwrap_or_else(|| {
                    panic!(
                        "the model gives entity `{}`'s ext hook no `ext_tables.{name}`",
                        kind.name
                    )
                })
        });
        let starts = kind.ext_tables.get("at").map_or(&[][..], Vec::as_slice);
        let song = cx.counter(super::SONG).unwrap_or_else(|| {
            panic!(
                "the model has no counter `{}`: a judge reads the song's frame from it",
                super::SONG
            )
        });
        let param = |name: &str, plain: i64| {
            if cx.has_param(name) {
                cx.param(name).floor()
            } else {
                plain
            }
        };
        let now = (song + param("lead", 0)).max(0) as u64;
        let w = Windows::of(
            [param("perfect", 3), param("good", 6)],
            WINDOWS.map(|name| cx.counter(name)),
        );
        let (rise, fall) = (param("rise", 10), param("fall", 20));
        let chart = cx.counter(CHART).unwrap_or(0);
        let mut made = Vec::new();
        for (of, action) in self.lanes.iter().enumerate() {
            let mut lane = Lane::of(cx.me.ext[of]);
            let buttons = (cx.pressed(action), cx.held(action));
            made.extend(
                (taps
                    .judge((chart, of), &mut lane, now, buttons, w)
                    .into_iter())
                .map(|j| (of, j)),
            );
            cx.me.ext[of] = lane.word();
        }
        let Some((lane, last)) = made.last().copied() else {
            return;
        };
        let was = |name: &str| cx.counter(name).unwrap_or(0);
        let (mut hits, mut misses, mut run) = (was(HITS), was(MISSES), was(RUN));
        let (mut meter, mut burst) = (was(METER), was(BURST));
        for (_, j) in &made {
            match j.grade {
                Grade::Miss => {
                    (misses, run, meter) = (misses + 1, 0, meter - fall);
                }
                grade => {
                    let by = if grade == Grade::Perfect {
                        rise
                    } else {
                        rise / 2
                    };
                    (hits, run, meter) = (hits + 1, run + 1, meter + by);
                    if !j.end && starts.contains(&taps.at[j.tap]) {
                        burst = now as i64 + 1;
                    }
                }
            }
            meter = meter.clamp(0, 100);
            cx.fire_own(EVENTS[j.grade as usize]);
        }
        for (name, value) in [
            (HITS, hits),
            (MISSES, misses),
            (RUN, run),
            (METER, meter),
            (BURST, burst),
            (LANE, lane as i64),
            (OFF, last.off),
        ] {
            cx.set_counter(name, value);
        }
    }

    fn describe(&self) -> Vec<Record> {
        const TABLES: [Table; 5] = {
            let mut out = [Table {
                name: "at",
                kind: TableKind::Content,
            }; 5];
            let mut i = 0;
            while i < 4 {
                out[i].name = TAPS[i];
                i += 1;
            }
            out
        };
        const PARAMS: [Param; 5] = [
            Param::new("perfect", "frames", "frames").optional(),
            Param::new("good", "frames", "frames").optional(),
            Param::new("rise", "count", "").optional(),
            Param::new("fall", "count", "").optional(),
            Param::new("lead", "frames", "frames").optional(),
        ];
        vec![Record {
            name: "routine.judge",
            version: crate::SIM_API,
            carrier: Carrier::Entity,
            system: "platformer.enemies",
            class: "economy",
            implementation: "gp_sim::routine::Judge",
            about: "Judges the player's presses in each lane against a chart's taps on the song's frame, and keeps the hits, misses, run and meter",
            like: "routine",
            params: &PARAMS,
            tables: &TABLES,
            state: &["ext[0]", "ext[1]", "ext[2]", "ext[3]"],
            reads: &["counters.song", "counters.chart", "input"],
            writes: &["counters"],
            ..Record::EMPTY
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chart 0: lane 0 has a tap on frame 100 and one on 200 held 60
    /// frames; lane 1 one on 100. Chart 1: lane 0 has one on 130.
    const TABLE: [[i64; 4]; 4] = [
        [100, 0, 0, 0],
        [100, 1, 0, 0],
        [200, 0, 60, 0],
        [130, 0, 0, 1],
    ];

    /// Lane 0 of chart 0 played: the button is down on the frames `down`
    /// gives. Each judgement with its frame.
    fn played(down: impl Fn(u64) -> bool) -> Vec<(u64, usize, Grade, i64, bool)> {
        let col = |k: usize| TABLE.iter().map(|r| r[k]).collect::<Vec<i64>>();
        let c = [col(0), col(1), col(2), col(3)];
        let taps = Taps::of(|n| &c[TAPS.iter().position(|x| *x == n).unwrap()]);
        assert_eq!(taps.fault(), None);
        let w = Windows {
            perfect: 3,
            good: 6,
        };
        let (mut lane, mut out) = (Lane::default(), Vec::new());
        for now in 0..300u64 {
            let buttons = (down(now) && !(now > 0 && down(now - 1)), down(now));
            let mut word = Lane::of(lane.word());
            for j in taps.judge((0, 0), &mut word, now, buttons, w) {
                out.push((now, j.tap, j.grade, j.off, j.end));
            }
            lane = word;
        }
        out
    }

    #[test]
    fn a_press_is_judged_against_its_lane_s_next_tap_early_or_late() {
        use Grade::{Good, Miss, Perfect};
        // Two frames early is perfect and five late good; a press far
        // from any tap is none's. The held tap, let go four frames before
        // its end, is good there; held to its end it is perfect.
        let early = played(|f| f == 98 || f == 150 || (205..256).contains(&f));
        assert_eq!(
            early,
            [
                (98, 0, Perfect, -2, false),
                (205, 2, Good, 5, false),
                (256, 2, Good, -4, true)
            ]
        );
        let through = played(|f| f == 105 || (200..290).contains(&f));
        assert_eq!(through[0], (105, 0, Good, 5, false));
        assert_eq!(through[2], (260, 2, Perfect, 0, true));
        // No press: each tap is a miss once it is past the window. One
        // pressed and let go at once misses its end.
        assert_eq!(
            played(|_| false),
            [(107, 0, Miss, 7, false), (207, 2, Miss, 7, false)]
        );
        assert_eq!(played(|f| f == 200)[2..], [(201, 2, Miss, -59, true)]);
        // A window is its counter's while the model has it over 0.
        let w = Windows::of([3, 6], [None, Some(4)]);
        assert_eq!((w.perfect, w.good), (3, 4));
        assert_eq!(Windows::of([3, 6], [Some(0), None]).perfect, 3);
    }
}
