//! A song's onsets by band (docs/moves.md, "The onsets"; GitHub issue
//! 455): how sharply the sound comes in at each quarter of a beat, in
//! the low, the middle and the high of it, and how loud each bar is. A
//! chart's maker reads it, and a person choosing where a turn goes.

use std::ffi::OsStr;
use std::fs;
use std::path::Path;

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};

use super::{ffmpeg, sha_of, song::Beats};

pub(crate) const FORMAT: &str = "gp-onsets 1";
/// The sound's samples a second, as it is read.
const RATE: u32 = 16000;
/// The samples one measure of the sound looks at; a measure is taken
/// every 10 ms.
const WINDOW: usize = 512;
/// Where the low band ends and the high one starts, in Hz.
const EDGES: [f64; 2] = [150.0, 2000.0];
/// A slot's strength is the most within this many seconds of it.
const NEAR: f64 = 0.035;
/// The slots of a beat: the beat, its half and its quarters.
pub(crate) const SLOTS: usize = 4;
/// A slot's strength is in times the median of the slots this many bars
/// round it.
const BARS: usize = 8;
/// A strength is never written above this.
const MOST: f64 = 99.0;

/// A song's onsets, a file a game keeps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Onsets {
    pub format: String,
    /// The song's file and its beats' file as given, and the song's
    /// sha256.
    pub song: String,
    pub sha256: String,
    pub beats: String,
    /// The slots of a beat: slot `4 * b + q` is the quarter `q` of the
    /// beat `b`, counting both from 0.
    pub slots: usize,
    /// The beat the first bar starts on, counting from 0: a bar is four
    /// beats from there.
    pub first: usize,
    /// Each slot's strength under 150 Hz, from there to 2 kHz, and over
    /// it: 1 is the usual slot of the eight bars round it.
    pub low: Vec<f64>,
    pub mid: Vec<f64>,
    pub high: Vec<f64>,
    /// Each bar's loudness, in dB under full scale.
    pub loudness: Vec<f64>,
}

/// The transform of `re` and `im` in place, their length a power of two.
/// `turn` holds the cosine and sine of each of that many parts of a turn
/// backwards.
fn fft(re: &mut [f64], im: &mut [f64], turn: &[(f64, f64)]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let (c, s) = turn[k * (n / len)];
                let (a, b) = (start + k, start + k + len / 2);
                let (xr, xi) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - xr, im[a] - xi);
                (re[a], im[a]) = (re[a] + xr, im[a] + xi);
            }
        }
        len <<= 1;
    }
}

/// How sharply the sound comes in over each 10 ms, in the low, middle
/// and high bands: the rise of each frequency's level from one measure
/// to the next (the log of its size, so a quiet song's onsets count as a
/// loud one's), summed over the band's frequencies and divided by their
/// count. Measure `i` is centred on `i` hundredths of a second.
pub(crate) fn flux(pcm: &[i16], rate: u32) -> [Vec<f64>; 3] {
    let hop = (rate as usize / 100).max(1);
    let hz = f64::from(rate) / WINDOW as f64;
    let band = |k: usize| EDGES.iter().filter(|e| k as f64 * hz >= **e).count();
    let hann: Vec<f64> = (0..WINDOW)
        .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / WINDOW as f64).cos())
        .collect();
    let turn: Vec<(f64, f64)> = (0..WINDOW)
        .map(|k| -std::f64::consts::TAU * k as f64 / WINDOW as f64)
        .map(|a| (a.cos(), a.sin()))
        .collect();
    let mut count = [0usize; 3];
    for k in 1..WINDOW / 2 {
        count[band(k)] += 1;
    }
    let frames = pcm.len() / hop + 1;
    let mut before = vec![0.0; WINDOW / 2];
    let (mut re, mut im) = (vec![0.0; WINDOW], vec![0.0; WINDOW]);
    let mut rises: Vec<[f64; 3]> = Vec::with_capacity(frames);
    for i in 0..frames {
        let mut rise = [0.0; 3];
        for (n, w) in hann.iter().enumerate() {
            let at = (i * hop + n).checked_sub(WINDOW / 2);
            let s = at.and_then(|a| pcm.get(a)).copied().unwrap_or(0);
            (re[n], im[n]) = (f64::from(s) / 32768.0 * w, 0.0);
        }
        fft(&mut re, &mut im, &turn);
        for k in 1..WINDOW / 2 {
            let size = (re[k] * re[k] + im[k] * im[k]).sqrt() / (WINDOW as f64 / 4.0);
            let level = (1.0 + 100.0 * size).ln();
            if i > 0 {
                rise[band(k)] += (level - before[k]).max(0.0) / count[band(k)].max(1) as f64;
            }
            before[k] = level;
        }
        rises.push(rise);
    }
    [0, 1, 2].map(|b| rises.iter().map(|r| r[b]).collect())
}

