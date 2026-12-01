//! `gp reach --window` and `--diff-*` on an arcade romset: what both Z80s
//! did over a window of frames or a set of clips, by routine of the code
//! map (crate::code_z80::CodeMap), and what one side ran that the other
//! didn't, in reach_window.rs's report, which reads both CPUs' routines
//! as [`crate::trace::Step`]s ([`Maps::code`]).
//!
//! What maps from the NES: a side's clips run from power-on on gp-arcade
//! with its levels watching the window's frames (crate::code_z80::run_clips;
//! no store of counted windows, so every window is counted now); one code
//! map per CPU, from both sides' runs, names the routines both sides are
//! read by; a routine is named `main:5FAC` or `sound:0276` and its element
//! column says why it is one (called, restart, interrupt handler, jp (..)
//! target, reset). A conditional's ways are its edges: a jump, call, return
//! or `djnz` loop taken, or a fall.
//!
//! `--diff-reach` and `--cites` stay the NES's: an arcade `gp reach
//! --write` holds counts by chip, not instruction starts, and the
//! templates' cite index reads addresses from $8000 up (the NES's program),
//! where the MCR program is 0000-DFFF.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Result, bail};
use gp_arcade::Romset;
use gp_arcade::levels::{EdgeKind, Levels};
use gp_evidence::Paths;

use crate::Outcome;
use crate::code::{Window, parse_window, select};
use crate::code_z80::{CPUS, CodeMap};
use crate::reach::ReachArgs;
use crate::reach_window::{Code, Routine, Side, Ways, diff_report, report};

/// An instruction: its CPU (0 main, 1 sound) and address.
type At = (usize, u16);

/// An instruction's address as a Step names it: the CPU above the CPU's
/// address.
fn step_at(at: At) -> u32 {
    ((at.0 as u32) << 16) | u32::from(at.1)
}

fn name(v: u32) -> String {
    format!("{}:{:04X}", CPUS[(v >> 16) as usize], v as u16)
}

/// The end of a span: the address alone, its CPU named at its start.
fn span_end(v: u32) -> String {
    format!("{:04X}", v as u16)
}

/// What the levels say each instruction did.
fn ran_of(levels: &Levels) -> BTreeMap<u32, Ways> {
    let mut out = BTreeMap::new();
    for (c, lv) in levels.cpus.iter().enumerate() {
        for pc in lv.starts.keys() {
            out.insert(step_at((c, *pc)), Ways::default());
        }
        for (from, _, kind) in lv.edges.keys() {
            let s: &mut Ways = out.entry(step_at((c, *from))).or_default();
            match kind {
                EdgeKind::Fall => s.fell += 1,
                EdgeKind::Jump | EdgeKind::Loop | EdgeKind::Call | EdgeKind::Return => {
                    s.taken += 1;
                }
                _ => {}
            }
        }
    }
    out
}

/// A side of clips: the sets, the clips picked and the window.
fn clip_side(
    set: &Romset,
    sets: &[PathBuf],
    only: &[String],
    w: Window,
    a: &ReachArgs,
    paths: &Paths,
) -> Result<(Side, Levels)> {
    let t0 = Instant::now();
    let clips = if sets.is_empty() {
        a.starts.with_platform(&[], paths, true)?
    } else {
        crate::reach::clip_inputs(sets, paths)?
    };
    let clips = select(clips, only)?;
    let levels = crate::code_z80::run_clips(set, &clips, (w.first, w.last))?;
    let names: Vec<&str> = clips.iter().map(|c| c.id.as_str()).collect();
    let shown = if names.len() <= 4 {
        names.join(", ")
    } else {
        format!("{}, ... ({} in all)", names[..3].join(", "), names.len())
    };
    let label = format!(
        "{} clips ({shown}), {}, {} frames ({} counted now, 0 from the store, {:.1} s)",
        clips.len(),
        w.text(),
        levels.watched,
        clips.len(),
        t0.elapsed().as_secs_f64()
    );
    Ok((
        Side {
            label,
            ran: ran_of(&levels),
            counted: true,
            frames: Some(levels.watched),
        },
        levels,
    ))
}

/// Both CPUs' code maps, from every side's runs.
struct Maps {
    maps: Vec<CodeMap>,
}

