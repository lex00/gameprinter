//! `gp game compare A B`: two gp games played on the same input through
//! their modules, and the first frame each named value parts (GitHub issue
//! 385; docs/originals.md, "A remake of an earlier build"). A is the
//! original to match, an earlier build of the game; B is the remake. No
//! ROM is involved.
//!
//! | What | How |
//! |---|---|
//! | Values | `level`, each rule's state and each counter both games have by one name, and the pairs `--map` or a map file names |
//! | Input | Scripted holds, an input log or a frames file (what the screen page keeps of a person's play), or a baseline of either game, after a lead of each game's own |
//! | Chance | Both games' generator is set to the same seed at power-on and again where the shared input starts; `--seeds N` runs N seeds |
//!
//! `gp model refine B --against-game A` ([`crate::refine::against_game`])
//! fits B's numbers with the same runs.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail};
use gp_evidence::{InputLog, Paths};
use gp_interp::baseline::{self, ModelBaseline};
use gp_interp::mapping::show;
use gp_model::Model;
use gp_runtime::{InputFrame, QueryValues as _, Runtime as _, Value};
use serde_json::{Value as Json, json};

use crate::Outcome;
use crate::hosted::Source;

#[derive(clap::Args)]
pub struct CompareArgs {
    /// The original to match: an earlier build's folder, holding model.toml
    pub a: PathBuf,
    /// The remake's folder, holding model.toml
    pub b: PathBuf,
    /// How many frames of the shared input to play (default: the input's
    /// own length). Past the input's end nothing is held. Needed with
    /// --hold
    #[arg(long, value_name = "N")]
    pub frames: Option<usize>,
    #[command(flatten)]
    pub play: PlayArgs,
}

/// What two games are played on, and which values are held to each other:
/// `gp game compare`'s, and `gp model refine --against-game`'s.
#[derive(clap::Args, Debug, Clone, Default)]
pub struct PlayArgs {
    /// Buttons, an axis or the pointer held over frames of the shared
    /// input, as gp input-log generate takes them: `right+b@10-60`,
    /// `left_x=52@10-60`, `press=120,88@30-34`. Repeatable
    #[arg(long = "hold", value_name = "SPAN", conflicts_with_all = ["input", "baseline"])]
    pub holds: Vec<String>,
    /// An input log, or a frames file (`gp-frames`): what a person played
    /// of a game's model, as the screen page keeps it beside a video or a
    /// report, and what gp interp run --frames writes
    #[arg(long, value_name = "FILE", conflicts_with = "baseline")]
    pub input: Option<PathBuf>,
    /// A baseline of either game: its file, or its name in A's baselines/,
    /// else B's. Each game that has the baseline's level starts there
    #[arg(long, value_name = "NAME|FILE")]
    pub baseline: Option<String>,
    /// Two names for one value, A's path then B's:
    /// `counters.lives=counters.hearts`. A path is one gp interp run
    /// prints; `entities.KIND` is how many of that kind are there.
    /// Repeatable
    #[arg(long = "map", value_name = "A_PATH=B_PATH")]
    pub maps: Vec<String>,
    /// A TOML file whose [map] table holds such pairs:
    /// `"counters.lives" = "counters.hearts"`
    #[arg(long, value_name = "FILE")]
    pub map_file: Option<PathBuf>,
    /// What A plays alone before the shared input, such as a title screen
    /// B has not: a number is its frames, a span is held in them
    /// (`--lead-a 90 --lead-a start@30-34`)
    #[arg(long, value_name = "FRAMES|SPAN")]
    pub lead_a: Vec<String>,
    /// What B plays alone before the shared input, as --lead-a
    #[arg(long, value_name = "FRAMES|SPAN")]
    pub lead_b: Vec<String>,
    /// The seed both games' random draws start from, set at power-on and
    /// again where the shared input starts. 0 is every game's own
    #[arg(long, default_value_t = 0, value_name = "SEED")]
    pub seed: u64,
    /// Play this many seeds, SEED on, and say for each value how many
    /// part and how its end is spread
    #[arg(long, default_value_t = 1, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    pub seeds: u32,
}

/// One of the two games, ready to run.
pub(crate) struct Side {
    /// `A` or `B`.
    pub label: &'static str,
    pub dir: PathBuf,
    source: Source,
    /// The level it starts at in place of its own, a baseline's.
    level: Option<String>,
    lead: Vec<InputFrame>,
}

