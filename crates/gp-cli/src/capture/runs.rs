//! A capture run's stage loop and clip makers (docs/capture.md, "Capture
//! runs"): `gp capture start`, `watch`, `grid`, `generate`, `steer` and
//! `prune`.
//!
//! A run is a game of the games checkout ([`super::run`]). `start` turns
//! its background queue on in the running `gp serve` and `watch` follows
//! its events. The clip makers write clip sets the run keeps in
//! `$GP_HOME/work/capture/RUN/SET/`: each set is a folder a corpus tool
//! reads as a game's (the game's model, mapping and hooks copied in, a
//! corpus plan of the set's clips and their start files in `inputs/`), so
//! `gp corpus score SET --run R` scores it on the game's model as it
//! scores the game's own corpus. `prune` scores a set (or the game's own
//! corpus) on each mutant of a mutants file and keeps which clips catch
//! which mutants, and the fewest clips that catch all a clip catches, in
//! `$GP_HOME/work/capture/RUN/prune-SET.json`, which `gp capture dense
//! --pick` and `--repick` read. Nothing here writes into the game's own
//! folder.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use clap::Args;
use gp_evidence::{InputLog, Paths};
use serde_json::{Value, json};

use super::run::{Games, Server};
use crate::Outcome;

/// The file that marks a set folder this module made.
const SET_MARK: &str = "set.json";
/// The game's files a set folder needs to be scored as the game.
/// The model goes with its parts (gp_model::parts::copy).
const GAME_FILES: [&str; 5] = [
    "mapping.toml",
    "package.toml",
    "roms.toml",
    "template.toml",
    "Cargo.lock",
];

/// Where a run keeps its sets and prunes.
pub(crate) fn run_dir(paths: &Paths, run: &str) -> PathBuf {
    paths.home.join("work").join("capture").join(run)
}

/// One clip of a set: a start (a `.presses` file from power-on and the
/// frame in it the clip starts at) and its own presses.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SetClip {
    pub id: String,
    pub name: String,
    pub why: String,
    pub start: PathBuf,
    pub start_frame: u64,
    pub spans: Vec<String>,
    pub frames: u64,
}

/// A start file cut at `frame`: its presses to there.
fn start_text(file: &Path, frame: u64) -> Result<String> {
    let text = fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let p = crate::clipset::parse_presses(&text)?;
    if p.frames == frame {
        return Ok(text);
    }
    let mut log = InputLog::parse(&crate::clipset::log_of_presses(&p)?)
        .map_err(|e| anyhow::anyhow!("{}: {e}", file.display()))?;
    if frame > log.frames.len() as u64 {
        bail!(
            "{} has {} frames: no start at frame {frame}",
            file.display(),
            log.frames.len()
        );
    }
    log.frames.truncate(usize::try_from(frame)?);
    let (head, _) = crate::clip_presses::split(&log, log.frames.len())?;
    Ok(crate::clipset::presses_text(&head))
}

/// Writes `clips` as set `name` of a run: `dir` (refused when it exists
/// and this module didn't make it) gets the game's model, mapping and
/// hooks, each distinct start as `inputs/start-K.presses`, and a corpus
/// plan of the clips with the game's target. Returns the plan's hash.
pub(crate) fn write_set(
    dir: &Path,
    game_dir: &Path,
    name: &str,
    generator: &str,
    clips: &[SetClip],
) -> Result<String> {
    if dir.exists() {
        if !dir.join(SET_MARK).is_file() {
            bail!(
                "{} exists and isn't a set gp capture made; name another",
                dir.display()
            );
        }
        fs::remove_dir_all(dir)?;
    }
    fs::create_dir_all(dir.join("inputs"))?;
    if gp_model::parts::exists(game_dir) {
        gp_model::parts::copy(game_dir, dir)?;
    }
    for f in GAME_FILES {
        if game_dir.join(f).is_file() {
            fs::copy(game_dir.join(f), dir.join(f))?;
        }
    }
    crate::bench_clips::with_hooks(game_dir, dir)?;
    let plan_text = fs::read_to_string(game_dir.join(crate::corpus_score::FILE))
        .with_context(|| format!("{} has no corpus plan", game_dir.display()))?;
    let plan: toml::Table = toml::from_str(&plan_text)?;
    let game = game_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut starts: BTreeMap<(PathBuf, u64), String> = BTreeMap::new();
    let mut out: Vec<toml::Value> = Vec::new();
    for c in clips {
        let key = (c.start.clone(), c.start_frame);
        let rel = if let Some(r) = starts.get(&key) {
            r.clone()
        } else {
            let rel = format!("inputs/start-{}.presses", starts.len());
            fs::write(dir.join(&rel), start_text(&c.start, c.start_frame)?)?;
            starts.insert(key, rel.clone());
            rel
        };
        let mut t = toml::Table::new();
        t.insert("id".into(), c.id.clone().into());
        t.insert("name".into(), c.name.clone().into());
        t.insert("source".into(), "generated".into());
        t.insert("start".into(), rel.into());
        t.insert(
            "presses".into(),
            toml::Value::Array(c.spans.iter().map(|s| s.clone().into()).collect()),
        );
        t.insert("frames".into(), i64::try_from(c.frames)?.into());
        if !c.why.is_empty() {
            t.insert("why".into(), c.why.clone().into());
        }
        out.push(toml::Value::Table(t));
    }
    let mut head = toml::Table::new();
    head.insert("format".into(), crate::plan::FORMAT.into());
    head.insert(
        "name".into(),
        crate::clipset::file_key(&format!("{game}-{name}")).into(),
    );
    head.insert("version".into(), "0.1.0".into());
    head.insert(
        "title".into(),
        format!("{game}'s {name} clips, made by {generator}").into(),
    );
    head.insert("recipes".into(), "b3:0".into());
    let mut t = toml::Table::new();
    t.insert("corpus".into(), toml::Value::Table(head));
    for k in ["target", "needs"] {
        if let Some(v) = plan.get(k) {
            t.insert(k.into(), v.clone());
        }
    }
    t.insert("clip".into(), toml::Value::Array(out));
    let file = dir.join(crate::corpus_score::FILE);
    fs::write(&file, toml::to_string(&t)?)?;
    let loaded = crate::plan::load(dir)?.context("the set's plan, read again")?;
    if let Some(toml::Value::Table(h)) = t.get_mut("corpus") {
        h.insert("recipes".into(), loaded.hash.clone().into());
    }
    fs::write(&file, toml::to_string(&t)?)?;
    fs::write(
        dir.join(SET_MARK),
        serde_json::to_vec_pretty(&json!({
            "game": game_dir, "set": name, "generator": generator,
            "clips": clips.len(), "frames": clips.iter().map(|c| c.frames).sum::<u64>(),
            "recipes": loaded.hash,
        }))?,
    )?;
    Ok(loaded.hash)
}

