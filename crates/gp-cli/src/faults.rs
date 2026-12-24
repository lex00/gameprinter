//! Faults of gp's own commands that workers are told of (GitHub issue 386).
//!
//! A command found at fault on a game is a row of the tools like any other
//! (`gp mechanic propose GAME ROW --fault COMMAND --instead WORDS`), with
//! the command, the game and what to use instead kept on it as `fault`.
//! While the row is open the brief of each worker on that game says so
//! ([`brief_lines`]); the row done, the next brief doesn't.

use std::path::Path;

use serde_json::{Value, json};

use crate::mechanic::propose::Proposal;
use crate::mechanic::session::{queue_file, read_queue};
use gp_evidence::Paths;

/// The proposal's faulty command, without the `gp` before it.
pub(crate) fn command<'a>(p: &Proposal<'a>) -> Option<&'a str> {
    let c = p.fault?.trim();
    Some(c.strip_prefix("gp ").unwrap_or(c).trim()).filter(|c| !c.is_empty())
}

/// Keeps the fault on row `r`: a second report on another game adds the
/// game, and new words for what to use replace the old.
pub(crate) fn note(r: &mut Value, game: &str, command: &str, instead: Option<&str>) {
    let mut games = r["fault"]["games"].as_array().cloned().unwrap_or_default();
    if !games.contains(&json!(game)) {
        games.push(json!(game));
    }
    let instead = instead
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map_or_else(|| r["fault"]["instead"].clone(), |s| json!(s));
    r["fault"] = json!({"command": command, "games": games, "instead": instead});
}

fn paths(home: &Path) -> Paths {
    Paths {
        home: home.to_owned(),
        store: home.join("store"),
        roms: home.join("roms"),
    }
}

/// A line for a worker on `game` for each command with a fault reported on
/// it and not fixed yet: the rows of the tools log, and of the game's own
/// until they move there (crate::trouble::move_out).
pub(crate) fn brief_lines(home: &Path, game: &str) -> Vec<String> {
    let paths = &paths(home);
    let mut said = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for log in [crate::trouble::TOOLS_LOG, game] {
        let Ok(f) = queue_file(paths, log) else {
            continue;
        };
        for r in read_queue(&f) {
            let (Some(row), Some(c)) = (r["mechanic"].as_str(), r["fault"]["command"].as_str())
            else {
                continue;
            };
            let here = r["fault"]["games"]
                .as_array()
                .is_some_and(|g| g.contains(&json!(game)));
            if !here || r["status"] == json!("done") || !said.insert(row.to_owned()) {
                continue;
            }
            out.push(format!(
                "Don't run gp {c} on {game}: it has a fault that isn't fixed yet (row {row}). {}",
                match r["fault"]["instead"].as_str() {
                    Some(i) => format!("Use this instead: {i}"),
                    None => "No one has said what to use instead: do without it, and say in your report what you couldn't check.".into(),
                }
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mechanic::propose::propose;
    use crate::mechanic::session::update_queue;

    /// A fault reported once is told to the later workers on that game, with
    /// what to use, from the game's log and the tools log alike, and no
    /// longer once its row is done.
    #[test]
    fn a_reported_fault_is_told_until_it_is_fixed() {
        let t = tempfile::tempdir().unwrap();
        let paths = paths(t.path());
        let p = Proposal {
            game: "my_hop",
            row: "look-play-hangs",
            what: "it never ends",
            from: "gp_run theme look play",
            fault: Some("gp theme look play"),
            instead: Some("gp theme look check"),
            ..Default::default()
        };
        let v = propose(&paths, None, &p).unwrap();
        assert_eq!(v["repo"], "tools");
        let f = queue_file(&paths, "my_hop").unwrap();
        let r = &read_queue(&f)[0];
        assert_eq!(
            r["measure_needed"],
            "gp theme look play on my_hop ends as it should"
        );
        let told = |g: &str| brief_lines(t.path(), g);
        let line = told("my_hop").join("\n");
        assert!(
            line.starts_with("Don't run gp theme look play on my_hop:")
                && line.ends_with("Use this instead: gp theme look check"),
            "{line}"
        );
        assert!(told("rooftop").is_empty());
        // Moved to the tools log, it is told still, once.
        crate::trouble::move_out(&paths, "my_hop", true, &|_, _| None).unwrap();
        assert!(read_queue(&f).is_empty());
        assert_eq!(told("my_hop").len(), 1);
        update_queue(&crate::trouble::tools_log_file(&paths).unwrap(), |q| {
            q[0]["status"] = json!("done");
            Ok(())
        })
        .unwrap();
        assert!(told("my_hop").is_empty());
    }
}