/// Opens the game in `dir` as the tools do: its hook crate's module is
/// built when missing. The assets of a game whose template is written by
/// hand are built from its files as they are now, into a folder of this
/// call alone: two copies of one game name one source, and
/// `$GP_HOME/work/assets/SOURCE` holds only one of them.
fn source_of(dir: &Path, paths: &Paths, native: bool) -> Result<Source> {
    let open = |assets: Option<&Path>| -> Result<Source> {
        let (s, _) = if native {
            Source::open_dir_native(dir, assets, paths)?
        } else {
            Source::open_dir(dir, assets, paths, None)?
        };
        Ok(s)
    };
    let own = dir.join("assets");
    if own.join("assets.toml").is_file() {
        return open(Some(&own));
    }
    if !dir.join(gp_assets::authored::AUTHORED_FILE).is_file() {
        return open(None);
    }
    let built = gp_assets::authored::Authored::load(dir)
        .and_then(|a| a.build())
        .map_err(|e| anyhow!("{e}"))?;
    let map = gp_assets::AssetMap::parse(&built.map_text).context("the built asset map")?;
    let (files, _) = gp_assets::lift(&built.image, &map, &built.map_text)?;
    let tmp = tempfile::tempdir()?;
    for f in &files {
        let to = tmp.path().join(&f.name);
        if let Some(p) = to.parent() {
            fs::create_dir_all(p)?;
        }
        fs::write(&to, &f.bytes)?;
    }
    open(Some(tmp.path()))
}

/// Both games and the input, ready to run: what the command and the
/// refinement share.
pub(crate) struct Versus {
    pub a: Side,
    pub b: Side,
    pub shared: Vec<InputFrame>,
    pub seeds: Vec<u64>,
    pub pairs: Vec<Pair>,
    /// What isn't compared: a path and why.
    pub left_out: Vec<(String, String)>,
    pub only_a: Vec<String>,
    pub only_b: Vec<String>,
}

/// Two paths held to each other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pair {
    pub a: String,
    pub b: String,
}

impl Pair {
    pub fn name(&self) -> String {
        if self.a == self.b {
            self.a.clone()
        } else {
            format!("{} = {}", self.a, self.b)
        }
    }
}

/// The frames of a lead: its number, and the spans held in them.
fn lead(given: &[String], flag: &str) -> Result<Vec<InputFrame>> {
    let mut frames = None;
    let mut spans = Vec::new();
    for g in given {
        match g.parse::<usize>() {
            Ok(n) if frames.is_none() => frames = Some(n),
            Ok(_) => bail!("{flag} is given two numbers of frames"),
            Err(_) => spans.push(g.as_str()),
        }
    }
    let Some(n) = frames else {
        if spans.is_empty() {
            return Ok(Vec::new());
        }
        bail!("{flag} holds buttons in no frames: give their number too, as {flag} 90");
    };
    let log = gp_evidence::input_log::generate(n, &spans).map_err(|e| anyhow!("{flag}: {e}"))?;
    Ok(crate::run::frames(&log))
}

/// The shared input, and the level a baseline starts at.
fn input_of(
    play: &PlayArgs,
    frames: Option<usize>,
    dirs: [&Path; 2],
) -> Result<(Vec<InputFrame>, Option<String>)> {
    let log = |l: &InputLog| crate::run::frames(l);
    let (mut inputs, level) = if let Some(f) = &play.input {
        let text = fs::read_to_string(f).with_context(|| format!("reading {}", f.display()))?;
        let inputs = if gp_runtime::frames::is_frames(&text) {
            gp_runtime::frames::parse(&text).map_err(|e| anyhow!("{}: {e}", f.display()))?
        } else {
            log(&InputLog::parse(&text).map_err(|e| anyhow!("{}: {e}", f.display()))?)
        };
        (inputs, None)
    } else if let Some(name) = &play.baseline {
        let given = PathBuf::from(name);
        let file = std::iter::once(given)
            .chain(
                dirs.iter()
                    .map(|d| d.join(baseline::DIR).join(format!("{name}.toml"))),
            )
            .find(|p| p.is_file())
            .with_context(|| {
                format!("no baseline {name}: not a file, and in neither game's baselines/")
            })?;
        let b = ModelBaseline::load(&file).map_err(|e| anyhow!("{e}"))?;
        (log(&b.input().map_err(|e| anyhow!("{e}"))?), Some(b.level))
    } else {
        let n = frames.context(
            "give the input: --frames N with --hold SPAN, --input FILE or --baseline NAME",
        )?;
        let spans: Vec<&str> = play.holds.iter().map(String::as_str).collect();
        let l = gp_evidence::input_log::generate(n, &spans).map_err(|e| anyhow!("{e}"))?;
        (log(&l), None)
    };
    if let Some(n) = frames {
        inputs.resize(n, InputFrame::default());
    }
    if inputs.is_empty() {
        bail!("the input has no frames");
    }
    Ok((inputs, level))
}

