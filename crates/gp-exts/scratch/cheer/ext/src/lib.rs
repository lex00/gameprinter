//! Cheer's own code: the scratch game gp's tests hold a pose sequence to
//! (GitHub issue 336). `cheer_starts`, on the player, starts the sequence
//! `cheer` when its button is pressed and `wave` when its own is, and stops
//! the wave when it is let go. It says nothing of how long either is: the
//! clips of model.toml do, or a theme. It counts the cheers in the model's
//! counter `cheers`, and fires `player.cheered`, which throws the burst of
//! particles `confetti` (GitHub issue 337).

use gp_sim::{Ext, ExtCx, Exts};

struct Starts;

impl Ext for Starts {
    fn step(&self, cx: &mut ExtCx<'_>) {
        if cx.pressed("cheer") {
            let n = cx.counter("cheers").unwrap_or(0);
            cx.set_counter("cheers", n + 1);
            cx.play("cheer");
            cx.fire_own("player.cheered");
        } else if cx.pressed("wave") {
            cx.play("wave");
        } else if !cx.held("wave") && cx.played().is_some_and(|(name, _)| name == "wave") {
            cx.stop_play();
        }
    }
}

/// Every hook, by the name the model's `ext` gives it.
pub fn exts() -> Exts {
    let mut out = Exts::new();
    out.insert("cheer_starts".into(), Box::new(Starts) as Box<dyn Ext>);
    out
}
