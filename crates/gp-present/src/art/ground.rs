//! The place of the game under a spot of the picture, under a view that
//! places what it draws (GitHub issue 330): [`super::depth::Depth::puts`]
//! turned round. The view gives a lane, a distance and a height
//! ([`Placing::meet`]), and a picture's own place rule (`#+ place`) says
//! which of the level's pixels those are.
//!
//! What a press gives is the pixel of the level the foot of a body standing
//! there is on, as a press on it in a flat view would.
//!
//! - A picture's rule is read back: `x` and `y` are what is looked for, and
//!   the rest is known. A height that is a number is the ground, or a floor
//!   over it; one that is `y` makes the lane a wall the spot is on. A
//!   field of the body's own is 0, the ground, where no body is.
//! - Of the rules, a body drawn under the spot is read by its own, the one
//!   in front first. Elsewhere it is the rule whose place is nearest the
//!   spot, and of two as near the one the theme gives first. Which place it
//!   is never depends on where a body is, so a press held down stays put.
//! - In a band (`band:`) the view shows no more than the lane: the place is
//!   the middle of the band.
//! - What no number of the rule reads the view doesn't show, and the pixel
//!   is the flat view's.

use super::depth::{Fields, From, Where};
use super::{ART_SUB, Art, Holds, Painter};
use crate::Present;
use crate::place::{self, Placing, Thing};
use crate::view::Framed;

/// What is under a spot of the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Under {
    /// The screen is drawn flat, or nothing of the theme has a place: the
    /// spot is the pixel of the level the window has there.
    Flat,
    /// No place of the game: at or past a camera's horizon, on no lane, or
    /// outside the level.
    Off,
    /// This pixel of the level.
    At([i64; 2]),
}

/// A number of a place as a rule read back has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Term {
    Known(i64),
    /// The body's `x` (0) or `y` (1), and this much more.
    Axis(usize, i64),
}

impl Term {
    fn known(self) -> Option<i64> {
        match self {
            Term::Known(n) => Some(n),
            Term::Axis(..) => None,
        }
    }
}

/// A lane a rule can give, and the values of `x` or `y` it gives it for:
/// from the first, up to the second.
type Reach = (i64, Option<(usize, i64, i64)>);

/// One frame as a rule is read back in it.
struct Spot<'a> {
    view: &'a Placing,
    /// The spot in the view's own points.
    at: [i64; 2],
    /// The level's pixel under it in a flat view.
    flat: [i64; 2],
    /// The level's size, when the frame draws one.
    level: Option<[i64; 2]>,
    counters: Holds<'a>,
    fields: Fields<'a>,
}

