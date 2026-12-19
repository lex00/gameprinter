//! `gp bench clips`: Phase 1 of docs/plan-extraction-process.md. It runs
//! the ROM-only clip tools on a game in a home of its own and grades what
//! they find against the game's answer key, which only the grader reads.
//!
//! Ported from game-printer, whose stages were its capture-run loop. Each
//! is gameprinter's piece now:
//!
//! | game-printer's stage | Here, in the bench's home |
//! |---|---|
//! | The run: `gp capture start`, `grid --mode batch`, `generate --start`, `background` | The corpus: `gp corpus score GAME --run real`, every clip made again from the ROM and scored on the hand-written model |
//! | The code matrix: `gp clips matrix --labels rom`, once per seed | `gp corpus reduce GAME` (the routines and branch ways the corpus runs, the untaken ways and the fewest clips that run them all) and `gp capture dense GAME --seed S` once per seed (clips the code chooses) |
//! | The grid: `gp capture grid --code`, then `--drive N` | The dense clips of each seed stand for the driven clips |
//! | A wrong model: the same run on the template with one fact changed | The corpus scored on the hand-written model with the bench file's one change (`--reuse` of the real score) |
//! | Mutants: `gp capture prune --mutants` | `gp model mutants`' mutants (made here by the same code), each scored on the corpus by `gp corpus score --model M --reuse`: a clip the real model played exactly stops at its first split, as prune's fast way did |
//!
//! The grade keeps the plan's measures table. Rows game-printer graded
//! against Moss Hop's source ground truth (elements found, unreachable
//! directions told apart, inputs found) say they need one; a ported game
//! has no source. The report is the same for the same files, ROM
//! and build; its hash leaves out the wall times.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use anyhow::{Context as _, Result, bail};
use clap::{Args, Subcommand};
use gp_evidence::{Hash, Paths};
use serde::Deserialize;
use serde_json::{Value, json};
use toml::Value as Toml;

use crate::Outcome;
use crate::bench_grade::{Grader, jaccard, round3};
use crate::mutants::Mutant;

/// The JSON shape of `gp bench clips`. A change to it bumps this.
pub const CLIPS_SCHEMA: &str = "gp bench clips 5";

#[derive(Subcommand)]
pub enum BenchCmd {
    /// Grade the ROM-only clip tools on a game whose answer key is known
    /// (docs/benchmarks.md). The tools run in a home of their own (--work)
    /// on the hand-written model and mapping, over the game's corpus. Only
    /// the grader reads the answer key. The report holds the measures of
    /// docs/plan-extraction-process.md and the mutants each kind of wrong
    /// model leaves uncaught. Its hash leaves out the times, so a rerun
    /// gives the same hash.
    Clips(ClipsArgs),
    /// Run every stage from scratch and grade it (docs/benchmarks.md). The
    /// start holds only the header the schema needs. Each stage's tools
    /// run on what the stage before left, and their output is graded
    /// against the real model and mapping. The report leads with the
    /// minutes of run time per second of gameplay played exactly. Stage 0
    /// refuses a tool that reads the source or the labels. Each stage's
    /// output has a hash of its own, for telling which stage a change
    /// moved.
    Scratch(crate::bench_scratch::ScratchArgs),
    /// Print the measures tables of the last `gp bench scratch` and `gp
    /// bench clips` runs of a game, from their report.json files. Status
    /// reports quote this table (docs/plan-extraction-process.md, "Guards").
    /// Exits 2 when neither report exists.
    Report(ReportArgs),
}

#[derive(Args, Clone)]
pub struct ReportArgs {
    /// The game whose reports to read.
    pub game: String,
    /// The `gp bench clips` report (default:
    /// $GP_HOME/work/bench/GAME/report.json).
    #[arg(long)]
    pub clips: Option<PathBuf>,
    /// The `gp bench scratch` report (default:
    /// $GP_HOME/work/bench/GAME-scratch/report.json).
    #[arg(long)]
    pub scratch: Option<PathBuf>,
}

#[derive(Args, Clone)]
pub struct ClipsArgs {
    /// The game (its bench file is GAME/bench.toml in the games checkout,
    /// or `--root`), or a bench file.
    pub game: String,
    /// The ROM, instead of the one the package accepts in $GP_ROM_DIR.
    #[arg(long)]
    pub rom: Option<PathBuf>,
    /// The directory the bench file's paths are relative to (default: the
    /// games checkout, $GP_GAMES_DIR).
    #[arg(long)]
    pub root: Option<PathBuf>,
    /// The bench's own home, made afresh (default:
    /// $GP_HOME/work/bench/GAME). A folder that isn't a bench's is refused.
    #[arg(long)]
    pub work: Option<PathBuf>,
    /// Score at most N mutants, spread over the kinds, or `all` of them;
    /// it wins over the bench file's `[bench] mutants`, and with neither
    /// the bench scores 20. The report says how many were made and how
    /// many scored.
    #[arg(long, value_parser = parse_cap)]
    pub mutants: Option<Cap>,
}

/// How many mutants a bench scores: at most a number, or every one made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(untagged, expecting = "a number of mutants or \"all\"")]
pub enum Cap {
    At(usize),
    #[serde(deserialize_with = "all_word")]
    All,
}

fn all_word<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<(), D::Error> {
    let s = String::deserialize(d)?;
    if s == "all" {
        Ok(())
    } else {
        Err(serde::de::Error::custom(format!(
            "mutants is a number or \"all\", not {s:?}"
        )))
    }
}

fn parse_cap(s: &str) -> std::result::Result<Cap, String> {
    if s == "all" {
        return Ok(Cap::All);
    }
    s.parse()
        .map(Cap::At)
        .map_err(|_| format!("{s:?}: give a number of mutants or all"))
}

impl std::fmt::Display for Cap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::At(n) => write!(f, "{n}"),
            Self::All => f.write_str("all"),
        }
    }
}

pub(crate) fn run(cmd: &BenchCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
        BenchCmd::Clips(a) => {
            let v = clips(paths, a)?;
            Ok(Outcome::ok(v.clone(), text_of(&v)))
        }
        BenchCmd::Scratch(a) => {
            let v = crate::bench_scratch::scratch(paths, a)?;
            Ok(crate::bench_scratch::outcome_of(v))
        }
        BenchCmd::Report(a) => Ok(report(paths, a)),
    }
}

/// `gp bench report`: the last reports' tables.
pub(crate) fn report(paths: &Paths, a: &ReportArgs) -> Outcome {
    let bench = paths.home.join("work").join("bench");
    let read = |p: PathBuf| -> Option<(PathBuf, Value)> {
        let v = serde_json::from_str(&fs::read_to_string(&p).ok()?).ok()?;
        Some((p, v))
    };
    let scratch = read(a.scratch.clone().unwrap_or_else(|| {
        bench
            .join(format!("{}-scratch", a.game))
            .join("report.json")
    }));
    let clips = read(
        a.clips
            .clone()
            .unwrap_or_else(|| bench.join(&a.game).join("report.json")),
    );
    let mut text = Vec::new();
    if let Some((p, v)) = &scratch {
        text.push(format!("From {}", p.display()));
        text.push(crate::bench_scratch::text_of(v));
    }
    if let Some((p, v)) = &clips {
        text.push(format!("From {}", p.display()));
        text.push(text_of(v));
    }
    let found = scratch.is_some() || clips.is_some();
    if !found {
        text.push(format!(
            "no bench report for {} under {}; run gp bench scratch or gp bench clips",
            a.game,
            bench.display()
        ));
    }
    Outcome {
        json: json!({"scratch": scratch.map(|x| x.1), "clips": clips.map(|x| x.1)}),
        text: text.join("\n\n"),
        exit: if found { 0 } else { 2 },
    }
}

