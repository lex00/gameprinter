//! What a frame of input holds beside its buttons: controller 1's analog
//! axes and a pointer in the game's own units, each a whole number
//! quantised where the device was read (docs/controls.md, docs/recording.md).
//! The input log keeps them as words on a frame's line and a clip as spans.

use serde::{Deserialize, Serialize};

use gp_runtime::analog::{self, Axes};
pub use gp_runtime::{AXES, AXIS_MAX, FIRST_TRIGGER};

use crate::input_log::InputFrame;

/// A mouse or a finger on a frame, in the game's own units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Pointer {
    pub x: i32,
    pub y: i32,
    pub down: bool,
}

impl From<Pointer> for gp_runtime::Pointer {
    fn from(p: Pointer) -> Self {
        Self {
            x: p.x,
            y: p.y,
            down: p.down,
        }
    }
}

impl From<gp_runtime::Pointer> for Pointer {
    fn from(p: gp_runtime::Pointer) -> Self {
        Self {
            x: p.x,
            y: p.y,
            down: p.down,
        }
    }
}

/// A frame's axes, in [`AXES`]' order, and its pointer. The default is at
/// rest: what every frame of an older log reads as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Analog {
    pub axes: Axes,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pointer: Option<Pointer>,
}

impl Analog {
    /// A runtime frame's, for a log of it: an axis past its range is held
    /// to it.
    pub fn of(f: &gp_runtime::InputFrame) -> Self {
        let mut axes = Axes::default();
        for (a, v) in axes.iter_mut().zip(&f.axes) {
            *a = (*v).clamp(-AXIS_MAX, AXIS_MAX) as i8;
        }
        Self {
            axes,
            pointer: f.pointer.map(Into::into),
        }
    }

    pub fn is_rest(&self) -> bool {
        *self == Self::default()
    }

    /// The words of the frame's line ([`gp_runtime::analog::words`]).
    pub fn words(&self) -> String {
        analog::words(&self.axes, self.pointer.map(Into::into))
    }

    /// Reads one word of a frame's line; `false` when it is neither.
    pub fn read_word(&mut self, word: &str) -> Result<bool, String> {
        let mut p = self.pointer.map(Into::into);
        let read = analog::read_word(word, &mut self.axes, &mut p)?;
        self.pointer = p.map(Into::into);
        Ok(read)
    }

    /// The runtime protocol's `axes`: empty at rest.
    pub fn axes_list(&self) -> Vec<i16> {
        if self.axes == Axes::default() {
            return Vec::new();
        }
        self.axes.iter().map(|&a| i16::from(a)).collect()
    }
}

impl From<&InputFrame> for gp_runtime::InputFrame {
    fn from(f: &InputFrame) -> Self {
        Self {
            buttons: f.buttons_word(),
            axes: f.analog.axes_list(),
            reset: f.reset,
            pointer: f.analog.pointer.map(Into::into),
        }
    }
}

/// A pointer span's name: `point` is there and not pressed, `press` is.
const POINT: &str = "point";
const PRESS: &str = "press";

/// Whether a span is one of an axis or the pointer: its name is one of
/// theirs.
pub fn is_span(spec: &str) -> bool {
    spec.split_once('=')
        .is_some_and(|(name, _)| name == POINT || name == PRESS || AXES.contains(&name))
}

/// The values of a span, one for each of its frames: `V` for all of them,
/// or `V;V*N;V`, each held for its count of frames.
fn values(list: &str, frames: usize) -> Result<Vec<&str>, String> {
    if !list.contains([';', '*']) {
        return Ok(vec![list; frames]);
    }
    let mut out = Vec::new();
    for item in list.split(';') {
        let (v, n) = match item.split_once('*') {
            Some((v, n)) => (
                v,
                n.parse::<usize>()
                    .ok()
                    .filter(|&n| n > 0 && n <= frames)
                    .ok_or_else(|| format!("{item:?}: a value is held for a count of frames"))?,
            ),
            None => (item, 1),
        };
        out.extend(std::iter::repeat_n(v, n));
        if out.len() > frames {
            break;
        }
    }
    if out.len() != frames {
        return Err(format!(
            "the values are for {}{} frames and the span has {frames}",
            if out.len() > frames { "at least " } else { "" },
            out.len()
        ));
    }
    Ok(out)
}

