//! `gp theme steps`: the hand steps of enhancing one of a game's own
//! sprites, each a card on the person's page (row
//! theme-enhance-hand-steps-cards). `start` writes the steps of one
//! enhancement as a plan and raises a card for the first; a YES on a card
//! has gp serve's runner run `gp theme steps run ID N`, which runs that
//! step's own gp command and raises the next step's card. The steps, in
//! order:
//!
//! 1. `gp theme look piece`: the original's frame drawn from the person's
//!    romset, the piece the image model is sent;
//! 2. `gp theme generate --enhance`: the paid redraw of the cells from it;
//! 3. `gp theme fit --large --conform [--bank N]`: the redrawn cells fitted
//!    into the theme folder, brought to the original's outline;
//! 4. `gp theme look stage`: the theme folder put on the page's theme menu,
//!    so the new picture shows in play.
//!
//! A step that fails raises its card again, with why, so a YES tries it
//! again; one never runs without a YES on its own card.
//!
//! | File | What |
//! |---|---|
//! | `$GP_HOME/work/theme-steps/ID.json` | One enhancement: `{id, game, made_ms, at, step?, steps: [{name, says, argv, ask?, ran_ms?, failed?}]}`; `at` is the step whose card is up, `steps.len()` once all ran |
//! | `$GP_HOME/work/theme-steps/ID/piece.png` | The piece step 1 draws, unless `--piece-out` names another |

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use gp_evidence::Paths;
use gp_mcp::asks;
use gp_mcp::policy::Ask;
use serde_json::{Value, json};

use crate::Outcome;

/// The command each step's card runs on a YES.
const RUN: &str = "theme steps run";

#[derive(clap::Subcommand, Debug)]
#[allow(clippy::large_enum_variant)]
pub enum StepsCmd {
    /// Raise the cards for enhancing a sprite of a game's own, one step at a time.
    ///
    /// The steps are drawing the original's frame (gp theme look piece),
    /// redrawing the cells from it (gp theme generate --enhance, which
    /// pays Runway), fitting them into the theme folder (gp theme fit
    /// --large --conform) and putting the folder on the page (gp theme look
    /// stage). Only the first step's card is raised now: each YES runs its
    /// step and raises the next.
    ///
    /// Example: gp theme steps start rooftop --theme ~/neon --sheets
    /// ~/neon-sheets --style neon --cells A03 --piece sprite-guest-1f@0,0
    Start(StartArgs),
    /// Run one step of an enhancement whose card the person said YES to.
    ///
    /// gp serve's runner calls it on the YES; it refuses a step whose card
    /// has no YES. It runs the step's own gp command and raises the next
    /// step's card, or the same card again when the step failed.
    Run {
        /// The enhancement's id, as start printed it.
        id: String,
        /// The step, from 0.
        step: usize,
    },
}

/// The options of `gp theme steps start`.
#[derive(clap::Args, Debug, Clone)]
pub struct StartArgs {
    /// The game: its folder, or its name in the games checkout.
    pub game: PathBuf,
    /// The large-art theme folder the pictures are fitted into and that
    /// goes on the page.
    #[arg(long)]
    pub theme: PathBuf,
    /// The folder `gp theme sheet` wrote, whose cells are redrawn.
    #[arg(long)]
    pub sheets: PathBuf,
    /// The style card, passed to `gp theme generate`.
    #[arg(long)]
    pub style: String,
    /// The cells to redraw from the original's frame (`A03,B01`).
    #[arg(long, value_delimiter = ',', required = true)]
    pub cells: Vec<String>,
    /// Each picture of the original's frame and its place,
    /// `PICTURE[@X,Y]`, for `gp theme look piece`.
    #[arg(long, required = true)]
    pub piece: Vec<String>,
    /// Where the piece goes (default: the enhancement's own folder under
    /// $GP_HOME/work/theme-steps).
    #[arg(long)]
    pub piece_out: Option<PathBuf>,
    /// The colour bank the fitted pictures are named in
    /// (sprite-ENTITY-CODE@BANK), passed to `gp theme fit --bank`.
    #[arg(long)]
    pub bank: Option<u8>,
    /// Put the folder on the page in place of the game's shipped theme of
    /// the same id (`gp theme look stage --as-shipped`).
    #[arg(long)]
    pub as_shipped: bool,
    /// Your romset of the game (default: one under $GP_ROM_DIR the game
    /// accepts).
    #[arg(long)]
    pub rom: Option<PathBuf>,
    /// The words for the redraw (`gp theme generate --enhance-words`).
    #[arg(long)]
    pub enhance_words: Option<String>,
    /// An approved frame of the character, `TAG=FILE`
    /// (`gp theme generate --character`).
    #[arg(long)]
    pub character: Vec<String>,
}

