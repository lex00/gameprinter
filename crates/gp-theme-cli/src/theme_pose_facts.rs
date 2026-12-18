//! What a rule can say about a pose before its call is paid for (GitHub
//! issue 224, from the research on issue 220): notes for the person or
//! agent who wrote the pose's sentence, printed by `gp theme pose make
//! --dry-run`. A note stops nothing; it says what to look at.
//!
//! Two kinds. Words that name something out of the picture: "walking
//! toward the server" came back as a room of computer servers, and the
//! owner's rule is that a sentence names only what the frame holds. And
//! what the original's white pen allows: on a 32-pixel face the sentence
//! decides the face, and a sentence that says an eye's white or a tooth
//! where the sprite has no white pen is wrong before any call. Whether a
//! mouth is open no rule here reads; that stays a question for the owner.

use gp_theme::pix::Rgba;

/// Words of a pose's sentence that name a place or a person the picture
/// does not hold, each with what it is.
const OUT_OF_FRAME: &[&str] = &[
    "toward",
    "towards",
    "away from",
    "bartender",
    "server",
    "customer",
    "the bar",
    "the door",
    "the room",
    "the crowd",
    "the audience",
    "the stage",
    "the camera",
];

/// The out-of-frame words in a pose's own words, as one note, or none.
pub(crate) fn out_of_frame(words: &str) -> Option<String> {
    let low = words.to_lowercase();
    let word = |w: &str| {
        low.match_indices(w).any(|(i, _)| {
            let before = low[..i].chars().next_back();
            let after = low[i + w.len()..].chars().next();
            !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
        })
    };
    let found: Vec<&str> = OUT_OF_FRAME.iter().copied().filter(|w| word(w)).collect();
    (!found.is_empty()).then(|| {
        format!(
            "its words say {}: a sentence names only what the picture holds (the figure, how it faces, its limbs and face), or the model draws the rest (\"toward the server\" came back as computer servers)",
            found
                .iter()
                .map(|w| format!("\"{w}\""))
                .collect::<Vec<_>>()
                .join(", ")
        )
    })
}

/// What the original's white pen allows, as one note: how many separate
/// white patches the figure has and where, or that it has none. `piece` is
/// the pose's original on flat magenta, at any whole scale.
pub(crate) fn whites(piece: &Rgba) -> Option<String> {
    let (w, h) = (piece.width as usize, piece.height as usize);
    let fig = |p: [u8; 4]| p[3] > 0 && !(p[0] > 200 && p[1] < 80 && p[2] > 200);
    let white = |p: [u8; 4]| fig(p) && p[0] >= 224 && p[1] >= 224 && p[2] >= 224;
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
    for (i, p) in piece.pixels.iter().enumerate() {
        if fig(*p) {
            x0 = x0.min(i % w);
            x1 = x1.max(i % w);
            y0 = y0.min(i / w);
            y1 = y1.max(i / w);
        }
    }
    if x0 > x1 {
        return None;
    }
    // Patches joined by their sides, each with its middle.
    let mut seen = vec![false; w * h];
    let mut patches: Vec<(usize, usize)> = Vec::new();
    for s in 0..w * h {
        if seen[s] || !white(piece.pixels[s]) {
            continue;
        }
        let (mut n, mut sx, mut sy) = (0usize, 0usize, 0usize);
        let mut todo = vec![s];
        seen[s] = true;
        while let Some(i) = todo.pop() {
            n += 1;
            sx += i % w;
            sy += i / w;
            let (x, y) = (i % w, i / w);
            let mut go = |j: usize| {
                if !seen[j] && white(piece.pixels[j]) {
                    seen[j] = true;
                    todo.push(j);
                }
            };
            if x > 0 {
                go(i - 1);
            }
            if x + 1 < w {
                go(i + 1);
            }
            if y > 0 {
                go(i - w);
            }
            if y + 1 < h {
                go(i + w);
            }
        }
        patches.push((sx / n, sy / n));
    }
    if patches.is_empty() {
        return Some("its original has no white pen: no white of an eye and no tooth can show, so its words should say neither".to_owned());
    }
    let third = |v: usize, lo: usize, hi: usize, names: [&'static str; 3]| {
        names[((v - lo) * 3 / (hi - lo + 1)).min(2)]
    };
    let places: Vec<String> = patches
        .iter()
        .map(|&(x, y)| {
            format!(
                "{} {}",
                third(y, y0, y1, ["upper", "middle", "lower"]),
                third(x, x0, x1, ["left", "centre", "right"])
            )
        })
        .collect();
    Some(format!(
        "its original has {} white patch{} ({}): each is an eye's white, a tooth or a highlight, and its words should say which and say no more of them than that",
        patches.len(),
        if patches.len() == 1 { "" } else { "es" },
        places.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_that_names_something_out_of_the_picture_gets_a_note() {
        let n = out_of_frame("Walking toward the server, mouth open.").unwrap();
        assert!(n.contains("\"toward\"") && n.contains("\"server\""), "{n}");
        assert!(out_of_frame("Facing left, one finger up, mouth open.").is_none());
        // A word inside another is not it.
        assert!(out_of_frame("An observer's glare, a barbed collar.").is_none());
    }

    #[test]
    fn the_white_pen_of_an_original_is_counted_in_patches() {
        let mut p = Rgba::new(40, 40);
        p.pixels.fill([255, 0, 255, 255]);
        for y in 4..36 {
            for x in 8..32 {
                p.set(x, y, [160, 40, 160, 255]);
            }
        }
        assert!(whites(&p).unwrap().contains("no white pen"));
        for (x, y) in [(10, 6), (11, 6), (28, 7), (20, 30)] {
            p.set(x, y, [255, 255, 255, 255]);
        }
        let n = whites(&p).unwrap();
        assert!(n.contains("3 white patches"), "{n}");
        assert!(n.contains("upper left, upper right, lower centre"), "{n}");
        let mut none = Rgba::new(8, 8);
        none.pixels.fill([255, 0, 255, 255]);
        assert!(whites(&none).is_none());
    }
}
