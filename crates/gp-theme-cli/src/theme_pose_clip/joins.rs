//! How a character's clips join, said before they are played one after
//! another (GitHub issue 435).
//!
//! A character that changes clip standing in one place jumps where one
//! clip's last picture is not the next one's first. The jump is measured
//! on the figure's outline, each picture laid with its foot on one
//! point: the share of the two outlines that is in one and not the
//! other. It is said in times the fastest step either clip takes between
//! two of its own pictures, so a fast move is not held to a slow one's.

use std::path::Path;

use anyhow::{Result, anyhow, bail};
use gp_mcp::pose;
use gp_theme::pix::Rgba;
use serde_json::json;

/// The grid outlines are compared on, and the foot's point on it.
const GRID: usize = 192;
const FOOT: [f64; 2] = [96.0, 176.0];
/// Picture pixels to one grid cell.
const CELL: f64 = 6.0;
/// The alpha a pixel of the figure has at least.
const SOLID: u8 = 40;
/// A join this many times the clips' fastest step stands out.
pub const OVER: f64 = 2.0;

/// One picture's outline on the grid, its foot on [`FOOT`].
fn outline(p: &Rgba, foot: [f64; 2]) -> Vec<bool> {
    let mut out = vec![false; GRID * GRID];
    for (k, cell) in out.iter_mut().enumerate() {
        let (gx, gy) = ((k % GRID) as f64, (k / GRID) as f64);
        let x = foot[0] + (gx + 0.5 - FOOT[0]) * CELL;
        let y = foot[1] + (gy + 0.5 - FOOT[1]) * CELL;
        if x >= 0.0 && y >= 0.0 && (x as u32) < p.width && (y as u32) < p.height {
            *cell = p.get(x as u32, y as u32)[3] >= SOLID;
        }
    }
    out
}

/// The share of two outlines that is in one and not the other.
pub(crate) fn apart(a: &[bool], b: &[bool]) -> f64 {
    let (mut both, mut any) = (0u32, 0u32);
    for (a, b) in a.iter().zip(b) {
        both += u32::from(*a && *b);
        any += u32::from(*a || *b);
    }
    if any == 0 {
        0.0
    } else {
        1.0 - f64::from(both) / f64::from(any)
    }
}

/// A clip as its joins see it.
pub(crate) struct Ends {
    pub name: String,
    pub first: Vec<bool>,
    pub last: Vec<bool>,
    /// The step 19 in 20 of its own are under.
    pub fast: f64,
    pub pictures: usize,
}

/// The clip `name` of the theme at `dir`: its pictures' outlines, each
/// with its foot where the clip's newest cut put it.
pub(crate) fn ends(dir: &Path, runs: &[std::path::PathBuf], name: &str) -> Result<Ends> {
    let cell = format!("clip-{name}");
    let kept = (runs.iter())
        .find_map(|r| pose::candidates(r, &cell).into_iter().next_back())
        .ok_or_else(|| anyhow!("{name}: no cut of it is kept, so its foot is not known"))?;
    let nums = |k: &str| -> Option<Vec<f64>> {
        (kept.settings.get(k)?.split(','))
            .map(|v| v.trim().parse().ok())
            .collect()
    };
    let (Some(crop), Some(foot)) = (nums("crop"), nums("foot")) else {
        bail!("{name}: its cut keeps no crop and foot");
    };
    if crop.len() != 4 || foot.len() != 2 || crop[2] <= crop[0] || crop[3] <= crop[1] {
        bail!("{name}: its cut's crop and foot can't be read");
    }
    let mut files: Vec<_> = std::fs::read_dir(dir.join("art/clips").join(name))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "png"))
        .collect();
    // By their number: 100 comes after 99, not after 10.
    files.sort_by_key(|f| {
        let stem = f.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
        (stem.parse::<u32>().unwrap_or(u32::MAX), stem.to_owned())
    });
    let mut all = Vec::with_capacity(files.len());
    for f in &files {
        let p = Rgba::load(f).map_err(|x| anyhow!("{}: {x}", f.display()))?;
        // The foot in the picture's own pixels: the picture is the crop.
        let at = [
            (foot[0] - crop[0]) / (crop[2] - crop[0]) * f64::from(p.width),
            (foot[1] - crop[1]) / (crop[3] - crop[1]) * f64::from(p.height),
        ];
        all.push(outline(&p, at));
    }
    if all.len() < 2 {
        bail!("{name}: it has {} picture(s)", all.len());
    }
    let mut steps: Vec<f64> = all.windows(2).map(|w| apart(&w[0], &w[1])).collect();
    steps.sort_by(f64::total_cmp);
    Ok(Ends {
        name: name.to_owned(),
        fast: steps[(steps.len() * 19 / 20).min(steps.len() - 1)],
        pictures: all.len(),
        last: all.pop().unwrap_or_default(),
        first: all.swap_remove(0),
    })
}

