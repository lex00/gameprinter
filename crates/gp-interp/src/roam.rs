//! A run through a level found by moving what the game reads beside its
//! buttons: its sticks, its triggers and its pointer (docs/controls.md;
//! GitHub issue 331). [`crate::reach`] tries a player's walks and jumps,
//! which a game moved by a stick or a press hasn't got. This tries only
//! what the model declares (`input.axes`, `input.pointer`): each stick held
//! eight ways, half and all the way, with and without each trigger, and a
//! press at spots around the player. Breadth first over the places the
//! player comes to, each kept with the whole world as it is there, so the
//! run found is the simulation's own and plays back the same. The moves are
//! a sample: no run found is said to be that, in so many places.

use std::collections::{BTreeSet, VecDeque};

use gp_sim::input::{AXIS_MAX, Analog, Declared, Plane, Pointer};
use gp_sim::spec::EventKind;
use gp_sim::{Spec, World};

use crate::places::Places;
use crate::reach::{game_frozen, player_kind};
use crate::variant::{Edit, Sim};

/// The most places searched before it gives up.
pub const LIMIT: usize = 4000;
/// Frames a stick is held for one move.
const HOLD: usize = 16;
/// Frames a press is held, and the frames given to what it starts.
const PRESS: usize = 4;
const WAIT: usize = 44;
/// Pixels a place is kept by.
const CELL: i64 = 8;

/// A run from power-on to the level's goal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub level: String,
    /// The axes and the pointer of each frame, ending on the frame the
    /// goal is reached. No button is pressed.
    pub input: Vec<Analog>,
    /// Places searched, moves and frames simulated.
    pub searched: usize,
    pub moves: u64,
    pub frames: u64,
    /// The most whole states kept at one time, as
    /// [`crate::reach::Playthrough::held`].
    pub held: usize,
}

/// The ways the declared axes are held, a list for every stick and none.
fn holds(d: &Declared) -> Vec<Analog> {
    let half = (AXIS_MAX + 1) / 2;
    let mut out = Vec::new();
    for stick in [0, 2] {
        for [x, y] in [
            [1, 0],
            [-1, 0],
            [0, 1],
            [0, -1],
            [1, 1],
            [1, -1],
            [-1, 1],
            [-1, -1],
        ] {
            for far in [AXIS_MAX, half] {
                let mut a = Analog::default();
                for (k, way) in [(stick, x), (stick + 1, y)] {
                    if d.axes[k] {
                        a.axes[k] = (way * far) as i8;
                    }
                }
                if a != Analog::default() && !out.contains(&a) {
                    out.push(a);
                }
            }
        }
    }
    for trigger in [4, 5] {
        if d.axes[trigger] {
            let mut with = out.clone();
            with.push(Analog::default());
            for a in &mut with {
                a.axes[trigger] = AXIS_MAX as i8;
            }
            out.extend(with);
        }
    }
    out
}

/// The spots tried from a place: around the player in the level, or over
/// the screen for a pointer measured there.
fn spots(plane: Plane, player: [i64; 2], size: [i64; 2]) -> Vec<[i64; 2]> {
    match plane {
        Plane::Level => {
            let mut out = Vec::new();
            for dx in [96, -96, 0] {
                for dy in [0, -48, 48] {
                    let at = [player[0] + dx, player[1] + dy];
                    let inside = (0..2).all(|k| at[k] >= 0 && at[k] < size[k]);
                    if inside && (dx, dy) != (0, 0) {
                        out.push(at);
                    }
                }
            }
            out
        }
        Plane::Screen => (0..4)
            .flat_map(|x| (0..4).map(move |y| [32 + 64 * x, 30 + 60 * y]))
            .collect(),
    }
}

