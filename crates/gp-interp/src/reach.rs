//! Reachability: which standing places a level's player can get to, and
//! whether the goal is one of them, found by running the player's own
//! movement mechanics in the simulation (research spike,
//! docs/research/mechanics.md).
//!
//! A generated level is playable under a model's mechanics when the goal
//! can be reached from the player's spawn. This module answers that by
//! search: from each place the player stands, it tries a fixed set of
//! moves (walk a step, jump with and without running, held for a short or
//! a long time, steered for part or all of the jump), each one a run of
//! `gp_sim::step_with_ext` with the player alone in the level, and follows every
//! landing it hasn't seen. The moves are the model's, so a change to the
//! jump's numbers changes what's reachable with no code changed here.
//!
//! [`envelope`] measures the jump itself on a flat floor: how high it
//! rises and how far it carries walking and running. That is the
//! mechanic's reachable envelope, the facts a level generator needs.
//!
//! The model's `ext` hooks run as they do in the interpreter, through the
//! game's module, so a hooked player moves as it plays. Limits, all
//! on purpose for a spike: enemies, exits and state machines other than the
//! game's own are left out (only the player's spawn is kept); a landing is keyed by its whole pixel and
//! restarts with no speed, so momentum carried from one move into the
//! next isn't searched; and the moves are a sample, so "unreachable"
//! means no sampled move gets there.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use gp_sim::spec::{EventKind, Role};
use gp_sim::world::ground_under;
use gp_sim::{Fx, Spec, World};

use crate::places::Places;
use crate::variant::{Edit, Sim, Variant};

/// The most frames one move may take before it's given up.
pub(crate) const LIMIT: u32 = 600;

/// What [`reach`] found in one level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reach {
    pub level: String,
    /// Every place the player stood still, as whole pixels `[x, y]`, in
    /// the order they were found. The first is the spawn.
    pub stands: Vec<[i64; 2]>,
    /// The places from the spawn to the one the goal was reached from,
    /// when it was.
    pub goal_path: Option<Vec<[i64; 2]>>,
    /// Moves that ended with the player dead.
    pub deaths: u64,
    /// Moves simulated, and the frames they took.
    pub moves: u64,
    pub frames: u64,
}

/// How far a jump carries, measured on a flat floor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Envelope {
    /// Pixels from the takeoff to the highest point, whole pixels, with
    /// the jump held to its top.
    pub rise: i64,
    /// Frames from takeoff to landing.
    pub airtime: u32,
    /// Pixels carried while holding a direction, walking and (when the
    /// player can run) running. Speed is built up before the takeoff.
    pub walk_distance: i64,
    pub run_distance: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dir {
    Left,
    Right,
}

/// One move: hold a direction (with run, perhaps) for `runup` frames,
/// then, for a jump, press it and hold it `hold` frames, holding the
/// direction for `steer` frames after the press (`None`: until landing).
/// A move without a jump holds the direction for `steer` frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Move {
    pub(crate) dir: Option<Dir>,
    pub(crate) run: bool,
    pub(crate) runup: u32,
    pub(crate) jump: Option<u32>,
    pub(crate) steer: Option<u32>,
}

pub(crate) enum End {
    Stand(Fx, Fx),
    Died,
    Goal,
    TimedOut,
}

/// The player's buttons, by the model's actions.
pub(crate) struct Pad {
    pub(crate) left: u8,
    pub(crate) right: u8,
    pub(crate) run: u8,
    pub(crate) jump: u8,
}

pub(crate) fn player_kind(spec: &Spec, level: usize) -> Result<usize, String> {
    spec.levels[level]
        .spawns
        .iter()
        .map(|s| s.kind)
        .find(|k| spec.kinds[*k].role == Role::Player)
        .ok_or(format!(
            "level {}: no player spawn",
            spec.levels[level].name
        ))
}

