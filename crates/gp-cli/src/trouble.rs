//! The loop's own trouble becomes quest-log rows with no one noticing
//! first (the owner, 2026-11-20: "this whole thing should be a self
//! improvement loop"). Four kinds:
//!
//! - page: an error the screen page shows the person (a clip that won't set
//!   up, a refused answer, a model that won't start), posted by the page to
//!   `POST /api/trouble` as it shows it.
//! - health: a PROBLEM `gp loop health` prints in two checks a minute or
//!   more apart (a card that failed, a row marked working with no worker, a
//!   server on an old build). gp serve's runner runs the check every few
//!   minutes, so a problem files itself even when no one runs it. Only the
//!   published gp's check files (health_files).
//! - hand: a fix made by hand while the runner goes: gp serve started again
//!   after the one before it stopped, a row's status set from outside a
//!   step.
//! - worker: a step whose workers failed `fail_tries` tries (loop.toml),
//!   filed by gp serve's runner with the tries' endings
//!   (serve/runner_limits.rs).
//!
//! Each cause is one row of the tools log ([`TOOLS_LOG`], GitHub issue
//! 197: a game's quest log holds only rows about the game), named
//! `trouble-WORDS-HASH` from its message
//! with the numbers and ids taken out, so the same trouble again adds to its
//! count (`trouble.count`, `trouble.last_ms`) and leaves the note as it is
//! (the note is in the row's step key: crate::steps). A row the trouble
//! comes back to after it was done goes back to next; one put out of scope
//! stays so, and so does one whose trouble names a failed card it has had
//! already (that line prints for an hour, fixed or not), and so does a
//! GitHub check's row whose failure names only commits it has had (that
//! run stays the newest until a newer push's run ends). A row parked in
//! line goes back to next when the commits its
//! trouble names change (a newer push failing the same way), and a health
//! row whose problem two checks a minute apart no longer print is set done.
//! Trouble whose words name a trouble row is no new row: it counts on the
//! row it names (issue 176). Rows of gp's own work filed in a game's quest
//! log before the tools log, or by a command that files there still, move
//! into it ([`move_out`]); trouble of the cause of such an old row moves it
//! as it counts.
//! docs/loop.md, "The loop files its own trouble".

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Mutex;

use anyhow::Result;
use gp_evidence::Paths;
use serde_json::{Value, json};

use crate::mechanic::propose::{MARK, slug};
#[cfg(test)]
use crate::mechanic::session::write_queue;
use crate::mechanic::session::{queue_file, read_queue, update_queue};

/// Where a trouble was seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Page,
    Health,
    Hand,
    /// A step whose workers failed too many tries (serve/runner_limits.rs).
    Worker,
}

impl Kind {
    fn word(self) -> &'static str {
        match self {
            Kind::Page => "page",
            Kind::Health => "health",
            Kind::Hand => "hand",
            Kind::Worker => "worker",
        }
    }
}

/// One trouble, as it is filed.
pub(crate) struct Trouble<'a> {
    pub game: &'a str,
    pub kind: Kind,
    /// The message, as the person or the check saw it.
    pub what: &'a str,
    /// Where it came from.
    pub from: &'a str,
}

/// One writer at a time in this process: the page's threads and the
/// runner's file into the same quest log.
static WRITING: Mutex<()> = Mutex::new(());

/// A message as its cause: lower case, its words of letters and digits,
/// each word with a digit in it (a number, a pid, a card or step id) one
/// `#`, and a run of those one `#` (a clip id, rooftop.l15.001). Two
/// messages that differ only there are the same trouble.
pub(crate) fn key(what: &str) -> String {
    key_named(what, &[])
}

/// The key, with each row name of `names` in it one `#` too: "Couldn't
/// set up the clip for double-drink-end" and the same for
/// theme-drink-bartender are one cause (docs/loop.md, "The loop files its
/// own trouble"). A name of one word (jump, drink) is left in, as it could
/// be any word of the message.
fn key_named(what: &str, names: &[Vec<String>]) -> String {
    let words: Vec<String> = what
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| {
            if w.bytes().any(|b| b.is_ascii_digit()) {
                "#".to_owned()
            } else {
                w.to_owned()
            }
        })
        .collect();
    crate::next::cut(&unnamed(words, names).join(" "), 240)
}

/// The words with each run that is one of the names made `#`, longest name
/// first, and a run of `#` one `#`.
fn unnamed(mut words: Vec<String>, names: &[Vec<String>]) -> Vec<String> {
    let mut names: Vec<&Vec<String>> = names.iter().filter(|n| n.len() > 1).collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.len()));
    for n in names {
        let mut i = 0;
        while i + n.len() <= words.len() {
            if words[i..i + n.len()] == n[..] {
                words.splice(i..i + n.len(), ["#".to_owned()]);
            }
            i += 1;
        }
    }
    words.dedup_by(|a, b| a == "#" && b == "#");
    words
}

/// The words of the game's row names, for key_named: the quest log's and
/// its archive's, not the trouble rows' own.
fn row_names(q: &[Value], archived: &[Value]) -> Vec<Vec<String>> {
    q.iter()
        .chain(archived)
        .filter(|r| !r["trouble"].is_object())
        .filter_map(|r| r["mechanic"].as_str())
        .map(|m| {
            m.to_lowercase()
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|w| !w.is_empty())
                .map(|w| {
                    if w.bytes().any(|b| b.is_ascii_digit()) {
                        "#".to_owned()
                    } else {
                        w.to_owned()
                    }
                })
                .collect()
        })
        .collect()
}

/// Whether a trouble row is of the cause `k`: its key is, or is once the
/// row names in it are `#` (a row filed before names were taken out).
fn of_cause(r: &Value, k: &str, names: &[Vec<String>]) -> bool {
    let Some(had) = r["trouble"]["key"].as_str() else {
        return false;
    };
    had == k || unnamed(had.split(' ').map(str::to_owned).collect(), names).join(" ") == k
}

/// The row a cause files into: `trouble-` and its first words, and six
/// hex digits of its key so two causes that start alike stay apart.
pub(crate) fn row_name(key: &str) -> String {
    let h = blake3::hash(key.as_bytes()).to_hex();
    let words = slug(&key.replace('#', " "), 40);
    if words.is_empty() {
        format!("trouble-{}", &h[..6])
    } else {
        format!("trouble-{words}-{}", &h[..6])
    }
}

/// The commits a message names, in order and each once: a word of 7 to 40
/// hex digits with a digit and a letter in it (aa015082, 8f3989f0ac37), so
/// a run id or a count isn't one. A trouble row keeps them (`commits`), and
/// a parked row goes back to next when they change.
pub(crate) fn commits(what: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in what.split(|c: char| !c.is_ascii_alphanumeric()) {
        let w = w.to_lowercase();
        if (7..=40).contains(&w.len())
            && w.bytes().all(|b| b.is_ascii_hexdigit())
            && w.bytes().any(|b| b.is_ascii_digit())
            && w.bytes().any(|b| b.is_ascii_alphabetic())
            && !out.contains(&w)
        {
            out.push(w);
        }
    }
    out
}

/// The name the tools log goes by where a game's name goes: its rows are
/// in `$GP_HOME/mechanics/tools/queue.json` and its archive beside them,
/// and the gp mechanic commands take it as GAME (`gp mechanic show tools
/// ROW`). It holds the rows about gp itself, the loop's own trouble among
/// them, so a game's quest log holds only rows about the game (GitHub
/// issue 197). No game may be named so.
pub(crate) const TOOLS_LOG: &str = "tools";

/// The tools log's file.
pub(crate) fn tools_log_file(paths: &Paths) -> Result<std::path::PathBuf> {
    queue_file(paths, TOOLS_LOG)
}

/// The open row named `row` in log `log`'s rows `q` (any status but
/// done), as `LOG/ROW (STATUS)`.
fn open_named(log: &str, q: &[Value], row: &str) -> Option<String> {
    q.iter()
        .find(|r| r["mechanic"] == json!(row) && r["status"] != json!("done"))
        .map(|r| {
            format!(
                "{log}/{row} ({})",
                r["status"].as_str().unwrap_or("no status")
            )
        })
}

