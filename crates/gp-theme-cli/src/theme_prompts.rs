//! `gp theme prompts`: a theme's pose prompts in layers (docs/theme-kit.md,
//! "Prompts in layers"; GitHub issue 95; gp_mcp::layers).
//!
//! - `plan` reads a run's whole prompts and prints how they lift into
//!   layers: each layer's words and how many poses use it, each pose's own
//!   parts, and each pose that keeps its whole prompt, with why. It writes
//!   nothing.
//! - `migrate` writes that plan: the layer files under the run's
//!   `prompts/`, and in each layered pose's record its own parts under
//!   `[layers]`. A record's prompt, picked candidate, approval, pictures
//!   and candidates are left as they are.
//! - `show` prints the layers, or one pose's composed prompt with each
//!   part labelled by the layer it came from.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow, bail};
use clap::{Args, Subcommand};
use gp_evidence::Paths;
use gp_mcp::{layers, pose};
use serde_json::{Value, json};

use crate::Outcome;

/// Which run, and how its poses are grouped where the sheets don't say.
#[derive(Args, Clone, Debug)]
pub struct PlanArgs {
    /// The game, by its folder's name in the games checkout.
    pub game: String,
    /// The theme, by its name (its run folder is
    /// $GP_HOME/work/theme-runs/GAME/THEME).
    pub theme: String,
    /// A character and its poses: `NAME=CELLS`, CELLS a comma list of
    /// cells where `R*` is every cell that starts with R. Repeat for each
    /// character. A pose no flag names takes its character from the
    /// sheets: its cast member, else the name its pose words share with
    /// another cell's, else its label, else its slot.
    #[arg(long, value_name = "NAME=CELLS")]
    pub character: Vec<String>,
    /// A scene and its poses, as --character names a character's. A pose
    /// no flag names takes its sheet label as its scene, else its slot.
    #[arg(long, value_name = "NAME=CELLS")]
    pub scene: Vec<String>,
    /// A sentence put last in the global words, after the check that every
    /// layered pose composes to its prompt today. A pose that had it among
    /// its own additions no longer repeats it.
    #[arg(long, value_name = "SENTENCE")]
    pub global_add: Option<String>,
}

#[derive(Subcommand)]
pub enum PromptsCmd {
    /// How a theme's whole pose prompts lift into layers (global, scene,
    /// character, reference and the pose's own), printed and not written:
    /// each layer's words with how many poses use it, each pose with parts
    /// of its own (the most common wording of a shared part becomes the
    /// layer's, a pose with another keeps its own), and each pose that
    /// keeps its whole prompt, with why. A layered pose composes to exactly
    /// its prompt today, runs of space as one. Writes nothing.
    Plan(PlanArgs),
    /// Write the plan `gp theme prompts plan` prints with the same
    /// arguments: the run's prompts/ folder (theme.toml, scenes, characters
    /// and the history), and in each layered pose's record its own parts
    /// under [layers]. A record's prompt, picked candidate and approval,
    /// its pictures and its candidates are left as they are. Refused when
    /// the run's prompts are in layers already, unless --replace. Run
    /// `plan` first and read it.
    Migrate {
        #[command(flatten)]
        plan: PlanArgs,
        /// Write over layers the run already has.
        #[arg(long)]
        replace: bool,
    },
    /// A theme's prompt layers as they are kept, or with CELL one pose's
    /// composed prompt, each part labelled by the layer it came from. With
    /// --run it reads another copy of the run, such as the one approvals
    /// bring into the games repo (GAME/themes/NAME-src/pose-run); there,
    /// with no options of an enhance run kept, an approved pose is
    /// composed with the references its approved picture was made with.
    Show {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name.
        theme: String,
        /// A pose: a cell of the theme's sheet (R01).
        cell: Option<String>,
        /// A copy of the theme's run folder to read in place of
        /// $GP_HOME/work/theme-runs/GAME/THEME.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
    },
}

/// `NAME=CELLS` flags as (name, patterns), in the order given.
fn groups(flags: &[String], what: &str) -> Result<Vec<(String, Vec<String>)>> {
    flags
        .iter()
        .map(|f| {
            let (name, cells) = f
                .split_once('=')
                .filter(|(n, c)| !n.trim().is_empty() && !c.trim().is_empty())
                .ok_or_else(|| anyhow!("--{what} {f}: write it NAME=CELLS (baker=R01,R02,S*)"))?;
            Ok((
                name.trim().to_owned(),
                cells
                    .split(',')
                    .map(|c| c.trim().to_owned())
                    .filter(|c| !c.is_empty())
                    .collect(),
            ))
        })
        .collect()
}

