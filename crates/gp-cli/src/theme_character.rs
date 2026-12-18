//! `gp theme character GAME NAME...` and `gp theme cast GAME` without a
//! plan: one character of a theme made from the original's frames to the
//! page, as one flow over the commands that make it (row
//! theme-character-flow; the owner, 2026-11-29: higher level flows that
//! wrap the others). Its steps, in order:
//!
//! - piece: the original's frame of the character's first cell, cut by
//!   `gp theme look piece` into the character's work folder, for the person
//!   to see what the reference stands for;
//! - reference: the first cell alone, by `gp theme generate --enhance`
//!   (a dry run first, whose estimate is the stop without `--yes`), then a
//!   stop until the person approves it (`gp theme approve --character`);
//! - frames: every other cell of the character, by `gp theme generate
//!   --enhance`, which sends the approved picture and the character's frame
//!   words with each;
//! - fit: `gp theme fit --large --conform --character NAME`, whose frame
//!   checks put each failing picture on the sheets' make-again list;
//! - reruns: the character's cells on that list made again (`--again`,
//!   within `--budget`) and fitted again, up to `--rounds` times; what still
//!   fails is for the person to pick;
//! - check, coverage: `gp theme look check` and `gp theme look coverage`;
//! - stage: `gp theme look stage`, the theme on the page's theme menu, and a
//!   wait for the person to judge the character there.
//!
//! The state is `state.json` in RUN/characters/NAME (RUN is `gp theme
//! generate`'s run folder, `$GP_HOME/work/theme-runs/GAME/STYLE`). A run
//! starts at the first step not done, or at `--from STEP`, and goes on until
//! a step stops it: the cost's yes, the reference's approval, the person's
//! judgement, a check that finds something, or a failure. Run it again to go
//! on from there. Each member has a quest-log row, `theme-STYLE-NAME`,
//! which the run files and moves with the flow ([`quest_row`]).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use gp_evidence::Paths;
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_cast::Pass;
use crate::theme_generate::Cell;
use crate::theme_scenery::{Done, Gp, RealGp, State};

/// The flow's steps, in order.
pub(crate) const STEPS: [&str; 8] = [
    "piece",
    "reference",
    "frames",
    "fit",
    "reruns",
    "check",
    "coverage",
    "stage",
];

/// What the flow takes besides [`Pass`]: given without `--plan`.
#[derive(clap::Args, Debug, Clone)]
pub struct FlowArgs {
    /// Without --plan: the theme's folder (holding package.toml and
    /// theme/), your copy, the pictures are fitted into.
    #[arg(long, value_name = "DIR")]
    pub theme: Option<PathBuf>,
    /// Without --plan: the style card, for `gp theme generate`.
    #[arg(long)]
    pub style: Option<String>,
    /// Without --plan: the sheets folder (default: RUN/sheets).
    #[arg(long, value_name = "DIR")]
    pub sheets: Option<PathBuf>,
    /// Without --plan: the run folder (default:
    /// $GP_HOME/work/theme-runs/GAME/STYLE, generate's).
    #[arg(long, value_name = "DIR")]
    pub run: Option<PathBuf>,
    /// Without --plan: your romset of the game, passed to the steps.
    #[arg(long)]
    pub rom: Option<PathBuf>,
    /// Without --plan: start at this step, doing it and every later one
    /// again.
    #[arg(long, value_parser = STEPS)]
    pub from: Option<String>,
    /// Without --plan: how many times a frame the checks fail is made
    /// again before it is left to the person.
    #[arg(long, default_value_t = 2)]
    pub rounds: u32,
    /// Without --plan: the character's colour bank for the fit (default:
    /// its cast entry's, else the bank its frames show in most).
    #[arg(long)]
    pub bank: Option<u8>,
}

impl FlowArgs {
    /// The flow's own options given, by flag: refused with --plan.
    pub fn given(&self) -> Vec<&'static str> {
        let mut v = Vec::new();
        for (on, f) in [
            (self.theme.is_some(), "--theme"),
            (self.style.is_some(), "--style"),
            (self.sheets.is_some(), "--sheets"),
            (self.run.is_some(), "--run"),
            (self.rom.is_some(), "--rom"),
            (self.from.is_some(), "--from"),
            (self.bank.is_some(), "--bank"),
        ] {
            if on {
                v.push(f);
            }
        }
        v
    }
}

/// Where a character's flow reads and writes.
pub(crate) struct Places {
    /// The game's folder, as the steps are given it.
    pub game: PathBuf,
    pub theme: PathBuf,
    pub run: PathBuf,
    pub sheets: PathBuf,
    /// RUN/characters/NAME: the state and the original's piece.
    pub work: PathBuf,
}

/// The cells of the sheets folder, in the sheets' order.
pub(crate) fn sheet_cells(sheets: &Path) -> Result<Vec<Cell>> {
    let f = gp_mcp::pose::real(&sheets.join("sheets.json"));
    let v: Value = serde_json::from_str(
        &gp_theme_records::sheets::read_text(&f).map_err(|e| anyhow::anyhow!("reading {e}"))?,
    )
    .with_context(|| format!("{}", f.display()))?;
    let mut out = Vec::new();
    for sh in v["sheets"].as_array().into_iter().flatten() {
        let cells: Vec<Cell> = serde_json::from_value(sh["cells"].clone())
            .with_context(|| format!("the cells of a sheet in {}", f.display()))?;
        out.extend(cells);
    }
    Ok(out)
}

/// The cast members the cells name, in the order they first come.
pub(crate) fn members(cells: &[Cell]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for m in cells.iter().filter_map(|c| c.member.as_ref()) {
        if !out.contains(m) {
            out.push(m.clone());
        }
    }
    out
}

/// A character's cells: those that name it, or, in sheets written before
/// cells named their member, those whose pose words start with its name.
pub(crate) fn cells_of<'a>(cells: &'a [Cell], name: &str) -> Vec<&'a Cell> {
    let lower = name.to_lowercase();
    cells
        .iter()
        .filter(|c| match &c.member {
            Some(m) => m.eq_ignore_ascii_case(name),
            None => {
                let pose = c.pose.split_once(": ").map_or(c.pose.as_str(), |x| x.1);
                !lower.is_empty() && pose.to_lowercase().starts_with(&lower)
            }
        })
        .collect()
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