pub(crate) fn pad(spec: &Spec, kind: usize) -> Result<Pad, String> {
    let k = &spec.kinds[kind];
    let run = k
        .run
        .as_ref()
        .ok_or(format!("{}: the player has no `run`", k.name))?;
    let jump = k
        .jump
        .as_ref()
        .ok_or(format!("{}: the player has no `jump`", k.name))?;
    Ok(Pad {
        left: spec.actions[run.left].mask,
        right: spec.actions[run.right].mask,
        run: run.run.map_or(0, |(_, a)| spec.actions[a].mask),
        jump: spec.actions[jump.action].mask,
    })
}

/// The moves to try from each place, from the player's mechanics: holds
/// only matter for a jump with `gravity_held`, run-ups only for a run with
/// acceleration, and running only when the player can run.
pub(crate) fn moves(spec: &Spec, kind: usize) -> Vec<Move> {
    let k = &spec.kinds[kind];
    let run = k.run.as_ref();
    let jump = k.jump.as_ref();
    let held = jump.is_some_and(|j| {
        j.gravity_held.is_some() || j.bands.iter().any(|b| b.gravity_held.is_some())
    });
    let holds: &[u32] = if held { &[1, 8, LIMIT] } else { &[LIMIT] };
    let runs: &[bool] = if run.is_some_and(|r| r.run.is_some()) {
        &[false, true]
    } else {
        &[false]
    };
    let runups: &[u32] = if run.is_some_and(|r| r.acceleration.is_some()) {
        &[0, 32]
    } else {
        &[0]
    };
    let mut out = Vec::new();
    for &hold in holds {
        out.push(Move {
            dir: None,
            run: false,
            runup: 0,
            jump: Some(hold),
            steer: Some(0),
        });
    }
    for dir in [Dir::Left, Dir::Right] {
        for &run in runs {
            out.push(Move {
                dir: Some(dir),
                run,
                runup: 0,
                jump: None,
                steer: Some(16),
            });
            for &runup in runups {
                for &hold in holds {
                    for steer in [Some(8), Some(16), None] {
                        out.push(Move {
                            dir: Some(dir),
                            run,
                            runup,
                            jump: Some(hold),
                            steer,
                        });
                    }
                }
            }
        }
    }
    out
}

/// Runs one move from the world `w` (the player standing still) and says
/// how it ended. Counts the frames into `frames`.
fn play(v: &Variant, pad: &Pad, p: usize, mut w: World, m: Move, frames: &mut u64) -> End {
    let mut took_off = false;
    for t in 0..LIMIT {
        let since = t.checked_sub(m.runup);
        let landed = took_off && w.bodies[p].on_ground;
        let dir_on = match (since, m.jump, m.steer) {
            (None, _, _) => true,
            (Some(s), _, Some(n)) => s < n,
            (Some(_), _, None) => !landed,
        };
        let jump_on = matches!((since, m.jump), (Some(s), Some(h)) if s < h && !landed);
        let mut buttons = 0;
        if dir_on {
            buttons |= match m.dir {
                Some(Dir::Left) => pad.left,
                Some(Dir::Right) => pad.right,
                None => 0,
            };
            if m.run && m.dir.is_some() {
                buttons |= pad.run;
            }
        }
        if jump_on {
            buttons |= pad.jump;
        }
        let events = v.step(&mut w, buttons);
        *frames += 1;
        for e in &events {
            if e.entity == Some(p) && e.kind == EventKind::PLAYER_DIED {
                return End::Died;
            }
            if e.entity == Some(p) && e.kind == EventKind::GOAL_REACHED {
                return End::Goal;
            }
        }
        let b = w.bodies[p];
        if m.jump.is_some() && since.is_some() && !b.on_ground {
            took_off = true;
        }
        let done_jumping = m.jump.is_none() || took_off || since.is_some_and(|s| s > 2);
        if since.is_some() && !dir_on && !jump_on && done_jumping && b.on_ground && b.vx == Fx::ZERO
        {
            return End::Stand(b.x, b.y);
        }
    }
    End::TimedOut
}