/// A join: from one clip's last picture to another's first (or its own).
pub(crate) struct Join {
    pub from: String,
    pub to: String,
    /// The share of the outlines that changes, and that in times the
    /// two clips' fastest step.
    pub change: f64,
    pub times: f64,
}

/// Every join of `clips`, each clip's own seam first, the largest first.
pub(crate) fn joins(clips: &[Ends]) -> Vec<Join> {
    let mut out = Vec::new();
    for a in clips {
        for b in clips {
            let change = apart(&a.last, &b.first);
            out.push(Join {
                from: a.name.clone(),
                to: b.name.clone(),
                change,
                times: change / a.fast.max(b.fast).max(1e-6),
            });
        }
    }
    out.sort_by(|a, b| b.times.total_cmp(&a.times));
    out
}

/// The report: a line a clip with its own seam and its worst join, then
/// how many joins stand out.
pub(crate) fn said(
    who: &str,
    clips: &[Ends],
    all: &[Join],
    over: f64,
) -> (serde_json::Value, String) {
    let pc = |v: f64| format!("{:.0}%", v * 100.0);
    let mut text = format!(
        "{who}: {} clips, {} joins. A join is the change of his outline from one clip's last picture to another's first, in times the faster clip's fastest step.\n",
        clips.len(),
        all.len() - clips.len()
    );
    for c in clips {
        let own = all.iter().find(|j| j.from == c.name && j.to == c.name);
        let worst = all.iter().find(|j| j.from == c.name && j.to != c.name);
        text.push_str(&format!(
            "  {}: {} pictures, fastest step {}; round again {}{}\n",
            c.name,
            c.pictures,
            pc(c.fast),
            own.map_or(String::new(), |j| format!(
                "{} ({:.1} times)",
                pc(j.change),
                j.times
            )),
            worst.map_or(String::new(), |j| format!(
                "; worst into {}: {} ({:.1} times)",
                j.to,
                pc(j.change),
                j.times
            )),
        ));
    }
    let between: Vec<&Join> = all.iter().filter(|j| j.from != j.to).collect();
    let out: Vec<&&Join> = between.iter().filter(|j| j.times >= over).collect();
    text.push_str(&format!(
        "{} of {} joins between two clips are {over} times the fastest step or more, and will be seen to jump with him standing in one place{}\n",
        out.len(),
        between.len(),
        if out.is_empty() { "" } else { ": change clip while he moves, or between pictures that agree" }
    ));
    let rows: Vec<_> = (all.iter())
        .map(|j| json!({"from": j.from, "to": j.to, "change": j.change, "times": j.times}))
        .collect();
    (
        json!({"actor": who, "clips": clips.iter().map(|c| json!({"name": c.name,
            "pictures": c.pictures, "fastest_step": c.fast})).collect::<Vec<_>>(),
            "joins": rows, "over": over, "stand_out": out.len()}),
        text,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two clips that end and start in the same outline join at nothing;
    /// one that starts shifted joins at many times its step.
    #[test]
    fn a_join_is_the_outlines_change_in_times_the_fastest_step() {
        let bar = |x: usize| -> Vec<bool> {
            (0..GRID * GRID)
                .map(|k| (x..x + 20).contains(&(k % GRID)) && (40..160).contains(&(k / GRID)))
                .collect()
        };
        let clip = |name: &str, first: usize, last: usize| Ends {
            name: name.to_owned(),
            first: bar(first),
            last: bar(last),
            fast: 0.05,
            pictures: 2,
        };
        let all = joins(&[clip("a", 60, 60), clip("b", 60, 60), clip("c", 80, 80)]);
        let of = |f: &str, t: &str| all.iter().find(|j| j.from == f && j.to == t).unwrap().times;
        assert_eq!(of("a", "b"), 0.0);
        assert!(of("a", "c") >= 19.0, "{}", of("a", "c"));
        assert_eq!(all[0].times, of("a", "c").max(of("c", "a")));
    }
}