/// The check before a new row is filed (GitHub issue 215's follow-up, in
/// 276): a row by its name open in one of `logs` (a game's quest log or
/// the tools log) refuses it, naming the open row, so two writers don't
/// file one piece of work twice. `gp mechanic propose` and the trouble
/// filer go through it. Reads the logs as they are on disk.
/// A log this gp can't read (one a newer gp wrote) refuses it too, with
/// why: read as empty, it would let the row through unchecked.
pub(crate) fn no_open_row(paths: &Paths, logs: &[&str], row: &str) -> Result<()> {
    for log in logs {
        let Ok(f) = queue_file(paths, log) else {
            continue;
        };
        let q = crate::mechanic::session::try_read_queue(&f).map_err(|e| {
            anyhow::anyhow!(
                "{row} can't be checked against {log}'s open rows, so it isn't filed: {e:#}"
            )
        })?;
        if let Some(open) = open_named(log, &q, row) {
            anyhow::bail!(
                "a row named {row} is open already: {open}. Add to that row (gp mechanic show {log} {row}) or file this under another name"
            );
        }
    }
    Ok(())
}

/// Refuses [`TOOLS_LOG`] as a new game's name: the gp mechanic commands
/// would take the game's rows for the tools log's.
pub(crate) fn refuse_tools_name(name: &str) -> Result<()> {
    if name == TOOLS_LOG {
        anyhow::bail!(
            "{TOOLS_LOG} is the name of gp's tools log (the rows about gp itself, in $GP_HOME/mechanics/{TOOLS_LOG}), so no game may be named so: pick another name"
        );
    }
    Ok(())
}

/// The loop's own trouble rows not done yet, from the tools log, each
/// `{mechanic, status}`: the screen page counts them (GitHub issue 276).
pub(crate) fn open_rows(paths: &Paths) -> Vec<Value> {
    let Ok(f) = tools_log_file(paths) else {
        return Vec::new();
    };
    read_queue(&f)
        .into_iter()
        .filter(|r| r["trouble"].is_object() && r["status"] != json!("done"))
        .map(|r| json!({"mechanic": r["mechanic"], "status": r["status"]}))
        .collect()
}

/// Whether row `r` is about gp itself and not the game: a row of the
/// tools (`repo` tools) or of the loop's own trouble. Such a row belongs
/// in the tools log.
pub(crate) fn is_tools_row(r: &Value) -> bool {
    r["repo"] == json!("tools") || r["trouble"].is_object()
}

/// Files the trouble in the tools log: a new row, or one more on its
/// cause's row. An old row of the cause still in the game's quest log, or
/// in its archive, moves into the tools log as it counts. Says the row,
/// whether it was added, its count, whether it came back and whether it
/// moved (a parked row whose commits changed, set next).
pub(crate) fn file(paths: &Paths, t: &Trouble, now: u64) -> Result<Value> {
    let what = crate::next::cut(t.what, 400);
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let f = tools_log_file(paths)?;
    update_queue(&f, |q| file_rows(paths, t, &what, now, q))
}

/// The game's own rows of `game` as read beside the tools log: its quest
/// log and archive, or none for the tools log itself.
fn game_rows(paths: &Paths, game: &str) -> (Vec<Value>, Vec<Value>) {
    if game == TOOLS_LOG {
        return (Vec::new(), Vec::new());
    }
    let q = queue_file(paths, game)
        .map(|f| crate::mechanic::session::read_queue(&f))
        .unwrap_or_default();
    (q, crate::mechanic::archive::read_archive(&paths.home, game))
}

/// Takes the first row of game `game`'s quest log that `pick` chooses out
/// of it, for the tools log; None when it has none (or `game` is the tools
/// log). A row of the game that waits on it then waits on it in the tools
/// log.
fn take_from_game(
    paths: &Paths,
    game: &str,
    pick: impl Fn(&Value) -> bool,
) -> Result<Option<Value>> {
    if game == TOOLS_LOG || !crate::mechanic::name_ok(game) {
        return Ok(None);
    }
    let f = queue_file(paths, game)?;
    if !f.is_file() {
        return Ok(None);
    }
    update_queue(&f, |gq| {
        let Some(i) = gq.iter().position(&pick) else {
            return Ok(None);
        };
        let r = gq.remove(i);
        if let Some(name) = r["mechanic"].as_str() {
            point_waits(game, gq, &[name.to_owned()]);
        }
        Ok(Some(r))
    })
}

/// The rows of game `game`'s quest log `q` that wait on one of `moved`
/// (ROW or GAME/ROW), set to wait on it in the tools log.
fn point_waits(game: &str, q: &mut [Value], moved: &[String]) {
    for r in q.iter_mut() {
        let Some(w) = r["waits_on"].as_str() else {
            continue;
        };
        let row = match w.split_once('/') {
            Some((g, row)) if g == game => row,
            Some(_) => continue,
            None => w,
        };
        if moved.iter().any(|m| m == row) {
            r["waits_on"] = json!(format!("{TOOLS_LOG}/{row}"));
        }
    }
}

/// One row [`move_out`] looked at in a game's quest log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Moved {
    pub game: String,
    pub row: String,
    /// Why it stays in the game's quest log, or None when it moves.
    pub kept: Option<String>,
}

/// Moves the rows of gp's own work ([`is_tools_row`]) of game `game`'s
/// quest log into the tools log, each with the game it came from
/// (`game`), and the game's rows that wait on one to wait on it there.
/// A row `busy` names (a worker on it, its card in play: its step and
/// card name it in the game's log) stays until the next pass, and so does
/// one whose name the tools log has already (a trouble row of the same
/// cause counts on that row and goes). With `write` false nothing
/// changes: it says what would move. The tools log is locked first, then
/// the game's, as [`file`] does.
pub(crate) fn move_out(
    paths: &Paths,
    game: &str,
    write: bool,
    busy: &dyn Fn(&str, &Value) -> Option<String>,
) -> Result<Vec<Moved>> {
    if game == TOOLS_LOG || !crate::mechanic::name_ok(game) {
        return Ok(Vec::new());
    }
    let gf = queue_file(paths, game)?;
    if !gf.is_file() {
        return Ok(Vec::new());
    }
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let tf = tools_log_file(paths)?;
    let plan = |tq: &[Value], gq: &[Value]| -> Vec<Moved> {
        gq.iter()
            .filter(|r| is_tools_row(r))
            .filter_map(|r| {
                let row = r["mechanic"].as_str()?.to_owned();
                let same = tq.iter().find(|t| t["mechanic"] == json!(row));
                let kept = busy(&row, r).or_else(|| match same {
                    Some(t) if !(r["trouble"].is_object() && t["trouble"].is_object()) => {
                        Some(format!("the tools log has a row named {row} already"))
                    }
                    _ => None,
                });
                Some(Moved {
                    game: game.to_owned(),
                    row,
                    kept,
                })
            })
            .collect()
    };
    if !write {
        let tq = crate::mechanic::session::read_queue(&tf);
        let gq = crate::mechanic::session::read_queue(&gf);
        return Ok(plan(&tq, &gq));
    }
    update_queue(&tf, |tq| {
        update_queue(&gf, |gq| {
            let said = plan(tq, gq);
            let going: Vec<String> = said
                .iter()
                .filter(|m| m.kept.is_none())
                .map(|m| m.row.clone())
                .collect();
            if going.is_empty() {
                return Ok(said);
            }
            let mut stay = Vec::new();
            for mut r in std::mem::take(gq) {
                let name = r["mechanic"].as_str().unwrap_or("").to_owned();
                if !(is_tools_row(&r) && going.contains(&name)) {
                    stay.push(r);
                    continue;
                }
                if r["game"].is_null() {
                    r["game"] = json!(game);
                }
                r["repo"] = json!("tools");
                match tq.iter_mut().find(|t| t["mechanic"] == json!(name)) {
                    // The same trouble filed under two games: one row, its
                    // counts added.
                    Some(t) => {
                        let count = t["trouble"]["count"].as_u64().unwrap_or(1)
                            + r["trouble"]["count"].as_u64().unwrap_or(1);
                        t["trouble"]["count"] = json!(count);
                        let last = t["trouble"]["last_ms"]
                            .as_u64()
                            .unwrap_or(0)
                            .max(r["trouble"]["last_ms"].as_u64().unwrap_or(0));
                        t["trouble"]["last_ms"] = json!(last);
                        if t["status"] == json!("done") && r["status"] != json!("done") {
                            t["status"] = r["status"].clone();
                        }
                    }
                    None => tq.push(r),
                }
            }
            point_waits(game, &mut stay, &going);
            *gq = stay;
            Ok(said)
        })
    })
}