/// The pairs `--map` and the map file name.
fn maps_of(play: &PlayArgs) -> Result<Vec<Pair>> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct MapFile {
        map: std::collections::BTreeMap<String, String>,
    }
    let mut out = Vec::new();
    if let Some(f) = &play.map_file {
        let text = fs::read_to_string(f).with_context(|| format!("reading {}", f.display()))?;
        let m: MapFile = toml::from_str(&text).with_context(|| f.display().to_string())?;
        out.extend(m.map.into_iter().map(|(a, b)| Pair { a, b }));
    }
    for m in &play.maps {
        let (a, b) = m
            .split_once('=')
            .with_context(|| format!("--map {m}: expected A_PATH=B_PATH"))?;
        out.push(Pair {
            a: a.trim().to_owned(),
            b: b.trim().to_owned(),
        });
    }
    Ok(out)
}

/// The kind `entities.KIND` counts, for a path of that form.
fn counted(path: &str) -> Option<&str> {
    path.strip_prefix("entities.")
        .filter(|k| !k.contains(['.', '[']))
}

impl Side {
    fn open(
        label: &'static str,
        dir: &Path,
        level: Option<&String>,
        lead: Vec<InputFrame>,
        paths: &Paths,
        native: bool,
    ) -> Result<Self> {
        let dir = crate::interp_args::model_dir(dir);
        let source = source_of(&dir, paths, native)
            .with_context(|| format!("{label}, {}", dir.display()))?;
        let mut side = Self {
            label,
            dir,
            source,
            level: None,
            lead,
        };
        let model = side.source.parse_model()?;
        side.level = level.filter(|l| model.levels.contains_key(*l)).cloned();
        side.source = side.with(&model)?;
        Ok(side)
    }

    pub fn name(&self) -> &str {
        &self.source.spec.name
    }

    /// The game with its model edited to `m`, started where this one is.
    pub fn with(&self, m: &Model) -> Result<Source> {
        match &self.level {
            Some(l) => self
                .source
                .edited(&baseline::at_level(m, l).map_err(|e| anyhow!("{e}"))?),
            None => self.source.edited(m),
        }
    }

    pub fn exts(&self) -> &gp_sim::Exts {
        &self.source.exts
    }

    /// Every path its state has at power-on.
    fn paths(&self) -> Result<Vec<String>> {
        let rt = self.source.open()?;
        Ok(gp_interp::state::leaves(rt.spec(), rt.world())
            .iter()
            .map(|(p, _)| gp_model::path::display(p))
            .collect())
    }

    /// Refuses a path the game can't have, a misspelled one: a body's may
    /// come later, so its kind is what must be there.
    fn has(&self, path: &str, all: &[String]) -> Result<()> {
        let kind = path
            .strip_prefix("entities.")
            .map(|r| r.split(['.', '[']).next().unwrap_or(r));
        let there = match kind {
            Some(k) => self.source.spec.kinds.iter().any(|x| x.name == k),
            None => all.iter().any(|p| p == path),
        };
        if there {
            return Ok(());
        }
        let root = path.split('.').next().unwrap_or(path);
        let near: Vec<&str> = match root {
            "entities" => self
                .source
                .spec
                .kinds
                .iter()
                .map(|k| k.name.as_str())
                .collect(),
            _ => all
                .iter()
                .map(String::as_str)
                .filter(|p| p.starts_with(root))
                .collect(),
        };
        bail!(
            "{} ({}) has no {path}{}",
            self.label,
            self.name(),
            if near.is_empty() {
                String::new()
            } else {
                format!("; it has {}", near.join(", "))
            }
        )
    }

    /// The names a value can take: the levels, or a rule's states.
    fn names(&self, path: &str) -> BTreeSet<&str> {
        let spec = &self.source.spec;
        if path == "level" {
            return spec.levels.iter().map(|l| l.name.as_str()).collect();
        }
        path.strip_prefix("rules.")
            .and_then(|r| r.strip_suffix(".state"))
            .and_then(|r| spec.machines.iter().find(|m| m.name == r))
            .map(|m| m.states.iter().map(|s| s.name.as_str()).collect())
            .unwrap_or_default()
    }
}

/// A path compared by default: the level, a rule's state or a counter.
fn named(path: &str) -> bool {
    path == "level"
        || path.starts_with("counters.")
        || (path.starts_with("rules.") && path.ends_with(".state"))
}

/// One game's values through the shared input: the values where it starts
/// and after each of its frames, in the pairs' order.
pub(crate) struct Track {
    pub values: Vec<Vec<Option<Value>>>,
    /// It drew a random number after the shared input started.
    pub drew: bool,
}

impl Versus {
    pub fn open(
        (a, b): (&Path, &Path),
        play: &PlayArgs,
        frames: Option<usize>,
        paths: &Paths,
    ) -> Result<Self> {
        Self::open_how((a, b), play, frames, paths, false)
    }