/// The first group whose patterns name the cell: a cell by its name, or
/// `PREFIX*` for every cell that starts so.
fn named<'a>(groups: &'a [(String, Vec<String>)], cell: &str) -> Option<&'a str> {
    groups
        .iter()
        .find(|(_, pats)| {
            pats.iter().any(|p| match p.strip_suffix('*') {
                Some(prefix) => cell.starts_with(prefix),
                None => p == cell,
            })
        })
        .map(|(n, _)| n.as_str())
}

/// A pose's record, None when it has none; a record whose format line
/// this gp does not read (gp_theme::record_format: a newer gp wrote it) is
/// refused by name, so the migration never reads it as no record and
/// writes over it.
fn record_of(run: &Path, cell: &str) -> Result<Option<pose::Record>> {
    let f = pose::record_path(run, cell);
    let Ok(text) = fs::read_to_string(&f) else {
        return Ok(None);
    };
    match gp_theme_records::picture::read_pose(&text) {
        Ok(r) => Ok(r),
        Err(e) if e.starts_with("its format is") => bail!("{}: {e}", f.display()),
        Err(_) => Ok(None),
    }
}

/// The poses of a run as the migration reads them: each cell of its sheets
/// that has a prompt (its record's, else its last call's), with the
/// references its call sends and its character and scene.
pub fn poses_in(run: &Path, a: &PlanArgs) -> Result<Vec<layers::PoseIn>> {
    let characters = groups(&a.character, "character")?;
    let scenes = groups(&a.scene, "scene")?;
    let list = pose::list(run);
    let cells: Vec<Value> = list["poses"].as_array().cloned().unwrap_or_default();
    if cells.is_empty() {
        bail!(
            "{} has no sheets, so no poses to read (make a first round with gp theme generate --enhance)",
            run.display()
        );
    }
    let text = |c: &Value, k: &str| c[k].as_str().unwrap_or("").to_owned();
    // A character's name from the sheets, as pose::same_character groups
    // cells: the words before a pose's first colon when two cells or more
    // share them, else the label, else the slot.
    let name_of = |c: &Value| -> String {
        let w = text(c, "pose");
        match w.find(':') {
            Some(i) if i > 0 && i < 90 => w[..i].to_owned(),
            _ => String::new(),
        }
    };
    let label_of = |c: &Value| -> String {
        let l = text(c, "label");
        if l.is_empty() {
            let s = text(c, "slot");
            if s.is_empty() { "other".to_owned() } else { s }
        } else {
            l
        }
    };
    let mut out = Vec::new();
    for c in &cells {
        let cell = text(c, "cell");
        let rec = record_of(run, &cell)?;
        let prompt = rec
            .as_ref()
            .map(|r| r.prompt.clone())
            .filter(|p| !p.trim().is_empty())
            .or_else(|| pose::candidates(run, &cell).pop().map(|c| c.prompt))
            .unwrap_or_default();
        if prompt.trim().is_empty() {
            continue;
        }
        let character = named(&characters, &cell).map_or_else(
            || {
                let n = name_of(c);
                if !n.is_empty() && cells.iter().filter(|x| name_of(x) == n).count() > 1 {
                    n
                } else {
                    label_of(c)
                }
            },
            str::to_owned,
        );
        let scene = named(&scenes, &cell).map_or_else(|| label_of(c), str::to_owned);
        out.push(layers::PoseIn {
            sent: crate::theme_pose_editor::pose_sent(run, &cell),
            approved: rec.is_some_and(|r| r.approved),
            cell,
            prompt,
            character,
            scene,
        });
    }
    if out.is_empty() {
        bail!("{} has no pose with a prompt yet", run.display());
    }
    Ok(out)
}

fn plan_json(m: &layers::Migration) -> Value {
    let poses: Vec<Value> = m
        .poses
        .iter()
        .map(|(p, out)| match out {
            layers::PoseOut::Layered(l) => json!({
                "cell": p.cell, "approved": p.approved, "sent": p.sent, "layers": l,
            }),
            layers::PoseOut::Whole(why) => json!({
                "cell": p.cell, "approved": p.approved, "sent": p.sent, "whole": why,
            }),
        })
        .collect();
    json!({
        "theme": m.layers.theme,
        "scenes": m.layers.scenes,
        "characters": m.layers.characters,
        "global_added": m.global_added,
        "poses": poses,
    })
}

