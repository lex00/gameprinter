//! `gp theme view check`: a view that places what it draws, held to the
//! game (GitHub issue 310). It plays the game's recorded runs (the corpus
//! clips of `inputs/`, and the model baselines of `baselines/`) and on each
//! frame of a screen drawn by place compares what the view draws with what
//! the board does ([`gp_present::art::faults`]). What is out of place is
//! listed as runs of frames, and any exits 1.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail};
use clap::{Args, Subcommand};
use gp_evidence::Paths;
use gp_interp::Bundle;
use gp_interp::baseline::{self, ModelBaseline};
use gp_look::board::{BoardArt, SpriteLag};
use gp_model::Model;
use gp_present::art::faults::{Check, Fault, Rule};
use gp_present::art::{Art, ArtRules, Painter, cmp_holds};
use serde_json::json;

use crate::Outcome;

#[derive(Subcommand)]
pub enum ViewCmd {
    /// Holds a theme's view to the game: plays its recorded runs
    /// (inputs/ and baselines/) and lists, frame by frame, each body on a
    /// screen drawn by place that has no place and is not listed as drawn
    /// over, whose lane the view has not got, that the view draws out of
    /// the window or apart from its parts, or in another order than the
    /// board where two of one lane overlap; and, where the data layer says
    /// the board's own lanes, each whose place is not where the board has
    /// it. Exits 1 when there is one, or when no frame was drawn by place.
    ///
    /// Example: gp theme view check blocks --game mosshop
    Check(CheckArgs),
}

#[derive(Args)]
pub struct CheckArgs {
    /// The theme: its folder (holding package.toml and theme/), its
    /// theme/ folder, or its name among the game's themes (GAME/themes/NAME).
    pub theme: PathBuf,
    /// The game: its folder, or its name in the games checkout.
    #[arg(long)]
    pub game: PathBuf,
    /// A recorded run to play, by its name: a clip's ID (inputs/) or a
    /// baseline's file name (baselines/). Repeatable; default all of them.
    #[arg(long = "run", value_name = "NAME")]
    pub runs: Vec<String>,
    /// Your ROM of the game (default: one under $GP_ROM_DIR the game
    /// accepts).
    #[arg(long)]
    pub rom: Option<PathBuf>,
}

pub(crate) fn run(cmd: &ViewCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
        ViewCmd::Check(a) => check(a, paths),
    }
}

/// A recorded run: its name, the level it starts in when it names one,
/// its frames, and how many of them come before what is checked.
struct Recorded {
    name: String,
    level: Option<String>,
    frames: Vec<gp_runtime::InputFrame>,
    start: usize,
    /// A clip's log and set, for the original's random draws.
    play: Option<crate::theme_board::Play>,
}

/// The game's recorded runs, its clips and then its baselines, by name.
fn recorded(game: &Path) -> Result<Vec<Recorded>> {
    let mut out = Vec::new();
    if game.join("inputs").is_dir() {
        for mut p in crate::theme_board::plays(game)? {
            out.push(Recorded {
                name: p.name.clone(),
                level: None,
                frames: std::mem::take(&mut p.frames),
                start: p.start,
                play: Some(p),
            });
        }
    }
    let dir = game.join(baseline::DIR);
    if dir.is_dir() {
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .with_context(|| format!("reading {}", dir.display()))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "toml"))
            .collect();
        files.sort();
        for f in files {
            let b = ModelBaseline::load(&f).map_err(anyhow::Error::msg)?;
            let log = b.input().map_err(|e| anyhow!("{}: {e}", f.display()))?;
            out.push(Recorded {
                name: f
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                level: Some(b.level),
                frames: gp_cli_kit::frames::frames(&log),
                start: 0,
                play: None,
            });
        }
    }
    Ok(out)
}

/// A run's stretch of frames with one body wrong in one way, and what its
/// first frame said.
struct Stretch {
    run: String,
    rule: Rule,
    body: usize,
    pic: String,
    first: u64,
    last: u64,
    says: String,
}

