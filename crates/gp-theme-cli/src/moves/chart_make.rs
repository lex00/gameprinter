//! A chart made from a song (docs/moves.md, "A chart made from the
//! song"; GitHub issue 454): which quarters of a beat get a tap, from the
//! song's onsets, and which lane each is in, by a level's rules. The same
//! beats, bars, onsets, routine, level and seed make the same chart on
//! every machine: nothing here reads a clock, and the arithmetic past
//! the onsets file is sums, products and comparisons. The format is
//! `chart.rs`'s.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Result, bail};

use super::bars::Bars;
use super::chart::{self, Chart, Tap};
use super::onsets::{self, Onsets, SLOTS};
use super::routine::Routine;
use super::sha_of;
use super::song::Beats;

/// What a chart made here says made it. The number goes up when the
/// same inputs would make another chart.
pub(crate) const MADE_BY: &str = "gp move chart 1";
/// A chart's lanes.
const LANES: usize = 4;
/// The seconds no stretch of which holds more taps than a level's cap
/// allows.
const SPAN: f64 = 2.0;
/// A bar this many dB under the usual bar's loudness is a quiet one, and
/// this many under has no sound to tap to.
const QUIET: f64 = 6.0;
const SILENT: f64 = 30.0;
/// The slots of a bar.
const BAR: usize = 4 * SLOTS;

/// How hard a chart is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, clap::ValueEnum)]
pub enum Level {
    Easy,
    Medium,
    Hard,
}

impl Level {
    pub fn name(self) -> &'static str {
        ["easy", "medium", "hard"][self as usize]
    }

    /// The most taps a second, over any two seconds.
    pub fn cap(self) -> f64 {
        [1.5, 3.0, 6.0][self as usize]
    }

    /// The most lanes from one tap to the next when they are less than
    /// a beat apart.
    fn jump(self) -> usize {
        [0, 1, 2][self as usize]
    }
}

/// The least strength that keeps a slot, by how full its bar is (1 as
/// easy, 2 as medium, 3 as hard) and where in the beat it is: on the
/// beat, on its half, on a quarter. A bar's first beat is always kept.
const KEEP: [[f64; 3]; 4] = [
    [f64::INFINITY, f64::INFINITY, f64::INFINITY],
    [1.0, f64::INFINITY, f64::INFINITY],
    [1.0, 2.5, f64::INFINITY],
    [1.0, 1.5, 2.0],
];
/// A hard chart's first beat of a bar is two lanes when its low band is
/// this strong.
const CHORD: f64 = 3.0;

/// What a chart is made from.
pub(crate) struct Sound<'a> {
    /// Each beat's time, in seconds.
    pub beats: &'a [f64],
    /// The beat a bar starts on, 0 to 3: every fourth beat from it does.
    pub first: usize,
    /// The stretches of beats, first and last, where the bass is out or
    /// thin.
    pub out: &'a [[usize; 2]],
    /// Each slot's strength by band, four slots a beat.
    pub bands: [&'a [f64]; 3],
    /// Each bar's loudness in dB, the bars counted from `first`.
    pub loudness: &'a [f64],
    /// The beat each turn of a routine starts on, in order. Empty with no
    /// routine.
    pub turns: &'a [usize],
    /// The beat the taps stop before.
    pub end: usize,
}

/// A small fixed generator of numbers, one for each bar: the seed and
/// the bar's number start it, so a change to one bar's rule leaves the
/// others' numbers as they were.
struct Rng(u64);

