//! A quest-log row the person is still iterating on (`iterating` on the
//! row, from `gp mechanic queue GAME ROW --iterating WHY`; until the card
//! was built to the mock of 2026-12-01, from its DON'T LAND IT YET too): the
//! runner lands none of its worker's commits until the person presses LAND
//! IT on the row (serve/runner.rs, a step's landing). On 2026-11-23 the owner answered
//! "looks good" on a theme's rows worked by hand in a working copy, workers
//! cut patches from that copy piece by piece and put up landing cards, and a
//! YES began a landing of 25 to 30 minutes per piece: "pressing YES is not
//! obvious to me that it's doing anything other than confirming its what i
//! want for this dev round ... most of the time i want to iterate fast"
//! (docs/loop.md).

use std::path::Path;

use serde_json::Value;

/// The quest-log row step `step` is for (`row:GAME/ROW` of its worker
/// record's touches), or None.
pub(crate) fn step_row(home: &Path, step: &str) -> Option<(String, String)> {
    let ok = !step.is_empty() && step.chars().all(|c| c.is_ascii_alphanumeric());
    if !ok {
        return None;
    }
    let f = crate::steps::workers_dir(home).join(format!("{step}.json"));
    let w: Value = serde_json::from_slice(&std::fs::read(f).ok()?).ok()?;
    let (g, r) = w["step"]["touches"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .find_map(|t| t.strip_prefix("row:"))?
        .split_once('/')?;
    Some((g.to_owned(), r.to_owned()))
}

/// Game `game`'s quest log in `home`; empty when there's none. Each row's
/// format line (gp-row N, gp_theme::record_format; none is version 1) is
/// checked and taken out: a row this gp does not read refuses the log, by
/// name, as the quest log's own reader does (gp-cli's
/// mechanic::session::try_read_queue).
fn rows(home: &Path, game: &str) -> Result<Vec<Value>, String> {
    if !crate::asks::game_ok(game) {
        return Ok(Vec::new());
    }
    let f = home.join("mechanics").join(game).join("queue.json");
    let mut rows: Vec<Value> = std::fs::read(&f)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    for r in &mut rows {
        let row = r["mechanic"].as_str().unwrap_or_default().to_owned();
        gp_theme::record_format::take(gp_theme::record_format::Kind::Row, r)
            .map_err(|e| format!("{} row {row}: {e}", f.display()))?;
    }
    Ok(rows)
}

/// Whether file `file` (a path from the top of the games checkout) is under
/// `under`, a folder of the games checkout (rooftop/themes/night-shift) or of
/// the game's own folder (themes/night-shift).
fn is_under(file: &str, under: &str, game: &str) -> bool {
    let under = under.trim().trim_matches('/');
    if under.is_empty() {
        return false;
    }
    let inside = |f: &str| f == under || f.starts_with(&format!("{under}/"));
    inside(file) || inside(&format!("{game}/{file}"))
}

/// Why the commits of step `step`'s worker, changing `files` (paths from
/// the top of the games checkout), don't land yet, or None: the step's row
/// is marked iterating, or a file is under a folder an iterating row of
/// `game` names as its working copy (`iterating_on`).
pub fn holds(home: &Path, game: &str, step: Option<&str>, files: &[String]) -> Option<String> {
    // A quest log this gp can't read holds the landing: one of its rows
    // may be iterating.
    let refused = |e: String| {
        format!(
            "the quest log can't be read ({e}), so whether a row is iterating isn't known: nothing lands until a gp that reads it runs"
        )
    };
    let what = |g: &str, r: &Value| {
        let row = r["mechanic"].as_str().unwrap_or("?");
        let why = r["iterating"]
            .as_str()
            .unwrap_or("")
            .trim()
            .trim_end_matches('.');
        let why = if why.is_empty() {
            String::new()
        } else {
            format!(" ({why})")
        };
        format!(
            "row {g}/{row} is marked iterating{why}. The person is still trying it, and nothing of it lands until they press LAND IT on the row (it then goes to next, to land as one commit). Leave the work where it is, say on the row what is ready (gp mechanic say), and park it: gp mechanic queue {g} {row} --status \"in line\" --parked \"iterating, waits for the person's LAND IT\" --blocker iterating"
        )
    };
    if let Some((g, r)) = step.and_then(|s| step_row(home, s)) {
        let of_step = match rows(home, &g) {
            Ok(rows) => rows,
            Err(e) => return Some(refused(e)),
        };
        if let Some(row) = of_step
            .into_iter()
            .find(|x| x["mechanic"].as_str() == Some(&r))
            && row["iterating"].is_string()
        {
            return Some(what(&g, &row));
        }
    }
    let rows = match rows(home, game) {
        Ok(rows) => rows,
        Err(e) => return Some(refused(e)),
    };
    rows.into_iter().find_map(|row| {
        let on = row["iterating_on"].as_array()?;
        row["iterating"].as_str()?;
        let hit = files.iter().find(|f| {
            on.iter()
                .filter_map(Value::as_str)
                .any(|p| is_under(f, p, game))
        })?;
        Some(format!(
            "{}; its commits change {hit}, in the working copy that row names",
            what(game, &row)
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn home_with(rows: Value) -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        let h = t.path();
        let w = crate::steps::workers_dir(h);
        std::fs::create_dir_all(&w).unwrap();
        std::fs::write(
            w.join("s000000000001.json"),
            json!({"step": {"id": "s000000000001", "touches": ["row:rooftop/tip-money"]}})
                .to_string(),
        )
        .unwrap();
        let q = h.join("mechanics").join("rooftop");
        std::fs::create_dir_all(&q).unwrap();
        std::fs::write(q.join("queue.json"), rows.to_string()).unwrap();
        t
    }

    /// The owner's test: a row marked iterating has none of its worker's
    /// commits landed after a "looks good"; unmarked, they land.
    #[test]
    fn a_row_marked_iterating_lands_nothing() {
        let t = home_with(json!([{"mechanic": "tip-money", "status": "next",
            "iterating": "you said DON'T LAND IT YET on its card"}]));
        let h = t.path();
        let files = ["rooftop/model.toml".to_owned()];
        let why = holds(h, "rooftop", Some("s000000000001"), &files).expect("held");
        assert!(
            why.contains("rooftop/tip-money is marked iterating"),
            "{why}"
        );
        assert!(why.contains("LAND IT"), "{why}");
        // Another step's row: it lands.
        assert!(holds(h, "rooftop", Some("s000000000002"), &files).is_none());
        // A row with its format line reads as before.
        let t = home_with(json!([{"format": "gp-row 1", "mechanic": "tip-money",
            "status": "next", "iterating": "trying it"}]));
        assert!(holds(t.path(), "rooftop", Some("s000000000001"), &files).is_some());
        let t =
            home_with(json!([{"format": "gp-row 1", "mechanic": "tip-money", "status": "next"}]));
        assert!(holds(t.path(), "rooftop", Some("s000000000001"), &files).is_none());
        // A row a newer gp wrote is refused by name, and holds the landing
        // (#276): it is never read as a row that isn't iterating.
        let t =
            home_with(json!([{"format": "gp-row 2", "mechanic": "tip-money", "status": "next"}]));
        for step in [Some("s000000000001"), None] {
            let why = holds(t.path(), "rooftop", step, &files).expect("held");
            assert!(why.contains("\"gp-row 2\""), "{why}");
            assert!(why.contains("nothing lands"), "{why}");
        }
        // The mark taken off (LAND IT): it lands.
        let t = home_with(json!([{"mechanic": "tip-money", "status": "next"}]));
        assert!(holds(t.path(), "rooftop", Some("s000000000001"), &files).is_none());
    }

    /// Commits of any row that change the working copy an iterating row
    /// names are held too: the pieces of a theme aren't cut from it one by
    /// one.
    #[test]
    fn commits_to_an_iterating_rows_working_copy_are_held() {
        let t = home_with(json!([
            {"mechanic": "tip-money", "status": "next"},
            {"mechanic": "night-shift-theme", "status": "in line",
             "iterating": "the owner works it by hand", "iterating_on": ["rooftop/themes/night-shift"]},
        ]));
        let h = t.path();
        let files = ["rooftop/themes/night-shift/theme/look.txt".to_owned()];
        let why = holds(h, "rooftop", Some("s000000000001"), &files).expect("held");
        assert!(why.contains("rooftop/night-shift-theme"), "{why}");
        assert!(
            why.contains("rooftop/themes/night-shift/theme/look.txt"),
            "{why}"
        );
        let files = ["rooftop/model.toml".to_owned()];
        assert!(holds(h, "rooftop", Some("s000000000001"), &files).is_none());
        assert!(is_under(
            "themes/night-shift/a.png",
            "rooftop/themes/night-shift",
            "rooftop"
        ));
        assert!(!is_under(
            "rooftop/themes/night-shift-2/a.png",
            "rooftop/themes/night-shift",
            "rooftop"
        ));
    }
}
