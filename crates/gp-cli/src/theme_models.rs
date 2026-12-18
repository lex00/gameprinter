//! What gp asks of an image model, and which model takes which ask
//! (GitHub issue 265): one table every command reads, so a new model is a
//! row here and no command grows a list of its own.
//!
//! An ask is something gp wants from a call whatever the model: a region
//! changed and the rest kept, several results, references, a quality, a
//! size. A model takes an ask natively, or gp fills it itself, or the ask
//! is not there for that model and the command says so before any call.
//! A row says only what gp's own calls send and what a paid call has
//! shown: nothing is copied from a provider's page unproved.
//!
//! | Ask | What gp does where the model lacks it |
//! |---|---|
//! | region | Nothing yet: `gp theme pose edit` names the models that take a mask. Whatever the model, gp pastes the result back through the mask itself, so no pixel outside it changes |
//! | results | One call a result |
//! | palette | [`snap`]: each pixel to the nearest of the palette's colours, after the call |
//! | size | The model's nearest ratio, then gp's own fit to the sprite's box |
//! | references | The command refuses more than the model takes |

use anyhow::Result;
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_runway as rw;
use gp_theme::pix::Rgba;

/// How a model reads a mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mask {
    /// The model takes no mask through the API gp calls.
    None,
    /// Black is changed and white kept (Ideogram), the reverse of gp's
    /// own mask files.
    BlackEdited,
}

/// One model's row.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Model {
    pub id: &'static str,
    /// Whether it changes a region by a mask, and which way the mask reads.
    pub mask: Mask,
    /// The most results one call gives.
    pub results: u32,
    /// The qualities it is asked by, the default first; empty when it has
    /// none.
    pub qualities: &'static [&'static str],
    /// Whether a masked result comes back at the source's own size.
    pub keeps_size: bool,
    /// What is known of it from paid calls, in a sentence.
    pub seen: &'static str,
}

/// Every model gp calls, in the order a list shows them.
pub(crate) const MODELS: &[Model] = &[
    Model {
        id: "seedream5.5",
        mask: Mask::None,
        results: 1,
        qualities: &[],
        keeps_size: false,
        seen: "the poses' model: follows @orig and @outline closely; charged one credit more for each reference",
    },
    Model {
        id: "gpt_image_2",
        mask: Mask::None,
        results: 1,
        qualities: &["high", "medium", "low", "auto"],
        keeps_size: false,
        seen: "sheets of many pictures; an opaque background is asked for",
    },
    Model {
        id: "gen4_image",
        mask: Mask::None,
        results: 1,
        qualities: &[],
        keeps_size: false,
        seen: "rooms and style boards; three references at most",
    },
    Model {
        id: "gen4_image_turbo",
        mask: Mask::None,
        results: 1,
        qualities: &[],
        keeps_size: false,
        seen: "needs one reference at least",
    },
    Model {
        id: "nano_banana_2.1",
        mask: Mask::None,
        results: 1,
        qualities: &[],
        keeps_size: false,
        seen: "",
    },
    Model {
        id: "gemini_image3.1_flash",
        mask: Mask::None,
        results: 1,
        qualities: &[],
        keeps_size: false,
        seen: "",
    },
    Model {
        id: "ideogram_4_6",
        mask: Mask::BlackEdited,
        results: 8,
        qualities: &["medium", "high"],
        keeps_size: true,
        seen: "a region edit of a pose, 2026-12-15: it drew inside the mask what 23 whole remakes had not, and changed 0.4% to 6.8% of the pixels outside it, which gp put back",
    },
    Model {
        id: "ideogram_4_5",
        mask: Mask::BlackEdited,
        results: 8,
        qualities: &["medium", "high"],
        keeps_size: true,
        seen: "",
    },
];

/// A model's row, or None for one gp does not call.
pub(crate) fn of(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

/// The models that change a region by a mask, in the table's order.
#[cfg(test)]
pub(crate) fn masked() -> Vec<&'static str> {
    MODELS
        .iter()
        .filter(|m| m.mask != Mask::None)
        .map(|m| m.id)
        .collect()
}

/// `RRGGBB` colours, one or more separated by commas or white space, as a
/// palette.
pub(crate) fn palette(s: &str) -> Result<Vec<[u8; 3]>> {
    let mut out = Vec::new();
    for c in s
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|c| !c.is_empty())
    {
        let c = c.trim_start_matches('#');
        let p = crate::theme_ops::color(c).map_err(anyhow::Error::msg)?;
        out.push([p[0], p[1], p[2]]);
    }
    if out.is_empty() {
        anyhow::bail!("a palette names one colour at least (RRGGBB)");
    }
    Ok(out)
}

/// The palette of a picture: its solid pixels' colours, the commonest
/// first, `most` at most.
pub(crate) fn palette_of(img: &Rgba, most: usize) -> Vec<[u8; 3]> {
    let mut n: std::collections::HashMap<[u8; 3], usize> = std::collections::HashMap::new();
    for p in &img.pixels {
        if p[3] >= 128 {
            *n.entry([p[0], p[1], p[2]]).or_default() += 1;
        }
    }
    let mut all: Vec<([u8; 3], usize)> = n.into_iter().collect();
    all.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    all.into_iter().take(most).map(|(c, _)| c).collect()
}