/// [`file`]'s change to the tools log's rows `q`, under its lock.
fn file_rows(
    paths: &Paths,
    t: &Trouble,
    what: &str,
    now: u64,
    q: &mut Vec<Value>,
) -> Result<Value> {
    let tools_archive = crate::mechanic::archive::read_archive(&paths.home, TOOLS_LOG);
    let (game_q, game_archive) = game_rows(paths, t.game);
    let mut names = row_names(q, &tools_archive);
    names.extend(row_names(&game_q, &game_archive));
    // Trouble about a trouble row is no new row: it counts on the row it
    // names, whose own fix it waits on (issue 176: four rows of one cause
    // parked, one waiting on another, and the loop stuck for two weeks).
    let known: Vec<&Value> = q
        .iter()
        .chain(&tools_archive)
        .chain(&game_q)
        .chain(&game_archive)
        .collect();
    if let Some(about) = about_trouble(what, &known) {
        let mut v = json!({"row": about, "added": false, "count": 0, "came_back": false, "about_trouble": true});
        if let Some(r) = q.iter_mut().find(|r| r["mechanic"] == json!(about)) {
            let count = r["trouble"]["count"].as_u64().unwrap_or(1) + 1;
            r["trouble"]["count"] = json!(count);
            r["trouble"]["last_ms"] = json!(now);
            v["count"] = json!(count);
        }
        v["moved"] = json!(false);
        return Ok(v);
    }
    let k = key_named(what, &names);
    let at = commits(what);
    let card = failed_card(what);
    // Trouble that comes back to an archived row brings the row back; an
    // old row of the cause in the game's quest log or its archive (filed
    // there before the tools log) moves into the tools log.
    if !q.iter().any(|r| of_cause(r, &k, &names)) {
        let pick = |r: &Value| of_cause(r, &k, &names);
        let found = match crate::mechanic::archive::bring_back(&paths.home, TOOLS_LOG, pick)? {
            Some(r) => Some(r),
            None => match take_from_game(paths, t.game, pick)? {
                Some(r) => Some(r),
                None if t.game != TOOLS_LOG => {
                    crate::mechanic::archive::bring_back(&paths.home, t.game, pick)?
                }
                None => None,
            },
        };
        if let Some(mut r) = found {
            if r["game"].is_null() && t.game != TOOLS_LOG {
                r["game"] = json!(t.game);
            }
            r["repo"] = json!("tools");
            q.push(r);
        }
    }
    if let Some(r) = q.iter_mut().find(|r| of_cause(r, &k, &names)) {
        let count = r["trouble"]["count"].as_u64().unwrap_or(1) + 1;
        r["trouble"]["count"] = json!(count);
        r["trouble"]["last_ms"] = json!(now);
        let done = r["status"] == json!("done") && r["scope"] != json!("out");
        // A card's failure the row has had already is still printed for its
        // hour, fixed or not, and so is an older card's that failed the same
        // way: only a newer card's failure brings a done row back.
        let old = card.as_ref().is_some_and(|c| !newer_card(r, c));
        if let Some(c) = &card {
            add_card(r, c);
        }
        let back = done && !old && !same_run(r, &k, &at);
        if back {
            r["status"] = json!("next");
            r["trouble"]["came_back"] = json!(now);
        }
        let moved = !back && moved_on(r, &at, now);
        if !at.is_empty() {
            r["trouble"]["commits"] = json!(at);
        }
        if !r["measure_needed"]
            .as_str()
            .is_some_and(|m| !m.trim().is_empty())
        {
            r["measure_needed"] = json!(measure_words(t.kind));
        }
        let row = r["mechanic"].clone();
        let mut v = json!({"row": row, "added": false, "count": count, "came_back": back});
        v["moved"] = json!(moved);
        return Ok(v);
    }
    let row = row_name(&k);
    // A row by the name open but not of this cause (filed by hand, say):
    // no second row of one name (no_open_row).
    if let Some(open) = open_named(TOOLS_LOG, q, &row) {
        anyhow::bail!(
            "a row named {row} is open already: {open}. Add to that row (gp mechanic show {TOOLS_LOG} {row}) or file this under another name"
        );
    }
    if t.game != TOOLS_LOG {
        no_open_row(paths, &[t.game], &row)?;
    }
    let mut r = json!({
        "mechanic": row,
        "status": "next",
        "repo": "tools",
        "by": "loop",
        "from": t.from.trim(),
        "note": format!("{MARK} {} (from {})", what.trim(), t.from.trim()),
        "measure_needed": measure_words(t.kind),
        "trouble": {
            "key": k,
            "kind": t.kind.word(),
            "count": 1,
            "first_ms": now,
            "last_ms": now,
            "commits": at,
        },
    });
    if t.game != TOOLS_LOG {
        r["game"] = json!(t.game);
    }
    if let Some(c) = &card {
        add_card(&mut r, c);
    }
    q.push(r);
    Ok(json!({"row": row, "added": true, "count": 1, "came_back": false}))
}