/// The run's game and its starts, as the clip makers read them.
fn inputs(paths: &Paths, games: &Games, run: &str, rom: Option<&Path>) -> Result<super::Inputs> {
    let game = super::run::game_of(paths, games, run)?;
    super::Inputs::of_game(paths, &game, rom)
}

/// The platform's play buttons, one a bit.
fn play_buttons(rom: &[u8]) -> &'static [u8] {
    if crate::original::Platform::of_file(rom) == crate::original::Platform::Arcade {
        gp_explore::arcade::PLAY
    } else {
        gp_explore::presses::PLAY
    }
}

fn written(run: &str, set: &str, dir: &Path, clips: &[SetClip], hash: &str) -> Outcome {
    let frames: u64 = clips.iter().map(|c| c.frames).sum();
    Outcome::ok(
        json!({"run": run, "set": set, "dir": dir, "clips": clips.len(), "frames": frames, "recipes": hash}),
        format!(
            "{run}: set {set}: {} clips, {frames} frames, written into {} (score it with gp corpus score {} --run {run}-{set}); the game's own folder is unchanged",
            clips.len(),
            dir.display(),
            dir.display()
        ),
    )
}

#[derive(Args)]
pub struct StartArgs {
    pub run: String,
    #[command(flatten)]
    pub games: Games,
    #[command(flatten)]
    pub server: Server,
}

/// `gp capture start RUN`: the run's background queue turned on in the
/// running `gp serve` (`gp capture background RUN --start`).
pub(crate) fn start(paths: &Paths, a: &StartArgs) -> Result<Outcome> {
    super::run::background(
        paths,
        &super::run::BackgroundArgs {
            run: a.run.clone(),
            games: a.games.clone(),
            server: a.server.clone(),
            steps: 0,
            start: true,
            stop: false,
            rescore_all: false,
            history: false,
            workers: None,
            agents: None,
        },
    )
}

#[derive(Args)]
pub struct WatchArgs {
    pub run: String,
    /// Events after this sequence number.
    #[arg(long, default_value_t = 0)]
    pub after: u64,
    /// Stop after this many seconds (default: go on until stopped).
    #[arg(long)]
    pub seconds: Option<u64>,
    #[command(flatten)]
    pub server: Server,
}

/// `gp capture watch RUN`: the run's events as they come, one JSON object
/// a line, asked of the running `gp serve` every two seconds; then its
/// sets and prunes.
pub(crate) fn watch(paths: &Paths, a: &WatchArgs) -> Result<Outcome> {
    let t0 = std::time::Instant::now();
    let mut after = a.after;
    let mut seen = 0usize;
    loop {
        let o = super::run::events(&a.run, after, &a.server, &paths.home)?;
        for e in o.json["events"].as_array().into_iter().flatten() {
            println!("{e}");
            seen += 1;
            if let Some(n) = e["seq"].as_u64() {
                after = after.max(n);
            }
        }
        if a.seconds.is_some_and(|s| t0.elapsed().as_secs() >= s) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
    let mut o = sets(paths, &a.run)?;
    o.text = format!("{seen} events.\n{}", o.text);
    o.json["events"] = json!(seen);
    Ok(o)
}

/// The run's sets and prunes.
pub(crate) fn sets(paths: &Paths, run: &str) -> Result<Outcome> {
    let dir = run_dir(paths, run);
    let mut sets = Vec::new();
    let mut prunes = Vec::new();
    let mut names: Vec<PathBuf> = fs::read_dir(&dir)
        .map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).collect())
        .unwrap_or_default();
    names.sort();
    for p in names {
        if p.join(SET_MARK).is_file() {
            let v: Value = serde_json::from_slice(&fs::read(p.join(SET_MARK))?)?;
            sets.push(v);
        } else if p.extension().is_some_and(|x| x == "json")
            && p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("prune-"))
        {
            let v: Value = serde_json::from_slice(&fs::read(&p)?)?;
            prunes.push(json!({
                "set": v["set"], "mutants": v["mutants"].as_array().map(Vec::len),
                "caught": v["caught"], "cover": v["cover"],
            }));
        }
    }
    let mut text = vec![format!(
        "{run}: {} sets, {} prunes",
        sets.len(),
        prunes.len()
    )];
    for s in &sets {
        text.push(format!(
            "  set {}: {} clips, {} frames, by {}",
            s["set"].as_str().unwrap_or(""),
            s["clips"],
            s["frames"],
            s["generator"].as_str().unwrap_or("")
        ));
    }
    for p in &prunes {
        text.push(format!(
            "  prune of {}: {} of {} mutants caught, {} clips catch them all",
            p["set"].as_str().unwrap_or(""),
            p["caught"],
            p["mutants"],
            p["cover"].as_array().map_or(0, Vec::len)
        ));
    }
    Ok(Outcome::ok(
        json!({"run": run, "sets": sets, "prunes": prunes}),
        text.join("\n"),
    ))
}