impl Spot<'_> {
    /// A number of a rule, for the body `of` (its number and its place) or
    /// for none. None for a field of no body.
    fn term(&self, from: &From, of: Option<(usize, [i64; 2])>) -> Option<Term> {
        Some(match from {
            From::Fixed(n) => Term::Known(*n),
            From::X => Term::Axis(0, 0),
            From::Y => Term::Axis(1, 0),
            From::Field(f) => {
                let axis = ["x", "y"].iter().position(|a| a == f);
                match (of, axis) {
                    // The body's own `x` or `y`, which its picture may
                    // stand a little off.
                    (Some((i, at)), Some(k)) => {
                        Term::Axis(k, (self.fields)(i, f)?.checked_sub(at[k])?)
                    }
                    (None, Some(k)) => Term::Axis(k, 0),
                    (Some((i, _)), None) => Term::Known((self.fields)(i, f)?),
                    (None, None) => return None,
                }
            }
            From::Counter(c) => Term::Known(
                self.view
                    .lanes()
                    .into_iter()
                    .find(|l| (self.counters)(c, "==", *l))?,
            ),
            From::Count(c) => Term::Known(super::depth::counter(c, self.counters)?),
            From::Band { .. } | From::Across(_) => return None,
        })
    }

    /// The lanes a rule can give.
    fn reaches(&self, lane: &From, of: Option<(usize, [i64; 2])>) -> Vec<Reach> {
        if let From::Band {
            of: from,
            start,
            step,
            lanes,
        } = lane
        {
            return match self.term(from, of) {
                None => Vec::new(),
                Some(Term::Known(v)) => usize::try_from((v - start).div_euclid(*step))
                    .ok()
                    .and_then(|b| lanes.get(b))
                    .map(|l| (*l, None))
                    .into_iter()
                    .collect(),
                Some(Term::Axis(k, more)) => (0i64..)
                    .zip(lanes)
                    .map(|(b, l)| {
                        let lo = start + b * step - more;
                        (*l, Some((k, lo, lo + step)))
                    })
                    .collect(),
            };
        }
        match self.term(lane, of) {
            None => Vec::new(),
            Some(Term::Known(n)) => vec![(n, None)],
            Some(Term::Axis(k, more)) => self
                .view
                .lanes()
                .into_iter()
                .map(|l| (l, Some((k, l - more, l - more + 1))))
                .collect(),
        }
    }

    /// The pixel a rule gives the spot, for a picture of this size: how far
    /// off the spot the place is drawn, and the pixel.
    fn read(
        &self,
        [lane, distance, height]: &[From; 3],
        [w, h]: [i64; 2],
        of: Option<(usize, [i64; 2])>,
    ) -> Option<(i128, [i64; 2])> {
        let distance = self.term(distance, of)?;
        let height = match height {
            // Of no body, a height of the body's own is the ground's
            // (GitHub issue 357).
            From::Field(f) if of.is_none() && f != "x" && f != "y" => Term::Known(0),
            h => self.term(h, of)?,
        };
        // So far across a camera's world, on no lane (GitHub issue 351).
        if let From::Across(across) = lane {
            let terms = [self.term(across, of)?, distance, height];
            let (off, at) = self.view.meet_across(self.at, terms.map(Term::known))?;
            let place = [0, 1, 2].map(|k| (terms[k], at[k]));
            return Some((off, self.pixel(self.body(&place, None, [w, h])?, [w, h])));
        }
        // Ground, and the spot beside every lane of it.
        if let (None, Some(h)) = (distance.known(), height.known())
            && !self.view.on_lanes(self.at, h)
        {
            return None;
        }
        let mut best: Option<(i128, [i64; 2])> = None;
        for (lane, reach) in self.reaches(lane, of) {
            let Some((off, at)) = self
                .view
                .meet(self.at, lane, distance.known(), height.known())
            else {
                continue;
            };
            if best.is_some_and(|(b, _)| b <= off) {
                continue;
            }
            if let Some(body) = self.body(
                &[(distance, at.distance), (height, at.height)],
                reach,
                [w, h],
            ) {
                best = Some((off, self.pixel(body, [w, h])));
            }
        }
        best
    }

    /// The pixel under the foot of a body at `body` whose picture is `w` by
    /// `h`; the flat view's where the place doesn't tell.
    fn pixel(&self, body: [Option<i64>; 2], [w, h]: [i64; 2]) -> [i64; 2] {
        let foot = [w / 2, h];
        [0, 1].map(|k| body[k].map_or(self.flat[k], |v| v + foot[k]))
    }

    /// The `x` and `y` of a body at a place: None for one the place doesn't
    /// tell. No body at all when two numbers of the place tell it apart, or
    /// when its picture would be outside the level.
    fn body(
        &self,
        place: &[(Term, i64)],
        reach: Option<(usize, i64, i64)>,
        size: [i64; 2],
    ) -> Option<[Option<i64>; 2]> {
        let mut out = [None; 2];
        for &(term, v) in place {
            if let Term::Axis(k, more) = term {
                let v = v - more;
                if out[k].is_some_and(|was| was != v) {
                    return None;
                }
                out[k] = Some(v);
            }
        }
        if let Some((k, lo, hi)) = reach {
            match out[k] {
                Some(v) if (lo..hi).contains(&v) => {}
                Some(_) => return None,
                None => {
                    let (lo, hi) = match self.level {
                        Some(l) => (lo.max(0), hi.min(l[k])),
                        None => (lo, hi),
                    };
                    if lo >= hi {
                        return None;
                    }
                    out[k] = Some(lo + (hi - lo) / 2);
                }
            }
        }
        let inside = |k: usize| match (out[k], self.level) {
            (Some(v), Some(l)) => v > -size[k].max(1) && v < l[k],
            _ => true,
        };
        (inside(0) && inside(1)).then_some(out)
    }
}

