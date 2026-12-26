//! A clip a move drives (`gp theme pose clip --move`; GitHub issue 379;
//! docs/moves.md, "Driving a clip"): one Runway video-to-video call that
//! sends a move's video, made small ([`crate::moves::driver`]), and the
//! character's still as its reference, and asks for the character in the
//! performer's place. Its prompt is composed from the theme's prompt
//! layers as any clip's is. What is behind the character is his flat
//! ground, which the cut keys away, or with `--backdrop` the words given,
//! and then the clip's frames are kept whole.

use std::fmt::Write as _;
use std::fs;

use anyhow::{Result, anyhow, bail};
use base64::Engine;
use gp_evidence::Paths;
use gp_mcp::{layers, pose};
use serde_json::{Value, json};

use super::{
    ClipArgs, DrivenBy, Paid, Plan, Recipe, Remade, Send, Words, data_uri, figure_for, first_frame,
    ground_of, prompt_of, run_layers, sha_of, still_words,
};
use crate::moves::driver::{self, Driver, Ready};
use crate::theme_generate::dollars;
use crate::theme_runway::VideoCall;

/// The move's video as a call sends it.
pub(super) struct Driven {
    pub ready: Ready,
    /// Holds the folder it was made ready in.
    _dir: tempfile::TempDir,
    from: Driver,
    crop: Option<[u32; 4]>,
    /// The crop and where it comes from, in the dry run's words.
    cropped: String,
}

/// The part of the move's video a call `size` pixels wide and high sends
/// (`x, y, w, h` in the video's pixels; None for the whole frame), and
/// that in words: `--move-crop`'s, else the move's performer box grown
/// to the call's shape, else the whole frame.
pub(super) fn crop_of(
    a: &ClipArgs,
    from: &Driver,
    size: [u32; 2],
) -> Result<(Option<[u32; 4]>, String)> {
    let whole = "none, the whole of the move's video";
    let said = a.move_crop.as_deref().map(str::trim);
    Ok(match (said, from.performer_for(size)) {
        (Some("none"), _) => (None, format!("{whole} (--move-crop none)")),
        (Some(c), _) => {
            let n: Vec<u32> = c.split(',').filter_map(|v| v.trim().parse().ok()).collect();
            let Ok([x, y, w, h]) = <[u32; 4]>::try_from(n) else {
                bail!("--move-crop {c}: X,Y,W,H in the move's pixels, or none");
            };
            (
                Some([x, y, w, h]),
                format!("{x},{y},{w},{h} of the move's video (--move-crop)"),
            )
        }
        (None, Some([x, y, w, h])) => (
            Some([x, y, w, h]),
            format!(
                "the move's performer box {x},{y},{w},{h} (--move-crop to change, --move-crop none for the whole frame)"
            ),
        ),
        (None, None) => (
            None,
            format!(
                "{whole}: the move has no performer box, {} (--move-crop X,Y,W,H for its performer alone)",
                if from.steady {
                    format!("gp move measure {} looks for one", from.name)
                } else {
                    "its camera moves".to_owned()
                }
            ),
        ),
    })
}

/// The clip's own sentences of a call a move drives. `features` is what
/// stays of the character and `backdrop` what is behind him.
fn fixed_words(features: &str, backdrop: &str) -> String {
    format!(
        "Replace the performer in the video with the character from the reference image. The character keeps its own body, proportions and {features} as in the reference image: it is not a person in a costume. It performs the same movements with the same timing. Replace the setting with {backdrop}. No text, and no other people or objects. Locked camera: no pan, zoom, shake or cut. The whole figure stays inside the frame, its feet in view on the floor."
    )
}

