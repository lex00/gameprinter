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
//! Each cause is one tools row, named `trouble-WORDS-HASH` from its message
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
//! A row whose patch is handed in to the train stays in line through both,
//! its count still counted, until the train lands it or sends it back.
//! Trouble whose words name a trouble row is no new row: it counts on the
//! row it names (issue 176).
//! docs/loop.md, "The loop files its own trouble".

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Mutex;

use anyhow::Result;
use gp_evidence::Paths;
use serde_json::{Value, json};

use crate::mechanic::propose::{MARK, slug};
use crate::mechanic::session::{queue_file, update_queue};
#[cfg(test)]
use crate::mechanic::session::{read_queue, write_queue};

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

/// Files the trouble: a new tools row, or one more on its cause's row.
/// Says the row, whether it was added, its count, whether it came back and
/// whether it moved (a parked row whose commits changed, set next).
pub(crate) fn file(paths: &Paths, t: &Trouble, now: u64) -> Result<Value> {
    let what = crate::next::cut(t.what, 400);
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let f = queue_file(paths, t.game)?;
    update_queue(&f, |q| file_rows(paths, t, &what, now, q))
}

/// [`file`]'s change to the quest log's rows `q`, under its lock.
fn file_rows(
    paths: &Paths,
    t: &Trouble,
    what: &str,
    now: u64,
    q: &mut Vec<Value>,
) -> Result<Value> {
    let names = row_names(
        q,
        &crate::mechanic::archive::read_archive(&paths.home, t.game),
    );
    // Trouble about a trouble row is no new row: it counts on the row it
    // names, whose own fix it waits on (issue 176: four rows of one cause
    // parked, one waiting on another, and the loop stuck for two weeks).
    if let Some(about) = about_trouble(what, q, t.game, &paths.home) {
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
    // Trouble that comes back to an archived row brings the row back.
    if !q.iter().any(|r| of_cause(r, &k, &names))
        && let Some(r) =
            crate::mechanic::archive::bring_back(&paths.home, t.game, |r| of_cause(r, &k, &names))?
    {
        q.push(r);
    }
    let train = train_building(&paths.home, q, &k, &names);
    if let Some(r) = q.iter_mut().find(|r| of_cause(r, &k, &names)) {
        let count = r["trouble"]["count"].as_u64().unwrap_or(1) + 1;
        r["trouble"]["count"] = json!(count);
        r["trouble"]["last_ms"] = json!(now);
        let done = r["status"] == json!("done") && r["scope"] != json!("out");
        let waits = handed_in(&paths.home, r);
        if done && waits {
            // Its patch is on the train: it waits there, not for a worker.
            r["status"] = json!("in line");
        }
        // A card's failure the row has had already is still printed for its
        // hour, fixed or not, and so is an older card's that failed the same
        // way: only a newer card's failure brings a done row back.
        let old = card.as_ref().is_some_and(|c| !newer_card(r, c));
        if let Some(c) = &card {
            add_card(r, c);
        }
        let back = done && !waits && !old && !same_run(r, &k, &at);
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
        // Sent back to next, it is marked for the train as a new row is.
        if back || moved {
            mark_for_train(r, train.as_deref());
        }
        let row = r["mechanic"].clone();
        let mut v = json!({"row": row, "added": false, "count": count, "came_back": back});
        v["moved"] = json!(moved);
        return Ok(v);
    }
    let row = row_name(&k);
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
    if let Some(c) = &card {
        add_card(&mut r, c);
    }
    mark_for_train(&mut r, train.as_deref());
    q.push(r);
    Ok(json!({"row": row, "added": true, "count": 1, "came_back": false}))
}

/// The trouble row a trouble's message `what` is about: a word of it that
/// is the name of a row of the loop's own trouble, in the quest log `q` or
/// the archive of `game`, alone or as `GAME/ROW`. None when it names none.
fn about_trouble(what: &str, q: &[Value], game: &str, home: &Path) -> Option<String> {
    let named: Vec<&str> = what
        .split(|c: char| c.is_whitespace() || matches!(c, '/' | ',' | ';' | ':' | '(' | ')'))
        .map(|w| w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-'))
        .filter(|w| w.starts_with("trouble-"))
        .collect();
    if named.is_empty() {
        return None;
    }
    let is_trouble = |r: &Value| r["trouble"].is_object();
    let name_of = |r: &Value| r["mechanic"].as_str().map(str::to_owned);
    let rows: Vec<String> = q
        .iter()
        .filter(|r| is_trouble(r))
        .filter_map(name_of)
        .chain(
            crate::mechanic::archive::read_archive(home, game)
                .iter()
                .filter(|r| is_trouble(r))
                .filter_map(name_of),
        )
        .collect();
    named
        .into_iter()
        .find(|w| rows.iter().any(|r| r == w))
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

/// The start of the iterating words a trouble row gets while the train is
/// building: they name the train (crate::steps::for_the_train), and only a
/// mark that starts so is the loop's to take off again.
const TRAIN_MARK: &str = "for the train: the loop filed it while";

/// Why a tools trouble row of cause `k` filed now goes to the train: tools
/// hand-ins wait for it, or tools rows marked for it (a batch) are still
/// being built, in `q` (the row's game's quest log, but for the row
/// itself). None when nothing waits, so the row gates alone, and none for
/// a cause that says the loop can't land at all ([`cannot_land`]): the
/// train would hold the fix it needs (the owner, 2026-11-30: a trouble
/// row's own tool gate card moved main under ten waiting hand-ins).
fn train_building(home: &Path, q: &[Value], k: &str, names: &[Vec<String>]) -> Option<String> {
    if cannot_land(k) {
        return None;
    }
    let waiting = crate::loop_train::pending(home)
        .iter()
        .filter(|h| h.repo == "tools")
        .count();
    let building = q
        .iter()
        .filter(|r| {
            r["repo"] == json!("tools")
                && r["status"] != json!("done")
                && r["scope"] != json!("out")
                && crate::steps::for_the_train(r)
                && !handed_in(home, r)
                && !of_cause(r, k, names)
        })
        .count();
    if waiting == 0 && building == 0 {
        return None;
    }
    let mut why: Vec<String> = Vec::new();
    if waiting > 0 {
        why.push(format!("{waiting} tools hand-in(s) waited for the train"));
    }
    if building > 0 {
        why.push(format!("{building} tools row(s) for it were being built"));
    }
    Some(format!(
        "{TRAIN_MARK} {}: its worker hands it in, and gp loop train gates it with them",
        why.join(" and ")
    ))
}

/// Whether a trouble's key says the loop can't land at all: it names a
/// gate, the train or a landing, or a card that failed (a gate's run).
/// Such a row is never held for the train.
fn cannot_land(k: &str) -> bool {
    let words: Vec<&str> = k.split(' ').collect();
    const LANDING: [&str; 10] = [
        "gate", "gates", "gated", "gating", "train", "trains", "land", "lands", "landed", "landing",
    ];
    words.iter().any(|w| LANDING.contains(w))
        || words
            .windows(3)
            .any(|w| w[0] == "card" && w[1] == "#" && w[2] == "failed")
}

/// Marks row `r` for the train with words `train`, or with None takes off
/// a mark the loop put on it before. A row iterating for another reason
/// (a person's words, a batch) is left as it is.
fn mark_for_train(r: &mut Value, train: Option<&str>) {
    let ours = r["iterating"]
        .as_str()
        .is_none_or(|w| w.trim().is_empty() || w.starts_with(TRAIN_MARK));
    if !ours || crate::loop_batch::of(r).is_some() {
        return;
    }
    match (train, r.as_object_mut()) {
        (Some(w), Some(o)) => {
            o.insert("iterating".into(), json!(w));
        }
        (None, Some(o)) => {
            o.remove("iterating");
        }
        _ => {}
    }
}

/// Whether row `r` has a hand-in still on the train: its `train.id` with
/// both files under crate::loop_train::train_dir. Such a row stays in line
/// until the train lands it or sends it back, whatever its trouble does
/// (row trouble-row-handed-in-reopened-by-its-trouble: a handed-in row was
/// set done when its problem went and next when it came back, and the
/// runner started a worker with nothing to build).
fn handed_in(home: &Path, r: &Value) -> bool {
    let Some(id) = r["train"]["id"].as_str() else {
        return false;
    };
    let dir = crate::loop_train::train_dir(home);
    dir.join(format!("{id}.json")).is_file() && dir.join(format!("{id}.patch")).is_file()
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
    let _ = fs::write(&f, serde_json::to_vec_pretty(&kept).unwrap_or_default());
    filed
}

/// Settles the open health rows of the game that no problem of this check
/// is of, printed or held back: one missed by two checks a minute or more
/// apart is set done, its problem gone (2026-11-26: trouble rows stayed
/// open after their checks said OK). A row a worker is on waits for it to
/// end, a row handed in to the train waits for the train, and a GitHub row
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
    let Ok(f) = queue_file(paths, game) else {
        return missing;
    };
    let _ = update_queue(&f, |q| {
        let names = row_names(
            q,
            &crate::mechanic::archive::read_archive(&paths.home, game),
        );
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
                || handed_in(&paths.home, r)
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

/// Every server heartbeat on the home (gp_mcp::steps::beat).
pub(crate) fn beats(home: &Path) -> Vec<Value> {
    fs::read_dir(gp_mcp::steps::loop_dir(home))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| gp_mcp::steps::is_beat_name(&e.file_name().to_string_lossy()))
        .filter_map(|e| fs::read(e.path()).ok())
        .filter_map(|b| serde_json::from_slice(&b).ok())
        .collect()
}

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
        let f = queue_file(&p, "made-up").unwrap();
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
        let f = queue_file(&p, "made-up").unwrap();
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
        let f = queue_file(&p, "made-up").unwrap();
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
        let q = read_queue(&queue_file(&p, "made-up").unwrap());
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
        let q = read_queue(&queue_file(&p, "made-up").unwrap());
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
        let f = queue_file(&p, "made-up").unwrap();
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
        let f = queue_file(&p, g).unwrap();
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

    /// A health row handed in to the train stays in line while its hand-in
    /// is there: its problem gone two checks doesn't set it done, and back
    /// again doesn't set it next, though its count goes on. A row already
    /// set done with its hand-in pending goes back in line, not next. Once
    /// the train has it, the problem gone settles it as before (row
    /// trouble-row-handed-in-reopened-by-its-trouble).
    #[test]
    fn a_handed_in_row_waits_for_its_train() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let g = "made-up";
        let lock = "gate.lock is held by process 12 with no step logged".to_owned();
        let none: &[String] = &[];
        let one = std::slice::from_ref(&lock);
        health_seen(&p, g, one, Some(none), 0);
        assert_eq!(health_seen(&p, g, one, Some(none), 61_000).len(), 1);
        let f = queue_file(&p, g).unwrap();
        let row = read_queue(&f)[0]["mechanic"].as_str().unwrap().to_owned();
        // Handed in: its files on the train, the row in line.
        let id = format!("0000000070000-{g}-{row}");
        let dir = crate::loop_train::train_dir(&p.home);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(format!("{id}.json")), "{}").unwrap();
        fs::write(dir.join(format!("{id}.patch")), "diff\n").unwrap();
        let mut q = read_queue(&f);
        q[0]["status"] = json!("in line");
        q[0]["train"] = json!({"id": id, "at_ms": 70_000});
        write_queue(&f, &q).unwrap();

        health_seen(&p, g, none, Some(none), 120_000);
        health_seen(&p, g, none, Some(none), 200_000);
        let q = read_queue(&f);
        assert_eq!(q[0]["status"], "in line", "gone, it waits for the train");
        assert!(q[0]["trouble"].get("gone_ms").is_none());

        let t = Trouble {
            game: g,
            kind: Kind::Health,
            what: &lock,
            from: "gp loop health",
        };
        let back = file(&p, &t, 300_000).unwrap();
        assert_eq!(back["came_back"], json!(false));
        let q = read_queue(&f);
        assert_eq!(q[0]["status"], "in line", "back, it still waits");
        assert_eq!(q[0]["trouble"]["count"], 2);
        assert_eq!(q[0]["trouble"]["last_ms"], 300_000);

        // Set done before this was so, its hand-in pending: back in line.
        let mut q = read_queue(&f);
        q[0]["status"] = json!("done");
        write_queue(&f, &q).unwrap();
        file(&p, &t, 400_000).unwrap();
        assert_eq!(read_queue(&f)[0]["status"], "in line");

        // The train took it (its files gone): gone two checks, it is done.
        fs::remove_file(dir.join(format!("{id}.json"))).unwrap();
        fs::remove_file(dir.join(format!("{id}.patch"))).unwrap();
        health_seen(&p, g, none, Some(none), 500_000);
        health_seen(&p, g, none, Some(none), 600_000);
        assert_eq!(read_queue(&f)[0]["status"], "done");
    }

    /// A tools trouble row filed while tools hand-ins wait for the train,
    /// or while tools rows for it are being built, is marked for the train
    /// (its worker hands in, raising no card); with nothing waiting it
    /// gates alone, a row about the gate or the train is never held, and
    /// every trouble row has a measure_needed (row
    /// trouble-rows-hand-in-while-a-train-is-building).
    #[test]
    fn a_trouble_row_filed_while_the_train_builds_goes_with_it() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let g = "rooftop";
        let f = queue_file(&p, g).unwrap();
        let file_it = |what: &str, kind: Kind, now: u64| {
            file(
                &p,
                &Trouble {
                    game: g,
                    kind,
                    what,
                    from: "made up",
                },
                now,
            )
            .unwrap()
        };
        let row_of = |v: &Value| {
            let name = v["row"].as_str().unwrap().to_owned();
            read_queue(&f)
                .into_iter()
                .find(|r| r["mechanic"] == json!(name))
                .unwrap()
        };
        let dir = crate::loop_train::train_dir(&p.home);
        fs::create_dir_all(&dir).unwrap();
        let hand_in = |id: &str, repo: &str| {
            let v = json!({"id": id, "game": g, "row": "other-work", "repo": repo, "at_ms": 1});
            fs::write(dir.join(format!("{id}.json")), v.to_string()).unwrap();
            fs::write(dir.join(format!("{id}.patch")), "diff\n").unwrap();
        };

        // Nothing waits: it gates alone, as before.
        let alone = file_it("the page polled a row that wasn't there", Kind::Page, 1000);
        let r = row_of(&alone);
        assert!(r.get("iterating").is_none(), "{r}");
        assert!(!crate::steps::for_the_train(&r));
        assert!(r["measure_needed"].as_str().is_some_and(|m| !m.is_empty()));
        assert!(!crate::steps::no_measure(&r));

        // A games hand-in alone doesn't hold a tools row.
        hand_in("0000000000001-rooftop-games-work", "games");
        let r = row_of(&file_it("a step ran with no worktree", Kind::Health, 2000));
        assert!(!crate::steps::for_the_train(&r), "{r}");

        // A tools hand-in waits: the new row goes with the train.
        hand_in("0000000000002-rooftop-other-work", "tools");
        let held = file_it(
            "rooftop is next and no worker has held it",
            Kind::Health,
            3000,
        );
        let r = row_of(&held);
        assert!(crate::steps::for_the_train(&r), "{r}");
        let w = r["iterating"].as_str().unwrap();
        assert!(
            w.starts_with(TRAIN_MARK) && w.contains("1 tools hand-in"),
            "{w}"
        );
        assert!(r["measure_needed"].is_string());

        // A row about the gate or the train is never held for it.
        for what in [
            "the tool gate stopped with its hook still running",
            "gp loop train sent every hand-in back: no tree",
            "Card a1b2c3 failed in the last hour: FAIL (fmt)",
        ] {
            let r = row_of(&file_it(what, Kind::Health, 4000));
            assert!(!crate::steps::for_the_train(&r), "{what}: {r}");
        }

        // A done row its trouble comes back to goes back marked; with
        // nothing waiting by then, the loop's mark comes off.
        let mut q = read_queue(&f);
        for r in q.iter_mut() {
            r["status"] = json!("done");
        }
        write_queue(&f, &q).unwrap();
        let back = file_it("the page polled a row that wasn't there", Kind::Page, 5000);
        assert_eq!(back["came_back"], json!(true));
        assert!(crate::steps::for_the_train(&row_of(&back)));
        fs::remove_file(dir.join("0000000000002-rooftop-other-work.patch")).unwrap();
        let mut q = read_queue(&f);
        for r in q.iter_mut() {
            r["status"] = json!("done");
        }
        write_queue(&f, &q).unwrap();
        let r = row_of(&file_it(
            "the page polled a row that wasn't there",
            Kind::Page,
            6000,
        ));
        assert!(r.get("iterating").is_none(), "{r}");

        // A tools row of a batch still being built holds it too, and a
        // person's own iterating words on a row are left as they are.
        let mut q = read_queue(&f);
        q.push(
            json!({"mechanic": "batch-work", "status": "next", "repo": "tools",
            "batch": "night", "iterating": "for the train: batch night"}),
        );
        for r in q.iter_mut().filter(|r| r["trouble"].is_object()) {
            r["iterating"] = json!("the owner tries it by hand");
            r["status"] = json!("done");
        }
        write_queue(&f, &q).unwrap();
        let r = row_of(&file_it("a worker's report was cut", Kind::Worker, 7000));
        let w = r["iterating"].as_str().unwrap();
        assert!(w.contains("1 tools row(s) for it were being built"), "{w}");
        let back = file_it("the page polled a row that wasn't there", Kind::Page, 8000);
        assert_eq!(back["came_back"], json!(true));
        assert_eq!(row_of(&back)["iterating"], "the owner tries it by hand");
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
        let f = queue_file(&p, g).unwrap();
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
        let f = queue_file(&p, g).unwrap();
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
        let f = queue_file(&p, g).unwrap();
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
