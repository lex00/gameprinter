//! `gp theme pose`: a pose's own settings in a theme's run folder
//! (docs/theme-kit.md, "A pose's figure box"; GitHub issue 109;
//! gp_mcp::pose).
//!
//! - `figure-box` says where a pose's figure is in its original, leaving
//!   out what the game draws itself, or clears it. It writes the pose's
//!   record (`poses/CELL.toml`) and makes no call.
//! - `prune` lists, and with `--write` takes away, the pictures of each
//!   approved pose's candidates made before its approved one (docs/theme-kit.md,
//!   "Pruning old candidates"; GitHub issue 113; gp_mcp::pose::prune).
//! - `show` prints one pose's record, and for an approved pose its recipe:
//!   all that made its picture (docs/theme-kit.md, "An approved pose's
//!   recipe"; GitHub issue 114). `recipe-check` lists each approved pose
//!   with what its recipe lacks, and `recipe-fill` fills the recipes of
//!   poses approved before it was kept from what the run still records.

use std::path::PathBuf;

use anyhow::{Result, anyhow, bail};
use clap::Subcommand;
use gp_evidence::Paths;
use gp_mcp::pose;
use serde_json::json;

use crate::Outcome;

#[derive(Subcommand)]
pub enum PoseCmd {
    /// Say where a pose's figure is in its original, for a pose whose
    /// original also holds something the game draws itself (an object above
    /// the figure that the prompt leaves out): X Y W H, a box in the pixels
    /// of the original the pose editor shows (poses/CELL/original.png in
    /// the theme's run folder, 4 pixels a game pixel). With it, `gp theme
    /// generate --enhance` and the editor's APPROVE fit the result's figure
    /// onto the box, standing on its bottom, `@outline` is cut from the box
    /// alone and the outline score is measured inside it. --clear takes the
    /// box away, and the pose is placed as before. With neither, prints the
    /// box. Refused for an approved pose. Writes the pose's record in the
    /// run folder and makes no call.
    FigureBox {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name (its run folder is
        /// $GP_HOME/work/theme-runs/GAME/THEME).
        theme: String,
        /// The pose: a cell of the theme's sheet (R01).
        cell: String,
        /// The box: its left, top, width and height.
        #[arg(value_names = ["X", "Y", "W", "H"], num_args = 4, conflicts_with = "clear")]
        r#box: Vec<u32>,
        /// Take the pose's figure box away.
        #[arg(long)]
        clear: bool,
    },
    /// List, and with --write take away, a theme run's old pose
    /// candidates: for each approved pose, the pictures of the candidates
    /// made before its approved one. A pruned candidate's line stays in the
    /// pose's candidates, marked pruned, so the words every round sent are
    /// still on record; only its picture goes, and it can't be picked or
    /// approved after. Left as they are: the approved candidate and every
    /// candidate made after it, the newest --keep of the older ones, a
    /// picture another pose's look is (or was when that pose's approved
    /// picture was made), a picture a file in the run's refs folder is a
    /// copy of, and everything of a pose that isn't approved. The run's
    /// ledger and its kept references are never touched. Without --write it
    /// writes nothing: it prints what would go and the bytes.
    Prune {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name (its run folder is
        /// $GP_HOME/work/theme-runs/GAME/THEME).
        theme: String,
        /// Take the pictures away and mark their lines. Without it, a list
        /// only.
        #[arg(long)]
        write: bool,
        /// How many of the newest older candidates each pose keeps.
        #[arg(long, value_name = "N", default_value_t = 0)]
        keep: usize,
    },
    /// One pose of a theme's run as its record keeps it: whether it is
    /// approved, its model, its candidates, and for an approved pose its
    /// recipe, all that made the approved picture: the model and what it
    /// was sent besides the prompt (ratio, quality, the result's size),
    /// the prompt, each reference by its sha256 with what it was (the
    /// original's frame, its outline, another pose's candidate as the look,
    /// the pose's own earlier picture, a file of the run's refs folder),
    /// the versions of the prompt layers it was composed from and the
    /// pose's own parts, its figure box, where it was pasted, its outline
    /// score, the paid call in the ledger and gp's version. A field nothing
    /// recorded says unknown. Writes nothing.
    Show {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name (its run folder is
        /// $GP_HOME/work/theme-runs/GAME/THEME).
        theme: String,
        /// The pose: a cell of the theme's sheet (R01).
        cell: String,
        /// A copy of the theme's run folder to read in place of
        /// $GP_HOME/work/theme-runs/GAME/THEME.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
    },
    /// List each approved pose of a theme's run with the state of its
    /// recipe: complete, the fields that say unknown (a pose approved, or
    /// a candidate made, before the recipe was kept), or a picture the
    /// recipe names by hash that the run no longer has (the approved
    /// picture, the look it was made with, its own earlier picture, a file
    /// of the run's refs folder). A picture of the original's own art is
    /// named by hash only and drawn again from your ROM, so it is not
    /// looked for. Exits 1 when any recipe is not complete. Writes nothing.
    RecipeCheck {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name (its run folder is
        /// $GP_HOME/work/theme-runs/GAME/THEME).
        theme: String,
        /// A copy of the theme's run folder to read in place of
        /// $GP_HOME/work/theme-runs/GAME/THEME.
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
    },
    /// Fill the recipes of a theme run's approved poses from what the run
    /// still records, for poses approved before the recipe was kept: the
    /// model, prompt and outline score from the approved candidate's line,
    /// the paid call and its task from the ledger, the model's settings and
    /// each reference's hash from the record the enhance run wrote beside
    /// the pose's last result when that is still the approved picture, and
    /// the prompt layers' versions from their history, by the words the
    /// approved prompt holds. What nothing records is marked unknown.
    /// Without --write it writes nothing: it lists what would be filled and
    /// what stays unknown. No call is made.
    RecipeFill {
        /// The game, by its folder's name in the games checkout.
        game: String,
        /// The theme, by its name (its run folder is
        /// $GP_HOME/work/theme-runs/GAME/THEME).
        theme: String,
        /// Write the recipes into the poses' records. Without it, a list
        /// only.
        #[arg(long)]
        write: bool,
    },
}

/// The run folder a command reads: the copy named, else the home's.
fn run_of(paths: &Paths, game: &str, theme: &str, copy: Option<&PathBuf>) -> Result<PathBuf> {
    let run = copy
        .cloned()
        .unwrap_or_else(|| pose::run_dir(&paths.home, game, theme));
    if !std::fs::exists(&run).unwrap_or(false) {
        bail!("{} is not there: no run of that theme", run.display());
    }
    Ok(run)
}

/// What `gp theme pose recipe-check` says: a line for each approved pose.
pub(crate) fn check_text(all: &[pose::Checked]) -> String {
    let mut t = String::new();
    for c in all {
        if c.complete() {
            t.push_str(&format!("{}: recipe complete\n", c.cell));
            continue;
        }
        if !c.unknown.is_empty() {
            t.push_str(&format!("{}: unknown: {}\n", c.cell, c.unknown.join(", ")));
        }
        for m in &c.missing {
            t.push_str(&format!("{}: no longer there: {m}\n", c.cell));
        }
    }
    let whole = all.iter().filter(|c| c.complete()).count();
    t.push_str(&if all.is_empty() {
        "no approved pose in this run\n".to_owned()
    } else {
        format!(
            "{whole} of {} approved poses have a complete recipe{}\n",
            all.len(),
            if whole == all.len() {
                ""
            } else {
                "; gp theme pose recipe-fill fills what the run still records"
            }
        )
    });
    t
}

/// What `gp theme pose recipe-fill` says: a line for each approved pose.
fn fill_text(all: &[pose::Filled], written: bool) -> String {
    let mut t = String::new();
    for f in all {
        let got = if f.filled.is_empty() {
            "nothing to fill".to_owned()
        } else {
            format!("filled {}", f.filled.join(", "))
        };
        let left = if f.unknown.is_empty() {
            "nothing unknown".to_owned()
        } else {
            format!("unknown: {}", f.unknown.join(", "))
        };
        t.push_str(&format!("{}: {got}; {left}\n", f.cell));
    }
    let n = all.iter().filter(|f| !f.filled.is_empty()).count();
    t.push_str(&if n == 0 {
        format!("nothing to fill in {} approved poses\n", all.len())
    } else if written {
        format!("{n} poses' recipes written\n")
    } else {
        format!("{n} poses' recipes would be filled; nothing was written: give --write\n")
    });
    t
}

/// What `gp theme pose show` says of a pose.
fn show_text(cell: &str, v: &serde_json::Value) -> String {
    let n = v["candidates"].as_array().map_or(0, Vec::len);
    let mut t = format!(
        "{cell}: {}, {n} candidate{}, model {}\n",
        if v["approved"] == true {
            "approved"
        } else {
            "not approved"
        },
        if n == 1 { "" } else { "s" },
        v["model"]
            .as_str()
            .filter(|m| !m.is_empty())
            .unwrap_or("not set"),
    );
    match v["approved_recipe_text"].as_str() {
        Some(r) => t.push_str(&format!("\nTHE RECIPE OF ITS APPROVED PICTURE\n{r}")),
        None if v["approved"] == true => t.push_str(
            "\nIts record keeps no recipe: it was approved before the recipe was kept. gp theme pose recipe-fill fills what the run still records.\n",
        ),
        None => t.push_str(&format!(
            "\nthe prompt its next call sends:\n{}\n",
            v["prompt"].as_str().unwrap_or("")
        )),
    }
    t
}

/// Bytes as a person reads them.
fn size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} bytes")
    }
}

/// What a prune says: each candidate that goes with its pose, round and
/// size, each older one left because it is in use, and the sum.
pub(crate) fn prune_text(p: &pose::Prune) -> String {
    let short = |s: &str| s[..s.len().min(12)].to_owned();
    let mut t = String::new();
    for g in &p.goes {
        t.push_str(&format!(
            "{} round {} {} {}\n",
            g.cell,
            g.round,
            short(&g.sha256),
            size(g.bytes)
        ));
    }
    for u in &p.in_use {
        t.push_str(&format!(
            "{} round {} {} stays: {}\n",
            u.cell,
            u.round,
            short(&u.sha256),
            u.why
        ));
    }
    let n = p.goes.len();
    let pictures = if n == 1 { "picture" } else { "pictures" };
    t.push_str(&if n == 0 {
        format!(
            "nothing to prune: no approved pose of {} has an older candidate that isn't kept\n",
            p.approved
        )
    } else if p.written {
        format!(
            "{n} {pictures} of older candidates removed, {}; their lines stay, marked pruned\n",
            size(p.bytes)
        )
    } else {
        format!(
            "{n} {pictures} of older candidates would go, {}; nothing was written: give --write to take them away\n",
            size(p.bytes)
        )
    });
    t
}

pub fn run(cmd: &PoseCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
        PoseCmd::Show {
            game,
            theme,
            cell,
            run,
        } => {
            let run = run_of(paths, game, theme, run.as_ref())?;
            if pose::read(&run, cell).is_none() && pose::candidates(&run, cell).is_empty() {
                bail!(
                    "{cell}: no pose of that name has a record or a candidate in {}",
                    run.display()
                );
            }
            let v = pose::show(&run, cell);
            let text = show_text(cell, &v);
            Ok(Outcome::ok(v, text))
        }
        PoseCmd::RecipeCheck { game, theme, run } => {
            let run = run_of(paths, game, theme, run.as_ref())?;
            let all = pose::recipe_check(&run);
            let text = check_text(&all);
            let whole = all.iter().all(pose::Checked::complete);
            let mut o = Outcome::ok(json!({"run": run, "poses": all, "complete": whole}), text);
            o.exit = u8::from(!whole);
            Ok(o)
        }
        PoseCmd::RecipeFill { game, theme, write } => {
            let run = run_of(paths, game, theme, None)?;
            let all = pose::recipe_fill(&run, *write).map_err(|e| anyhow!("{e}"))?;
            let text = fill_text(&all, *write);
            Ok(Outcome::ok(
                json!({"run": run, "poses": all, "written": write}),
                text,
            ))
        }
        PoseCmd::Prune {
            game,
            theme,
            write,
            keep,
        } => {
            let run = pose::run_dir(&paths.home, game, theme);
            if !std::fs::exists(&run).unwrap_or(false) {
                bail!("{} is not there: no run of that theme", run.display());
            }
            let p = pose::prune(&run, *keep, *write).map_err(|e| anyhow!("{e}"))?;
            let text = prune_text(&p);
            let mut v = serde_json::to_value(&p)?;
            v["run"] = json!(run);
            v["keep"] = json!(keep);
            Ok(Outcome::ok(v, text))
        }
        PoseCmd::FigureBox {
            game,
            theme,
            cell,
            r#box,
            clear,
        } => {
            let run = pose::run_dir(&paths.home, game, theme);
            if !std::fs::exists(&run).unwrap_or(false) {
                bail!("{} is not there: no run of that theme", run.display());
            }
            let said = |b: Option<[u32; 4]>| match b {
                Some([x, y, w, h]) => format!(
                    "{cell}: its figure is the box {x},{y} {w} by {h} of its original; its next call and its next APPROVE place the figure by it\n"
                ),
                None => {
                    format!("{cell}: no figure box; its figure is placed by the whole original\n")
                }
            };
            let now = if *clear {
                pose::set_figure_box(&run, cell, None)
                    .map_err(|e| anyhow!("{e}"))?
                    .figure_box
            } else if let [x, y, w, h] = r#box[..] {
                pose::set_figure_box(&run, cell, Some([x, y, w, h]))
                    .map_err(|e| anyhow!("{e}"))?
                    .figure_box
            } else {
                pose::read(&run, cell).and_then(|r| r.figure_box)
            };
            Ok(Outcome::ok(
                json!({
                    "run": run,
                    "cell": cell,
                    "figure_box": now,
                    "original": pose::original_size(&run, cell),
                    "written": *clear || !r#box.is_empty(),
                }),
                said(now),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_sets_shows_and_clears_a_poses_figure_box() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let paths = Paths {
            store: home.join("store"),
            roms: home.join("roms"),
            home,
        };
        let run = pose::run_dir(&paths.home, "mosshop", "hilltop");
        std::fs::create_dir_all(run.join("poses")).unwrap();
        let cmd = |b: &[u32], clear: bool| PoseCmd::FigureBox {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            cell: "R01".into(),
            r#box: b.to_vec(),
            clear,
        };
        let o = super::run(&cmd(&[0, 64, 64, 64], false), &paths).unwrap();
        assert_eq!(o.json["figure_box"], json!([0, 64, 64, 64]));
        assert_eq!(o.json["written"], true);
        assert_eq!(
            pose::read(&run, "R01").unwrap().figure_box,
            Some([0, 64, 64, 64])
        );
        // With neither, it reads.
        let o = super::run(&cmd(&[], false), &paths).unwrap();
        assert_eq!(o.json["figure_box"], json!([0, 64, 64, 64]));
        assert_eq!(o.json["written"], false);
        let o = super::run(&cmd(&[], true), &paths).unwrap();
        assert!(o.json["figure_box"].is_null());
        assert_eq!(pose::read(&run, "R01").unwrap().figure_box, None);
        // No run of that theme: nothing is made.
        let other = PoseCmd::FigureBox {
            game: "mosshop".into(),
            theme: "rooftop".into(),
            cell: "R01".into(),
            r#box: vec![0, 0, 8, 8],
            clear: false,
        };
        assert!(super::run(&other, &paths).is_err());
    }

    /// GitHub issue 113: without --write the command lists what would go
    /// and its bytes and writes nothing; with it the older candidate's
    /// picture goes and its line stays.
    #[test]
    fn the_command_lists_a_runs_old_candidates_and_takes_them_only_with_write() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let paths = Paths {
            store: home.join("store"),
            roms: home.join("roms"),
            home,
        };
        let run = pose::run_dir(&paths.home, "mosshop", "hilltop");
        let made = |words: &'static str| pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: None,
            prompt: words,
            refs: vec!["orig".into()],
        };
        let mut shas = Vec::new();
        for (n, bytes) in ["the first try", "the second try"].iter().enumerate() {
            let f = d.path().join(format!("{n}.png"));
            std::fs::write(&f, bytes).unwrap();
            shas.push(
                pose::add_candidate(&run, "R01", &f, &made("Draw him."))
                    .unwrap()
                    .sha256,
            );
        }
        pose::approve(&run, "R01", Some(&shas[1])).unwrap();
        let cmd = |write: bool, keep: usize| PoseCmd::Prune {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            write,
            keep,
        };
        let old = pose::picture(&run, "R01", &shas[0]);
        let o = super::run(&cmd(false, 0), &paths).unwrap();
        assert_eq!(o.json["goes"][0]["sha256"], shas[0]);
        assert_eq!(o.json["bytes"], "the first try".len());
        assert_eq!(o.json["written"], false);
        assert!(o.text.contains("R01 round 1") && o.text.contains("13 bytes"));
        assert!(o.text.contains("nothing was written"), "{}", o.text);
        assert!(old.is_file());
        // The newest older one kept on request: nothing goes.
        let o = super::run(&cmd(true, 1), &paths).unwrap();
        assert_eq!(o.json["goes"], json!([]));
        assert!(old.is_file());
        let o = super::run(&cmd(true, 0), &paths).unwrap();
        assert_eq!(o.json["written"], true);
        assert!(o.text.contains("1 picture of older candidates removed"));
        assert!(!old.is_file());
        assert!(pose::picture(&run, "R01", &shas[1]).is_file());
        let c = pose::candidates(&run, "R01");
        assert!(c[0].pruned && !c[1].pruned && c[0].prompt == "Draw him.");
        let o = super::run(&cmd(true, 0), &paths).unwrap();
        assert!(o.text.contains("nothing to prune"), "{}", o.text);
        // No run of that theme: an error, and no folder made.
        let other = PoseCmd::Prune {
            game: "mosshop".into(),
            theme: "rooftop".into(),
            write: true,
            keep: 0,
        };
        assert!(super::run(&other, &paths).is_err());
    }

