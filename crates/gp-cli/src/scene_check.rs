//! `gp scene check`: a model's scene held to a clip of the original
//! (docs/scripted-scenes.md, "Checking a scene"). Each step cites the
//! instruction it models by its `pc`; the original's side is the frame
//! that instruction first ran on in the clip's window, after the step
//! before it, and the model's side the frame the scene player first ran
//! the step on, the scene played alone ([`gp_sim::scenes::timeline`]).
//! Both count from the scene's first step. A wait a frame long or short
//! shows as the step after it moving by a frame, before any picture
//! differs. It writes nothing.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use clap::Args;
use gp_evidence::Paths;
use serde_json::{Value as Json, json};

use crate::Outcome;
use crate::scene_find::{Trace, hex};

#[derive(Args, Debug)]
pub struct CheckArgs {
    /// The ROM: an arcade romset (a MAME zip) or an iNES image.
    pub rom: PathBuf,
    /// The clip set (clips.toml, or a game's corpus.toml) holding the clip.
    #[arg(long = "clips", visible_alias = "clip", value_name = "SET")]
    pub clips: Vec<PathBuf>,
    /// The clip, by its ID.
    #[arg(long, value_name = "ID")]
    pub only: String,
    /// The frames the scene runs in, numbered from power-on: `A..B`
    /// without B, `A..=B` with it.
    #[arg(long, value_name = "A..B")]
    pub frames: String,
    /// The scene, by its name in the model.
    #[arg(long)]
    pub scene: String,
    /// The model (default: model.toml beside the clip set).
    #[arg(long)]
    pub model: Option<PathBuf>,
    /// The lifted assets folder the model reads (default: lifted from the
    /// ROM by the game's asset map into a folder of its own, removed
    /// after).
    #[arg(long)]
    pub assets: Option<PathBuf>,
}

/// One step held to the original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub pc: u16,
    pub kind: &'static str,
    /// The frame from the scene's first in the original and in the model.
    pub original: Option<u64>,
    pub model: Option<u64>,
}

impl Row {
    fn agrees(&self) -> bool {
        self.original == self.model
    }
}

/// The frame each step's `pc` first ran on in the trace's window, after
/// the step before it ran (later in the same frame, or in a later one),
/// counted from the first step's frame. A step whose `pc` didn't run is
/// None, as is every step after it.
pub(crate) fn original_frames(t: &Trace, pcs: &[u16]) -> Vec<Option<u64>> {
    let start = usize::try_from(t.window.saturating_sub(t.first)).unwrap_or(usize::MAX);
    let mut out = Vec::new();
    // Where the search goes on from: a frame and a place in it.
    let mut at = (start, 0usize);
    let mut origin = None;
    for pc in pcs {
        let found = t
            .frames
            .iter()
            .enumerate()
            .skip(at.0)
            .find_map(|(f, runs)| {
                let from = if f == at.0 { at.1 } else { 0 };
                runs.iter()
                    .skip(from)
                    .position(|r| r.pc == *pc)
                    .map(|i| (f, from + i))
            });
        let Some((f, i)) = found else {
            out.resize(pcs.len(), None);
            return out;
        };
        at = (f, i + 1);
        let f = f as u64;
        let o = *origin.get_or_insert(f);
        out.push(Some(f - o));
    }
    out
}