// The bench file.

#[derive(Deserialize)]
struct BenchFile {
    bench: Head,
    wrong_model: WrongModel,
}

/// The bench file's `[bench]`. game-printer's `baselines`, `search_rows`,
/// `generate_steps`, `background_steps` and `drive` fed its capture run;
/// they are read and not used.
#[derive(Deserialize, Clone)]
pub(crate) struct Head {
    /// The game's package folder, under the root.
    pub(crate) template: PathBuf,
    /// A folder under the root whose files are laid over the bench's copy
    /// of the package: a corpus (corpus.toml and inputs/) for a template
    /// that has none of its own.
    #[serde(default)]
    pub(crate) corpus: Option<PathBuf>,
    /// The ROM, under the root; default: the one the package accepts.
    #[serde(default)]
    pub(crate) rom: Option<PathBuf>,
    pub(crate) seeds: Vec<u64>,
    /// `gp capture dense`'s press sequences a seed.
    #[serde(default = "dense_budget")]
    pub(crate) dense_budget: u64,
    /// `gp capture dense`'s clips to choose.
    #[serde(default = "dense_keep")]
    pub(crate) dense_keep: u64,
    /// The most mutants to score, or `"all"` (`gp bench clips --mutants`
    /// wins over it; default `DEFAULT_MUTANTS`).
    #[serde(default)]
    pub(crate) mutants: Option<Cap>,
    /// Score every clip a mutant's clips are scored on and keep the table
    /// of which clips caught which mutants (`catches_by_clip`). Without
    /// it a pass stops at its first worse clip (`gp corpus score
    /// --stop-at-worse`), which catches the same mutants sooner.
    #[serde(default)]
    pub(crate) catches: bool,
    #[serde(default)]
    #[allow(dead_code)]
    baselines: Option<PathBuf>,
    #[serde(default)]
    #[allow(dead_code)]
    search_rows: Option<usize>,
    #[serde(default)]
    #[allow(dead_code)]
    generate_steps: Option<u64>,
    #[serde(default)]
    #[allow(dead_code)]
    background_steps: Option<u64>,
    #[serde(default)]
    #[allow(dead_code)]
    drive: Option<u64>,
}

impl Head {
    /// The game's package folder. `gp bench scratch` takes only its corpus
    /// (template.toml, corpus.toml, inputs/) into the sealed folder, never
    /// its model, mapping or hooks.
    pub(crate) fn package(&self, root: &Path) -> PathBuf {
        root.join(&self.template)
    }
}

fn dense_budget() -> u64 {
    400
}

fn dense_keep() -> u64 {
    15
}

/// The mutants a bench scores when neither its file nor the command gives
/// a cap: each is a score of the whole corpus, a minute or more on a large
/// model, so this ends within the hour.
pub(crate) const DEFAULT_MUTANTS: usize = 20;

/// The mutants a bench scores: its cap, where the cap came from, how many
/// the model has in all, and the ones chosen.
pub(crate) struct MutantPlan {
    pub(crate) cap: Cap,
    pub(crate) cap_from: &'static str,
    /// The mutants made, presentation left out.
    pub(crate) made: usize,
    pub(crate) made_by_kind: BTreeMap<&'static str, usize>,
    /// The mutants on presentation paths, which no clip can catch.
    pub(crate) presentation_left_out: usize,
    pub(crate) chosen: Vec<crate::mutants::Made>,
}

/// The cap is the command's `--mutants`, else the bench file's `[bench]
/// mutants`, else `DEFAULT_MUTANTS`; the mutants are spread over the kinds
/// (crate::mutants::spread), and only those are made.
pub(crate) fn mutant_plan(real: &Toml, file: Option<Cap>, flag: Option<Cap>) -> MutantPlan {
    let (cap, cap_from) = match (flag, file) {
        (Some(n), _) => (n, "--mutants"),
        (None, Some(n)) => (n, "the bench file"),
        (None, None) => (Cap::At(DEFAULT_MUTANTS), "the default"),
    };
    let s = crate::mutants::spread(
        real,
        match cap {
            Cap::At(n) => Some(n),
            Cap::All => None,
        },
    );
    MutantPlan {
        cap,
        cap_from,
        made: s.made,
        made_by_kind: s.made_by_kind,
        presentation_left_out: s.presentation_left_out,
        chosen: s.chosen,
    }
}

/// A share with its 95% Wilson interval: `caught` of `n`, the interval
/// `(low, high)`. None for no trials.
pub(crate) fn wilson(caught: f64, n: f64) -> Option<(f64, f64)> {
    if n <= 0.0 {
        return None;
    }
    let z = 1.96_f64;
    let p = caught / n;
    let z2 = z * z;
    let denom = 1.0 + z2 / n;
    let center = (p + z2 / (2.0 * n)) / denom;
    let half = z * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt() / denom;
    Some(((center - half).max(0.0), (center + half).min(1.0)))
}

/// The share of the made mutants a clip set catches, estimated from the
/// scored ones: each kind's caught share weighted by its share of the
/// made (kind k weighs made_k / made, over the kinds that were scored),
/// with a 95% Wilson interval at the stratified sample's effective size
/// (1 / sum of w_k^2 / scored_k, which is the number scored when there is
/// one kind or every kind is scored in proportion). Each row is (made,
/// scored, caught) of a kind. None when nothing was scored.
pub(crate) fn weighted_share(kinds: &[(u64, u64, u64)]) -> Option<(f64, f64, f64)> {
    let scored: Vec<&(u64, u64, u64)> = kinds.iter().filter(|k| k.1 > 0).collect();
    let made: u64 = scored.iter().map(|k| k.0).sum();
    if made == 0 {
        return None;
    }
    let mut share = 0.0;
    let mut inv = 0.0;
    for &&(m, n, c) in &scored {
        let w = m as f64 / made as f64;
        share += w * c as f64 / n as f64;
        inv += w * w / n as f64;
    }
    let n_eff = 1.0 / inv;
    let (low, high) = wilson(share * n_eff, n_eff)?;
    Some((share, low, high))
}

/// Writes the chosen mutants, and only those, to DIR/mutants.toml.
pub(crate) fn write_mutants(dir: &Path, plan: &MutantPlan) -> Result<PathBuf> {
    let list: Vec<Mutant> = plan.chosen.iter().map(|m| m.mutant.clone()).collect();
    let file = dir.join("mutants.toml");
    fs::write(&file, crate::mutants::file_text(&list)?)
        .with_context(|| format!("writing {}", file.display()))?;
    Ok(file)
}

#[derive(Deserialize)]
struct WrongModel {
    says: String,
    set: BTreeMap<String, Toml>,
}

/// The bench file and the game's name: GAME is the game's own
/// `GAME/bench.toml` under the root (the games checkout: the tool knows no
/// game by name, so it holds no game's bench), or a bench file's path. A
/// bench file named `bench.toml` is its folder's game's.
pub(crate) fn bench_file(game: &str, root: &Path) -> Result<(PathBuf, String)> {
    if game.ends_with(".toml") {
        let f = fs::canonicalize(game).with_context(|| format!("reading {game}"))?;
        let g = if f.file_name().is_some_and(|n| n == "bench.toml") {
            f.parent().and_then(Path::file_name)
        } else {
            f.file_stem()
        }
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
        return Ok((f, g));
    }
    let f = root.join(game).join("bench.toml");
    if !f.is_file() {
        bail!(
            "{game} has no bench: no {} (a game's bench is its folder's bench.toml in the games checkout)",
            f.display()
        );
    }
    Ok((f, game.to_owned()))
}