pub(crate) struct Flow<'a> {
    /// The character, by its cast name.
    pub name: String,
    pub places: Places,
    pub args: FlowArgs,
    pub pass: Pass,
    pub style: String,
    pub gp: &'a mut dyn Gp,
}

impl Flow<'_> {
    fn rom_args(&self) -> Vec<String> {
        self.args
            .rom
            .iter()
            .flat_map(|r| ["--rom".to_owned(), arg(r)])
            .collect()
    }

    fn cells(&self) -> Result<Vec<Cell>> {
        let all = sheet_cells(&self.places.sheets)?;
        let mine: Vec<Cell> = cells_of(&all, &self.name).into_iter().cloned().collect();
        if mine.is_empty() {
            let cast = members(&all);
            bail!(
                "no cell of {} shows `{}`{}",
                gp_mcp::pose::real(&self.places.sheets.join("sheets.json")).display(),
                self.name,
                if cast.is_empty() {
                    String::new()
                } else {
                    format!("; its cast: {}", cast.join(", "))
                }
            );
        }
        Ok(mine)
    }

    fn approved(&self) -> PathBuf {
        crate::theme_approve::approved_dir(&self.places.sheets)
            .join(format!("{}.png", crate::theme_generate::safe(&self.name)))
    }

    /// `gp theme generate --enhance` over `cells`, without its yes.
    fn generate(&self, cells: &[String], again: bool) -> Vec<String> {
        let mut a = vec![
            "--json".into(),
            "theme".into(),
            "generate".into(),
            arg(&self.places.game),
            "--style".into(),
            self.style.clone(),
            "--sheets".into(),
            arg(&self.places.sheets),
            "--run".into(),
            arg(&self.places.run),
            "--theme".into(),
            arg(&self.places.theme),
            "--enhance".into(),
            "--only".into(),
            cells.join(","),
            "--no-fit".into(),
        ];
        a.extend(self.rom_args());
        if let Some(b) = self.pass.budget {
            a.extend(["--budget".into(), b.to_string()]);
        }
        if again {
            a.push("--again".into());
        }
        a
    }

    /// Makes `cells` on the person's yes: the dry run's estimate first, a
    /// stop with it without `--yes` (or on a dry run), else the calls. None
    /// when they are made (or were already), else why it stopped.
    fn make(&mut self, cells: &[String], again: bool) -> Result<Option<String>> {
        let a = self.generate(cells, again);
        let mut dry = a.clone();
        dry.push("--dry-run".into());
        let (ok, said) = self.gp.run(&dry)?;
        if !ok {
            bail!("gp theme generate's dry run refused it:\n{said}");
        }
        let est: Value = serde_json::from_str(&said).unwrap_or(Value::Null);
        let to_make = est["to_make"].as_u64();
        if to_make == Some(0) {
            return Ok(None);
        }
        let credits = est["credits"].as_u64().unwrap_or(0);
        let estimate = format!(
            "{} of {} ({}), {credits} credits (${:.2}); the estimate is {}",
            to_make.map_or_else(|| "the calls".to_owned(), |n| format!("{n} calls")),
            self.name,
            cells.join(", "),
            credits as f64 * crate::theme_runway::DOLLARS_PER_CREDIT,
            gp_mcp::pose::real(&self.places.run.join("estimate.txt")).display()
        );
        if !self.pass.yes || self.pass.dry_run {
            return Ok(Some(format!(
                "{estimate}. Show the person paying the estimate, and run again with --yes once they say yes"
            )));
        }
        let mut paid = a;
        paid.push("--yes".into());
        let (ok, said) = self.gp.run(&paid)?;
        if !ok {
            return Ok(Some(format!(
                "gp theme generate stopped ({estimate}); its ledger keeps what is paid, so run again to go on, with a larger --budget if the budget stopped it:\n{said}"
            )));
        }
        Ok(None)
    }

    fn fit(&mut self) -> Result<()> {
        let mut a = vec![
            "theme".into(),
            "fit".into(),
            arg(&self.places.game),
            "--sheets".into(),
            arg(&self.places.sheets),
            "--out".into(),
            arg(&self.places.theme),
            "--large".into(),
            "--conform".into(),
            "--character".into(),
            self.name.clone(),
        ];
        if let Some(b) = self.args.bank {
            a.extend(["--bank".into(), b.to_string()]);
        }
        a.extend(self.rom_args());
        let (ok, said) = self.gp.run(&a)?;
        if !ok {
            bail!("gp theme fit --character {}: {said}", self.name);
        }
        Ok(())
    }

    /// The character's cells on the make-again list, with why.
    fn failing(&self) -> Result<Vec<(String, String)>> {
        let mine: Vec<String> = self.cells()?.into_iter().map(|c| c.cell).collect();
        let mut out: Vec<(String, String)> = Vec::new();
        for a in crate::theme_fit_large::read_make_again(&self.places.sheets)? {
            if !mine.contains(&a.cell) {
                continue;
            }
            let why = if a.why.is_empty() {
                a.outline
                    .map_or_else(String::new, |o| format!("outline: {o:.2}"))
            } else {
                a.why.join("; ")
            };
            match out.iter_mut().find(|(c, _)| *c == a.cell) {
                Some((_, w)) if !why.is_empty() => {
                    w.push_str("; ");
                    w.push_str(&why);
                }
                Some(_) => {}
                None => out.push((a.cell.clone(), why)),
            }
        }
        Ok(out)
    }

    fn step(&mut self, step: &str) -> Result<End> {
        let game = arg(&self.places.game);
        let theme = arg(&self.places.theme);
        let cells = self.cells()?;
        let first = cells[0].clone();
        match step {
            "piece" => {
                let Some(pic) = first.pictures.iter().flatten().next() else {
                    return Ok(End::Done(format!(
                        "{} names no game picture: no piece to cut",
                        first.cell
                    )));
                };
                let out = self.places.work.join("original.png");
                let mut a = vec![
                    "theme".into(),
                    "look".into(),
                    "piece".into(),
                    "--game".into(),
                    game,
                    pic.clone(),
                    "--out".into(),
                    arg(&out),
                    "--theme".into(),
                    theme,
                ];
                a.extend(self.rom_args());
                let (ok, said) = self.gp.run(&a)?;
                if !ok {
                    bail!("gp theme look piece {pic}: {said}");
                }
                Ok(End::Done(format!(
                    "the original's {pic} is {}",
                    out.display()
                )))
            }
            "reference" => {
                let approved = self.approved();
                if approved.is_file() {
                    return Ok(End::Done(format!(
                        "{}'s approved picture is {}",
                        self.name,
                        approved.display()
                    )));
                }
                if let Some(why) = self.make(std::slice::from_ref(&first.cell), false)? {
                    return Ok(End::Stop(why));
                }
                Ok(End::Stop(format!(
                    "{first_cell} is {name}'s reference, made alone: the person looks at it (sheets cells/{first_cell}.enhanced.png) and approves it with gp theme approve {game} --character \"{name}\" {first_cell} --sheets {sheets}, or approves a picture of their own in its place; then run again",
                    first_cell = first.cell,
                    name = self.name,
                    sheets = self.places.sheets.display(),
                )))
            }
            "frames" => {
                let rest: Vec<String> = cells.iter().skip(1).map(|c| c.cell.clone()).collect();
                if rest.is_empty() {
                    return Ok(End::Done(format!(
                        "{} has one cell, its reference",
                        self.name
                    )));
                }
                if let Some(why) = self.make(&rest, false)? {
                    return Ok(End::Stop(why));
                }
                Ok(End::Done(format!(
                    "{} made with the approved reference",
                    rest.join(", ")
                )))
            }
            "fit" => {
                self.fit()?;
                let bad = self.failing()?;
                Ok(End::Done(if bad.is_empty() {
                    format!("{} cells fitted, every frame check passed", cells.len())
                } else {
                    format!(
                        "{} cells fitted; to make again: {}",
                        cells.len(),
                        bad.iter()
                            .map(|(c, _)| c.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                }))
            }
            "reruns" => {
                let mut made = 0;
                loop {
                    let bad = self.failing()?;
                    if bad.is_empty() {
                        return Ok(End::Done(if made == 0 {
                            "no frame to make again".to_owned()
                        } else {
                            format!("every frame passes its checks after {made} reruns")
                        }));
                    }
                    let list = bad
                        .iter()
                        .map(|(c, w)| {
                            if w.is_empty() {
                                c.clone()
                            } else {
                                format!("{c} ({w})")
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    if made >= self.args.rounds {
                        return Ok(End::Stop(format!(
                            "still failing after {made} reruns, for the person to pick (approve a frame of their own, or run again with --from reruns): {list}"
                        )));
                    }
                    let again: Vec<String> = bad.into_iter().map(|(c, _)| c).collect();
                    if let Some(why) = self.make(&again, true)? {
                        return Ok(End::Stop(format!("to make again: {list}. {why}")));
                    }
                    made += 1;
                    self.fit()?;
                }
            }
            "check" | "coverage" => {
                let mut a = vec![
                    "theme".into(),
                    "look".into(),
                    step.to_owned(),
                    theme,
                    "--game".into(),
                    game,
                ];
                a.extend(self.rom_args());
                let (ok, said) = self.gp.run(&a)?;
                if ok {
                    Ok(End::Done(format!("gp theme look {step} passed")))
                } else {
                    Ok(End::Stop(format!(
                        "gp theme look {step} found what to fix (then run again with --from {step}):\n{said}"
                    )))
                }
            }
            "stage" => {
                if self.pass.dry_run {
                    return Ok(End::Stop("a dry run stages nothing".into()));
                }
                let (ok, said) = self.gp.run(&[
                    "theme".into(),
                    "look".into(),
                    "stage".into(),
                    theme,
                    "--game".into(),
                    game,
                ])?;
                if !ok {
                    bail!("gp theme look stage: {said}");
                }
                Ok(End::Wait(format!(
                    "the theme is on the page's theme menu: the person plays it and judges {}; run again once they have",
                    self.name
                )))
            }
            _ => bail!("no step {step}"),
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
            // A step that waited for the person to look has been looked at.
            if let Some(d) = state.steps.get_mut(s)
                && d.status == "waiting"
            {
                d.status = "done".into();
            }
            if state.steps.get(s).is_some_and(|d| d.status == "done") {
                continue;
            }
            let (status, words) = match self.step(s) {
                Ok(End::Done(w)) => ("done", w),
                Ok(End::Stop(w)) => ("stopped", w),
                Ok(End::Wait(w)) => ("waiting", w),
                Err(e) => ("failed", format!("{e:#}")),
            };
            said.push(format!("{}: {s}: {status}: {words}", self.name));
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
        fs::write(&file, serde_json::to_string_pretty(&state)?)?;
        if STEPS
            .iter()
            .all(|s| state.steps.get(*s).is_some_and(|d| d.status == "done"))
            && said.is_empty()
        {
            said.push(format!("{}: done, every step", self.name));
        }
        Ok((state, said))
    }
}

/// The quest-log row of a cast member's flow: `theme-STYLE-NAME`.
pub(crate) fn row_name(style: &str, name: &str) -> String {
    crate::mechanic::propose::slug(&format!("theme {style} {name}"), 64)
}

/// The cast member's row in `game`'s quest log (row cast-member-quest-rows:
/// the runner drives the cast a row a member). Filed by
/// `gp mechanic propose`'s own code unless the log has it, with its measure
/// as what would measure it; then moved with the flow: done once the
/// flow's coverage step is done and none of the member's cells is on the
/// sheets' make-again list, parked (in line, `later`) while the flow
/// stops at its reference for the person (the cost's yes, the approval),
/// and back to next from that park once the flow is past it. A done row,
/// or one out of scope, is left as it is. Returns the row and its status.
fn quest_row(
    paths: &Paths,
    game: &str,
    style: &str,
    flow: &Flow,
    state: &State,
) -> Result<(String, String)> {
    let name = &flow.name;
    let row = row_name(style, name);
    let state_file = flow.places.work.join("state.json");
    let again_file =
        gp_mcp::pose::real(&flow.places.sheets.join(crate::theme_fit_large::MAKE_AGAIN));
    let what =
        format!("the {style} theme's {name}, made from the original's frames by gp theme cast");
    let from = format!("gp theme cast {game} --style {style}");
    let measure = format!(
        "{} shows the coverage step done and none of {name}'s cells is on {}",
        state_file.display(),
        again_file.display()
    );
    let plain = format!("The {name} of the {style} theme, drawn from the original's frames.");
    crate::mechanic::propose::propose(
        paths,
        None,
        &crate::mechanic::propose::Proposal {
            game,
            row: &row,
            from: &from,
            what: &what,
            repo: Some("games"),
            measure_needed: Some(&measure),
            plain: Some(&plain),
            ..Default::default()
        },
    )?;
    let covered = state
        .steps
        .get("coverage")
        .is_some_and(|d| d.status == "done");
    let met = covered && flow.failing().is_ok_and(|f| f.is_empty());
    let at = STEPS
        .iter()
        .find(|s| state.steps.get(**s).is_none_or(|d| d.status != "done"))
        .copied();
    let said = at.and_then(|s| state.steps.get(s)).map_or_else(
        || "its end, every step done".to_owned(),
        |d| format!("{} ({}): {}", at.unwrap_or(""), d.status, d.said),
    );
    let f = crate::mechanic::session::queue_file(paths, game)?;
    let status = crate::mechanic::session::update_queue(&f, |q| {
        let Some(r) = q.iter_mut().find(|r| r["mechanic"] == json!(row)) else {
            return Ok(String::new());
        };
        let now = r["status"].as_str().unwrap_or("").to_owned();
        if now == "done" || r["scope"] == json!("out") {
            return Ok(now);
        }
        let ours = now == "in line" && r["blocker"] == json!(crate::mechanic::blocker::LATER);
        let Some(o) = r.as_object_mut() else {
            return Ok(now);
        };
        let (status, note) = if met {
            (
                "done",
                format!(
                    "Met its measure: {} shows the coverage step done, and none of {name}'s cells is on the make-again list",
                    state_file.display()
                ),
            )
        } else if at == Some("reference") {
            o.insert(
                "parked".into(),
                json!(format!("waits for the person at {name}'s reference")),
            );
            o.insert("blocker".into(), json!(crate::mechanic::blocker::LATER));
            (
                "in line",
                format!(
                    "Parked: waits for the person at {name}'s reference; gp theme cast goes on once they say yes. {name}'s flow is at {said}"
                ),
            )
        } else if ours || now == "next" {
            o.remove("parked");
            o.remove("blocker");
            ("next", format!("{name}'s flow is at {said}"))
        } else {
            return Ok(now);
        };
        if status == "done" {
            o.remove("parked");
            o.remove("blocker");
            o.remove("worker");
        }
        o.insert("status".into(), json!(status));
        o.insert("note".into(), json!(crate::next::cut(note.trim(), 600)));
        Ok(status.to_owned())
    })?;
    Ok((row, status))
}

/// Runs the flow for each of `names` in turn: one that stops doesn't stop
/// the next, since each waits on the person apart. With `log` (the home's
/// paths and the game's name) each member has its quest-log row
/// ([`quest_row`]).
pub(crate) fn run_each(
    names: &[String],
    places: impl Fn(&str) -> Places,
    args: &FlowArgs,
    pass: &Pass,
    style: &str,
    gp: &mut dyn Gp,
    log: Option<(&Paths, &str)>,
) -> Result<Outcome> {
    let mut text = Vec::new();
    let mut each = serde_json::Map::new();
    let mut failed = false;
    for n in names {
        let mut flow = Flow {
            name: n.clone(),
            places: places(n),
            args: args.clone(),
            pass: pass.clone(),
            style: style.to_owned(),
            gp: &mut *gp,
        };
        let (state, said) = flow.go()?;
        failed |= state.steps.values().any(|d| d.status == "failed");
        let at = STEPS
            .iter()
            .find(|s| state.steps.get(**s).is_none_or(|d| d.status != "done"))
            .copied();
        let mut one = json!({"state": state.steps, "at": at, "work": flow.places.work});
        text.extend(said);
        if let Some((paths, game)) = log {
            let (row, status) = quest_row(paths, game, style, &flow, &state)?;
            text.push(format!("{n}: quest-log row {row}: {status}"));
            one["row"] = json!({"name": row, "status": status});
        }
        each.insert(n.clone(), one);
    }
    Ok(Outcome {
        json: json!({ "characters": each }),
        text: text.join("\n"),
        exit: u8::from(failed),
    })
}

/// The flow's places and style from the command line, for `names` (none:
/// every cast member the sheets name).
pub(crate) fn run(
    game: &Path,
    names: &[String],
    args: &FlowArgs,
    pass: &Pass,
    paths: &Paths,
) -> Result<Outcome> {
    if pass.again {
        bail!(
            "--again is the plan's: the flow makes again only the frames the checks fail (its reruns step), or every step from one with --from"
        );
    }
    let Some(style) = args.style.clone() else {
        bail!("without --plan, name the style card with --style");
    };
    let Some(theme) = args.theme.clone() else {
        bail!("without --plan, name the theme's folder the pictures are fitted into with --theme");
    };
    let game_dir = crate::theme_kit::template_dir(game)?;
    let (name, _, _) = crate::theme_kit::manifest(&game_dir);
    let run = args.run.clone().unwrap_or_else(|| {
        paths
            .home
            .join("work")
            .join("theme-runs")
            .join(&name)
            .join(&style)
    });
    let sheets = args.sheets.clone().unwrap_or_else(|| run.join("sheets"));
    let names = if names.is_empty() {
        let cast = members(&sheet_cells(&sheets)?);
        if cast.is_empty() {
            bail!(
                "the cells of {} name no cast member: write the sheets again with gp theme sheet, or name each character with gp theme character",
                gp_mcp::pose::real(&sheets.join("sheets.json")).display()
            );
        }
        cast
    } else {
        names.to_vec()
    };
    let places = |n: &str| Places {
        game: game_dir.clone(),
        theme: theme.clone(),
        run: run.clone(),
        sheets: sheets.clone(),
        work: run.join("characters").join(crate::theme_generate::safe(n)),
    };
    // A dry run files no row.
    let log = (!pass.dry_run).then_some((paths, name.as_str()));
    run_each(&names, places, args, pass, &style, &mut RealGp, log)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gp_theme::pix::Rgba;
    use std::collections::BTreeMap;

    const KEY: [u8; 4] = [255, 0, 255, 255];

    /// A fake gp with a fake image model: each command it was given, and
    /// what each step's command does to the folders as the real one would.
    /// The model draws the cells in `bad` with the key colour left in them
    /// the first time (the frame checks' `key` failure), and clean after.
    struct FakeGp {
        calls: Vec<Vec<String>>,
        sheets: PathBuf,
        theme: PathBuf,
        bad: Vec<String>,
        /// How many times the model drew each cell.
        drawn: BTreeMap<String, u32>,
        /// Credits a call, and what each paid run spent.
        credits: u64,
        spent: Vec<u64>,
    }

    impl FakeGp {
        fn after<'a>(a: &'a [String], flag: &str) -> Option<&'a str> {
            a.iter()
                .position(|w| w == flag)
                .and_then(|i| a.get(i + 1))
                .map(String::as_str)
        }

        fn enhanced(&self, cell: &str) -> PathBuf {
            self.sheets
                .join("cells")
                .join(format!("{cell}.enhanced.png"))
        }

        fn cells(&self) -> Vec<Cell> {
            sheet_cells(&self.sheets).unwrap()
        }
    }

    impl Gp for FakeGp {
        fn run(&mut self, a: &[String]) -> Result<(bool, String)> {
            self.calls.push(a.to_vec());
            let w: Vec<&str> = a.iter().map(String::as_str).collect();
            match &w[..] {
                ["theme", "look", "piece", ..] => {
                    let out = Self::after(a, "--out").unwrap();
                    fs::write(out, Rgba::new(16, 16).png())?;
                }
                ["--json", "theme", "generate", ..] => {
                    let only: Vec<String> = Self::after(a, "--only")
                        .unwrap()
                        .split(',')
                        .map(str::to_owned)
                        .collect();
                    let again = a.iter().any(|x| x == "--again");
                    let todo: Vec<String> = only
                        .into_iter()
                        .filter(|c| again || !self.enhanced(c).is_file())
                        .collect();
                    let credits = todo.len() as u64 * self.credits;
                    if a.iter().any(|x| x == "--dry-run") {
                        return Ok((
                            true,
                            json!({"to_make": todo.len(), "credits": credits}).to_string(),
                        ));
                    }
                    assert!(a.iter().any(|x| x == "--yes"), "a paid run has its yes");
                    if let Some(b) = Self::after(a, "--budget")
                        && credits > b.parse::<u64>()?
                    {
                        return Ok((false, "stopped: the next call passes the cap".into()));
                    }
                    self.spent.push(credits);
                    fs::create_dir_all(self.sheets.join("cells"))?;
                    for c in todo {
                        let times = self.drawn.entry(c.clone()).or_default();
                        *times += 1;
                        let mut p = Rgba::new(8, 8);
                        p.set(4, 4, [20, 30, 40, 255]);
                        if *times == 1 && self.bad.contains(&c) {
                            p.set(2, 2, KEY);
                        }
                        fs::write(self.enhanced(&c), p.png())?;
                    }
                }
                ["theme", "fit", ..] => {
                    // The frame checks over the character's cells: one
                    // with the key colour left goes on the make-again list,
                    // a clean one into the theme.
                    let name = Self::after(a, "--character").unwrap();
                    let cells = self.cells();
                    let mine: Vec<&Cell> = cells_of(&cells, name);
                    let mut list: Vec<crate::theme_fit_large::Again> =
                        crate::theme_fit_large::read_make_again(&self.sheets)?
                            .into_iter()
                            .filter(|x| !mine.iter().any(|c| c.cell == x.cell))
                            .collect();
                    let art = self.theme.join("theme/art");
                    fs::create_dir_all(&art)?;
                    for c in mine {
                        let Ok(p) = Rgba::load(&self.enhanced(&c.cell)) else {
                            continue;
                        };
                        let out = art.join(format!("{}.png", c.pictures[0][0]));
                        if p.get(2, 2) == KEY {
                            list.push(crate::theme_fit_large::Again {
                                picture: c.pictures[0][0].clone(),
                                sheet: "sheet-01".into(),
                                cell: c.cell.clone(),
                                outline: Some(0.9),
                                why: vec!["key: 1 game pixel of the key colour left".into()],
                            });
                            let _ = fs::remove_file(&out);
                        } else {
                            fs::write(out, p.png())?;
                        }
                    }
                    let f = self.sheets.join(crate::theme_fit_large::MAKE_AGAIN);
                    if list.is_empty() {
                        let _ = fs::remove_file(&f);
                    } else {
                        fs::write(
                            f,
                            json!({"format": crate::theme_fit_large::MAKE_AGAIN_FORMAT, "least": 0.8, "pictures": list}).to_string(),
                        )?;
                    }
                }
                ["theme", "look", "coverage", ..] => {
                    // The board still draws a figure the theme draws only
                    // in part: a cast member with some of its pictures in
                    // the theme and not all.
                    let cells = self.cells();
                    let art = self.theme.join("theme/art");
                    let has = |c: &Cell| art.join(format!("{}.png", c.pictures[0][0])).is_file();
                    let mut gaps: Vec<String> = Vec::new();
                    for m in members(&cells) {
                        let mine = cells_of(&cells, &m);
                        if mine.iter().any(|&c| has(c)) {
                            gaps.extend(
                                mine.iter()
                                    .filter(|&&c| !has(c))
                                    .map(|c| c.pictures[0][0].clone()),
                            );
                        }
                    }
                    if !gaps.is_empty() {
                        return Ok((false, format!("the board still draws {}", gaps.join(", "))));
                    }
                }
                _ => {}
            }
            Ok((true, String::new()))
        }
    }

    fn cell(id: &str, member: &str, picture: &str) -> Value {
        json!({"cell": id, "slot": "entity.figure", "pose": format!("{member}, a pose"),
               "pictures": [[picture]], "size": [16, 16], "member": member})
    }

    fn flow_args() -> FlowArgs {
        FlowArgs {
            theme: None,
            style: None,
            sheets: None,
            run: None,
            rom: None,
            from: None,
            rounds: 2,
            bank: None,
        }
    }

    /// The flow on a made-up game with two cast members and a fake image
    /// model: each step in order, a stop at each reference's approval and
    /// a run that goes on from the state file, a frame the checks fail made
    /// again within the budget, and coverage clean for both at the end.
    #[test]
    fn a_character_goes_from_its_original_to_the_page_one_resumable_step_at_a_time() {
        let t = tempfile::tempdir().unwrap();
        let run = t.path().join("runs/rooftop/chalk");
        let sheets = run.join("sheets");
        fs::create_dir_all(&sheets).unwrap();
        fs::write(
            sheets.join("sheets.json"),
            json!({"format": "gp-sheets 1", "sheets": [{"id": "sheet-01", "cells": [
                cell("A01", "roofer", "sprite-roofer-01"),
                cell("A02", "roofer", "sprite-roofer-02"),
                cell("A03", "roofer", "sprite-roofer-03"),
                cell("B01", "pigeon", "sprite-pigeon-01"),
                cell("B02", "pigeon", "sprite-pigeon-02"),
            ]}]})
            .to_string(),
        )
        .unwrap();
        let theme = t.path().join("my-theme");
        fs::create_dir_all(theme.join("theme")).unwrap();
        let places = |n: &str| Places {
            game: PathBuf::from("rooftop"),
            theme: theme.clone(),
            run: run.clone(),
            sheets: sheets.clone(),
            work: run.join("characters").join(n),
        };
        let mut gp = FakeGp {
            calls: Vec::new(),
            sheets: sheets.clone(),
            theme: theme.clone(),
            bad: vec!["A03".into()],
            drawn: BTreeMap::new(),
            credits: 5,
            spent: Vec::new(),
        };
        let cast = members(&sheet_cells(&sheets).unwrap());
        assert_eq!(cast, ["roofer", "pigeon"]);
        let args = flow_args();
        let state = |n: &str| -> State {
            serde_json::from_str(
                &fs::read_to_string(run.join("characters").join(n).join("state.json")).unwrap(),
            )
            .unwrap()
        };
        let status = |n: &str, s: &str| state(n).steps.get(s).map(|d| d.status.clone());

        // Without the yes: each member's piece, then its estimate, nothing paid.
        let no_yes = Pass::default();
        let o = run_each(&cast, places, &args, &no_yes, "chalk", &mut gp, None).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        for (n, first) in [("roofer", "A01"), ("pigeon", "B01")] {
            assert_eq!(status(n, "piece").as_deref(), Some("done"));
            assert_eq!(status(n, "reference").as_deref(), Some("stopped"));
            let said = &state(n).steps["reference"].said;
            assert!(
                said.contains(&format!("1 calls of {n} ({first}), 5 credits")),
                "{said}"
            );
            assert!(
                run.join("characters")
                    .join(n)
                    .join("original.png")
                    .is_file()
            );
        }
        assert!(gp.spent.is_empty(), "nothing paid without the yes");

        // With the yes: each reference made alone, then a stop for its approval.
        let yes = Pass {
            yes: true,
            budget: Some(10),
            ..Pass::default()
        };
        run_each(&cast, places, &args, &yes, "chalk", &mut gp, None).unwrap();
        assert_eq!(gp.drawn.keys().collect::<Vec<_>>(), ["A01", "B01"]);
        for n in ["roofer", "pigeon"] {
            assert_eq!(status(n, "reference").as_deref(), Some("stopped"));
            assert!(
                state(n).steps["reference"]
                    .said
                    .contains("gp theme approve rooftop --character"),
                "{}",
                state(n).steps["reference"].said
            );
        }
        // Run again unapproved: the reference isn't paid twice.
        run_each(&cast, places, &args, &yes, "chalk", &mut gp, None).unwrap();
        assert_eq!(gp.spent, [5, 5]);

        // The person approves the roofer's reference; its flow goes on from
        // its state file: no second piece, the frames with the reference,
        // the fit, the bad frame made again within the budget and fitted
        // again, the checks, and the stage, where it waits for the person.
        crate::theme_approve::approve(
            &sheets,
            Some(&run),
            "roofer",
            &arg(sheets.join("cells/A01.enhanced.png")),
        )
        .unwrap();
        let before = gp.calls.len();
        let o = run_each(
            &["roofer".to_owned()],
            places,
            &args,
            &yes,
            "chalk",
            &mut gp,
            None,
        )
        .unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        let kinds: Vec<String> = gp.calls[before..]
            .iter()
            .map(|c| {
                let w: Vec<&str> = c.iter().map(String::as_str).collect();
                match &w[..] {
                    ["--json", "theme", "generate", ..] if c.contains(&"--dry-run".to_owned()) => {
                        "estimate".to_owned()
                    }
                    ["--json", "theme", "generate", ..] => format!(
                        "generate {}{}",
                        FakeGp::after(c, "--only").unwrap(),
                        if c.contains(&"--again".to_owned()) {
                            " again"
                        } else {
                            ""
                        }
                    ),
                    [_, x, y, ..] if *x == "look" => format!("look {y}"),
                    [_, x, ..] => (*x).to_owned(),
                    _ => String::new(),
                }
            })
            .collect();
        assert_eq!(
            kinds,
            [
                "estimate",
                "generate A02,A03",
                "fit",
                "estimate",
                "generate A03 again",
                "fit",
                "look check",
                "look coverage",
                "look stage",
            ],
            "{}",
            o.text
        );
        let rerun = gp.calls[before..]
            .iter()
            .find(|c| c.contains(&"--again".to_owned()))
            .unwrap();
        assert_eq!(FakeGp::after(rerun, "--budget"), Some("10"));
        assert!(gp.spent.iter().all(|s| *s <= 10), "{:?}", gp.spent);
        assert_eq!(
            gp.drawn["A03"], 2,
            "the frame the checks failed, made again"
        );
        let fit = gp.calls[before..].iter().find(|c| c[1] == "fit").unwrap();
        assert!(fit.contains(&"--conform".to_owned()));
        assert_eq!(FakeGp::after(fit, "--character"), Some("roofer"));
        assert!(
            state("roofer").steps["reruns"]
                .said
                .contains("after 1 reruns")
        );
        assert_eq!(status("roofer", "coverage").as_deref(), Some("done"));
        assert_eq!(status("roofer", "stage").as_deref(), Some("waiting"));
        assert_eq!(status("pigeon", "reference").as_deref(), Some("stopped"));

        // The pigeon approved, the cast goes on: the roofer, judged, is done
        // with no call; the pigeon runs to its stage.
        crate::theme_approve::approve(
            &sheets,
            Some(&run),
            "pigeon",
            &arg(sheets.join("cells/B01.enhanced.png")),
        )
        .unwrap();
        let before = gp.calls.len();
        let o = run_each(&cast, places, &args, &yes, "chalk", &mut gp, None).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(
            gp.calls[before..]
                .iter()
                .all(|c| !c.contains(&"roofer".to_owned())),
            "the roofer's flow is done"
        );
        assert!(o.text.contains("roofer: done, every step"), "{}", o.text);
        assert_eq!(status("pigeon", "reruns").as_deref(), Some("done"));
        assert_eq!(status("pigeon", "stage").as_deref(), Some("waiting"));

        // Coverage is clean for both: every picture of each member in the theme.
        for n in ["roofer", "pigeon"] {
            assert_eq!(status(n, "coverage").as_deref(), Some("done"), "{n}");
        }
        let (ok, said) = gp
            .run(&[
                "theme".into(),
                "look".into(),
                "coverage".into(),
                arg(&theme),
                "--game".into(),
                "rooftop".into(),
            ])
            .unwrap();
        assert!(ok, "{said}");
        for p in [
            "roofer-01",
            "roofer-02",
            "roofer-03",
            "pigeon-01",
            "pigeon-02",
        ] {
            assert!(
                theme.join(format!("theme/art/sprite-{p}.png")).is_file(),
                "{p}"
            );
        }
        assert!(!sheets.join(crate::theme_fit_large::MAKE_AGAIN).exists());
    }

    /// A frame the checks fail is left to the person after --rounds reruns,
    /// made again when a round is left, and a rerun past the budget stops
    /// and says so.
    #[test]
    fn a_frame_that_keeps_failing_is_left_to_the_person_and_the_budget_holds() {
        let t = tempfile::tempdir().unwrap();
        let run = t.path().join("run");
        let sheets = run.join("sheets");
        fs::create_dir_all(sheets.join("cells")).unwrap();
        fs::write(
            sheets.join("sheets.json"),
            json!({"format": "gp-sheets 1", "sheets": [{"id": "sheet-01", "cells": [
                cell("A01", "roofer", "sprite-roofer-01"),
                cell("A02", "roofer", "sprite-roofer-02"),
            ]}]})
            .to_string(),
        )
        .unwrap();
        let theme = t.path().join("theme");
        let places = |n: &str| Places {
            game: PathBuf::from("rooftop"),
            theme: theme.clone(),
            run: run.clone(),
            sheets: sheets.clone(),
            work: run.join("characters").join(n),
        };
        let mut gp = FakeGp {
            calls: Vec::new(),
            sheets: sheets.clone(),
            theme: theme.clone(),
            bad: vec!["A02".into()],
            drawn: BTreeMap::new(),
            credits: 5,
            spent: Vec::new(),
        };
        let mut p = Rgba::new(8, 8);
        p.set(4, 4, [20, 30, 40, 255]);
        let own = t.path().join("own.png");
        fs::write(&own, p.png()).unwrap();
        crate::theme_approve::approve(&sheets, None, "roofer", &arg(&own)).unwrap();
        let names = ["roofer".to_owned()];
        let state = || -> State {
            serde_json::from_str(
                &fs::read_to_string(run.join("characters/roofer/state.json")).unwrap(),
            )
            .unwrap()
        };

        // A budget under a rerun's cost: the rerun stops and says so.
        let tight = Pass {
            yes: true,
            budget: Some(5),
            ..Pass::default()
        };
        let mut args = flow_args();
        args.rounds = 0;
        run_each(&names, places, &args, &tight, "chalk", &mut gp, None).unwrap();
        let st = state();
        assert_eq!(st.steps["reference"].status, "done", "approved already");
        assert_eq!(st.steps["fit"].status, "done");
        assert_eq!(st.steps["reruns"].status, "stopped");
        assert!(
            st.steps["reruns"].said.contains("for the person to pick")
                && st.steps["reruns"].said.contains("A02 (key:"),
            "{}",
            st.steps["reruns"].said
        );

        // With a round, the same run from its reruns step: made again
        // within the budget, it passes.
        args.rounds = 1;
        args.from = Some("reruns".into());
        let o = run_each(&names, places, &args, &tight, "chalk", &mut gp, None).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        let st = state();
        assert_eq!(st.steps["reruns"].status, "done", "{}", o.text);
        assert!(st.steps["reruns"].said.contains("after 1 reruns"));
        assert_eq!(gp.drawn["A02"], 2);

        // Two frames to make again cost past the budget: the rerun stops.
        let mut p = Rgba::new(8, 8);
        p.set(2, 2, KEY);
        fs::write(sheets.join("cells/A02.enhanced.png"), p.png()).unwrap();
        fs::write(sheets.join("cells/A01.enhanced.png"), p.png()).unwrap();
        args.from = Some("fit".into());
        let o = run_each(&names, places, &args, &tight, "chalk", &mut gp, None).unwrap();
        let said = &state().steps["reruns"].said;
        assert_eq!(state().steps["reruns"].status, "stopped", "{}", o.text);
        assert!(said.contains("larger --budget"), "{said}");
        assert!(gp.spent.iter().all(|s| *s <= 5), "{:?}", gp.spent);
    }

    /// Row cast-member-quest-rows: the cast on a made-up game with two
    /// members files one quest-log row a member, parked while its flow
    /// waits on the person at the reference, and closed only once its
    /// state.json has the coverage step done and none of its cells is on
    /// the make-again list; a run after files no second row.
    #[test]
    fn a_cast_files_one_quest_row_per_member_closed_by_its_flow() {
        use crate::mechanic::session::{queue_file, read_queue};
        let t = tempfile::tempdir().unwrap();
        let paths = crate::test_paths(&t.path().join("home"));
        let run = t.path().join("runs/rooftop/chalk");
        let sheets = run.join("sheets");
        fs::create_dir_all(&sheets).unwrap();
        fs::write(
            sheets.join("sheets.json"),
            json!({"format": "gp-sheets 1", "sheets": [{"id": "sheet-01", "cells": [
                cell("A01", "roofer", "sprite-roofer-01"),
                cell("A02", "roofer", "sprite-roofer-02"),
                cell("A03", "roofer", "sprite-roofer-03"),
                cell("B01", "pigeon", "sprite-pigeon-01"),
                cell("B02", "pigeon", "sprite-pigeon-02"),
            ]}]})
            .to_string(),
        )
        .unwrap();
        let theme = t.path().join("my-theme");
        fs::create_dir_all(theme.join("theme")).unwrap();
        let places = |n: &str| Places {
            game: PathBuf::from("rooftop"),
            theme: theme.clone(),
            run: run.clone(),
            sheets: sheets.clone(),
            work: run.join("characters").join(n),
        };
        let mut gp = FakeGp {
            calls: Vec::new(),
            sheets: sheets.clone(),
            theme: theme.clone(),
            bad: vec!["A03".into()],
            drawn: BTreeMap::new(),
            credits: 5,
            spent: Vec::new(),
        };
        let cast = members(&sheet_cells(&sheets).unwrap());
        let log = Some((&paths, "rooftop"));
        let q = || read_queue(&queue_file(&paths, "rooftop").unwrap());
        let row = |n: &str| {
            q().into_iter()
                .find(|r| r["mechanic"] == json!(row_name("chalk", n)))
                .unwrap_or_else(|| panic!("no row for {n}: {:?}", q()))
        };
        let status = |n: &str| row(n)["status"].as_str().unwrap().to_owned();
        let mut args = flow_args();
        let yes = Pass {
            yes: true,
            budget: Some(10),
            ..Pass::default()
        };

        // The first run, stopped at each estimate: a row a member, parked
        // on the person, with its measure.
        let o = run_each(
            &cast,
            places,
            &args,
            &Pass::default(),
            "chalk",
            &mut gp,
            log,
        )
        .unwrap();
        assert_eq!(q().len(), 2, "{}", o.text);
        assert_eq!(row_name("chalk", "roofer"), "theme-chalk-roofer");
        for n in ["roofer", "pigeon"] {
            let r = row(n);
            assert_eq!(status(n), "in line", "{r}");
            assert_eq!(r["blocker"], "later");
            let m = r["measure_needed"].as_str().unwrap();
            assert!(m.contains(&format!("characters/{n}/state.json")), "{m}");
            assert!(m.contains(crate::theme_fit_large::MAKE_AGAIN), "{m}");
            assert!(r.get("repo").is_none(), "a theme's row is the game's: {r}");
        }
        assert_eq!(
            o.json["characters"]["roofer"]["row"]["name"],
            "theme-chalk-roofer"
        );

        // The references made, waiting for approval: still parked.
        run_each(&cast, places, &args, &yes, "chalk", &mut gp, log).unwrap();
        assert_eq!(status("roofer"), "in line");
        crate::theme_approve::approve(
            &sheets,
            Some(&run),
            "roofer",
            &arg(sheets.join("cells/A01.enhanced.png")),
        )
        .unwrap();
        crate::theme_approve::approve(
            &sheets,
            Some(&run),
            "pigeon",
            &arg(sheets.join("cells/B01.enhanced.png")),
        )
        .unwrap();

        // Approved, with no rerun allowed: the roofer's bad frame stays on
        // the make-again list, so its flow stops at the reruns, and the
        // pigeon's coverage fails on the roofer's missing picture. Neither
        // row closes; each is back to next from its park.
        args.rounds = 0;
        let o = run_each(&cast, places, &args, &yes, "chalk", &mut gp, log).unwrap();
        for n in ["roofer", "pigeon"] {
            assert_eq!(status(n), "next", "{n}: {}", o.text);
            assert!(row(n).get("blocker").is_none());
        }
        assert!(
            row("roofer")["note"]
                .as_str()
                .unwrap()
                .contains("reruns (stopped)"),
            "{}",
            row("roofer")["note"]
        );

        // Coverage done in its state file is not enough while a cell is on
        // the make-again list.
        let file = run.join("characters/roofer/state.json");
        let mut st: State = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        for s in STEPS {
            st.steps.insert(
                s.to_owned(),
                Done {
                    status: "done".into(),
                    said: String::new(),
                },
            );
        }
        fs::write(&file, serde_json::to_string(&st).unwrap()).unwrap();
        run_each(&cast[..1], places, &args, &yes, "chalk", &mut gp, log).unwrap();
        assert_eq!(status("roofer"), "next");

        // The frame made again and the checks run: both rows done.
        args.rounds = 1;
        args.from = Some("reruns".into());
        let o = run_each(&cast, places, &args, &yes, "chalk", &mut gp, log).unwrap();
        for n in ["roofer", "pigeon"] {
            assert_eq!(status(n), "done", "{n}: {}", o.text);
            assert!(
                row(n)["note"]
                    .as_str()
                    .unwrap()
                    .starts_with("Met its measure"),
                "{}",
                row(n)["note"]
            );
        }
        assert!(!sheets.join(crate::theme_fit_large::MAKE_AGAIN).exists());

        // A run after files no second row and leaves the done rows done.
        args.from = None;
        run_each(&cast, places, &args, &yes, "chalk", &mut gp, log).unwrap();
        assert_eq!(q().len(), 2);
        assert!(q().iter().all(|r| r["status"] == "done"), "{:?}", q());
    }
}