impl Painter {
    /// What of the game is under the spot `at` of the frame `f`'s picture,
    /// in sixteenths of a game pixel from the window's top left, as the
    /// look's view shows it. The frame and the rest are read as
    /// [`Painter::frame_by`] reads them.
    #[must_use]
    pub fn under(
        &self,
        art: &Art,
        p: &Present,
        f: &Framed,
        at: [i64; 2],
        counters: Holds,
        fields: Fields,
    ) -> Under {
        let rules = &art.rules.depth;
        let s = &*art.rested(&f.scene);
        let Some(view) = rules
            .now(s.bodies.len(), counters, fields)
            .filter(|_| art.places(s.level))
        else {
            return Under::Flat;
        };
        let view = &*view;
        let size = |pic: usize| {
            p.pictures
                .get(pic)
                .map(|x| [i64::from(x.size[0]), i64::from(x.size[1])])
        };
        // In the order the theme gives them, a build's last line its rule.
        let read: Vec<([i64; 2], &[From; 3])> = rules
            .places
            .iter()
            .filter_map(|r| {
                let pic = p.pictures.iter().position(|x| x.file == r.build)?;
                Some((size(pic)?, art.depth.place_of(pic)?))
            })
            .collect();
        if read.is_empty() {
            return Under::Flat;
        }
        let window = [f.window.x, f.window.y];
        let spot = Spot {
            view,
            at: if view.on_window() {
                at
            } else {
                [0, 1].map(|k| at[k] + window[k] * ART_SUB)
            },
            flat: [0, 1].map(|k| at[k].div_euclid(ART_SUB) + window[k]),
            level: s.level.and_then(|l| size(l as usize)),
            counters,
            fields,
        };
        // The bodies drawn under the spot, by their own pictures' boxes, a
        // pixel over: a foot is the box's bottom edge.
        let mut bodies = Vec::new();
        let mut things = Vec::new();
        for (i, put) in self.puts(art, p, f, counters, fields).iter().enumerate() {
            let (Some(put), Some(b)) = (put, s.bodies[i]) else {
                continue;
            };
            let (Where::At(to), Some([w, h])) = (put.to, size(b.pic as usize)) else {
                continue;
            };
            let by = |v: i64| place::round(v * to.scale, place::ONE);
            let half = by(w * ART_SUB / 2);
            // A body turned about its foot is under the spot turned back.
            let at = place::Point {
                turn: -to.turn,
                scale: place::ONE,
                ..to
            }
            .carry([at[0] - to.x, at[1] - to.y]);
            if put.owner == i
                && (to.x - half..=to.x + half).contains(&at[0])
                && (to.y - by(h * ART_SUB)..=to.y + ART_SUB).contains(&at[1])
            {
                bodies.push((i, b));
                things.push(Thing {
                    piece: false,
                    lane: Some(put.at.lane),
                    across: put.at.across,
                    distance: put.at.distance,
                    height: put.at.height,
                    over_actors: false,
                });
            }
        }
        for n in view.order(&things).unwrap_or_default().into_iter().rev() {
            let (i, b) = bodies[n];
            if let Some((_, own)) = art
                .depth
                .place_of(b.pic as usize)
                .zip(size(b.pic as usize))
                .and_then(|(r, size)| spot.read(r, size, Some((i, [b.x, b.y]))))
            {
                return Under::At(own);
            }
        }
        read.iter()
            .filter_map(|(size, r)| spot.read(r, *size, None))
            .min_by_key(|(off, _)| *off)
            .map_or(Under::Off, |(_, at)| Under::At(at))
    }
}