/// Places the player of `w` at `x`, `y`, still, standing if there's ground
/// under it.
fn place(spec: &Spec, w: &mut World, p: usize, x: Fx, y: Fx) {
    let level = &spec.levels[w.level];
    let mut b = w.bodies[p];
    b.x = x;
    b.y = y;
    b.vx = Fx::ZERO;
    b.vy = Fx::ZERO;
    b.band = 0;
    b.buffer = 0;
    b.on_ground = ground_under(level, spec.kind(&b), &b);
    b.air = 0;
    w.bodies[p] = b;
    w.prev = 0;
    w.held = 0;
}

/// Searches `level` (an index into `spec.levels`) for every place its
/// player can stand, from its spawn, by the player's own moves, with the
/// model's hooks through `sim`.
pub fn reach(spec: &Spec, level: usize, sim: &dyn Sim) -> Result<Reach, String> {
    let kind = player_kind(spec, level)?;
    let v = sim.open(spec, &Edit::Alone(level))?;
    let spec = &v.spec;
    let p = 0;
    let pad = pad(spec, kind)?;
    let tries = moves(spec, kind);
    let mut base = World::power_on(spec);
    let mut frames = 0;
    // Let the player settle on the ground.
    let settle = Move {
        dir: None,
        run: false,
        runup: 0,
        jump: None,
        steer: Some(0),
    };
    let (sx, sy) = match play(&v, &pad, p, base.clone(), settle, &mut frames) {
        End::Stand(x, y) => (x, y),
        _ => {
            return Err(format!(
                "level {}: the player doesn't come to stand at its spawn",
                spec.levels[level].name
            ));
        }
    };
    place(spec, &mut base, p, sx, sy);

    let key = |x: Fx, y: Fx| [x.floor(), y.floor()];
    let mut stands = vec![key(sx, sy)];
    let mut at: BTreeMap<[i64; 2], (Fx, Fx, Option<usize>)> = BTreeMap::new();
    at.insert(key(sx, sy), (sx, sy, None));
    let mut queue = VecDeque::from([key(sx, sy)]);
    let (mut deaths, mut count) = (0, 0);
    let mut goal_from = None;
    while let Some(here) = queue.pop_front() {
        let (x, y, _) = at[&here];
        for m in &tries {
            let mut w = base.clone();
            place(spec, &mut w, p, x, y);
            count += 1;
            match play(&v, &pad, p, w, *m, &mut frames) {
                End::Stand(nx, ny) => {
                    let k = key(nx, ny);
                    if let std::collections::btree_map::Entry::Vacant(e) = at.entry(k) {
                        let from = stands.iter().position(|s| *s == here);
                        e.insert((nx, ny, from));
                        stands.push(k);
                        queue.push_back(k);
                    }
                }
                End::Died => deaths += 1,
                End::Goal => {
                    if goal_from.is_none() {
                        goal_from = Some(here);
                    }
                }
                End::TimedOut => {}
            }
        }
        if goal_from.is_some() {
            break;
        }
    }
    let goal_path = goal_from.map(|mut k| {
        let mut path = vec![k];
        while let Some(i) = at[&k].2 {
            k = stands[i];
            path.push(k);
        }
        path.reverse();
        path
    });
    Ok(Reach {
        level: spec.levels[level].name.clone(),
        stands,
        goal_path,
        deaths,
        moves: count,
        frames,
    })
}