/// Each slot's time, in seconds: four to a beat, the last beat as long
/// as the one before it.
pub(crate) fn slots(beats: &[f64]) -> Vec<f64> {
    (0..beats.len())
        .flat_map(|i| {
            let next = match beats.get(i + 1) {
                Some(t) => *t,
                None => 2.0 * beats[i] - beats[i.saturating_sub(1)],
            };
            (0..SLOTS).map(move |q| beats[i] + (next - beats[i]) * q as f64 / SLOTS as f64)
        })
        .collect()
}

/// A band's strength at each slot: the most of its curve (a value each
/// 10 ms) within 35 ms of the slot, in times the median of the slots
/// eight bars round it, which is never taken under a quarter of the
/// whole song's.
pub(crate) fn sampled(curve: &[f64], slots: &[f64]) -> Vec<f64> {
    let raw: Vec<f64> = slots
        .iter()
        .map(|t| {
            let at = |t: f64| ((t.max(0.0) * 100.0).round() as usize).min(curve.len());
            let span = &curve[at(t - NEAR)..(at(t + NEAR) + 1).min(curve.len())];
            span.iter().copied().fold(0.0, f64::max)
        })
        .collect();
    let median = |v: &[f64]| {
        let mut v = v.to_vec();
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied().unwrap_or(0.0)
    };
    let floor = (median(&raw) / 4.0).max(1e-9);
    let half = BARS * 4 * SLOTS / 2;
    (0..raw.len())
        .map(|i| {
            let round = &raw[i.saturating_sub(half)..(i + half).min(raw.len())];
            let s = raw[i] / median(round).max(floor);
            (s.min(MOST) * 100.0).round() / 100.0
        })
        .collect()
}

/// Each bar's loudness, in dB under full scale: the mean power of the
/// samples of its four beats, from the beat `first`. The last bar runs
/// to the song's end at most.
pub(crate) fn loudness(pcm: &[i16], rate: u32, beats: &[f64], first: usize) -> Vec<f64> {
    let at = |t: f64| ((t.max(0.0) * f64::from(rate)) as usize).min(pcm.len());
    let n = beats.len();
    let end = 2.0 * beats[n - 1] - beats[n.saturating_sub(2)];
    (first..n)
        .step_by(4)
        .map(|b| {
            let to = beats.get(b + 4).copied().unwrap_or(end);
            let span = &pcm[at(beats[b])..at(to).max(at(beats[b]))];
            let power = span
                .iter()
                .map(|s| (f64::from(*s) / 32768.0).powi(2))
                .sum::<f64>()
                / span.len().max(1) as f64;
            (10.0 * (power + 1e-9).log10() * 10.0).round() / 10.0
        })
        .collect()
}

/// The onsets of a song whose beats are in `beats`, a file of `gp move
/// beats`. Its bars are four beats from the beat `first`.
pub(crate) fn onsets(song: &Path, beats: &Path, first: usize) -> Result<Onsets> {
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
    let mut all = vec![OsStr::new("-i"), song.as_os_str()];
    all.extend(["-vn", "-map", "0:a:0", "-ac", "1", "-ar", &rate].map(OsStr::new));
    all.extend(["-f", "s16le", "-"].map(OsStr::new));
    let raw = ffmpeg(&all, "read the song's sound")?;
    let pcm: Vec<i16> = (raw.as_chunks::<2>().0.iter())
        .map(|p| i16::from_le_bytes(*p))
        .collect();
    let at = slots(&b.beats);
    let [low, mid, high] = flux(&pcm, RATE).map(|c| sampled(&c, &at));
    Ok(Onsets {
        format: FORMAT.to_owned(),
        song: song.display().to_string(),
        sha256,
        beats: beats.display().to_string(),
        slots: SLOTS,
        first: first % 4,
        low,
        mid,
        high,
        loudness: loudness(&pcm, RATE, &b.beats, first % 4),
    })
}

