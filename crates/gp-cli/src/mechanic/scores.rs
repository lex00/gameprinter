//! The quest log with where the scoreboard stands on each row: a row with
//! a target (`level 1 sprites at least 330 of 336`) takes the board's
//! reading of it (crate::scoreboard, `$GP_HOME/work/scoreboard/GAME.json`),
//! the store a clip's measure is kept in today. The model gate's status
//! file (`$GP_HOME/work/refine/GAME/status.json`) the rows took a line of
//! scores from is gone with the gate (GitHub issues 195 and 276): a row
//! with no target has no score.
//!
//! Ported from game-printer's mechanic.rs (`scored_queue`).

use std::path::Path;

use serde_json::{Value, json};

use super::session::read_queue;

/// The quest log as shown: [`read_queue`] with each row's target and where
/// the scoreboard stands on it (`target_says`, `target_line`). Its `status`
/// stays the typed one, so the page shows what the log says (owner,
/// page-status-matches-log).
pub(crate) fn scored_queue(home: &Path, game: &str) -> Vec<Value> {
    let mut q = read_queue(&home.join("mechanics").join(game).join("queue.json"));
    // A row's target with where the scoreboard stands on it.
    if q.iter().any(|r| r["target"].is_string()) {
        let __t = std::time::Instant::now();
        let board =
            crate::roms_cmd::games_dir(None).and_then(|g| crate::scoreboard::board(home, &g, game));
        if std::env::var_os("GP_TIME_STEPS").is_some() {
            eprintln!("scored_queue: board {:?}", __t.elapsed());
        }
        for r in &mut q {
            if let Some(t) = r["target"].as_str().map(str::to_owned) {
                r["target_says"] = json!(crate::scoreboard::target_says(board.as_ref(), &t));
                if let Some(l) = crate::scoreboard::target_line(&t) {
                    r["target_line"] = json!(l);
                }
            }
        }
    }
    q
}

/// The row a corpus clip belongs to: MECHANIC of `GAME.MECHANIC.NNN`, as
/// the gate's status named it.
fn row_of(id: &str) -> &str {
    let rest = id.rsplit_once('.').map_or(id, |(r, _)| r);
    rest.split_once('.').map_or(rest, |(_, m)| m)
}

/// The clips gp serve's background scores short of the bars on the model
/// as it stands (not exact: every frame together), each as (its id, its
/// row): all of the game's, or one row's. A game is published only with
/// every clip exact (docs/packages.md), so these are what stands between
/// the game and a publish. Empty when the store keeps no score: nothing is
/// known, and nothing is said.
pub(crate) fn short_clips(
    paths: &gp_evidence::Paths,
    games: &Path,
    game: &str,
    row: Option<&str>,
) -> Vec<(String, String)> {
    crate::serve::background::kept_scores(paths, games, game)
        .into_iter()
        .filter(|(_, s)| s["exact"] != json!(true))
        .map(|(id, _)| {
            let r = row_of(&id).to_owned();
            (id, r)
        })
        .filter(|(_, r)| row.is_none_or(|m| r == m))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// #276: the old gate's status file, which nothing writes now, gives a
    /// row no score: the rows read as the log types them.
    #[test]
    fn the_quest_log_takes_no_scores_from_the_old_gates_status() {
        let d = tempfile::tempdir().unwrap();
        let g = d.path().join("mechanics/mosshop");
        fs::create_dir_all(g.join("walk/clips")).unwrap();
        fs::write(g.join("walk/clips/001.toml"), "start = 0\n").unwrap();
        let log = json!([{"mechanic": "walk", "status": "agent working", "note": "typed: 4 of 4"},
                         {"mechanic": "jump", "status": "next"}]);
        fs::write(g.join("queue.json"), log.to_string()).unwrap();
        let r = d.path().join("work/refine/mosshop");
        fs::create_dir_all(&r).unwrap();
        fs::write(
            r.join("status.json"),
            json!({"model": {"commit": "07701d77"},
                   "rows": [{"mechanic": "walk", "straight": {"together": 352, "of": 352, "pct": 100.0}}],
                   "clips": [{"id": "mosshop.walk.001", "mechanic": "walk", "clip": 1,
                              "straight": {"together": 352, "of": 352},
                              "bars": {"together": true, "longest_stretch": null}}]})
            .to_string(),
        )
        .unwrap();
        let q = scored_queue(d.path(), "mosshop");
        assert_eq!(q, log.as_array().unwrap().clone());
    }
}