/// Lays the values of a span named `name` (before its `=`) over its frames.
pub fn apply(name: &str, list: &str, frames: &mut [InputFrame]) -> Result<(), String> {
    let of = values(list, frames.len())?;
    if name == POINT || name == PRESS {
        for (f, v) in frames.iter_mut().zip(of) {
            let (x, y) = analog::place_value(v)?;
            f.analog.pointer = Some(Pointer {
                x,
                y,
                down: name == PRESS,
            });
        }
        return Ok(());
    }
    let k = AXES
        .iter()
        .position(|a| *a == name)
        .ok_or_else(|| format!("no axis {name:?}; they are {}", AXES.join(", ")))?;
    for (f, v) in frames.iter_mut().zip(of) {
        f.analog.axes[k] = analog::axis_value(k, v)?;
    }
    Ok(())
}

/// One name's values over the frames as spans: a span for each stretch
/// with a value, its values joined with how many frames each is held.
fn stretches(name: &str, of: impl Iterator<Item = Option<String>>, out: &mut Vec<String>) {
    let mut runs: Vec<(String, usize)> = Vec::new();
    let mut from = 0;
    let mut close = |runs: &mut Vec<(String, usize)>, from: usize, end: usize| {
        if let [(v, _)] = runs.as_slice() {
            out.push(format!("{name}={v}@{from}-{}", end - 1));
        } else if !runs.is_empty() {
            let list: Vec<String> = runs
                .iter()
                .map(|(v, n)| {
                    if *n == 1 {
                        v.clone()
                    } else {
                        format!("{v}*{n}")
                    }
                })
                .collect();
            out.push(format!("{name}={}@{from}-{}", list.join(";"), end - 1));
        }
        runs.clear();
    };
    let mut end = 0;
    for v in of {
        match v {
            Some(v) => {
                if runs.is_empty() {
                    from = end;
                }
                match runs.last_mut() {
                    Some((last, n)) if *last == v => *n += 1,
                    _ => runs.push((v, 1)),
                }
            }
            None => close(&mut runs, from, end),
        }
        end += 1;
    }
    close(&mut runs, from, end);
}

/// The axes and the pointer of `frames` as spans, which
/// [`crate::input_log::generate`] reads: none for frames at rest.
pub fn spans_of(frames: &[InputFrame]) -> Vec<String> {
    let mut out = Vec::new();
    for (k, name) in AXES.iter().enumerate() {
        stretches(
            name,
            frames.iter().map(|f| {
                let v = f.analog.axes[k];
                (v != 0).then(|| v.to_string())
            }),
            &mut out,
        );
    }
    for (name, down) in [(POINT, false), (PRESS, true)] {
        stretches(
            name,
            frames.iter().map(|f| {
                f.analog
                    .pointer
                    .filter(|p| p.down == down)
                    .map(|p| format!("{},{}", p.x, p.y))
            }),
            &mut out,
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input_log::{InputLog, generate};

    fn frame(axes: Axes, pointer: Option<(i32, i32, bool)>) -> InputFrame {
        InputFrame {
            polled: true,
            analog: Analog {
                axes,
                pointer: pointer.map(|(x, y, down)| Pointer { x, y, down }),
            },
            ..InputFrame::default()
        }
    }

    #[test]
    fn spans_say_every_frame_and_read_back() {
        let mut frames = vec![frame([0; 6], None)];
        frames.push(frame([52, 0, 0, 0, 0, 0], None));
        frames.push(frame([53, 0, 0, 0, 0, 0], Some((120, 88, false))));
        frames.push(frame([53, -7, 0, 0, 0, 0], Some((120, 88, true))));
        frames.push(frame([0, -7, 0, 0, 9, 0], Some((-1, 88, true))));
        let spans = spans_of(&frames);
        assert_eq!(
            spans,
            [
                "left_x=52;53*2@1-3",
                "left_y=-7@3-4",
                "left_trigger=9@4-4",
                "point=120,88@2-2",
                "press=120,88;-1,88@3-4",
            ]
        );
        let s: Vec<&str> = spans.iter().map(String::as_str).collect();
        assert_eq!(generate(5, &s).unwrap().frames, frames);
        // The log's text holds the same frames.
        let mut log = InputLog::new(1);
        log.frames = frames;
        assert_eq!(InputLog::parse(&log.to_text()).unwrap(), log);
    }

    #[test]
    fn a_wrong_span_says_what_is_wrong() {
        for (span, say) in [
            ("left_x=128@0-1", "whole number"),
            ("left_x=1;2;3@0-1", "values are for"),
            ("left_x=1*9@0-1", "count of frames"),
            ("press=12@0-1", "X,Y"),
            ("left_z=1@0-1", "no axis"),
            ("right_trigger=-1@0-1", "from 0"),
        ] {
            let e = generate(5, &[span]).unwrap_err().to_string();
            assert!(e.contains(say), "{span}: {e}");
        }
        // Counts that together run far past the frames stop early.
        assert!(values("1*4;1*4;1*4", 5).is_err());
    }
}