/// The root a bench file's paths are under: `--root`, else the games
/// checkout.
pub(crate) fn root_of(given: Option<&Path>) -> Result<PathBuf> {
    let r = match given {
        Some(r) => r.to_owned(),
        None => std::env::var_os("GP_GAMES_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .context(
                "give the bench's root with --root, or set GP_GAMES_DIR to a games checkout",
            )?,
    };
    fs::canonicalize(&r).with_context(|| format!("the bench's root {}", r.display()))
}

/// The ROM: given, the bench file's, or the one the package accepts.
pub(crate) fn rom_of(
    given: Option<&Path>,
    head: &Head,
    root: &Path,
    game: &Path,
    paths: &Paths,
) -> Result<PathBuf> {
    if let Some(r) = given {
        return Ok(fs::canonicalize(r)?);
    }
    if let Some(r) = &head.rom {
        return Ok(root.join(r));
    }
    let t: Toml = toml::from_str(
        &fs::read_to_string(game.join("template.toml"))
            .with_context(|| format!("reading {}", game.join("template.toml").display()))?,
    )?;
    crate::model_static::template_rom(game, &t, paths)
}

/// A fresh bench folder: one that is a bench's is cleared, any other
/// refused.
pub(crate) fn fresh_work(work: &Path, what: &str) -> Result<PathBuf> {
    let marker = work.join("bench.marker");
    if work.exists() {
        if !marker.exists() {
            bail!(
                "{} exists and isn't a bench's folder; give another --work",
                work.display()
            );
        }
        fs::remove_dir_all(work).with_context(|| format!("clearing {}", work.display()))?;
    }
    fs::create_dir_all(work)?;
    fs::write(&marker, format!("{what}\n"))?;
    Ok(fs::canonicalize(work)?)
}

// The tools, run in the bench's home.

#[derive(Clone)]
pub(crate) struct Tools {
    pub(crate) gp: PathBuf,
    pub(crate) home: PathBuf,
    /// The folder each tool runs in.
    pub(crate) root: PathBuf,
    /// A macOS sandbox profile each tool runs under (`sandbox-exec -f`).
    pub(crate) sandbox: Option<PathBuf>,
    /// More environment for each tool.
    pub(crate) env: Vec<(String, PathBuf)>,
}

impl Tools {
    /// Runs `gp ARGS` in the bench's home and returns its stdout.
    pub(crate) fn gp(&self, args: &[&str]) -> Result<String> {
        self.gp_exit(args, false).map(|(o, _)| o)
    }

    /// [`Self::gp`], and with `allow_1` an exit of 1 (a stage that failed,
    /// which is a finding, not a broken bench) is returned as `true`.
    pub(crate) fn gp_exit(&self, args: &[&str], allow_1: bool) -> Result<(String, bool)> {
        let mut cmd = match &self.sandbox {
            Some(profile) => {
                let mut c = Command::new("/usr/bin/sandbox-exec");
                c.arg("-f").arg(profile).arg(&self.gp);
                c
            }
            None => Command::new(&self.gp),
        };
        for (k, v) in &self.env {
            cmd.env(k, v);
        }
        // The benches measure the ROM-only tools, with no LLM or agent
        // (docs/plan-extraction-process.md).
        cmd.env("GP_REQUEST_AGENT", "off")
            .env("GP_CLIP_AGENT", "off")
            .env_remove("GP_WORKER");
        let out = cmd
            .args(args)
            .current_dir(&self.root)
            .env("GP_HOME", &self.home)
            .env("GP_STORE", self.home.join("store"))
            .env("GP_ROM_DIR", self.home.join("roms"))
            .output()
            .with_context(|| format!("running gp {}", args.join(" ")))?;
        if allow_1 && out.status.code() == Some(1) {
            return Ok((String::from_utf8_lossy(&out.stdout).into_owned(), true));
        }
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            let tail: Vec<&str> = err
                .lines()
                .rev()
                .filter(|l| !l.trim().is_empty())
                .take(8)
                .collect();
            bail!(
                "gp {} failed ({}):\n{}",
                args.join(" "),
                out.status,
                tail.into_iter().rev().collect::<Vec<_>>().join("\n")
            );
        }
        Ok((String::from_utf8_lossy(&out.stdout).into_owned(), false))
    }

    pub(crate) fn json(&self, args: &[&str]) -> Result<Value> {
        self.json_exit(args, false).map(|(v, _)| v)
    }

    /// [`Self::json`], an exit of 1 allowed when `allow_1`.
    pub(crate) fn json_exit(&self, args: &[&str], allow_1: bool) -> Result<(Value, bool)> {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let (text, failed) = self.gp_exit(&all, allow_1)?;
        let v = serde_json::from_str(&text)
            .with_context(|| format!("gp {}: not JSON", args.join(" ")))?;
        Ok((v, failed))
    }
}

pub(crate) fn s(p: &Path) -> String {
    p.display().to_string()
}

/// Copies a package's files (not a `target/` build folder).
pub(crate) fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    let mut entries: Vec<_> = fs::read_dir(from)?.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        let dest = to.join(e.file_name());
        if p.is_dir() {
            if e.file_name() != "target" {
                copy_dir(&p, &dest)?;
            }
        } else {
            fs::copy(&p, &dest)?;
        }
    }
    Ok(())
}

/// A bench's home with the ROM in its ROM folder, so the tools find it by
/// its hash.
pub(crate) fn home_with_rom(home: &Path, rom: &Path) -> Result<()> {
    let roms = home.join("roms");
    fs::create_dir_all(&roms)?;
    // A bench's own home: the runner check leaves its tools' calls be.
    fs::write(
        home.join(gp_mcp::steps::BENCH_HOME),
        "a bench's home: its tools run here, outside the loop\n",
    )?;
    fs::copy(
        rom,
        roms.join(rom.file_name().context("the ROM's file name")?),
    )?;
    Ok(())
}

/// One of a game's sets the person's ROM folder doesn't hold: the bench
/// leaves out the clips that play it, and its report names them.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct MissingSet {
    pub(crate) set: String,
    pub(crate) sha256: String,
    pub(crate) clips: Vec<String>,
}

/// The game's other sets (each `[[rom.entry]]` of `game`'s package.toml
/// but the scored one), found by hash in `from`, the person's ROM folder,
/// and written into the bench home's ROM folder, so `gp corpus score` there
/// finds the ROM each clip plays (bench-home-has-every-rom-set). A set
/// `from` doesn't hold comes back with the clips of `game`'s corpus that
/// play it.
pub(crate) fn home_with_sets(home: &Path, game: &Path, from: &Path) -> Result<Vec<MissingSet>> {
    let others: Vec<crate::clipset::PackageSet> = crate::clipset::package_sets(game)
        .into_iter()
        .filter(|s| !s.scored && !s.sha256.is_empty())
        .collect();
    if others.is_empty() {
        return Ok(Vec::new());
    }
    let wanted: Vec<String> = others.iter().map(|s| s.sha256.clone()).collect();
    let found = crate::roms::find(&wanted, &[], from)?;
    let clips = crate::clipset::read_game(game)?.clips;
    // Apart from the scored ROM's file, so no name meets it.
    let roms = home.join("roms").join("sets");
    fs::create_dir_all(&roms)?;
    let mut missing = Vec::new();
    for s in &others {
        match found.get(&s.sha256) {
            Some(rom) => {
                let name = if s.system.is_empty() {
                    &s.id
                } else {
                    &s.system
                };
                let ext = match rom.platform {
                    crate::roms::Platform::Arcade => "zip",
                    crate::roms::Platform::Nes => "nes",
                };
                fs::write(roms.join(format!("{name}.{ext}")), &rom.bytes)?;
            }
            None => missing.push(MissingSet {
                set: s.id.clone(),
                sha256: s.sha256.clone(),
                clips: clips
                    .iter()
                    .filter(|r| r.set == s.id || (!s.system.is_empty() && r.set == s.system))
                    .map(|r| r.id.clone())
                    .collect(),
            }),
        }
    }
    Ok(missing)
}