impl Maps {
    fn of(set: &Romset, sides: &[&Levels]) -> Self {
        let mut merged = Levels::default();
        for l in sides {
            for (into, from) in merged.cpus.iter_mut().zip(&l.cpus) {
                for (k, v) in &from.starts {
                    into.starts.entry(*k).or_insert(*v);
                }
                for (k, v) in &from.edges {
                    into.edges.entry(*k).or_insert(*v);
                }
            }
        }
        Self {
            maps: (0..2)
                .map(|c| CodeMap::of(set, c, Some(&merged.cpus[c])))
                .collect(),
        }
    }

    /// The Step at an instruction the code map holds.
    fn step(&self, at: At) -> Option<crate::trace::Step> {
        let m = &self.maps[at.0];
        let i = m.insns.get(&at.1)?;
        Some(crate::trace::of_z80(at.0, at.1, i, &m.rom))
    }

    /// Both CPUs' routines, the main CPU's first, each with its
    /// instructions up to the next routine, as the report reads them.
    fn code(&self) -> Code<'_> {
        let mut routines = Vec::new();
        for (c, m) in self.maps.iter().enumerate() {
            for (&at, why) in &m.routines {
                let end = m
                    .routines
                    .range(at.saturating_add(1)..)
                    .next()
                    .map_or(0x1_0000, |(a, _)| u32::from(*a));
                let body = m
                    .insns
                    .range(at..)
                    .take_while(|(pc, _)| u32::from(**pc) < end)
                    .map(|(pc, i)| {
                        (
                            step_at((c, *pc)),
                            Some(crate::trace::of_z80(c, *pc, i, &m.rom)),
                        )
                    })
                    .collect();
                routines.push(Routine {
                    name: name(step_at((c, at))),
                    element: (*why).to_owned(),
                    at: step_at((c, at)),
                    body,
                });
            }
        }
        Code {
            routines,
            step_at: Box::new(|v| self.step(((v >> 16) as usize, v as u16))),
            outside: Box::new(|v| self.step(((v >> 16) as usize, v as u16)).is_none()),
            name,
            span_end,
            element_width: 18,
        }
    }
}

/// The addresses the templates cite, by the main CPU's routine that holds
/// them (one of its instructions covers the address).
type Cites = BTreeMap<At, Vec<u16>>;

/// The templates' cites placed in the main CPU's code map: the sound CPU's
/// program has its own addresses, which a template's `$XXXX` can't tell
/// from the main CPU's, so only the main CPU's routines are cited.
fn cites_in(maps: &Maps, idx: &crate::template_cites::Index) -> Cites {
    let m = &maps.maps[0];
    let mut out = Cites::new();
    for &a in idx.keys() {
        let Some((&at, _)) = m.routines.range(..=a).next_back() else {
            continue;
        };
        let covered = m
            .insns
            .range(..=a)
            .next_back()
            .is_some_and(|(pc, i)| u32::from(a) < u32::from(*pc) + u32::from(i.len));
        let end = m
            .routines
            .range(at.saturating_add(1)..)
            .next()
            .map_or(0x1_0000, |(n, _)| u32::from(*n));
        if covered && u32::from(a) < end {
            out.entry((0, at)).or_default().push(a);
        }
    }
    out
}

/// The cites by the index of their routine in the report's code.
fn cites_by_index(code: &Code, cites: &Cites) -> crate::reach_window::Cites {
    cites
        .iter()
        .filter_map(|(at, v)| {
            let i = code.routines.iter().position(|r| r.at == step_at(*at))?;
            Some((i, v.clone()))
        })
        .collect()
}

