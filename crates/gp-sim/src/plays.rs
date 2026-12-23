//! A pose sequence a hook starts on a body by its name ([`Plays`]; GitHub
//! issue 336). The simulation keeps one thing of it, in a word of the
//! body's own ([`crate::world::Body::ext`]): which sequence it is and the
//! frame it started on. What is drawn is worked out from that and the
//! frame, so a state put back shows the picture it would have shown, and
//! the pictures and how long each shows are the presentation's: the rules
//! never learn when a sequence is over, and a theme may take longer over
//! it with the same game.

use crate::spec::Spec;
use crate::world::Body;

/// The sequences a kind of body has: the entity's `plays`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plays {
    /// The kind, an index into [`Spec::kinds`].
    pub kind: usize,
    /// The word of [`Body::ext`] that holds the one started.
    pub word: usize,
    /// Their names, at most [`MOST`].
    pub names: Vec<String>,
}

/// The most names one entity may give: a word's low byte says which.
pub const MOST: usize = 255;

/// The word for sequence `n` started on `frame`: 0 is none, so the low
/// byte is `n` and one, and the frame is above it.
#[must_use]
pub fn word(n: usize, frame: u64) -> i64 {
    ((frame << 8) | (n as u64 + 1)) as i64
}

/// The sequence a word holds and the frames since it started, on `frame`:
/// 0 on the frame it was started. None for a word of 0, and for a start
/// still to come.
#[must_use]
pub fn read(word: i64, frame: u64) -> Option<(usize, u64)> {
    let (n, start) = ((word as u64) & 0xFF, (word as u64) >> 8);
    Some((n.checked_sub(1)? as usize, frame.checked_sub(start)?))
}

/// The sequences of `body`'s kind, if it has any.
#[must_use]
pub fn of<'a>(spec: &'a Spec, body: &Body) -> Option<&'a Plays> {
    spec.plays.iter().find(|p| p.kind == body.kind)
}

/// Starts the sequence `name` on `body` at its first picture, whatever it
/// was playing, for a hook that changes a copy of another body
/// ([`crate::ExtCx::set_body`]); its own is [`crate::ExtCx::play`].
///
/// # Panics
/// On a name the model's entity doesn't give, as a parameter it doesn't
/// give does: a hook and a model that disagree fail loudly.
pub fn start(spec: &Spec, body: &mut Body, name: &str, frame: u64) {
    let found = of(spec, body).and_then(|p| Some((p, p.names.iter().position(|n| n == name)?)));
    let Some((p, n)) = found else {
        panic!(
            "the model gives entity `{}` no `plays` named `{name}`",
            spec.kind(body).name
        )
    };
    body.ext[p.word] = word(n, frame);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_says_which_and_since_when() {
        assert_eq!(read(0, 9), None, "nothing started");
        assert_eq!(read(word(0, 9), 9), Some((0, 0)));
        assert_eq!(read(word(254, 9), 109), Some((254, 100)));
        assert_eq!(read(word(1, 9), 8), None, "it has not started yet");
        // Days of play fit.
        assert_eq!(read(word(3, 1 << 40), (1 << 40) + 7), Some((3, 7)));
    }
}