/// Works the call out: from `--move`, or from a kept recipe (`again`),
/// which is sent as it was.
pub(super) fn sending(a: &ClipArgs, p: &Plan, paths: &Paths, again: Option<&Paid>) -> Result<Send> {
    let earlier = again;
    let again = again.map(|k| &k.recipe);
    let name = again
        .and_then(|r| r.driven_by.as_ref())
        .map(|d| d.name.as_str())
        .or(a.driver.as_deref())
        .ok_or_else(|| anyhow!("--move: name the move"))?;
    let from = driver::find(paths, name)?;
    if let Some(was) = again.and_then(|r| r.driven_by.as_ref())
        && was.sha256 != from.sha256
    {
        bail!(
            "the move {name}'s video is not the one the clip was made from ({} then, {} now), so its recipe can't be sent unchanged: make a new clip with --move",
            pose::sha12(&was.sha256),
            pose::sha12(&from.sha256)
        );
    }
    if again.is_none() && a.seed.is_some() {
        bail!("--seed: a call a move drives takes none");
    }
    let (model, ratio, looped) = match again {
        // A kept recipe goes to another model when one is named.
        Some(r) => (
            a.model.as_deref().unwrap_or(&r.model),
            Some(r.ratio.as_str()),
            r.looped,
        ),
        None => (
            a.model.as_deref().unwrap_or("kling_4"),
            a.ratio.as_deref(),
            a.looped,
        ),
    };
    // The model's lengths and the frame's size, whatever the prompt.
    let sized = VideoCall::driven(model, ratio, None, String::new(), 0.0)?;
    let seconds = from.span(
        again.map(|r| r.seconds).or(a.seconds),
        sized.model.seconds.0,
        sized.model.seconds.1,
    )?;
    // The driver is sent no larger than 720p, whatever the video asked for.
    let (w, h) = sized.size();
    let size = if w.min(h) > 940 {
        [w * 2 / 3, h * 2 / 3]
    } else {
        [w, h]
    };
    let (crop, cropped) = match again {
        Some(r) => (
            r.move_crop,
            match r.move_crop {
                Some(c) => format!(
                    "{} of the move's video, as the kept recipe has it",
                    c.map(|n| n.to_string()).join(",")
                ),
                None => "none, the whole of the move's video, as the kept recipe has it".to_owned(),
            },
        ),
        None => crop_of(a, &from, size)?,
    };
    let dir = tempfile::tempdir()?;
    let ready = from.ready(crop, size, seconds, &dir.path().join("driver.mp4"))?;
    let backdrop = match again {
        Some(r) => r.backdrop.clone(),
        None => a
            .backdrop
            .as_deref()
            .map(|b| b.trim().trim_end_matches('.').to_owned()),
    };
    if backdrop.as_deref() == Some("") {
        bail!("--backdrop: say what is behind the character");
    }
    if let Some(r) = again {
        p.still.held(r, "--move")?;
    }
    let l = run_layers(p);
    let figure = figure_for(p, again)?;
    let ground = ground_of(
        p,
        &figure,
        l.as_ref(),
        again.map(|r| r.ground.as_str()).or(a.ground.as_deref()),
        again.is_some(),
    )?;
    let png = first_frame(&figure, &sized, ground.rgb).png();
    let words = a.words.as_deref().unwrap_or_default();
    let behind = backdrop.clone().unwrap_or_else(|| {
        format!(
            "one flat, even {} (#{:02X}{:02X}{:02X}) in every frame, the floor the same colour, with no shadow, gradient or light",
            ground.name, ground.rgb[0], ground.rgb[1], ground.rgb[2]
        )
    });
    let w = match again {
        Some(r) => Words {
            prompt: r.prompt.clone(),
            layers: r.layers.clone(),
            own: r.own.clone(),
            went: "as the kept recipe has them".to_owned(),
        },
        None => prompt_of(p, l.as_ref(), words, &ground, &|f| fixed_words(f, &behind)),
    };
    // A light of the ground's own colour is cut away with the ground.
    if again.is_none()
        && let Some(why) = layers::ground_light_problem(&w.prompt, ground.name)
    {
        bail!("{}: {why}", p.cell);
    }
    let call = VideoCall::driven(model, ratio, Some(seconds), w.prompt.clone(), ready.seconds)?;
    let recipe = Recipe {
        model: call.model.id.to_owned(),
        prompt: call.prompt.clone(),
        seed: None,
        ground: ground.name.to_owned(),
        seconds: call.seconds,
        ratio: call.ratio.to_owned(),
        looped,
        still: p.still.as_sent(again),
        still_drawn: Some(p.still.drawn.clone()),
        first_frame_sha256: sha_of(&png),
        words: again.map_or_else(|| words.trim().to_owned(), |r| r.words.clone()),
        layers: w.layers,
        own: w.own,
        driven_by: Some(DrivenBy {
            name: from.name.clone(),
            sha256: from.sha256.clone(),
        }),
        move_crop: crop,
        backdrop,
        remade_from: earlier
            .filter(|k| k.recipe.model != call.model.id)
            .map(|k| Remade {
                model: k.recipe.model.clone(),
                task: k.task.clone(),
            })
            .or_else(|| again.and_then(|r| r.remade_from.clone())),
    };
    if let Some(r) = again
        && r.first_frame_sha256 != recipe.first_frame_sha256
    {
        bail!(
            "the reference the call would send is not the one the clip's call sent (gp fits the still another way now), so its recipe can't be sent unchanged: make a new clip with --move"
        );
    }
    let video = format!(
        "data:video/mp4;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(fs::read(&ready.file)?)
    );
    Ok(Send {
        body: call.driven_body(&video, &data_uri(&png)),
        call,
        png,
        ground,
        recipe,
        went: w.went,
        driven: Some(Driven {
            ready,
            _dir: dir,
            from,
            crop,
            cropped,
        }),
    })
}

