//! A song's bars, from its bass (docs/moves.md, "The bars"; GitHub issue
//! 442): how loud the bass is over each beat, which beat of every four
//! the kick falls on, and the stretches of whole bars where the bass is
//! out or thin. A section of a song changes where the bass drops out or comes
//! back.

use std::ffi::OsStr;
use std::fs;
use std::path::Path;

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};

use super::{ffmpeg, sha_of, song::Beats};

pub(crate) const FORMAT: &str = "gp-bars 1";
/// The sound's samples a second, as it is read.
const RATE: u32 = 8000;
/// The bass: between these, in Hz.
const BAND: [f64; 2] = [40.0, 150.0];
/// A bar's bass is out when its loudest beat is more than this many dB
/// under the usual level of a beat with the kick.
pub(crate) const UNDER: f64 = 8.0;

/// A song's bars, a file a game keeps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Bars {
    pub format: String,
    /// The song's file and its beats' file as given, and the song's
    /// sha256.
    pub song: String,
    pub sha256: String,
    pub beats: String,
    /// The first beat with the kick, counting the beats from 0: a bar
    /// starts there and every fourth beat after.
    pub first: usize,
    /// The usual bass level of a beat with the kick, in dB under full
    /// scale: the median of them.
    pub usual: f64,
    /// How far under the usual a bar's loudest beat is when its bass is
    /// out, in dB.
    pub under: f64,
    /// Each beat's bass level, in dB under full scale.
    pub levels: Vec<f64>,
    /// The stretches of whole bars with the bass out or thin.
    #[serde(default)]
    pub out: Vec<Out>,
}

/// A stretch of whole bars with the bass out or thin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Out {
    /// Its first and last beats, counted from 0, and how many it has.
    pub first: usize,
    pub last: usize,
    pub beats: usize,
    /// Where it starts and ends, in seconds.
    pub from: f64,
    pub to: f64,
    /// Thin: each bar's first beat sounds and no other. Else no beat
    /// does.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub thin: bool,
    /// The beat the bass comes back on, at `to`. None when the stretch
    /// runs to the song's end, or the bass goes out wholly after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<usize>,
}

/// One two-pole filter run over the samples: a low-pass at `hz`, or a
/// high-pass.
fn pass(x: &mut [f64], rate: u32, hz: f64, low: bool) {
    let w = std::f64::consts::TAU * hz / f64::from(rate);
    let (cos, alpha) = (w.cos(), w.sin() / std::f64::consts::SQRT_2);
    let b = if low {
        [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0]
    } else {
        [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0]
    };
    let a = [1.0 + alpha, -2.0 * cos, 1.0 - alpha];
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    for s in x {
        let y = (b[0] * *s + b[1] * x1 + b[2] * x2 - a[1] * y1 - a[2] * y2) / a[0];
        (x2, x1, y2, y1) = (x1, *s, y1, y);
        *s = y;
    }
}

/// Each beat's bass level, in dB under full scale: the mean power of the
/// samples from that beat to the next, with all but the bass filtered
/// out. The last beat runs as long as the one before it.
pub(crate) fn levels(pcm: &[i16], rate: u32, beats: &[f64]) -> Vec<f64> {
    let mut x: Vec<f64> = pcm.iter().map(|s| f64::from(*s) / 32768.0).collect();
    pass(&mut x, rate, BAND[0], false);
    pass(&mut x, rate, BAND[1], true);
    pass(&mut x, rate, BAND[1], true);
    let at = |t: f64| ((t.max(0.0) * f64::from(rate)) as usize).min(x.len());
    (0..beats.len())
        .map(|i| {
            let to = match beats.get(i + 1) {
                Some(t) => *t,
                None => 2.0 * beats[i] - beats[i.saturating_sub(1)],
            };
            let span = &x[at(beats[i])..at(to).max(at(beats[i]))];
            let power = span.iter().map(|s| s * s).sum::<f64>() / span.len().max(1) as f64;
            (10.0 * (power + 1e-9).log10() * 10.0).round() / 10.0
        })
        .collect()
}

