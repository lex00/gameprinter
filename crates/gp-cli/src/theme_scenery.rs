//! `gp theme scenery GAME THEME`: a large-art theme's backgrounds and items
//! of an arcade game drawn by its board, as one flow over the commands that
//! make them (row theme-scenery-flow). Its steps, in order:
//!
//! - pieces: the plan, `plan.toml`, written from the game's board names the
//!   first time (each screen to crop pieces from, each item's sprite codes),
//!   then read and held to its rules;
//! - crops: each screen piece cut from the screen `gp theme look sheet` drew
//!   (at most a quarter of the screen, and at most half of one screen in all,
//!   so no screen goes whole), enlarged to at most SMALL_PIECE on magenta;
//!   each item drawn by `gp theme look piece`;
//! - generate: a `gp-sheets 1` sheets.json of one picture call a piece, made
//!   by `gp theme generate` in its run folder, so its ledger and cap are the
//!   run's: a dry run first, whose estimate is the stop, then the calls with
//!   `--yes`;
//! - cut: each result cut to its piece's size (`gp theme look cut`) into the
//!   theme's art/pieces or art/ folder;
//! - rules: the draft of the theme's lines for them, `theme/scenery-rules.txt`
//!   (a `stage_piece` a screen piece and a room for each screen, a `pic` an
//!   item), with the command that finds each room class's tiles;
//! - check, coverage, shots: `gp theme look check`, `gp theme look coverage`
//!   and `gp theme look play --shots --against original`;
//! - stage: `gp theme look take` into the theme's folder in a games checkout
//!   (`--into`), the pieces and items only.
//!
//! The state is `state.json` beside the plan in RUN/scenery (RUN generate's
//! run folder, `$GP_HOME/work/theme-runs/GAME/STYLE`). A run starts at the
//! first step not done, or at `--from STEP`, and goes on until a step stops
//! it: one that needs the person (the cost's yes) or a change to the plan, or
//! one that fails. Run it again to go on from there.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::Args;
use gp_evidence::Paths;
use gp_theme::pix::Rgba;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_generate::SMALL_PIECE;

/// The flow's steps, in order.
pub(crate) const STEPS: [&str; 9] = [
    "pieces", "crops", "generate", "cut", "rules", "check", "coverage", "shots", "stage",
];

/// Roles a character flow draws, not this one.
const CHARACTER_ROLES: [&str; 4] = ["player", "enemy", "boss", "npc"];

/// The largest share of a screen one crop may take, and all of one
/// screen's crops together: a crop is a piece of the original, never the
/// screen.
const CROP_MOST: f64 = 0.25;
const SCREEN_MOST: f64 = 0.5;

/// A board sprite's size in the board's picture's pixels.
const SPRITE_SIZE: [u32; 2] = [32, 32];

#[derive(Args, Debug, Clone)]
pub struct SceneryArgs {
    /// The game: its folder, or its name in the games checkout.
    pub game: PathBuf,
    /// The theme's folder (holding package.toml and theme/), your copy.
    pub theme: PathBuf,
    /// The style card, for `gp theme generate`'s run folder and words.
    #[arg(long)]
    pub style: String,
    /// Start at this step, doing it and every later one again.
    #[arg(long, value_parser = STEPS)]
    pub from: Option<String>,
    /// Make the paid calls (the estimate's yes): passed to `gp theme
    /// generate`. Only after the person paying said yes to the estimate.
    #[arg(long)]
    pub yes: bool,
    /// Stop before a call would take the run past this many credits.
    #[arg(long, value_name = "CREDITS")]
    pub budget: Option<u32>,
    /// Go no further than the estimate: nothing paid, nothing staged.
    #[arg(long)]
    pub dry_run: bool,
    /// The model each piece is drawn on.
    #[arg(long, default_value = "gen4_image", value_parser = ["gen4_image", "gpt_image_2", "gen4_image_turbo"])]
    pub model: String,
    /// The theme's folder in a games checkout (GAME/themes/NAME) for the
    /// stage step.
    #[arg(long, value_name = "DIR")]
    pub into: Option<PathBuf>,
    /// The run folder (default: $GP_HOME/work/theme-runs/GAME/STYLE, the
    /// one `gp theme generate` uses).
    #[arg(long, value_name = "DIR")]
    pub run: Option<PathBuf>,
    /// Your romset of the game, passed to the steps that read it.
    #[arg(long)]
    pub rom: Option<PathBuf>,
}