#[derive(Args)]
pub struct GridArgs {
    pub run: String,
    #[command(flatten)]
    pub games: Games,
    /// Frames each button is held from the start.
    #[arg(long, default_value_t = 30)]
    pub hold: u64,
    /// Each clip's frames.
    #[arg(long, default_value_t = 120)]
    pub frames: u64,
    /// The ROM; by default the one in $GP_ROM_DIR the package names.
    #[arg(long)]
    pub rom: Option<PathBuf>,
}

/// The grid's clips: from each start, nothing pressed, then each play
/// button alone held for `hold` frames, each clip `frames` long.
pub(crate) fn grid_clips(
    starts: &[(PathBuf, u64)],
    buttons: &[u8],
    hold: u64,
    frames: u64,
    spans: impl Fn(&[u8]) -> Vec<String>,
) -> Vec<SetClip> {
    let mut out = Vec::new();
    for (k, (file, frame)) in starts.iter().enumerate() {
        for &b in std::iter::once(&0u8).chain(buttons) {
            let held = if b == 0 { 0 } else { hold.min(frames) };
            let mut pads = vec![b; usize::try_from(held).unwrap_or(0)];
            pads.resize(usize::try_from(frames).unwrap_or(0), 0);
            let what = if b == 0 {
                "nothing pressed".to_owned()
            } else {
                format!("pad {b:#04x} held {held} frames")
            };
            out.push(SetClip {
                id: format!("grid.s{k}.{b:02x}"),
                name: format!("from start {k}: {what}"),
                why: format!("the grid: {what} from frame {frame} of {}", file.display()),
                start: file.clone(),
                start_frame: *frame,
                spans: spans(&pads),
                frames,
            });
        }
    }
    out
}

/// `gp capture grid RUN`.
pub(crate) fn grid(paths: &Paths, a: &GridArgs) -> Result<Outcome> {
    anyhow::ensure!(a.frames > 0, "--frames must be at least 1");
    let inp = inputs(paths, &a.games, &a.run, a.rom.as_deref())?;
    let starts: Vec<(PathBuf, u64)> = inp
        .starts
        .iter()
        .map(|s| (inp.dir.join(&s.presses_file), s.frame))
        .collect();
    let rom = inp.rom.clone();
    let clips = grid_clips(&starts, play_buttons(&rom), a.hold, a.frames, |p| {
        super::dense::spans_of(&rom, p)
    });
    let dir = run_dir(paths, &a.run).join("grid");
    let hash = write_set(&dir, &inp.dir, "grid", "gp capture grid", &clips)?;
    Ok(written(&a.run, "grid", &dir, &clips, &hash))
}

#[derive(Args)]
pub struct GenerateArgs {
    pub run: String,
    #[command(flatten)]
    pub games: Games,
    #[arg(long, default_value_t = 1)]
    pub seed: u64,
    /// Clips to make.
    #[arg(long, default_value_t = 20)]
    pub count: usize,
    #[arg(long, default_value_t = 60)]
    pub min_frames: u64,
    #[arg(long, default_value_t = 180)]
    pub max_frames: u64,
    /// The ROM; by default the one in $GP_ROM_DIR the package names.
    #[arg(long)]
    pub rom: Option<PathBuf>,
}

/// Seeded presses: `count` clips, each from a start drawn by the seed,
/// of play buttons (and none) held 4 to 30 frames at a time.
pub(crate) fn generated_clips(
    starts: &[(PathBuf, u64)],
    buttons: &[u8],
    a: &GenerateArgs,
    spans: impl Fn(&[u8]) -> Vec<String>,
) -> Vec<SetClip> {
    let mut rng = gp_explore::presses::Rng::new(a.seed);
    let (lo, hi) = (
        usize::try_from(a.min_frames.max(1)).unwrap_or(1),
        usize::try_from(a.max_frames.max(a.min_frames.max(1))).unwrap_or(1),
    );
    let mut out = Vec::new();
    if starts.is_empty() {
        return out;
    }
    for i in 0..a.count {
        let k = rng.below(starts.len());
        let n = rng.within(lo, hi);
        let mut pads = Vec::with_capacity(n);
        while pads.len() < n {
            let pick = rng.below(buttons.len() + 1);
            let b = if pick == 0 { 0 } else { buttons[pick - 1] };
            let run = rng.within(4, 30).min(n - pads.len());
            pads.extend(std::iter::repeat_n(b, run));
        }
        let (file, frame) = &starts[k];
        out.push(SetClip {
            id: format!("generate.{}.{i:03}", a.seed),
            name: format!(
                "seeded presses {i} of seed {}, {n} frames from start {k}",
                a.seed
            ),
            why: format!(
                "gp capture generate, seed {}: from frame {frame} of {}",
                a.seed,
                file.display()
            ),
            start: file.clone(),
            start_frame: *frame,
            spans: spans(&pads),
            frames: n as u64,
        });
    }
    out
}

