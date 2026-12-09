//! `gp theme look starts`: whether each `#+ scene_when` rule of a theme's
//! art.txt can start its scene, by playing the game's model as the tools
//! play it and testing each rule on every frame with the page's own
//! [`Starter`] (gp_present::scene), as gp-web's `step_starter` does: a
//! rule is an edge from the frame before, and a run's first frame, or the
//! first after a load, has no frame before.
//!
//! The runs: the model from power-on with no input for `--frames` frames
//! (the attract, which a credits rule on the attract's screens needs), and
//! each corpus clip on the model from its start straight through
//! ([`crate::clip_score::on_model`], the way `gp clip score` plays it, the
//! original from the clip's tape or the emulator on your own ROM, on this
//! machine). Each rule is tested on its own, so a rule another fires
//! before on the same frame is still seen, and `once` makes no
//! difference to whether it can fire.
//!
//! A rule is said to have fired (the run and the model's frame of its
//! first firing), never fired (its `after` tests held together on a frame
//! the model went on from, and its `then` tests never followed: each
//! `then` test is counted on those following frames), or not checked (its
//! `after` tests never held together on any frame, so no run reached its
//! moment and nothing is known of it). A rule with no `after` fires when
//! its `then` tests come to hold: it is not checked when they never held
//! together, and never fired when they held only from a run's first frame.
//! A rule testing a counter the model hasn't got is a problem and isn't
//! run. Reads the theme and the game and writes nothing to either.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result, anyhow};
use gp_evidence::Paths;
use gp_present::art::{ArtRules, SceneWhen, cmp_holds};
use gp_present::scene::Starter;
use gp_runtime::{InputFrame, Runtime};
use serde_json::{Value, json};

use crate::Outcome;

/// Frames of the attract from power-on, by default: 6,000 frames is 100
/// seconds at 60 a second. On one arcade game's model the attract's logo comes at
/// frame 53 and its high scores turn back to the logo first at frame 1,659,
/// a round of about 1,600 frames, so 6,000 plays the boot and three whole
/// rounds of the attract, room for a game whose attract is twice as long;
/// the model alone runs them in well under a second.
pub(crate) const ATTRACT: u64 = 6000;

#[derive(clap::Args, Debug)]
pub(crate) struct StartsArgs {
    /// The theme folder (holding theme/art.txt), or a theme's name under
    /// the game's themes folder.
    pub theme: PathBuf,
    /// The game the theme is for: a name or a folder.
    #[arg(long, value_name = "GAME")]
    pub game: PathBuf,
    /// Your ROM of the game, for the clips (default: one under
    /// $GP_ROM_DIR the game accepts).
    #[arg(long)]
    pub rom: Option<PathBuf>,
    /// Frames of the attract to play from power-on with no input.
    #[arg(long, value_name = "N", default_value_t = ATTRACT)]
    pub frames: u64,
    /// Only this corpus clip, by its ID (repeatable; default every clip
    /// of the game's corpus).
    #[arg(long = "clip", value_name = "ID")]
    pub clips: Vec<String>,
}

/// A rule's first firing: the run (0 the attract, then the clips in
/// order), the model's frame, and the frames since the run's start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Fired {
    run: usize,
    frame: u64,
    into: u64,
}

/// What the runs showed of one rule.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Seen {
    fired: Option<Fired>,
    /// Frames on which its `after` tests all held (with no `after`, on
    /// which its `then` tests all held).
    held: u64,
    /// Frames that followed a frame its `after` tests held on.
    followed: u64,
    /// By `then` test: the frames of `followed` it held on.
    then_held: Vec<u64>,
}

