//! `gp model refine B --against-game A`: the numbers of a remade game
//! fitted to its earlier build, both of them gp games (GitHub issue 385;
//! docs/originals.md, "A remake of an earlier build").
//!
//! The lockstep loop ([`super::lockstep`]) starts every trial from the
//! original's state, read from a console's RAM through a state mapping. An
//! earlier gp build has neither, so this is a loop of its own over `gp
//! game compare`'s runs: both games play the whole input from their
//! starts, and each number named is tried alone. What it shares with the
//! lockstep loop is the drastic values it starts from, the score (first
//! how late the first wrong frame is, then the frames wrong, then the
//! distance) and what a kept value must do:
//!
//! | Rule | Here |
//! |---|---|
//! | It helps | The values aimed at first part later, on every seed together |
//! | It harms nothing | On no seed does any compared value first part earlier, and on none are fewer frames together |
//! | Ties | The earlier build's own number first, then the least change |
//! | The code outranks a fit | A number whose evidence cites a line of code is not moved |
//!
//! It asks no shape question and starts no trial from the middle of a run.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context as _, Result, bail};
use gp_evidence::Paths;
use gp_extract::apply::{Fact, apply, at};
use gp_model::Model;
use gp_sim::Fx;
use serde_json::{Value as Json, json};

use super::lockstep::{Knob, drastic, fx_of, get, hook_knobs, in_range, knobs, less_change, with};
use super::{RefineArgs, read_model, refuse_checkout};
use crate::Outcome;
use crate::game_compare::{Apart, Track, Versus, apart, report};

/// The most rounds, unless told otherwise: a round keeps one value.
const DEFAULT_ROUNDS: u32 = 8;
/// The most values one number is tried at in a round.
const TRIES: usize = 80;
/// How many of the best trials a round holds to the rest, as the lockstep
/// loop does.
const CHECKED: usize = 4;

/// How one seed's two runs stand: each pair's, and the frames on which no
/// pair is apart.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Standing {
    pairs: Vec<Apart>,
    together: usize,
}

/// Best first: how late the first wrong frame is over the seeds, then the
/// frames wrong, then how far.
type Score = (Reverse<usize>, usize, i128);

struct Bench<'a> {
    v: &'a Versus,
    original: Vec<Track>,
    /// The pairs fitted to.
    aim: Vec<usize>,
}

impl Bench<'_> {
    fn standings(&self, b: &[Track]) -> Vec<Standing> {
        self.original
            .iter()
            .zip(b)
            .map(|(a, b)| {
                let pairs = (0..self.v.pairs.len()).map(|i| apart(a, b, i)).collect();
                let together = crate::game_compare::together(a, b);
                Standing { pairs, together }
            })
            .collect()
    }

    fn trial(&self, m: &Model) -> Result<Vec<Standing>> {
        let source = self.v.b.with(m)?;
        Ok(self.standings(&self.v.tracks(&self.v.b, &source)?))
    }

    fn score(&self, s: &[Standing]) -> Score {
        let never = self.v.shared.len() + 1;
        let aimed = |s: &Standing| self.aim.iter().map(|i| s.pairs[*i]).collect::<Vec<_>>();
        let mut out = (Reverse(0), 0, 0);
        for s in s {
            let p = aimed(s);
            out.0.0 += p.iter().filter_map(|p| p.first).min().unwrap_or(never);
            out.1 += p.iter().map(|p| p.frames).sum::<usize>();
            out.2 += p.iter().map(|p| p.distance).sum::<i128>();
        }
        out
    }

    /// Why `now` is worse than `was` on some seed, if it is.
    fn worse(&self, now: &[Standing], was: &[Standing]) -> Option<String> {
        for ((n, w), seed) in now.iter().zip(was).zip(&self.v.seeds) {
            for ((n, w), pair) in n.pairs.iter().zip(&w.pairs).zip(&self.v.pairs) {
                let earlier = match (n.first, w.first) {
                    (Some(n), Some(w)) => n < w,
                    (n, w) => n.is_some() && w.is_none(),
                };
                if earlier {
                    return Some(format!(
                        "{} would first part at frame {} on seed {seed}, {}",
                        pair.name(),
                        n.first.unwrap_or_default(),
                        w.first.map_or_else(
                            || "and never does now".to_owned(),
                            |w| format!("now {w}")
                        )
                    ));
                }
            }
            if n.together < w.together {
                return Some(format!(
                    "{} frames would be together on seed {seed}, now {}",
                    n.together, w.together
                ));
            }
        }
        None
    }
}