/// `gp capture generate RUN`.
pub(crate) fn generate(paths: &Paths, a: &GenerateArgs) -> Result<Outcome> {
    let inp = inputs(paths, &a.games, &a.run, a.rom.as_deref())?;
    let starts: Vec<(PathBuf, u64)> = inp
        .starts
        .iter()
        .map(|s| (inp.dir.join(&s.presses_file), s.frame))
        .collect();
    let rom = inp.rom.clone();
    let clips = generated_clips(&starts, play_buttons(&rom), a, |p| {
        super::dense::spans_of(&rom, p)
    });
    let set = format!("generate-{}", a.seed);
    let dir = run_dir(paths, &a.run).join(&set);
    let hash = write_set(
        &dir,
        &inp.dir,
        &set,
        &format!("gp capture generate, seed {}", a.seed),
        &clips,
    )?;
    Ok(written(&a.run, &set, &dir, &clips, &hash))
}

#[derive(Args)]
pub struct SteerArgs {
    pub run: String,
    #[command(flatten)]
    pub games: Games,
    /// The ROM file (an iNES ROM or an arcade romset's zip): the search
    /// reads its code.
    #[arg(long)]
    pub rom: PathBuf,
    /// Routines or addresses to steer toward (`gp explore --target`);
    /// default: the routines no start ran.
    #[arg(long = "target")]
    pub targets: Vec<String>,
    #[arg(long, default_value_t = 300)]
    pub budget: usize,
    #[arg(long, default_value_t = 1)]
    pub seed: u64,
    /// Clips to keep, best first.
    #[arg(long, default_value_t = 8)]
    pub keep: usize,
}

/// `gp capture steer RUN`: code-steered clips (docs/research/
/// code-steered-clips.md): `gp explore`'s search toward the targets from
/// the press runs its stage 0 makes, the clips it keeps written as the
/// run's set `steer-SEED`.
pub(crate) fn steer(paths: &Paths, a: &SteerArgs) -> Result<Outcome> {
    let game = super::run::game_of(paths, &a.games, &a.run)?;
    let set = format!("steer-{}", a.seed);
    let scratch = run_dir(paths, &a.run).join(format!(".{set}-explore"));
    if scratch.exists() {
        fs::remove_dir_all(&scratch)?;
    }
    let e = crate::explore::ExploreArgs {
        rom: a.rom.clone(),
        start: None,
        start_runs: 4,
        start_seed: a.seed,
        start_frames: gp_explore::presses::START_FRAMES,
        no_starts: false,
        from: Vec::new(),
        targets: a.targets.clone(),
        aim: "unrun".into(),
        new_code: false,
        budget: a.budget,
        seed: a.seed,
        min_frames: 60,
        max_frames: 180,
        keep: a.keep,
        write: Some(scratch.clone()),
        store: None,
    };
    let found = crate::explore::run(&e, paths)?;
    let explored = crate::clipset::read(&scratch.join(crate::clipset::FILE))?;
    let clips: Vec<SetClip> = explored
        .clips
        .iter()
        .filter_map(|c| {
            Some(SetClip {
                id: format!("steer.{}", c.id),
                name: c.name.clone(),
                why: c.why.clone(),
                start: scratch.join(c.start.presses_from_power_on.as_ref()?),
                start_frame: c.start.frame,
                spans: c.presses.clone(),
                frames: c.frames,
            })
        })
        .collect();
    let dir = run_dir(paths, &a.run).join(&set);
    let hash = write_set(
        &dir,
        &game,
        &set,
        &format!("gp capture steer, seed {}", a.seed),
        &clips,
    )?;
    let _ = fs::remove_dir_all(&scratch);
    let mut o = written(&a.run, &set, &dir, &clips, &hash);
    o.text = format!("{}\n{}", found.text, o.text);
    o.json["explore"] = found.json;
    Ok(o)
}

#[derive(Args)]
pub struct PruneArgs {
    pub run: String,
    #[command(flatten)]
    pub games: Games,
    /// The mutants file (`[[mutant]]`, as `gp model mutants` writes it).
    #[arg(long)]
    pub mutants: PathBuf,
    /// The run's set to score (default: the game's own corpus).
    #[arg(long)]
    pub set: Option<String>,
    /// The game's built module (default: built from its hook code).
    #[arg(long)]
    pub module: Option<PathBuf>,
}

/// A mutant's kind, from its name (`constant-007`).
fn kind_of(name: &str) -> &str {
    name.rsplit_once('-').map_or(name, |(k, _)| k)
}