pub(crate) fn run(cmd: &StepsCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
        StepsCmd::Start(a) => start(a, &paths.home),
        StepsCmd::Run { id, step } => run_step(&paths.home, id, *step, &mut run_gp),
    }
}

fn dir(home: &Path) -> PathBuf {
    home.join("work").join("theme-steps")
}

fn plan_file(home: &Path, id: &str) -> Result<PathBuf> {
    if id.is_empty()
        || id.len() > 96
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        bail!("{id:?} isn't an enhancement's id");
    }
    Ok(dir(home).join(format!("{id}.json")))
}

fn read_plan(home: &Path, id: &str) -> Result<Value> {
    let f = plan_file(home, id)?;
    let t = fs::read_to_string(&f).with_context(|| {
        format!(
            "no enhancement {id} (start one with gp theme steps start): {}",
            f.display()
        )
    })?;
    serde_json::from_str(&t).with_context(|| f.display().to_string())
}

fn write_plan(home: &Path, plan: &Value) -> Result<()> {
    let f = plan_file(home, plan["id"].as_str().unwrap_or_default())?;
    fs::create_dir_all(dir(home)).context("making the enhancements' folder")?;
    let tmp = f.with_extension("partial");
    fs::write(&tmp, serde_json::to_string_pretty(plan)?)
        .and_then(|()| fs::rename(&tmp, &f))
        .with_context(|| f.display().to_string())
}

fn path_arg(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// The game's name for a card: its folder's last part.
fn game_name(game: &Path) -> String {
    game.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path_arg(game))
}

/// The four steps of one enhancement: each its name, what its card says
/// and the gp call it runs.
fn steps_of(a: &StartArgs, piece: &Path) -> Vec<Value> {
    let game = path_arg(&a.game);
    let theme = path_arg(&a.theme);
    let sheets = path_arg(&a.sheets);
    let cells = a.cells.join(",");
    let rom: Vec<String> = a
        .rom
        .iter()
        .flat_map(|r| ["--rom".to_owned(), path_arg(r)])
        .collect();

    let mut look = vec!["theme".into(), "look".into(), "piece".into()];
    look.extend(["--game".into(), game.clone()]);
    look.extend(a.piece.iter().cloned());
    look.extend(["--out".into(), path_arg(piece)]);
    look.extend(["--theme".into(), theme.clone()]);
    look.extend(rom.iter().cloned());

    let mut enhance = vec!["theme".into(), "generate".into(), game.clone()];
    enhance.extend(["--style".into(), a.style.clone()]);
    enhance.extend(["--sheets".into(), sheets.clone()]);
    enhance.push("--enhance".into());
    enhance.extend(["--only".into(), cells.clone()]);
    enhance.extend(["--theme".into(), theme.clone()]);
    for c in &a.character {
        enhance.extend(["--character".into(), c.clone()]);
    }
    if let Some(w) = &a.enhance_words {
        enhance.extend(["--enhance-words".into(), w.clone()]);
    }
    enhance.extend(rom.iter().cloned());
    // Fitting is the next card's.
    enhance.extend(["--no-fit".into(), "--yes".into()]);

    let mut fit = vec!["theme".into(), "fit".into(), game.clone()];
    fit.extend(["--sheets".into(), sheets.clone()]);
    fit.extend(["--out".into(), theme.clone()]);
    fit.extend(["--large".into(), "--conform".into()]);
    if let Some(b) = a.bank {
        fit.extend(["--bank".into(), b.to_string()]);
    }
    fit.extend(rom.iter().cloned());

    let mut stage = vec!["theme".into(), "look".into(), "stage".into(), theme.clone()];
    stage.extend(["--game".into(), game.clone()]);
    if a.as_shipped {
        stage.push("--as-shipped".into());
    }

    let parts = a.piece.join(" ");
    let bank = a
        .bank
        .map(|b| format!(", named for colour bank {b}"))
        .unwrap_or_default();
    let menu = if a.as_shipped {
        "in place of the game's own copy of it"
    } else {
        "under its own name"
    };
    vec![
        json!({"name": "piece", "needs": "replaces", "argv": look,
            "says": format!("Draw the original's frame ({parts}) from your romset as the picture the image model will redraw, into {}. Nothing is sent or paid yet.", path_arg(piece))}),
        json!({"name": "enhance", "needs": "spends", "argv": enhance,
            "says": format!("Pay an image service (Runway) to redraw cell {cells} from that frame of the original, into the sheets at {sheets}. Only that small piece of the game is sent.")}),
        json!({"name": "fit", "needs": "replaces", "argv": fit,
            "says": format!("Fit the redrawn cell {cells} into the theme at {theme}, brought to the original's outline{bank}. Its pictures for those frames are replaced.")}),
        json!({"name": "stage", "needs": "replaces", "argv": stage,
            "says": format!("Put the theme at {theme} on your page's theme menu {menu}, so the new picture shows when you play.")}),
    ]
}

