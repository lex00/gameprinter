//! Moves against a song (docs/moves.md, "Against a song"): the song's
//! beats, found from its sound and anchored by the person's taps (GitHub
//! issue 421), a page to tap on, and several moves shown side by side
//! over a stretch of the song with each beat marked (issue 422).

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use gp_theme::pix::Rgba;
use serde::{Deserialize, Serialize};

use super::{ffmpeg, letters, measure, sha_of};

pub(crate) const FORMAT: &str = "gp-beats 1";
/// The side of a move's cell in a watch sheet, in pixels.
const CELL: u32 = 360;
/// How long a beat's mark shows, in seconds.
const MARK: f64 = 0.1;
/// The page a person taps a song's beats on.
const PAGE: &str = include_str!("tap.html");

/// A song's beats, a file a game keeps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Beats {
    pub format: String,
    /// The song's file as given, and its sha256.
    pub song: String,
    pub sha256: String,
    /// Beats a minute, over the whole song.
    pub bpm: f64,
    /// How many taps anchored the grid, and how late a tap is taken to
    /// be, in seconds.
    pub taps: usize,
    pub late: f64,
    /// Each beat's time, in seconds.
    pub beats: Vec<f64>,
}

impl Beats {
    pub fn read(file: &Path) -> Result<Self> {
        let text =
            fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
        let b: Self = toml::from_str(&text)
            .with_context(|| format!("{} is no beats file", file.display()))?;
        if b.format != FORMAT {
            bail!(
                "{}: format is {:?}, not {FORMAT:?}",
                file.display(),
                b.format
            );
        }
        Ok(b)
    }
}

/// The taps of a file: a JSON list of seconds, or `{"taps": [...]}`, as
/// the tap page saves them.
pub(crate) fn taps_of(file: &Path) -> Result<Vec<f64>> {
    let text = fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let v: serde_json::Value = serde_json::from_str(&text)
        .with_context(|| format!("{} is no list of taps", file.display()))?;
    let list = v.get("taps").unwrap_or(&v);
    let mut t: Vec<f64> = (list.as_array())
        .with_context(|| format!("{} is no list of taps", file.display()))?
        .iter()
        .filter_map(serde_json::Value::as_f64)
        .collect();
    t.sort_by(f64::total_cmp);
    if t.len() < 4 {
        bail!(
            "{} has {} taps: four or more anchor a grid",
            file.display(),
            t.len()
        );
    }
    Ok(t)
}

/// A beat grid over `length` seconds. With no taps it is the grid of
/// `period` seconds that lands nearest the most onsets. With taps each
/// tap, `late` seconds earlier, is a beat: the beats among them are read
/// off the line through the taps near, and beyond them the grid steps on
/// at the period the taps kept. A grid from sound alone can sit half a
/// beat off for a stretch; one walked out from taps can't.
pub(crate) fn grid(onsets: &[f64], taps: &[f64], period: f64, late: f64, length: f64) -> Vec<f64> {
    let near = |t: f64, within: f64| {
        (onsets.iter())
            .map(|o| o - t)
            .filter(|d| d.abs() <= within)
            .min_by(|a, b| a.abs().total_cmp(&b.abs()))
    };
    if taps.is_empty() {
        // The phase that lands nearest the most onsets: one on an onset
        // counts whole, one 35 ms off not at all.
        let score = |ph: f64| {
            let mut n = 0.0;
            let mut t = ph;
            while t < length {
                n += near(t, 0.035).map_or(0.0, |d| 1.0 - d.abs() / 0.035);
                t += period;
            }
            n
        };
        let ph = (0..200)
            .map(|i| period * f64::from(i) / 200.0)
            .max_by(|a, b| score(*a).total_cmp(&score(*b)))
            .unwrap_or(0.0);
        return (0..)
            .map(|i| ph + period * f64::from(i))
            .take_while(|t| *t < length)
            .collect();
    }
    // Each tap is a beat: which one, counted from the first.
    let anchors: Vec<f64> = taps.iter().map(|t| t - late).collect();
    let mut index = vec![0.0];
    for w in anchors.windows(2) {
        let last = index[index.len() - 1];
        index.push(last + ((w[1] - w[0]) / period).round().max(1.0));
    }
    // A hand is some 30 ms either way of the beat, so a beat is read off
    // the line through the taps within eight beats of it, not off one tap.
    let line = |at: f64| {
        let mut span = 8.0;
        let near: Vec<usize> = loop {
            let n: Vec<usize> = (0..index.len())
                .filter(|k| (index[*k] - at).abs() <= span)
                .collect();
            if n.len() >= 4 || n.len() == index.len() {
                break n;
            }
            span *= 2.0;
        };
        let n = near.len() as f64;
        let (mx, my) = (
            near.iter().map(|k| index[*k]).sum::<f64>() / n,
            near.iter().map(|k| anchors[*k]).sum::<f64>() / n,
        );
        let sxx: f64 = near.iter().map(|k| (index[*k] - mx).powi(2)).sum();
        let sxy: f64 = (near.iter())
            .map(|k| (index[*k] - mx) * (anchors[*k] - my))
            .sum();
        let slope = if sxx > 0.0 { sxy / sxx } else { period };
        (my + slope * (at - mx), slope)
    };
    let count = index[index.len() - 1] as usize;
    let tapped: Vec<f64> = (0..=count).map(|i| line(i as f64).0).collect();
    // Where the tapped beats sit against the onsets near them: the grid
    // beyond the taps keeps that place, so it doesn't step when they end.
    let mut offs: Vec<f64> = (tapped.iter())
        .filter_map(|t| near(*t, 0.1 * period))
        .collect();
    offs.sort_by(f64::total_cmp);
    let place = offs.get(offs.len() / 2).copied().unwrap_or(0.0);
    // Beyond the taps: step by the period the taps kept there, leaning a
    // little toward an onset near. The period moves slowly and stays
    // within a few hundredths of the taps', so the grid can't slip half a
    // beat onto the sounds between the beats.
    let walk = |from: f64, kept: f64, dir: f64, out: &mut Vec<f64>| {
        let (mut t, mut p) = (from, kept);
        loop {
            let mut next = t + dir * p;
            if let Some(d) = near(next + place, 0.1 * p) {
                next += 0.3 * d;
                p = (0.97 * p + 0.03 * (next - t).abs()).clamp(0.96 * kept, 1.04 * kept);
            }
            if next < 0.0 || next >= length {
                break;
            }
            out.push(next);
            t = next;
        }
    };
    let mut before = Vec::new();
    walk(tapped[0], line(0.0).1, -1.0, &mut before);
    let mut after = Vec::new();
    walk(tapped[count], line(count as f64).1, 1.0, &mut after);
    before.reverse();
    before.extend(tapped);
    before.extend(after);
    (before.iter())
        .filter(|t| (0.0..length).contains(*t))
        .map(|t| (t * 1000.0).round() / 1000.0)
        .collect()
}

