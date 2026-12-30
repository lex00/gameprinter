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
    for d in &mut out.draws {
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
    }
}