/// The first beat with the kick, the usual level of such a beat, and the
/// stretches with the bass out, from each beat's level and time. The
/// kick is on the beat of every four whose levels are highest on
/// average. A bar is four beats from a beat with the kick. Its bass is
/// out when its loudest beat is, so the quiet beats between kicks count
/// for nothing, and thin when its first beat sounds and no other does.
/// The beats before the first bar are not judged. `end` is where the
/// last beat ends.
pub(crate) fn find(levels: &[f64], beats: &[f64], end: f64) -> (usize, f64, Vec<Out>) {
    let of = |p: usize| {
        levels
            .iter()
            .skip(p)
            .step_by(4)
            .copied()
            .collect::<Vec<_>>()
    };
    let mean = |p: usize| of(p).iter().sum::<f64>() / of(p).len().max(1) as f64;
    let first = (0..4.min(levels.len()))
        .max_by(|a, b| mean(*a).total_cmp(&mean(*b)))
        .unwrap_or(0);
    let mut kicks = of(first);
    kicks.sort_by(f64::total_cmp);
    let usual = kicks.get(kicks.len() / 2).copied().unwrap_or(0.0);
    let quiet = |l: &f64| *l < usual - UNDER;
    // Each bar: whether its bass is out (false), thin (true) or neither.
    let kinds: Vec<Option<bool>> = levels[first.min(levels.len())..]
        .chunks(4)
        .map(|bar| match bar.iter().all(quiet) {
            true => Some(false),
            false => (bar.len() == 4 && bar[1..].iter().all(quiet)).then_some(true),
        })
        .collect();
    let mut out: Vec<Out> = Vec::new();
    for (n, kind) in kinds.iter().enumerate() {
        let Some(thin) = *kind else { continue };
        let start = first + 4 * n;
        let last = (start + 3).min(levels.len() - 1);
        if n == 0 || kinds[n - 1] != *kind {
            out.push(Out {
                first: start,
                last,
                beats: 0,
                from: beats[start],
                to: end,
                thin,
                back: None,
            });
        }
        let o = out.last_mut().expect("pushed");
        o.last = last;
        o.beats = last + 1 - o.first;
        o.to = beats.get(last + 1).copied().unwrap_or(end);
        let goes_on = kinds.get(n + 1) == Some(&Some(false));
        o.back = (last + 1 < beats.len() && !goes_on).then_some(last + 1);
    }
    (first, usual, out)
}

/// The bars of a song whose beats are in `beats`, a file of `gp move
/// beats`.
pub(crate) fn bars(song: &Path, beats: &Path) -> Result<Bars> {
    let b = Beats::read(beats)?;
    let sha256 = sha_of(song)?;
    if b.sha256 != sha256 {
        bail!(
            "{} holds the beats of another song than {}",
            beats.display(),
            song.display()
        );
    }
    if b.beats.len() < 8 {
        bail!(
            "{} has {} beats: too few for bars",
            beats.display(),
            b.beats.len()
        );
    }
    let rate = RATE.to_string();
    let args = ["-vn", "-map", "0:a:0", "-ac", "1", "-ar", &rate].map(OsStr::new);
    let mut all = vec![OsStr::new("-i"), song.as_os_str()];
    all.extend(args);
    all.extend(["-f", "s16le", "-"].map(OsStr::new));
    let raw = ffmpeg(&all, "read the song's sound")?;
    let pcm: Vec<i16> = (raw.as_chunks::<2>().0.iter())
        .map(|p| i16::from_le_bytes(*p))
        .collect();
    let length = pcm.len() as f64 / f64::from(RATE);
    let levels = levels(&pcm, RATE, &b.beats);
    let n = b.beats.len();
    let end = (2.0 * b.beats[n - 1] - b.beats[n - 2]).min(length);
    let (first, usual, out) = find(&levels, &b.beats, (end * 1000.0).round() / 1000.0);
    Ok(Bars {
        format: FORMAT.to_owned(),
        song: song.display().to_string(),
        sha256,
        beats: beats.display().to_string(),
        first,
        usual,
        under: UNDER,
        levels,
        out,
    })
}

