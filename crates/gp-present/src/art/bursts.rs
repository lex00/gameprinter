//! The bursts of particles a look draws (GitHub issue 337): `#+ emitter
//! NAME ...` says what a burst the game's model starts by that name looks
//! like ([`crate::particles::Emitter`]), and a look with no line for one
//! draws nothing for it.
//!
//! A look drawn by place draws a burst at the place of the body its event
//! was of: its depth, and under a view that places its point and its scale,
//! about the body's foot. That is the place the body had when the event
//! fired, or for a body that went on that frame the one it had last. The
//! painter keeps it as the burst starts ([`Painter::step_by`]), so a body
//! that walks on, or is gone, leaves its burst where it was.

use super::depth::{Fields, Seen, Thrown};
use super::{ART_SUB, Art, ArtFrame, ArtRules, Holds, Painter, Src};
use crate::particles::{Burst, Emitter, MOST_DRAWN, Shows};
use crate::place::At;
use crate::{Present, Scene};

impl ArtRules {
    /// An `emitter` line's words after `emitter`. A name is one emitter's.
    pub(super) fn emitter_line(&mut self, w: &[&str]) -> Result<(), ()> {
        let e = Emitter::read(w)?;
        if self.emitters.iter().any(|x| x.name == e.name) {
            return Err(());
        }
        self.emitters.push(e);
        Ok(())
    }

    /// The emitters' art files.
    pub(super) fn emitter_files(&self) -> impl Iterator<Item = &str> {
        self.emitters.iter().filter_map(|e| match &e.shows {
            Shows::Art(f) => Some(f.as_str()),
            Shows::Color(_) => None,
        })
    }

    /// The emitters no effect of `p`'s game names, by name: they draw
    /// nothing.
    #[must_use]
    pub fn emitters_passed_over(&self, p: &Present) -> Vec<&str> {
        self.emitters
            .iter()
            .map(|e| e.name.as_str())
            .filter(|n| !p.effects.iter().any(|x| x.emitter.as_deref() == Some(*n)))
            .collect()
    }
}

/// By the presentation's effects, the emitter of the burst each starts.
pub(super) fn resolve(
    rules: &ArtRules,
    p: &Present,
    file: &dyn Fn(&str) -> u32,
) -> Vec<Option<(usize, Src)>> {
    let of = |name: &str| {
        let k = rules.emitters.iter().position(|e| e.name == name)?;
        Some((
            k,
            match &rules.emitters[k].shows {
                Shows::Color(c) => Src::Fill(*c),
                Shows::Art(f) => Src::Art(file(f)),
            },
        ))
    };
    p.effects
        .iter()
        .map(|e| e.emitter.as_deref().and_then(of))
        .collect()
}

/// A place and the foot there, in sixteenths of a pixel of the room.
type Spot = (At, [i64; 2]);

/// What the painter keeps for the bursts of a look drawn by place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Stood {
    level: Option<u32>,
    /// By body: the place it had last.
    bodies: Vec<Option<Spot>>,
    /// By burst ([`Burst::key`]): the place it started at.
    bursts: Vec<((u64, u32), Option<Spot>)>,
}

impl Stood {
    pub(super) fn drop_bodies(&mut self, gone: &[usize]) {
        gp_sim::systems::drop_at(&mut self.bodies, gone);
    }

    fn of(&self, b: &Burst) -> Option<Spot> {
        self.bursts.iter().find(|x| x.0 == b.key())?.1
    }
}

impl Painter {
    /// [`Painter::step`] for a look drawn by place, with what its places
    /// read (`counters` and `fields`, as [`Painter::frame_by`] takes them):
    /// it keeps where each burst of particles started. After a plain `step`
    /// a burst is drawn where the game has it.
    pub fn step_by(&mut self, art: &Art, p: &Present, s: &Scene, counters: Holds, fields: Fields) {
        self.step(art, s);
        if art.emitters.iter().all(Option::is_none) || !art.depth.by_place(s.level) {
            self.stood = Stood::default();
            return;
        }
        let size = |pic: u32| {
            p.pictures
                .get(pic as usize)
                .map_or([0, 0], |x| [i64::from(x.size[0]), i64::from(x.size[1])])
        };
        let seen = Seen {
            scene: &art.rested(s),
            size: &size,
            room: [0, 0],
            counters,
            fields,
            clock: self.clock,
        };
        let kept = &mut self.stood;
        if kept.level != s.level {
            *kept = Stood {
                level: s.level,
                ..Stood::default()
            };
        }
        kept.bodies.resize(s.bodies.len(), None);
        for (i, at) in kept.bodies.iter_mut().enumerate() {
            if let Some(now) = art.depth.stands(&art.rules.depth, &seen, i) {
                *at = Some(now);
            }
        }
        kept.bursts
            .retain(|(k, _)| s.bursts.iter().any(|b| b.key() == *k));
        for b in &s.bursts {
            if !kept.bursts.iter().any(|x| x.0 == b.key()) {
                // One already under way when the look was picked has no
                // place that can be known.
                let at = b.entity.filter(|_| b.age == 0);
                let at = at.and_then(|i| kept.bodies.get(i).copied().flatten());
                kept.bursts.push((b.key(), at));
            }
        }
    }

    /// The bursts of a frame, the oldest first: those with a place given
    /// back, for the look's view to sort and move, and the rest drawn where
    /// the game has them.
    pub(super) fn thrown(
        &self,
        art: &Art,
        s: &Scene,
        room: [i64; 2],
        out: &mut ArtFrame,
    ) -> Vec<Thrown> {
        let mut all = Vec::new();
        let mut most = MOST_DRAWN;
        for b in s.bursts.iter().rev() {
            let Some(&Some((k, src))) = art.emitters.get(b.effect) else {
                continue;
            };
            let mut draws = art.rules.emitters[k].draws(b, src, room);
            draws.truncate(most);
            most -= draws.len();
            all.push((b, draws));
        }
        let by_place = art.depth.by_place(s.level);
        let mut thrown = Vec::new();
        for (b, draws) in all.into_iter().rev() {
            match self.stood.of(b).filter(|_| by_place) {
                Some((at, foot)) => thrown.push(Thrown {
                    at,
                    from: [0, 1].map(|k| foot[k] + room[k] * ART_SUB),
                    draws,
                }),
                None => out.draws.extend(draws),
            }
        }
        thrown
    }
}
