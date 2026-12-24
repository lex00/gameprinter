//! A pose sequence a hook starts by name, drawn a look's own way (GitHub
//! issue 336): `#+ play ENTITY NAME FROM TO ART W H DX DY [over]
//! [every=N] [transform=a,b,c,d,e,f]`. ART is drawn for the frames FROM up to TO
//! counted from the frame the sequence started on, in the place of the
//! body's picture, or with `over` over it. With `every`, the count is
//! taken in a repeat of N frames, so a sequence the game shows round and
//! round goes round at the look's own length (GitHub issue 379).
//!
//! A look with a line for a sequence draws all of it: the game's own clip
//! of it is not shown, and before, between and after the lines' frames the
//! body shows what it would if it played nothing. So the lengths are the
//! look's, longer or shorter than the game's, and no rule of the game knows.
//!
//! A `transform` (also an option of `#+ timed` and `also`) is about the
//! foot of its picture, the middle of its bottom edge, so a squash keeps a
//! body on the ground; it is turned round with a body that faces left.

use std::borrow::Cow;

use super::{ART_SUB, Art, ArtDraw, ArtRules, Placed, Sized, Src};
use crate::place;
use crate::{Draw, Present, Scene};

/// One `#+ play` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayRule {
    pub entity: String,
    pub name: String,
    pub from: u64,
    pub to: u64,
    pub art: Sized,
    /// Drawn over the body, not in its place.
    pub over: bool,
    /// A repeat of this many frames from the start, 0 for none.
    pub every: u64,
}

/// A line resolved, by its sequence's number in [`Present::plays`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PlayAt {
    play: u32,
    from: u64,
    to: u64,
    art: Placed,
    over: bool,
    every: u64,
}

/// The six numbers of a `transform=` option.
pub(super) fn six(v: &str) -> Result<[i64; 6], ()> {
    let n: Vec<i64> = v
        .split(',')
        .map(|x| x.parse().map_err(|_| ()))
        .collect::<Result<_, _>>()?;
    n.try_into().map_err(|_| ())
}

impl ArtRules {
    /// A `play` line's words after `play`.
    pub(super) fn play_line(&mut self, w: &[&str]) -> Result<(), ()> {
        let [entity, name, from, to, art, ww, h, dx, dy, rest @ ..] = w else {
            return Err(());
        };
        let count = |s: &str| s.parse::<u64>().map_err(|_| ());
        let (from, to) = (count(from)?, count(to)?);
        if to <= from {
            return Err(());
        }
        let mut art = super::sprite::sized(art, ww, h, dx, dy)?;
        let (mut over, mut every) = (false, 0);
        for x in rest {
            match x.split_once('=') {
                Some(("transform", v)) => art.transform = Some(six(v)?),
                Some(("every", v)) => every = count(v)?,
                None if *x == "over" => over = true,
                _ => return Err(()),
            }
        }
        self.plays.push(PlayRule {
            entity: (*entity).to_owned(),
            name: (*name).to_owned(),
            from,
            to,
            art,
            over,
            every,
        });
        Ok(())
    }

    /// The sequences the `#+ play` lines name that `p`'s game hasn't got,
    /// each once as `ENTITY NAME`: their lines draw nothing.
    #[must_use]
    pub fn plays_passed_over(&self, p: &Present) -> Vec<String> {
        let mut out = Vec::new();
        for r in self.plays.iter().filter(|r| number(p, r).is_none()) {
            let n = format!("{} {}", r.entity, r.name);
            if !out.contains(&n) {
                out.push(n);
            }
        }
        out
    }
}

/// A line's sequence, by its number.
fn number(p: &Present, r: &PlayRule) -> Option<u32> {
    p.plays
        .iter()
        .position(|x| x.entity == r.entity && x.name == r.name)
        .map(|k| k as u32)
}

/// The lines whose sequence the game has.
pub(super) fn resolve(
    rules: &ArtRules,
    p: &Present,
    placed: &dyn Fn(&Sized) -> Placed,
) -> Vec<PlayAt> {
    rules
        .plays
        .iter()
        .filter_map(|r| {
            Some(PlayAt {
                play: number(p, r)?,
                from: r.from,
                to: r.to,
                art: placed(&r.art),
                over: r.over,
                every: r.every,
            })
        })
        .collect()
}

impl Placed {
    /// Its transform as a draw takes it, about the middle of its box.
    pub(super) fn turned(&self, flip_x: bool) -> Option<[i64; 6]> {
        let [a, b, c, d, e, f] = self.transform?;
        let t = if flip_x {
            [a, -b, -c, d, -e, f]
        } else {
            [a, b, c, d, e, f]
        };
        Some(place::about(t, [0, self.size[1] * ART_SUB / 2])).filter(|t| *t != place::IDENTITY)
    }
}

impl Art {
    /// The scene as the look draws it: a body that plays a sequence the
    /// look has lines for shows what it would without it, and the lines
    /// draw the rest ([`Art::played`]).
    pub(super) fn rested<'a>(&self, s: &'a Scene) -> Cow<'a, Scene> {
        let mut out = Cow::Borrowed(s);
        if self.plays.is_empty() {
            return out;
        }
        for (i, x) in s.plays.iter().enumerate() {
            if let Some(x) = x
                && let (Some(Some(d)), Some(r)) = (s.bodies.get(i), x.rest)
                && self.plays.iter().any(|r| r.play == x.play)
            {
                out.to_mut().bodies[i] = Some(Draw {
                    x: d.x + r.x,
                    y: d.y + r.y,
                    ..r
                });
            }
        }
        out
    }

    /// The look's pictures of the sequence body `i` plays, on this frame:
    /// the first in the body's place, and those over it.
    pub(super) fn played(&self, s: &Scene, i: usize) -> (Option<Placed>, Vec<Placed>) {
        let Some(x) = s.plays.get(i).copied().flatten() else {
            return (None, Vec::new());
        };
        let now = |over: bool| {
            self.plays
                .iter()
                .filter(move |r| {
                    let at = if r.every > 0 {
                        x.since % r.every
                    } else {
                        x.since
                    };
                    r.play == x.play && r.over == over && (r.from..r.to).contains(&at)
                })
                .map(|r| r.art)
        };
        (now(false).next(), now(true).collect())
    }
}

/// `p` drawn over a body whose picture is `width` wide at `x`, `y` of the
/// window, turned with it.
pub(super) fn over(p: &Placed, x: i64, y: i64, width: i64, flip_x: bool) -> ArtDraw {
    let dx = if flip_x {
        width - p.offset[0] - p.size[0]
    } else {
        p.offset[0]
    };
    let mut d = ArtDraw::new(
        Src::Art(p.file),
        (x + dx) * ART_SUB,
        (y + p.offset[1]) * ART_SUB,
        p.size[0] * ART_SUB,
        p.size[1] * ART_SUB,
    );
    d.flip_x = flip_x;
    d.transform = p.turned(flip_x);
    d
}