/// A number named, and the earlier build's own value for it.
struct Number {
    knob: Knob,
    own: Option<Fx>,
}

/// The number at `path` of the remake's model: as a mechanic of gp's
/// catalogue or a hook declares it, else a whole number when it is
/// written as one.
fn number(v: &Versus, model: &Model, tree: &toml::Value, path: &str) -> Result<Knob> {
    let catalog = gp_interp::mechanics::catalog(model, v.b.exts());
    let all: Vec<&str> = catalog.mechanics.iter().map(|m| m.name).collect();
    let mut known = knobs(&catalog, tree, &all, "");
    for e in model.entities.keys() {
        known.extend(hook_knobs(model, &catalog, tree, &format!("entities.{e}")));
    }
    if let Some(k) = known.into_iter().find(|k| k.path == path) {
        return Ok(k);
    }
    let at = get(tree, path).with_context(|| format!("the remake's model has no {path}"))?;
    let value = fx_of(at).with_context(|| format!("{path} is {at}, which is no number"))?;
    Ok(Knob {
        mechanic: String::new(),
        path: path.to_owned(),
        value,
        unit: String::new(),
        whole: at.is_integer(),
        range: String::new(),
    })
}

struct Tried {
    score: Score,
    standings: Vec<Standing>,
}

/// `n` tried from the model `tree` as it stands (`now`): the earlier
/// build's own value, the drastic ones, then the gaps on either side of
/// the best halved until it is exact or nothing is left between.
fn search(bench: &Bench, n: &Number, tree: &toml::Value, now: &[Standing]) -> BTreeMap<i64, Tried> {
    let k = &n.knob;
    let mut tried: BTreeMap<i64, Tried> = BTreeMap::new();
    tried.insert(
        k.value.raw(),
        Tried {
            score: bench.score(now),
            standings: now.to_vec(),
        },
    );
    // A value the model or the module refuses is no candidate.
    let mut refused = std::collections::BTreeSet::new();
    let mut eval = |tried: &mut BTreeMap<i64, Tried>, raw: i64| -> bool {
        let v = Fx::from_raw(raw);
        if tried.contains_key(&raw) || refused.contains(&raw) || !in_range(&k.range, v) {
            return false;
        }
        match with(tree, &k.path, v).and_then(|m| bench.trial(&m)) {
            Ok(standings) => {
                tried.insert(
                    raw,
                    Tried {
                        score: bench.score(&standings),
                        standings,
                    },
                );
                true
            }
            Err(_) => {
                refused.insert(raw);
                false
            }
        }
    };
    if let Some(own) = n.own {
        eval(&mut tried, own.raw());
    }
    if exact(best(&tried, n)) {
        return tried;
    }
    for (_, v) in drastic(k) {
        eval(&mut tried, v.raw());
    }
    let step = if k.whole { 1i64 << 16 } else { 1 };
    while tried.len() < TRIES && !exact(best(&tried, n)) {
        let at = best(&tried, n).0;
        let below = tried.range(..at).next_back().map(|(r, _)| *r);
        let above = tried.range(at + 1..).next().map(|(r, _)| *r);
        // Past the end of what was tried, as far again as the gap behind.
        let next = [
            below.map_or_else(
                || above.map(|a| at.saturating_sub(a.saturating_sub(at))),
                |b| Some(b + (at - b) / 2),
            ),
            above.map_or_else(
                || below.map(|b| at.saturating_add(at.saturating_sub(b))),
                |a| Some(at + (a - at) / 2),
            ),
        ];
        let mut more = false;
        for raw in next.into_iter().flatten() {
            more |= eval(&mut tried, raw.div_euclid(step) * step);
        }
        if !more {
            break;
        }
    }
    tried
}

