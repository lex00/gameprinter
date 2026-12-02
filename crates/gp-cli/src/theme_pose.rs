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
fn prune_text(p: &pose::Prune) -> String {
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
}
