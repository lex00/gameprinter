//! Controller 1's analog axes and a pointer, as a frame's input holds them
//! (docs/controls.md; GitHub issues 322 and 330): whole numbers, quantised
//! once where the device was read. A hook reads them by
//! [`crate::ExtCx::axis`], [`crate::ExtCx::pointer`] and
//! [`crate::ExtCx::pointer_pressed`]. A game reads only what its model
//! declares ([`Declared`]).

/// The axes' names, in the order a frame holds them: each stick across
/// (right is positive) and down (down is positive), then the triggers.
/// The runtime protocol's `gp_runtime::AXES`.
pub const AXES: [&str; 6] = [
    "left_x",
    "left_y",
    "right_x",
    "right_y",
    "left_trigger",
    "right_trigger",
];

/// What made the newest press of the person playing: the keyboard, a
/// gamepad or a finger on a touch screen (docs/controls.md, "The device
/// last used"). A page's controls say it; a hook reads it by
/// [`crate::ExtCx::input_kind`] and a text of the model picks a line by
/// it (`input.kind`), to name a button as the device in hand has it. It is
/// for what is shown only: it is no part of a frame's input, of the
/// canonical state or of its hash, no recording holds it, and a run with
/// no device reads [`Kind::Keys`]. A hook that changes the game by it
/// makes a game that doesn't replay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    /// The keyboard, and with no device.
    #[default]
    Keys,
    Pad,
    Touch,
}

impl Kind {
    /// Its number, which a text's `pick` reads: 0 keys, 1 pad, 2 touch.
    #[must_use]
    pub fn code(self) -> i64 {
        match self {
            Kind::Keys => 0,
            Kind::Pad => 1,
            Kind::Touch => 2,
        }
    }

    /// The kind a number names; keys for one that names none.
    #[must_use]
    pub fn of(code: u32) -> Kind {
        match code {
            1 => Kind::Pad,
            2 => Kind::Touch,
            _ => Kind::Keys,
        }
    }
}

/// An axis at its end. A stick's axis is `-AXIS_MAX` to `AXIS_MAX` and a
/// trigger's 0 to `AXIS_MAX`.
pub const AXIS_MAX: i64 = 127;

/// A mouse or a finger on a frame: its place in whole game units and
/// whether it is pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pointer {
    pub x: i32,
    pub y: i32,
    pub down: bool,
}

/// What a frame's input holds beside its buttons. The default is at rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Analog {
    /// In [`AXES`]' order.
    pub axes: [i8; AXES.len()],
    /// None while there is no pointer on the picture.
    pub pointer: Option<Pointer>,
}

/// The analog input as a world keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Held {
    /// This frame's.
    pub now: Analog,
    /// Whether the pointer was pressed the frame before.
    pub was_down: bool,
}

impl Held {
    /// Takes the next frame's.
    pub(crate) fn next(&mut self, now: Analog) {
        self.was_down = self.down();
        self.now = now;
    }

    fn down(&self) -> bool {
        self.now.pointer.is_some_and(|p| p.down)
    }

    /// Whether the pointer is pressed this frame and wasn't the frame
    /// before.
    pub fn pressed(&self) -> bool {
        self.down() && !self.was_down
    }
}

/// What a pointer's place is measured in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plane {
    /// The level's own pixels, through the view.
    Level,
    /// The screen's pixels, from the picture's top left corner.
    Screen,
}

/// What a model says its game reads (`input.axes`, `input.pointer`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declared {
    /// By [`AXES`]: whether the game reads it.
    pub axes: [bool; AXES.len()],
    pub pointer: Option<Plane>,
}

/// [`Declared`] for a spec, `None` for a game of buttons alone.
pub(crate) fn declares(spec: &crate::Spec) -> ([bool; AXES.len()], Option<Plane>) {
    spec.analog
        .as_ref()
        .map_or(([false; AXES.len()], None), |d| (d.axes, d.pointer))
}

impl Analog {
    /// What the frame holds that the game declares: the rest at rest.
    #[must_use]
    pub fn declared(mut self, spec: &crate::Spec) -> Self {
        let (axes, pointer) = declares(spec);
        for (v, on) in self.axes.iter_mut().zip(axes) {
            if !on {
                *v = 0;
            }
        }
        self.pointer = self.pointer.filter(|_| pointer.is_some());
        self
    }