/// `img` with each solid pixel inside `mask` (every pixel when None) set
/// to the palette's nearest colour, by the distance in RGB, the first of
/// two as near. Alpha is kept. How many pixels changed.
pub(crate) fn snap(img: &mut Rgba, palette: &[[u8; 3]], mask: Option<&[bool]>) -> usize {
    let mut changed = 0;
    for (k, p) in img.pixels.iter_mut().enumerate() {
        if p[3] == 0 || mask.is_some_and(|m| !m[k]) {
            continue;
        }
        let d = |c: &[u8; 3]| -> u32 {
            (0..3)
                .map(|i| u32::from(c[i].abs_diff(p[i])).pow(2))
                .sum::<u32>()
        };
        let Some(best) = palette.iter().min_by_key(|c| d(c)) else {
            continue;
        };
        if [p[0], p[1], p[2]] != *best {
            changed += 1;
            *p = [best[0], best[1], best[2], p[3]];
        }
    }
    changed
}

/// `gp theme models`: the table.
pub(crate) fn run() -> Outcome {
    let mut rows = Vec::new();
    let mut text = format!(
        "{:<22} {:<14} {:>7} {:>6} {:>7}  {}\n",
        "model", "region", "results", "refs", "prompt", "quality"
    );
    for m in MODELS {
        // A masked model is sent the picture edited and the pose's own
        // references, three at most (GitHub issue 180; no paid call has
        // shown how many it takes), and its prompt's limit has not been
        // met: that is not claimed.
        let masked = m.mask != Mask::None;
        let (least, most) = if masked {
            (1, 4)
        } else {
            rw::reference_limits(m.id)
        };
        let prompt = if masked {
            "?".to_owned()
        } else {
            rw::prompt_limit(m.id).to_string()
        };
        let region = match m.mask {
            Mask::None => "-",
            Mask::BlackEdited => "mask",
        };
        text.push_str(&format!(
            "{:<22} {:<14} {:>7} {:>6} {:>7}  {}\n",
            m.id,
            region,
            m.results,
            if least == most {
                most.to_string()
            } else if least > 0 {
                format!("{least}-{most}")
            } else {
                most.to_string()
            },
            prompt,
            if m.qualities.is_empty() {
                "-".to_owned()
            } else {
                m.qualities.join(", ")
            },
        ));
        rows.push(json!({
            "model": m.id,
            "region": m.mask != Mask::None,
            "mask": match m.mask { Mask::None => Value::Null, Mask::BlackEdited => json!("black is edited") },
            "results": m.results,
            "references": {"least": least, "most": most},
            "prompt_limit": if masked { Value::Null } else { json!(rw::prompt_limit(m.id)) },
            "qualities": m.qualities,
            "keeps_size": m.keeps_size,
            "seen": m.seen,
        }));
    }
    text.push_str(
        "\nregion: the model changes a region by a mask (gp theme pose edit); gp pastes every result back through the mask, so nothing outside it changes.\nresults: the most pictures one call gives. refs: the references a call may send. prompt: the most characters.\nNo model here holds a palette or draws at a sprite's own size: gp snaps colours after the call (the theme's palette and pixel grid, and gp theme pose edit --palette) and fits the picture to the sprite's box.\n",
    );
    let seen: Vec<String> = MODELS
        .iter()
        .filter(|m| !m.seen.is_empty())
        .map(|m| format!("  {}: {}", m.id, m.seen))
        .collect();
    text.push_str(&format!("\nseen in paid calls:\n{}\n", seen.join("\n")));
    Outcome::ok(json!({"models": rows}), text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every model a command may name has a row, and the masked ones are
    /// the two the edit was proved on.
    #[test]
    fn the_table_has_every_model_and_names_the_masked_ones() {
        for id in [
            "seedream5.5",
            "gpt_image_2",
            "gen4_image",
            "gen4_image_turbo",
            "nano_banana_2.1",
            "gemini_image3.1_flash",
        ] {
            let m = of(id).unwrap();
            assert_eq!((m.mask, m.results), (Mask::None, 1), "{id}");
        }
        assert_eq!(masked(), ["ideogram_4_6", "ideogram_4_5"]);
        assert!(of("nothing").is_none());
        let o = run();
        assert_eq!(o.json["models"].as_array().unwrap().len(), MODELS.len());
        assert!(o.text.contains("ideogram_4_6"), "{}", o.text);
    }

    /// A snap moves each solid pixel to the nearest palette colour, keeps
    /// alpha, leaves clear pixels and pixels outside the mask.
    #[test]
    fn snap_moves_solid_pixels_to_the_nearest_colour_inside_the_mask() {
        let mut img = Rgba::new(4, 1);
        img.set(0, 0, [250, 10, 10, 255]);
        img.set(1, 0, [10, 10, 240, 200]);
        img.set(2, 0, [9, 9, 9, 0]);
        img.set(3, 0, [250, 10, 10, 255]);
        let pal = palette("ff0000, #0000FF").unwrap();
        let n = snap(&mut img, &pal, Some(&[true, true, true, false]));
        assert_eq!(n, 2);
        assert_eq!(img.get(0, 0), [255, 0, 0, 255]);
        assert_eq!(img.get(1, 0), [0, 0, 255, 200]);
        assert_eq!(img.get(2, 0), [9, 9, 9, 0]);
        assert_eq!(img.get(3, 0), [250, 10, 10, 255]);
        assert!(palette("").is_err());
        assert!(palette("red").is_err());
    }

    /// A picture's palette is its solid colours, the commonest first.
    #[test]
    fn a_pictures_palette_is_its_solid_colours_commonest_first() {
        let mut img = Rgba::new(4, 1);
        img.set(0, 0, [1, 2, 3, 255]);
        img.set(1, 0, [1, 2, 3, 255]);
        img.set(2, 0, [9, 9, 9, 255]);
        img.set(3, 0, [7, 7, 7, 0]);
        assert_eq!(palette_of(&img, 8), [[1, 2, 3], [9, 9, 9]]);
        assert_eq!(palette_of(&img, 1), [[1, 2, 3]]);
    }
}