/// `gp reach --window`/`--diff-*` on a romset's bytes.
pub(crate) fn run(rom: &[u8], a: &ReachArgs, paths: &Paths) -> Result<Outcome> {
    if a.diff_reach.is_some() {
        bail!(
            "--diff-reach reads an NES gp reach's instruction starts; an arcade gp reach --write holds counts by chip, so diff two sets of clips with --diff-clip or --diff-window"
        );
    }
    let set = Romset::from_zip(rom).map_err(|e| anyhow::anyhow!("{e}"))?;
    let w_a = match &a.window {
        Some(s) => parse_window(s)?,
        None => Window::WHOLE,
    };
    let (side_a, lv_a) = clip_side(&set, &a.clips, &a.only, w_a, a, paths)?;
    let diff = !a.diff_clips.is_empty() || !a.diff_only.is_empty() || a.diff_window.is_some();
    let b = if diff {
        let own = !a.diff_clips.is_empty();
        let sets = if own { &a.diff_clips } else { &a.clips };
        let only = if own || !a.diff_only.is_empty() {
            &a.diff_only
        } else {
            &a.only
        };
        let w = match &a.diff_window {
            Some(s) => parse_window(s)?,
            None if own => Window::WHOLE,
            None => w_a,
        };
        Some(clip_side(&set, sets, only, w, a, paths)?)
    } else {
        None
    };
    let all: Vec<&Levels> = std::iter::once(&lv_a)
        .chain(b.as_ref().map(|(_, l)| l))
        .collect();
    let maps = Maps::of(&set, &all);
    let code = maps.code();
    let cites = if a.cites.is_empty() {
        None
    } else {
        let idx = crate::template_cites::index_romset(&a.cites, &set)?;
        Some(cites_by_index(&code, &cites_in(&maps, &idx)))
    };
    let (text, doc) = match &b {
        None => report(&code, &side_a, cites.as_ref()),
        Some((side_b, _)) => diff_report(&code, &side_a, side_b, cites.as_ref()),
    };
    Ok(Outcome::ok(doc, text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reach_window::rows;

    /// The templates' cites on a made-up program (gp_arcade::testrom::busy,
    /// no game's bytes): an address inside the reset routine's code is
    /// cited there; one in RAM, or past the code, is in no routine.
    #[test]
    fn a_cite_is_placed_in_the_main_cpu_s_routine() {
        let set = gp_arcade::testrom::busy();
        let maps = Maps {
            maps: (0..2).map(|c| CodeMap::of(&set, c, None)).collect(),
        };
        let mut idx = crate::template_cites::Index::new();
        for a in [0x0009u16, 0xe001, 0x7000] {
            idx.entry(a)
                .or_default()
                .insert(("cab/ext/src/lib.rs".into(), 1));
        }
        let c = cites_in(&maps, &idx);
        let all: Vec<u16> = c.values().flatten().copied().collect();
        assert_eq!(all, vec![0x0009], "{c:?}");
        assert_eq!(c.keys().next().map(|k| k.0), Some(0));
    }

    /// On a made-up game's zip (gp_arcade::testrom::made_up_game, in
    /// attract mode for its first 100 frames and in play after): an idle
    /// run's later frames, by routine, hold the interrupt handler and the
    /// sound CPU's routines, and against its first frames the diff names
    /// what only one side ran.
    #[test]
    fn a_window_reads_by_routine_of_both_cpus() {
        use crate::reach::ClipInput;
        let zip = gp_arcade::testrom::known_made_up_game("madeupwindow");
        let set = Romset::from_zip(&zip).unwrap();
        let clip = ClipInput {
            set: "t".into(),
            id: "idle".into(),
            power_on: Default::default(),
            inputs: vec![Default::default(); 240],
        };
        let late =
            crate::code_z80::run_clips(&set, std::slice::from_ref(&clip), (200, 240)).unwrap();
        let early = crate::code_z80::run_clips(&set, &[clip], (1, 20)).unwrap();
        assert_eq!(late.watched, 41);
        let side = |l: &Levels| Side {
            label: String::new(),
            ran: ran_of(l),
            counted: true,
            frames: Some(l.watched),
        };
        let maps = Maps::of(&set, &[&late, &early]);
        let code = maps.code();
        let (rows, outside) = rows(&code, &side(&late).ran);
        assert!(outside.is_empty());
        assert!(
            rows.keys()
                .any(|i| code.routines[*i].element == "interrupt handler")
        );
        assert!(
            rows.keys().any(|i| code.routines[*i].at >> 16 == 1),
            "the sound CPU's routines"
        );
        let (text, doc) = diff_report(&code, &side(&late), &side(&early), None);
        assert!(text.starts_with("A: "), "{text}");
        assert!(
            !doc["a_not_b"]["routines_only"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
}