    /// [`Self::open`]; `native` runs the hooks gp itself links, for gp's
    /// own test games, in place of a module built.
    pub fn open_how(
        (a, b): (&Path, &Path),
        play: &PlayArgs,
        frames: Option<usize>,
        paths: &Paths,
        native: bool,
    ) -> Result<Self> {
        let dirs = [
            crate::interp_args::model_dir(a),
            crate::interp_args::model_dir(b),
        ];
        let (shared, level) = input_of(play, frames, [&dirs[0], &dirs[1]])?;
        let mapped = maps_of(play)?;
        let (la, lb) = (
            lead(&play.lead_a, "--lead-a")?,
            lead(&play.lead_b, "--lead-b")?,
        );
        let a = Side::open("A", a, level.as_ref(), la, paths, native)?;
        let b = Side::open("B", b, level.as_ref(), lb, paths, native)?;
        if let Some(l) = &level
            && a.level.is_none()
            && b.level.is_none()
        {
            bail!("neither game has the baseline's level {l}");
        }
        let (all_a, all_b) = (a.paths()?, b.paths()?);
        for p in &mapped {
            a.has(&p.a, &all_a)?;
            b.has(&p.b, &all_b)?;
        }
        let free_a = |p: &&String| named(p) && !mapped.iter().any(|m| m.a == **p);
        let free_b = |p: &&String| named(p) && !mapped.iter().any(|m| m.b == **p);
        let in_a: Vec<&String> = all_a.iter().filter(free_a).collect();
        let in_b: Vec<&String> = all_b.iter().filter(free_b).collect();
        let mut pairs = mapped.clone();
        let mut left_out = Vec::new();
        for p in in_a.iter().filter(|p| in_b.contains(p)) {
            let (na, nb) = (a.names(p), b.names(p));
            if !na.is_empty() && na.is_disjoint(&nb) {
                left_out.push((
                    (*p).clone(),
                    format!(
                        "no name in common: A's are {}, B's {}",
                        Vec::from_iter(na).join(", "),
                        Vec::from_iter(nb).join(", ")
                    ),
                ));
                continue;
            }
            pairs.push(Pair {
                a: (*p).clone(),
                b: (*p).clone(),
            });
        }
        if pairs.is_empty() {
            bail!("the two games have no value by the same name: name a pair with --map");
        }
        let only = |x: &[&String], y: &[&String]| -> Vec<String> {
            x.iter()
                .filter(|p| !y.contains(p))
                .map(|p| (*p).clone())
                .collect()
        };
        Ok(Self {
            only_a: only(&in_a, &in_b),
            only_b: only(&in_b, &in_a),
            a,
            b,
            shared,
            seeds: (0..u64::from(play.seeds))
                .map(|k| play.seed.wrapping_add(k))
                .collect(),
            pairs,
            left_out,
        })
    }

    /// One game's run at a seed, through `source` (its own, or a trial's).
    pub fn track(&self, side: &Side, source: &Source, seed: u64) -> Result<Track> {
        let paths: Vec<&str> = self
            .pairs
            .iter()
            .map(|p| if side.label == "A" { &p.a } else { &p.b }.as_str())
            .collect();
        // Each path's selectors: one, or the two a count reads.
        let mut selectors = Vec::new();
        for p in &paths {
            match counted(p) {
                Some(k) => {
                    selectors.push(format!("entities.{k}[*].alive"));
                    selectors.push(format!("entities.{k}[*].waiting"));
                }
                None => selectors.push((*p).to_owned()),
            }
        }
        let mut rt = source.open()?;
        let read = |rt: &crate::hosted::Model| -> Vec<Option<Value>> {
            let mut got = rt
                .query_values(&selectors)
                .into_iter()
                .map(Result::unwrap_or_default);
            paths
                .iter()
                .map(|p| {
                    let first = got.next().unwrap_or_default();
                    if counted(p).is_none() {
                        return first.into_iter().next();
                    }
                    let waiting = got.next().unwrap_or_default();
                    let n = first
                        .iter()
                        .zip(&waiting)
                        .filter(|(a, w)| **a == Value::Flag(true) && **w == Value::Flag(false))
                        .count();
                    Some(Value::Int(n as i64))
                })
                .collect()
        };
        let seeded = |rt: &mut crate::hosted::Model| -> Result<()> {
            if rt.world().rng.state == seed {
                return Ok(());
            }
            let mut w = rt.world().clone();
            w.rng.state = seed;
            rt.load_state(&w.canonical())
                .map_err(|e| anyhow!("setting {}'s seed: {e}", side.label))?;
            Ok(())
        };
        let step = |rt: &mut crate::hosted::Model, f: &InputFrame| -> Result<()> {
            let at = rt.frame();
            rt.step(std::slice::from_ref(f))
                .map_err(|e| anyhow!("{} stopped at its frame {}: {e}", side.label, at + 1))?;
            Ok(())
        };
        seeded(&mut rt)?;
        for f in &side.lead {
            step(&mut rt, f)?;
        }
        seeded(&mut rt)?;
        let mut values = Vec::with_capacity(self.shared.len() + 1);
        values.push(read(&rt));
        for f in &self.shared {
            step(&mut rt, f)?;
            values.push(read(&rt));
        }
        Ok(Track {
            values,
            drew: rt.world().rng.state != seed,
        })
    }