/// The bench's copy of a game with the clips `ids` left out of its corpus
/// plan, and the plan's recipe-set hash made again for the clips left, so
/// the copy scores as a corpus of its own. Only a plan: an older
/// `clips.toml` is refused.
pub(crate) fn leave_out(game: &Path, ids: &BTreeSet<String>) -> Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let file = game.join(crate::corpus_score::FILE);
    if crate::plan::load(game)?.is_none() {
        bail!(
            "{} isn't a corpus plan, so the bench can't leave out the {} clips of a set the ROM folder doesn't hold",
            file.display(),
            ids.len()
        );
    }
    let mut t: toml::Table = fs::read_to_string(&file)
        .with_context(|| format!("reading {}", file.display()))?
        .parse()
        .with_context(|| file.display().to_string())?;
    if let Some(Toml::Array(a)) = t.get_mut("clip") {
        a.retain(|c| {
            !c.get("id")
                .and_then(Toml::as_str)
                .is_some_and(|id| ids.contains(id))
        });
    }
    fs::write(&file, toml::to_string(&t)?)?;
    let hash = crate::plan::load(game)?
        .context("the plan, read again")?
        .hash;
    if let Some(Toml::Table(c)) = t.get_mut("corpus") {
        c.insert("recipes".into(), Toml::String(hash));
    }
    fs::write(&file, toml::to_string(&t)?)?;
    Ok(())
}

/// Each clip's row of a `gp corpus score --json`, by ID.
pub(crate) fn score_rows(v: &Value) -> BTreeMap<String, Value> {
    // `gp corpus score --json` keeps them in its score record.
    let rows = if v["clips"].is_array() {
        &v["clips"]
    } else {
        &v["record"]["predicate"]["clips"]
    };
    rows.as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| Some((r["id"].as_str()?.to_owned(), r.clone())))
        .collect()
}

/// The clips a score is worse on than the real model's: one that fails
/// where it passed, fails more (a higher score or fewer frames together)
/// or can't be made. A row no clip was scored for (the pass stopped at an
/// earlier worse clip, `--stop-at-worse`) is no clip's catch.
pub(crate) fn worse(real: &BTreeMap<String, Value>, other: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for (id, r) in score_rows(other) {
        let Some(b) = real.get(&id) else { continue };
        if r.get("not_scored").is_some_and(|x| !x.is_null()) {
            continue;
        }
        if row_worse(b, &r) {
            out.push(id);
        }
    }
    out
}

/// Whether one clip's row `r` is worse than the real model's row `b`: an
/// error where `b` had none, an exact clip no longer exact, a higher score
/// or a lower permille. `gp corpus score --stop-at-worse` stops on the
/// same rule.
pub(crate) fn row_worse(b: &Value, r: &Value) -> bool {
    let err = |x: &Value| x.get("error").is_some_and(|e| !e.is_null());
    if err(r) {
        !err(b)
    } else if err(b) {
        false
    } else {
        (b["exact"] == true && r["exact"] != true)
            || r["score"].as_u64().unwrap_or(0) > b["score"].as_u64().unwrap_or(0)
            || r["permille"].as_u64().unwrap_or(0) < b["permille"].as_u64().unwrap_or(0)
    }
}

/// A model folder (model.toml and the real mapping) holding `text`, for
/// `--model`.
/// `--model`, with the package's hook crate beside it: `gp corpus score
/// --model` builds a model's hooks from the folder it is given
/// (crate::module::built_for), keyed by their code, so every mutant shares
/// one build.
fn model_dir(dir: &Path, text: &str, mapping: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    with_hooks(mapping.parent().unwrap_or(Path::new(".")), dir)?;
    fs::write(dir.join(gp_model::MODEL_FILE), text)?;
    if mapping.is_file() {
        fs::copy(mapping, dir.join(gp_interp::mapping::MAPPING_FILE))?;
    }
    Ok(())
}

/// The package's hook crate (ext/ and its Cargo.lock) copied into `dir`
/// when `dir` has none, so a model folder given with `--model` builds the
/// hooks its model names.
pub(crate) fn with_hooks(package: &Path, dir: &Path) -> Result<()> {
    if package.join("ext").is_dir() && !dir.join("ext").exists() {
        copy_dir(&package.join("ext"), &dir.join("ext"))?;
        for f in ["Cargo.lock", "package.toml", "template.toml"] {
            if package.join(f).is_file() && !dir.join(f).exists() {
                fs::copy(package.join(f), dir.join(f))?;
            }
        }
    }
    Ok(())
}

/// A package.toml for the bench's copy `game` of a template that has none
/// (`template`, a folder of template.toml and a model): one scored ROM
/// entry, the ROM's hash `sha`, with the manifest's source and its asset
/// map, which the copy reads by its path in the template's own place. The
/// corpus tools read a package's ROM entry; a template names its ROM in
/// template.toml instead. A copy that has a package.toml keeps it.
pub(crate) fn package_of_template(template: &Path, game: &Path, sha: &str) -> Result<()> {
    let out = game.join("package.toml");
    let manifest = template.join("template.toml");
    if out.exists() || !manifest.is_file() {
        return Ok(());
    }
    let t: toml::Table = fs::read_to_string(&manifest)
        .with_context(|| format!("reading {}", manifest.display()))?
        .parse()
        .with_context(|| manifest.display().to_string())?;
    let get = |table: &str, key: &str| {
        t.get(table)
            .and_then(|v| v.get(key))
            .and_then(Toml::as_str)
            .unwrap_or("")
            .to_owned()
    };
    let id = get("template", "id");
    let mut package = toml::Table::new();
    package.insert("name".into(), id.clone().into());
    package.insert("version".into(), "0.1.0".into());
    package.insert("kind".into(), "game".into());
    package.insert("title".into(), get("template", "title").into());
    let mut entry = toml::Table::new();
    let source = get("source", "id");
    entry.insert(
        "id".into(),
        (if source.is_empty() { id } else { source }).into(),
    );
    entry.insert("role".into(), "scored".into());
    entry.insert("sha256".into(), sha.into());
    let platform = get("source", "platform");
    entry.insert(
        "platform".into(),
        (if platform.is_empty() {
            "nes".into()
        } else {
            platform
        })
        .into(),
    );
    let map = get("recipe", "asset_map");
    if !map.is_empty() {
        let at = template.join(&map);
        let at = fs::canonicalize(&at)
            .with_context(|| format!("{}: recipe.asset_map {map}", manifest.display()))?;
        entry.insert("asset_map".into(), s(&at).into());
    }
    let mut rom = toml::Table::new();
    rom.insert("entry".into(), Toml::Array(vec![Toml::Table(entry)]));
    let mut all = toml::Table::new();
    all.insert("package".into(), Toml::Table(package));
    all.insert("rom".into(), Toml::Table(rom));
    fs::write(
        &out,
        format!(
            "# Written by gp bench clips for its copy of the template {}.\n{}",
            template.display(),
            toml::to_string(&all)?
        ),
    )?;
    Ok(())
}