/// The stretches of one run, built up frame by frame.
struct Found {
    run: String,
    open: BTreeMap<(Rule, usize, String), usize>,
    all: Vec<Stretch>,
}

impl Found {
    fn new(run: &str) -> Self {
        Self {
            run: run.to_owned(),
            open: BTreeMap::new(),
            all: Vec::new(),
        }
    }

    fn add(&mut self, frame: u64, faults: &[Fault], name: &dyn Fn(u32) -> String) {
        for f in faults {
            let key = (f.rule, f.body, name(f.pic));
            if let Some(&k) = self.open.get(&key)
                && self.all[k].last + 1 >= frame
            {
                self.all[k].last = frame;
                continue;
            }
            self.all.push(Stretch {
                run: self.run.clone(),
                rule: f.rule,
                body: f.body,
                pic: key.2.clone(),
                first: frame,
                last: frame,
                says: f.says.clone(),
            });
            self.open.insert(key, self.all.len() - 1);
        }
    }
}

/// How many frames of a run were on a screen drawn by place, how many
/// bodies with a place they drew, and what was wrong.
struct Checked {
    by_place: u64,
    placed: u64,
    found: Vec<Stretch>,
}

/// A game drawn by its build's pictures: the frame the page draws, held to
/// the view.
fn check_build(
    rt: &mut crate::theme_run::Run,
    r: &Recorded,
    art: &Art,
    present: &gp_present::Present,
) -> Result<Checked> {
    let view = Check::new(art);
    let mut anim = gp_present::Animator::new();
    let mut viewer = gp_present::view::Viewer::default();
    if !art.rules.limit {
        viewer.options.sprite_limit = false;
    }
    let mut painter = Painter::new();
    let height = present.screen.visible()[3];
    let mut found = Found::new(&r.name);
    let (mut by_place, mut placed) = (0, 0);
    let name = |pic: u32| {
        present
            .pictures
            .get(pic as usize)
            .map(|p| p.file.clone())
            .unwrap_or_default()
    };
    for (i, f) in r.frames.iter().enumerate() {
        let (events, _) = rt.advance(f).map_err(anyhow::Error::msg)?;
        let (spec, w) = (rt.spec(), rt.world());
        anim.step(present, spec, w);
        anim.fired(present, spec, w, &events);
        let scene = anim.scene(present, spec, w);
        viewer.step(present, w, &scene);
        let holds = |c: &str, cmp: &str, v: i64| {
            let at = spec.counters.names().position(|n| n == c);
            at.and_then(|i| w.counters.get(i))
                .is_some_and(|x| cmp_holds(cmp, *x, v))
        };
        let fields = |i: usize, name: &str| gp_interp::state::body_field(spec, w, i, name);
        painter.step_by(art, present, &scene, &holds, &fields);
        if i < r.start || !art.places(scene.level) {
            continue;
        }
        by_place += 1;
        let framed = viewer.frame(present, spec, w, &scene, gp_present::view::SUB);
        placed += painter
            .puts(art, present, &framed, &holds, &fields)
            .iter()
            .flatten()
            .count() as u64;
        let faults = view.frame(&painter, art, present, &framed, height, &holds, &fields);
        found.add((i - r.start) as u64, &faults, &name);
    }
    Ok(Checked {
        by_place,
        placed,
        found: found.all,
    })
}