impl Bars {
    pub fn read(file: &Path) -> Result<Self> {
        let text =
            fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
        let b: Self =
            toml::from_str(&text).with_context(|| format!("{} is no bars file", file.display()))?;
        if b.format != FORMAT {
            bail!(
                "{}: format is {:?}, not {FORMAT:?}",
                file.display(),
                b.format
            );
        }
        Ok(b)
    }

    pub fn write(&self, file: &Path) -> Result<()> {
        fs::write(file, toml::to_string(self)?)
            .with_context(|| format!("writing {}", file.display()))
    }

    /// The bars as a person reads them.
    pub fn said(&self) -> String {
        let mut s = format!(
            "The kick is on beat {} and every fourth beat after, counting the first beat as 0. The bass of such a beat is usually {:.1} dB; a bar's bass is out when its loudest beat is more than {} dB under that, and thin when only its first beat is not.\n",
            self.first, self.usual, self.under
        );
        if self.out.is_empty() {
            s.push_str("The bass is out or thin in no whole bar.\n");
            return s;
        }
        s.push_str("  bass  beats      seconds            length  back\n");
        for o in &self.out {
            s.push_str(&format!(
                "  {:<5} {:<10} {:<18} {:<7} {}\n",
                if o.thin { "thin" } else { "out" },
                format!("{}-{}", o.first, o.last),
                format!("{:.2}-{:.2}", o.from, o.to),
                o.beats,
                match o.back {
                    Some(b) => format!("on beat {b}, at {:.2} s", o.to),
                    None => "not at its end".to_owned(),
                }
            ));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A song of 28 beats, two a second, with a low thump on the first
    /// and third beats of each bar, from beat 1, and a high tone all
    /// through. The third and fourth bars have no thump and the fifth
    /// has its first alone: the kick is found on beat 1, two bars have
    /// the bass out and the next has it thin, back on beat 21.
    #[test]
    fn the_kick_is_found_and_the_bars_without_it_are_out() {
        let rate = 8000;
        let beats: Vec<f64> = (0..28).map(|i| 0.5 * f64::from(i)).collect();
        let pcm: Vec<i16> = (0..14 * rate)
            .map(|n| {
                let t = f64::from(n) / f64::from(rate);
                let beat = (t / 0.5) as usize;
                let tone = 0.2 * (std::f64::consts::TAU * 1000.0 * t).sin();
                let kick = match beat {
                    9..17 | 19 => false,
                    _ => beat % 2 == 1 && t % 0.5 < 0.2,
                };
                let thump = if kick {
                    0.5 * (std::f64::consts::TAU * 60.0 * t).sin()
                } else {
                    0.0
                };
                ((tone + thump) * 32767.0) as i16
            })
            .collect();
        let l = levels(&pcm, rate as u32, &beats);
        assert!(l[5] > l[4] + 20.0 && l[5] > l[9] + 20.0, "{l:?}");
        let (first, usual, out) = find(&l, &beats, 14.0);
        assert_eq!(first, 1);
        assert!((usual - l[5]).abs() < 1.0, "{usual} {l:?}");
        let stretch = |first, last, from, to, thin, back| Out {
            first,
            last,
            beats: last + 1 - first,
            from,
            to,
            thin,
            back,
        };
        assert_eq!(
            out,
            [
                stretch(9, 16, 4.5, 8.5, false, Some(17)),
                stretch(17, 20, 8.5, 10.5, true, Some(21)),
            ]
        );
    }
}