/// The fewest clips that catch every mutant some clip catches, by greedy
/// cover (Chvatal 1979), a clip's price its frames; ties go to the clip
/// first by ID. `catches` is each clip's caught mutants and frames.
pub(crate) fn cover(
    catches: &BTreeMap<String, (u64, BTreeSet<String>)>,
    most: usize,
) -> Vec<String> {
    let mut left: BTreeSet<&String> = catches.values().flat_map(|(_, m)| m).collect();
    let mut out: Vec<String> = Vec::new();
    while !left.is_empty() && out.len() < most {
        let best = catches
            .iter()
            .filter(|(id, _)| !out.contains(id))
            .map(|(id, (frames, m))| (id, m.iter().filter(|x| left.contains(x)).count(), *frames))
            .filter(|(_, n, _)| *n > 0)
            // The most new catches a frame: n/f, compared as n*f' > n'*f.
            .max_by(|a, b| {
                (a.1 as u128 * u128::from(b.2.max(1)))
                    .cmp(&(b.1 as u128 * u128::from(a.2.max(1))))
                    .then_with(|| b.0.cmp(a.0))
            });
        let Some((id, _, _)) = best else { break };
        for m in &catches[id].1 {
            left.remove(m);
        }
        out.push(id.clone());
    }
    out
}

/// `gp capture prune RUN --mutants FILE [--set SET]`.
pub(crate) fn prune(paths: &Paths, a: &PruneArgs) -> Result<Outcome> {
    use std::process::Command;
    let game = super::run::game_of(paths, &a.games, &a.run)?;
    let (set_dir, set_name) = match &a.set {
        Some(s) => (run_dir(paths, &a.run).join(s), s.clone()),
        None => (game.clone(), "corpus".to_owned()),
    };
    anyhow::ensure!(
        set_dir.join(crate::corpus_score::FILE).is_file(),
        "{} has no corpus plan: make the set first (gp capture grid, generate or steer)",
        set_dir.display()
    );
    #[derive(serde::Deserialize)]
    struct File {
        #[serde(default)]
        mutant: Vec<crate::mutants::Mutant>,
    }
    let list: File = toml::from_str(
        &fs::read_to_string(&a.mutants)
            .with_context(|| format!("reading {}", a.mutants.display()))?,
    )
    .with_context(|| a.mutants.display().to_string())?;
    let work = run_dir(paths, &a.run).join(format!(".prune-{set_name}"));
    if work.exists() {
        fs::remove_dir_all(&work)?;
    }
    fs::create_dir_all(&work)?;
    let gp = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("gp"));
    let score_run = format!("capture-{}-{set_name}", a.run);
    let score = |model: Option<&Path>, reuse: Option<&Path>| -> Result<Value> {
        let mut c = Command::new(&gp);
        c.args(["--json", "corpus", "score"])
            .arg(&set_dir)
            .args(["--run", &score_run]);
        if let Some(m) = model {
            c.arg("--model").arg(m);
        }
        if let Some(r) = reuse {
            c.arg("--reuse").arg(r);
        }
        if let Some(m) = &a.module {
            c.arg("--module").arg(m);
        }
        let out = c.output().context("running gp corpus score")?;
        serde_json::from_slice(&out.stdout).with_context(|| {
            format!(
                "gp corpus score gave no JSON: {}",
                String::from_utf8_lossy(&out.stderr)
                    .lines()
                    .last()
                    .unwrap_or("")
            )
        })
    };
    let real = score(None, None)?;
    let real_file = work.join("real.json");
    fs::write(&real_file, serde_json::to_vec(&real)?)?;
    let real_rows = crate::bench_clips::score_rows(&real);
    let real_text = gp_model::parts::read_text(&set_dir)?;
    let mut catches: BTreeMap<String, (u64, BTreeSet<String>)> = real_rows
        .iter()
        .map(|(id, r)| {
            (
                id.clone(),
                (r["frames"].as_u64().unwrap_or(0), BTreeSet::new()),
            )
        })
        .collect();
    let mut mutants = Vec::new();
    let mdir = work.join("mutant");
    for m in &list.mutant {
        let row = match crate::mutants::mutate(&real_text, m).and_then(|text| {
            if mdir.exists() {
                fs::remove_dir_all(&mdir)?;
            }
            fs::create_dir_all(&mdir)?;
            crate::bench_clips::with_hooks(&set_dir, &mdir)?;
            gp_model::parts::write_text(&mdir, &text)?;
            let mapping = set_dir.join(gp_interp::mapping::MAPPING_FILE);
            if mapping.is_file() {
                fs::copy(&mapping, mdir.join(gp_interp::mapping::MAPPING_FILE))?;
            }
            score(Some(&mdir), Some(&real_file))
        }) {
            Ok(v) => {
                let by = crate::bench_clips::worse(&real_rows, &v);
                for id in &by {
                    if let Some(c) = catches.get_mut(id) {
                        c.1.insert(m.name.clone());
                    }
                }
                json!({"name": m.name, "kind": kind_of(&m.name), "says": m.says, "caught_by": by})
            }
            Err(e) => {
                json!({"name": m.name, "kind": kind_of(&m.name), "says": m.says, "error": format!("{e:#}")})
            }
        };
        mutants.push(row);
    }
    let caught = mutants
        .iter()
        .filter(|m| m["caught_by"].as_array().is_some_and(|a| !a.is_empty()))
        .count();
    let mut by_kind: BTreeMap<String, [u64; 2]> = BTreeMap::new();
    for m in &mutants {
        let e = by_kind
            .entry(m["kind"].as_str().unwrap_or("").to_owned())
            .or_default();
        e[0] += 1;
        if m["caught_by"].as_array().is_some_and(|a| !a.is_empty()) {
            e[1] += 1;
        }
    }
    let set_cover = cover(&catches, usize::MAX);
    let clips: BTreeMap<&String, Value> = catches
        .iter()
        .map(|(id, (f, m))| (id, json!({"frames": f, "catches": m})))
        .collect();
    let report = json!({
        "run": a.run, "set": set_name, "dir": set_dir, "mutants_file": a.mutants,
        "mutants": mutants, "caught": caught,
        "by_kind": by_kind.iter().map(|(k, v)| json!({"kind": k, "made": v[0], "caught": v[1]})).collect::<Vec<_>>(),
        "clips": clips, "cover": set_cover,
    });
    let file = run_dir(paths, &a.run).join(format!("prune-{set_name}.json"));
    fs::write(&file, serde_json::to_vec_pretty(&report)?)?;
    let _ = fs::remove_dir_all(&work);
    let mut text = vec![format!(
        "{}: {caught} of {} mutants caught by {set_name}'s {} clips; {} clips catch every one some clip catches",
        a.run,
        mutants.len(),
        catches.len(),
        set_cover.len()
    )];
    for (k, v) in &by_kind {
        text.push(format!("  {k}: {} of {} caught", v[1], v[0]));
    }
    for m in mutants
        .iter()
        .filter(|m| !m["caught_by"].as_array().is_some_and(|a| !a.is_empty()))
    {
        text.push(format!(
            "  uncaught {}: {}{}",
            m["name"].as_str().unwrap_or(""),
            m["says"].as_str().unwrap_or(""),
            m["error"]
                .as_str()
                .map(|e| format!(" (couldn't be made: {e})"))
                .unwrap_or_default()
        ));
    }
    text.push(format!("written to {}", file.display()));
    Ok(Outcome::ok(report, text.join("\n")))
}