/// A song's beats: found from its sound, at `bpm` when one is said, and
/// anchored by `taps` when a file of them is given.
pub(crate) fn beats(
    song: &Path,
    taps: Option<&Path>,
    bpm: Option<f64>,
    late: f64,
) -> Result<Beats> {
    let (found, length) = measure::song(song)?;
    let Some(tempo) = bpm.or(found.tempo) else {
        bail!(
            "{} has no pulse gp can find: say its tempo with --bpm",
            song.display()
        );
    };
    let taps = taps.map(taps_of).transpose()?.unwrap_or_default();
    let beats = grid(&found.onsets, &taps, 60.0 / tempo, late, length);
    if beats.len() < 2 {
        bail!("{} is too short for a beat grid", song.display());
    }
    let span = beats[beats.len() - 1] - beats[0];
    Ok(Beats {
        format: FORMAT.to_owned(),
        song: song.display().to_string(),
        sha256: sha_of(song)?,
        bpm: ((beats.len() - 1) as f64 * 60.0 / span * 100.0).round() / 100.0,
        taps: taps.len(),
        late,
        beats,
    })
}

/// The tap page written into `dir` as `tap.html`, with the song copied
/// beside it.
pub(crate) fn tap_page(song: &Path, dir: &Path) -> Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let name = song
        .file_name()
        .with_context(|| format!("{} is no file", song.display()))?;
    let copy = dir.join(name);
    if copy != song {
        fs::copy(song, &copy).with_context(|| format!("copying {}", song.display()))?;
    }
    let page = dir.join("tap.html");
    fs::write(&page, PAGE.replace("SONG_FILE", &name.to_string_lossy()))?;
    Ok(page)
}

/// A watch sheet's cells across: as near a square as its moves make.
fn across(n: usize) -> usize {
    (1..=4).find(|c| c * c >= n).unwrap_or(4)
}