impl Seen {
    fn merge(&mut self, o: &Seen) {
        self.fired = match (self.fired, o.fired) {
            (Some(a), Some(b)) => Some(if (b.run, b.frame) < (a.run, a.frame) {
                b
            } else {
                a
            }),
            (a, b) => a.or(b),
        };
        self.held += o.held;
        self.followed += o.followed;
        if self.then_held.len() < o.then_held.len() {
            self.then_held.resize(o.then_held.len(), 0);
        }
        for (a, b) in self.then_held.iter_mut().zip(&o.then_held) {
            *a += b;
        }
    }
}

/// The rules tested on one run's frames, each on a [`Starter`] of its own.
#[derive(Clone)]
pub(crate) struct Watch {
    rules: Vec<SceneWhen>,
    /// By rule and test (`after`, then `then`): the counter's index in
    /// the model's counters. None for a rule naming one it hasn't got,
    /// which isn't tested.
    at: Vec<Option<Vec<usize>>>,
    starters: Vec<Starter>,
    /// By rule: whether its `after` tests held on the frame before.
    before: Vec<Option<bool>>,
    seen: Vec<Seen>,
    run: usize,
    frames: u64,
}

impl Watch {
    /// The rules, against the model's counters by name, for run `run`.
    pub(crate) fn new(rules: &[SceneWhen], counters: &[String], run: usize) -> Watch {
        let at = rules
            .iter()
            .map(|r| {
                r.after
                    .iter()
                    .chain(&r.then)
                    .map(|(c, _, _)| counters.iter().position(|n| n == c))
                    .collect::<Option<Vec<usize>>>()
            })
            .collect();
        Watch {
            starters: rules
                .iter()
                .map(|r| Starter::new(std::slice::from_ref(r)))
                .collect(),
            before: vec![None; rules.len()],
            seen: rules
                .iter()
                .map(|r| Seen {
                    then_held: vec![0; r.then.len()],
                    ..Seen::default()
                })
                .collect(),
            rules: rules.to_vec(),
            at,
            run,
            frames: 0,
        }
    }

    /// The next frame has no frame before it: a run's start or a load.
    pub(crate) fn forget(&mut self) {
        self.starters.iter_mut().for_each(Starter::forget);
        self.before.iter_mut().for_each(|b| *b = None);
    }

    /// Tests every rule on a frame the model stepped to: its counters,
    /// its frame and the frames since the run started.
    pub(crate) fn frame(&mut self, counters: &[i64], frame: u64, into: u64) {
        self.frames += 1;
        for (i, r) in self.rules.iter().enumerate() {
            let Some(at) = &self.at[i] else {
                continue;
            };
            let value = |k: usize| counters.get(at[k]).copied();
            let test = |k: usize, (_, cmp, v): &(String, String, i64)| {
                value(k).is_some_and(|x| cmp_holds(cmp, x, *v))
            };
            let n = r.after.len();
            let then: Vec<bool> = r
                .then
                .iter()
                .enumerate()
                .map(|(k, t)| test(n + k, t))
                .collect();
            let ready = if r.after.is_empty() {
                then.iter().all(|h| *h)
            } else {
                r.after.iter().enumerate().all(|(k, t)| test(k, t))
            };
            let s = &mut self.seen[i];
            if self.before[i] == Some(true) && !r.after.is_empty() {
                s.followed += 1;
                for (c, h) in s.then_held.iter_mut().zip(&then) {
                    *c += u64::from(*h);
                }
            }
            if ready {
                s.held += 1;
            }
            self.before[i] = Some(ready);
            let holds = |c: &str, cmp: &str, v: i64| {
                r.after
                    .iter()
                    .chain(&r.then)
                    .position(|(name, _, _)| name == c)
                    .and_then(value)
                    .is_some_and(|x| cmp_holds(cmp, x, v))
            };
            if self.starters[i].step(&holds).is_some() && s.fired.is_none() {
                s.fired = Some(Fired {
                    run: self.run,
                    frame,
                    into,
                });
            }
        }
    }
}

/// The model's counters by name, from the spec it runs.
fn counter_names(spec: &gp_sim::Spec) -> Vec<String> {
    spec.counters.names().map(str::to_owned).collect()
}

