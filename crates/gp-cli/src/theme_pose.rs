//! `gp theme pose`: a pose's own settings in a theme's run folder
//! (docs/theme-kit.md, "A pose's figure box"; GitHub issue 109;
//! gp_mcp::pose).
//!
//! - `figure-box` says where a pose's figure is in its original, leaving
//!   out what the game draws itself, or clears it. It writes the pose's
//!   record (`poses/CELL.toml`) and makes no call.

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
}

pub fn run(cmd: &PoseCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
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
}