impl Onsets {
    pub fn read(file: &Path) -> Result<Self> {
        let text =
            fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
        let o: Self = toml::from_str(&text)
            .with_context(|| format!("{} is no onsets file", file.display()))?;
        if o.format != FORMAT || o.slots != SLOTS {
            bail!(
                "{}: format is {:?} with {} slots a beat, not {FORMAT:?} with {SLOTS}",
                file.display(),
                o.format,
                o.slots
            );
        }
        if o.low.len() != o.mid.len() || o.low.len() != o.high.len() {
            bail!("{}: its three bands differ in length", file.display());
        }
        Ok(o)
    }

    pub fn write(&self, file: &Path) -> Result<()> {
        fs::write(file, toml::to_string(self)?)
            .with_context(|| format!("writing {}", file.display()))
    }

    /// The onsets as a person reads them.
    pub fn said(&self) -> String {
        let strong = |v: &[f64], q: usize| {
            let of: Vec<&f64> = v.iter().skip(q).step_by(SLOTS).collect();
            let n = of.iter().filter(|s| ***s >= 2.0).count();
            format!("{:>3}%", 100 * n / of.len().max(1))
        };
        let mut s = format!(
            "{} beats, {} slots a beat. A slot's strength is 1 when it is the usual slot of the {BARS} bars round it; the slots at 2 or more, by where in the beat:\n  band  on the beat  quarter  half  three quarters\n",
            self.low.len() / SLOTS,
            SLOTS
        );
        for (name, v) in [("low", &self.low), ("mid", &self.mid), ("high", &self.high)] {
            s.push_str(&format!(
                "  {name:<5} {:<12} {:<8} {:<5} {}\n",
                strong(v, 0),
                strong(v, 1),
                strong(v, 2),
                strong(v, 3)
            ));
        }
        let mut l = self.loudness.clone();
        l.sort_by(f64::total_cmp);
        if let (Some(lo), Some(hi)) = (l.first(), l.last()) {
            s.push_str(&format!(
                "{} bars from beat {}, the quietest {lo:.1} dB, the usual {:.1} dB, the loudest {hi:.1} dB.\n",
                l.len(),
                self.first,
                l[l.len() / 2]
            ));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sixteen beats, two a second, at 16 kHz: a low thump on every
    /// beat, a click of high noise on every half beat, and nothing in
    /// the third bar. The low band is strongest on the beat, the high
    /// band on the half by far, and the silent bar is the quietest.
    #[test]
    fn a_thump_is_low_on_its_beat_and_a_click_high_on_its_half() {
        let rate = 16000u32;
        let beats: Vec<f64> = (0..16).map(|i| 0.5 * f64::from(i)).collect();
        let mut seed = 1u32;
        let pcm: Vec<i16> = (0..8 * rate)
            .map(|n| {
                let t = f64::from(n) / f64::from(rate);
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let noise = f64::from(seed >> 16) / 32768.0 - 1.0;
                let (in_beat, bar) = (t % 0.5, (t / 2.0) as usize);
                let thump = if in_beat < 0.1 {
                    0.6 * (std::f64::consts::TAU * 70.0 * in_beat).sin()
                } else {
                    0.0
                };
                let click = if (0.25..0.26).contains(&in_beat) {
                    0.3 * noise
                } else {
                    0.0
                };
                let s = if bar == 2 { 0.0 } else { thump + click };
                (s * 32767.0) as i16
            })
            .collect();
        let at = slots(&beats);
        assert_eq!((at.len(), at[5], at[63]), (64, 0.625, 7.875));
        let [low, _, high] = flux(&pcm, rate).map(|c| sampled(&c, &at));
        // The first beat is the sound's start: nothing rises into it.
        for b in (1..16).filter(|b| b / 4 != 2) {
            let (l, h) = (&low[4 * b..4 * b + 4], &high[4 * b..4 * b + 4]);
            assert!(l[0] > 1.5 * l[1].max(l[2]).max(l[3]), "beat {b}: low {l:?}");
            assert!(
                h[2] > 4.0 * h[0].max(h[1]).max(h[3]),
                "beat {b}: high {h:?}"
            );
        }
        let loud = loudness(&pcm, rate, &beats, 0);
        assert_eq!(loud.len(), 4);
        assert!(
            loud[2] < loud[1] - 40.0 && (loud[0] - loud[3]).abs() < 0.5,
            "{loud:?}"
        );
    }
}