/// The attract: `frames` steps from power-on with no input, every rule
/// tested after each. Gives the watch.
fn attract<R: Runtime>(
    rt: &mut R,
    counters: impl Fn(&R) -> (&[i64], u64),
    names: &[String],
    rules: &[SceneWhen],
    frames: u64,
) -> Result<Watch> {
    let mut w = Watch::new(rules, names, 0);
    w.forget();
    let first = counters(rt).1;
    let none = [InputFrame::default()];
    for _ in 0..frames {
        rt.step(&none).map_err(|e| anyhow!("the model: {e}"))?;
        let (c, f) = counters(rt);
        w.frame(c, f, f - first);
    }
    Ok(w)
}

/// A clip's run on the model, as its counters: the model's frame at the
/// load at the clip's start, then each frame it stepped to after with the
/// counters that changed since the frame before (every counter on the
/// first), by their index in the model's counters. The model's steps
/// before the load, on the original's input from power-on, are not the
/// model's own play and are left out.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Trace {
    start: Option<u64>,
    frames: Vec<(u64, Vec<(u32, i64)>)>,
    /// What the lockstep's Screens hears is the model's whole world.
    #[serde(skip)]
    last: Vec<i64>,
}

impl Trace {
    /// Plays the trace to `w`, as the page would test the frames.
    fn play(&self, w: &mut Watch, counters: usize) {
        let Some(start) = self.start else {
            return;
        };
        w.forget();
        let mut c = vec![0i64; counters];
        for (frame, changed) in &self.frames {
            for (i, v) in changed {
                if let Some(x) = c.get_mut(*i as usize) {
                    *x = *v;
                }
            }
            w.frame(&c, *frame, frame - start);
        }
    }

    fn bytes(&self) -> Vec<u8> {
        lz4_flex::compress_prepend_size(&serde_json::to_vec(self).unwrap_or_default())
    }

    fn from_bytes(b: &[u8]) -> Option<Trace> {
        serde_json::from_slice(&lz4_flex::decompress_size_prepended(b).ok()?).ok()
    }
}

impl<O> gp_interp::lockstep::Screens<O, crate::hosted::Model> for Trace {
    fn model_changed(&mut self, model: &crate::hosted::Model, loaded: bool) {
        if loaded {
            // As the page after a load: the next frame has none before it.
            // A Free run loads once; another load starts the trace again.
            self.start = Some(model.frame());
            self.frames.clear();
            self.last.clear();
            return;
        }
        if self.start.is_none() {
            return;
        }
        let w = model.world();
        let changed: Vec<(u32, i64)> = w
            .counters
            .iter()
            .enumerate()
            .filter(|(i, v)| self.last.get(*i) != Some(*v))
            .map(|(i, v)| (i as u32, *v))
            .collect();
        self.last.clone_from(&w.counters);
        self.frames.push((w.frame, changed));
    }
    fn shots(
        &mut self,
        _: &O,
        _: &crate::hosted::Model,
    ) -> Result<Option<(gp_present::raster::Frame, gp_present::raster::Frame)>, String> {
        Ok(None)
    }
    fn options(&self) -> gp_interp::screen::Options {
        gp_interp::screen::Options::default()
    }
}