/// A game drawn by its board's art, its sprites a frame late, held to the
/// view.
fn check_board(
    rt: &mut crate::theme_run::Run,
    r: &Recorded,
    art: &BoardArt,
    text: &str,
    present: &gp_present::Present,
) -> Result<Checked> {
    let mut theme = art.theme(text).map_err(anyhow::Error::msg)?;
    theme.check_view();
    let mut anim = gp_present::Animator::new();
    let mut lag = SpriteLag::default();
    let mut found = Found::new(&r.name);
    let (mut by_place, mut placed) = (0, 0);
    for (i, f) in r.frames.iter().enumerate() {
        rt.advance(f).map_err(anyhow::Error::msg)?;
        let (spec, w) = (rt.spec(), rt.world());
        anim.step(present, spec, w);
        let scene = anim.scene(present, spec, w);
        let shown: Vec<bool> = scene.bodies.iter().map(Option::is_some).collect();
        if i < r.start {
            let _ = lag.lagged(art, w, &shown);
            continue;
        }
        if art
            .themed_lagged(&mut theme, &mut lag, present, spec, w, &shown)
            .is_none()
        {
            continue;
        }
        let Some(n) = theme.placed else { continue };
        by_place += 1;
        placed += n;
        let faults = std::mem::take(&mut theme.view_faults);
        found.add((i - r.start) as u64, &faults, &|p| {
            theme.picture(p).unwrap_or_default().to_owned()
        });
    }
    Ok(Checked {
        by_place,
        placed,
        found: found.all,
    })
}