impl Rng {
    fn of(seed: u64, bar: usize) -> Self {
        Self(seed ^ (bar as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15))
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// A tap being made: its strength, the band strongest at it (0 low, 1
/// middle, 2 high), whether a turn starts on it, its lane, the slots it
/// is held and whether the lane across from it is pressed with it.
#[derive(Clone, Copy)]
struct Note {
    strength: f64,
    band: usize,
    turn: bool,
    lane: usize,
    hold: usize,
    chord: bool,
}

/// The first stretch of `SPAN` seconds, from a tap, with more than
/// `limit` taps: the places of its taps in `times`, which is in order.
fn over(times: &[f64], limit: usize) -> Option<std::ops::Range<usize>> {
    (0..times.len()).find_map(|i| {
        let n = times[i..]
            .iter()
            .take_while(|t| **t < times[i] + SPAN)
            .count();
        (n > limit).then_some(i..i + n)
    })
}

/// The taps of a chart of `level` over `s`, by time.
///
/// A bar is as full as the level, and one step emptier where the bass is
/// out or the bar is quiet. Its slots are kept by `KEEP`; from medium up
/// a bar's slots and lanes are then used again for the one, or the
/// three, after it. The weakest taps go from any two seconds over the
/// level's cap. A turn's first beat always has a tap, and on easy no
/// tap is in the two beats before it.
///
/// Lanes: easy keeps one of the two inner lanes for a whole bar. The
/// others give a low onset an outer lane, a middle one an inner lane and
/// a high one the other hand's, step `jump` lanes at most between taps
/// under a beat apart, never repeat a lane a quarter of a beat on, and
/// choose the hand with fewer taps so far, then by the bar's numbers; a
/// lane used half as much again as the least used is passed over.
/// Hard holds a middle or high tap with a beat and a half or more to the
/// next, and presses the lane across with a strong low first beat.
pub(crate) fn make(s: &Sound, level: Level, seed: u64) -> Vec<Tap> {
    let n = s.beats.len();
    let times = onsets::slots(s.beats);
    let origin = s.first % 4;
    let start = s.turns.first().copied().unwrap_or(origin).max(origin);
    // One past the last slot a tap may be at.
    let stop = (SLOTS * s.end).min(SLOTS * n.saturating_sub(1) + 1);
    let bars = (n.saturating_sub(origin)).div_ceil(4);
    let at = |band: usize, slot: usize| s.bands[band].get(slot).copied().unwrap_or(0.0);
    let strongest = |slot: usize| {
        (0..3).fold((0.0, 0), |m, b| match at(b, slot) > m.0 {
            true => (at(b, slot), b),
            false => m,
        })
    };
    let usual = {
        let mut l = s.loudness.to_vec();
        l.sort_by(f64::total_cmp);
        l.get(l.len() / 2).copied().unwrap_or(0.0)
    };
    let turn_in = |k: usize| {
        let b = origin + 4 * k;
        s.turns.iter().any(|t| (b..b + 4).contains(t))
    };
    // How full each bar is: 0 has its first beat alone, and None nothing.
    let full: Vec<Option<usize>> = (0..bars)
        .map(|k| {
            let b = origin + 4 * k;
            let loud = s.loudness.get(k).copied().unwrap_or(usual);
            let thin = s.out.iter().any(|o| (o[0]..=o[1]).contains(&b)) || loud < usual - QUIET;
            (loud >= usual - SILENT).then_some(level as usize + 1 - usize::from(thin))
        })
        .collect();
    let limit = (level.cap() * SPAN) as usize;
    let mut rngs: Vec<Rng> = (0..bars).map(|k| Rng::of(seed, k)).collect();

    // Each bar's slots, and the bar it takes them from.
    let own = |k: usize, full: usize| -> Vec<usize> {
        (0..BAR)
            .filter(|o| {
                let kind = match o % SLOTS {
                    0 => 0,
                    2 => 1,
                    _ => 2,
                };
                // Easy counts the bar's first and third beats alone.
                let counted = full != 1 || o % (2 * SLOTS) == 0;
                *o == 0
                    || (counted && strongest(SLOTS * (origin + 4 * k) + o).0 >= KEEP[full][kind])
            })
            .collect()
    };
    let mut slots: Vec<Vec<usize>> = vec![Vec::new(); bars];
    let mut like: Vec<Option<usize>> = vec![None; bars];
    let mut k = 0;
    while k < bars {
        let Some(f) = full[k] else {
            k += 1;
            continue;
        };
        slots[k] = own(k, f);
        // A bar played twice over is within the cap: its weakest slots go.
        let base = SLOTS * (origin + 4 * k);
        while base + 2 * BAR <= times.len() {
            let t: Vec<f64> = (0..2)
                .flat_map(|again| slots[k].iter().map(move |o| base + again * BAR + o))
                .map(|slot| times[slot])
                .collect();
            let weakest = (slots[k].iter().copied())
                .filter(|o| *o > 0)
                .min_by(|a, b| strongest(base + a).0.total_cmp(&strongest(base + b).0));
            match (over(&t, limit), weakest) {
                (Some(_), Some(o)) => slots[k].retain(|x| *x != o),
                _ => break,
            }
        }
        let mut len = 1;
        if level >= Level::Medium && f >= 2 {
            let want = if rngs[k].next().is_multiple_of(2) {
                2
            } else {
                4
            };
            while len < want && k + len < bars && full[k + len] == full[k] && !turn_in(k + len) {
                slots[k + len] = slots[k].clone();
                like[k + len] = Some(k);
                len += 1;
            }
        }
        k += len;
    }

    let mut notes: BTreeMap<usize, Note> = BTreeMap::new();
    let note = |slot: usize, turn: bool| {
        let (strength, band) = strongest(slot);
        Note {
            strength,
            band,
            turn,
            lane: 0,
            hold: 0,
            chord: false,
        }
    };
    for (k, offsets) in slots.iter().enumerate() {
        for o in offsets {
            let slot = SLOTS * (origin + 4 * k) + o;
            if (SLOTS * start..stop).contains(&slot) {
                notes.insert(slot, note(slot, false));
            }
        }
    }
    for t in s.turns {
        if (SLOTS * start..stop).contains(&(SLOTS * t)) {
            notes.insert(SLOTS * t, note(SLOTS * t, true));
            if level == Level::Easy && *t > start {
                for slot in (SLOTS * t).saturating_sub(2 * SLOTS)..SLOTS * t {
                    notes.remove(&slot);
                }
            }
        }
    }

    // The cap: the weakest tap goes, a bar's first beat last, a turn's
    // never.
    loop {
        let at: Vec<usize> = notes.keys().copied().collect();
        let t: Vec<f64> = at.iter().map(|slot| times[*slot]).collect();
        let Some(span) = over(&t, limit) else { break };
        let key = |slot: &usize| {
            let n = &notes[slot];
            (
                (slot - SLOTS * origin).is_multiple_of(BAR),
                n.strength,
                usize::MAX - slot,
            )
        };
        let weakest = at[span]
            .iter()
            .filter(|slot| !notes[*slot].turn)
            .min_by(|a, b| {
                let (a, b) = (key(a), key(b));
                (a.0.cmp(&b.0))
                    .then(a.1.total_cmp(&b.1))
                    .then(a.2.cmp(&b.2))
            })
            .copied();
        let Some(slot) = weakest else { break };
        notes.remove(&slot);
    }

    // The lanes.
    let order: Vec<usize> = notes.keys().copied().collect();
    let mut lanes: Vec<[Option<usize>; BAR]> = vec![[None; BAR]; bars];
    let mut sides = [0usize; 2];
    let mut used = [0usize; LANES];
    let mut before: Option<(usize, usize)> = None;
    for slot in &order {
        let (k, o) = ((slot - SLOTS * origin) / BAR, (slot - SLOTS * origin) % BAR);
        let lighter = |of: &[usize], sides: &[usize; 2], rng: &mut Rng| {
            let light = usize::from(sides[1] < sides[0]);
            let on: Vec<usize> = (of.iter().copied())
                .filter(|l| sides[0] == sides[1] || l / 2 == light)
                .collect();
            let of = if on.is_empty() { of } else { &on };
            of[(rng.next() % of.len() as u64) as usize]
        };
        let lane = if level == Level::Easy {
            let kept = lanes[k].iter().flatten().next().copied();
            kept.unwrap_or_else(|| lighter(&[1, 2], &sides, &mut rngs[k]))
        } else {
            let band = notes[slot].band;
            let may = |l: &usize| match before {
                Some((b, lane)) if slot - b < SLOTS => {
                    l.abs_diff(lane) <= level.jump() && (slot - b >= SLOTS / 2 || *l != lane)
                }
                _ => true,
            };
            let all: Vec<usize> = (0..LANES).filter(may).collect();
            let again = like[k]
                .and_then(|t| lanes[t][o])
                .filter(|l| all.contains(l));
            again.unwrap_or_else(|| {
                // A lane other than the last, when they are near in time.
                let near = before.filter(|(b, _)| slot - b < SLOTS).map(|b| b.1);
                let moved: Vec<usize> =
                    (all.iter().copied()).filter(|l| Some(*l) != near).collect();
                let all = if moved.is_empty() { all } else { moved };
                let wanted: Vec<usize> = (all.iter().copied())
                    .filter(|l| match (band, before) {
                        (0, _) => *l == 0 || *l == LANES - 1,
                        (1, _) => *l == 1 || *l == 2,
                        (_, Some((_, lane))) => l / 2 != lane / 2,
                        _ => true,
                    })
                    .collect();
                // The band's lanes, but none far more used than the
                // least used: then the least used.
                let least = all.iter().map(|l| used[*l]).min().unwrap_or(0);
                let even = |of: &[usize], over: usize| -> Vec<usize> {
                    (of.iter().copied())
                        .filter(|l| used[*l] <= least + over)
                        .collect()
                };
                let fair = even(&wanted, least / 2 + 4);
                let of = if fair.is_empty() { even(&all, 0) } else { fair };
                lighter(&of, &sides, &mut rngs[k])
            })
        };
        lanes[k][o] = Some(lane);
        sides[lane / 2] += 1;
        used[lane] += 1;
        before = Some((*slot, lane));
        notes.get_mut(slot).expect("its own").lane = lane;
    }

    if level == Level::Hard {
        // Held: a middle or high tap with nothing for a beat and a half.
        for (i, slot) in order.iter().enumerate() {
            let next = order.get(i + 1).copied().unwrap_or(stop);
            let most = (next - slot).saturating_sub(SLOTS / 2).min(BAR) / 2 * 2;
            let n = notes.get_mut(slot).expect("its own");
            if n.band > 0 && n.strength >= 1.0 && most >= SLOTS && slot + most < stop {
                n.hold = most;
            }
        }
        // Two lanes: a bar's first beat with a strong low band, where the
        // cap has room and the lane across is free.
        for (i, slot) in order.iter().enumerate() {
            let (k, o) = ((slot - SLOTS * origin) / BAR, (slot - SLOTS * origin) % BAR);
            let n = notes[slot];
            let across = LANES - 1 - n.lane;
            let near = |j: Option<&usize>| {
                j.is_some_and(|j| j.abs_diff(*slot) < SLOTS / 2 && notes[j].lane == across)
            };
            let busy = near(i.checked_sub(1).and_then(|j| order.get(j))) || near(order.get(i + 1));
            if o != 0 || full[k] != Some(3) || n.hold > 0 || at(0, *slot) < CHORD || busy {
                continue;
            }
            let t: Vec<f64> = (notes.iter())
                .flat_map(|(j, m)| {
                    let twice = m.chord || j == slot;
                    std::iter::repeat_n(times[*j], 1 + usize::from(twice))
                })
                .collect();
            if over(&t, limit).is_none() {
                notes.get_mut(slot).expect("its own").chord = true;
            }
        }
    }

    let mut taps = Vec::new();
    for (slot, n) in &notes {
        let (at, hold) = (*slot as f64 / SLOTS as f64, n.hold as f64 / SLOTS as f64);
        let mut both = vec![n.lane];
        if n.chord {
            both.push(LANES - 1 - n.lane);
            both.sort_unstable();
        }
        taps.extend(both.into_iter().map(|lane| Tap { at, lane, hold }));
    }
    taps
}

/// The beat nearest `t` seconds.
fn beat_at(beats: &[f64], t: f64) -> usize {
    let k = beats.partition_point(|b| *b < t).min(beats.len() - 1);
    match k > 0 && t - beats[k - 1] <= beats[k] - t {
        true => k - 1,
        false => k,
    }
}

/// The files a chart is made from, as the command names them.
pub(crate) struct From<'a> {
    pub song: &'a Path,
    pub beats: &'a Path,
    pub bars: Option<&'a Path>,
    pub onsets: Option<&'a Path>,
    pub routine: Option<&'a Path>,
}

/// A chart of `level` for a song, and what a person reads of it: its
/// taps a second, whole and over each turn of the routine (with none,
/// each stretch between the places the bass goes out or comes back).
/// Without an onsets file the song is measured here, as `gp move onsets`
/// does.
pub(crate) fn chart(from: &From, level: Level, seed: u64) -> Result<(Chart, String)> {
    let b = Beats::read(from.beats)?;
    let sha256 = sha_of(from.song)?;
    if b.sha256 != sha256 {
        bail!(
            "{} holds the beats of another song than {}",
            from.beats.display(),
            from.song.display()
        );
    }
    let bars = from.bars.map(Bars::read).transpose()?;
    let first = bars.as_ref().map_or(0, |b| b.first);
    let o = match from.onsets {
        Some(f) => Onsets::read(f)?,
        None => onsets::onsets(from.song, from.beats, first)?,
    };
    let other = [
        (from.bars, bars.as_ref().map(|b| &b.sha256)),
        (from.onsets, Some(&o.sha256)),
    ];
    for (file, sha) in other {
        if let (Some(file), Some(sha)) = (file, sha)
            && *sha != sha256
        {
            bail!(
                "{} is of another song than {}",
                file.display(),
                from.song.display()
            );
        }
    }
    let n = b.beats.len();
    if n < 8 || o.low.len() != SLOTS * n {
        bail!(
            "{} has {n} beats and the onsets {} slots: a chart wants 8 beats or more and {SLOTS} slots to each",
            from.beats.display(),
            o.low.len()
        );
    }
    let routine = from.routine.map(Routine::read).transpose()?;
    let turns: Vec<usize> = (routine.iter())
        .flat_map(|r| r.turn.iter().map(|t| beat_at(&b.beats, t.at)))
        .collect();
    let end = (routine.as_ref().and_then(|r| r.end)).map_or(n, |e| beat_at(&b.beats, e));
    let out: Vec<[usize; 2]> = (bars.iter())
        .flat_map(|b| b.out.iter().map(|o| [o.first, o.last]))
        .collect();
    // The loudness counts its bars from the onsets' own first beat.
    let skip = (first % 4 + 4 - o.first % 4) % 4;
    let loudness = if skip == 0 { &o.loudness[..] } else { &[] };
    let sound = Sound {
        beats: &b.beats,
        first,
        out: &out,
        bands: [&o.low, &o.mid, &o.high],
        loudness,
        turns: &turns,
        end,
    };
    let tap = make(&sound, level, seed);
    let c = Chart {
        format: chart::FORMAT.to_owned(),
        song: from.song.display().to_string(),
        sha256,
        beats: from.beats.display().to_string(),
        beats_sha256: sha_of(from.beats)?,
        lanes: LANES,
        level: level.name().to_owned(),
        seed: Some(seed),
        made_by: MADE_BY.to_owned(),
        tap,
    };
    if let Some(fault) = c.fault(n) {
        bail!("the chart made is wrong, a fault of gp's: {fault}");
    }
    // The stretches the taps are counted over, by their first beats.
    let (word, mut cuts) = match routine {
        Some(_) => ("turn", turns),
        None => {
            let ends = out.iter().flat_map(|o| [o[0], o[1] + 1]);
            ("part", std::iter::once(first % 4).chain(ends).collect())
        }
    };
    cuts.retain(|c| *c < end);
    cuts.push(end);
    cuts.dedup();
    let said = said(&c, &b.beats, level, word, &cuts);
    Ok((c, said))
}

/// A chart's taps a second, whole and over each stretch between `cuts`,
/// which are beats.
fn said(c: &Chart, beats: &[f64], level: Level, word: &str, cuts: &[usize]) -> String {
    let times = onsets::slots(beats);
    let time = |at: f64| times[((at * SLOTS as f64) as usize).min(times.len() - 1)];
    let secs = |beat: usize| time(beat as f64);
    let row = |from: usize, to: usize| {
        let mut t: Vec<f64> = (c.tap.iter())
            .filter(|t| (from as f64..to as f64).contains(&t.at))
            .map(|t| time(t.at))
            .collect();
        t.sort_by(f64::total_cmp);
        let long = secs(to) - secs(from);
        let most = (0..t.len())
            .map(|i| t[i..].iter().take_while(|x| **x < t[i] + SPAN).count())
            .max()
            .unwrap_or(0);
        (t.len(), long, t.len() as f64 / long.max(1e-9), most)
    };
    let (all, last) = (cuts[0], cuts[cuts.len() - 1]);
    let (taps, long, rate, most) = row(all, last);
    let held = c.tap.iter().filter(|t| t.hold > 0.0).count();
    let mut s = format!(
        "{} {} chart, seed {}, by {}: {taps} taps over {long:.1} s, {rate:.2} a second, {held} of them held. The most in any {SPAN} s is {most}; the level's cap is {} a second.\n  {word:<5} beats      seconds          taps  a second  most in {SPAN} s\n",
        if level == Level::Easy { "An" } else { "A" },
        level.name(),
        c.seed.unwrap_or(0),
        c.made_by,
        level.cap(),
    );
    for (i, w) in cuts.windows(2).enumerate() {
        let (taps, _, rate, most) = row(w[0], w[1]);
        s.push_str(&format!(
            "  {:<5} {:<10} {:<16} {taps:<5} {rate:<9.2} {most}\n",
            i + 1,
            format!("{}-{}", w[0], w[1] - 1),
            format!("{:.2}-{:.2}", secs(w[0]), secs(w[1])),
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A song of 24 bars at two beats a second: a low onset on every
    /// beat, a middle one on every half beat, a high one on every
    /// quarter in the bars 8 to 15, and one long middle note in bar 16.
    /// Turns start on the beats 0, 32 and 64.
    fn song() -> (Vec<f64>, [Vec<f64>; 3]) {
        let beats: Vec<f64> = (0..97).map(|i| 0.5 * f64::from(i)).collect();
        let at = |slot: usize| -> [f64; 3] {
            let (bar, o) = (slot / BAR, slot % BAR);
            let on = |is: bool, strength: f64| if is { strength } else { 0.2 };
            if bar == 16 {
                return [0.2, on(o == 0, 4.0), 0.2];
            }
            [
                on(o % 4 == 0, if o == 0 { 5.0 } else { 3.0 }),
                on(o % 4 == 2, 2.8),
                on(o % 2 == 1 && (8..16).contains(&bar), 3.5),
            ]
        };
        let bands = [0, 1, 2].map(|b| (0..388).map(|slot| at(slot)[b]).collect());
        (beats, bands)
    }

    #[test]
    fn a_chart_keeps_its_levels_rules_and_is_the_same_made_twice() {
        let (beats, bands) = song();
        let sound = Sound {
            beats: &beats,
            first: 0,
            out: &[[80, 87]],
            bands: [&bands[0], &bands[1], &bands[2]],
            loudness: &[-12.0; 24],
            turns: &[0, 32, 64],
            end: 96,
        };
        let chart = |level, seed| {
            let tap = make(&sound, level, seed);
            let c = Chart {
                format: chart::FORMAT.to_owned(),
                song: String::new(),
                sha256: String::new(),
                beats: String::new(),
                beats_sha256: String::new(),
                lanes: LANES,
                level: String::new(),
                seed: None,
                made_by: String::new(),
                tap,
            };
            assert_eq!(c.fault(beats.len()), None, "{level:?}");
            c.sorted()
        };
        let levels = [Level::Easy, Level::Medium, Level::Hard].map(|l| chart(l, 7));
        for (level, taps) in [Level::Easy, Level::Medium, Level::Hard]
            .iter()
            .zip(&levels)
        {
            assert_eq!(*taps, chart(*level, 7), "{level:?}: the same made twice");
            // A turn's first beat has a tap, and the cap holds.
            for turn in [0.0, 32.0, 64.0] {
                assert!(taps.iter().any(|t| t.at == turn), "{level:?} {turn}");
            }
            let t: Vec<f64> = taps.iter().map(|t| t.at / 2.0).collect();
            assert_eq!(over(&t, (level.cap() * SPAN) as usize), None, "{level:?}");
            // Lanes step no further than the level's jump under a beat.
            for w in taps.windows(2).filter(|w| w[1].at - w[0].at < 1.0) {
                let chord = w[1].at == w[0].at;
                assert!(
                    chord || w[1].lane.abs_diff(w[0].lane) <= level.jump().max(1),
                    "{level:?} {w:?}"
                );
            }
        }
        let [easy, medium, hard] = &levels;
        assert!(easy.len() < medium.len() && medium.len() < hard.len());
        assert_ne!(
            *medium,
            chart(Level::Medium, 8),
            "another seed, another chart"
        );
        // Easy: the first and third beats, two lanes, one to a bar, and
        // two beats of rest before a turn.
        assert!(
            easy.iter()
                .all(|t| t.at % 2.0 == 0.0 && (1..=2).contains(&t.lane))
        );
        assert!(
            easy.windows(2)
                .all(|w| w[0].lane == w[1].lane || w[1].at % 4.0 == 0.0)
        );
        assert!(!easy.iter().any(|t| t.at == 30.0 || t.at == 62.0));
        // Medium: every beat and the strong halves, no quarters; a bar
        // with the bass out has its first and third beats alone; and a
        // bar is like the one before it more often than not.
        assert!(medium.iter().all(|t| t.at % 0.5 == 0.0 && t.hold == 0.0));
        let bar = |taps: &[Tap], k: usize| -> Vec<(u32, usize)> {
            (taps.iter())
                .filter(|t| (t.at / 4.0) as usize == k)
                .map(|t| ((t.at % 4.0 * 4.0) as u32, t.lane))
                .collect()
        };
        assert_eq!(bar(medium, 20).len(), 2);
        let again = (1..16)
            .filter(|k| bar(medium, *k) == bar(medium, k - 1))
            .count();
        assert!(again >= 8, "{again} bars of 15 like the one before");
        // Hard: quarters where the high band has them, the long note
        // held, and a strong low first beat on two lanes at once.
        assert!(
            hard.iter()
                .any(|t| t.at % 0.5 != 0.0 && (32.0..64.0).contains(&t.at))
        );
        assert!(
            hard.iter().any(|t| t.at == 64.0 && t.hold >= 1.0),
            "{hard:?}"
        );
        assert!(
            hard.windows(2)
                .any(|w| w[0].at == w[1].at && w[0].lane + w[1].lane == 3)
        );
    }
}