fn needs_of(step: &Value) -> Ask {
    match step["needs"].as_str() {
        Some("spends") => Ask::Spend,
        _ => Ask::Replace,
    }
}

/// Raises the card for step `n` of `plan`, with `before` ahead of its
/// words (why it is up again), and records its id in the plan.
fn raise(home: &Path, plan: &mut Value, n: usize, before: &str) -> Result<String> {
    let id = plan["id"].as_str().unwrap_or_default().to_owned();
    let total = plan["steps"].as_array().map_or(0, Vec::len);
    let step = plan["steps"][n].clone();
    let argv = vec![id.clone(), n.to_string()];
    let values = vec![(
        "game".to_owned(),
        plan["game"].as_str().unwrap_or_default().to_owned(),
    )];
    let says = format!(
        "{before}Step {} of {total} of enhancing a sprite: {}",
        n + 1,
        step["says"].as_str().unwrap_or_default()
    );
    let made = asks::make(
        home,
        &asks::New {
            command: RUN,
            argv: &argv,
            values: &values,
            about: &says,
            needs: needs_of(&step),
            cost: None,
            plan: None,
            held: None,
            step: plan["step"].as_str(),
        },
    )
    .map_err(anyhow::Error::msg)?;
    let ask = made["id"].as_str().unwrap_or_default().to_owned();
    asks::mark(home, &ask, "says", json!(asks::capped(&says))).map_err(anyhow::Error::msg)?;
    if plan["step"].is_null()
        && let Some(s) = made["step"].as_str()
    {
        plan["step"] = json!(s);
    }
    plan["steps"][n]["ask"] = json!(ask);
    plan["at"] = json!(n);
    Ok(ask)
}

fn start(a: &StartArgs, home: &Path) -> Result<Outcome> {
    let game = game_name(&a.game);
    if !asks::game_ok(&game) {
        bail!("{game:?} isn't a game's name");
    }
    let made = asks::now_ms();
    let id = format!("{game}-{made}");
    let piece = a
        .piece_out
        .clone()
        .unwrap_or_else(|| dir(home).join(&id).join("piece.png"));
    let mut plan = json!({
        "id": id, "game": game, "made_ms": made, "at": 0,
        "steps": steps_of(a, &piece),
    });
    let ask = raise(home, &mut plan, 0, "")?;
    write_plan(home, &plan)?;
    let names: Vec<&str> = plan["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s["name"].as_str())
        .collect();
    Ok(Outcome::ok(
        json!({"id": id, "ask": ask, "steps": names, "plan": plan_file(home, &id)?}),
        format!(
            "Enhancement {id}: {} steps ({}). The first step's card is on your page: each YES runs its step and puts up the next.\n",
            names.len(),
            names.join(", ")
        ),
    ))
}

/// Whether the person said YES to step `n` of `id`: a card of `theme steps
/// run ID N` the runner is running or that holds a YES not yet used.
fn said_yes(home: &Path, id: &str, n: usize) -> bool {
    let argv = json!([id, n.to_string()]);
    let now = asks::now_ms();
    asks::all(home).iter().any(|a| {
        a["command"] == json!(RUN)
            && a["argv"] == argv
            && (a["state"] == json!("running") || asks::is_yes(a, now))
    })
}

/// Runs one gp call with --json, in this folder and with this home, and
/// returns its last lines, or why it failed with them.
fn run_gp(argv: &[String]) -> Result<Vec<String>> {
    let gp = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("gp"));
    let out = std::process::Command::new(gp)
        .arg("--json")
        .args(argv)
        .env("GP_NO_HINTS", "1")
        .stdin(std::process::Stdio::null())
        .output()
        .context("starting gp")?;
    let (_, lines) = asks::outcome(Some(out.status.success()), &out.stdout, &out.stderr);
    if out.status.success() {
        Ok(lines)
    } else {
        bail!("{}", lines.join("\n"))
    }
}