fn plan(run: &Path, a: &PlanArgs) -> Result<layers::Migration> {
    Ok(layers::migrate(&poses_in(run, a)?, a.global_add.as_deref()))
}

/// One pose's composed prompt, each part under the layer it came from.
fn show_pose(run: &Path, cell: &str) -> Result<Outcome> {
    // A copy with no enhance options kept (the games repo's) can't say what
    // a next call would send: an approved pose is composed with the
    // references its approved picture was made with (GitHub issue 112).
    let made_with = pose::read(run, cell)
        .filter(|r| r.approved && !r.approved_refs.is_empty())
        .filter(|_| !crate::theme_generate::enhance_args_path(run).is_file())
        .map(|r| r.approved_refs);
    let sent = made_with.unwrap_or_else(|| crate::theme_pose_editor::pose_sent(run, cell));
    let Some(c) = layers::prompt(run, cell, &sent) else {
        let whole = pose::next_prompt(run, cell).unwrap_or_default();
        return Ok(Outcome::ok(
            json!({"cell": cell, "layered": false, "prompt": whole}),
            format!(
                "{cell} keeps a whole prompt of its own (it composes from no layers):\n{whole}\n"
            ),
        ));
    };
    let mut text = format!(
        "{cell}: {} characters, sending {}\n",
        c.text.chars().count(),
        sent.iter()
            .map(|t| format!("@{t}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    for p in &c.parts {
        text.push_str(&format!(
            "\n[{}{}]\n{}\n",
            p.slot,
            if p.own {
                ", this pose's own".to_owned()
            } else {
                format!(", from {}", p.layer)
            },
            p.text
        ));
    }
    Ok(Outcome::ok(
        json!({"cell": cell, "layered": true, "sent": sent, "prompt": c.text, "parts": c.parts}),
        text,
    ))
}

fn show_layers(run: &Path) -> Result<Outcome> {
    let Some(l) = layers::read(run) else {
        return Ok(Outcome::ok(
            json!({"layers": null}),
            format!(
                "{} keeps no prompt layers: each pose has its whole prompt. gp theme prompts plan shows how they would lift into layers.\n",
                run.display()
            ),
        ));
    };
    let order: Vec<String> = if l.theme.order.is_empty() {
        layers::SLOTS.iter().map(|s| (*s).to_owned()).collect()
    } else {
        l.theme.order.clone()
    };
    let mut text = format!(
        "ORDER: {}\n\nGLOBAL:\n  {}\n",
        order.join(", "),
        l.theme.global
    );
    if l.theme.lighting.trim().is_empty() {
        text.push_str(&format!(
            "\nLIGHTING (the theme keeps none, so its poses send none and a clip sends gp's own words):\n  {}\n",
            layers::LIGHTING
        ));
    } else {
        text.push_str(&format!(
            "\nLIGHTING (every pose and every clip):\n  {}\n",
            l.theme.lighting
        ));
    }
    if !l.theme.ground.trim().is_empty() {
        text.push_str(&format!(
            "\nGROUND the theme prefers for a character that keeps none: {}\n",
            l.theme.ground.trim()
        ));
    }
    text.push_str(&format!(
        "\nPICTURE the theme's stills are: {}\nMODEL a still made from words goes to: {}\n",
        l.theme.picture(),
        match l.theme.still_model.trim() {
            "" => "gp's default (the theme keeps none)",
            m => m,
        }
    ));
    if !l.theme.game_draws.is_empty() {
        text.push_str(&format!(
            "\nWHAT THE GAME DRAWS ITSELF (sent by a pose that names such a thing, in place of {}):\n  {}\n",
            layers::THING,
            l.theme.game_draws
        ));
    }
    for (tag, t) in &l.theme.refs {
        text.push_str(&format!("\nREFERENCE @{tag}:\n  {t}\n"));
    }
    if !l.theme.refs.contains_key("own") {
        text.push_str(&format!(
            "\nREFERENCE @own (the theme keeps none, so gp's own words):\n  {}\n",
            layers::OWN_TEXT
        ));
    }
    for (n, c) in &l.characters {
        text.push_str(&format!("\nCHARACTER {n}:\n  {}\n", c.description));
        if !c.look_features.is_empty() {
            text.push_str(&format!("  look features: {}\n", c.look_features));
        }
    }
    for (n, s) in &l.scenes {
        text.push_str(&format!(
            "\nSCENE {n}:\n  proportions: {}\n  only: {}\n",
            s.proportions, s.only
        ));
    }
    let drafts = layers::drafts(run);
    for (k, t) in &drafts {
        text.push_str(&format!("\nDRAFT of {k}, not saved:\n  {}\n", t.text));
    }
    Ok(Outcome::ok(
        json!({
            "order": order, "theme": l.theme, "scenes": l.scenes,
            "characters": l.characters, "drafts": drafts,
        }),
        text,
    ))
}

pub fn run(cmd: &PromptsCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
        PromptsCmd::Plan(a) => {
            let run = pose::run_dir(&paths.home, &a.game, &a.theme);
            let m = plan(&run, a)?;
            let mut text = m.report();
            text.push_str("\nNothing was written. gp theme prompts migrate with the same arguments writes this plan.\n");
            Ok(Outcome::ok(plan_json(&m), text))
        }
        PromptsCmd::Migrate { plan: a, replace } => {
            let run = pose::run_dir(&paths.home, &a.game, &a.theme);
            let m = plan(&run, a)?;
            // The approved poses' records as they are, to say which changed.
            let approved: Vec<(String, Vec<u8>)> = m
                .poses
                .iter()
                .map(|(p, _)| p.cell.clone())
                .filter(|c| pose::read(&run, c).is_some_and(|r| r.approved))
                .map(|c| {
                    let bytes = fs::read(pose::record_path(&run, &c)).unwrap_or_default();
                    (c, bytes)
                })
                .collect();
            let n = layers::apply(&run, &m, *replace).map_err(|e| anyhow!("{e}"))?;
            let whole = m.poses.len() - n;
            let changed: Vec<&str> = approved
                .iter()
                .filter(|(c, was)| fs::read(pose::record_path(&run, c)).unwrap_or_default() != *was)
                .map(|(c, _)| c.as_str())
                .collect();
            let mut v = plan_json(&m);
            v["written"] = json!({"run": run, "layered": n, "whole": whole});
            let mut text = format!(
                "wrote {}: the theme's layers, and the own parts of {n} poses in their records ({whole} keep their whole prompt). No record's prompt, picture, candidate or approval was changed, and no call was made.\n",
                run.join("prompts").display()
            );
            // The source's records of approved poses are the truth, and
            // this wrote the home's.
            if !changed.is_empty() {
                let words = pose::home_only_words(&a.game, &a.theme);
                text.push_str(&format!(
                    "{} of approved poses changed ({}). {words}\n",
                    if changed.len() == 1 {
                        "1 record".to_owned()
                    } else {
                        format!("{} records", changed.len())
                    },
                    changed.join(", ")
                ));
                v["home_only"] = json!(words);
                v["home_only_poses"] = json!(changed);
            }
            Ok(Outcome::ok(v, text))
        }
        PromptsCmd::Show {
            game,
            theme,
            cell,
            run,
        } => {
            let run = run
                .clone()
                .unwrap_or_else(|| pose::run_dir(&paths.home, game, theme));
            if !fs::exists(&run).unwrap_or(false) {
                bail!("{} is not there: no run of that theme", run.display());
            }
            match cell {
                Some(c) => show_pose(&run, c),
                None => show_layers(&run),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOBAL: &str = "@orig is 8-bit art; redraw it as a chalk drawing. Keep the green background exactly as it is.";
    const BAKER: &str = "He is a baker: a tall white hat, a round face, a blue apron.";
    const OUTLINE: &str = "@outline is @orig's exact silhouette: he fills that shape.";
    const CELLS: [&str; 4] = ["R01", "R02", "R03", "S01"];

    fn args(more: &[&str]) -> PlanArgs {
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            a: PlanArgs,
        }
        let mut argv = vec!["gp", "hilltop", "chalk"];
        argv.extend(more);
        <Cli as clap::Parser>::parse_from(argv).a
    }

    /// A made-up run: three poses of a baker, the third with its own
    /// wording of the description, and one of a cat; R01 approved on its
    /// one candidate.
    fn hilltop(home: &Path) -> std::path::PathBuf {
        let run = pose::run_dir(home, "hilltop", "chalk");
        fs::create_dir_all(run.join("sheets")).unwrap();
        fs::write(
            run.join("sheets/sheets.json"),
            r#"{"sheets":[{"id":"sheet-01","cells":[
                {"cell":"R01","slot":"entity.baker","label":"baker","pose":"stands, arms down"},
                {"cell":"R02","slot":"entity.baker","label":"baker","pose":"kneads the dough"},
                {"cell":"R03","slot":"entity.baker","label":"baker","pose":"carries a tray"},
                {"cell":"S01","slot":"entity.cat","label":"cat","pose":"sleeps"}]}]}"#,
        )
        .unwrap();
        let prompt = |desc: &str, pose: &str, more: &str| {
            format!("{GLOBAL} {desc} {OUTLINE} Pose and expression, as in @orig: {pose}.{more}")
        };
        let pic = home.join("a.png");
        for (i, (cell, desc, p, more)) in [
            ("R01", BAKER, "stands, arms down", ""),
            ("R02", BAKER, "kneads the dough", " Flour on his hands."),
            (
                "R03",
                "He is a baker seen from behind: a tall white hat, a blue apron's bow.",
                "carries a tray",
                "",
            ),
            ("S01", "It is a cat: grey, curled up.", "sleeps", ""),
        ]
        .into_iter()
        .enumerate()
        {
            fs::write(&pic, format!("picture {i}")).unwrap();
            let words = prompt(desc, p, more);
            pose::add_candidate(
                &run,
                cell,
                &pic,
                &pose::Made {
                    model: "seedream5.5",
                    credits: 2,
                    outline: None,
                    prompt: &words,
                    refs: vec!["orig".into(), "outline".into()],
                },
            )
            .unwrap();
            pose::set_prompt(&run, cell, &words).unwrap();
        }
        pose::approve(&run, "R01", None).unwrap();
        // The run's enhance options, so each pose's call sends @outline.
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            a: crate::theme_generate::GenerateArgs,
        }
        let a = <Cli as clap::Parser>::parse_from([
            "gp",
            "hilltop",
            "--style",
            "chalk",
            "--enhance",
            "--silhouette",
        ])
        .a;
        fs::write(
            crate::theme_generate::enhance_args_path(&run),
            serde_json::to_string(&a).unwrap(),
        )
        .unwrap();
        run
    }

    fn paths(home: &Path) -> Paths {
        Paths {
            home: home.to_owned(),
            store: home.join("store"),
            roms: home.join("roms"),
        }
    }

    /// #276: a pose record a newer gp wrote is refused by its format
    /// line: neither the plan nor the migration reads it as no record.
    #[test]
    fn a_pose_record_of_a_newer_format_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let run = hilltop(d.path());
        let p = paths(d.path());
        let f = pose::record_path(&run, "R02");
        let text = fs::read_to_string(&f).unwrap();
        let (_, body) = text.split_once('\n').unwrap();
        let newer = format!("format = \"gp-pose 9\"\n{body}");
        fs::write(&f, &newer).unwrap();
        let migrate = PromptsCmd::Migrate {
            plan: args(&[]),
            replace: false,
        };
        for cmd in [PromptsCmd::Plan(args(&[])), migrate] {
            let Err(e) = super::run(&cmd, &p) else {
                panic!("a newer record was read");
            };
            let e = e.to_string();
            assert!(e.contains("\"gp-pose 9\""), "{e}");
        }
        assert_eq!(fs::read_to_string(&f).unwrap(), newer);
        assert!(!run.join("prompts").exists());
    }

    /// GitHub issue 95, landing 4: the plan writes nothing, and the
    /// migration leaves every pose composing to exactly the prompt it had,
    /// a drifted pose keeping its own wording as a replaced part, with each
    /// record's prompt, picked candidate and approval untouched.
    #[test]
    fn migration_leaves_every_composed_prompt_as_it_was() {
        let d = tempfile::tempdir().unwrap();
        let run = hilltop(d.path());
        let p = paths(d.path());
        let before: Vec<pose::Record> =
            CELLS.iter().map(|c| pose::read(&run, c).unwrap()).collect();

        let planned = super::run(&PromptsCmd::Plan(args(&[])), &p).unwrap();
        assert!(
            planned.text.contains("4 of 4 poses compose"),
            "{}",
            planned.text
        );
        assert!(
            planned.text.contains("Nothing was written"),
            "{}",
            planned.text
        );
        assert!(!run.join("prompts").exists());
        for (c, was) in CELLS.iter().zip(&before) {
            assert_eq!(&pose::read(&run, c).unwrap(), was);
        }
        // The drifted pose is listed with its own description.
        let drifted = planned.json["poses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["cell"] == "R03")
            .unwrap();
        assert!(
            drifted["layers"]["replace"]["character"]
                .as_str()
                .unwrap()
                .contains("seen from behind"),
            "{drifted}"
        );

        let done = super::run(
            &PromptsCmd::Migrate {
                plan: args(&[]),
                replace: false,
            },
            &p,
        )
        .unwrap();
        assert_eq!(done.json["written"]["layered"], 4);
        // The approved poses' records changed in the home alone, and the
        // output says how that reaches the theme's source.
        let approved: Vec<&str> = CELLS
            .iter()
            .zip(&before)
            .filter(|(_, was)| was.approved)
            .map(|(c, _)| *c)
            .collect();
        if approved.is_empty() {
            assert_eq!(done.json.get("home_only"), None);
        } else {
            assert_eq!(done.json["home_only_poses"], json!(approved));
            assert!(
                done.text.ends_with(&format!(
                    "{}\n",
                    gp_mcp::pose::home_only_words("hilltop", "chalk")
                )),
                "{}",
                done.text
            );
        }
        let l = layers::read(&run).unwrap();
        assert_eq!(l.theme.global, GLOBAL);
        assert_eq!(l.characters["baker"].description, BAKER);
        assert_eq!(l.theme.refs["outline"], OUTLINE);
        for (c, was) in CELLS.iter().zip(&before) {
            let now = pose::read(&run, c).unwrap();
            assert_eq!(
                (&now.prompt, &now.picked, now.approved, &now.approved_prompt),
                (&was.prompt, &was.picked, was.approved, &was.approved_prompt),
                "{c}"
            );
            let sent = crate::theme_pose_editor::pose_sent(&run, c);
            let composed = layers::prompt(&run, c, &sent).unwrap();
            assert_eq!(
                layers::plain(&composed.text),
                layers::plain(&was.prompt),
                "{c}"
            );
            assert_eq!(pose::candidates(&run, c).len(), 1, "{c}");
        }
        assert_eq!(
            pose::read(&run, "R02").unwrap().layers.unwrap().extra,
            "Flour on his hands."
        );
        // A second migration is refused, and says why.
        let Err(e) = super::run(
            &PromptsCmd::Migrate {
                plan: args(&[]),
                replace: false,
            },
            &p,
        ) else {
            panic!("a second migration wrote over the first");
        };
        assert!(e.to_string().contains("in layers"), "{e}");
        // One pose shown by its parts.
        let shown = super::run(
            &PromptsCmd::Show {
                game: "hilltop".into(),
                theme: "chalk".into(),
                cell: Some("R03".into()),
                run: None,
            },
            &p,
        )
        .unwrap();
        assert!(
            shown.text.contains("[character, this pose's own]"),
            "{}",
            shown.text
        );
        assert!(
            shown.text.contains("[global, from global]"),
            "{}",
            shown.text
        );
    }

    /// A character and a scene named on the command line take the cells
    /// their patterns name, and a sentence given with --global-add is the
    /// global words' last.
    #[test]
    fn a_plan_groups_poses_by_the_names_given_and_adds_the_global_sentence() {
        let d = tempfile::tempdir().unwrap();
        let run = hilltop(d.path());
        let a = args(&[
            "--character",
            "cook=R01,R02",
            "--scene",
            "kitchen=R*",
            "--global-add",
            "No glow.",
        ]);
        let poses = poses_in(&run, &a).unwrap();
        let of = |c: &str| poses.iter().find(|p| p.cell == c).unwrap();
        assert_eq!(
            (of("R01").character.as_str(), of("R03").character.as_str()),
            ("cook", "baker")
        );
        assert!(
            poses
                .iter()
                .all(|p| (p.scene == "kitchen") == p.cell.starts_with('R'))
        );
        assert_eq!(of("S01").scene, "cat");
        assert_eq!(of("R01").sent, ["orig", "outline"]);
        assert!(of("R01").approved && !of("R02").approved);
        let m = layers::migrate(&poses, a.global_add.as_deref());
        assert!(m.layers.theme.global.ends_with("No glow."));
        assert!(groups(&["cook".to_owned()], "character").is_err());
    }
}
