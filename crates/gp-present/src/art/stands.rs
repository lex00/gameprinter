//! A routine's actor drawn at its place's size (GitHub issue 465): a
//! place of a routine says how tall a figure stands there, the game's
//! table carries it in pixels and the hook keeps it in the body
//! (`gp_sim::routine::size`), which a look reads as the body's field
//! `tall`. With `#+ stands TALL` a look draws each of such a body's
//! pictures so that TALL pixels of the picture are as tall as its place
//! says, about the middle of the picture's bottom edge, its foot. So the
//! actors are where and as large as the routine file has them, as its
//! video draws them, whatever a view's depth would make of them. A look
//! with no such line draws them as it always did.

use super::depth::Fields;
use super::{ArtFrame, ArtRules, Src};

impl ArtRules {
    /// A `stands` line's word after `stands`: once, 1 or more.
    pub(super) fn stands_line(&mut self, w: &[&str]) -> Result<(), ()> {
        let [tall] = w else {
            return Err(());
        };
        let tall = tall.parse::<i64>().ok().filter(|n| *n > 0).ok_or(())?;
        if self.stands.replace(tall).is_some() {
            return Err(());
        }
        Ok(())
    }
}

/// The frame's draws with each sized body's pictures at its size.
pub(super) fn size(out: &mut ArtFrame, fields: Fields, tall: i64) {
    let mut sized = Vec::new();
    for (i, d) in out.draws.iter_mut().enumerate() {
        let picture = matches!(d.src, Src::Art(_) | Src::Own(_) | Src::Tint(..));
        let Some(to) =
            d.by.filter(|_| picture && d.lines.is_empty() && d.slants.is_empty())
        else {
            continue;
        };
        let Some(to) = fields(to, "tall").filter(|t| *t > 0) else {
            continue;
        };
        let (w, h) = (d.w * to / tall, d.h * to / tall);
        (d.x, d.y) = (d.x + (d.w - w) / 2, d.y + d.h - h);
        (d.w, d.h) = (w, h);
        sized.push((i, to));
    }
    // The nearer over the farther: the sized bodies' draws keep the places
    // they have among the frame's draws, and in them go by where each
    // body's foot is, the lowest on the screen last. A body's own draws
    // stay together and in their order.
    let mut foot = std::collections::BTreeMap::new();
    for (i, by) in &sized {
        let f = foot.entry(*by).or_insert(i64::MIN);
        *f = (*f).max(out.draws[*i].y + out.draws[*i].h);
    }
    let mut order = sized.clone();
    order.sort_by_key(|(_, by)| foot[by]);
    let moved: Vec<_> = order.iter().map(|(i, _)| out.draws[*i].clone()).collect();
    for ((i, _), d) in sized.iter().zip(moved) {
        out.draws[*i] = d;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::art::ArtDraw;

    /// Two bodies of a routine, the first one nearer: it is sized about
    /// its foot and painted after the farther one.
    #[test]
    fn the_nearer_actor_is_painted_over_the_farther() {
        let draw = |by, y| {
            let mut d = ArtDraw::new(Src::Own(0), 0, y, 100, 100);
            d.by = Some(by);
            d
        };
        let mut out = ArtFrame {
            draws: vec![draw(0, 300), draw(1, 100)],
            ..ArtFrame::default()
        };
        size(&mut out, &|b, _| Some(if b == 0 { 50 } else { 25 }), 100);
        let seen: Vec<_> = out.draws.iter().map(|d| (d.by, d.y, d.h)).collect();
        assert_eq!(seen, [(Some(1), 175, 25), (Some(0), 350, 50)]);
    }
}