    /// What the frame holds that the game doesn't declare, in words, for a
    /// run that must not lose input unsaid.
    pub fn undeclared(&self, spec: &crate::Spec) -> Option<String> {
        let (axes, pointer) = declares(spec);
        for (k, v) in self.axes.iter().enumerate() {
            if *v != 0 && !axes[k] {
                return Some(format!(
                    "the model reads no axis {0} (declare it: [input.axes.{0}])",
                    AXES[k]
                ));
            }
        }
        (self.pointer.is_some() && pointer.is_none())
            .then(|| "the model reads no pointer (declare it: [input.pointer])".into())
    }
}

/// The part of a canonical state that only a frame with an axis off its
/// rest or a pointer has, after every other: these four bytes, then
/// [`PART_BYTES`]. A state at rest has none of it, so a state of buttons
/// alone has the bytes and the hash it had before analog input.
const PART: &[u8; 4] = b"GPAN";
/// The part's own version: raise it when its bytes change.
const PART_VERSION: u8 = 1;
/// The bytes after the four: the version, the axes, the flags and a place.
const PART_BYTES: usize = 1 + AXES.len() + 1 + 8;

pub(crate) fn write_part(h: &Held, out: &mut Vec<u8>) {
    if *h == Held::default() {
        return;
    }
    out.extend_from_slice(PART);
    out.push(PART_VERSION);
    out.extend(h.now.axes.map(|a| a as u8));
    let p = h.now.pointer.unwrap_or_default();
    out.push(u8::from(h.now.pointer.is_some()) | u8::from(p.down) << 1 | u8::from(h.was_down) << 2);
    out.extend_from_slice(&p.x.to_le_bytes());
    out.extend_from_slice(&p.y.to_le_bytes());
}

/// Reads the part from the bytes left after the rest of a state: no bytes
/// is at rest.
pub(crate) fn read_part(bytes: &[u8]) -> Result<Held, String> {
    if bytes.is_empty() {
        return Ok(Held::default());
    }
    let left = || format!("{} bytes left over after the model state", bytes.len());
    let b = bytes.strip_prefix(PART).ok_or_else(left)?;
    if b.first() != Some(&PART_VERSION) || b.len() != PART_BYTES {
        return Err(left());
    }
    let mut axes = [0i8; AXES.len()];
    for (a, v) in axes.iter_mut().zip(&b[1..]) {
        *a = *v as i8;
    }
    let flags = b[1 + AXES.len()];
    let at = |i: usize| {
        let mut n = [0u8; 4];
        n.copy_from_slice(&b[i..i + 4]);
        i32::from_le_bytes(n)
    };
    Ok(Held {
        now: Analog {
            axes,
            pointer: (flags & 1 != 0).then(|| Pointer {
                x: at(2 + AXES.len()),
                y: at(6 + AXES.len()),
                down: flags & 2 != 0,
            }),
        },
        was_down: flags & 4 != 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_part_reads_back_and_rest_has_none() {
        let mut out = vec![];
        write_part(&Held::default(), &mut out);
        assert!(out.is_empty());
        assert_eq!(read_part(&[]).unwrap(), Held::default());
        for h in [
            Held {
                was_down: true,
                ..Held::default()
            },
            Held {
                now: Analog {
                    axes: [-127, 1, 0, 0, 0, 127],
                    pointer: Some(Pointer {
                        x: -5,
                        y: 70_000,
                        down: true,
                    }),
                },
                was_down: false,
            },
        ] {
            let mut out = vec![];
            write_part(&h, &mut out);
            assert_eq!(out.len(), PART.len() + PART_BYTES);
            assert_eq!(read_part(&out).unwrap(), h);
            assert!(read_part(&out[..out.len() - 1]).is_err());
        }
        assert!(read_part(&[0]).unwrap_err().contains("left over"));
    }

    #[test]
    fn a_press_is_down_now_and_not_before() {
        let down = Analog {
            pointer: Some(Pointer {
                down: true,
                ..Pointer::default()
            }),
            ..Analog::default()
        };
        let mut h = Held::default();
        h.next(down);
        assert!(h.pressed());
        h.next(down);
        assert!(!h.pressed());
        h.next(Analog::default());
        h.next(down);
        assert!(h.pressed());
    }
}