/// Measures the player's jump on a flat floor, made here: a level of
/// `level`'s tile size, one row of solid cells under a long open row, with
/// no pit and no goal. `sim` is the model's hooks, as for [`reach`].
pub fn envelope(spec: &Spec, level: usize, sim: &dyn Sim) -> Result<Envelope, String> {
    let kind = player_kind(spec, level)?;
    let v = sim.open(spec, &Edit::AloneFlat(level))?;
    let spec = &v.spec;
    let p = 0;
    let pad = pad(spec, kind)?;
    let base = World::power_on(spec);
    let measure = |run: bool| -> Result<(i64, u32, i64), String> {
        let mut w = base.clone();
        let mut t = 0;
        // Settle, then run up for long enough to reach top speed.
        let mut took = None;
        let (mut x0, mut y0, mut top) = (0, 0, 0);
        while t < 4 * LIMIT {
            let b = w.bodies[p];
            let runup = 64;
            let mut buttons = 0;
            if t >= 16 && took.is_none_or(|_| !b.on_ground) {
                buttons |= pad.right;
                if run {
                    buttons |= pad.run;
                }
            }
            if t >= 16 + runup && (took.is_none() || !b.on_ground) {
                buttons |= pad.jump;
            }
            if took.is_none() && buttons & pad.jump != 0 {
                x0 = b.x.floor();
                y0 = b.y.floor();
                top = y0;
                took = Some(t);
            }
            v.step(&mut w, buttons);
            t += 1;
            let b = w.bodies[p];
            if let Some(start) = took {
                top = top.min(b.y.floor());
                if b.on_ground && t > start + 1 {
                    return Ok((y0 - top, t - start, b.x.floor() - x0));
                }
            }
        }
        Err("the jump didn't land on the flat floor".into())
    };
    let (rise, airtime, walk_distance) = measure(false)?;
    let run_distance = if pad.run != 0 {
        Some(measure(true)?.2)
    } else {
        None
    };
    Ok(Envelope {
        rise,
        airtime,
        walk_distance,
        run_distance,
    })
}

/// A run through a level with everything in it, found by search: the
/// buttons for each frame from power-on to the goal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playthrough {
    pub level: String,
    /// Controller 1's buttons on each frame, from power-on, ending on the
    /// frame the goal is reached.
    pub buttons: Vec<u8>,
    /// The places the player stood on the way, as whole pixels.
    pub stands: Vec<[i64; 2]>,
    /// Moves simulated, frames simulated and places searched.
    pub moves: u64,
    pub frames: u64,
    pub searched: usize,
    /// The most whole states kept at one time: a place's goes once the
    /// search has gone on from it.
    pub held: usize,
}

/// The most places [`playthrough`] searches before it gives up.
pub const PLAYTHROUGH_LIMIT: usize = 4000;

/// Whether the game's own state machines freeze the world now: a death,
/// a level end or the game's end.
pub(crate) fn game_frozen(spec: &Spec, w: &World) -> bool {
    w.machines
        .iter()
        .zip(&spec.machines)
        .any(|(m, s)| s.states[m.state].freeze)
}

/// One move played in the whole world, its buttons recorded.
pub(crate) fn play_recorded(
    v: &Variant,
    pad: &Pad,
    p: usize,
    w: &mut World,
    m: Move,
    out: &mut Vec<u8>,
) -> End {
    let mut took_off = false;
    for t in 0..LIMIT {
        let since = t.checked_sub(m.runup);
        let landed = took_off && w.bodies[p].on_ground;
        let dir_on = match (since, m.jump, m.steer) {
            (None, _, _) => true,
            (Some(s), _, Some(n)) => s < n,
            (Some(_), _, None) => !landed,
        };
        let jump_on = matches!((since, m.jump), (Some(s), Some(h)) if s < h && !landed);
        let mut buttons = 0;
        if dir_on {
            buttons |= match m.dir {
                Some(Dir::Left) => pad.left,
                Some(Dir::Right) => pad.right,
                None => 0,
            };
            if m.run && m.dir.is_some() {
                buttons |= pad.run;
            }
        }
        if jump_on {
            buttons |= pad.jump;
        }
        let events = v.step(w, buttons);
        out.push(buttons);
        for e in &events {
            if e.entity == Some(p) && e.kind == EventKind::GOAL_REACHED {
                return End::Goal;
            }
            if e.entity == Some(p) && e.kind == EventKind::PLAYER_DIED {
                return End::Died;
            }
        }
        if game_frozen(v, w) || !w.bodies[p].active() {
            return End::Died;
        }
        let b = w.bodies[p];
        if m.jump.is_some() && since.is_some() && !b.on_ground {
            took_off = true;
        }
        let done_jumping = m.jump.is_none() || took_off || since.is_some_and(|s| s > 2);
        if since.is_some() && !dir_on && !jump_on && done_jumping && b.on_ground && b.vx == Fx::ZERO
        {
            return End::Stand(b.x, b.y);
        }
    }
    End::TimedOut
}