/// The file a clip's [`Trace`] is kept in, under
/// `$GP_HOME/work/theme-starts`, by everything the model's run depends on:
/// this gp (its executable's size and time, so a new gp plays the clips
/// again), the model and its hooks, the state mapping, the ROM, the clip's
/// input from power-on and its start. A theme's rules are not in it: the
/// counters are the same whatever the rules test, so a theme maker's next
/// run plays no clip again until the model or gp changes.
fn trace_file(
    paths: &Paths,
    ctx: &crate::clip_score::Ctx,
    log: &gp_evidence::InputLog,
    start: usize,
) -> PathBuf {
    let exe = std::env::current_exe()
        .and_then(fs::metadata)
        .map(|m| {
            let t = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            format!("{} {t}", m.len())
        })
        .unwrap_or_default();
    let src = ctx.source();
    let key = crate::scenario::key(&[
        b"theme look starts trace 1",
        exe.as_bytes(),
        src.bundle_bytes(),
        src.hooks.as_bytes(),
        format!("{:?}", ctx.mapping()).as_bytes(),
        &crate::scenario::rom_key(ctx.rom()),
        log.to_text().as_bytes(),
        start.to_string().as_bytes(),
    ]);
    paths
        .home
        .join("work")
        .join("theme-starts")
        .join(format!("clip-{key}.json.lz4"))
}

/// A clip's trace: kept from an earlier run, or played now on the model
/// ([`crate::clip_score::on_model`]) and kept. Gives it and how it came:
/// `kept`, `tape` or `emulator`.
fn clip_trace(
    paths: &Paths,
    ctx: &crate::clip_score::Ctx,
    log: &gp_evidence::InputLog,
    start: usize,
) -> Result<(Trace, &'static str)> {
    let file = trace_file(paths, ctx, log, start);
    if let Some(t) = fs::read(&file).ok().and_then(|b| Trace::from_bytes(&b)) {
        return Ok((t, "kept"));
    }
    let (t, _, taped) = crate::clip_score::on_model(ctx, log, start, Trace::default)?;
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
        // Whole or not at all: another run may read it as it lands.
        let name = file
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let tmp = dir.join(
            format!(
                ".{name}.tmp-{}-{:?}",
                std::process::id(),
                std::thread::current().id()
            )
            .replace(['(', ')'], ""),
        );
        if fs::write(&tmp, t.bytes()).is_ok() {
            let _ = fs::rename(&tmp, &file);
        }
    }
    Ok((t, if taped { "tape" } else { "emulator" }))
}

/// One rule's verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Unknown,
    Fired,
    Never,
    NotChecked,
}

impl Verdict {
    fn key(self) -> &'static str {
        match self {
            Verdict::Unknown => "problem",
            Verdict::Fired => "fired",
            Verdict::Never => "never_fired",
            Verdict::NotChecked => "not_checked",
        }
    }
}