/// A prune's clips as (frames, mutants caught), by ID; with `set`, each ID
/// as `SET/ID`.
pub(crate) fn prune_catches(
    v: &Value,
    set: Option<&str>,
) -> BTreeMap<String, (u64, BTreeSet<String>)> {
    v["clips"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(id, c)| {
            let key = set.map_or_else(|| id.clone(), |s| format!("{s}/{id}"));
            let caught = c["catches"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|m| m.as_str().map(str::to_owned))
                .collect();
            (key, (c["frames"].as_u64().unwrap_or(0), caught))
        })
        .collect()
}

/// Adds clips `ids` of the corpus plan in `from` to the plan in `to`: each
/// clip's start and presses files copied in as `inputs/ID.start.presses`
/// and `inputs/ID.presses` (inline presses kept inline), its `[[clip]]`
/// appended and the plan's recipe-set hash made again. A clip `to` has
/// already, by ID or file, is refused and nothing is written. Returns the
/// new hash.
pub(crate) fn add_to_plan(from: &Path, ids: &[String], to: &Path) -> Result<String> {
    let src: toml::Table = toml::from_str(
        &fs::read_to_string(from.join(crate::corpus_score::FILE))
            .with_context(|| format!("{} has no corpus plan", from.display()))?,
    )?;
    let plan_file = to.join(crate::corpus_score::FILE);
    let plan_text = fs::read_to_string(&plan_file)
        .with_context(|| format!("{} has no corpus plan", to.display()))?;
    let have: toml::Table = toml::from_str(&plan_text)?;
    let taken: BTreeSet<&str> = have
        .get("clip")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|c| c.get("id")?.as_str())
        .collect();
    let clips: Vec<&toml::Table> = src
        .get("clip")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_table)
        .collect();
    let mut files: Vec<(PathBuf, String)> = Vec::new();
    let mut stanzas = String::new();
    for id in ids {
        if taken.contains(id.as_str()) {
            bail!("{} has a clip {id} already", plan_file.display());
        }
        let c = clips
            .iter()
            .find(|c| c.get("id").and_then(toml::Value::as_str) == Some(id.as_str()))
            .with_context(|| format!("{} has no clip {id}", from.display()))?;
        let mut t = (*c).clone();
        let start = format!("inputs/{id}.start.presses");
        let from_start = t.get("start").and_then(toml::Value::as_str).unwrap_or("");
        files.push((from.join(from_start), start.clone()));
        t.insert("start".into(), start.into());
        if let Some(f) = t.get("presses").and_then(toml::Value::as_str) {
            let own = format!("inputs/{id}.presses");
            files.push((from.join(f), own.clone()));
            t.insert("presses".into(), own.into());
        }
        let mut one = toml::Table::new();
        one.insert(
            "clip".into(),
            toml::Value::Array(vec![toml::Value::Table(t)]),
        );
        stanzas.push('\n');
        stanzas.push_str(&toml::to_string(&one)?);
    }
    for (_, rel) in &files {
        if to.join(rel).exists() {
            bail!("{} is there already", to.join(rel).display());
        }
    }
    fs::create_dir_all(to.join("inputs"))?;
    for (src_file, rel) in &files {
        fs::copy(src_file, to.join(rel))
            .with_context(|| format!("copying {}", src_file.display()))?;
    }
    let mut text = plan_text.clone();
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&stanzas);
    fs::write(&plan_file, &text)?;
    match crate::plan::load(to) {
        Ok(Some(l)) => {
            fs::write(
                &plan_file,
                crate::clip_presses::with_recipes(&text, &l.hash)?,
            )?;
            Ok(l.hash)
        }
        other => {
            fs::write(&plan_file, &plan_text)?;
            for (_, rel) in &files {
                let _ = fs::remove_file(to.join(rel));
            }
            bail!(
                "the plan with the clips added doesn't read: {:?}",
                other.err()
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up gp serve on a free port that answers every request with
    /// `reply`, and the request lines it was sent.
    fn fake_serve(reply: &'static str) -> (u16, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use std::io::{BufRead as _, BufReader, Write as _};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let s = seen.clone();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let mut r = BufReader::new(&c);
                let mut first = String::new();
                r.read_line(&mut first).unwrap();
                s.lock().unwrap().push(first.trim().to_owned());
                let mut line = String::new();
                while r.read_line(&mut line).is_ok_and(|n| n > 0) && line != "\r\n" {
                    line.clear();
                }
                let mut c = &c;
                let _ = write!(
                    c,
                    "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\n\r\n{reply}"
                );
            }
        });
        (port, seen)
    }

    /// #276: gp capture start and watch find gp serve by the home's
    /// serve.json when no --server is given, and with none say plainly
    /// that no gp serve runs. A temp home; never the real one.
    #[test]
    fn start_and_watch_find_gp_serve_by_the_homes_record() {
        assert!(
            std::env::var("GP_SERVE_URL").is_err(),
            "GP_SERVE_URL is set, so the home's record isn't what is read"
        );
        let d = tempfile::tempdir().unwrap();
        let paths = Paths {
            home: d.path().join("home"),
            store: d.path().join("home/store"),
            roms: d.path().join("roms"),
        };
        let games = d.path().join("games");
        fs::create_dir_all(games.join("moss-hop")).unwrap();
        fs::write(
            games.join("moss-hop/package.toml"),
            "[package]\nname = \"test/moss-hop\"\nversion = \"0.1.0\"\nkind = \"game\"\ntitle = \"Moss Hop\"\n",
        )
        .unwrap();
        fs::write(games.join("moss-hop/roms.toml"), "").unwrap();
        let start_args = || StartArgs {
            run: "moss-hop".into(),
            games: Games {
                games: Some(games.clone()),
            },
            server: Server::default(),
        };
        let watch_args = WatchArgs {
            run: "moss-hop".into(),
            after: 0,
            seconds: Some(0),
            server: Server::default(),
        };
        // No record: both say no gp serve runs, and nothing is asked.
        for e in [
            start(&paths, &start_args()).err().unwrap().to_string(),
            watch(&paths, &watch_args).err().unwrap().to_string(),
        ] {
            assert!(e.contains("no gp serve runs"), "{e}");
            assert!(e.contains("serve.json"), "{e}");
        }
        assert!(!paths.home.join("work/serve/moss-hop").exists());
        // A record of a gp serve on another port: both ask it there.
        let (port, seen) = fake_serve(r#"{"ok": true, "events": [], "says": "on"}"#);
        let file = gp_mcp::asks::serve_file(&paths.home);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(
            &file,
            json!({"pid": std::process::id(), "port": port}).to_string(),
        )
        .unwrap();
        let o = start(&paths, &start_args()).unwrap();
        assert!(
            o.text.contains("The queue is on in gp serve."),
            "{}",
            o.text
        );
        let o = watch(&paths, &watch_args).unwrap();
        assert!(o.text.starts_with("0 events."), "{}", o.text);
        let seen = seen.lock().unwrap().clone();
        assert_eq!(
            seen,
            [
                "POST /api/capture/moss-hop/background/start HTTP/1.0",
                "GET /api/capture/moss-hop/events?after=0 HTTP/1.0"
            ]
        );
    }

    fn caught(v: &[(&str, u64, &[&str])]) -> BTreeMap<String, (u64, BTreeSet<String>)> {
        v.iter()
            .map(|(id, f, m)| {
                (
                    (*id).to_owned(),
                    (*f, m.iter().map(|s| (*s).to_owned()).collect()),
                )
            })
            .collect()
    }

    #[test]
    fn the_cover_is_the_fewest_clips_a_frame_dear() {
        let c = caught(&[
            ("a", 100, &["m1", "m2"]),
            ("b", 10, &["m1"]),
            ("c", 10, &["m2"]),
            ("d", 50, &[]),
        ]);
        // b and c catch both for 20 frames; a would cost 100.
        assert_eq!(cover(&c, usize::MAX), ["b", "c"]);
        assert_eq!(cover(&c, 1), ["b"], "at most one");
        assert!(cover(&caught(&[("d", 5, &[])]), 9).is_empty());
        assert_eq!(kind_of("constant-007"), "constant");
    }

    #[test]
    fn the_grid_holds_each_button_from_each_start() {
        let starts = vec![(PathBuf::from("/s/a.presses"), 10u64)];
        let c = grid_clips(&starts, &[1, 2], 3, 5, |p| {
            vec![
                p.iter()
                    .map(|b| b.to_string())
                    .collect::<Vec<_>>()
                    .join(","),
            ]
        });
        assert_eq!(c.len(), 3, "nothing pressed, then each button");
        assert_eq!(c[0].spans, ["0,0,0,0,0"]);
        assert_eq!(c[1].spans, ["1,1,1,0,0"]);
        assert_eq!(c[2].id, "grid.s0.02");
        assert!(c.iter().all(|x| x.frames == 5 && x.start_frame == 10));
    }

    #[test]
    fn generated_clips_are_the_same_for_a_seed() {
        let starts = vec![
            (PathBuf::from("/s/a.presses"), 10u64),
            (PathBuf::from("/s/b.presses"), 20u64),
        ];
        let args = |seed| GenerateArgs {
            run: "hop".into(),
            games: Games::default(),
            seed,
            count: 5,
            min_frames: 20,
            max_frames: 40,
            rom: None,
        };
        let show = |p: &[u8]| vec![format!("{p:?}")];
        let one = generated_clips(&starts, &[1, 2, 4], &args(7), show);
        assert_eq!(one.len(), 5);
        assert!(one.iter().all(|c| (20..=40).contains(&c.frames)), "{one:?}");
        assert_eq!(one, generated_clips(&starts, &[1, 2, 4], &args(7), show));
        assert_ne!(one, generated_clips(&starts, &[1, 2, 4], &args(8), show));
    }

    /// A set folder is the game's model and files with a corpus plan of
    /// the set's clips that reads back; a start cut short is cut in its
    /// own file.
    #[test]
    fn a_set_is_a_folder_the_corpus_tools_read() {
        let d = tempfile::tempdir().unwrap();
        let game = d.path().join("hop");
        fs::create_dir_all(game.join("inputs")).unwrap();
        fs::write(game.join("model.toml"), "# a model\n").unwrap();
        fs::write(
            game.join("corpus.toml"),
            "[corpus]\nformat = \"1.0.0\"\nname = \"hop\"\nversion = \"1.0.0\"\nrecipes = \"b3:0\"\n\n[target]\ngame = \"hop\"\nrom = \"00\"\n",
        )
        .unwrap();
        let start = game.join("inputs/s.presses");
        fs::write(&start, "gp-presses 0\nframes 20\nright@0-19\n").unwrap();
        let clip = |id: &str, frame: u64| SetClip {
            id: id.into(),
            name: id.into(),
            why: "made up".into(),
            start: start.clone(),
            start_frame: frame,
            spans: vec!["a@0-3".into()],
            frames: 10,
        };
        let set = d.path().join("run/grid");
        let hash = write_set(
            &set,
            &game,
            "grid",
            "a test",
            &[clip("g.1", 20), clip("g.2", 10), clip("g.3", 20)],
        )
        .unwrap();
        let loaded = crate::plan::load(&set).unwrap().unwrap();
        assert_eq!(loaded.hash, hash);
        assert_eq!(loaded.set.clips.len(), 3);
        assert!(set.join("model.toml").is_file());
        assert_eq!(
            fs::read_to_string(set.join("inputs/start-0.presses")).unwrap(),
            "gp-presses 0\nframes 20\nright@0-19\n"
        );
        let cut = crate::clipset::parse_presses(
            &fs::read_to_string(set.join("inputs/start-1.presses")).unwrap(),
        )
        .unwrap();
        assert_eq!(cut.frames, 10);
        assert!(
            !set.join("inputs/start-2.presses").exists(),
            "one file a start"
        );
        // Made again over itself; a folder it didn't make is refused.
        write_set(&set, &game, "grid", "a test", &[clip("g.1", 20)]).unwrap();
        assert!(write_set(&game, &game, "grid", "a test", &[]).is_err());
    }
    #[test]
    fn picked_clips_are_added_to_a_corpus_plan() {
        let d = tempfile::tempdir().unwrap();
        let plan = "[corpus]\nformat = \"1.0.0\"\nname = \"hop\"\nversion = \"1.0.0\"\nrecipes = \"b3:0\"\n\n[target]\ngame = \"hop\"\nrom = \"00\"\n";
        let game = d.path().join("hop");
        fs::create_dir_all(game.join("inputs")).unwrap();
        fs::write(game.join("corpus.toml"), plan).unwrap();
        let start = game.join("inputs/s.presses");
        fs::write(&start, "gp-presses 0\nframes 20\nright@0-19\n").unwrap();
        let set = d.path().join("run/grid");
        let clip = |id: &str| SetClip {
            id: id.into(),
            name: id.into(),
            why: String::new(),
            start: start.clone(),
            start_frame: 20,
            spans: vec!["a@0-3".into()],
            frames: 10,
        };
        write_set(&set, &game, "grid", "a test", &[clip("g.1"), clip("g.2")]).unwrap();
        let to = d.path().join("corpus");
        fs::create_dir_all(&to).unwrap();
        fs::write(to.join("corpus.toml"), plan).unwrap();
        let hash = add_to_plan(&set, &["g.2".into()], &to).unwrap();
        let l = crate::plan::load(&to).unwrap().unwrap();
        assert_eq!(l.hash, hash);
        assert_eq!(l.set.clips.len(), 1);
        assert_eq!(l.set.clips[0].id, "g.2");
        assert!(to.join("inputs/g.2.start.presses").is_file());
        // Again: refused, and the plan is as it was.
        let before = fs::read_to_string(to.join("corpus.toml")).unwrap();
        assert!(add_to_plan(&set, &["g.2".into()], &to).is_err());
        assert!(add_to_plan(&set, &["g.9".into()], &to).is_err());
        assert_eq!(fs::read_to_string(to.join("corpus.toml")).unwrap(), before);
        // A prune's catches read back, with the set's name on each ID.
        let v = json!({"clips": {"g.1": {"frames": 10, "catches": ["m1"]}}});
        let c = prune_catches(&v, Some("grid"));
        assert_eq!(c["grid/g.1"].0, 10);
        assert!(c["grid/g.1"].1.contains("m1"));
    }
}
