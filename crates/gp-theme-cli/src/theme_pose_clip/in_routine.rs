//! A routine drawn with one actor as itself (GitHub issues 440 and 444;
//! docs/moves.md, "A routine"): the actor's clips in its figure's place,
//! and which of the routine's moves it has no clip for.
//!
//! A clip stands for a routine's move when the move that drove it is
//! that move, or was drawn from the same phrase in another build
//! ([`crate::moves::routine::Laid::stands_for`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow};
use gp_evidence::Paths;
use gp_mcp::pose;
use gp_theme::pix::Rgba;
use serde_json::{Value, json};

use crate::moves::routine::{self, Clip, Laid, StandIn};

/// A watch's choices.
pub(super) struct Watch<'a> {
    pub file: &'a Path,
    pub out: Option<&'a Path>,
    pub who: usize,
    pub tall: f64,
    pub from: Option<f64>,
    pub seconds: Option<f64>,
}

/// The clip `name` of the theme at `dir` as a routine draws it, with the
/// move that drove it. None when no cut of it is kept with its move,
/// crop and figure.
fn clip_of(dir: &Path, runs: &[PathBuf], name: &str) -> Result<Option<(String, Clip)>> {
    let cell = format!("clip-{name}");
    let Some(kept) = (runs.iter()).find_map(|r| pose::candidates(r, &cell).into_iter().next_back())
    else {
        return Ok(None);
    };
    let nums = |k: &str| -> Option<Vec<f64>> {
        (kept.settings.get(k)?.split(','))
            .map(|v| v.trim().parse().ok())
            .collect()
    };
    let (Some(driver), Some(crop), Some(foot), Some(fit)) = (
        kept.settings.get("move"),
        nums("crop").filter(|c| c.len() == 4 && c[2] > c[0] && c[3] > c[1]),
        nums("foot").filter(|f| f.len() == 2),
        nums("figure_fit").filter(|f| !f.is_empty()),
    ) else {
        return Ok(None);
    };
    let mut pictures: Vec<PathBuf> = std::fs::read_dir(dir.join("art/clips").join(name))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    // By their number: 100 comes after 99, not after 10.
    pictures.sort_by_key(|f| {
        let stem = f.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
        (stem.parse::<u32>().unwrap_or(u32::MAX), stem.to_owned())
    });
    let Some(first) = pictures.first() else {
        return Ok(None);
    };
    let (w, h) = Rgba::size_of(first).map_err(|e| anyhow!("{}: {e}", first.display()))?;
    // The picture is the crop of the video: its pixels to the video's.
    let (by_x, by_y) = (
        f64::from(w) / (crop[2] - crop[0]),
        f64::from(h) / (crop[3] - crop[1]),
    );
    Ok(Some((
        driver.clone(),
        Clip {
            pictures,
            foot: [(foot[0] - crop[0]) * by_x, (foot[1] - crop[1]) * by_y],
            tall: fit[0] * by_y,
        },
    )))
}

/// The routine `l`'s moves the actor's `names` clips stand for: each
/// move's clip and its name, and the move that drove every clip kept
/// with one.
#[allow(clippy::type_complexity)]
fn held(
    dir: &Path,
    runs: &[PathBuf],
    names: &[String],
    l: &Laid,
    root: &Path,
) -> Result<(
    BTreeMap<String, Clip>,
    BTreeMap<String, String>,
    Vec<String>,
)> {
    let (mut clips, mut by, mut drivers) = (BTreeMap::new(), BTreeMap::new(), Vec::new());
    for name in names {
        let Some((driver, clip)) = clip_of(dir, runs, name)? else {
            continue;
        };
        if let Some(stands) = l.stands_for(root, &driver)? {
            by.insert(stands.clone(), name.clone());
            clips.insert(stands, clip);
        }
        drivers.push(driver);
    }
    Ok((clips, by, drivers))
}

/// What an actor lacks of a routine (GitHub issue 444).
pub(super) struct Lacks {
    /// The library's folder.
    pub root: PathBuf,
    pub laid: Laid,
    /// Each move he has no clip for, with its name in the library.
    pub moves: Vec<(String, String)>,
    /// The moves that drove his clips.
    pub drivers: Vec<String>,
}

/// The moves of the routine of `file` the actor's `names` clips stand
/// for none of.
pub(super) fn lacks(
    paths: &Paths,
    dir: &Path,
    runs: &[PathBuf],
    names: &[String],
    file: &Path,
) -> Result<Lacks> {
    let root = routine::library(paths)?;
    let laid = routine::read(file, &root)?;
    let (clips, _, drivers) = held(dir, runs, names, &laid, &root)?;
    // A turn's move is found by the routine's prefix, and the move the
    // actors come in on by its own name.
    let enter = laid.routine.enter.as_ref().map(|e| e.name.as_str());
    let moves = (laid.moves.keys())
        .filter(|m| !clips.contains_key(*m))
        .map(|m| {
            let lib = if enter == Some(m.as_str()) {
                m.clone()
            } else {
                format!("{}{m}", laid.routine.prefix)
            };
            (m.clone(), lib)
        })
        .collect();
    Ok(Lacks {
        root,
        laid,
        moves,
        drivers,
    })
}

/// The routine of `w.file` with the actor's `names` clips in the place of
/// actor `w.who`'s figure, as a video when `w.out` is said.
pub(super) fn watch(
    paths: &Paths,
    dir: &Path,
    runs: &[PathBuf],
    actor: &str,
    names: &[String],
    w: &Watch,
) -> Result<(Value, String)> {
    let root = routine::library(paths)?;
    let l = routine::read(w.file, &root)?;
    let (clips, by, _) = held(dir, runs, names, &l, &root)?;
    let missing: Vec<&String> = l.moves.keys().filter(|m| !clips.contains_key(*m)).collect();
    let mut said = format!(
        "{actor} has a clip for {} of the routine's {} moves.\n",
        clips.len(),
        l.moves.len()
    );
    for (m, c) in &by {
        said.push_str(&format!("  {m}: {c}\n"));
    }
    if !missing.is_empty() {
        said.push_str(&format!(
            "no clip for: {}\n",
            missing
                .iter()
                .map(|m| m.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let mut data = json!({ "actor": actor, "clips": by, "missing": missing });
    if let Some(out) = w.out {
        let stand = StandIn {
            who: w.who,
            tall: w.tall,
            clips,
        };
        let [a, b] = routine::watch(&l, w.from, w.seconds, out, Some(&stand))?;
        data["video"] = json!(out);
        said.push_str(&format!(
            "Wrote {}: {a:.2} s to {b:.2} s of the song, {actor} as actor {} of {}.\n",
            out.display(),
            w.who + 1,
            l.routine.place.len()
        ));
    }
    Ok((data, said))
}