/// The filter graph of a watch sheet of `n` moves: each scaled into its
/// cell, the cells laid in a grid, the names over them (input `n`), a
/// mark at each of `marks` (seconds from the sheet's start), and the
/// song (input `n + 1`) `lead` seconds late, so the figures lead it.
pub(crate) fn graph(n: usize, marks: &[f64], lead: f64) -> String {
    let cols = across(n);
    let mut g = String::new();
    for i in 0..n {
        g.push_str(&format!(
            "[{i}:v]scale={CELL}:{CELL}:force_original_aspect_ratio=decrease,pad={CELL}:{CELL}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps=30[v{i}];"
        ));
    }
    if n > 1 {
        for i in 0..n {
            g.push_str(&format!("[v{i}]"));
        }
        let layout: Vec<String> = (0..n)
            .map(|i| format!("{}_{}", (i % cols) as u32 * CELL, (i / cols) as u32 * CELL))
            .collect();
        g.push_str(&format!(
            "xstack=inputs={n}:layout={}:fill=black[g];",
            layout.join("|")
        ));
    } else {
        g.push_str("[v0]null[g];");
    }
    let on: Vec<String> = marks
        .iter()
        .map(|t| format!("between(t,{:.3},{:.3})", t, t + MARK))
        .collect();
    g.push_str(&format!(
        "[{n}:v]scale=iw*2:ih*2:flags=neighbor[n];[g][n]overlay=0:0[l];[l]drawbox=x=iw-40:y=ih-40:w=28:h=28:color=red:t=fill:enable='{}'[v];",
        if on.is_empty() { "0".to_owned() } else { on.join("+") }
    ));
    g.push_str(&format!(
        "[{}:a]adelay={}:all=1[a]",
        n + 1,
        (lead.max(0.0) * 1000.0).round() as u64
    ));
    g
}

/// A watch sheet: the moves' videos (`name`, file) side by side, each
/// named and going round, over `seconds` of the song from `from`, with a
/// mark on each of `beats` (the song's own times). The moves start
/// `lead` seconds ahead of the song's `from`.
pub(crate) fn watch(
    moves: &[(String, PathBuf)],
    song: &Path,
    from: f64,
    seconds: f64,
    beats: &[f64],
    lead: f64,
    out: &Path,
) -> Result<()> {
    let n = moves.len();
    let cols = across(n) as u32;
    let rows = (n as u32).div_ceil(cols);
    // The names at half size: the sheet shows them twice as large.
    let mut names = Rgba::new(cols * CELL / 2, rows * CELL / 2);
    for (i, (name, _)) in moves.iter().enumerate() {
        let (x, y) = (
            (i as u32 % cols) * CELL / 2 + 4,
            (i as u32 / cols) * CELL / 2 + 4,
        );
        letters(&mut names, x, y, &name.to_uppercase());
    }
    let dir = tempfile::tempdir()?;
    let png = dir.path().join("names.png");
    fs::write(&png, names.png())?;
    // The song plays `lead` late, and a beat's mark with it.
    let marks: Vec<f64> = (beats.iter())
        .map(|b| b - from + lead)
        .filter(|t| (0.0..seconds).contains(t))
        .collect();
    let mut args: Vec<OsString> = Vec::new();
    for (_, file) in moves {
        args.extend(["-stream_loop".into(), "-1".into(), "-i".into(), file.into()]);
    }
    args.extend(["-i".into(), png.into()]);
    args.extend([
        "-ss".into(),
        format!("{from}").into(),
        "-i".into(),
        song.into(),
    ]);
    args.extend([
        "-filter_complex".into(),
        graph(n, &marks, lead).into(),
        "-map".into(),
        "[v]".into(),
        "-map".into(),
        "[a]".into(),
        "-t".into(),
        format!("{seconds}").into(),
    ]);
    for a in [
        "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18", "-c:a", "aac",
    ] {
        args.push(a.into());
    }
    args.extend(["-movflags".into(), "+faststart".into(), out.into()]);
    let refs: Vec<&std::ffi::OsStr> = args.iter().map(OsString::as_os_str).collect();
    ffmpeg(&refs, "make the watch sheet")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grid from sound alone lands on the onsets; taps move it onto
    /// the taps, each taken a little late, and it walks on past them at
    /// the tempo they keep. A watch sheet lays its moves in a grid, marks
    /// the beats and plays the song late by the lead.
    #[test]
    fn a_grid_follows_the_taps_and_a_sheet_marks_the_beats() {
        // Onsets every half second from 0.2 s, and louder ones between.
        let onsets: Vec<f64> = (0..40).map(|i| 0.2 + 0.5 * f64::from(i)).collect();
        let g = grid(&onsets, &[], 0.5, 0.0, 10.0);
        assert!(
            (g[0] - 0.2).abs() < 0.01 && (g[3] - 1.7).abs() < 0.01,
            "{g:?}"
        );
        // The person taps every second beat, 0.05 s late, on the off beat.
        let taps = [0.5, 1.5, 2.5, 3.5].map(|t| t + 0.05);
        let g = grid(&[], &taps, 0.5, 0.05, 6.0);
        assert_eq!(&g[..9], &[0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0]);
        assert_eq!(g.len(), 12);
        let f = graph(3, &[0.25, 0.75], 0.06);
        assert!(f.contains("xstack=inputs=3:layout=0_0|360_0|0_360"), "{f}");
        assert!(
            f.contains("between(t,0.250,0.350)+between(t,0.750,0.850)"),
            "{f}"
        );
        assert!(f.ends_with("[4:a]adelay=60:all=1[a]"), "{f}");
    }
}