    /// Every seed's run of one game.
    pub fn tracks(&self, side: &Side, source: &Source) -> Result<Vec<Track>> {
        crate::pool::map(
            &self.seeds,
            || (),
            |(), _, seed| self.track(side, source, *seed),
            &mut |_| {},
        )
        .into_iter()
        .collect()
    }

    pub fn tracks_a(&self) -> Result<Vec<Track>> {
        self.tracks(&self.a, &self.a.source)
    }

    pub fn tracks_b(&self) -> Result<Vec<Track>> {
        self.tracks(&self.b, &self.b.source)
    }
}

/// A value as a number in 65536ths; `None` for a name.
fn num(v: &Value) -> Option<i128> {
    match v {
        Value::Int(n) => Some(i128::from(*n) << 16),
        Value::Fixed(r) => Some(i128::from(*r)),
        Value::Flag(f) => Some(i128::from(*f) << 16),
        _ => None,
    }
}

fn same(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => match (num(a), num(b)) {
            (Some(x), Some(y)) => x == y,
            _ => a == b,
        },
        (a, b) => a.is_none() && b.is_none(),
    }
}

/// One pair in one seed's two runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Apart {
    /// The first frame the two part: 0 is where the shared input starts.
    pub first: Option<usize>,
    /// How many frames they are apart.
    pub frames: usize,
    /// How far, over those frames, in 65536ths; a name that differs, or a
    /// value only one has, counts as one.
    pub distance: i128,
}

pub(crate) fn apart(a: &Track, b: &Track, pair: usize) -> Apart {
    let mut out = Apart {
        first: None,
        frames: 0,
        distance: 0,
    };
    for (k, (x, y)) in a.values.iter().zip(&b.values).enumerate() {
        let (x, y) = (x[pair].as_ref(), y[pair].as_ref());
        if same(x, y) {
            continue;
        }
        out.first.get_or_insert(k);
        out.frames += 1;
        out.distance += match (x.and_then(num), y.and_then(num)) {
            (Some(x), Some(y)) => (x - y).abs(),
            _ => 1 << 16,
        };
    }
    out
}

/// The frames on which no pair is apart.
pub(crate) fn together(a: &Track, b: &Track) -> usize {
    a.values
        .iter()
        .zip(&b.values)
        .filter(|(x, y)| x.iter().zip(*y).all(|(x, y)| same(x.as_ref(), y.as_ref())))
        .count()
}

/// A value as printed; a dash for one not there on that frame.
fn said(v: Option<&Value>) -> String {
    v.map_or_else(|| "-".to_owned(), show)
}

fn value_json(v: Option<&Value>) -> Json {
    v.map_or(Json::Null, |v| Json::String(show(v)))
}

/// The least, the mean and the most of a game's end values over the
/// seeds; how often each name came for a value that isn't a number.
fn spread(ends: &[Option<&Value>]) -> (Json, String) {
    let nums: Vec<f64> = ends
        .iter()
        .filter_map(|v| v.and_then(num))
        .map(|n| n as f64 / 65536.0)
        .collect();
    if nums.len() == ends.len() {
        let min = nums.iter().copied().fold(f64::INFINITY, f64::min);
        let max = nums.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let mean = nums.iter().sum::<f64>() / nums.len() as f64;
        let mean = (mean * 1000.0).round() / 1000.0;
        return (
            json!({"min": min, "mean": mean, "max": max}),
            format!("{min} to {max}, mean {mean}"),
        );
    }
    let mut by: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for v in ends {
        *by.entry(said(*v)).or_default() += 1;
    }
    let text = by
        .iter()
        .map(|(k, n)| format!("{k} {n}"))
        .collect::<Vec<_>>()
        .join(", ");
    (json!(by), text)
}