pub fn clips(paths: &Paths, a: &ClipsArgs) -> Result<Value> {
    let t0 = Instant::now();
    let mut times: BTreeMap<&'static str, f64> = BTreeMap::new();
    let mut clock = Instant::now();
    let mut lap = |name: &'static str, clock: &mut Instant| {
        times.insert(name, round3(clock.elapsed().as_secs_f64()));
        *clock = Instant::now();
    };
    let root = root_of(a.root.as_deref())?;
    let (spec_file, game) = bench_file(&a.game, &root)?;
    let spec: BenchFile = toml::from_str(
        &fs::read_to_string(&spec_file)
            .with_context(|| format!("reading {}", spec_file.display()))?,
    )
    .with_context(|| spec_file.display().to_string())?;
    let grader = Grader::load(&root, &spec_file)?;
    let template = spec.bench.package(&root);
    let rom = rom_of(a.rom.as_deref(), &spec.bench, &root, &template, paths)?;
    let rom_bytes = fs::read(&rom).with_context(|| format!("reading the ROM {}", rom.display()))?;
    let sha = crate::roms::sha256_of(&rom_bytes)?;
    let real_text = fs::read_to_string(template.join(gp_model::MODEL_FILE))?;
    let real: Toml = toml::from_str(&real_text)?;
    let (answer, _) = grader.answer()?;

    // The bench's home, made afresh, with a copy of the package: no tool
    // writes in the games checkout.
    let work = fresh_work(
        &a.work
            .clone()
            .unwrap_or_else(|| paths.home.join("work").join("bench").join(&game)),
        "gp bench clips",
    )?;
    let g = work.join("game");
    copy_dir(&template, &g)?;
    if let Some(c) = &spec.bench.corpus {
        let c = root.join(c);
        copy_dir(&c, &g).with_context(|| format!("copying the corpus {}", c.display()))?;
    }
    package_of_template(&template, &g, &sha)?;
    let tools = Tools {
        gp: std::env::current_exe().context("finding the gp binary")?,
        home: work.join("home"),
        root: work.clone(),
        sandbox: None,
        env: vec![("GP_GAMES_DIR".into(), root.clone())],
    };
    home_with_rom(&tools.home, &rom)?;
    // Every other set the clips play, from the person's ROM folder; the
    // clips of a set it doesn't hold are left out, and the report says so.
    let missing = home_with_sets(&tools.home, &g, &paths.roms)?;
    leave_out(
        &g,
        &missing
            .iter()
            .flat_map(|m| m.clips.iter().cloned())
            .collect(),
    )?;
    let gs = s(&g);

    // The corpus on the real model.
    let (real_score, real_failed) =
        tools.json_exit(&["corpus", "score", &gs, "--run", "real"], true)?;
    let real_file = work.join("real.json");
    fs::write(&real_file, serde_json::to_string_pretty(&real_score)?)?;
    let real_rows = score_rows(&real_score);
    lap("run", &mut clock);

    // The code the corpus runs, and the dense clips of each seed.
    let reduce = tools.json(&["corpus", "reduce", &gs])?;
    let mut dense = Vec::new();
    for &seed in &spec.bench.seeds {
        let into = work.join(format!("dense-{seed}"));
        let d = tools.json(&[
            "capture",
            "dense",
            &gs,
            "--seed",
            &seed.to_string(),
            "--budget",
            &spec.bench.dense_budget.to_string(),
            "--keep",
            &spec.bench.dense_keep.to_string(),
            "--into",
            &s(&into),
        ])?;
        dense.push(d);
    }
    lap("matrix", &mut clock);

    // The wrong model.
    let wrong = Mutant {
        name: "wrong-model".into(),
        says: spec.wrong_model.says.clone(),
        set: spec.wrong_model.set.clone(),
        ..Mutant::default()
    };
    let mapping = template.join(gp_interp::mapping::MAPPING_FILE);
    let wrong_dir = work.join("wrong-model");
    model_dir(
        &wrong_dir,
        &crate::mutants::mutate(&real_text, &wrong)?,
        &mapping,
    )?;
    let reuse = s(&real_file);
    let score_on = |dir: &Path, run: &str, stop: bool| {
        let d = s(dir);
        let mut args = vec![
            "corpus",
            "score",
            gs.as_str(),
            "--run",
            run,
            "--model",
            d.as_str(),
            "--reuse",
            reuse.as_str(),
        ];
        if stop {
            args.push("--stop-at-worse");
        }
        tools.json_exit(&args, true)
    };
    let (wrong_score, wrong_failed) = score_on(&wrong_dir, "real", false)?;
    let wrong_worse = worse(&real_rows, &wrong_score);
    lap("wrong_model", &mut clock);

    // Mutants of the real model, scored on the corpus.
    let plan = mutant_plan(&real, spec.bench.mutants, a.mutants);
    write_mutants(&work, &plan)?;
    let made = plan.made;
    let chosen = plan.chosen.len();
    let limited = chosen < made;
    let mut by_kind: BTreeMap<&str, (u64, u64, u64)> = crate::mutants::KINDS
        .iter()
        .map(|(k, _)| (*k, (0, 0, 0)))
        .collect();
    let mut uncaught = Vec::new();
    let mut invalid = Vec::new();
    let mut catches: BTreeMap<String, Vec<String>> = BTreeMap::new();
    // A pass stops at its first worse clip unless the bench keeps the
    // catches table.
    let stop = !spec.bench.catches;
    let mut stopped_passes = 0u64;
    let mut pass_seconds: Vec<Value> = Vec::new();
    let mdir = work.join("mutant");
    for made_one in &plan.chosen {
        let (m, kind, path, what) = (
            &made_one.mutant,
            made_one.kind,
            &made_one.path,
            &made_one.what,
        );
        let e = by_kind.entry(kind).or_default();
        let pass_t0 = Instant::now();
        let scored = crate::mutants::mutate(&real_text, m)
            .and_then(|text| model_dir(&mdir, &text, &mapping))
            .and_then(|()| score_on(&mdir, "real", stop));
        let v = match scored {
            Ok((v, _)) => v,
            Err(err) => {
                e.2 += 1;
                invalid.push(json!({"mutant": m.name, "part": path, "change": what,
                    "error": format!("{err:#}").lines().last().unwrap_or("").to_owned()}));
                continue;
            }
        };
        e.1 += 1;
        let pass_stopped = v["affected"]["stopped_at_worse"] == true;
        stopped_passes += u64::from(pass_stopped);
        // Where each pass's time went: its own seconds and its clips'.
        let clip_seconds: BTreeMap<String, Value> = score_rows(&v)
            .into_iter()
            .filter_map(|(id, r)| Some((id, r.get("seconds")?.clone())))
            .collect();
        pass_seconds.push(json!({"mutant": m.name,
            "seconds": round3(pass_t0.elapsed().as_secs_f64()),
            "stopped": pass_stopped, "clips": clip_seconds}));
        let w = worse(&real_rows, &v);
        if w.is_empty() {
            uncaught.push(json!({
                "mutant": m.name, "kind": kind, "part": path, "change": what,
                "lives_in": grader.lives_in(path, &answer),
            }));
        } else {
            e.0 += 1;
            if !stop {
                for id in w {
                    catches.entry(id).or_default().push(m.name.clone());
                }
            }
        }
    }
    lap("mutants", &mut clock);
    // The headline: the caught share of the made, weighted by kind, with
    // its interval; and each kind's own.
    let kind_rows: Vec<(u64, u64, u64)> = crate::mutants::KINDS
        .iter()
        .map(|(k, _)| {
            let (c, t, _) = by_kind.get(k).copied().unwrap_or_default();
            (plan.made_by_kind.get(k).copied().unwrap_or(0) as u64, t, c)
        })
        .collect();
    let estimate = weighted_share(&kind_rows);
    let estimate_json = estimate.map_or(
        Value::Null,
        |(p, lo, hi)| json!({"share": round3(p), "low": round3(lo), "high": round3(hi)}),
    );
    let run_clips = real_rows.len();
    let (caught, tried): (u64, u64) = by_kind
        .values()
        .fold((0, 0), |(c, t), x| (c + x.0, t + x.1));

    // The grade.
    let p = &reduce["plan"];
    let ways = reduce["untaken"].as_array().map_or(0, Vec::len);
    let counted_untaken = reduce["untaken"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|u| u["counted"] == true)
        .count();
    let recipes = |d: &Value| -> BTreeSet<String> {
        d["clips"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| format!("{} {}", c["start"], c["presses"]))
            .collect()
    };
    let seeds_jaccard = dense
        .get(1)
        .map(|d| round3(jaccard(&recipes(&dense[0]), &recipes(d))));
    let dense_line: Vec<String> = dense
        .iter()
        .zip(&spec.bench.seeds)
        .map(|(d, s)| {
            let k = &d["kept"]["search"];
            format!(
                "seed {s}: {} clips, {} frames, {} branch ways (the corpus: {})",
                k["clips"], k["frames"], k["branches"], d["pool"]["branches"]
            )
        })
        .collect();
    let exact = real_rows.values().filter(|r| r["exact"] == true).count();
    let no_key = "not graded: it needs a ground truth written from the game's source (game-printer graded Moss Hop's); this game has none";
    let hand_inputs = [
        "the state mapping (mapping.toml), written by a person",
        "the model the clips are scored on (model.toml), written by a person",
        "the corpus clips' presses (corpus.toml, inputs/), played by a person",
    ];
    let measures = json!([
        {"measure": "Elements found from the ROM", "value": no_key},
        {"measure": "Branch directions found",
         "value": format!("{} branch ways untaken (one way or neither) in the routines the corpus runs, {} of them in level code; covering what it takes needs {} clips by stage, {} not by stage",
            ways, counted_untaken, p["cover_by_stage"], p["cover_not_by_stage"])},
        {"measure": "Unreachable told apart", "value": no_key},
        {"measure": "Inputs found", "value": no_key},
        {"measure": "Coverage filled", "value": dense_line.join("; ")},
        {"measure": "Clips needed",
         "value": format!("{} of the corpus's {} clips ({} of {} own frames), by gp corpus reduce",
            p["kept"], p["clips"], p["kept_frames"], p["all_frames"])},
        {"measure": "Wrong models caught",
         "value": format!("{}; {caught} of {tried} mutants scored, by the corpus's {run_clips} clips ({chosen} scored of the {made} made, at most {} by {}; {} on presentation paths left out)",
            estimate.map_or("none scored".to_owned(), |(p, lo, hi)| format!(
                "an estimated {:.1}% of the made (95% interval {:.1}% to {:.1}%, each kind weighted by its share of the made)",
                p * 100.0, lo * 100.0, hi * 100.0)),
            plan.cap, plan.cap_from, plan.presentation_left_out),
         "detail": "Per kind below. A mutant is caught when a clip scores worse on it than on the hand-written model; dropping a mapping field isn't a mutant the existing code can make (it edits model.toml only)"},
        {"measure": "Stable targets",
         "value": format!("dense clips Jaccard {} across seeds; the wrong model ({}) {} on {} clips",
            seeds_jaccard.map_or("-".into(), |x| x.to_string()), spec.wrong_model.says,
            if wrong_worse.is_empty() { "isn't caught" } else { "is caught" }, wrong_worse.len())},
        {"measure": "Hand or LLM steps",
         "value": format!("0 of the bench's {} steps; {} inputs written by hand", 5, hand_inputs.len()),
         "detail": hand_inputs},
    ]);
    let mut v = json!({
        "schema": CLIPS_SCHEMA,
        "bench": spec_file.display().to_string(),
        "rom_sha256": sha,
        "measures": measures,
        "corpus": {"clips": run_clips, "exact": exact, "failed": real_failed},
        "sets_left_out": missing.iter().map(|m| json!({"set": m.set, "sha256": m.sha256, "clips": m.clips})).collect::<Vec<_>>(),
        "reduce": reduce["plan"],
        "dense": dense.iter().map(|d| json!({"seed": d["seed"], "pool": d["pool"], "kept": d["kept"]})).collect::<Vec<_>>(),
        "seeds": spec.bench.seeds,
        "stability": {
            "seeds": {"dense_jaccard": seeds_jaccard},
            "wrong_model": {"says": spec.wrong_model.says, "worse_on": wrong_worse, "failed": wrong_failed},
        },
        "mutants": {
            "kinds": crate::mutants::KINDS.iter().map(|(k, says)| {
                let (c, t, bad) = by_kind.get(k).copied().unwrap_or_default();
                let made_k = plan.made_by_kind.get(k).copied().unwrap_or(0);
                let interval = wilson(c as f64, t as f64)
                    .map_or(Value::Null, |(lo, hi)| json!({"low": round3(lo), "high": round3(hi)}));
                json!({"kind": k, "says": says, "made": made_k, "caught": c, "scored": t,
                    "invalid": bad, "interval": interval})
            }).collect::<Vec<_>>(),
            "made": made, "presentation_left_out": plan.presentation_left_out,
            "chosen": chosen, "cap": plan.cap.to_string(), "cap_from": plan.cap_from,
            "caught": caught, "scored": tried, "run_clips": run_clips, "limited": limited,
            "estimate": estimate_json,
            "stop_at_worse": stop, "stopped_passes": stopped_passes,
            "uncaught": uncaught, "invalid": invalid,
            "catches_by_clip": if stop { Value::Null } else { json!(catches) },
        },
    });
    let hash = Hash::of(serde_json::to_string(&v)?.as_bytes()).to_string();
    v["result_blake3"] = json!(hash);
    times.insert("total", round3(t0.elapsed().as_secs_f64()));
    v["seconds"] = json!(times);
    v["pass_seconds"] = json!(pass_seconds);
    v["work"] = json!(work.display().to_string());
    fs::write(
        work.join("report.json"),
        serde_json::to_string_pretty(&v)? + "\n",
    )?;
    Ok(v)
}