/// Searches for a run through `level` from power-on to its goal by the
/// axes and the pointer the model declares. `None` when none is found
/// within [`LIMIT`] places.
pub fn roam(spec: &Spec, level: usize, sim: &dyn Sim) -> Result<Option<Run>, String> {
    let declared = spec
        .analog
        .clone()
        .ok_or("the model reads no axis and no pointer")?;
    let kind = player_kind(spec, level)?;
    let v = sim.open(spec, &Edit::StartAt(level))?;
    let start = World::power_on(&v.spec);
    let p = start
        .bodies
        .iter()
        .position(|b| b.kind == kind)
        .ok_or("no player at power-on")?;
    let l = &v.spec.levels[level];
    let size = l.size.map(|n| n * l.tile_size);
    let sticks = holds(&declared);
    let place = |w: &World| [w.bodies[p].x.floor(), w.bodies[p].y.floor()];
    let cell = |w: &World| place(w).map(|v| v.div_euclid(CELL));
    let mut seen = BTreeSet::from([cell(&start)]);
    // Each place beside its world: the place it came from, and the input
    // that got there from it.
    let mut nodes: Vec<(usize, Vec<Analog>)> = vec![(0, Vec::new())];
    let mut places = Places::from(start);
    let mut queue = VecDeque::from([0usize]);
    let (mut moves, mut frames) = (0u64, 0u64);
    while let Some(i) = queue.pop_front() {
        let here = places.take(i);
        let mut tries: Vec<Vec<Analog>> = sticks.iter().map(|a| vec![*a; HOLD]).collect();
        if let Some(plane) = declared.pointer {
            for [x, y] in spots(plane, place(&here), size) {
                let mut m = vec![
                    Analog {
                        pointer: Some(Pointer {
                            x: x as i32,
                            y: y as i32,
                            down: true,
                        }),
                        ..Analog::default()
                    };
                    PRESS
                ];
                m.resize(PRESS + WAIT, Analog::default());
                tries.push(m);
            }
        }
        for input in tries {
            let mut w = here.clone();
            moves += 1;
            let mut lost = false;
            for (n, a) in input.iter().enumerate() {
                frames += 1;
                let events = v.step_input(&mut w, 0, *a);
                let mine = |k: EventKind| events.iter().any(|e| e.entity == Some(p) && e.kind == k);
                if mine(EventKind::GOAL_REACHED) {
                    let mut path = vec![&input[..=n]];
                    let mut at = i;
                    while at != 0 {
                        path.push(&nodes[at].1);
                        at = nodes[at].0;
                    }
                    let all = path.into_iter().rev().flatten().copied().collect();
                    return Ok(Some(Run {
                        level: v.spec.levels[level].name.clone(),
                        input: all,
                        searched: nodes.len(),
                        moves,
                        frames,
                        held: places.most(),
                    }));
                }
                if mine(EventKind::PLAYER_DIED) || game_frozen(&v.spec, &w) || !w.bodies[p].active()
                {
                    lost = true;
                    break;
                }
            }
            if lost || nodes.len() >= LIMIT || !seen.insert(cell(&w)) {
                continue;
            }
            queue.push_back(places.push(w));
            nodes.push((i, input));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_model_declares_is_tried() {
        let mut d = Declared {
            axes: [false; 6],
            pointer: None,
        };
        assert!(holds(&d).is_empty());
        d.axes[0] = true;
        let one = holds(&d);
        assert_eq!(one.len(), 4, "right and left, half and all the way");
        assert!(one.iter().all(|a| a.axes[1..] == [0; 5]));
        d.axes[5] = true;
        assert_eq!(
            holds(&d).len(),
            9,
            "each with the trigger too, and it alone"
        );
        d.axes[1] = true;
        assert_eq!(holds(&d).len(), 33);
    }

    #[test]
    fn spots_are_inside_the_level() {
        let s = spots(Plane::Level, [24, 96], [512, 240]);
        assert_eq!(s.len(), 5);
        assert!(s.contains(&[120, 96]) && !s.iter().any(|p| p[0] < 0));
        assert_eq!(spots(Plane::Screen, [0, 0], [512, 240]).len(), 16);
    }
}