/// Step `n` of enhancement `id`, run on its card's YES with `call` (gp
/// itself, or a test's stand-in).
fn run_step(
    home: &Path,
    id: &str,
    n: usize,
    call: &mut dyn FnMut(&[String]) -> Result<Vec<String>>,
) -> Result<Outcome> {
    let mut plan = read_plan(home, id)?;
    let total = plan["steps"].as_array().map_or(0, Vec::len);
    if n >= total {
        bail!("enhancement {id} has {total} steps, from 0");
    }
    let at = plan["at"].as_u64().unwrap_or(0) as usize;
    if n != at {
        bail!(
            "step {} of enhancement {id} isn't the one whose card is up (step {} is)",
            n + 1,
            at + 1
        );
    }
    if !said_yes(home, id, n) {
        bail!(
            "step {} of enhancement {id} waits for the person's YES on its card",
            n + 1
        );
    }
    let argv: Vec<String> = plan["steps"][n]["argv"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(str::to_owned))
        .collect();
    let name = plan["steps"][n]["name"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    match call(&argv) {
        Ok(lines) => {
            plan["steps"][n]["ran_ms"] = json!(asks::now_ms());
            if let Some(o) = plan["steps"][n].as_object_mut() {
                o.remove("failed");
            }
            let next = if n + 1 < total {
                Some(raise(home, &mut plan, n + 1, "")?)
            } else {
                plan["at"] = json!(total);
                None
            };
            write_plan(home, &plan)?;
            let then = match &next {
                Some(_) => format!(
                    "the card for step {} ({}) is on the page",
                    n + 2,
                    plan["steps"][n + 1]["name"].as_str().unwrap_or_default()
                ),
                None => "every step has run".to_owned(),
            };
            Ok(Outcome::ok(
                json!({"id": id, "ran": name, "step": n, "lines": lines, "next_ask": next}),
                format!("Step {} of {total} ({name}) ran; {then}.\n", n + 1),
            ))
        }
        Err(e) => {
            let why = e.to_string();
            plan["steps"][n]["failed"] = json!(why);
            let again = raise(
                home,
                &mut plan,
                n,
                &format!("Failed last time ({}); YES tries again. ", first_line(&why)),
            )?;
            write_plan(home, &plan)?;
            Ok(Outcome {
                json: json!({"id": id, "failed": name, "step": n, "why": why, "next_ask": again}),
                text: format!(
                    "Step {} of {total} ({name}) failed: {why}\nIts card is up again.\n",
                    n + 1
                ),
                exit: 1,
            })
        }
    }
}

fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or("").trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(home: &Path) -> StartArgs {
        StartArgs {
            game: PathBuf::from("rooftop"),
            theme: home.join("neon"),
            sheets: home.join("neon-sheets"),
            style: "neon".into(),
            cells: vec!["A03".into()],
            piece: vec!["sprite-guest-1f@0,0".into(), "sprite-guest-24@16,0".into()],
            piece_out: None,
            bank: Some(1),
            as_shipped: true,
            rom: None,
            enhance_words: None,
            character: Vec::new(),
        }
    }

    fn open(home: &Path) -> Vec<Value> {
        let now = asks::now_ms();
        asks::all(home)
            .into_iter()
            .filter(|a| asks::is_open(a, now))
            .collect()
    }

    /// The YES on the one open card, as the page writes it, and the
    /// runner's claim of it.
    fn yes(home: &Path) -> Vec<String> {
        let up = open(home);
        assert_eq!(up.len(), 1, "one card up: {up:?}");
        let id = up[0]["id"].as_str().unwrap();
        asks::answer(home, id, asks::Answer::Yes).unwrap();
        let a = asks::claim_for_runner(home, id).expect("claimed");
        assert_eq!(a["command"], json!(RUN));
        a["argv"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap().to_owned())
            .collect()
    }

    /// A stand-in for gp: piece and enhance write their pictures, fit
    /// writes the theme's, stage copies the theme where the page reads it.
    fn fake(home: &Path, ran: &mut Vec<String>, argv: &[String]) -> Result<Vec<String>> {
        let words = argv[..3].join(" ");
        let after = |flag: &str| {
            argv.iter()
                .position(|a| a == flag)
                .map(|i| PathBuf::from(&argv[i + 1]))
        };
        let pic = |p: &Path, what: &[u8]| {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, what).unwrap();
        };
        if words == "theme look piece" {
            pic(&after("--out").unwrap(), b"piece");
        } else if words.starts_with("theme generate") {
            pic(&after("--sheets").unwrap().join("A03.png"), b"redrawn");
        } else if words.starts_with("theme fit") {
            let redrawn = fs::read(after("--sheets").unwrap().join("A03.png"))?;
            pic(
                &after("--out")
                    .unwrap()
                    .join("theme/art/sprite-guest-1f@1.png"),
                &redrawn,
            );
        } else if words == "theme look stage" {
            let from = PathBuf::from(&argv[3]).join("theme/art/sprite-guest-1f@1.png");
            pic(
                &home.join("work/themes/neon/theme/art/sprite-guest-1f@1.png"),
                &fs::read(from)?,
            );
        }
        ran.push(words);
        Ok(vec!["ok".into()])
    }

    #[test]
    fn each_hand_step_is_a_card_and_its_yes_runs_it() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        let out = start(&args(home), home).unwrap();
        let id = out.json["id"].as_str().unwrap().to_owned();
        assert_eq!(
            out.json["steps"],
            json!(["piece", "enhance", "fit", "stage"])
        );

        // Only the first step's card is up, and nothing runs without a YES.
        let up = open(home);
        assert_eq!(up.len(), 1);
        assert!(
            up[0]["says"].as_str().unwrap().contains("Step 1 of 4"),
            "{}",
            up[0]["says"]
        );
        let mut ran = Vec::new();
        let Err(err) = run_step(home, &id, 0, &mut |a| fake(home, &mut ran, a)) else {
            panic!("a step ran with no YES");
        };
        assert!(
            err.to_string().contains("waits for the person's YES"),
            "{err}"
        );
        assert!(ran.is_empty());

        // The enhance card says it pays; the step after it isn't up yet.
        let calls = [
            "theme look piece",
            "theme generate rooftop",
            "theme fit rooftop",
            "theme look stage",
        ];
        for (n, want) in calls.iter().enumerate() {
            let argv = yes(home);
            assert_eq!(argv, vec![id.clone(), n.to_string()]);
            // A later step can't jump the queue.
            if n + 1 < calls.len() {
                assert!(run_step(home, &id, n + 1, &mut |a| fake(home, &mut ran, a)).is_err());
            }
            let r = run_step(home, &id, n, &mut |a| fake(home, &mut ran, a)).unwrap();
            assert_eq!(r.exit, 0, "{}", r.text);
            assert_eq!(ran.last().map(String::as_str), Some(*want));
            if n + 1 < calls.len() {
                let up = open(home);
                assert_eq!(up.len(), 1, "the next card: {up:?}");
                let says = up[0]["says"].as_str().unwrap();
                assert!(says.contains(&format!("Step {} of 4", n + 2)), "{says}");
                if n + 1 == 1 {
                    assert_eq!(up[0]["needs"], json!("spends"));
                    assert!(says.contains("Runway"), "{says}");
                }
            }
        }
        assert_eq!(ran, calls);
        assert!(open(home).is_empty(), "no card left once every step ran");
        let plan = read_plan(home, &id).unwrap();
        assert_eq!(plan["at"], json!(4));

        // The steps' own calls: the fit in the bank and conformed, the
        // generate paid for and leaving the fit to its card, the stage in
        // place of the shipped copy.
        let argv = |n: usize| plan["steps"][n]["argv"].to_string();
        assert!(
            argv(1).contains("\"--enhance\"")
                && argv(1).contains("\"--no-fit\"")
                && argv(1).contains("\"--yes\"")
        );
        assert!(argv(2).contains("\"--conform\"") && argv(2).contains("\"--bank\",\"1\""));
        assert!(argv(3).contains("\"--as-shipped\""));

        // The redrawn picture is in place where the page reads the theme.
        assert_eq!(
            fs::read(home.join("work/themes/neon/theme/art/sprite-guest-1f@1.png")).unwrap(),
            b"redrawn"
        );
    }

    #[test]
    fn a_step_that_fails_puts_its_card_up_again() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        let id = start(&args(home), home).unwrap().json["id"]
            .as_str()
            .unwrap()
            .to_owned();
        yes(home);
        let r = run_step(home, &id, 0, &mut |_| bail!("no romset of rooftop")).unwrap();
        assert_eq!(r.exit, 1);
        let up = open(home);
        assert_eq!(up.len(), 1);
        let says = up[0]["says"].as_str().unwrap();
        assert!(
            says.contains("Failed last time (no romset of rooftop)")
                && says.contains("Step 1 of 4"),
            "{says}"
        );
        // Its YES runs the same step again.
        yes(home);
        let mut ran = Vec::new();
        let r = run_step(home, &id, 0, &mut |a| fake(home, &mut ran, a)).unwrap();
        assert_eq!(r.exit, 0);
        assert_eq!(ran, ["theme look piece"]);
        assert!(
            read_plan(home, &id).unwrap()["steps"][0]
                .get("failed")
                .is_none()
        );
    }
}