fn tests_text(t: &[(String, String, i64)]) -> String {
    t.iter()
        .map(|(c, cmp, v)| format!("{c} {cmp} {v}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", group(n), if n == 1 { one } else { many })
}

/// A count with thousands marked.
fn group(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The runs' names, by run number.
struct Runs {
    labels: Vec<String>,
    frames: u64,
    clips: u64,
}

/// Each rule's verdict and its words, from the merged watch.
fn verdicts(
    rules: &[SceneWhen],
    unknown: &[Vec<String>],
    seen: &[Seen],
    counters: &[String],
    runs: &Runs,
) -> Vec<(Verdict, String)> {
    let over = format!(
        "the {} of the attract{}",
        plural(runs.frames, "frame", "frames"),
        if runs.clips == 0 {
            String::new()
        } else {
            format!(" and {}", plural(runs.clips, "corpus clip", "corpus clips"))
        },
    );
    rules
        .iter()
        .enumerate()
        .map(|(i, r)| {
            if !unknown[i].is_empty() {
                return (
                    Verdict::Unknown,
                    format!(
                        "PROBLEM: tests {}, which the game's model hasn't got, so the rule never fires and wasn't run. The model's counters: {}",
                        unknown[i]
                            .iter()
                            .map(|c| format!("`{c}`"))
                            .collect::<Vec<_>>()
                            .join(", "),
                        counters.join(", ")
                    ),
                );
            }
            let s = &seen[i];
            if let Some(f) = s.fired {
                let run = &runs.labels[f.run];
                return (
                    Verdict::Fired,
                    format!(
                        "fired: first in {run}, at the model's frame {} ({} into the run)",
                        f.frame,
                        plural(f.into, "frame", "frames")
                    ),
                );
            }
            if r.after.is_empty() {
                return if s.held == 0 {
                    (
                        Verdict::NotChecked,
                        format!(
                            "not checked: no run reaches it: its tests ({}) never held together on any of {over}",
                            tests_text(&r.then)
                        ),
                    )
                } else {
                    (
                        Verdict::Never,
                        format!(
                            "NEVER FIRED over {over}: its tests held together on {}, but only from a run's first frame, never coming to hold after a frame they didn't",
                            plural(s.held, "frame", "frames")
                        ),
                    )
                };
            }
            if s.followed == 0 {
                return (
                    Verdict::NotChecked,
                    format!(
                        "not checked: no run reaches it: its `after` tests ({}) never held together on any of {over}{}",
                        tests_text(&r.after),
                        if s.held > 0 {
                            " that the model went on from"
                        } else {
                            ""
                        }
                    ),
                );
            }
            let each: Vec<String> = r
                .then
                .iter()
                .zip(&s.then_held)
                .map(|(t, n)| format!("`{}` held on {}", tests_text(std::slice::from_ref(t)), group(*n)))
                .collect();
            (
                Verdict::Never,
                format!(
                    "NEVER FIRED over {over}: its `after` tests held on {}, and on the {} after those {}{}",
                    plural(s.held, "frame", "frames"),
                    plural(s.followed, "frame", "frames"),
                    each.join(", "),
                    if r.then.len() > 1 {
                        " (all together on none)"
                    } else {
                        ""
                    }
                ),
            )
        })
        .collect()
}

pub(crate) fn run(a: &StartsArgs, paths: &Paths) -> Result<Outcome> {
    let began = Instant::now();
    let game_dir = crate::theme_kit::template_dir(&a.game)?;
    let game_dir = game_dir.canonicalize().unwrap_or(game_dir);
    let theme_dir = crate::theme_coverage::theme_folder(&a.theme, &game_dir)?;
    let art_file = theme_dir.join("art.txt");
    let text =
        fs::read_to_string(&art_file).with_context(|| format!("reading {}", art_file.display()))?;
    let rules = ArtRules::read(&text).map_err(|e| anyhow!("{}: {e}", art_file.display()))?;
    let when = rules.scene_when;
    if when.is_empty() {
        return Ok(Outcome {
            json: json!({"theme": theme_dir.display().to_string(), "rules": []}),
            text: format!(
                "{} has no `#+ scene_when` line: nothing starts a scene by itself, so there is nothing to play.\n",
                art_file.display()
            ),
            exit: 0,
        });
    }

    // The model, as every score runs it (its retro profile, the model as
    // written), with the clips' context when the ROM and mapping are here.
    let how = crate::clip_score::Open {
        module: None,
        model: None,
        assets: None,
        rom: a.rom.as_deref(),
    };
    let ctx = crate::clip_score::Ctx::open(paths, &game_dir, &how);
    let own;
    let source = match &ctx {
        Ok(c) => c.source(),
        Err(_) => {
            own = crate::hosted::Source::open_dir(&game_dir, None, paths, None)?.0;
            &own
        }
    };
    let names = counter_names(&source.spec);
    let unknown: Vec<Vec<String>> = when
        .iter()
        .map(|r| {
            let mut v: Vec<String> = r
                .after
                .iter()
                .chain(&r.then)
                .map(|(c, _, _)| c.clone())
                .filter(|c| !names.contains(c))
                .collect();
            v.dedup();
            v
        })
        .collect();

    let mut model = source.open()?;
    let watch = attract(
        &mut model,
        |m: &crate::hosted::Model| (m.world().counters.as_slice(), m.world().frame),
        &names,
        &when,
        a.frames,
    )?;
    let mut seen = watch.seen.clone();
    let mut runs = Runs {
        labels: vec!["the attract from power-on".to_owned()],
        frames: watch.frames,
        clips: 0,
    };

    // The corpus clips, each on the model from its start.
    let mut not_played: Vec<(String, String)> = Vec::new();
    // How the clips came: kept from an earlier run, the tape, the emulator.
    let mut played: BTreeMap<&str, u64> = BTreeMap::new();
    match &ctx {
        Err(e) => not_played.push(("every corpus clip".to_owned(), format!("{e:#}"))),
        Ok(ctx) => {
            let set = crate::clipset::read_game(&game_dir)?;
            let missing: Vec<&String> = a
                .clips
                .iter()
                .filter(|c| !set.clips.iter().any(|r| &r.id == *c))
                .collect();
            if !missing.is_empty() {
                anyhow::bail!(
                    "the corpus of {} has no clip {}",
                    game_dir.display(),
                    missing
                        .iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
            let clips: Vec<crate::clip_score::CorpusClip> = set
                .clips
                .into_iter()
                .filter(|r| a.clips.is_empty() || a.clips.contains(&r.id))
                .map(|recipe| crate::clip_score::CorpusClip::of(&game_dir, recipe))
                .collect();
            // Clips on another of the game's sets play that set.
            let sets = crate::clipset::package_sets(&game_dir);
            let mut on_set: BTreeMap<String, Result<crate::clip_score::Ctx, String>> =
                BTreeMap::new();
            for c in &clips {
                if let Ok(Some(s)) = crate::clipset::other_set(&sets, &c.recipe)
                    && !on_set.contains_key(&s.id)
                {
                    on_set.insert(
                        s.id.clone(),
                        crate::clip_score::Ctx::open_on(paths, &game_dir, &how, Some(&s.id))
                            .map_err(|e| format!("{e:#}")),
                    );
                }
            }
            let results = crate::pool::map(
                &clips,
                || (),
                |_, i, c| -> Result<(Watch, &'static str), String> {
                    let here = match crate::clipset::other_set(&sets, &c.recipe) {
                        Ok(Some(s)) => match on_set.get(&s.id) {
                            Some(Ok(x)) => x,
                            Some(Err(e)) => return Err(e.clone()),
                            None => ctx,
                        },
                        _ => ctx,
                    };
                    let (log, start) = c.log().map_err(|e| format!("{e:#}"))?;
                    let (t, how) =
                        clip_trace(paths, here, &log, start).map_err(|e| format!("{e:#}"))?;
                    let mut w = Watch::new(&when, &names, i + 1);
                    t.play(&mut w, names.len());
                    Ok((w, how))
                },
                &mut |_| {},
            );
            for (c, r) in clips.iter().zip(results) {
                runs.labels.push(format!("clip {}", c.recipe.id));
                match r {
                    Ok((w, how)) => {
                        *played.entry(how).or_insert(0u64) += 1;
                        runs.clips += 1;
                        runs.frames += w.frames;
                        for (s, o) in seen.iter_mut().zip(&w.seen) {
                            s.merge(o);
                        }
                    }
                    Err(e) => not_played.push((c.recipe.id.clone(), e)),
                }
            }
        }
    }

    let said = verdicts(&when, &unknown, &seen, &names, &runs);
    let lines: Vec<&str> = text.lines().collect();
    let rel = art_file
        .strip_prefix(theme_dir.parent().unwrap_or(&theme_dir))
        .unwrap_or(&art_file)
        .display()
        .to_string();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "The `#+ scene_when` rules of {}, on {}'s model as written (the profile every score runs): the attract from power-on with no input ({}), and {} on the model from {} start straight through, {} in all.",
        art_file.display(),
        game_dir
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        plural(watch.frames, "frame", "frames"),
        plural(runs.clips, "corpus clip", "corpus clips"),
        if runs.clips == 1 { "its" } else { "each one's" },
        plural(runs.frames, "frame", "frames"),
    );
    let mut rows = Vec::new();
    for (i, r) in when.iter().enumerate() {
        let (v, words) = &said[i];
        let line_text = lines.get(r.line.saturating_sub(1)).map_or("", |l| l.trim());
        let _ = writeln!(out, "\n{rel}:{} `{line_text}`\n  {words}", r.line);
        let s = &seen[i];
        rows.push(json!({
            "line": r.line,
            "rule": line_text,
            "scene": r.name,
            "verdict": v.key(),
            "says": words,
            "unknown": unknown[i],
            "fired": s.fired.map(|f| json!({
                "run": runs.labels[f.run],
                "frame": f.frame,
                "into": f.into,
            })),
            "after_held": s.held,
            "followed": s.followed,
            "then_held": s.then_held,
        }));
    }
    if !not_played.is_empty() {
        let _ = writeln!(
            out,
            "\nNot played ({}), so not counted above:",
            not_played.len()
        );
        for (c, why) in &not_played {
            let _ = writeln!(out, "  {c}: {why}");
        }
    }
    let secs = began.elapsed().as_secs_f64();
    let how: Vec<String> = [
        ("kept", "kept from an earlier run"),
        ("tape", "played on the model beside the original's tape"),
        ("emulator", "played on the model beside the emulator"),
    ]
    .iter()
    .filter_map(|(k, words)| played.get(k).map(|n| format!("{n} {words}")))
    .collect();
    let _ = writeln!(
        out,
        "\nTook {secs:.1} s{}.",
        if how.is_empty() {
            String::new()
        } else {
            format!(
                " (the clips' counters: {}; they are kept in {} until the model, its mapping or gp changes)",
                how.join(", "),
                paths.home.join("work").join("theme-starts").display()
            )
        }
    );
    let bad = said
        .iter()
        .filter(|(v, _)| matches!(v, Verdict::Unknown | Verdict::Never))
        .count();
    Ok(Outcome {
        json: json!({
            "theme": theme_dir.display().to_string(),
            "game": game_dir.display().to_string(),
            "attract_frames": watch.frames,
            "clips": runs.clips,
            "frames": runs.frames,
            "not_played": not_played
                .iter()
                .map(|(c, w)| json!({"clip": c, "why": w}))
                .collect::<Vec<Value>>(),
            "rules": rows,
            "clips_played": played,
            "seconds": (secs * 10.0).round() / 10.0,
        }),
        text: out,
        exit: u8::from(bad > 0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up game whose counter `tick` counts 0 to 9 and over again, a
    /// frame a step, and whose `still` never changes from 0.
    fn model() -> gp_interp::Interp {
        let text = "[model]\nschema = \"0.4\"\nname = \"cab\"\ntitle = \"Cab\"\n\
                    description = \"A made-up game\"\nview = \"side\"\nframe_rate = \"60\"\n\
                    systems = [\"rules\", \"entity_states\", \"counters\", \"spawn\", \"platformer.player\", \"platformer.enemies\", \"platformer.contact\", \"exits\", \"camera\"]\n\
                    start_level = \"main\"\n\n[model.extensions]\nplatformer = \"0.4\"\n\n\
                    [entities.player]\nrole = \"player\"\nsize = [16, 16]\n\
                    hitbox = { x = 0, y = 0, w = 16, h = 16 }\n\n\
                    [levels.main]\nempty = true\nsize = [32, 30]\ntile_size = 16\n\n\
                    [counters.tick]\nmax = 9\nwrap = true\nchange = [{ every = 1 }]\n\n\
                    [counters.still]\n";
        let m = gp_model::Model::parse(text).unwrap();
        let mut lifted = gp_interp::Lifted::default();
        lifted.files.insert(
            "assets.toml".into(),
            "schema = 1\nplatform = \"arcade\"\nsource = \"cab\"\nsets = [\"cab\"]\n\n\
             [[asset]]\nname = \"tiles\"\nformat = \"mcr-tiles\"\nregion = \"gfx1\"\ncount = 1\nper_row = 1\n"
                .into(),
        );
        gp_interp::Interp::load(&m, &lifted).unwrap()
    }

    /// The attract of the made-up game over 40 frames, each rule's words.
    fn said(art: &str) -> Vec<(Verdict, String)> {
        let rules = ArtRules::read(art).unwrap().scene_when;
        let mut rt = model();
        let names = counter_names(rt.spec());
        let w = attract(
            &mut rt,
            |r: &gp_interp::Interp| (r.world().counters.as_slice(), r.world().frame),
            &names,
            &rules,
            40,
        )
        .unwrap();
        let unknown: Vec<Vec<String>> = rules
            .iter()
            .map(|r| {
                r.after
                    .iter()
                    .chain(&r.then)
                    .map(|(c, _, _)| c.clone())
                    .filter(|c| !names.contains(c))
                    .collect()
            })
            .collect();
        let runs = Runs {
            labels: vec!["the attract from power-on".into()],
            frames: w.frames,
            clips: 0,
        };
        verdicts(&rules, &unknown, &w.seen, &names, &runs)
    }

    const SCENE: &str = "gp-art 1\n#+ scene credits scenes/credits.txt\n";

    #[test]
    fn a_rule_that_fires_is_named_with_its_run_and_frame() {
        let s = said(&format!(
            "{SCENE}#+ scene_when credits after tick == 5 then tick == 6\n"
        ));
        assert_eq!(s[0].0, Verdict::Fired, "{}", s[0].1);
        // Power-on is frame 0 with tick 0; the step to frame 6 counts it
        // to 6.
        assert!(
            s[0].1.contains(
                "first in the attract from power-on, at the model's frame 6 (6 frames into the run)"
            ),
            "{}",
            s[0].1
        );
    }

    #[test]
    fn a_rule_whose_then_never_follows_its_after_never_fired() {
        let s = said(&format!(
            "{SCENE}#+ scene_when credits after tick == 5 then tick == 7 still == 0\n"
        ));
        assert_eq!(s[0].0, Verdict::Never, "{}", s[0].1);
        // tick is 5 on frames 5, 15, 25 and 35, each followed by a 6.
        assert!(
            s[0].1.contains(
                "its `after` tests held on 4 frames, and on the 4 frames after those `tick == 7` held on 0, `still == 0` held on 4 (all together on none)"
            ),
            "{}",
            s[0].1
        );
    }

    #[test]
    fn a_rule_no_run_reaches_is_not_checked() {
        let s = said(&format!(
            "{SCENE}#+ scene_when credits after still == 3 then still == 0\n"
        ));
        assert_eq!(s[0].0, Verdict::NotChecked, "{}", s[0].1);
        assert!(
            s[0].1.starts_with("not checked: no run reaches it: its `after` tests (still == 3) never held together on any of the 40 frames of the attract"),
            "{}",
            s[0].1
        );
    }

    #[test]
    fn a_rule_on_a_counter_the_model_hasnt_got_is_a_problem() {
        let s = said(&format!(
            "{SCENE}#+ scene_when credits after bonus == 1 then tick == 0\n#+ scene_when credits after tick == 9 then tick == 0\n"
        ));
        assert_eq!(s[0].0, Verdict::Unknown, "{}", s[0].1);
        assert!(
            s[0].1
                .starts_with("PROBLEM: tests `bonus`, which the game's model hasn't got"),
            "{}",
            s[0].1
        );
        assert!(
            s[0].1.ends_with("The model's counters: still, tick")
                || s[0].1.ends_with("The model's counters: tick, still"),
            "{}",
            s[0].1
        );
        // The other rule is tested all the same: tick wraps 9 to 0.
        assert_eq!(s[1].0, Verdict::Fired, "{}", s[1].1);
    }
}