fn exact((_, t): (i64, &Tried)) -> bool {
    t.score.1 == 0
}

/// Whether `a` is chosen before `b` when both score the same.
fn before(n: &Number, a: i64, b: i64) -> bool {
    let own = |r: i64| n.own.is_some_and(|o| o.raw() == r);
    let old = n.knob.value;
    match (own(a), own(b)) {
        (true, false) => true,
        (false, true) => false,
        _ => less_change(Fx::from_raw(a), old, Fx::from_raw(b), old),
    }
}

fn best<'a>(tried: &'a BTreeMap<i64, Tried>, n: &Number) -> (i64, &'a Tried) {
    let mut it = tried.iter();
    let (r, t) = it.next().expect("the value it has is tried");
    let mut out = (*r, t);
    for (r, t) in it {
        if t.score < out.1.score || (t.score == out.1.score && before(n, *r, out.0)) {
            out = (*r, t);
        }
    }
    out
}

/// `gp model refine GAME --against-game A`.
pub(super) fn run(a: &RefineArgs, original: &Path, paths: &Paths) -> Result<Outcome> {
    let dir = a.model.clone().unwrap_or_else(|| a.game.clone());
    refuse_checkout(&dir)?;
    let frames = match a.frames.as_str() {
        "1.." => None,
        n => Some(n.parse::<usize>().with_context(|| {
            format!("--frames {n}: with --against-game, how many frames to play")
        })?),
    };
    let v = Versus::open((original, &dir), &a.play, frames, paths)?;
    fit(&v, &dir, &a.numbers, &a.values, a.rounds)
}