fn check(a: &CheckArgs, paths: &Paths) -> Result<Outcome> {
    let game_dir = crate::theme_kit::template_dir(&a.game)?;
    let game_dir = game_dir.canonicalize().unwrap_or(game_dir);
    let (model, _) = crate::theme::read_model(&game_dir)?;
    let theme_dir = crate::theme_coverage::theme_folder(&a.theme, &game_dir)?;
    let art_file = theme_dir.join("art.txt");
    let text = std::fs::read_to_string(&art_file)
        .with_context(|| format!("reading {}", art_file.display()))?;
    let rules = ArtRules::read(&text).map_err(|e| anyhow!("{}: {e}", art_file.display()))?;
    if rules.depth.placing.is_none() {
        bail!(
            "{} has no view that places what it draws (a gp-view 2, 3 or 4 record: docs/formats/format-v1.md); a flat view moves nothing, so there is nothing to check",
            art_file.display()
        );
    }

    let mut runs = recorded(&game_dir)?;
    let names: Vec<String> = runs.iter().map(|r| r.name.clone()).collect();
    if let Some(n) = a.runs.iter().find(|n| !names.contains(n)) {
        bail!(
            "{} has no recorded run {n}; it has: {}",
            model.model.title,
            names.join(", ")
        );
    }
    runs.retain(|r| a.runs.is_empty() || a.runs.contains(&r.name));
    if runs.is_empty() {
        bail!(
            "{} has no recorded runs: no clip in inputs/ and no baseline in baselines/ (gp interp reach --record makes one)",
            model.model.title
        );
    }

    let t = gp_cli_kit::templates::Template::load(&game_dir)?;
    let lifted = crate::cli::cli()
        .lifted_dir(&t, a.rom.as_deref(), paths)?
        .map_err(|e| {
            anyhow!("{e}: the runs are played on your own ROM; add it with `gp roms add`, or give it with --rom")
        })?;
    let dir = lifted.path();
    let bundle_of = |m: &Model| gp_look::bundle(m, dir).map_err(anyhow::Error::msg);
    let bundle = bundle_of(&model)?;
    let spec = gp_interp::compile::compile(&model, &bundle.assets).map_err(anyhow::Error::msg)?;
    let present = gp_look::present::art(&model, &spec, dir)
        .map_err(anyhow::Error::msg)?
        .present;
    let board = BoardArt::load(&model, &spec, dir).map_err(anyhow::Error::msg)?;
    let board = match board {
        Some(b) => {
            let units =
                gp_interp::mapping::board_units_in(&game_dir).map_err(anyhow::Error::msg)?;
            Some(b.in_board_units(units))
        }
        None => None,
    };
    let art = match board {
        Some(_) => None,
        None => {
            Some(Art::new(rules, &present).map_err(|e| anyhow!("{}: {e}", art_file.display()))?)
        }
    };
    let mfile = game_dir.join(gp_interp::mapping::MAPPING_FILE);
    let mapping = match std::fs::read_to_string(&mfile) {
        Ok(t) => Some(
            gp_interp::mapping::Mapping::parse(&t)
                .map_err(|e| anyhow!("{}: {e}", mfile.display()))?,
        ),
        Err(_) => None,
    }
    .filter(|m| !m.draws.is_empty());

    let mut all: Vec<Stretch> = Vec::new();
    let (mut frames, mut by_place, mut placed) = (0u64, 0, 0);
    let mut notes: BTreeSet<String> = BTreeSet::new();
    for r in &runs {
        let started: Bundle = match &r.level {
            Some(l) => bundle_of(&baseline::at_level(&model, l).map_err(anyhow::Error::msg)?)?,
            None => bundle.clone(),
        };
        let mut rt = crate::theme_run::Run::open(&started, &game_dir, paths)?;
        if !rt.not_run.is_empty() {
            notes.insert(format!(
                "its hooks don't run here ({}), so its bodies may stand elsewhere than in play",
                rt.not_run.join(", ")
            ));
        }
        if let (Some(m), Some(p)) = (&mapping, &r.play) {
            match crate::theme_board::draws_of(m, p, &game_dir, a.rom.as_deref(), paths) {
                Ok(d) => rt = rt.with_draws(d)?,
                Err(e) => {
                    notes.insert(format!(
                        "{} was played without the original's random draws ({e:#})",
                        r.name
                    ));
                }
            }
        }
        let c = match (&board, &art) {
            (Some(b), _) => check_board(&mut rt, r, b, &text, &present)?,
            (None, Some(x)) => check_build(&mut rt, r, x, &present)?,
            (None, None) => unreachable!("a game has its board's art or its build's"),
        };
        frames += (r.frames.len() - r.start) as u64;
        by_place += c.by_place;
        placed += c.placed;
        all.extend(c.found);
    }

    let mut out = String::new();
    for s in &all {
        let at = if s.first == s.last {
            format!("frame {}", s.first)
        } else {
            format!("frames {}-{}", s.first, s.last)
        };
        let _ = writeln!(
            out,
            "{} {at}: body {} ({}): {}",
            s.run, s.body, s.pic, s.says
        );
    }
    for n in &notes {
        let _ = writeln!(out, "Note: {n}.");
    }
    let lanes_said = art_board_lanes(&text);
    if !lanes_said {
        let _ = writeln!(
            out,
            "Not checked: that each place is where the board has it; the data layer says none of the board's lanes ([[lane]])."
        );
    }
    let _ = writeln!(
        out,
        "{}: {} runs, {frames} frames, {by_place} of them on a screen drawn by place, {placed} places read; {} wrong.",
        theme_dir.display(),
        runs.len(),
        all.len()
    );
    if by_place == 0 {
        let _ = writeln!(
            out,
            "No frame was on a screen drawn by place, so nothing was checked."
        );
    }
    Ok(Outcome {
        json: json!({
            "theme": theme_dir.display().to_string(),
            "game": model.model.name,
            "runs": runs.iter().map(|r| r.name.clone()).collect::<Vec<_>>(),
            "frames": frames,
            "frames_by_place": by_place,
            "places": placed,
            "board_lanes_checked": lanes_said,
            "notes": notes,
            "wrong": all.iter().map(|s| json!({
                "run": s.run, "first": s.first, "last": s.last, "rule": s.rule.word(),
                "body": s.body, "picture": s.pic, "says": s.says,
            })).collect::<Vec<_>>(),
        }),
        text: out,
        exit: u8::from(!all.is_empty() || by_place == 0),
    })
}

/// Whether the look says the board's own lanes.
fn art_board_lanes(text: &str) -> bool {
    ArtRules::read(text).is_ok_and(|r| !r.depth.board.is_empty())
}