    /// GitHub issue 114: `show` prints an approved pose's recipe,
    /// `recipe-check` lists each approved pose with what its recipe lacks
    /// and exits 1 until all are complete, and `recipe-fill` lists without
    /// --write and fills with it.
    #[test]
    fn the_commands_show_check_and_fill_an_approved_poses_recipe() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let paths = Paths {
            store: home.join("store"),
            roms: home.join("roms"),
            home,
        };
        let run = pose::run_dir(&paths.home, "mosshop", "hilltop");
        let made = pose::Made {
            model: "seedream5.5",
            credits: 2,
            outline: Some(0.91),
            prompt: "Draw him.",
            refs: vec!["orig".into()],
        };
        let f = d.path().join("a.png");
        std::fs::write(&f, "the first try").unwrap();
        let orig = d.path().join("orig.png");
        std::fs::write(&orig, "the frame").unwrap();
        let sent = pose::Sent {
            settings: [("ratio".to_owned(), "auto_1k".to_owned())]
                .into_iter()
                .collect(),
            references: vec![pose::sent_ref(
                &run,
                "R01",
                "orig",
                &orig,
                &pose::sha_of("the frame"),
                None,
            )],
            call: "enhance:R01@aa11".into(),
            task: "task-1".into(),
            ..pose::Sent::default()
        };
        pose::add_candidate_sent(&run, "R01", &f, &made, Some(&sent)).unwrap();
        // R02 was approved before the recipe was kept.
        let g = d.path().join("b.png");
        std::fs::write(&g, "another try").unwrap();
        let old = pose::add_candidate(&run, "R02", &g, &made).unwrap();
        pose::approve(&run, "R02", None).unwrap();
        let mut r = pose::read(&run, "R02").unwrap();
        r.approved_recipe = None;
        pose::write(&run, &r).unwrap();
        std::fs::write(
            run.join("ledger.jsonl"),
            format!(
                "{}\n",
                json!({"event": "downloaded", "call": "enhance:R02", "key": "enhance:R02@bb22", "attempt": 0, "note": old.sha256})
            ),
        )
        .unwrap();
        let show = |cell: &str| PoseCmd::Show {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            cell: cell.into(),
            run: None,
        };
        // An open pose: no recipe, the prompt its next call sends.
        let o = super::run(&show("R01"), &paths).unwrap();
        assert!(
            o.text.contains("R01: not approved, 1 candidate"),
            "{}",
            o.text
        );
        assert!(!o.text.contains("RECIPE"), "{}", o.text);
        pose::approve(&run, "R01", None).unwrap();
        let o = super::run(&show("R01"), &paths).unwrap();
        assert!(
            o.text.contains("THE RECIPE OF ITS APPROVED PICTURE"),
            "{}",
            o.text
        );
        assert!(o.text.contains("model: seedream5.5"), "{}", o.text);
        assert!(o.text.contains("ratio auto_1k"), "{}", o.text);
        assert!(o.text.contains("@orig: "), "{}", o.text);
        assert!(o.text.contains("enhance:R01@aa11"), "{}", o.text);
        assert_eq!(o.json["approved_recipe"]["task"], "task-1");
        let o = super::run(&show("R02"), &paths).unwrap();
        assert!(o.text.contains("keeps no recipe"), "{}", o.text);
        assert!(super::run(&show("R09"), &paths).is_err());