/// The loop, on the two games as opened: writes `dir`'s model.
fn fit(
    v: &Versus,
    dir: &Path,
    numbers: &[String],
    values: &[String],
    rounds: Option<u32>,
) -> Result<Outcome> {
    let mut aim = Vec::new();
    for p in values {
        let i = v
            .pairs
            .iter()
            .position(|x| x.b == *p || x.a == *p)
            .with_context(|| {
                let all: Vec<String> = v.pairs.iter().map(|p| p.name()).collect();
                format!("--value {p} isn't compared; these are: {}", all.join(", "))
            })?;
        aim.push(i);
    }
    if aim.is_empty() {
        aim = (0..v.pairs.len()).collect();
    }
    let bench = Bench {
        v,
        original: v.tracks_a()?,
        aim,
    };
    let own_tree: toml::Value = toml::from_str(&read_model(&v.a.dir)?.0)?;
    let first = v.tracks_b()?;
    let mut now = bench.standings(&first);
    let was = report(v, &bench.original, &first);
    let mut lines = Vec::new();
    let mut kept: Vec<Json> = Vec::new();
    let mut notes: Vec<Json> = Vec::new();
    for round in 1..=rounds.unwrap_or(DEFAULT_ROUNDS) {
        if bench.score(&now).1 == 0 {
            break;
        }
        notes.clear();
        let (text, model) = read_model(dir)?;
        let tree: toml::Value = toml::from_str(&text)?;
        // Every number's trials, and the best of each.
        let mut found: Vec<(Number, BTreeMap<i64, Tried>)> = Vec::new();
        for given in numbers {
            let (path, theirs) = given.split_once('=').unwrap_or((given, given));
            let knob = number(v, &model, &tree, path)?;
            if let Some(code) = crate::solve::code_cited(&model, path) {
                notes.push(json!({"number": path, "says": format!("not moved: the game's code gives it ({})", code.join(", "))}));
                continue;
            }
            let own = get(&own_tree, theirs).and_then(fx_of);
            if own.is_none() && theirs != path {
                bail!("the earlier build's model has no number {theirs}");
            }
            let n = Number { knob, own };
            let tried = search(&bench, &n, &tree, &now);
            found.push((n, tried));
        }
        let start = bench.score(&now);
        let mut order: Vec<(usize, i64, &Tried)> = found
            .iter()
            .enumerate()
            .flat_map(|(i, (_, tried))| tried.iter().map(move |(r, t)| (i, *r, t)))
            .filter(|(_, _, t)| t.score.0 < start.0)
            .collect();
        order.sort_by(|x, y| {
            x.2.score.cmp(&y.2.score).then_with(|| {
                let own =
                    |c: &(usize, i64, &Tried)| found[c.0].0.own.is_some_and(|o| o.raw() == c.1);
                own(y).cmp(&own(x)).then_with(|| {
                    let old = |c: &(usize, i64, &Tried)| found[c.0].0.knob.value;
                    let (vx, vy) = (Fx::from_raw(x.1), Fx::from_raw(y.1));
                    if less_change(vx, old(x), vy, old(y)) {
                        std::cmp::Ordering::Less
                    } else if less_change(vy, old(y), vx, old(x)) {
                        std::cmp::Ordering::Greater
                    } else {
                        std::cmp::Ordering::Equal
                    }
                })
            })
        });
        for (i, (n, tried)) in found.iter().enumerate() {
            let says = if tried.values().all(|t| t.standings == now) {
                "moves nothing compared, at any value tried".to_owned()
            } else if let Some((_, r, t)) = order.iter().find(|c| c.0 == i) {
                match bench.worse(&t.standings, &now) {
                    Some(why) => format!("best at {}, not kept: {why}", Fx::from_raw(*r)),
                    None => format!("best at {}", Fx::from_raw(*r)),
                }
            } else {
                "no value tried makes them part later".to_owned()
            };
            notes.push(json!({"number": n.knob.path, "value": n.knob.value.to_string(), "tried": tried.len() - 1, "says": says}));
        }
        let Some(&(i, raw, t)) = order
            .iter()
            .take(CHECKED)
            .find(|c| bench.worse(&c.2.standings, &now).is_none())
        else {
            break;
        };
        let (n, tried) = &found[i];
        let new = Fx::from_raw(raw);
        let ties: Vec<String> = tried
            .iter()
            .filter(|(r, x)| **r != raw && x.score == t.score)
            .map(|(r, _)| Fx::from_raw(*r).to_string())
            .collect();
        let own = n.own == Some(new);
        let (split, left) = (start.1, t.score.1);
        let frames = v.shared.len();
        let fact = Fact {
            path: n.knob.path.clone(),
            value: new.to_string(),
            source: "observed",
            confidence: 90,
            note: format!(
                "Fitted by gp model refine --against-game to the earlier build {} over {frames} frames ({}): {split} frames apart before (a value on a frame) and {left} after{}",
                v.a.name(),
                match v.seeds.as_slice() {
                    [one] => format!("seed {one}"),
                    many => format!("{} seeds", many.len()),
                },
                if own {
                    "; the earlier build's own number"
                } else {
                    ""
                }
            ),
            refs: vec![
                at(format!("earlier build {}", v.a.name())),
                at(format!("frames 0-{frames}")),
            ],
        };
        let new_text = apply(&text, &[fact]).map_err(anyhow::Error::msg)?;
        gp_model::parts::write_text(dir, &new_text)?;
        lines.push(format!(
            "round {round}: {} {} -> {new}{}: {split} frames apart before, {left} after{}",
            n.knob.path,
            n.knob.value,
            if own {
                " (the earlier build's own)"
            } else {
                ""
            },
            if ties.is_empty() {
                String::new()
            } else {
                format!("; the same at {}", ties.join(", "))
            }
        ));
        eprintln!("{}", lines[lines.len() - 1]);
        kept.push(json!({
            "round": round,
            "number": n.knob.path,
            "old": n.knob.value.to_string(),
            "new": new.to_string(),
            "own": own,
            "ties": ties,
            "apart": {"before": split, "after": left},
        }));
        now = t.standings.clone();
    }
    if kept.is_empty() {
        lines.push("nothing written".into());
    }
    let done = bench.score(&now).1 == 0;
    if !done {
        for n in &notes {
            lines.push(format!(
                "{}: {}",
                n["number"].as_str().unwrap_or(""),
                n["says"].as_str().unwrap_or("")
            ));
        }
    }
    let (_, model) = read_model(dir)?;
    let after = report(v, &bench.original, &v.tracks(&v.b, &v.b.with(&model)?)?);
    lines.push(after.text);
    Ok(Outcome {
        json: json!({
            "ok": done,
            "model": dir,
            "written": kept,
            "numbers": notes,
            "before": was.json,
            "after": after.json,
        }),
        text: lines.join("\n"),
        exit: u8::from(!done),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_compare::PlayArgs;
    use crate::game_compare::tests::copy;

    fn refine(
        a: &Path,
        b: &Path,
        play: &PlayArgs,
        numbers: &[&str],
        values: &[&str],
    ) -> Result<Outcome> {
        let home = tempfile::tempdir().unwrap();
        let paths = crate::test_paths(home.path());
        let v = Versus::open_how((a, b), play, None, &paths, true)?;
        let own = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        fit(&v, b, &own(numbers), &own(values), None)
    }

    fn play() -> PlayArgs {
        PlayArgs {
            baseline: Some("main".into()),
            maps: vec!["entities.drifter[0].x=entities.drifter[0].x".into()],
            seeds: 1,
            ..PlayArgs::default()
        }
    }

    const WALL: &str = "entities.drifter.ext_params.wall";

    /// The number changed on purpose is put back, and the two then play
    /// the same: from the earlier build's own number, and from the curve
    /// alone when that build has no number by the name.
    #[test]
    fn a_number_is_fitted_back_to_the_earlier_build() {
        let t = tempfile::tempdir().unwrap();
        let a = copy(&t.path().join("a"), &[]);
        let b = copy(&t.path().join("b"), &[("wall = 240", "wall = 200")]);
        let o = refine(&a, &b, &play(), &[WALL], &[]).unwrap();
        assert_eq!((o.exit, &o.json["ok"]), (0, &json!(true)), "{}", o.text);
        assert_eq!(o.json["written"][0]["new"], json!("240"));
        assert_eq!(o.json["written"][0]["own"], json!(true));
        let (_, m) = read_model(&b).unwrap();
        let e = &m.evidence[WALL];
        assert_eq!(e.source, gp_model::model::Source::Observed);

        // The curve alone finds it: the search is given no value of A's.
        let c = copy(&t.path().join("c"), &[("wall = 240", "wall = 200")]);
        let home = tempfile::tempdir().unwrap();
        let paths = crate::test_paths(home.path());
        let v = Versus::open_how((&a, &c), &play(), None, &paths, true).unwrap();
        let bench = Bench {
            v: &v,
            original: v.tracks_a().unwrap(),
            aim: vec![0],
        };
        let (text, model) = read_model(&c).unwrap();
        let tree: toml::Value = toml::from_str(&text).unwrap();
        let n = Number {
            knob: number(&v, &model, &tree, WALL).unwrap(),
            own: None,
        };
        let now = bench.standings(&v.tracks_b().unwrap());
        let tried = search(&bench, &n, &tree, &now);
        let (raw, t) = best(&tried, &n);
        assert_eq!(
            (Fx::from_raw(raw).to_string(), t.score.1),
            ("240".into(), 0)
        );
    }

    /// A number that moves nothing compared is said and not written, and
    /// one that would spoil another value is not kept.
    #[test]
    fn what_does_not_help_is_not_written() {
        let t = tempfile::tempdir().unwrap();
        let a = copy(&t.path().join("a"), &[]);
        let b = copy(&t.path().join("b"), &[("wall = 240", "wall = 200")]);
        let was = read_model(&b).unwrap().0;
        let jump = "entities.player.jump.gravity";
        let o = refine(&a, &b, &play(), &[jump], &[]).unwrap();
        assert_eq!((o.exit, &o.json["written"]), (1, &json!([])), "{}", o.text);
        assert!(o.text.contains("moves nothing compared"), "{}", o.text);
        assert_eq!(read_model(&b).unwrap().0, was);
        let e = refine(&a, &b, &play(), &[WALL], &["counters.hits"]);
        assert!(e.err().unwrap().to_string().contains("isn't compared"));
    }
}