pub(crate) fn text_of(v: &Value) -> String {
    let mut out = vec![
        format!(
            "{}: graded against the answer key",
            v["bench"].as_str().unwrap_or("")
        ),
        String::new(),
    ];
    for m in v["sets_left_out"].as_array().into_iter().flatten() {
        let n = m["clips"].as_array().map_or(0, Vec::len);
        out.push(format!(
            "The ROM folder has no ROM of the set {} (sha256 {}): its {n} clip{} left out",
            m["set"].as_str().unwrap_or(""),
            m["sha256"].as_str().unwrap_or(""),
            if n == 1 { " is" } else { "s are" }
        ));
        out.push(String::new());
    }
    out.push("| Measure | Value |".into());
    out.push("|---|---|".into());
    for m in v["measures"].as_array().into_iter().flatten() {
        out.push(format!(
            "| {} | {} |",
            m["measure"].as_str().unwrap_or(""),
            m["value"].as_str().unwrap_or("")
        ));
    }
    out.push(String::new());
    out.push("| Mutant kind | Made | Caught | Scored | 95% interval | Invalid |".into());
    out.push("|---|---|---|---|---|---|".into());
    for k in v["mutants"]["kinds"].as_array().into_iter().flatten() {
        let interval = match (
            k["interval"]["low"].as_f64(),
            k["interval"]["high"].as_f64(),
        ) {
            (Some(lo), Some(hi)) => format!("{:.1}% to {:.1}%", lo * 100.0, hi * 100.0),
            _ => "-".into(),
        };
        out.push(format!(
            "| {} ({}) | {} | {} | {} | {interval} | {} |",
            k["kind"].as_str().unwrap_or(""),
            k["says"].as_str().unwrap_or(""),
            k["made"],
            k["caught"],
            k["scored"],
            k["invalid"]
        ));
    }
    let unc = v["mutants"]["uncaught"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if !unc.is_empty() {
        out.push(String::new());
        out.push(format!("Uncaught ({}):", unc.len()));
        for u in &unc {
            out.push(format!(
                "  {} {}: {}; in {}",
                u["mutant"].as_str().unwrap_or(""),
                u["part"].as_str().unwrap_or(""),
                u["change"].as_str().unwrap_or(""),
                u["lives_in"].as_str().unwrap_or("")
            ));
        }
    }
    out.push(String::new());
    out.push(format!(
        "result {}; wall time {} s; work in {}",
        v["result_blake3"].as_str().unwrap_or(""),
        v["seconds"]["total"],
        v["work"].as_str().unwrap_or("")
    ));
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// bench-mutants-have-a-cap: a model with a large table has thousands
    /// of mutants, each setting the whole table; the bench scores a few,
    /// of every kind, and writes only those.
    #[test]
    fn a_bench_scores_a_capped_spread_of_mutants() {
        let mut text = String::from(
            r#"
[model]
systems = ["walk", "fall", "score"]
[entities.hero.walk]
speed = 2
stops = ["wall", "ledge"]
[[rules.game.states.over.transition]]
to = "title"
after = 60
[rules.game.states.over.transition.if]
counter = "lives"
[[rules.game.states.over.transition]]
to = "title"
after = 90
"#,
        );
        for i in 0..2000 {
            text.push_str(&format!(
                "[[levels.hilltop.cells]]\nx = {}\ny = {}\nkind = {}\n",
                i % 40,
                i / 40,
                i % 7
            ));
        }
        let real: Toml = toml::from_str(&text).unwrap();

        let plan = mutant_plan(&real, None, None);
        assert_eq!(
            (plan.cap, plan.cap_from, plan.chosen.len()),
            (Cap::At(DEFAULT_MUTANTS), "the default", DEFAULT_MUTANTS)
        );
        assert!(plan.made > 6000, "{} made", plan.made);
        let kinds: BTreeSet<&str> = plan.chosen.iter().map(|m| m.kind).collect();
        assert_eq!(
            kinds.into_iter().collect::<Vec<_>>(),
            ["constant", "input", "order", "period", "transition"]
        );
        // The constants are spread over the table, not its first cell's.
        let cells: BTreeSet<&str> = plan
            .chosen
            .iter()
            .filter(|m| m.kind == "constant")
            .map(|m| m.path.as_str())
            .collect();
        assert!(cells.len() > 5, "{cells:?}");

        let file = mutant_plan(&real, Some(Cap::At(7)), None);
        assert_eq!(
            (file.cap, file.cap_from, file.chosen.len()),
            (Cap::At(7), "the bench file", 7)
        );
        let flag = mutant_plan(&real, Some(Cap::At(7)), Some(Cap::At(3)));
        assert_eq!(
            (flag.cap, flag.cap_from, flag.chosen.len()),
            (Cap::At(3), "--mutants", 3)
        );
        // "all" scores every one made.
        let all = mutant_plan(&real, Some(Cap::All), None);
        assert_eq!(all.chosen.len(), all.made);
        assert_eq!(all.made, plan.made);
        assert_eq!(all.made_by_kind.values().sum::<usize>(), all.made);
        let kinds: BTreeSet<&str> = flag.chosen.iter().map(|m| m.kind).collect();
        assert_eq!(kinds.len(), 3, "{kinds:?}");

        // The file holds the chosen ones only, named as gp model mutants
        // names them, and stays small.
        let d = tempfile::tempdir().unwrap();
        let f = write_mutants(d.path(), &plan).unwrap();
        let size = fs::metadata(&f).unwrap().len();
        assert!(size < 4 << 20, "{size} bytes");
        let written = fs::read_to_string(&f).unwrap();
        assert_eq!(written.matches("[[mutant]]").count(), DEFAULT_MUTANTS);
        let small: Toml = toml::from_str(
            "[model]\nsystems = [\"a\", \"b\"]\n[entities.p.walk]\nspeed = 1\nafter = 3\n",
        )
        .unwrap();
        let names = |v: Vec<crate::mutants::Made>| -> Vec<String> {
            v.into_iter().map(|m| m.mutant.name).collect()
        };
        assert_eq!(
            names(crate::mutants::spread(&small, Some(99)).chosen),
            names(crate::mutants::make(&small).0)
        );
    }

    #[test]
    fn a_bench_file_caps_its_mutants_by_a_number_or_all() {
        #[derive(Deserialize)]
        struct F {
            mutants: Option<Cap>,
        }
        let read = |t: &str| toml::from_str::<F>(t).map(|f| f.mutants);
        assert_eq!(read("mutants = 7").unwrap(), Some(Cap::At(7)));
        assert_eq!(read("mutants = \"all\"").unwrap(), Some(Cap::All));
        assert_eq!(read("").unwrap(), None);
        assert!(read("mutants = \"most\"").is_err());
        assert_eq!(parse_cap("all"), Ok(Cap::All));
        assert_eq!(parse_cap("12"), Ok(Cap::At(12)));
        assert!(parse_cap("twelve").is_err());
    }

    #[test]
    fn the_headline_is_a_weighted_share_with_a_wilson_interval() {
        let r = |x: f64| (x * 1000.0).round() / 1000.0;
        // 12 of 20, one kind: the plain Wilson interval.
        let (lo, hi) = wilson(12.0, 20.0).unwrap();
        assert_eq!((r(lo), r(hi)), (0.387, 0.781));
        let (p, lo, hi) = weighted_share(&[(941, 20, 12)]).unwrap();
        assert_eq!((r(p), r(lo), r(hi)), (0.6, 0.387, 0.781));
        // Two kinds: 90 made of one, 10 of the other, 10 scored of each,
        // 8 and 2 caught. Weighted 0.9 * 0.8 + 0.1 * 0.2 = 0.74; the
        // effective size 1 / (0.81 / 10 + 0.01 / 10) = 12.195.
        let (p, lo, hi) = weighted_share(&[(90, 10, 8), (10, 10, 2)]).unwrap();
        assert_eq!(r(p), 0.74);
        let n = 1.0 / (0.081 + 0.001);
        let (wlo, whi) = wilson(0.74 * n, n).unwrap();
        assert_eq!((r(lo), r(hi)), (r(wlo), r(whi)));
        // A kind made and not scored weighs nothing; nothing scored, no
        // estimate.
        assert_eq!(
            weighted_share(&[(941, 20, 12), (50, 0, 0)]).map(|x| r(x.0)),
            Some(0.6)
        );
        assert_eq!(weighted_share(&[(5, 0, 0)]), None);
        assert_eq!(wilson(0.0, 0.0), None);
    }

    #[test]
    fn a_clip_is_worse_when_it_fails_more_or_cant_be_made() {
        let real = score_rows(&json!({"clips": [
            {"id": "a", "exact": true, "score": 0, "permille": 1000},
            {"id": "b", "exact": false, "score": 3, "permille": 900},
            {"id": "c", "exact": true, "score": 0, "permille": 1000},
        ]}));
        let other = json!({"clips": [
            {"id": "a", "exact": false, "score": 1, "permille": 990},
            {"id": "b", "exact": false, "score": 3, "permille": 900},
            {"id": "c", "error": "not made"},
        ]});
        assert_eq!(worse(&real, &other), ["a", "c"]);
        assert!(worse(&real, &json!({"clips": []})).is_empty());
    }

    /// bench-home-has-every-rom-set: a made-up game whose clips play three
    /// sets, the person's ROM folder holding a zip of one of the two that
    /// aren't scored. The bench's home gets that zip, found there by its
    /// hash; the set with no zip is named with its one clip, which is left
    /// out of the bench's copy of the plan, and the copy's recipe-set hash
    /// is its clips' own.
    #[test]
    fn a_bench_home_holds_every_set_the_rom_folder_has() {
        use std::io::Write as _;
        let zip_of = |files: &[(String, Vec<u8>)]| {
            let mut out = std::io::Cursor::new(Vec::new());
            let mut z = zip::ZipWriter::new(&mut out);
            for (name, bytes) in files {
                z.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
                    .unwrap();
                z.write_all(bytes).unwrap();
            }
            z.finish().unwrap();
            out.into_inner()
        };
        let have = gp_arcade::testrom::known_made_up_set("rooftopbb");
        gp_arcade::testrom::known_made_up_set("rooftopbc");
        let id = |n: &str| gp_arcade::romset::set(n).unwrap().identity();
        let d = tempfile::tempdir().unwrap();
        let person = d.path().join("roms");
        fs::create_dir_all(person.join("arcade")).unwrap();
        fs::write(person.join("arcade/rooftopbb.zip"), zip_of(&have)).unwrap();
        let g = d.path().join("game");
        fs::create_dir_all(g.join("inputs")).unwrap();
        fs::write(
            g.join("package.toml"),
            format!(
                "[[rom.entry]]\nid = \"rooftop\"\nrole = \"scored\"\nsystem = \"rooftopba\"\nsha256 = \"aa\"\n\n\
                 [[rom.entry]]\nid = \"rooftop-b\"\nrole = \"play\"\nsystem = \"rooftopbb\"\nsha256 = \"{}\"\n\n\
                 [[rom.entry]]\nid = \"rooftop-c\"\nrole = \"play\"\nsystem = \"rooftopbc\"\nsha256 = \"{}\"\n",
                id("rooftopbb"),
                id("rooftopbc")
            ),
        )
        .unwrap();
        for (clip, line) in [
            ("a", ""),
            ("b", "arcade rooftopbb CSRLDUT\n"),
            ("c", "arcade rooftopbc CSRLDUT\n"),
        ] {
            fs::write(
                g.join(format!("inputs/{clip}.start.presses")),
                format!("gp-presses 0\nframes 8\n{line}"),
            )
            .unwrap();
        }
        let clip = |c: &str| {
            format!(
                "[[clip]]\nid = \"{c}.1\"\nname = \"{c}\"\nstart = \"inputs/{c}.start.presses\"\npresses = []\nframes = 5\n\n"
            )
        };
        fs::write(
            g.join(crate::corpus_score::FILE),
            format!(
                "[corpus]\nformat = \"1.0.0\"\nname = \"rooftop\"\nversion = \"1.0.0\"\nrecipes = \"RECIPES\"\n\n\
                 [target]\ngame = \"rooftop\"\nrom = \"aa\"\n\n{}{}{}",
                clip("a"),
                clip("b"),
                clip("c")
            ),
        )
        .unwrap();

        let home = d.path().join("bench-home");
        let missing = home_with_sets(&home, &g, &person).unwrap();
        assert_eq!(
            missing,
            [MissingSet {
                set: "rooftop-c".into(),
                sha256: id("rooftopbc"),
                clips: vec!["c.1".into()],
            }]
        );
        let found = crate::roms::find(&[id("rooftopbb")], &[], &home.join("roms")).unwrap();
        assert!(
            found.contains_key(&id("rooftopbb")),
            "the bench's home holds the set the person has"
        );

        leave_out(&g, &missing.iter().flat_map(|m| m.clips.clone()).collect()).unwrap();
        let (now, m, problems) = crate::corpus_score::checked(&g).unwrap();
        let ids: Vec<&str> = now.set.clips.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["a.1", "b.1"]);
        assert_eq!(m.corpus.hash, now.hash);
        assert!(problems.is_empty(), "{problems:?}");
        // Nothing to leave out changes nothing.
        let before = fs::read_to_string(g.join(crate::corpus_score::FILE)).unwrap();
        leave_out(&g, &BTreeSet::new()).unwrap();
        assert_eq!(
            fs::read_to_string(g.join(crate::corpus_score::FILE)).unwrap(),
            before
        );
    }

    /// A template names its ROM in template.toml and has no package.toml;
    /// the bench's copy gets one, with the ROM's hash and the asset map at
    /// its path from the template's own place, which the corpus tools
    /// read. A copy with a package.toml keeps it.
    #[test]
    fn a_templates_copy_gets_a_package_naming_its_rom_and_asset_map() {
        let d = tempfile::tempdir().unwrap();
        let t = d.path().join("templates/made-up");
        fs::create_dir_all(&t).unwrap();
        fs::create_dir_all(d.path().join("assets")).unwrap();
        fs::write(d.path().join("assets/made-up.toml"), "# a map\n").unwrap();
        fs::write(
            t.join("template.toml"),
            "[template]\nid = \"made-up\"\ntitle = \"Made Up\"\n\n\
             [source]\nid = \"madeup\"\nplatform = \"nes\"\naccepts = [\"aa\"]\n\n\
             [recipe]\nasset_map = \"../../assets/made-up.toml\"\n",
        )
        .unwrap();
        let g = d.path().join("work/game");
        copy_dir(&t, &g).unwrap();
        package_of_template(&t, &g, "bb").unwrap();
        let p = gp_cli_kit::packages::Package::load(&g).unwrap();
        assert_eq!(p.name, "made-up");
        assert_eq!(p.entries.len(), 1);
        let e = &p.entries[0];
        assert_eq!(
            (
                e.id.as_str(),
                e.role.as_str(),
                e.sha256.as_str(),
                e.platform.as_str()
            ),
            ("madeup", "scored", "bb", "nes")
        );
        let map = fs::canonicalize(d.path().join("assets/made-up.toml")).unwrap();
        assert_eq!(e.asset_map, s(&map));
        // Kept when there.
        fs::write(g.join("package.toml"), "kept = 1\n").unwrap();
        package_of_template(&t, &g, "cc").unwrap();
        assert_eq!(
            fs::read_to_string(g.join("package.toml")).unwrap(),
            "kept = 1\n"
        );
    }

    /// `gp bench report` prints the measures of both reports, and exits 2
    /// with neither.
    #[test]
    fn report_reads_both_reports_or_exits_2() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(Some(dir.path().to_path_buf()), None, None).unwrap();
        let a = ReportArgs {
            game: "made-up".into(),
            clips: None,
            scratch: None,
        };
        assert_eq!(report(&paths, &a).exit, 2);
        let bench = dir.path().join("work/bench/made-up");
        fs::create_dir_all(&bench).unwrap();
        fs::write(
            bench.join("report.json"),
            json!({"bench": "bench/made-up.toml", "measures": [{"measure": "Clips needed", "value": "3 of 9"}],
                "mutants": {"kinds": [], "uncaught": []}, "result_blake3": "x", "seconds": {"total": 1}, "work": "w"})
                .to_string(),
        )
        .unwrap();
        let o = report(&paths, &a);
        assert_eq!(o.exit, 0);
        assert!(o.text.contains("| Clips needed | 3 of 9 |"), "{}", o.text);
    }
}
