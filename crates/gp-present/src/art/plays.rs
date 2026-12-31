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
//!
//! `#+ made_at PERCENT ENTITY [NAME...]` says the pictures of those
//! sequences of ENTITY (all of them with no NAME) are made at PERCENT of
//! their box times the look's scale, since the body is never drawn larger:
//! an actor of a back row a camera draws at half size needs pictures of
//! half the size, a quarter of the pixels to load and to hold (GitHub issue
//! 448). It changes nothing drawn: a picture fills its box whatever size
//! it is made at. `gp theme build` holds the files to it.
//!
//! `#+ pack ENTITY NAME FILE` names a file that holds that sequence's
//! pictures one after another, which a page reads with one request in
//! place of a request a picture (`gp theme build --pack` writes it). The
//! pictures stay in the look, and no frame is drawn from the pack by name:
//! a reader that knows nothing of packs draws the same.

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

/// One `#+ made_at` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MadeAt {
    /// Of the box times the scale, 1 to 100.
    pub percent: u32,
    pub entity: String,
    /// The sequences; every one of the entity's when empty.
    pub names: Vec<String>,
}

/// One `#+ pack` line: a sequence's pictures in one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pack {
    pub entity: String,
    pub name: String,
    pub file: String,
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

    /// A `play_as` line's words after `play_as`: an entity and the one
    /// whose `#+ play` lines it takes, once an entity.
    pub(super) fn play_as_line(&mut self, w: &[&str]) -> Result<(), ()> {
        let [entity, other] = w else {
            return Err(());
        };
        if entity == other || self.play_as.iter().any(|[e, _]| e == entity) {
            return Err(());
        }
        self.play_as
            .push([(*entity).to_owned(), (*other).to_owned()]);
        Ok(())
    }

    /// The `#+ play` lines that draw `entity`'s sequence `name`: its own,
    /// or with none of that name those of the entity its `#+ play_as`
    /// line names (GitHub issue 464), so two entities of a game show one
    /// set of clips.
    pub fn plays_of<'a>(
        &'a self,
        entity: &'a str,
        name: &'a str,
    ) -> impl Iterator<Item = &'a PlayRule> {
        let lines =
            move |e: &'a str| (self.plays.iter()).filter(move |r| r.entity == e && r.name == name);
        let other = (self.play_as.iter())
            .find(|[e, _]| e == entity && lines(entity).next().is_none())
            .map(|[_, other]| other.as_str());
        lines(other.unwrap_or(entity))
    }

    /// A `pack` line's words after `pack`.
    pub(super) fn pack_line(&mut self, w: &[&str]) -> Result<(), ()> {
        let [entity, name, file] = w else {
            return Err(());
        };
        self.packs.push(Pack {
            entity: (*entity).to_owned(),
            name: (*name).to_owned(),
            file: (*file).to_owned(),
        });
        Ok(())
    }

    /// A `made_at` line's words after `made_at`.
    pub(super) fn made_at_line(&mut self, w: &[&str]) -> Result<(), ()> {
        let [percent, entity, names @ ..] = w else {
            return Err(());
        };
        let percent = percent.parse::<u32>().map_err(|_| ())?;
        if !(1..=100).contains(&percent) {
            return Err(());
        }
        self.made_at.push(MadeAt {
            percent,
            entity: (*entity).to_owned(),
            names: names.iter().map(|n| (*n).to_owned()).collect(),
        });
        Ok(())
    }

    /// The percent of its box times the scale each `#+ play` picture is
    /// made at, where a `#+ made_at` line says less than the whole: the
    /// first line that names its sequence. A picture of two sequences
    /// with two answers is made at the larger.
    #[must_use]
    pub fn made_at(&self) -> Vec<(String, u32)> {
        let mut out: Vec<(String, u32)> = Vec::new();
        for r in &self.plays {
            let line = self.made_at.iter().find(|m| {
                m.entity == r.entity && (m.names.is_empty() || m.names.contains(&r.name))
            });
            let percent = line.map_or(100, |m| m.percent);
            match out.iter_mut().find(|(f, _)| *f == r.art.art) {
                Some(o) => o.1 = o.1.max(percent),
                None => out.push((r.art.art.clone(), percent)),
            }
        }
        out.retain(|(_, p)| *p < 100);
        out
    }

    /// The sequences the `#+ play` lines name that `p`'s game hasn't got,
    /// each once as `ENTITY NAME`: their lines draw nothing.
    #[must_use]
    pub fn plays_passed_over(&self, p: &Present) -> Vec<String> {
        let mut out = Vec::new();
        let shown = |r: &PlayRule| {
            (p.plays.iter()).any(|x| self.plays_of(&x.entity, &x.name).any(|l| l == r))
        };
        for r in self.plays.iter().filter(|r| !shown(r)) {
            let n = format!("{} {}", r.entity, r.name);
            if !out.contains(&n) {
                out.push(n);
            }
        }
        out
    }
}

/// The lines whose sequence the game has.
pub(super) fn resolve(
    rules: &ArtRules,
    p: &Present,
    placed: &dyn Fn(&Sized) -> Placed,
) -> Vec<PlayAt> {
    (p.plays.iter().enumerate())
        .flat_map(|(k, x)| {
            rules.plays_of(&x.entity, &x.name).map(move |r| PlayAt {
                play: k as u32,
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
        // A routine's move comes round in its own frames where it is
        // played: the clip's frame is that part of the clip's length, its
        // `every` or else its last line's end, so both end together. A
        // clip that stays holds its last picture as long as the look
        // likes (a line of 36,000 frames), which is no part of its
        // length: its last line counts for no longer than the longest of
        // those before it. Counted whole, a waking of 291 frames was
        // over in 3.
        let lines = || self.plays.iter().filter(move |r| r.play == x.play);
        let long = (lines().map(|r| r.every).find(|e| *e > 0))
            .or_else(|| {
                let last = lines().filter(|r| !r.over).max_by_key(|r| r.from)?;
                let held = (lines().filter(|r| !r.over && r.from < last.from))
                    .map(|r| r.to - r.from)
                    .max();
                Some(last.from + held.map_or(last.to - last.from, |h| h.min(last.to - last.from)))
            })
            .unwrap_or(0);
        let since = if x.round > 0 && long > 0 {
            (x.since % x.round) * long / x.round
        } else {
            x.since
        };
        let now = |over: bool| {
            self.plays
                .iter()
                .filter(move |r| {
                    let at = if r.every > 0 { since % r.every } else { since };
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