/// The report of the two games' runs, a [`Track`] a seed.
pub(crate) fn report(v: &Versus, a: &[Track], b: &[Track]) -> Outcome {
    let many = v.seeds.len() > 1;
    let frames = v.shared.len();
    let mut rows = Vec::new();
    let mut parted: Vec<(usize, String)> = Vec::new();
    let mut together = Vec::new();
    for (i, p) in v.pairs.iter().enumerate() {
        let runs: Vec<Apart> = a.iter().zip(b).map(|(a, b)| apart(a, b, i)).collect();
        let end = |t: &'_ [Track], s: usize| t[s].values[frames][i].clone();
        let mut firsts: Vec<(usize, usize)> = runs
            .iter()
            .enumerate()
            .filter_map(|(s, r)| Some((r.first?, s)))
            .collect();
        firsts.sort_unstable();
        // The seed told of: the one that parts earliest.
        let s = firsts.first().map_or(0, |f| f.1);
        let (ea, eb) = (end(a, s), end(b, s));
        let mut row = json!({
            "a": p.a,
            "b": p.b,
            "parts": !firsts.is_empty(),
            "first": null,
            "frames_apart": runs[s].frames,
            "end": {"a": value_json(ea.as_ref()), "b": value_json(eb.as_ref())},
        });
        let mut line = String::new();
        if let Some(&(f, s)) = firsts.first() {
            let (x, y) = (a[s].values[f][i].as_ref(), b[s].values[f][i].as_ref());
            row["first"] = json!({
                "frame": f,
                "a_frame": f + v.a.lead.len(),
                "b_frame": f + v.b.lead.len(),
                "seed": v.seeds[s],
                "a": value_json(x),
                "b": value_json(y),
            });
            let _ = write!(
                line,
                "{} parts at frame {f}: A {}, B {}; at the end A {}, B {} ({} of {frames} frames apart{})",
                p.name(),
                said(x),
                said(y),
                said(ea.as_ref()),
                said(eb.as_ref()),
                runs[s].frames,
                if many {
                    format!(", seed {}", v.seeds[s])
                } else {
                    String::new()
                }
            );
        }
        if many {
            let ends = |t: &[Track]| {
                let e: Vec<Option<&Value>> =
                    t.iter().map(|t| t.values[frames][i].as_ref()).collect();
                spread(&e)
            };
            let ((ja, ta), (jb, tb)) = (ends(a), ends(b));
            row["seeds"] = json!({
                "parted": firsts.len(),
                "of": v.seeds.len(),
                "first_frame": firsts.first().map(|f| json!({
                    "min": f.0,
                    "median": firsts[firsts.len() / 2].0,
                    "max": firsts[firsts.len() - 1].0,
                })),
                "end": {"a": ja, "b": jb},
            });
            if !firsts.is_empty() {
                let _ = write!(
                    line,
                    "\n  {} of {} seeds part, first at frames {} to {} (median {}); at the end A {ta}; B {tb}",
                    firsts.len(),
                    v.seeds.len(),
                    firsts[0].0,
                    firsts[firsts.len() - 1].0,
                    firsts[firsts.len() / 2].0,
                );
            }
        }
        rows.push(row);
        match firsts.first() {
            Some(f) => parted.push((f.0, line)),
            None => together.push(p.name()),
        }
    }
    // The first to part is said first: what follows is often its doing.
    parted.sort_by_key(|(f, _)| *f);
    let (drew_a, drew_b) = (a.iter().any(|t| t.drew), b.iter().any(|t| t.drew));
    let mut text = format!(
        "A {} ({})\nB {} ({})\n{frames} frames, {}",
        v.a.name(),
        v.a.dir.display(),
        v.b.name(),
        v.b.dir.display(),
        if many {
            format!("seeds {} to {}", v.seeds[0], v.seeds[v.seeds.len() - 1])
        } else {
            format!("seed {}", v.seeds[0])
        }
    );
    for s in [&v.a, &v.b] {
        if !s.lead.is_empty() {
            let _ = write!(
                text,
                "; {} plays {} frames before them",
                s.label,
                s.lead.len()
            );
        }
    }
    text.push_str(match (drew_a, drew_b) {
        (true, true) => "; both draw at random",
        (true, false) => "; only A draws at random",
        (false, true) => "; only B draws at random",
        (false, false) => "; neither draws at random",
    });
    let rate = |s: &Side| {
        s.source
            .parse_model()
            .map(|m| m.model.frame_rate.milli())
            .unwrap_or_default()
    };
    let rates = (rate(&v.a), rate(&v.b));
    if rates.0 != rates.1 {
        let _ = write!(
            text,
            "\nthe two run at different rates, A {} frames a second and B {}: they are compared frame by frame",
            rates.0 as f64 / 1000.0,
            rates.1 as f64 / 1000.0
        );
    }
    let ok = parted.is_empty();
    if ok {
        text.push_str("\nnothing parts");
    }
    for (_, l) in &parted {
        text.push('\n');
        text.push_str(l);
    }
    for (head, list) in [
        ("the same throughout", &together),
        ("only A has", &v.only_a),
        ("only B has", &v.only_b),
    ] {
        if !list.is_empty() {
            let _ = write!(text, "\n{head}: {}", list.join(", "));
        }
    }
    for (p, why) in &v.left_out {
        let _ = write!(text, "\nnot compared: {p} ({why})");
    }
    let side = |s: &Side, drew: bool| {
        json!({
            "dir": s.dir,
            "model": s.name(),
            "level": s.level,
            "lead": s.lead.len(),
            "draws": drew,
            "module": s.source.module_hash(),
        })
    };
    Outcome {
        json: json!({
            "ok": ok,
            "parted": parted.len(),
            "a": side(&v.a, drew_a),
            "b": side(&v.b, drew_b),
            "frames": frames,
            "seeds": v.seeds,
            "values": rows,
            "only_a": v.only_a,
            "only_b": v.only_b,
            "not_compared": v.left_out.iter().map(|(p, w)| json!({"path": p, "why": w})).collect::<Vec<_>>(),
        }),
        text,
        exit: u8::from(!ok),
    }
}