/// The call's plan in words and as JSON: what the dry run prints and the
/// person says yes to, the whole recipe.
pub(super) fn call_words(p: &Plan, s: &Send, d: &Driven, again: bool) -> (String, Value) {
    let (c, r) = (&s.call, &s.recipe);
    let (w, h) = c.size();
    let still = still_words(p, r);
    let crop = &d.cropped;
    let behind = match &r.backdrop {
        Some(b) => format!("{b}; the clip's frames are kept whole, with nothing cut away"),
        None => format!("flat {}, cut away by its hue", s.ground.name),
    };
    let mb = d.ready.bytes as f64 / 1e6;
    let mut text = format!(
        "{}: a video of {}, one Runway video-to-video call a move drives{}\n  model: {}\n  length: {} seconds\n  size: {w} by {h}\n  seed: none ({} takes none, so a remake is a new take)\n  move: {}, sha256 {}, {} by {}, {} s\n  crop: {crop}\n  driver: {:.1} s, {} by {}, {mb:.1} MB, no sound\n  reference: {still}, sha256 {}), on flat {}\n  ground: {}\n",
        p.cell,
        p.raw.name,
        match (&r.remade_from, again) {
            (Some(m), true) if m.model != c.model.id => format!(
                ", the clip's kept recipe sent again on {} in place of {}, unchanged but for the model",
                c.model.id, m.model
            ),
            (_, true) => ", the clip's kept recipe sent again unchanged".to_owned(),
            _ => String::new(),
        },
        c.model.id,
        c.seconds,
        c.model.id,
        d.from.name,
        pose::sha12(&d.from.sha256),
        d.from.size[0],
        d.from.size[1],
        d.from.seconds,
        d.ready.seconds,
        d.ready.size[0],
        d.ready.size[1],
        pose::sha12(&r.still.sha256),
        s.ground.name,
        s.ground.said[0],
    );
    for l in &s.ground.said[1..] {
        let _ = writeln!(text, "    {l}");
    }
    let each = c
        .model
        .ratios
        .iter()
        .find(|(x, _)| *x == c.ratio)
        .map_or(0.0, |(_, t)| f64::from(*t) / 10.0);
    let _ = write!(
        text,
        "  backdrop: {behind}\n  layers: {}\n  cost: {} credits ({}): {each} a second of the video, and again of the longer of it and the driver\n  prompt: {}\n",
        s.went,
        c.credits,
        dollars(c.credits),
        c.prompt,
    );
    // A draft's final: the same recipe on the dearer model.
    let last = (c.model.id == "kling_4_flash")
        .then(|| {
            VideoCall::driven(
                "kling_4",
                Some(c.ratio),
                Some(c.seconds),
                String::new(),
                d.ready.seconds,
            )
            .ok()
        })
        .flatten()
        .map(|k| k.credits);
    if let Some(n) = last {
        let _ = writeln!(
            text,
            "  final: once this draft is made, --redo --model kling_4 sends the same recipe on kling_4 for {n} credits ({})",
            dollars(n)
        );
    }
    let notice = d.from.trial();
    if let Some(n) = &notice {
        let _ = writeln!(text, "{n}");
    }
    let v = json!({
        "cell": p.cell, "clip": p.name, "model": c.model.id, "seconds": c.seconds,
        "size": [w, h], "ratio": c.ratio, "credits": c.credits, "cost": dollars(c.credits),
        "prompt": c.prompt, "still": p.still.name, "still_approved": p.still.approved.is_some(),
        "seed": c.seed, "loop": r.looped, "ground": s.ground.name,
        "ground_free": s.ground.free, "grounds": s.ground.fits, "ground_said": s.ground.said,
        "layers": s.went, "again": again, "recipe": r,
        "move": {"name": d.from.name, "sha256": d.from.sha256, "seconds": d.from.seconds,
            "size": d.from.size, "crop": d.crop, "crop_said": d.cropped},
        "driver": {"seconds": d.ready.seconds, "size": d.ready.size, "bytes": d.ready.bytes},
        "backdrop": r.backdrop, "whole": r.backdrop.is_some(), "notice": notice,
        "final_credits": last,
    });
    (text, v)
}