/// The trouble row a trouble's message `what` is about: a word of it that
/// is the name of a row of the loop's own trouble among `rows` (the tools
/// log's, its archive's, and the game's still kept there), alone or as
/// `GAME/ROW`. None when it names none.
fn about_trouble(what: &str, rows: &[&Value]) -> Option<String> {
    let named: Vec<&str> = what
        .split(|c: char| c.is_whitespace() || matches!(c, '/' | ',' | ';' | ':' | '(' | ')'))
        .map(|w| w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-'))
        .filter(|w| w.starts_with("trouble-"))
        .collect();
    if named.is_empty() {
        return None;
    }
    let rows: Vec<&str> = rows
        .iter()
        .filter(|r| r["trouble"].is_object())
        .filter_map(|r| r["mechanic"].as_str())
        .collect();
    named
        .into_iter()
        .find(|w| rows.contains(w))
        .map(str::to_owned)
}

/// Whether trouble of cause `k` naming commits `at` is a GitHub check's
/// failure the row has had already: its key is a GitHub check's
/// (crate::github_checks) and each commit it names is one the row kept.
/// GitHub's failed run on a commit stays the newest finished one until a
/// run on a newer push ends, so health prints it again after the fix has
/// landed; only a newer commit's failure brings a done row back (row
/// trouble-done-github-row-reopened-on-the-same-commit). A row that kept
/// no commits comes back as before.
fn same_run(r: &Value, k: &str, at: &[String]) -> bool {
    let had: Vec<&str> = r["trouble"]["commits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    k.starts_with("github s ") && !at.is_empty() && at.iter().all(|c| had.contains(&c.as_str()))
}

/// How many of the cards a row's trouble named it keeps (`trouble.cards`),
/// newest last.
const CARDS_KEPT: usize = 20;

/// The card a "Card ID failed in the last hour: ..." line of gp loop
/// health names (crate::loop_cmd's failed_card_problem). The key leaves the
/// id out, so this is how a row tells the failure it has had from a newer
/// one (row trouble-done-card-failure-row-reopened-by-its-last-hour-line: a
/// row set done once its card's fix landed went back to next while the
/// line still printed, and took a worker run for nothing).
fn failed_card(what: &str) -> Option<String> {
    let id = what
        .trim_start()
        .strip_prefix("Card ")?
        .split_once(" failed in the last hour")?
        .0
        .trim();
    (!id.is_empty() && !id.contains(char::is_whitespace)).then(|| id.to_owned())
}

/// Whether the row's trouble has named card `id` before.
fn had_card(r: &Value, id: &str) -> bool {
    r["trouble"]["cards"]
        .as_array()
        .is_some_and(|a| a.iter().any(|c| c == id))
}

/// When card `id` was made, in ms: a card's id is its made-at ms, `-` and
/// eight hex digits of its key (gp_mcp::asks::make).
fn card_made_ms(id: &str) -> Option<u64> {
    id.split_once('-')?.0.parse().ok()
}

/// Whether card `id` is newer than every card the row's trouble named: not
/// one of them, and made after the newest of them. An older card failing
/// the same way is not, for its line prints for its hour as the newer one's
/// does (row trouble-done-row-reopened-by-an-older-cards-last-hour-line: a
/// done row that kept a card came back for the line of a card made before
/// it). With no made-at time to go by, any card it hasn't had is newer.
fn newer_card(r: &Value, id: &str) -> bool {
    if had_card(r, id) {
        return false;
    }
    let newest = r["trouble"]["cards"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| c.as_str().and_then(card_made_ms))
        .max();
    match (card_made_ms(id), newest) {
        (Some(made), Some(newest)) => made > newest,
        _ => true,
    }
}

/// Card `id` added to the row's `trouble.cards`, once, the oldest dropped
/// past [`CARDS_KEPT`].
fn add_card(r: &mut Value, id: &str) {
    if had_card(r, id) {
        return;
    }
    let mut cards: Vec<Value> = r["trouble"]["cards"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    cards.push(json!(id));
    let over = cards.len().saturating_sub(CARDS_KEPT);
    cards.drain(..over);
    r["trouble"]["cards"] = json!(cards);
}

/// What would measure a trouble row of kind `kind`, written on it as it is
/// filed (`measure_needed`): the runner then starts a worker on it with
/// measure_required on, and its brief has the worker make that measure
/// first (row trouble-rows-hand-in-while-a-train-is-building: two page
/// trouble rows filed with none sat unrun).
fn measure_words(kind: Kind) -> &'static str {
    match kind {
        Kind::Health => {
            "gp loop health no longer prints this problem in two checks a minute apart (the row is set done then), and a test that makes the problem and passes once it is fixed"
        }
        Kind::Page => {
            "a test that makes what the page showed the person and passes once the page no longer shows this error"
        }
        Kind::Hand | Kind::Worker => "a test that makes this trouble and passes once it is fixed",
    }
}

/// A parked row of the trouble whose commits changed goes back to next,
/// its park taken off and its note led by where the trouble is now
/// (2026-11-26: check-web's row stayed parked while GitHub failed on newer
/// pushes). A row waiting on another row stays: the wait is its reason.
/// Says whether it moved.
fn moved_on(r: &mut Value, at: &[String], now: u64) -> bool {
    let had: Vec<&str> = r["trouble"]["commits"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    if at.is_empty()
        || had.is_empty()
        || had == at
        || !crate::mechanic::is_parked(r)
        || r.get("waits_on").is_some()
    {
        return false;
    }
    let lead = format!("Its trouble is now on {}. ", at.join(", "));
    let bare = crate::mechanic::unparked_note(r);
    let bare = r["trouble"]["moved_words"]
        .as_str()
        .and_then(|w| bare.strip_prefix(w))
        .unwrap_or(&bare)
        .to_owned();
    r["note"] = json!(format!("{lead}{bare}"));
    r["status"] = json!("next");
    r["trouble"]["moved_words"] = json!(lead);
    r["trouble"]["moved_ms"] = json!(now);
    if let Some(o) = r.as_object_mut() {
        o.remove("parked");
        o.remove("parked_ms");
        o.remove("blocker");
    }
    true
}

/// The trouble rows of a quest log not done yet.
pub(crate) fn open(q: &[Value]) -> Vec<&Value> {
    q.iter()
        .filter(|r| r["trouble"].is_object() && r["status"] != json!("done"))
        .collect()
}

/// A home trouble is filed for: the person's, not a test's in the temp
/// folder.
pub(crate) fn live_home(home: &Path) -> bool {
    if cfg!(test) {
        return false;
    }
    let canon = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let h = canon(home);
    let tmp = canon(&std::env::temp_dir());
    !(h.starts_with(&tmp) || h.starts_with("/tmp") || h.starts_with("/private/tmp"))
}

/// Whether a health check run by the gp at `exe` files what it sees on
/// `home`: when it is the published gp (`bin/gp`, its link followed), or
/// none is published. A checkout's build (target/fastdev/gp, which a
/// worker's shell runs its reads with) can be behind main, and its checks
/// filed with its own older rules: one without trouble.cards sent a done
/// row back to next for a card the row had already
/// (trouble-card-failed-in-the-last-hour-fail-hook-86ec94).
pub(crate) fn health_files(home: &Path, exe: &Path) -> bool {
    let Ok(published) = fs::canonicalize(home.join("bin").join("gp")) else {
        return true;
    };
    !published.is_file() || fs::canonicalize(exe).is_ok_and(|e| e == published)
}

/// The game the loop's own trouble is filed under when nothing names one:
/// the loop's first game (loop.toml), else the games checkout's first.
pub(crate) fn loop_game(home: &Path, games: Option<&Path>) -> Option<String> {
    let s = gp_mcp::steps::settings(home);
    if let Some(g) = s.games.first() {
        return Some(g.clone());
    }
    let dir = crate::roms_cmd::games_dir(games)?;
    crate::next::games_in(&dir).into_iter().next()
}

/// How long the page's same trouble waits before it is filed again: a poll
/// that fails every second adds to its row once a minute.
const PAGE_EVERY_MS: u64 = 60_000;

/// An error the screen page showed the person. Filed once a minute at most
/// for the same message.
pub(crate) fn from_page(paths: &Paths, game: &str, text: &str, place: &str) -> Result<Value> {
    static LAST: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);
    let now = gp_mcp::asks::now_ms();
    let k = format!("{game}\n{}", key(text));
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        let m = last.get_or_insert_with(HashMap::new);
        if m.get(&k)
            .is_some_and(|t| now.saturating_sub(*t) < PAGE_EVERY_MS)
        {
            return Ok(json!({"filed": false, "why": "filed under a minute ago"}));
        }
        m.insert(k, now);
    }
    let from = if place.trim().is_empty() {
        format!("the screen page of {game} showed it to the person")
    } else {
        format!(
            "the screen page of {game} showed it to the person, {}",
            place.trim()
        )
    };
    let what = format!("The page showed the person an error: {}", text.trim());
    let mut v = file(
        paths,
        &Trouble {
            game,
            kind: Kind::Page,
            what: &what,
            from: &from,
        },
        now,
    )?;
    v["filed"] = json!(true);
    Ok(v)
}

/// How far apart two checks are for a problem in both to have lasted.
const HEALTH_LASTS_MS: u64 = 60_000;

/// The health check's file of what it saw last.
fn health_file(home: &Path) -> std::path::PathBuf {
    gp_mcp::steps::loop_dir(home).join("trouble-health.json")
}

/// The problems a health check printed: each one the check before also
/// printed, a minute or more ago, is filed (and again each check it lasts,
/// which adds to its count). `held` are failures the check holds back
/// rather than prints (a GitHub check failed with a newer run still going:
/// crate::github_checks::held), None when GitHub couldn't be read. The
/// open health rows of no problem printed or held are settled
/// (settle_gone). Says the rows filed.
pub(crate) fn health_seen(
    paths: &Paths,
    game: &str,
    problems: &[String],
    held: Option<&[String]>,
    now: u64,
) -> Vec<Value> {
    let f = health_file(&paths.home);
    let before: Value = fs::read(&f)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_else(|| json!({}));
    let mut seen = serde_json::Map::new();
    let mut filed = Vec::new();
    for p in problems {
        let k = key(p);
        let first = before["seen"][&k]["first_ms"].as_u64();
        seen.insert(
            k.clone(),
            json!({"first_ms": first.unwrap_or(now), "what": p}),
        );
        if let Some(first) = first
            && now.saturating_sub(first) >= HEALTH_LASTS_MS
            && let Ok(v) = file(
                paths,
                &Trouble {
                    game,
                    kind: Kind::Health,
                    what: p,
                    from: "gp loop health, in two checks in a row",
                },
                now,
            )
        {
            filed.push(v);
        }
    }
    let missing = settle_gone(paths, game, problems, held, &before["missing"], now);
    let _ = fs::create_dir_all(gp_mcp::steps::loop_dir(&paths.home));
    let kept = json!({"at_ms": now, "seen": seen, "missing": missing});
    let _ = gp_mcp::whole::write(&f, serde_json::to_vec_pretty(&kept).unwrap_or_default());
    filed
}

/// Settles the open health rows of the tools log that no problem of this check
/// is of, printed or held back: one missed by two checks a minute or more
/// apart is set done, its problem gone (2026-11-26: trouble rows stayed
/// open after their checks said OK). A row a worker is on waits for it to
/// end, and a GitHub row
/// waits while GitHub can't be read. Says the rows
/// missed so far, each with the first check that missed it.
fn settle_gone(
    paths: &Paths,
    game: &str,
    problems: &[String],
    held: Option<&[String]>,
    before: &Value,
    now: u64,
) -> serde_json::Map<String, Value> {
    let mut missing = serde_json::Map::new();
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(f) = tools_log_file(paths) else {
        return missing;
    };
    let (game_q, game_archive) = game_rows(paths, game);
    let _ = update_queue(&f, |q| {
        let mut names = row_names(
            q,
            &crate::mechanic::archive::read_archive(&paths.home, TOOLS_LOG),
        );
        names.extend(row_names(&game_q, &game_archive));
        let keys: Vec<String> = problems
            .iter()
            .chain(held.unwrap_or_default())
            .map(|p| key_named(&crate::next::cut(p, 400), &names))
            .collect();
        for r in q.iter_mut() {
            let Some(row) = r["mechanic"].as_str().map(str::to_owned) else {
                continue;
            };
            let status = r["status"].as_str().unwrap_or("");
            let had = r["trouble"]["key"].as_str().unwrap_or("");
            if r["trouble"]["kind"] != json!("health")
                || status == "done"
                || status.contains("working")
                || (had.starts_with("github s ") && held.is_none())
                || keys.iter().any(|k| of_cause(r, k, &names))
            {
                continue;
            }
            let first = before[&row]["first_ms"].as_u64().unwrap_or(now);
            let checks = before[&row]["checks"].as_u64().unwrap_or(0) + 1;
            if checks >= 2 && now.saturating_sub(first) >= HEALTH_LASTS_MS {
                r["status"] = json!("done");
                r["trouble"]["gone_ms"] = json!(now);
            } else {
                missing.insert(row, json!({"first_ms": first, "checks": checks}));
            }
        }
        Ok(())
    });
    missing
}

/// The environment a server that moves itself onto a new build sets for
/// the one it starts, so that start isn't a restart by hand.
pub(crate) const RELOADED_ENV: &str = "GP_SERVE_RELOADED";

/// How recent the server before must have been for a start to be a
/// restart.
const RESTART_WITHIN_MS: u64 = 3_600_000;

/// Whether a start is a restart, from the home's heartbeats: the newest
/// one of another process that ended, if it beat within the hour. Says the
/// words of the trouble.
pub(crate) fn restart_words(
    beats: &[Value],
    own_pid: u64,
    now: u64,
    alive: impl Fn(u64) -> bool,
) -> Option<String> {
    let b = beats
        .iter()
        .filter(|b| {
            let pid = b["pid"].as_u64().unwrap_or(0);
            pid != own_pid && pid != 0 && !alive(pid)
        })
        .max_by_key(|b| b["at_ms"].as_u64().unwrap_or(0))?;
    let at = b["at_ms"].as_u64().unwrap_or(0);
    let ago = now.saturating_sub(at);
    (ago <= RESTART_WITHIN_MS).then(|| {
        format!(
            "gp serve was started again by hand: the one before it (process {}) stopped {} s before, and nothing in the loop moved it onto the new build",
            b["pid"].as_u64().unwrap_or(0),
            ago / 1000
        )
    })
}

pub(crate) use gp_cli_kit::servers::beats;
/// gp serve starting: a restart by hand is filed (not one a server that
/// moved itself started, with RELOADED_ENV set).
pub(crate) fn serve_started(paths: &Paths, games: Option<&Path>, port: u16) {
    // Files nothing, like a status set by hand (the owner, 2026-11-22): a
    // server started by hand is the person's to do.
    if true {
        let _ = (paths, games, port);
        return;
    }
    if !live_home(&paths.home) || std::env::var_os(RELOADED_ENV).is_some_and(|v| !v.is_empty()) {
        return;
    }
    let now = gp_mcp::asks::now_ms();
    let Some(words) = restart_words(
        &beats(&paths.home),
        u64::from(std::process::id()),
        now,
        gp_mcp::proc::alive,
    ) else {
        return;
    };
    let Some(game) = loop_game(&paths.home, games) else {
        return;
    };
    let from = format!("gp serve starting on port {port}");
    let _ = file(
        paths,
        &Trouble {
            game: &game,
            kind: Kind::Hand,
            what: &words,
            from: &from,
        },
        now,
    );
}

/// `gp mechanic queue GAME ROW --status S` from outside the loop's steps
/// (no GP_STEP, no GP_WORKER) while the runner goes: a hand fix, filed. A
/// trouble row set by hand isn't filed again, nor a row of a game whose
/// work the owner holds (gp loop set --hold): setting it is theirs. The
/// queue command doesn't call this for a deliberate park (`--parked`,
/// `--waits-on`) or a parked row set next (crate::mechanic::is_parked).
pub(crate) fn status_by_hand(paths: &Paths, game: &str, row: &str, status: &str) {
    // Files nothing (the owner, 2026-11-22): 74 of the 88 trouble rows the
    // loop ever filed were this kind, each took a worker and a card, and
    // none found a fault. A person setting a row is the person's to do.
    let _ = (paths, game, row, status);
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::test_paths as paths;

    /// Numbers and ids are out of the key; the words stay.
    #[test]
    fn a_key_is_the_cause() {
        let a = key("Card a1b2c3 failed in the last hour: rooftop.l15.001 ran past 170 ms");
        let b = key("Card ff09e7 failed in the last hour: rooftop.l15.001 ran past 171 ms");
        assert_eq!(a, b);
        assert_eq!(a, "card # failed in the last hour rooftop # ran past # ms");
        assert_ne!(a, key("Card a1b2c3 is waiting"));
        let r = row_name(&a);
        assert!(r.starts_with("trouble-card-failed-in-the-last-hour"), "{r}");
        assert!(crate::mechanic::session::name_ok(&r), "{r}");
    }

    /// Issue 276: a quest log this gp can't read (a row a newer gp wrote)
    /// refuses a new row with why, not as an empty log that passes.
    #[test]
    fn a_log_a_newer_gp_wrote_refuses_a_new_row() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let g = queue_file(&p, "moss-hop").unwrap();
        std::fs::create_dir_all(g.parent().unwrap()).unwrap();
        std::fs::write(
            &g,
            r#"[{"format": "gp-row 9", "mechanic": "jump", "status": "next"}]"#,
        )
        .unwrap();
        let e = format!("{:#}", no_open_row(&p, &["moss-hop"], "walk").unwrap_err());
        assert!(
            e.contains("walk can't be checked against moss-hop's open rows")
                && e.contains("gp-row 9"),
            "{e}"
        );
        assert!(no_open_row(&p, &["rooftop"], "walk").is_ok(), "no log yet");
    }

    /// Issue 276 (from 215): the trouble filer files no new row whose
    /// name is open already, in the tools log or the game's quest log
    /// (here a row filed by hand under the name, not of the cause), and
    /// names the open row. Done, the name files again.
    #[test]
    fn trouble_files_no_row_whose_name_is_open() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let what = "the page check timed out at the rail";
        let row = row_name(&key(what));
        let t = Trouble {
            game: "moss-hop",
            kind: Kind::Page,
            what,
            from: "the screen page",
        };
        let g = queue_file(&p, "moss-hop").unwrap();
        write_queue(&g, &[json!({"mechanic": row, "status": "next"})]).unwrap();
        let err = format!("{:#}", file(&p, &t, 1000).unwrap_err());
        assert!(err.contains(&format!("moss-hop/{row} (next)")), "{err}");
        assert!(read_queue(&tools_log_file(&p).unwrap()).is_empty());
        write_queue(&g, &[]).unwrap();
        let tl = tools_log_file(&p).unwrap();
        write_queue(&tl, &[json!({"mechanic": row, "status": "in line"})]).unwrap();
        let err = format!("{:#}", file(&p, &t, 1000).unwrap_err());
        assert!(err.contains(&format!("tools/{row} (in line)")), "{err}");
        write_queue(&tl, &[json!({"mechanic": row, "status": "done"})]).unwrap();
        // A done row by the name: the trouble is filed (here as a second
        // row, the done one not of its cause).
        assert_eq!(file(&p, &t, 1000).unwrap()["added"], json!(true));
    }

    /// The same trouble twice is one row with a count of 2, its note as it
    /// was; after it is done it comes back as next; out of scope stays.
    #[test]
    fn the_same_trouble_adds_to_its_row() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let set_mismatch = "Couldn't set up the clip for picture-other-the-level-picture-main: the log is of rooftop with columns 6; this is rooftopg with 6";
        let t = Trouble {
            game: "made-up",
            kind: Kind::Page,
            what: set_mismatch,
            from: "the screen page",
        };
        let v = file(&p, &t, 1000).unwrap();
        assert_eq!(v["added"], json!(true));
        let f = tools_log_file(&p).unwrap();
        let q = read_queue(&f);
        assert_eq!(q.len(), 1);
        let r = &q[0];
        assert_eq!(r["status"], "next");
        assert_eq!(r["repo"], "tools");
        assert_eq!(r["by"], "loop");
        assert_eq!(r["trouble"]["kind"], "page");
        assert_eq!(
            r["note"],
            format!("Proposed by the loop: {set_mismatch} (from the screen page)")
        );
        let note = r["note"].clone();

        let again = file(&p, &t, 2000).unwrap();
        assert_eq!(
            (again["added"].clone(), again["count"].clone()),
            (json!(false), json!(2))
        );
        let q = read_queue(&f);
        assert_eq!(q.len(), 1);
        assert_eq!(q[0]["trouble"]["count"], 2);
        assert_eq!(q[0]["trouble"]["last_ms"], 2000);
        assert_eq!(q[0]["note"], note, "the note, in the step's key, stays");
        assert_eq!(open(&q).len(), 1);

        let mut q = read_queue(&f);
        q[0]["status"] = json!("done");
        write_queue(&f, &q).unwrap();
        assert!(open(&read_queue(&f)).is_empty());
        let back = file(&p, &t, 3000).unwrap();
        assert_eq!(back["came_back"], json!(true));
        assert_eq!(read_queue(&f)[0]["status"], "next");

        let mut q = read_queue(&f);
        q[0]["status"] = json!("done");
        q[0]["scope"] = json!("out");
        write_queue(&f, &q).unwrap();
        file(&p, &t, 4000).unwrap();
        assert_eq!(read_queue(&f)[0]["status"], "done");

        // Archived, the same trouble brings its row back rather than
        // filing a new one.
        let mut q = read_queue(&f);
        q[0]["scope"] = json!(null);
        let a = crate::mechanic::archive::archive_file(&p.home, "made-up");
        write_queue(&a, &q).unwrap();
        write_queue(&f, &[]).unwrap();
        let back = file(&p, &t, 5000).unwrap();
        assert_eq!(
            (back["added"].clone(), back["came_back"].clone()),
            (json!(false), json!(true))
        );
        let q = read_queue(&f);
        assert_eq!(q.len(), 1);
        assert_eq!(q[0]["status"], "next");
        assert!(read_queue(&a).is_empty());
    }

    /// GitHub issue 197: trouble goes to the tools log with the game it
    /// was seen in, and the game's quest log gets no row. An old trouble
    /// row of the cause still in the game's quest log moves into the tools
    /// log as it counts, and the game's row that waited on it waits on it
    /// there.
    #[test]
    fn trouble_goes_to_the_tools_log_and_takes_its_old_row_along() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let game = queue_file(&p, "made-up").unwrap();
        let tools = tools_log_file(&p).unwrap();
        assert!(tools.ends_with("mechanics/tools/queue.json"));
        let t = |what: &'static str| Trouble {
            game: "made-up",
            kind: Kind::Page,
            what,
            from: "the screen page",
        };
        let v = file(&p, &t("The page showed the person an error: no clip"), 1000).unwrap();
        assert_eq!(v["added"], json!(true));
        assert!(read_queue(&game).is_empty());
        let q = read_queue(&tools);
        assert_eq!((q.len(), q[0]["game"].clone()), (1, json!("made-up")));

        let old = "The page showed the person an error: the board won't start";
        write_queue(
            &game,
            &[
                json!({"mechanic": "trouble-old", "status": "next", "repo": "tools",
                       "trouble": {"key": key(old), "count": 4}}),
                json!({"mechanic": "jump", "status": "in line", "waits_on": "trouble-old"}),
            ],
        )
        .unwrap();
        let v = file(&p, &t(old), 2000).unwrap();
        assert_eq!(
            (v["row"].clone(), v["count"].clone()),
            (json!("trouble-old"), json!(5))
        );
        let g = read_queue(&game);
        assert_eq!(g.len(), 1, "{g:?}");
        assert_eq!(g[0]["waits_on"], "tools/trouble-old");
        let r = read_queue(&tools)
            .into_iter()
            .find(|r| r["mechanic"] == "trouble-old")
            .unwrap();
        assert_eq!(r["game"], "made-up");
    }

    /// GitHub issue 197: move_out's dry run says what would move and moves
    /// nothing; with write, the tools and trouble rows of the game's quest
    /// log move into the tools log, a busy row and one whose name the tools
    /// log has for another row stay, the same trouble in both is one row
    /// with its counts added, and the game's rows stay where they are.
    #[test]
    fn move_out_takes_the_tools_rows_out_of_a_games_quest_log() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let game = queue_file(&p, "made-up").unwrap();
        let tools = tools_log_file(&p).unwrap();
        write_queue(
            &tools,
            &[
                json!({"mechanic": "trouble-both", "status": "done", "repo": "tools",
                       "trouble": {"key": "both", "count": 2, "last_ms": 10}}),
                json!({"mechanic": "fix-clash", "status": "next", "repo": "tools"}),
            ],
        )
        .unwrap();
        write_queue(
            &game,
            &[
                json!({"mechanic": "jump", "status": "next"}),
                json!({"mechanic": "fix-tool", "status": "next", "repo": "tools"}),
                json!({"mechanic": "fix-busy", "status": "agent working", "repo": "tools"}),
                json!({"mechanic": "fix-clash", "status": "next", "repo": "tools"}),
                json!({"mechanic": "trouble-both", "status": "next",
                       "trouble": {"key": "both", "count": 3, "last_ms": 20}}),
                json!({"mechanic": "run", "status": "in line", "waits_on": "made-up/fix-tool"}),
            ],
        )
        .unwrap();
        let busy = |_: &str, r: &Value| {
            (r["status"] == json!("agent working")).then(|| "a worker is on it".to_owned())
        };
        let said = move_out(&p, "made-up", false, &busy).unwrap();
        let kept = |row: &str| {
            said.iter()
                .find(|m| m.row == row)
                .map(|m| m.kept.clone())
                .unwrap()
        };
        assert_eq!(said.len(), 4, "{said:?}");
        assert_eq!(kept("fix-tool"), None);
        assert_eq!(kept("trouble-both"), None);
        assert_eq!(kept("fix-busy").as_deref(), Some("a worker is on it"));
        assert!(
            kept("fix-clash")
                .unwrap()
                .contains("has a row named fix-clash")
        );
        assert_eq!(read_queue(&game).len(), 6, "a dry run moves nothing");

        assert_eq!(move_out(&p, "made-up", true, &busy).unwrap(), said);
        let g: Vec<String> = read_queue(&game)
            .iter()
            .map(|r| r["mechanic"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(g, ["jump", "fix-busy", "fix-clash", "run"]);
        assert_eq!(read_queue(&game)[3]["waits_on"], "tools/fix-tool");
        let t = read_queue(&tools);
        assert_eq!(t.len(), 3);
        let both = t.iter().find(|r| r["mechanic"] == "trouble-both").unwrap();
        assert_eq!(both["trouble"]["count"], 5);
        assert_eq!(both["trouble"]["last_ms"], 20);
        assert_eq!(both["status"], "next");
        let moved = t.iter().find(|r| r["mechanic"] == "fix-tool").unwrap();
        assert_eq!(
            (moved["game"].clone(), moved["repo"].clone()),
            (json!("made-up"), json!("tools"))
        );
        // The tools log moves nowhere.
        assert!(move_out(&p, TOOLS_LOG, true, &busy).unwrap().is_empty());
    }

    /// Issue 176: trouble whose words name a row of the loop's own trouble
    /// files no new row: it counts on the row it names. Words that name no
    /// trouble row file as before.
    #[test]
    fn no_trouble_row_is_filed_about_a_trouble_row() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let first = Trouble {
            game: "made-up",
            kind: Kind::Page,
            what: "The page showed the person an error: the clip won't set up",
            from: "the screen page",
        };
        let row = file(&p, &first, 1000).unwrap()["row"]
            .as_str()
            .unwrap()
            .to_owned();
        let f = tools_log_file(&p).unwrap();
        for what in [
            format!("The workers on row {row} failed 3 tries at step s1: try 1 of run 1: an error"),
            format!(
                "made-up/{row} is marked agent working, and no worker is on it: set it from its last worker's report."
            ),
        ] {
            let v = file(
                &p,
                &Trouble {
                    game: "made-up",
                    kind: Kind::Worker,
                    what: &what,
                    from: "gp serve's runner",
                },
                2000,
            )
            .unwrap();
            assert_eq!(v["row"], json!(row), "{v}");
            assert_eq!(v["added"], json!(false), "{v}");
            assert_eq!(v["about_trouble"], json!(true), "{v}");
        }
        let q = read_queue(&f);
        assert_eq!(q.len(), 1, "no row about the trouble row: {q:?}");
        assert_eq!(q[0]["trouble"]["count"], 3);
        // A row that isn't the loop's trouble is filed about as before.
        write_queue(
            &f,
            &[
                q[0].clone(),
                json!({"mechanic": "trouble-like-name", "status": "next"}),
            ],
        )
        .unwrap();
        let v = file(
            &p,
            &Trouble {
                game: "made-up",
                kind: Kind::Worker,
                what: "The workers on row trouble-like-name failed 3 tries",
                from: "gp serve's runner",
            },
            3000,
        )
        .unwrap();
        assert_eq!(v["added"], json!(true), "{v}");
    }

    /// Two faults that differ only in the row they name are one row, count
    /// 2, and a row filed before names were taken out takes the next one
    /// (2026-11-25: the same NES log on an arcade board made a row for
    /// theme-drink-bartender and another for double-drink-end). A name of
    /// one word stays in the key.
    #[test]
    fn two_faults_naming_two_rows_are_one_trouble() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let f = tools_log_file(&p).unwrap();
        let row = |m: &str| json!({"mechanic": m, "status": "next"});
        write_queue(
            &f,
            &[
                row("theme-drink-bartender"),
                row("double-drink-end"),
                row("drink"),
            ],
        )
        .unwrap();
        let fault = |m: &str| {
            format!(
                "The page showed the person an error: Couldn't set up the clip for {m}: the log is an NES input log; this board is arcade"
            )
        };
        let t = |what: &str| {
            file(
                &p,
                &Trouble {
                    game: "made-up",
                    kind: Kind::Page,
                    what,
                    from: "the screen page",
                },
                1000,
            )
            .unwrap()
        };
        let a = t(&fault("theme-drink-bartender"));
        let b = t(&fault("double-drink-end"));
        assert_eq!(a["added"], json!(true));
        assert_eq!(
            (b["row"].clone(), b["count"].clone()),
            (a["row"].clone(), json!(2))
        );
        let q = read_queue(&f);
        assert_eq!(open(&q).len(), 1);
        let k = q[3]["trouble"]["key"].as_str().unwrap();
        assert!(k.contains("the clip for # the log"), "{k}");
        assert!(!k.contains("drink"), "{k}");
        assert_eq!(t(&fault("drink"))["added"], json!(true), "one word stays");

        // A row keyed with the name in it, as filed before, takes the fault.
        let mut q = read_queue(&f);
        q.retain(|r| !r["trouble"].is_object());
        q.push(json!({
            "mechanic": "trouble-old",
            "status": "next",
            "trouble": {"key": key(&fault("theme-drink-bartender")), "count": 1},
        }));
        write_queue(&f, &q).unwrap();
        let c = t(&fault("double-drink-end"));
        assert_eq!(
            (c["row"].clone(), c["count"].clone()),
            (json!("trouble-old"), json!(2))
        );
    }

    /// The page's same error within a minute is filed once.
    #[test]
    fn the_page_files_once_a_minute() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let v = from_page(
            &p,
            "made-up",
            "Couldn't open clip 3: no such clip",
            "opening a clip",
        )
        .unwrap();
        assert_eq!(v["filed"], json!(true));
        let w = from_page(
            &p,
            "made-up",
            "Couldn't open clip 4: no such clip",
            "opening a clip",
        )
        .unwrap();
        assert_eq!(w["filed"], json!(false));
        let q = read_queue(&tools_log_file(&p).unwrap());
        assert_eq!(q.len(), 1);
        assert!(q[0]["note"].as_str().unwrap().starts_with(
            "Proposed by the loop: The page showed the person an error: Couldn't open clip 3"
        ));
    }

    /// A problem in one check isn't filed; in the next a minute later it
    /// is; one gone from a check starts over.
    #[test]
    fn a_problem_that_lasts_is_filed() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let card = "Card c1 failed in the last hour: FAIL (corpus)".to_owned();
        let row = "made-up/jump is marked agent working, and no worker is on it".to_owned();
        let both = [card.clone(), row];
        assert!(health_seen(&p, "made-up", &both, None, 0).is_empty());
        let once = health_seen(&p, "made-up", std::slice::from_ref(&card), None, 30_000);
        assert!(once.is_empty(), "under a minute");
        let filed = health_seen(&p, "made-up", &both, None, 61_000);
        assert_eq!(filed.len(), 1, "the row's problem started over");
        assert_eq!(filed[0]["added"], json!(true));
        let q = read_queue(&tools_log_file(&p).unwrap());
        assert_eq!(q.len(), 1);
        assert_eq!(q[0]["trouble"]["kind"], "health");
        let again = health_seen(&p, "made-up", &[card], None, 200_000);
        assert_eq!(again[0]["count"], json!(2));
    }

    /// A parked row whose trouble names a newer commit goes back to next,
    /// its note led by the commit and its park taken off; the same commit
    /// again, or a row waiting on another row, stays (2026-11-26).
    #[test]
    fn a_parked_row_follows_its_commit() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let red = |sha: &str| format!("GitHub's check fails on main, the newest on {sha}");
        let t = |what: &str| {
            file(
                &p,
                &Trouble {
                    game: "made-up",
                    kind: Kind::Health,
                    what,
                    from: "gp loop health",
                },
                1000,
            )
            .unwrap()
        };
        assert_eq!(t(&red("aa015082"))["added"], json!(true));
        let f = tools_log_file(&p).unwrap();
        let mut q = read_queue(&f);
        assert_eq!(q[0]["trouble"]["commits"], json!(["aa015082"]));
        crate::mechanic::park_row(&mut q[0], "a person's look", Some("later"));
        write_queue(&f, &q).unwrap();
        assert_eq!(t(&red("aa015082"))["moved"], json!(false));
        assert_eq!(read_queue(&f)[0]["status"], "in line");
        assert_eq!(t(&red("b32f4590"))["moved"], json!(true));
        let q = read_queue(&f);
        assert_eq!(q[0]["status"], "next");
        assert!(q[0].get("parked").is_none());
        let note = q[0]["note"].as_str().unwrap();
        assert!(note.starts_with("Its trouble is now on b32f4590. Proposed"));

        let mut q = read_queue(&f);
        crate::mechanic::park_row(&mut q[0], "again", Some("later"));
        write_queue(&f, &q).unwrap();
        t(&red("c0ffee12"));
        let q = read_queue(&f);
        let note = q[0]["note"].as_str().unwrap();
        assert!(note.starts_with("Its trouble is now on c0ffee12. Proposed"));
        assert_eq!(note.matches("Its trouble").count(), 1);

        let mut q = read_queue(&f);
        q[0]["status"] = json!("in line");
        q[0]["waits_on"] = json!("made-up/other");
        write_queue(&f, &q).unwrap();
        assert_eq!(t(&red("d00d1234"))["moved"], json!(false));
    }

    /// A health row whose problem two checks a minute apart no longer print
    /// is done; one check isn't enough, a failure held back keeps its row,
    /// and a GitHub row waits while GitHub can't be read (2026-11-26).
    #[test]
    fn a_health_row_whose_problem_is_gone_is_done() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let g = "made-up";
        let lock = "gate.lock is held by process 12 with no step logged".to_owned();
        let red = "GitHub's check-web fails on main, the newest on aa015082".to_owned();
        let none: &[String] = &[];
        let both = [lock, red.clone()];
        health_seen(&p, g, &both, Some(none), 0);
        assert_eq!(health_seen(&p, g, &both, Some(none), 61_000).len(), 2);
        let f = tools_log_file(&p).unwrap();
        assert_eq!(open(&read_queue(&f)).len(), 2);
        // A newer push's run going: its failure is held back, and the
        // lock's problem is gone from this check and the next.
        let held = std::slice::from_ref(&red);
        health_seen(&p, g, none, Some(held), 120_000);
        assert_eq!(open(&read_queue(&f)).len(), 2, "one check");
        health_seen(&p, g, none, Some(held), 130_000);
        assert_eq!(open(&read_queue(&f)).len(), 2, "under a minute");
        health_seen(&p, g, none, Some(held), 181_000);
        let q = read_queue(&f);
        assert_eq!(q[0]["status"], "done");
        assert_eq!(q[0]["trouble"]["gone_ms"], 181_000);
        assert_eq!(q[1]["status"], "next", "held back, it stays");
        // GitHub unread: its row stays, however long.
        health_seen(&p, g, none, None, 300_000);
        health_seen(&p, g, none, None, 400_000);
        assert_eq!(read_queue(&f)[1]["status"], "next");
        // Read again and passing: two checks, and it is done.
        health_seen(&p, g, none, Some(none), 500_000);
        health_seen(&p, g, none, Some(none), 600_000);
        assert_eq!(read_queue(&f)[1]["status"], "done");
    }

    /// Every trouble row has a measure_needed, so the runner gives it a
    /// worker (row trouble-rows-hand-in-while-a-train-is-building).
    #[test]
    fn a_trouble_row_has_a_measure() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let g = "rooftop";
        let f = tools_log_file(&p).unwrap();
        let v = file(
            &p,
            &Trouble {
                game: g,
                kind: Kind::Page,
                what: "the page polled a row that wasn't there",
                from: "made up",
            },
            1000,
        )
        .unwrap();
        let name = v["row"].as_str().unwrap().to_owned();
        let r = read_queue(&f)
            .into_iter()
            .find(|r| r["mechanic"] == json!(name))
            .unwrap();
        assert!(r.get("iterating").is_none(), "{r}");
        assert!(r["measure_needed"].as_str().is_some_and(|m| !m.is_empty()));
        assert!(!crate::steps::no_measure(&r));
    }

    /// A health row for a card that failed, set done once its fix landed,
    /// stays done while the same card's line goes on printing for its hour;
    /// a newer card failing the same way brings it back, and that card's
    /// line again after it is done again doesn't (row
    /// trouble-done-card-failure-row-reopened-by-its-last-hour-line).
    #[test]
    fn a_done_card_failure_stays_done_through_its_hour() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let g = "hilltop";
        let f = tools_log_file(&p).unwrap();
        let failed = |card: &str| {
            format!("Card {card} failed in the last hour: FAIL (patch): a conflict in art.txt")
        };
        let file_it = |what: &str, now: u64| {
            file(
                &p,
                &Trouble {
                    game: g,
                    kind: Kind::Health,
                    what,
                    from: "gp loop health, in two checks in a row",
                },
                now,
            )
            .unwrap()
        };
        let set_done = || {
            let mut q = read_queue(&f);
            q[0]["status"] = json!("done");
            write_queue(&f, &q).unwrap();
        };
        assert_eq!(file_it(&failed("ab12cd"), 1000)["added"], json!(true));
        set_done();
        let again = file_it(&failed("ab12cd"), 200_000);
        assert_eq!(again["came_back"], json!(false));
        assert_eq!(again["count"], json!(2));
        assert_eq!(read_queue(&f)[0]["status"], "done", "the same card's line");

        let newer = file_it(&failed("ef34ab"), 300_000);
        assert_eq!(newer["came_back"], json!(true), "a newer card's failure");
        assert_eq!(read_queue(&f)[0]["status"], "next");
        assert_eq!(
            read_queue(&f)[0]["trouble"]["cards"],
            json!(["ab12cd", "ef34ab"])
        );

        set_done();
        for card in ["ab12cd", "ef34ab"] {
            assert_eq!(file_it(&failed(card), 400_000)["came_back"], json!(false));
        }
        assert_eq!(read_queue(&f)[0]["status"], "done");

        // A row filed with no cards kept, or trouble that names no card,
        // comes back as before.
        let mut q = read_queue(&f);
        q[0]["trouble"].as_object_mut().unwrap().remove("cards");
        write_queue(&f, &q).unwrap();
        assert_eq!(
            file_it(&failed("ab12cd"), 500_000)["came_back"],
            json!(true)
        );
        assert_eq!(failed_card("gate.lock is held by process 12"), None);
        assert_eq!(failed_card(&failed("1-base")), Some("1-base".to_owned()));
    }

    /// A health check files trouble only when it is run by the published gp
    /// (bin/gp, its link followed) or none is published: a checkout's build
    /// behind main filed with its older rules and sent a done row back to
    /// next for a card it had (trouble-card-failed-in-the-last-hour-fail-hook-86ec94).
    #[test]
    fn a_health_check_by_a_build_not_published_files_nothing() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let bin = home.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let checkout = d.path().join("checkout/target/fastdev/gp");
        fs::create_dir_all(checkout.parent().unwrap()).unwrap();
        fs::write(&checkout, "old build").unwrap();
        assert!(health_files(&home, &checkout), "none is published");

        let published = bin.join("gp-ab12cd34ef56");
        fs::write(&published, "main's build").unwrap();
        std::os::unix::fs::symlink("gp-ab12cd34ef56", bin.join("gp")).unwrap();
        assert!(health_files(&home, &bin.join("gp")));
        assert!(health_files(&home, &published));
        assert!(!health_files(&home, &checkout), "a checkout's build");
        assert!(!health_files(&home, &d.path().join("gone/gp")));
    }

    /// A done row that kept a card stays done when an older card's line,
    /// failed the same way, is filed; a card made after the newest it kept
    /// still brings it back (row
    /// trouble-done-row-reopened-by-an-older-cards-last-hour-line).
    #[test]
    fn an_older_cards_failure_leaves_a_done_row_done() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let g = "rooftop";
        let f = tools_log_file(&p).unwrap();
        let failed = |card: &str| {
            format!("Card {card} failed in the last hour: FAIL (hook): the commit hook refused it")
        };
        let file_it = |what: &str, now: u64| {
            file(
                &p,
                &Trouble {
                    game: g,
                    kind: Kind::Health,
                    what,
                    from: "gp loop health, in two checks in a row",
                },
                now,
            )
            .unwrap()
        };
        let set_done = || {
            let mut q = read_queue(&f);
            q[0]["status"] = json!("done");
            write_queue(&f, &q).unwrap();
        };
        assert_eq!(
            file_it(&failed("1796452153189-46ec31c4"), 1000)["added"],
            json!(true)
        );
        set_done();
        let older = file_it(&failed("1796451227036-d5eb7366"), 2000);
        assert_eq!(older["came_back"], json!(false), "an older card's line");
        assert_eq!(read_queue(&f)[0]["status"], "done");
        assert_eq!(
            read_queue(&f)[0]["trouble"]["cards"],
            json!(["1796452153189-46ec31c4", "1796451227036-d5eb7366"])
        );

        let newer = file_it(&failed("1796452999000-0a1b2c3d"), 3000);
        assert_eq!(newer["came_back"], json!(true), "a newer card's line");
        assert_eq!(read_queue(&f)[0]["status"], "next");
        assert_eq!(card_made_ms("ab12cd"), None);
    }

    /// A GitHub check's row set done once its fix landed stays done while
    /// health prints the same failure on the same commit (the run on the
    /// fix not finished yet); a failure on a newer commit sends it back to
    /// next. Other trouble naming the same commit comes back as before (row
    /// trouble-done-github-row-reopened-on-the-same-commit).
    #[test]
    fn a_done_github_row_stays_done_on_the_same_commit() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let g = "rooftop";
        let f = tools_log_file(&p).unwrap();
        let red = |sha: &str| {
            format!(
                "GitHub's check of gameprinter fails on main at tests: its last 1 finished run(s) failed, the newest on {sha}. Fix it; `gh run view 47544163112 --log-failed` in the gameprinter checkout prints the whole failure."
            )
        };
        let file_it = |what: &str, now: u64| {
            file(
                &p,
                &Trouble {
                    game: g,
                    kind: Kind::Health,
                    what,
                    from: "gp loop health, in two checks in a row",
                },
                now,
            )
            .unwrap()
        };
        let set_done = || {
            let mut q = read_queue(&f);
            for r in q.iter_mut() {
                r["status"] = json!("done");
            }
            write_queue(&f, &q).unwrap();
        };
        assert_eq!(file_it(&red("5b387f42"), 1000)["added"], json!(true));
        set_done();
        let again = file_it(&red("5b387f42"), 2000);
        assert_eq!(again["came_back"], json!(false), "the same commit's run");
        assert_eq!(again["count"], json!(2));
        assert_eq!(read_queue(&f)[0]["status"], "done");

        let newer = file_it(&red("cdacacf3"), 3000);
        assert_eq!(newer["came_back"], json!(true), "a newer commit's run");
        let q = read_queue(&f);
        assert_eq!(q[0]["status"], "next");
        assert_eq!(q[0]["trouble"]["commits"], json!(["cdacacf3"]));

        // Trouble that isn't GitHub's, on the same commit, comes back.
        let build = "gp serve runs build ab12cd34ef56, older than main";
        assert_eq!(file_it(build, 4000)["added"], json!(true));
        set_done();
        assert_eq!(file_it(build, 5000)["came_back"], json!(true));
    }

    /// A start after a server that stopped within the hour is a restart; a
    /// first start, one beside a live server, or one after a day isn't.
    #[test]
    fn a_restart_is_seen_from_the_heartbeats() {
        let beat = |pid: u64, at: u64| json!({"pid": pid, "at_ms": at});
        let now = 10_000_000;
        assert_eq!(restart_words(&[], 7, now, |_| false), None);
        assert_eq!(
            restart_words(&[beat(7, now)], 7, now, |_| false),
            None,
            "its own"
        );
        assert_eq!(
            restart_words(&[beat(5, now - 1000)], 7, now, |_| true),
            None,
            "still running"
        );
        assert_eq!(
            restart_words(&[beat(5, now - 2 * RESTART_WITHIN_MS)], 7, now, |_| false),
            None
        );
        let w = restart_words(
            &[beat(4, now - 50_000), beat(5, now - 5_000)],
            7,
            now,
            |_| false,
        )
        .unwrap();
        assert!(
            w.contains("process 5") && w.contains("stopped 5 s before"),
            "{w}"
        );
        // Two restarts by hand are one cause.
        let w2 = restart_words(&[beat(9, now - 8_000)], 7, now, |_| false).unwrap();
        assert_eq!(key(&w), key(&w2));
    }
}
