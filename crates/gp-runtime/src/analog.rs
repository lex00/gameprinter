//! The words an analog frame is written with, the same in every text that
//! holds one frame a line: the input log (gp-evidence) and a frames file
//! (the page's recording, gp-web). `a:52,0,0,0,0,0` is the six axes in
//! [`AXES`]' order, `p:120,88` a pointer that is there and `p:120,88!` one
//! that is pressed. A frame at rest writes nothing, so a file of buttons
//! alone is as it was before.

use crate::{AXES, AXIS_MAX, FIRST_TRIGGER, Pointer};

/// Every axis of a frame, in [`AXES`]' order.
pub type Axes = [i8; AXES.len()];

/// The words of a frame's axes and pointer, each after a space.
pub fn words(axes: &Axes, pointer: Option<Pointer>) -> String {
    let mut out = String::new();
    if axes.iter().any(|&a| a != 0) {
        let list: Vec<String> = axes.iter().map(i8::to_string).collect();
        out = format!(" a:{}", list.join(","));
    }
    if let Some(p) = pointer {
        let down = if p.down { "!" } else { "" };
        out += &format!(" p:{},{}{down}", p.x, p.y);
    }
    out
}

/// Reads one word of [`words`] into the frame it is of. `false` for a word
/// that is neither an axes word nor a pointer's.
pub fn read_word(
    word: &str,
    axes: &mut Axes,
    pointer: &mut Option<Pointer>,
) -> Result<bool, String> {
    if let Some(list) = word.strip_prefix("a:") {
        let values: Vec<&str> = list.split(',').collect();
        if values.len() != AXES.len() {
            return Err(format!("{word:?} is not {} axes", AXES.len()));
        }
        for (k, v) in values.iter().enumerate() {
            axes[k] = axis_value(k, v)?;
        }
        return Ok(true);
    }
    if let Some(place) = word.strip_prefix("p:") {
        let (place, down) = match place.strip_suffix('!') {
            Some(p) => (p, true),
            None => (place, false),
        };
        let (x, y) = place_value(place)?;
        *pointer = Some(Pointer { x, y, down });
        return Ok(true);
    }
    Ok(false)
}

/// The value of axis `k` of [`AXES`] from its text, in its range.
pub fn axis_value(k: usize, text: &str) -> Result<i8, String> {
    let least = if k < FIRST_TRIGGER { -AXIS_MAX } else { 0 };
    text.parse::<i16>()
        .ok()
        .filter(|v| (least..=AXIS_MAX).contains(v))
        .map(|v| v as i8)
        .ok_or_else(|| {
            format!(
                "{} is a whole number from {least} to {AXIS_MAX}, not {text:?}",
                AXES[k]
            )
        })
}

/// A place `X,Y` in the game's own units.
pub fn place_value(text: &str) -> Result<(i32, i32), String> {
    text.split_once(',')
        .and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)))
        .ok_or_else(|| format!("a place is X,Y in whole numbers, not {text:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_s_words_read_back_and_rest_writes_none() {
        assert_eq!(words(&Axes::default(), None), "");
        let axes = [52, -127, 0, 0, 0, 127];
        let p = Some(Pointer {
            x: -4,
            y: 300,
            down: true,
        });
        let text = words(&axes, p);
        assert_eq!(text, " a:52,-127,0,0,0,127 p:-4,300!");
        let (mut a, mut q) = (Axes::default(), None);
        for w in text.split_whitespace() {
            assert!(read_word(w, &mut a, &mut q).unwrap());
        }
        assert_eq!((a, q), (axes, p));
        assert!(!read_word("r", &mut a, &mut q).unwrap());
    }

    #[test]
    fn a_value_past_its_range_is_refused() {
        let (mut a, mut p) = (Axes::default(), None);
        for bad in [
            "a:1,2",
            "a:128,0,0,0,0,0",
            "a:0,0,0,0,-1,0",
            "a:-128,0,0,0,0,0",
            "p:1",
            "p:1.5,2",
        ] {
            assert!(read_word(bad, &mut a, &mut p).is_err(), "{bad}");
        }
    }
}
