//! Routine's own code: the scratch game gp's tests hold a routine to
//! (GitHub issue 440). It has no rule of its own: `routine_actor` is gp's
//! hook of a routine's actor ([`gp_sim::routine::Actor`]), which stands
//! each actor where the model's tables say for the song's frame and starts
//! its place's move. Two entities name it: `actor`, the first two actors,
//! and `soloist`, the third. `routine_judge` is gp's hook that judges the
//! player's presses against the routine's chart
//! ([`gp_sim::routine::Judge`]; GitHub issues 450 and 460), its four lanes
//! the model's actions `lane_0` to `lane_3`.

use gp_sim::{Ext, Exts};

/// Every hook, by the name the model's `ext` gives it.
pub fn exts() -> Exts {
    let mut out = Exts::new();
    out.insert(
        "routine_actor".into(),
        Box::new(gp_sim::routine::Actor) as Box<dyn Ext>,
    );
    out.insert(
        "routine_judge".into(),
        Box::new(gp_sim::routine::Judge::default()) as Box<dyn Ext>,
    );
    out
}
