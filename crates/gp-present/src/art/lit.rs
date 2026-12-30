//! A burst of light on a body (GitHub issue 447): a routine's actors go to
//! white and back as a turn starts (`gp_sim::routine`), each with a halo of
//! its own shape round it. How lit a body is, 0 to 255, is its field `lit`
//! ([`super::depth::Fields`]); a body with none, or at 0, is drawn as it
//! always was.
//!
//! A lit body's pictures are drawn toward white ([`ArtDraw::white`]) by
//! the look's `WHITE` hundredths at the burst's full, and before them the
//! same pictures all white, `HALO` hundredths larger about their middles
//! and `COVER` hundredths as strong: `#+ lit WHITE HALO COVER`, and with
//! no such line [`PLAIN`], which is what `gp move routine` draws in its
//! video.

use super::depth::Fields;
use super::{ArtDraw, ArtFrame, ArtRules, Of, Src};

/// With no `#+ lit` line: 92 hundredths of the way to white, and a halo 14
/// hundredths larger at half the picture's cover.
pub const PLAIN: [i64; 3] = [92, 14, 50];

impl ArtRules {
    /// A `lit` line's words after `lit`: once, each 0 to 100.
    pub(super) fn lit_line(&mut self, w: &[&str]) -> Result<(), ()> {
        let [white, halo, cover] = w else {
            return Err(());
        };
        let part = |s: &str| s.parse::<i64>().ok().filter(|n| (0..=100).contains(n));
        let said = [part(white), part(halo), part(cover)];
        match (said, self.lit) {
            ([Some(a), Some(b), Some(c)], None) => {
                self.lit = Some([a, b, c]);
                Ok(())
            }
            _ => Err(()),
        }
    }
}

/// The frame's draws with each lit body's pictures toward white and its
/// halo before them.
pub(super) fn light(out: &mut ArtFrame, fields: Fields, [white, halo, cover]: [i64; 3]) {
    // A picture of a body in its box; a layer drawn by lines is no body's.
    let lit = |d: &ArtDraw| match (d.by, d.src) {
        (Some(i), Src::Art(_) | Src::Own(_) | Src::Tint(..))
            if d.lines.is_empty() && d.slants.is_empty() =>
        {
            fields(i, "lit").unwrap_or(0).clamp(0, 255)
        }
        _ => 0,
    };
    if out.draws.iter().all(|d| lit(d) == 0) {
        return;
    }
    let draws = std::mem::take(&mut out.draws);
    let mut k = 0;
    while k < draws.len() {
        // A body's draws come together.
        let by = draws[k].by;
        let run = draws[k..].iter().take_while(|d| d.by == by).count();
        let run = &draws[k..k + run];
        k += run.len();
        for d in run {
            let by = lit(d);
            if by > 0 {
                let grow = |v: i64| v * halo * by / (100 * 255);
                let mut h = d.clone();
                (h.x, h.y) = (d.x - grow(d.w) / 2, d.y - grow(d.h) / 2);
                (h.w, h.h) = (d.w + grow(d.w), d.h + grow(d.h));
                h.alpha = (i64::from(d.alpha) * cover * by / (100 * 255)) as u8;
                (h.white, h.cut, h.of) = (255, Vec::new(), Of::Other);
                out.draws.push(h);
            }
        }
        out.draws.extend(run.iter().cloned().map(|mut d| {
            d.white = (white * lit(&d) / 100) as u8;
            d
        }));
    }
}
