//! Where a recorded input plays a stage to its end: what shows that a stage
//! no search here can play (a player with no walk or jump, a stage with no
//! goal) can be finished (GitHub issue 374). `gp level verify` and `gp
//! validate` take a game's own model baselines for it.

use gp_evidence::InputLog;
use gp_runtime::InputFrame;

use crate::baseline::Runs;

/// How a stage ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum How {
    /// `goal.reached` fired: the level's goal, or a rule's or a hook's own
    /// (`emit:goal.reached`), for a stage that ends some other way.
    Goal,
    /// The game went on to the level the stage names as `next`, with no
    /// `player.died` before it.
    Next(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
    /// Frames of the input played.
    pub frame: usize,
    pub how: How,
}

/// Plays `input` on a runtime at a level's start and says where it ends the
/// level, if it does. Another level's goal is not this one's, so a run that
/// leaves any other way is not one that finishes it.
pub fn ended<R: Runs>(rt: &mut R, input: &InputLog) -> Result<Option<Ended>, String> {
    let level = rt.run_world().level;
    let next = rt.run_spec().levels[level].next;
    let mut died = false;
    for (i, f) in input.frames.iter().enumerate() {
        let events = rt.step(std::slice::from_ref(&InputFrame::from(f)))?;
        let at = |how| Ok(Some(Ended { frame: i + 1, how }));
        if events.iter().any(|e| e.kind == "goal.reached") {
            return at(How::Goal);
        }
        died |= events.iter().any(|e| e.kind == "player.died");
        let now = rt.run_world().level;
        if now != level {
            if next == Some(now) && !died {
                return at(How::Next(rt.run_spec().levels[now].name.clone()));
            }
            return Ok(None);
        }
    }
    Ok(None)
}
