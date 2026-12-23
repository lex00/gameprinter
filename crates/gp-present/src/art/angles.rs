//! A body's picture by the angle it is seen from (GitHub issue 326): a few
//! pictures of it from round about, and the one nearest the angle the
//! theme's view sees it at on each frame. Which angle that is, is the view's
//! to say, in one place ([`Placing::seen_from`]); which picture, is
//! [`nearest_angle`]'s.
//!
//! - `#+ faces BUILD FROM CIRCLE`: which way the body that shows the build's
//!   picture faces, as a heading over the ground: a number, `x`, `y`,
//!   `field:NAME` (its own) or `counter:NAME`, `CIRCLE` of it a whole turn. 0
//!   is along, the way a camera looks at heading 0, and it grows to the
//!   right. With no line a body faces 0.
//! - `#+ angle BUILD DEGREES ART W H DX DY [flip]`: a picture of it from
//!   `DEGREES` round it: 0 its front, 90 its right side, 180 its back, 270
//!   its left. `ART W H DX DY` as a `pic` line has them, and `flip` draws it
//!   mirrored, so one picture does for both sides.
//!
//! The nearest angle's picture takes the place of the `pic` line's, but not
//! of a pose sequence's (`#+ play`). In a radial view (GitHub issue 342) a
//! body that faces 0 faces out along its lane, and the angle is the lane's: a
//! picture for each lane. A view that sees everything from one
//! side (a flat one, an oblique one) draws the `pic` line's.

use gp_sim::Fx;

use super::depth::{Depth, DepthRules, From, Seen, turns};
use super::{Holds, Placed};
use crate::place::{Placing, nearest_angle};

/// Degrees in a whole turn, as an `angle` line has them.
const DEGREES: i64 = 360;

/// `#+ faces` and `#+ angle` lines.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AngleRules {
    pub faces: Vec<FacesRule>,
    pub pictures: Vec<AngleRule>,
}

/// `#+ faces`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacesRule {
    pub build: String,
    pub from: From,
    pub circle: i64,
}

/// `#+ angle`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AngleRule {
    pub build: String,
    pub degrees: i64,
    pub art: String,
    pub size: [i64; 2],
    pub offset: [i64; 2],
    pub flip: bool,
}

/// One build's pictures by angle, as a look holds them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct AnglesAt {
    faces: Option<(From, i64)>,
    angles: Vec<Fx>,
    pictures: Vec<(Placed, bool)>,
}

impl AngleRules {
    /// Reads the words after `faces`.
    pub(super) fn faces(&mut self, w: &[&str]) -> Result<(), ()> {
        let [build, from, circle] = w else {
            return Err(());
        };
        let from = From::read(from)?;
        let circle: i64 = circle.parse().map_err(|_| ())?;
        let known = matches!(
            from,
            From::Fixed(_) | From::X | From::Y | From::Field(_) | From::Counter(_)
        );
        if !known || !(1..=crate::place::MOST).contains(&circle) {
            return Err(());
        }
        self.faces.push(FacesRule {
            build: (*build).to_owned(),
            from,
            circle,
        });
        Ok(())
    }

    /// Reads the words after `angle`.
    pub(super) fn angle(&mut self, w: &[&str]) -> Result<(), ()> {
        let (w, flip) = match w {
            [w @ .., "flip"] => (w, true),
            w => (w, false),
        };
        let [build, degrees, art, numbers @ ..] = w else {
            return Err(());
        };
        let n: Vec<i64> = numbers
            .iter()
            .chain([degrees])
            .map(|x| x.parse().map_err(|_| ()))
            .collect::<Result<_, _>>()?;
        let [pw, ph, dx, dy, degrees] = n[..] else {
            return Err(());
        };
        if pw <= 0 || ph <= 0 || !(0..DEGREES).contains(&degrees) || !super::inside(art) {
            return Err(());
        }
        self.pictures.push(AngleRule {
            build: (*build).to_owned(),
            degrees,
            art: (*art).to_owned(),
            size: [pw, ph],
            offset: [dx, dy],
            flip,
        });
        Ok(())
    }

    pub(super) fn files(&self) -> impl Iterator<Item = &str> {
        self.pictures.iter().map(|p| p.art.as_str())
    }

    /// By the build's picture, of `n`: its pictures by angle. `pic` gives a
    /// build's picture by its name and `file` an art file's number.
    pub(super) fn resolve(
        &self,
        n: usize,
        pic: &dyn Fn(&str) -> Option<u32>,
        file: &dyn Fn(&str) -> u32,
    ) -> Vec<Option<AnglesAt>> {
        let mut out: Vec<Option<AnglesAt>> = vec![None; n];
        for p in &self.pictures {
            let Some(at) = pic(&p.build).and_then(|i| out.get_mut(i as usize)) else {
                continue;
            };
            let at = at.get_or_insert_with(|| AnglesAt {
                faces: (self.faces.iter().rev())
                    .find(|f| f.build == p.build)
                    .map(|f| (f.from.clone(), f.circle)),
                ..AnglesAt::default()
            });
            at.angles.push(turns(p.degrees, DEGREES));
            at.pictures.push((
                Placed {
                    file: file(&p.art),
                    size: p.size,
                    offset: p.offset,
                    transform: None,
                },
                p.flip,
            ));
        }
        out
    }
}

impl Depth {
    /// Whether the build's picture `pic` has pictures by angle.
    pub(super) fn has_angles(&self, pic: u32) -> bool {
        matches!(self.angles.get(pic as usize), Some(Some(_)))
    }

    /// By body: the picture of the angle `view` sees it at this frame, and
    /// whether it is mirrored. None for a body with no picture by angle or no
    /// place, and under a view that sees every thing from one side. Empty
    /// when no body has any.
    pub(super) fn by_angle(
        &self,
        rules: &DepthRules,
        view: Option<&Placing>,
        f: &Seen,
    ) -> Vec<Option<(Placed, bool)>> {
        let (Some(view), true) = (view, self.angles.iter().any(Option::is_some)) else {
            return Vec::new();
        };
        let one = |(i, put): (usize, &Option<super::depth::Put>)| {
            let b = f.scene.bodies[i]?;
            let a = self.angles.get(b.pic as usize)?.as_ref()?;
            let faces = a.faces.as_ref().and_then(|(from, circle)| {
                Some(turns(
                    faces(from, i, [b.x, b.y], f.counters, f.fields)?,
                    *circle,
                ))
            });
            let seen = view.seen_from(put.as_ref()?.at, faces.unwrap_or(Fx::ZERO))?;
            a.pictures.get(nearest_angle(&a.angles, seen)?).copied()
        };
        self.puts(rules, f).iter().enumerate().map(one).collect()
    }
}

/// Which way body `i` faces, as its rule's number.
fn faces(
    from: &From,
    i: usize,
    [x, y]: [i64; 2],
    counters: Holds,
    fields: super::depth::Fields,
) -> Option<i64> {
    match from {
        From::X => Some(x),
        From::Y => Some(y),
        From::Field(f) => fields(i, f),
        other => other.number(0, counters, fields),
    }
}

#[cfg(test)]
#[path = "angles_tests.rs"]
mod tests;