/// `gp game compare`.
pub(crate) fn run(a: &CompareArgs, paths: &Paths) -> Result<Outcome> {
    let v = Versus::open((&a.a, &a.b), &a.play, a.frames, paths)?;
    Ok(report(&v, &v.tracks_a()?, &v.tracks_b()?))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A copy of the scratch game own_rule with `edits` made to its
    /// model's text.
    pub(crate) fn copy(to: &Path, edits: &[(&str, &str)]) -> PathBuf {
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../gp-exts/scratch/own_rule");
        fs::create_dir_all(to.join("baselines")).unwrap();
        for f in [
            "model.toml",
            "authored.toml",
            "tiles.pix",
            "asset-map.toml",
            "template.toml",
            "baselines/main.toml",
        ] {
            fs::copy(from.join(f), to.join(f)).unwrap();
        }
        let file = to.join("model.toml");
        let mut text = fs::read_to_string(&file).unwrap();
        for (old, new) in edits {
            assert!(text.contains(old), "{old}");
            text = text.replace(old, new);
        }
        fs::write(&file, text).unwrap();
        to.to_owned()
    }

    fn compare(a: &Path, b: &Path, play: &PlayArgs, frames: Option<usize>) -> Result<Outcome> {
        let home = tempfile::tempdir().unwrap();
        let paths = crate::test_paths(home.path());
        let v = Versus::open_how((a, b), play, frames, &paths, true)?;
        Ok(report(&v, &v.tracks_a()?, &v.tracks_b()?))
    }

    fn row<'a>(o: &'a Outcome, a: &str) -> &'a Json {
        let rows = o.json["values"].as_array().unwrap();
        rows.iter().find(|r| r["a"] == a).unwrap()
    }

    fn main_baseline() -> PlayArgs {
        PlayArgs {
            baseline: Some("main".into()),
            seeds: 1,
            ..PlayArgs::default()
        }
    }

    #[test]
    fn a_number_changed_is_caught_with_its_frame_and_the_same_game_is_not() {
        let t = tempfile::tempdir().unwrap();
        let a = copy(&t.path().join("a"), &[]);
        let b = copy(&t.path().join("b"), &[("wall = 240", "wall = 200")]);
        let same = compare(&a, &a, &main_baseline(), None).unwrap();
        assert_eq!((same.exit, &same.json["parted"]), (0, &json!(0)));
        assert!(same.text.contains("nothing parts"), "{}", same.text);

        let o = compare(&a, &b, &main_baseline(), None).unwrap();
        assert_eq!((o.exit, &o.json["parted"]), (1, &json!(1)), "{}", o.text);
        let r = row(&o, "counters.bounces");
        let f = &r["first"];
        assert_eq!((&f["a"], &f["b"]), (&json!("0"), &json!("1")), "{r}");
        // The frame is where B's wall is met: B played alone says it.
        let at = f["frame"].as_u64().unwrap();
        assert!(
            at > 0
                && o.text
                    .contains(&format!("counters.bounces parts at frame {at}:"))
        );
        let short = |n: u64| compare(&a, &b, &main_baseline(), Some(n as usize)).unwrap();
        assert_eq!((short(at - 1).exit, short(at).exit), (0, 1));
        assert_eq!(row(&o, "level")["parts"], json!(false));
    }

    #[test]
    fn a_map_names_what_the_games_call_apart_and_the_rest_is_listed() {
        let t = tempfile::tempdir().unwrap();
        let a = copy(&t.path().join("a"), &[]);
        let b = copy(
            &t.path().join("b"),
            &[
                (
                    "[counters.bounces]",
                    "[counters.bounces]\n\n[counters.hits]",
                ),
                ("[rules.game", "[rules.flow"),
            ],
        );
        let mut play = main_baseline();
        let o = compare(&a, &b, &play, None).unwrap();
        assert_eq!(o.exit, 0, "a value only one has fails nothing: {}", o.text);
        assert_eq!(o.json["only_a"], json!(["rules.game.state"]));
        assert_eq!(
            o.json["only_b"],
            json!(["rules.flow.state", "counters.hits"])
        );
        let file = t.path().join("map.toml");
        fs::write(
            &file,
            "[map]\n\"rules.game.state\" = \"rules.flow.state\"\n",
        )
        .unwrap();
        play.map_file = Some(file);
        play.maps = vec![
            "counters.bounces=counters.hits".into(),
            "entities.drifter=entities.player".into(),
        ];
        let o = compare(&a, &b, &play, None).unwrap();
        assert_eq!(row(&o, "rules.game.state")["parts"], json!(false));
        assert_eq!(row(&o, "entities.drifter")["parts"], json!(false));
        assert_eq!(row(&o, "counters.bounces")["b"], json!("counters.hits"));
        assert_eq!(row(&o, "counters.bounces")["parts"], json!(true));
        play.maps = vec!["counters.bounce=counters.hits".into()];
        let e = compare(&a, &b, &play, None).err().unwrap().to_string();
        assert!(e.contains("has no counters.bounce; it has"), "{e}");
    }

    /// The remake waits 40 frames more before its player can move: the
    /// same presses, with a lead for it, play the same game. A person's
    /// play is a frames file.
    #[test]
    fn a_lead_puts_the_shared_input_where_each_game_starts() {
        let t = tempfile::tempdir().unwrap();
        let a = copy(&t.path().join("a"), &[]);
        let log = gp_evidence::input_log::generate(60, &["right@0-29"]).unwrap();
        let file = t.path().join("play.frames");
        fs::write(
            &file,
            gp_runtime::frames::text(&crate::run::frames(&log)).unwrap(),
        )
        .unwrap();
        let mut play = PlayArgs {
            input: Some(file),
            maps: vec!["entities.player[0].x=entities.player[0].x".into()],
            seeds: 1,
            ..PlayArgs::default()
        };
        let x = |play: &PlayArgs| {
            let o = compare(&a, &a, play, None).unwrap();
            row(&o, "entities.player[0].x").clone()
        };
        assert_eq!(x(&play)["parts"], json!(false));
        play.lead_b = vec!["40".into()];
        assert_eq!(x(&play)["parts"], json!(false));
        play.lead_b = vec!["40".into(), "right@0-9".into()];
        let r = x(&play);
        assert_eq!(
            (&r["first"]["frame"], &r["first"]["b_frame"]),
            (&json!(0), &json!(40))
        );
        play.lead_b = vec!["right@0-9".into()];
        assert!(compare(&a, &a, &play, None).is_err());
    }

    /// A body that waits a drawn time before each leap: the same seed
    /// gives both games the same waits, and another number parts them on
    /// every seed.
    #[test]
    fn the_same_seed_gives_both_games_the_same_draws() {
        let t = tempfile::tempdir().unwrap();
        let hopper = "[entities.hopper]\nrole = \"enemy\"\nsize = [16, 16]\n\n[entities.hopper.leap]\nspeed = -4\ngravity = \"0.25\"\nwaits = [10, 20, 30, 40, 50, 60, 70, 80]\n\n[entities.hopper.hitbox]\nh = 16\nw = 16\nx = 0\ny = 0\n\n[entities.hopper.sprite]\npalette = 5\nslot = \"tiles\"\ntiles = [2, 3, 18, 19]\nwidth = 2\n\n[entities.player]";
        let spawn =
            "[[levels.main.spawn]]\nentity = \"hopper\"\nx = 100\ny = 100\n\n[cameras.main]";
        let game = |name: &str, more: &[(&str, &str)]| {
            let mut e = vec![("[entities.player]", hopper), ("[cameras.main]", spawn)];
            e.extend(more);
            copy(&t.path().join(name), &e)
        };
        let a = game("a", &[]);
        let b = game("b", &[("speed = -4", "speed = -3")]);
        let play = PlayArgs {
            maps: vec!["entities.hopper[0].y=entities.hopper[0].y".into()],
            seeds: 5,
            seed: 7,
            ..PlayArgs::default()
        };
        let o = compare(&a, &a, &play, Some(200)).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(o.json["a"]["draws"], json!(true));
        let ends = &row(&o, "entities.hopper[0].y")["seeds"]["end"]["a"];
        assert!(ends["min"] != ends["max"], "the seeds play apart: {ends}");
        let o = compare(&a, &b, &play, Some(200)).unwrap();
        let r = row(&o, "entities.hopper[0].y");
        assert_eq!(
            (&r["seeds"]["parted"], &r["seeds"]["of"]),
            (&json!(5), &json!(5))
        );
        assert!(o.text.contains("5 of 5 seeds part"), "{}", o.text);
    }
}