        let check = PoseCmd::RecipeCheck {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            run: None,
        };
        let o = super::run(&check, &paths).unwrap();
        assert_eq!(o.exit, 1);
        assert!(o.text.contains("R02: unknown: every field"), "{}", o.text);
        assert!(
            o.text
                .contains("0 of 2 approved poses have a complete recipe"),
            "{}",
            o.text
        );
        let fill = |write: bool| PoseCmd::RecipeFill {
            game: "mosshop".into(),
            theme: "hilltop".into(),
            write,
        };
        let was = std::fs::read(pose::record_path(&run, "R02")).unwrap();
        let o = super::run(&fill(false), &paths).unwrap();
        assert!(o.text.contains("R02: filled recipe"), "{}", o.text);
        assert!(o.text.contains("nothing was written"), "{}", o.text);
        assert_eq!(std::fs::read(pose::record_path(&run, "R02")).unwrap(), was);
        let o = super::run(&fill(true), &paths).unwrap();
        assert!(o.text.contains("recipes written"), "{}", o.text);
        let a = pose::read(&run, "R02").unwrap().approved_recipe.unwrap();
        assert_eq!(a.call, "enhance:R02@bb22");
        assert_eq!(a.model, "seedream5.5");
        assert!(a.unknown().contains(&"references"));
        let o = super::run(&check, &paths).unwrap();
        assert_eq!(o.exit, 1);
        assert!(o.text.contains("R02: unknown: "), "{}", o.text);
        assert!(o.text.contains("references"), "{}", o.text);
        // The approved picture gone: named as no longer there.
        std::fs::remove_file(pose::picture(&run, "R02", &old.sha256)).unwrap();
        let o = super::run(&check, &paths).unwrap();
        assert!(o.text.contains("R02: no longer there: "), "{}", o.text);
        // No run of that theme: an error.
        let other = PoseCmd::RecipeCheck {
            game: "mosshop".into(),
            theme: "rooftop".into(),
            run: None,
        };
        assert!(super::run(&other, &paths).is_err());
    }
}