/// Searches for a run through `level` from power-on to its goal, with
/// every entity of the level in it, by the player's own moves (the same
/// moves [`reach`] tries). Breadth first over the places the player comes
/// to stand, each kept with the whole world as it is when the player
/// stands there, so enemies, timers and the game's rules play as they do
/// in a run. The first time a place is reached is the one kept. Returns
/// `None` when no run is found within [`PLAYTHROUGH_LIMIT`] places. The
/// buttons replay to the same run in the interpreter, since the search is
/// the simulation.
pub fn playthrough(
    spec: &Spec,
    level: usize,
    sim: &dyn Sim,
) -> Result<Option<Playthrough>, String> {
    let kind = player_kind(spec, level)?;
    let v = sim.open(spec, &Edit::StartAt(level))?;
    let spec = &v.spec;
    let pad = pad(spec, kind)?;
    let tries = moves(spec, kind);
    let mut w = World::power_on(spec);
    let p = w
        .bodies
        .iter()
        .position(|b| b.kind == kind)
        .ok_or("no player at power-on")?;
    let (mut moves_n, mut frames) = (0u64, 0u64);
    let settle = Move {
        dir: None,
        run: false,
        runup: 0,
        jump: None,
        steer: Some(0),
    };
    let mut first = Vec::new();
    match play_recorded(&v, &pad, p, &mut w, settle, &mut first) {
        End::Stand(..) => {}
        _ => {
            return Err(format!(
                "level {}: the player doesn't come to stand at its spawn",
                spec.levels[level].name
            ));
        }
    }
    frames += first.len() as u64;
    let key = |w: &World| [w.bodies[p].x.floor(), w.bodies[p].y.floor()];
    // Each place: where it is, its buttons so far, and where it came from.
    let mut nodes: Vec<([i64; 2], Vec<u8>, Option<usize>)> = vec![(key(&w), first, None)];
    let mut seen = BTreeSet::from([key(&w)]);
    let mut places = Places::from(w);
    let mut queue = VecDeque::from([0usize]);
    while let Some(i) = queue.pop_front() {
        let here = places.take(i);
        for m in &tries {
            let mut w = here.clone();
            let mut buttons = Vec::new();
            moves_n += 1;
            let end = play_recorded(&v, &pad, p, &mut w, *m, &mut buttons);
            frames += buttons.len() as u64;
            match end {
                End::Goal => {
                    let mut all = nodes[i].1.clone();
                    all.extend(buttons);
                    let mut stands = vec![key(&w)];
                    let mut at = Some(i);
                    while let Some(j) = at {
                        stands.push(nodes[j].0);
                        at = nodes[j].2;
                    }
                    stands.reverse();
                    return Ok(Some(Playthrough {
                        level: spec.levels[level].name.clone(),
                        buttons: all,
                        stands,
                        moves: moves_n,
                        frames,
                        searched: nodes.len(),
                        held: places.most(),
                    }));
                }
                End::Stand(..) => {
                    let k = key(&w);
                    if seen.contains(&k) || nodes.len() >= PLAYTHROUGH_LIMIT {
                        continue;
                    }
                    let mut all = nodes[i].1.clone();
                    all.extend(buttons);
                    seen.insert(k);
                    queue.push_back(places.push(w));
                    nodes.push((k, all, Some(i)));
                }
                End::Died | End::TimedOut => {}
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
pub(crate) mod tests {
    //! Moss Hop's model (templates/mosshop, our own game) on made-up
    //! levels: none of them is the game's level.

    use super::*;
    use crate::Lifted;
    use crate::compile::compile;
    use crate::variant::NativeSim;
    use gp_model::Model;
    use gp_sim::{Exts, step_with_ext};

    const MODEL: &str = include_str!("../../../templates/mosshop/model.toml");
    const MAP: &str = include_str!("../../../assets/mosshop.toml");

    pub(crate) const METATILES: &str = r#"
schema = 1
asset = "metatiles"

[[metatile]]
tiles = [0, 0, 0, 0]
solid = 0
kind = 0

[[metatile]]
tiles = [1, 1, 1, 1]
solid = 1
kind = 0

[[metatile]]
tiles = [2, 2, 2, 2]
solid = 1
kind = 0

[[metatile]]
tiles = [3, 3, 3, 3]
solid = 1
kind = 0

[[metatile]]
tiles = [4, 4, 4, 4]
solid = 0
kind = 0

[[metatile]]
tiles = [5, 5, 5, 5]
solid = 0
kind = 0

[[metatile]]
tiles = [6, 6, 6, 6]
solid = 1
kind = 2

[[metatile]]
tiles = [7, 7, 7, 7]
solid = 1
kind = 0

[[metatile]]
tiles = [8, 8, 8, 8]
solid = 0
kind = 5
"#;

    pub(crate) const SLUGS: &str = r#"
schema = 1
asset = "slugs"

[[row]]
start = 64
end = 96

[[row]]
start = 160
end = 192
"#;

    /// A 32 by 15 level whose rows 0 to 11 are sky but for `extra`
    /// (`(row, column, char)`) and rows 12 to 14 ground, with a gap of
    /// `gap` columns from column 12.
    pub(crate) fn level(gap: usize, extra: &[(usize, usize, char)]) -> String {
        let mut rows: Vec<Vec<char>> = (0..15)
            .map(|r| {
                let c = match r {
                    12 => 'M',
                    13 | 14 => 'S',
                    _ => '.',
                };
                vec![c; 32]
            })
            .collect();
        for row in rows.iter_mut().skip(12) {
            for c in row.iter_mut().skip(12).take(gap) {
                *c = '.';
            }
        }
        for &(r, c, ch) in extra {
            rows[r][c] = ch;
        }
        let rows: Vec<String> = rows
            .into_iter()
            .map(|r| format!("  \"{}\",", r.into_iter().collect::<String>()))
            .collect();
        format!(
            "schema = 1\nasset = \"level\"\nrows = [\n{}\n]\n",
            rows.join("\n")
        )
    }

    pub(crate) fn spec(level_text: String) -> Spec {
        let model = Model::parse(MODEL).unwrap();
        let mut files = BTreeMap::new();
        files.insert("assets.toml".to_owned(), MAP.to_owned());
        files.insert("metatiles.toml".to_owned(), METATILES.to_owned());
        files.insert("slugs.toml".to_owned(), SLUGS.to_owned());
        files.insert("level.toml".to_owned(), level_text);
        compile(&model, &Lifted { files }).unwrap()
    }

    /// Moss Hop names the same state paths as before mapping schema 5 and
    /// platformer 0.4.7: its slugs patrol, with no hook, words or path, so
    /// its state gains no `ext`, `home_x`, `path_back` or `wait`, and its
    /// recorded traces and hashes stay as they were.
    #[test]
    fn moss_hops_state_names_no_mechanic_words_or_path_state() {
        let s = spec(level(0, &[]));
        for k in &s.kinds {
            assert!(!crate::state::keeps_words(k), "{}", k.name);
            assert!(!crate::state::follows_path(k), "{}", k.name);
        }
        let w = gp_sim::World::power_on(&s);
        let names: Vec<String> = crate::state::leaves(&s, &w)
            .iter()
            .map(|(p, _)| gp_model::path::display(p))
            .collect();
        let added = |n: &str| {
            n.contains(".ext[")
                || [".home_x", ".home_y", ".path_back", ".wait"]
                    .iter()
                    .any(|s| n.ends_with(s))
        };
        assert!(!names.iter().any(|n| added(n)), "{names:?}");
        assert!(names.iter().any(|n| n == "entities.slug[0].x"), "{names:?}");
    }

    #[test]
    fn the_jump_envelope_is_the_models_arc() {
        let e = envelope(&spec(level(0, &[])), 0, &NativeSim(&Exts::new())).unwrap();
        // Speed -5 and gravity 0.25 rise 47.5 pixels, from y 176 to 128.5,
        // the top the jump-height baseline records as 128 (docs/model.md).
        assert_eq!(e.rise, 48, "{e:?}");
        assert_eq!(e.airtime, 40, "{e:?}");
        // One and two pixels a frame for the whole airtime.
        assert_eq!(e.walk_distance, i64::from(e.airtime));
        assert_eq!(e.run_distance, Some(2 * i64::from(e.airtime)));
    }

    #[test]
    fn a_flat_level_reaches_the_goal() {
        let r = reach(&spec(level(0, &[])), 0, &NativeSim(&Exts::new())).unwrap();
        assert!(r.goal_path.is_some(), "{r:?}");
        assert_eq!(r.stands[0], [24, 176]);
    }

    #[test]
    fn five_columns_of_gap_are_cleared_and_six_arent() {
        // A running jump carries 80 pixels, so five columns (80 pixels)
        // are the widest gap it clears and six aren't cleared.
        let near = reach(&spec(level(5, &[])), 0, &NativeSim(&Exts::new())).unwrap();
        assert!(near.goal_path.is_some(), "{near:?}");
        assert!(near.deaths > 0, "walking into the gap falls in");
        let far = reach(&spec(level(6, &[])), 0, &NativeSim(&Exts::new())).unwrap();
        assert!(far.goal_path.is_none(), "{:?}", far.stands);
        // Nothing past the gap is reached.
        assert!(far.stands.iter().all(|s| s[0] < 12 * 16));
    }

    #[test]
    fn a_wall_three_blocks_high_is_climbed_and_four_isnt() {
        let wall =
            |n: usize| -> Vec<(usize, usize, char)> { (0..n).map(|i| (11 - i, 16, 'B')).collect() };
        // The jump rises 48 pixels, so a wall 48 high is just climbed: the
        // player stands on its top, 48 pixels above the ground's 176.
        let low = reach(&spec(level(0, &wall(3))), 0, &NativeSim(&Exts::new())).unwrap();
        assert!(low.goal_path.is_some(), "{low:?}");
        assert!(low.stands.iter().any(|s| s[1] == 176 - 48), "{low:?}");
        let high = reach(&spec(level(0, &wall(4))), 0, &NativeSim(&Exts::new())).unwrap();
        assert!(high.goal_path.is_none(), "{:?}", high.stands);
    }

    /// GitHub issue 296: the flat view gives Moss Hop's screen places
    /// frame for frame. Each body's place in the game's terms (its lane,
    /// its distance and its height, as the test theme's actors read them
    /// from the body) goes through the view to the very pixel the body is
    /// at today, on every frame of a run to the goal, jumps and all.
    #[test]
    fn the_flat_view_gives_moss_hop_s_screen_places_frame_for_frame() {
        use gp_theme_records::{actor, place};
        let view = place::from_text(include_str!(concat!(
            "../../gp-cli/tests/fixtures/format-v1/blocks-src",
            "/views/flat.toml"
        )))
        .unwrap();
        assert_eq!(view.kind, place::FLAT);
        let actors = [
            actor::from_text(include_str!(concat!(
                "../../gp-cli/tests/fixtures/format-v1/blocks-src",
                "/actors/hopper.toml"
            )))
            .unwrap(),
            actor::from_text(include_str!(concat!(
                "../../gp-cli/tests/fixtures/format-v1/blocks-src",
                "/actors/slug.toml"
            )))
            .unwrap(),
        ];
        let spec = spec(level(3, &[]));
        let p = playthrough(&spec, 0, &NativeSim(&Exts::new()))
            .unwrap()
            .expect("a run");
        let mut w = World::power_on(&spec);
        let (mut frames, mut places, mut jumped) = (0, 0, false);
        for &b in &p.buttons {
            step_with_ext(&spec, &mut w, b, &Exts::new());
            frames += 1;
            for (i, body) in w.bodies.iter().enumerate() {
                let kind = &spec.kinds[body.kind].name;
                let Some(a) = actors.iter().find(|a| a.body.as_deref() == Some(kind)) else {
                    continue;
                };
                let field = |f: &str| crate::state::body_field(&spec, &w, i, f);
                let at = a.place.as_ref().unwrap().at(&field).unwrap();
                assert_eq!(
                    view.screen(at).unwrap(),
                    [body.x.floor(), body.y.floor()],
                    "frame {frames}, body {i} ({kind})"
                );
                jumped |= kind == "player" && !body.on_ground;
                places += 1;
            }
        }
        assert!(
            frames > 100 && places > frames && jumped,
            "{frames} {places} {jumped}"
        );
    }

    /// The search plays the level with its slugs in it, and its buttons
    /// replay to the goal from power-on in the same simulation.
    #[test]
    fn a_playthrough_with_the_slugs_replays_to_the_goal() {
        let spec = spec(level(3, &[]));
        let p = playthrough(&spec, 0, &NativeSim(&Exts::new()))
            .unwrap()
            .expect("a run");
        let mut w = World::power_on(&spec);
        let mut goal = false;
        for &b in &p.buttons {
            let events = step_with_ext(&spec, &mut w, b, &Exts::new());
            goal |= events.iter().any(|e| e.kind == EventKind::GOAL_REACHED);
        }
        assert!(goal, "{p:?}");
        assert_eq!(p.stands[0], [24, 176]);
        // GitHub issue 354: a place gone on from keeps no state.
        assert!(p.held * 2 < p.searched, "{} of {}", p.held, p.searched);
    }

    /// A shell walker in a classic platformer's style (walk, fall, a stomp that
    /// leaves a shell, a kick), made of platformer components with made-up
    /// numbers, added to Moss Hop: the composed model compiles and its
    /// reachability is Moss Hop's, since the player's mechanics didn't
    /// change (docs/research/mechanics.md, "Composition example").
    #[test]
    fn a_composed_enemy_leaves_the_players_reach_alone() {
        const SHELL: &str = r#"
[entities.shell_walker]
role = "enemy"
size = [16, 16]
tile_collision = true
hitbox = { x = 2, y = 4, w = 12, h = 12 }
walk = { speed = "0.5" }
fall = { gravity = "0.25", max_fall = 4 }
contact = { stomp_depth = 7, bounce = -3, keep_on_stomp = true, otherwise = "kill-player" }

[entities.shell_walker.machine]
initial = "walking"

[[entities.shell_walker.machine.states.walking.transition]]
on = "enemy.stomped"
to = "still"

[entities.shell_walker.machine.states.still.set]
walk = { speed = 0 }
contact = { otherwise = "kick" }

[[entities.shell_walker.machine.states.still.transition]]
on = "enemy.kicked"
to = "sliding"

[entities.shell_walker.machine.states.sliding.set]
walk = { speed = 3 }
contact = { otherwise = "kill-player" }

[[levels.main.spawn]]
entity = "shell_walker"
x = 320
y = 176
"#;
        let model = Model::parse(&format!("{MODEL}\n{SHELL}")).unwrap();
        let mut files = BTreeMap::new();
        files.insert("assets.toml".to_owned(), MAP.to_owned());
        files.insert("metatiles.toml".to_owned(), METATILES.to_owned());
        files.insert("slugs.toml".to_owned(), SLUGS.to_owned());
        files.insert("level.toml".to_owned(), level(2, &[]));
        let composed = compile(&model, &Lifted { files }).unwrap();
        assert!(composed.kinds.iter().any(|k| k.name == "shell_walker"));
        let alone = reach(&spec(level(2, &[])), 0, &NativeSim(&Exts::new())).unwrap();
        let with = reach(&composed, 0, &NativeSim(&Exts::new())).unwrap();
        assert_eq!(with.stands, alone.stands);
        assert!(with.goal_path.is_some());
    }
}
