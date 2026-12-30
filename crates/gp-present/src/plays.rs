//! A pose sequence a hook starts on a body by name, as it is drawn
//! (feature `entity.plays`, [`gp_sim::plays`]; GitHub issue 336). Its place
//! is counted from the frame it started on, which is in the body, and from
//! nothing kept beside the world: a state put back, a rewind and a replay
//! show the picture the run showed.
//!
//! A model's clip draws one ([`crate::Clip::play`]), and a theme draws one
//! its own way with `#+ play` lines ([`crate::art`]), whose lengths are the
//! theme's own.

use gp_sim::world::Body;

use crate::Draw;

/// The sequence a clip shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Play {
    /// The body's word that holds the one started.
    pub word: u8,
    /// Its number among the entity's names.
    pub n: u8,
    /// Its pictures show once; else they go round until it is stopped.
    pub once: bool,
}

impl Play {
    /// The frames since body `b` started it, on `frame`, while it is the
    /// one it plays.
    #[must_use]
    pub fn since(&self, b: &Body, frame: u64) -> Option<u64> {
        let word = *b.ext.get(usize::from(self.word))?;
        let (n, since) = gp_sim::plays::read(word, frame)?;
        (n == usize::from(self.n)).then_some(since)
    }
}

/// A sequence of an entity, as a look's rules name it: `entity` and `name`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Named {
    pub entity: String,
    pub name: String,
}

/// What a body plays on a frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Playing {
    /// Its number in [`crate::Present::plays`].
    pub play: u32,
    /// The frames since it started, 0 on the first: also once its clip is
    /// over, since a theme may take longer over it.
    pub since: u64,
    /// For a routine's actor, the frames its move takes to come round
    /// where it is played (`gp_sim::routine::round`; GitHub issue 466): a
    /// look's clip of it is shown over that many, whatever its own length.
    /// 0 for any other body.
    pub round: u64,
    /// What the body would show if it played none, `x` and `y` counted from
    /// the draw it has: what a theme that draws the sequence itself draws
    /// before, after and under it.
    pub rest: Option<Draw>,
}

/// What `b` plays on the world's frame, less its [`Playing::rest`].
pub(crate) fn of(p: &crate::Present, spec: &gp_sim::Spec, b: &Body, frame: u64) -> Option<Playing> {
    let has = gp_sim::plays::of(spec, b)?;
    let (n, since) = gp_sim::plays::read(*b.ext.get(has.word)?, frame)?;
    let (entity, name) = (&spec.kinds[b.kind].name, has.names.get(n)?);
    let play = p
        .plays
        .iter()
        .position(|x| x.entity == *entity && x.name == *name)?;
    Some(Playing {
        play: play as u32,
        since,
        round: gp_sim::routine::round(spec, b).unwrap_or(0),
        rest: None,
    })
}