/// The rows of a scene's steps, the original's frames beside the model's.
pub(crate) fn rows(
    steps: &[(u16, &'static str)],
    original: &[Option<u64>],
    model: &[Option<u32>],
) -> Vec<Row> {
    steps
        .iter()
        .enumerate()
        .map(|(i, (pc, kind))| Row {
            pc: *pc,
            kind,
            original: original.get(i).copied().flatten(),
            model: model.get(i).copied().flatten().map(u64::from),
        })
        .collect()
}

fn frame(f: Option<u64>) -> String {
    f.map_or("-".into(), |f| f.to_string())
}

/// The report: every row, and the first step that disagrees named by its
/// `pc`, or none.
pub(crate) fn report(scene: &str, clip: &str, frames: &str, rows: &[Row]) -> Outcome {
    let first = rows.iter().find(|r| !r.agrees());
    let mut text = format!("gp scene check: {scene} against {clip} over frames {frames}\n\n");
    let _ = writeln!(
        text,
        "{:<8} {:<5} {:>9} {:>6}",
        "pc", "step", "original", "model"
    );
    for r in rows {
        let _ = writeln!(
            text,
            "{:<8} {:<5} {:>9} {:>6}{}",
            hex(r.pc),
            r.kind,
            frame(r.original),
            frame(r.model),
            if r.agrees() { "" } else { "  differs" }
        );
    }
    let json_rows: Vec<Json> = rows
        .iter()
        .map(|r| {
            json!({
                "pc": hex(r.pc),
                "kind": r.kind,
                "original": r.original,
                "model": r.model,
                "agrees": r.agrees(),
            })
        })
        .collect();
    let mut doc = json!({
        "scene": scene,
        "clip": clip,
        "frames": frames,
        "steps": json_rows,
        "ok": first.is_none(),
    });
    match first {
        None => {
            text.push_str("\nEvery step runs on the original's frame.");
            Outcome::ok(doc, text)
        }
        Some(r) => {
            let _ = write!(
                text,
                "\nThe step at {} runs on frame {} in the original and {} in the model: the step before it (a wait's length, or a step missing) is where to look.",
                hex(r.pc),
                frame(r.original),
                frame(r.model)
            );
            doc["first_off"] = json!({
                "pc": hex(r.pc),
                "original": r.original,
                "model": r.model,
            });
            Outcome {
                json: doc,
                text,
                exit: 1,
            }
        }
    }
}

fn address(at: &str, a: &str) -> Result<u16> {
    a.strip_prefix('$')
        .and_then(|h| u16::from_str_radix(h, 16).ok())
        .with_context(|| format!("{at}: `{a}` isn't an address"))
}

pub(crate) fn check_cmd(a: &CheckArgs, paths: &Paths) -> Result<Outcome> {
    let rom = std::fs::read(&a.rom).with_context(|| format!("reading {}", a.rom.display()))?;
    if a.clips.is_empty() {
        bail!("give --clips SET, the clip set holding the clip");
    }
    let game: &Path = a.clips[0].parent().unwrap_or(Path::new("."));
    let model_path = a.model.clone().unwrap_or_else(|| game.join("model.toml"));
    let text = std::fs::read_to_string(&model_path)
        .with_context(|| format!("reading {} (give --model)", model_path.display()))?;
    let model = gp_model::Model::parse(&text).map_err(|e| anyhow::anyhow!("{e}"))?;
    let Some((index, scene)) = model
        .scenes
        .iter()
        .enumerate()
        .find(|(_, (n, _))| **n == a.scene)
        .map(|(i, (_, s))| (i, s))
    else {
        bail!(
            "{} has no scene `{}`; its scenes: {}",
            model_path.display(),
            a.scene,
            model.scenes.keys().cloned().collect::<Vec<_>>().join(", ")
        );
    };
    let steps: Vec<(u16, &'static str)> = scene
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let kind = if s.wait.is_some() { "wait" } else { "set" };
            Ok((
                address(&format!("scenes.{}.steps[{i}].pc", a.scene), &s.pc)?,
                kind,
            ))
        })
        .collect::<Result<_>>()?;

    let clips = crate::reach::clip_inputs(&a.clips, paths)?;
    let clip = crate::code::select(clips, std::slice::from_ref(&a.only))?
        .into_iter()
        .next()
        .with_context(|| format!("no clip {}", a.only))?;
    let w = crate::code::parse_window(&a.frames)?;
    let last = w.last.min(clip.inputs.len() as u64);
    if w.first < 1 || w.first > last {
        bail!(
            "--frames {}: the window holds no frame of the clip",
            a.frames
        );
    }
    let trace = crate::scene_find::trace_of(&rom, &clip.inputs, (w.first, last), 0)?;
    let pcs: Vec<u16> = steps.iter().map(|s| s.0).collect();
    let original = original_frames(&trace, &pcs);

    let tmp;
    let assets = match &a.assets {
        Some(d) => d.clone(),
        None => {
            tmp = tempfile::tempdir()?;
            let out = tmp.path().join("lifted");
            crate::corpus_score::lift_into(game, &rom, &out)?;
            out
        }
    };
    let lifted = gp_interp::Lifted::read_dir(&assets, &model).map_err(anyhow::Error::msg)?;
    let spec = gp_interp::compile::compile(&model, &lifted).map_err(anyhow::Error::msg)?;
    let mut world = gp_sim::World::power_on(&spec);
    // As long as the original's window, and a second more.
    let limit = u32::try_from(last - w.first + 61).unwrap_or(u32::MAX);
    let model_frames = gp_sim::scenes::timeline(&spec, &mut world, index, limit);
    let frames = format!("{}..={last}", w.first);
    Ok(report(
        &a.scene,
        &clip.id,
        &frames,
        &rows(&steps, &original, &model_frames),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene_find::{Op, Run};

    fn at(pc: u16) -> Run {
        Run {
            pc,
            op: Op::Branch(true),
        }
    }

    /// A made-up original: the scene's first write at $C40C on the
    /// window's first frame, its wait's branch at $C452 from that frame
    /// on, the next write at $C440 four frames later.
    fn trace() -> Trace {
        let mut frames = vec![vec![at(0x0100)]; 2];
        frames.push(vec![at(0xC40C), at(0xC452)]);
        for _ in 0..3 {
            frames.push(vec![at(0xC452)]);
        }
        frames.push(vec![at(0xC440)]);
        Trace {
            first: 10,
            window: 12,
            frames,
        }
    }

    const STEPS: [(u16, &str); 3] = [(0xC40C, "set"), (0xC452, "wait"), (0xC440, "set")];

    #[test]
    fn scene_check_names_the_step_after_a_wait_a_frame_short() {
        let original = original_frames(&trace(), &[0xC40C, 0xC452, 0xC440]);
        assert_eq!(original, vec![Some(0), Some(0), Some(4)]);
        // The right scene: every step on the original's frame.
        let right = rows(&STEPS, &original, &[Some(0), Some(0), Some(4)]);
        let out = report("demo", "title.003", "12..=16", &right);
        assert_eq!(out.exit, 0, "{}", out.text);
        assert_eq!(out.json["ok"], true);
        // A wait a frame short moves the step after it a frame early.
        let short = rows(&STEPS, &original, &[Some(0), Some(0), Some(3)]);
        let out = report("demo", "title.003", "12..=16", &short);
        assert_eq!(out.exit, 1);
        assert_eq!(out.json["first_off"]["pc"], "$C440");
        assert_eq!(out.json["first_off"]["original"], 4);
        assert_eq!(out.json["first_off"]["model"], 3);
    }

    #[test]
    fn a_step_whose_pc_never_ran_is_none_with_every_step_after() {
        let original = original_frames(&trace(), &[0xC40C, 0xC999, 0xC440]);
        assert_eq!(original, vec![Some(0), None, None]);
    }
}