/// One piece to draw.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct Piece {
    /// Its name: lowercase letters, digits, `-` and `_`.
    pub name: String,
    /// A screen piece's screen, by its `board-screen` slot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screen: Option<String>,
    /// A screen piece's box on the screen's picture, `[x, y, w, h]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crop: Option<[u32; 4]>,
    /// An item's picture, `sprite-ENTITY-CODE`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// What it is, in the theme's own words.
    #[serde(default)]
    pub words: String,
}

impl Piece {
    /// Its picture's size in the board's picture's pixels.
    fn size(&self) -> [u32; 2] {
        match self.crop {
            Some([_, _, w, h]) => [w, h],
            None => SPRITE_SIZE,
        }
    }

    /// Where its cut picture goes, under the theme's theme/ folder.
    fn art(&self) -> String {
        match &self.picture {
            Some(p) => format!("art/{p}.png"),
            None => format!("art/pieces/{}.png", self.name),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct Plan {
    #[serde(default)]
    pub piece: Vec<Piece>,
}

/// A step's state.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub(crate) struct Done {
    /// done, stopped or failed.
    pub status: String,
    pub said: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(crate) struct State {
    pub steps: BTreeMap<String, Done>,
}

/// gp itself for the steps that are other gp commands: its exit's success
/// and what it printed.
pub(crate) trait Gp {
    fn run(&mut self, args: &[String]) -> Result<(bool, String)>;
}

pub(crate) struct RealGp;

impl Gp for RealGp {
    fn run(&mut self, args: &[String]) -> Result<(bool, String)> {
        let o = std::process::Command::new(std::env::current_exe()?)
            .args(args)
            .output()?;
        let mut text = String::from_utf8_lossy(&o.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&o.stderr));
        Ok((o.status.success(), text.trim().to_owned()))
    }
}

/// Where a flow reads and writes.
pub(crate) struct Places {
    /// The game's folder, as the steps are given it.
    pub game: PathBuf,
    pub theme: PathBuf,
    /// RUN/scenery: the plan, the state, the sheets.
    pub work: PathBuf,
    pub run: PathBuf,
    /// The folder `gp theme look sheet` writes, with each screen's picture.
    pub sheet: PathBuf,
    /// Where the crops go: under the kit's local part, so `gp theme
    /// generate` holds each to its small-piece rule.
    pub crops: PathBuf,
}

/// How a step ended.
enum End {
    Done(String),
    Stop(String),
    /// Stopped for the person to look: the next run goes on past it.
    Wait(String),
}

fn arg(s: impl AsRef<std::ffi::OsStr>) -> String {
    s.as_ref().to_string_lossy().into_owned()
}

fn name_ok(n: &str) -> bool {
    !n.is_empty()
        && n.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// The draft plan of a game's board names: each item's codes (those the
/// sheet saw, else none), each screen as a note to crop pieces from.
pub(crate) fn draft_plan(
    screens: &[String],
    items: &[String],
    seen: Option<&BTreeMap<String, u64>>,
) -> String {
    let mut out = String::from(
        "# gp theme scenery: the pieces to draw. A screen piece names its screen and its\n# crop, [x, y, w, h] on the screen's picture from `gp theme look sheet` (at most a\n# quarter of the screen, half of it in all); an item names its picture. Write each\n# piece's words, then run gp theme scenery again.\n",
    );
    for s in screens {
        let _ = writeln!(
            out,
            "\n# The screen {s}: add a [[piece]] with screen = \"{s}\" and a crop for each part to draw."
        );
    }
    for e in items {
        let prefix = format!("sprite-{e}-");
        let codes: Vec<&str> = seen
            .map(|s| s.keys().filter_map(|k| k.strip_prefix(&prefix)).collect())
            .unwrap_or_default();
        if codes.is_empty() {
            let _ = writeln!(
                out,
                "\n# The item {e}: no codes seen yet (gp theme look sheet lists them)."
            );
        }
        for c in codes {
            let _ = writeln!(
                out,
                "\n[[piece]]\nname = \"{e}-{c}\"\npicture = \"{prefix}{c}\"\nwords = \"\""
            );
        }
    }
    out
}

/// The plan's problems: names, crops too big for a piece, what isn't one.
pub(crate) fn plan_problems(plan: &Plan, screen_sizes: &BTreeMap<String, [u32; 2]>) -> Vec<String> {
    let mut errs = Vec::new();
    let mut names = std::collections::BTreeSet::new();
    let mut taken: BTreeMap<&str, f64> = BTreeMap::new();
    for p in &plan.piece {
        if !name_ok(&p.name) {
            errs.push(format!(
                "`{}` isn't a piece's name: lowercase letters, digits, - and _",
                p.name
            ));
        }
        if !names.insert(&p.name) {
            errs.push(format!("{}: two pieces of that name", p.name));
        }
        if p.words.trim().is_empty() {
            errs.push(format!("{}: no words say what it is", p.name));
        }
        match (&p.screen, p.crop, &p.picture) {
            (Some(s), Some([x, y, w, h]), None) => {
                let Some([sw, sh]) = screen_sizes.get(s) else {
                    errs.push(format!(
                        "{}: no picture of the screen {s} (gp theme look sheet draws it)",
                        p.name
                    ));
                    continue;
                };
                if w == 0 || h == 0 || x + w > *sw || y + h > *sh {
                    errs.push(format!(
                        "{}: the crop {x},{y},{w},{h} isn't inside {s}'s {sw} by {sh}",
                        p.name
                    ));
                    continue;
                }
                if w > SMALL_PIECE || h > SMALL_PIECE {
                    errs.push(format!(
                        "{}: a crop {w} by {h}, past {SMALL_PIECE} a side",
                        p.name
                    ));
                }
                let share = f64::from(w * h) / f64::from(sw * sh);
                if share > CROP_MOST {
                    errs.push(format!(
                        "{}: the crop is {:.0}% of {s}, past {:.0}%: a piece, never the screen",
                        p.name,
                        share * 100.0,
                        CROP_MOST * 100.0
                    ));
                }
                *taken.entry(s.as_str()).or_default() += share;
            }
            (None, None, Some(pic)) if pic.starts_with("sprite-") => {}
            _ => errs.push(format!(
                "{}: a piece is a screen and a crop, or a picture sprite-ENTITY-CODE",
                p.name
            )),
        }
    }
    for (s, share) in taken {
        if share > SCREEN_MOST {
            errs.push(format!(
                "the crops of {s} take {:.0}% of it, past {:.0}%",
                share * 100.0,
                SCREEN_MOST * 100.0
            ));
        }
    }
    errs
}

/// A crop of a screen's picture, enlarged by whole pixels to at most
/// SMALL_PIECE a side and set on flat magenta.
pub(crate) fn crop(screen: &Rgba, [x, y, w, h]: [u32; 4]) -> Rgba {
    let k = (SMALL_PIECE / w.max(1)).min(SMALL_PIECE / h.max(1)).max(1);
    let mut out = Rgba::new(w * k, h * k);
    for oy in 0..h * k {
        for ox in 0..w * k {
            let p = screen.get(x + ox / k, y + oy / k);
            out.set(ox, oy, if p[3] < 128 { [255, 0, 255, 255] } else { p });
        }
    }
    out
}

/// The sheets.json (`gp-sheets 1`) of one picture call a piece, each with
/// its crop as its reference, and the prompt files beside it.
pub(crate) fn write_sheets(dir: &Path, plan: &Plan, crops: &Path, model: &str) -> Result<()> {
    fs::create_dir_all(dir.join("prompts"))?;
    let mut refs = Vec::new();
    let mut pictures = Vec::new();
    for p in &plan.piece {
        let [w, h] = p.size();
        let id = format!("crop-{}", p.name);
        refs.push(json!({"id": id, "image": crops.join(format!("{id}.png"))}));
        let tag = crate::theme_generate::tag(&id);
        let prompt = format!(
            "{}. One piece of a game's scenery, {w} by {h}, drawn new in the theme's style: the same shape, size and place of its parts as @{tag}, its look the theme's own and not copied. Flat colors and a dark outline, on a flat magenta (#FF00FF) background. No figures, no text, no border.",
            p.words.trim().trim_end_matches('.')
        );
        let file = format!("prompts/{}.txt", p.name);
        fs::write(dir.join(&file), prompt)?;
        pictures.push(json!({
            "slot": p.screen.as_ref().map_or_else(|| p.picture.clone().unwrap_or_default(), |s| format!("screen.{s}")),
            "id": p.name,
            "model": model,
            "refs": [id],
            "prompt_file": file,
            "out": format!("pictures/{}.out.png", p.name),
            "ratio": crate::theme_runway::nearest_ratio(model, w, h),
        }));
    }
    let v = json!({
        "format": crate::theme_generate::SHEETS_FORMAT,
        "made_by": "gp theme scenery",
        "refs": refs,
        "sheets": [],
        "pictures": pictures,
    });
    fs::write(dir.join("sheets.json"), serde_json::to_string_pretty(&v)?)?;
    Ok(())
}

/// The draft of the theme's lines for the pieces: a `stage_piece` a screen
/// piece and a room of each screen, its classes to write, and a `pic` an
/// item. `cell` is a screen cell's side in the screen picture's pixels.
pub(crate) fn draft_rules(plan: &Plan, cell: u32, game: &str, theme: &str) -> String {
    let mut out = String::from(
        "# gp theme scenery's draft of the lines for the pieces it drew. Nothing reads this\n# file: copy what holds into art.txt (a room needs its `stage` line before it).\n",
    );
    for p in plan.piece.iter().filter(|p| p.crop.is_some()) {
        let [w, h] = p.size();
        let _ = writeln!(
            out,
            "stage_piece {} {} {w} {h}",
            p.name,
            p.art().trim_start_matches("art/")
        );
    }
    let mut screens: Vec<&str> = plan
        .piece
        .iter()
        .filter_map(|p| p.screen.as_deref())
        .collect();
    screens.dedup();
    for s in screens {
        let _ = writeln!(out, "#+ room {s}");
        for p in plan.piece.iter().filter(|p| p.screen.as_deref() == Some(s)) {
            let Some([x, y, w, h]) = p.crop else { continue };
            let c = cell.max(1);
            let (c0, r0, c1, r1) = (x / c, y / c, (x + w - 1) / c, (y + h - 1) / c);
            let _ = writeln!(
                out,
                "# TO WRITE the class {n}'s tests: gp theme look cells {theme} --game {game} --screen {s} --only-in {c0},{r0},{c1},{r1}\n#+ room_cells {n}\n#+ room_box {n} {n}",
                n = p.name
            );
        }
    }
    for p in plan
        .piece
        .iter()
        .filter_map(|p| p.picture.as_ref().map(|q| (q, p)))
    {
        let (pic, piece) = p;
        let [w, h] = piece.size();
        let _ = writeln!(out, "pic {pic} {} {w} {h} 0 0", piece.art());
    }
    out
}

/// The sizes of the screens' pictures in the sheet folder.
fn screen_sizes(sheet: &Path, plan: &Plan) -> BTreeMap<String, [u32; 2]> {
    plan.piece
        .iter()
        .filter_map(|p| p.screen.clone())
        .filter_map(|s| {
            let img = Rgba::load(&sheet.join(format!("{s}.png"))).ok()?;
            Some((s, [img.width, img.height]))
        })
        .collect()
}

pub(crate) struct Flow<'a> {
    pub places: Places,
    pub args: SceneryArgs,
    pub gp: &'a mut dyn Gp,
    /// The board names for the first plan: screens, items, codes seen.
    #[allow(clippy::type_complexity)]
    pub names: Option<(Vec<String>, Vec<String>, Option<BTreeMap<String, u64>>)>,
}

impl Flow<'_> {
    fn plan_file(&self) -> PathBuf {
        self.places.work.join("plan.toml")
    }

    fn read_plan(&self) -> Result<Plan> {
        let f = self.plan_file();
        toml::from_str(&fs::read_to_string(&f).with_context(|| format!("reading {}", f.display()))?)
            .with_context(|| format!("{}", f.display()))
    }

    fn gp(&mut self, args: Vec<String>) -> Result<(bool, String)> {
        self.gp.run(&args)
    }

    fn rom_args(&self) -> Vec<String> {
        self.args
            .rom
            .iter()
            .flat_map(|r| ["--rom".to_owned(), arg(r)])
            .collect()
    }

    fn step(&mut self, name: &str) -> Result<End> {
        let game = arg(&self.places.game);
        let theme = arg(&self.places.theme);
        match name {
            "pieces" => {
                if !self.plan_file().is_file() {
                    let (screens, items, seen) = self.names.clone().unwrap_or_default();
                    fs::write(
                        self.plan_file(),
                        draft_plan(&screens, &items, seen.as_ref()),
                    )?;
                    return Ok(End::Stop(format!(
                        "the plan is written in {}: give each screen its pieces' crops and every piece its words, then run again",
                        self.plan_file().display()
                    )));
                }
                let plan = self.read_plan()?;
                if plan.piece.is_empty() {
                    return Ok(End::Stop(format!(
                        "{} lists no piece yet",
                        self.plan_file().display()
                    )));
                }
                let errs = plan_problems(&plan, &screen_sizes(&self.places.sheet, &plan));
                if !errs.is_empty() {
                    return Ok(End::Stop(format!(
                        "the plan has problems:\n  {}",
                        errs.join("\n  ")
                    )));
                }
                Ok(End::Done(format!("{} pieces", plan.piece.len())))
            }
            "crops" => {
                let plan = self.read_plan()?;
                fs::create_dir_all(&self.places.crops)?;
                for p in &plan.piece {
                    let out = self.places.crops.join(format!("crop-{}.png", p.name));
                    match (&p.screen, p.crop, &p.picture) {
                        (Some(s), Some(b), _) => {
                            let file = self.places.sheet.join(format!("{s}.png"));
                            let img = Rgba::load(&file).map_err(anyhow::Error::msg)?;
                            fs::write(&out, crop(&img, b).png())?;
                        }
                        (_, _, Some(pic)) => {
                            let mut a = vec![
                                "theme".into(),
                                "look".into(),
                                "piece".into(),
                                "--game".into(),
                                game.clone(),
                                pic.clone(),
                                "-o".into(),
                                arg(&out),
                            ];
                            a.extend(self.rom_args());
                            let (ok, said) = self.gp(a)?;
                            if !ok {
                                bail!("gp theme look piece {pic}: {said}");
                            }
                        }
                        _ => bail!("{}: neither a crop nor a picture", p.name),
                    }
                }
                Ok(End::Done(format!(
                    "{} crops in {}",
                    plan.piece.len(),
                    self.places.crops.display()
                )))
            }
            "generate" => {
                let plan = self.read_plan()?;
                let sheets = self.places.work.join("sheets");
                write_sheets(&sheets, &plan, &self.places.crops, &self.args.model)?;
                let mut a = vec![
                    "--json".into(),
                    "theme".into(),
                    "generate".into(),
                    game,
                    "--style".into(),
                    self.args.style.clone(),
                    "--sheets".into(),
                    arg(&sheets),
                    "--run".into(),
                    arg(&self.places.run),
                    "--no-fit".into(),
                ];
                if let Some(b) = self.args.budget {
                    a.extend(["--budget".into(), b.to_string()]);
                }
                let mut dry = a.clone();
                dry.push("--dry-run".into());
                let (ok, said) = self.gp(dry)?;
                let est: Value = serde_json::from_str(&said).unwrap_or(Value::Null);
                let to_make = est["to_make"].as_u64().unwrap_or(0);
                let credits = est["credits"].as_u64().unwrap_or(0);
                if !ok {
                    bail!("gp theme generate's dry run refused the plan:\n{said}");
                }
                if to_make == 0 {
                    return Ok(End::Done("every piece is in the run's ledger".into()));
                }
                let estimate = format!(
                    "{to_make} calls, {credits} credits (${:.2}); the estimate is {}",
                    credits as f64 * crate::theme_runway::DOLLARS_PER_CREDIT,
                    self.places.run.join("estimate.txt").display()
                );
                if !self.args.yes || self.args.dry_run {
                    return Ok(End::Stop(format!(
                        "{estimate}. Show the person paying the estimate, and run again with --yes once they say yes"
                    )));
                }
                a.push("--yes".into());
                let (ok, said) = self.gp(a)?;
                if !ok {
                    bail!(
                        "gp theme generate stopped (run again to go on, the ledger keeps what is paid):\n{said}"
                    );
                }
                Ok(End::Done(format!("made: {estimate}")))
            }
            "cut" => {
                let plan = self.read_plan()?;
                let mut missing = Vec::new();
                for p in &plan.piece {
                    let got = self
                        .places
                        .work
                        .join("sheets")
                        .join("pictures")
                        .join(format!("{}.out.png", p.name));
                    if !got.is_file() {
                        missing.push(p.name.clone());
                        continue;
                    }
                    let [w, h] = p.size();
                    let out = self.places.theme.join("theme").join(p.art());
                    if let Some(d) = out.parent() {
                        fs::create_dir_all(d)?;
                    }
                    let (ok, said) = self.gp(vec![
                        "theme".into(),
                        "look".into(),
                        "cut".into(),
                        arg(&got),
                        arg(&out),
                        "--size".into(),
                        format!("{w}x{h}"),
                    ])?;
                    if !ok {
                        bail!("gp theme look cut {}: {said}", p.name);
                    }
                }
                if !missing.is_empty() {
                    return Ok(End::Stop(format!(
                        "no result yet for {}: run generate again (--from generate)",
                        missing.join(", ")
                    )));
                }
                Ok(End::Done(format!("{} pictures cut", plan.piece.len())))
            }
            "rules" => {
                let plan = self.read_plan()?;
                let cell = screen_sizes(&self.places.sheet, &plan)
                    .values()
                    .next()
                    .map_or(16, |[w, _]| (w / 32).max(1));
                let f = self.places.theme.join("theme").join("scenery-rules.txt");
                fs::write(&f, draft_rules(&plan, cell, &game, &theme))?;
                Ok(End::Done(format!("the rules' draft is {}", f.display())))
            }
            "check" | "coverage" => {
                let mut a = vec![
                    "theme".into(),
                    "look".into(),
                    name.to_owned(),
                    theme,
                    "--game".into(),
                    game,
                ];
                a.extend(self.rom_args());
                let (ok, said) = self.gp(a)?;
                if ok {
                    Ok(End::Done(format!("gp theme look {name} passed")))
                } else {
                    Ok(End::Stop(format!(
                        "gp theme look {name} found what to fix (then run again with --from {name}):\n{said}"
                    )))
                }
            }
            "shots" => {
                let out = self.places.work.join("shots");
                let (ok, said) = self.gp(vec![
                    "theme".into(),
                    "look".into(),
                    "play".into(),
                    theme,
                    "--game".into(),
                    game,
                    "--shots".into(),
                    arg(&out),
                    "--against".into(),
                    "original".into(),
                ])?;
                if !ok {
                    bail!("gp theme look play --shots: {said}");
                }
                Ok(End::Wait(format!(
                    "the shots, the theme beside the original, are in {}: the person judges them, then run again to stage",
                    out.display()
                )))
            }
            "stage" => {
                if self.args.dry_run {
                    return Ok(End::Stop("a dry run stages nothing".into()));
                }
                let Some(into) = self.args.into.clone() else {
                    return Ok(End::Stop("name the theme's folder in the games checkout with --into to stage the pictures".into()));
                };
                let plan = self.read_plan()?;
                let mut a = vec![
                    "theme".into(),
                    "look".into(),
                    "take".into(),
                    theme,
                    "--into".into(),
                    arg(&into),
                ];
                for p in &plan.piece {
                    a.extend(["--only".into(), p.art()]);
                }
                let (ok, said) = self.gp(a)?;
                if !ok {
                    bail!("gp theme look take: {said}");
                }
                Ok(End::Done(format!(
                    "{} pictures staged in {}",
                    plan.piece.len(),
                    into.display()
                )))
            }
            _ => bail!("no step {name}"),
        }
    }

    /// Runs from the first step not done (or --from) until one stops.
    pub(crate) fn go(&mut self) -> Result<(State, Vec<String>)> {
        fs::create_dir_all(&self.places.work)?;
        let file = self.places.work.join("state.json");
        let mut state: State = fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        if let Some(from) = &self.args.from {
            let at = STEPS.iter().position(|s| s == from).unwrap_or(0);
            for s in &STEPS[at..] {
                state.steps.remove(*s);
            }
        }
        let mut said = Vec::new();
        for s in STEPS {
            if let Some(d) = state.steps.get_mut(s) {
                // A step that waited for the person to look has been looked at.
                if d.status == "waiting" {
                    d.status = "done".into();
                }
                if d.status == "done" {
                    continue;
                }
            }
            let (status, words) = match self.step(s) {
                Ok(End::Done(w)) => ("done", w),
                Ok(End::Stop(w)) => ("stopped", w),
                Ok(End::Wait(w)) => ("waiting", w),
                Err(e) => ("failed", format!("{e:#}")),
            };
            said.push(format!("{s}: {status}: {words}"));
            state.steps.insert(
                s.to_owned(),
                Done {
                    status: status.into(),
                    said: words,
                },
            );
            fs::write(&file, serde_json::to_string_pretty(&state)?)?;
            if status != "done" {
                break;
            }
        }
        Ok((state, said))
    }
}

/// `gp theme scenery`.
pub fn run(a: &SceneryArgs, paths: &Paths) -> Result<Outcome> {
    let game_dir = crate::theme_kit::template_dir(&a.game)?;
    let (model, _) = crate::theme::read_model(&game_dir)?;
    let Some(names) = crate::theme_board::model_names(&model) else {
        bail!(
            "{} isn't drawn by its board's art, and gp theme scenery is for a game that is",
            model.model.name
        );
    };
    let (game, _, _) = crate::theme_kit::manifest(&game_dir);
    let run = a.run.clone().unwrap_or_else(|| {
        paths
            .home
            .join("work")
            .join("theme-runs")
            .join(&game)
            .join(&a.style)
    });
    let sheet = crate::theme_board::sheet_dir(&paths.home, &model.model.name);
    let items: Vec<String> = names
        .entities
        .iter()
        .filter(|e| {
            model
                .entities
                .get(*e)
                .is_some_and(|x| !CHARACTER_ROLES.contains(&x.core.role.as_str()))
        })
        .cloned()
        .collect();
    let seen = crate::theme_board::read_seen(&sheet);
    let mut gp = RealGp;
    let mut flow = Flow {
        places: Places {
            game: game_dir,
            theme: a.theme.clone(),
            work: run.join("scenery"),
            crops: sheet.join("scenery-crops"),
            run,
            sheet,
        },
        args: a.clone(),
        gp: &mut gp,
        names: Some((names.screens, items, seen)),
    };
    let (state, said) = flow.go()?;
    let stopped = state.steps.values().any(|d| d.status == "failed");
    Ok(Outcome {
        json: json!({"state": state.steps, "work": flow.places.work}),
        text: said.join("\n"),
        exit: u8::from(stopped),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fake gp: each command it was given, and what each step's
    /// command does to the folders as the real one would.
    struct FakeGp {
        calls: Vec<Vec<String>>,
        sheets: PathBuf,
    }

    impl Gp for FakeGp {
        fn run(&mut self, a: &[String]) -> Result<(bool, String)> {
            self.calls.push(a.to_vec());
            let words: Vec<&str> = a.iter().map(String::as_str).collect();
            match &words[..] {
                ["theme", "look", "piece", .., "-o", out] => {
                    fs::write(out, Rgba::new(32, 32).png())?;
                }
                ["--json", "theme", "generate", rest @ ..] if rest.contains(&"--dry-run") => {
                    let m = crate::theme_generate::Manifest::read(&self.sheets, "high")?;
                    let n = m.calls.iter().filter(|c| !c.out.is_file()).count();
                    return Ok((true, json!({"to_make": n, "credits": n * 5}).to_string()));
                }
                ["--json", "theme", "generate", ..] => {
                    let m = crate::theme_generate::Manifest::read(&self.sheets, "high")?;
                    for c in m.calls {
                        fs::create_dir_all(c.out.parent().unwrap())?;
                        fs::write(&c.out, Rgba::new(8, 8).png())?;
                    }
                }
                ["theme", "look", "cut", _, out, ..] => fs::write(out, Rgba::new(4, 4).png())?,
                _ => {}
            }
            Ok((true, String::new()))
        }
    }

    fn args(theme: &Path) -> SceneryArgs {
        SceneryArgs {
            game: PathBuf::from("rooftop"),
            theme: theme.to_owned(),
            style: "chalk".into(),
            from: None,
            yes: false,
            budget: None,
            dry_run: false,
            model: "gen4_image".into(),
            into: None,
            run: None,
            rom: None,
        }
    }

    #[test]
    fn scenery_is_cropped_generated_on_a_yes_cut_and_checked_in_turn() {
        let t = tempfile::tempdir().unwrap();
        let sheet = t.path().join("kits/rooftop/board");
        fs::create_dir_all(&sheet).unwrap();
        let mut screen = Rgba::new(512, 480);
        screen.set(100, 50, [10, 200, 30, 255]);
        fs::write(sheet.join("screen_roof.png"), screen.png()).unwrap();
        let theme = t.path().join("my-theme");
        fs::create_dir_all(theme.join("theme")).unwrap();
        let run = t.path().join("runs/rooftop/chalk");
        let places = || Places {
            game: PathBuf::from("rooftop"),
            theme: theme.clone(),
            work: run.join("scenery"),
            run: run.clone(),
            sheet: sheet.clone(),
            crops: sheet.join("scenery-crops"),
        };
        let mut gp = FakeGp {
            calls: Vec::new(),
            sheets: run.join("scenery/sheets"),
        };
        let names = Some((
            vec!["screen_roof".to_owned()],
            vec!["crate".to_owned()],
            Some(BTreeMap::from([
                ("sprite-crate-4d".to_owned(), 9),
                ("sprite-hero-01".to_owned(), 3),
            ])),
        ));

        // The first run writes the plan from the board's names and stops.
        let (st, _) = Flow {
            places: places(),
            args: args(&theme),
            gp: &mut gp,
            names: names.clone(),
        }
        .go()
        .unwrap();
        assert_eq!(st.steps["pieces"].status, "stopped");
        let draft = fs::read_to_string(run.join("scenery/plan.toml")).unwrap();
        assert!(draft.contains("picture = \"sprite-crate-4d\""), "{draft}");
        assert!(
            !draft.contains("hero"),
            "a character isn't scenery: {draft}"
        );

        // A crop of the whole screen is refused: a piece, never the screen.
        fs::write(
            run.join("scenery/plan.toml"),
            "[[piece]]\nname = \"roof\"\nscreen = \"screen_roof\"\ncrop = [0, 0, 256, 256]\nwords = \"a tin roof\"\n",
        )
        .unwrap();
        let (st, _) = Flow {
            places: places(),
            args: args(&theme),
            gp: &mut gp,
            names: names.clone(),
        }
        .go()
        .unwrap();
        assert_eq!(st.steps["pieces"].status, "stopped");
        assert!(
            st.steps["pieces"].said.contains("never the screen"),
            "{}",
            st.steps["pieces"].said
        );

        // A plan that holds runs to the estimate and stops for the yes.
        fs::write(
            run.join("scenery/plan.toml"),
            "[[piece]]\nname = \"chimney\"\nscreen = \"screen_roof\"\ncrop = [96, 48, 64, 32]\nwords = \"a brick chimney\"\n\n[[piece]]\nname = \"crate-4d\"\npicture = \"sprite-crate-4d\"\nwords = \"a wooden crate\"\n",
        )
        .unwrap();
        let (st, _) = Flow {
            places: places(),
            args: args(&theme),
            gp: &mut gp,
            names: names.clone(),
        }
        .go()
        .unwrap();
        assert_eq!(st.steps["crops"].status, "done");
        assert_eq!(st.steps["generate"].status, "stopped");
        assert!(
            st.steps["generate"].said.contains("2 calls, 10 credits"),
            "{}",
            st.steps["generate"].said
        );
        let c = Rgba::load(&sheet.join("scenery-crops/crop-chimney.png")).unwrap();
        assert_eq!(
            (c.width, c.height),
            (256, 128),
            "enlarged 4 times, at most SMALL_PIECE a side"
        );
        assert_eq!(
            c.get(4 * 4, 2 * 4),
            [10, 200, 30, 255],
            "the screen's pixel at its place in the crop"
        );
        let m = crate::theme_generate::Manifest::read(&run.join("scenery/sheets"), "high").unwrap();
        assert_eq!(m.calls.len(), 2);
        assert!(
            m.calls
                .iter()
                .all(|c| c.kind == "picture" && c.refs.len() == 1)
        );
        assert!(
            !gp.calls.iter().any(|c| c.contains(&"--yes".to_owned())),
            "nothing paid without the yes"
        );

        // With the yes it goes on from generate, not again from the crops.
        let pieces_before = gp
            .calls
            .iter()
            .filter(|c| c.get(2).is_some_and(|w| w == "piece"))
            .count();
        let mut a = args(&theme);
        a.yes = true;
        let (st, said) = Flow {
            places: places(),
            args: a.clone(),
            gp: &mut gp,
            names: names.clone(),
        }
        .go()
        .unwrap();
        assert_eq!(
            gp.calls
                .iter()
                .filter(|c| c.get(2).is_some_and(|w| w == "piece"))
                .count(),
            pieces_before
        );
        for s in ["generate", "cut", "rules", "check", "coverage"] {
            assert_eq!(st.steps[s].status, "done", "{s}: {said:?}");
        }
        assert_eq!(
            st.steps["shots"].status, "waiting",
            "the person judges the shots"
        );
        assert!(
            gp.calls
                .iter()
                .any(|c| c.ends_with(&["--against".to_owned(), "original".to_owned()]))
        );
        assert!(theme.join("theme/art/pieces/chimney.png").is_file());
        assert!(theme.join("theme/art/sprite-crate-4d.png").is_file());
        let rules = fs::read_to_string(theme.join("theme/scenery-rules.txt")).unwrap();
        assert!(
            rules.contains("stage_piece chimney pieces/chimney.png 64 32"),
            "{rules}"
        );
        assert!(rules.contains("#+ room screen_roof"), "{rules}");
        assert!(rules.contains("--only-in 6,3,9,4"), "{rules}");
        assert!(
            rules.contains("pic sprite-crate-4d art/sprite-crate-4d.png 32 32 0 0"),
            "{rules}"
        );

        // Past the shots, the stage step waits for --into, then takes.
        let (st, _) = Flow {
            places: places(),
            args: a.clone(),
            gp: &mut gp,
            names: names.clone(),
        }
        .go()
        .unwrap();
        assert_eq!(st.steps["stage"].status, "stopped");
        a.into = Some(t.path().join("games/rooftop/themes/chalk"));
        let (st, _) = Flow {
            places: places(),
            args: a,
            gp: &mut gp,
            names,
        }
        .go()
        .unwrap();
        assert_eq!(st.steps["stage"].status, "done");
        let take = gp.calls.last().unwrap();
        assert_eq!(take[..3], ["theme", "look", "take"]);
        assert!(take.contains(&"art/pieces/chimney.png".to_owned()));
    }
}
