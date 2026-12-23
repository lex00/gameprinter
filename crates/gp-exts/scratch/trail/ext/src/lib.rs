//! Trail's own code: the scratch game gp's tests hold a game's own block
//! of state to (docs/modules.md, "A game's own block"; GitHub issue 323).
//! `trail_shadow` keeps a list of the places the player has been, one more
//! each frame the player moves, and walks its body along it `behind`
//! places after the player. The list is in the game's block, which gp
//! carries in saves, rewinds, searches and baselines and does not read.

use gp_sim::{Ext, ExtCx, Exts, Fx};

struct Shadow;

/// A place in the block: `x` then `y`, whole pixels, 4 bytes each.
const PLACE: usize = 8;

fn place(block: &[u8], n: usize) -> Option<[i32; 2]> {
    let b = block.get(n * PLACE..(n + 1) * PLACE)?;
    let at = |i: usize| i32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    Some([at(0), at(4)])
}

impl Ext for Shadow {
    /// The list's form. Raise it when a place's bytes change.
    fn block_version(&self) -> u32 {
        1
    }

    fn step(&self, cx: &mut ExtCx<'_>) {
        let behind = cx.param("behind").floor() as usize;
        let most = cx.param("most").floor() as usize;
        let mut n = cx.block().len() / PLACE;
        let player = cx.kind("player");
        let now = cx
            .world
            .bodies
            .iter()
            .find(|b| b.active() && Some(b.kind) == player)
            .map(|b| [b.x.floor() as i32, b.y.floor() as i32]);
        let last = n.checked_sub(1).and_then(|l| place(cx.block(), l));
        if let Some(now) = now
            && Some(now) != last
            && n < most
        {
            let new = &mut cx.resize_block((n + 1) * PLACE)[n * PLACE..];
            new[..4].copy_from_slice(&now[0].to_le_bytes());
            new[4..].copy_from_slice(&now[1].to_le_bytes());
            n += 1;
            cx.set_counter("places", n as i64);
        }
        // The first word: how many places it has walked.
        let at = cx.me.ext[0] as usize;
        if at + behind < n
            && let Some([x, y]) = place(cx.block(), at)
        {
            (cx.me.x, cx.me.y) = (Fx::from_int(x.into()), Fx::from_int(y.into()));
            cx.me.ext[0] += 1;
        }
    }
}

/// Every hook, by the name the model's `ext` gives it.
pub fn exts() -> Exts {
    let mut out = Exts::new();
    out.insert("trail_shadow".into(), Box::new(Shadow) as Box<dyn Ext>);
    out
}
