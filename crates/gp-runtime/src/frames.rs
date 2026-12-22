//! A frames file: a run's input for a page or another build to play, a
//! line a frame. The first line is [`HEADER`], or [`HEADER_ANALOG`] when a
//! frame has an axis or a pointer; then controller 1's bits in hex,
//! controller 2's when any is down, `r` on a reset, and the words of
//! [`crate::analog`]. A page's recording is one (docs/web.md).

use crate::InputFrame;
use crate::analog::{self, Axes};

/// The first line of a file of buttons.
pub const HEADER: &str = "gp-frames 1";
/// The first line of a file with an axis or a pointer in it.
pub const HEADER_ANALOG: &str = "gp-frames 2";

/// The input as a frames file's text.
pub fn text(inputs: &[InputFrame]) -> Result<String, String> {
    let head = if inputs.iter().any(InputFrame::is_analog) {
        HEADER_ANALOG
    } else {
        HEADER
    };
    let mut s = format!("{head}\n");
    for f in inputs {
        let b = u16::try_from(f.buttons)
            .map_err(|_| "a frames file holds controllers 1 and 2 only".to_owned())?;
        let [b1, b2] = b.to_le_bytes();
        s += &format!("{b1:02x}");
        if b2 != 0 {
            s += &format!(" {b2:02x}");
        }
        if f.reset {
            s += " r";
        }
        s += &analog::words(&f.axes_all()?, f.pointer);
        s.push('\n');
    }
    Ok(s)
}

/// Reads a frames file of either version. A file of buttons with an axis
/// or a pointer in it is refused.
pub fn parse(text: &str) -> Result<Vec<InputFrame>, String> {
    let mut lines = text.lines();
    let analog = match lines.next() {
        Some(HEADER) => false,
        Some(HEADER_ANALOG) => true,
        _ => return Err("not a frames file".into()),
    };
    lines
        .enumerate()
        .map(|(i, l)| {
            let bad = |m: String| format!("frames line {}: {m}", i + 2);
            let mut words = l.split_whitespace();
            let b = words
                .next()
                .and_then(|w| u8::from_str_radix(w, 16).ok())
                .ok_or_else(|| bad("no controller bits".into()))?;
            let mut f = InputFrame {
                buttons: b.into(),
                ..InputFrame::default()
            };
            let mut axes = Axes::default();
            for w in words {
                if w == "r" {
                    f.reset = true;
                } else if analog && analog::read_word(w, &mut axes, &mut f.pointer).map_err(bad)? {
                } else {
                    let p2 = u8::from_str_radix(w, 16).map_err(|_| bad(format!("`{w}`")))?;
                    f.buttons |= u32::from(p2) << 8;
                }
            }
            if axes != Axes::default() {
                f.axes = axes.map(i16::from).to_vec();
            }
            Ok(f)
        })
        .collect()
}

/// Whether a text is a frames file, by its first line.
#[must_use]
pub fn is_frames(text: &str) -> bool {
    matches!(text.lines().next(), Some(HEADER | HEADER_ANALOG))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pointer;

    #[test]
    fn buttons_are_version_1_and_analog_version_2() {
        let mut f = vec![
            InputFrame {
                buttons: 1,
                ..InputFrame::default()
            },
            InputFrame {
                buttons: 0x0880,
                reset: true,
                ..InputFrame::default()
            },
        ];
        let t = text(&f).unwrap();
        assert_eq!(t, "gp-frames 1\n01\n80 08 r\n");
        assert_eq!(parse(&t).unwrap(), f);
        f[0].axes = vec![52, 0, 0, 0, 0, 0];
        f[1].pointer = Some(Pointer {
            x: 12,
            y: -3,
            down: true,
        });
        let t = text(&f).unwrap();
        assert_eq!(t, "gp-frames 2\n01 a:52,0,0,0,0,0\n80 08 r p:12,-3!\n");
        assert_eq!(parse(&t).unwrap(), f);
        assert!(parse(&t.replace("gp-frames 2", "gp-frames 1")).is_err());
        assert!(parse("01\n").is_err());
        assert!(parse("gp-frames 1\n01 x\n").is_err());
        assert!(is_frames(&t) && is_frames("gp-frames 1\n") && !is_frames("gp-frames 3\n"));
        f[0].buttons = 0x1_0000;
        assert!(text(&f).is_err());
    }
}
