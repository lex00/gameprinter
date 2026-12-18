//! The person's yes, as a record a click made. When `gp_run` refuses a
//! command for want of the person's yes, it writes an ask here; the page
//! (gp serve's `/api/asks`) shows each open ask as a card with YES and NO
//! and writes the answer; a later `gp_run` of the same command with the
//! same arguments runs only on a recorded yes not yet used, and uses it.
//! The tool `next` lists the open asks in `waits_for_yes`.
//!
//! | File | What |
//! |---|---|
//! | `$GP_HOME/work/asks/ID.json` | One ask: `{id, command, argv, key, game, needs, says, line?, cost?, plan?, held?, made_ms, state, answered_ms?, words?, used_ms?}` with its format line, `format` `gp-card 1`, taken out when it is read; `line` is the card's first line where the command's words alone wouldn't tell its cards apart ([`line`]); state is `open`, `yes`, `no`, `running` (the runner runs it; `ran` says how far) or `used`. `patch` is the card's own copy of the file its `--patch` named ([`patch_copy`]); `came_back` {at_ms, said_ms, why} is on a card whose yes nothing ran, open again ([`reopen_unrun_yeses`]). `plan` is what a call that replaces data would change, from its plan; `held` is a change gp_run's net put back ([`crate::held`]); `words` is what the person wrote beside their answer. `short` is the card's short id, shown on it and taken wherever a card's id is ([`short_of`], [`resolve`]). A `no` has two marks of its own, set in the same write as the answer ([`answer_marked`]): `keep_going` (KEEP IT AND FIX THIS: nothing lands, the change is kept, and with the person's words the row goes back to a worker to fix them on top of it) and `not_needed` (NOT NEEDED ANY MORE: the card and its row are closed and no worker starts) |
//! | `$GP_HOME/work/asks/ID.patch` | The card's own copy of its patch, made with the ask, which its yes's run reads ([`run_argv`]): the worker's tree that wrote the patch can go and the card still lands |
//! | `$GP_HOME/work/serve/serve.json` | `{pid, port, games, started_ms}`: the gp serve that answers the cards for this home and the games checkout it serves, written when it starts and taken away once it has stopped ([`served`]); a gp serve on a build before 2026-12-17 wrote `{pid, port}` as `page.json` in the same folder, read when there is no serve.json and taken away when a gp serve starts |
//!
//!
//! A row's question to the person is an ask too, in the same folder and
//! format, with `of` `question` ([`question`]): one record for the row's
//! question wherever it shows (YOUR TURN, the pending page, `next`).
//! [`all`] lists the yes cards alone, [`every`] both.
//!
//! The yes guards against a careless agent, not a hostile one: a program
//! that can write the home can write a yes (PRODUCT-REVIEW.md, "the yes").

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use sha2::Digest as _;

use gp_theme::record_format::{self, Kind};

use crate::policy::Ask;

pub mod question;

/// How long an open ask waits for an answer before it no longer shows: a
/// week, so a card the loop raised while the person is away waits for
/// them (an hour lost the workers' results).
pub const OPEN_FOR_MS: u64 = 7 * 24 * 60 * 60 * 1000;
/// How long a yes holds before it is used.
pub const YES_FOR_MS: u64 = 30 * 60 * 1000;
/// How long a no stops the same command being asked again.
pub const NO_FOR_MS: u64 = 10 * 60 * 1000;

/// The variable naming the ask a yes's run is for: the loop's runner and
/// gp_run set it on the gp they run on the person's yes, so a command that
/// hands the yes on can name it (gp tool release sets GP_RELEASE_ASK from
/// it for scripts/release/person-only.sh; release-ask-has-no-card).
pub const ASK_ENV: &str = "GP_ASK";

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

pub fn dir(home: &Path) -> PathBuf {
    home.join("work").join("asks")
}

/// The record gp serve keeps of itself for this home: its pid, its port
/// and the games checkout it serves. Named serve.json since 2026-12-17, so
/// it is not taken for the web page's page.json (#175).
pub fn serve_file(home: &Path) -> PathBuf {
    home.join("work").join("serve").join("serve.json")
}

/// The name the record had before (`{pid, port}`), which a gp serve on an
/// older build still writes and runs with: read when there is no
/// serve.json, so that serve is still found until it restarts on a newer
/// build, which writes serve.json.
pub fn old_serve_file(home: &Path) -> PathBuf {
    home.join("work").join("serve").join("page.json")
}

/// The files [`served`] reads, in order: serve.json, else the older
/// page.json.
pub fn serve_files(home: &Path) -> [PathBuf; 2] {
    [serve_file(home), old_serve_file(home)]
}

/// The record of the gp serve running for this home (`{pid, port, games?}`),
/// when its process is alive: serve.json, or with none the older page.json
/// a gp serve on an older build writes.
///
/// A record whose pid is gone is no server, and so is one whose pid is a
/// later process's (the record's `started_ms` is before that process
/// began): gp serve takes its record away when it stops, but one killed
/// outright leaves it (GitHub issue 293).
pub fn served(home: &Path) -> Option<Value> {
    let f = serve_files(home).into_iter().find(|f| f.is_file())?;
    let v: Value = serde_json::from_str(&std::fs::read_to_string(f).ok()?).ok()?;
    let pid = v["pid"].as_u64()?;
    // As proc::alive_since, with the start time read only for a live pid
    // and kept a while ([`start_of`]).
    let live = alive(pid)
        && v["started_ms"]
            .as_u64()
            .is_none_or(|at| start_of(pid).is_none_or(|s| s <= at + 1000));
    live.then_some(v)
}

/// How long [`start_of`] keeps a process's start time.
const START_KEPT: std::time::Duration = std::time::Duration::from_secs(2);

/// The start times [`start_of`] read, by pid, with when it read each.
static STARTS: std::sync::Mutex<Vec<(u64, std::time::Instant, Option<u64>)>> =
    std::sync::Mutex::new(Vec::new());

/// When process `pid` started ([`crate::proc::started_ms`]), kept for
/// [`START_KEPT`]: reading it starts `ps` and `date`, and [`served`] is
/// asked on every tool call and every search for the games checkout
/// (GitHub issue 293). This process's own start never changes, so it is
/// kept for good. A pid given to a new process within the two seconds is
/// read as the old one's until then.
fn start_of(pid: u64) -> Option<u64> {
    let me = u64::from(std::process::id());
    let now = std::time::Instant::now();
    let mut kept = STARTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    kept.retain(|(p, at, _)| *p == me || now.duration_since(*at) < START_KEPT);
    if let Some((_, _, s)) = kept.iter().find(|(p, _, _)| *p == pid) {
        return *s;
    }
    drop(kept);
    let s = crate::proc::started_ms(pid);
    STARTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push((pid, now, s));
    s
}

/// The port of the gp serve running for this home, from its record.
pub fn served_port(home: &Path) -> Option<u16> {
    served(home)?["port"]
        .as_u64()
        .filter(|p| *p > 0)
        .and_then(|p| u16::try_from(p).ok())
}

/// The games checkout the gp serve running for this home serves, from its
/// record (a gp serve on an older build records none).
pub fn served_games(home: &Path) -> Option<PathBuf> {
    served(home)?["games"]
        .as_str()
        .filter(|g| !g.is_empty())
        .map(PathBuf::from)
}

/// Whether a process is running.
pub fn alive(pid: u64) -> bool {
    crate::proc::alive(pid)
}

/// Whether a gp serve is running for this home, so the person has a page
/// to answer on.
pub fn page_served(home: &Path) -> bool {
    served(home).is_some()
}

/// Written by gp serve when it starts: this process, its port and the games
/// checkout it serves, in serve.json ([`served`]).
pub fn mark_served(home: &Path, port: u16, games: Option<&Path>) -> std::io::Result<()> {
    let f = serve_file(home);
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d)?;
    }
    std::fs::write(
        f,
        json!({
            "pid": std::process::id(),
            "port": port,
            "games": games.map(|g| g.to_string_lossy().into_owned()),
            "started_ms": now_ms(),
        })
        .to_string(),
    )?;
    // An older build's page.json is no server now: it named a pid and a
    // port after its gp serve had stopped (GitHub issue 293).
    let _ = std::fs::remove_file(old_serve_file(home));
    Ok(())
}

/// Taken by gp serve as it stops: its record, when the record names this
/// process. A record of another process is left.
pub fn unmark_served(home: &Path) {
    let f = serve_file(home);
    let ours = std::fs::read_to_string(&f)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|v| v["pid"].as_u64() == Some(u64::from(std::process::id())));
    if ours {
        let _ = std::fs::remove_file(f);
    }
}

/// [`mark_served`] with no games checkout: a page that answers cards only.
pub fn mark_page_served(home: &Path, port: u16) -> std::io::Result<()> {
    mark_served(home, port, None)
}

/// The key of one exact call: the command and its arguments as gp gets
/// them.
pub fn key(command: &str, argv: &[String]) -> String {
    let mut h = sha2::Sha256::new();
    h.update(command.as_bytes());
    for a in argv {
        h.update([0u8]);
        h.update(a.as_bytes());
    }
    h.finalize()
        .iter()
        .take(12)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A game's folder name: letters, digits, `-` and `_`.
pub fn game_ok(g: &str) -> bool {
    !g.is_empty()
        && g.len() <= 64
        && g.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn id_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn file(home: &Path, id: &str) -> Option<PathBuf> {
    id_ok(id).then(|| dir(home).join(format!("{id}.json")))
}

/// One ask by its id.
/// Its `format` line is taken out (gp_theme::record_format: none is
/// version 1); one this gp does not read makes it none, said on stderr.
pub fn read(home: &Path, id: &str) -> Option<Value> {
    let t = std::fs::read_to_string(file(home, id)?).ok()?;
    lined(id, serde_json::from_str(&t).ok()?)
}

/// A card as read, its format line checked and taken out.
fn lined(id: &str, mut v: Value) -> Option<Value> {
    match record_format::take(Kind::Card, &mut v) {
        Ok(_) => Some(v),
        Err(e) => {
            eprintln!("ask {id}: {e}");
            None
        }
    }
}

fn write(home: &Path, v: &Value) -> Result<(), String> {
    let id = v["id"].as_str().unwrap_or_default();
    let f = file(home, id).ok_or_else(|| format!("{id:?} isn't an ask's id"))?;
    std::fs::create_dir_all(dir(home)).map_err(|e| format!("making the asks' folder: {e}"))?;
    let tmp = f.with_extension("partial");
    let mut v = v.clone();
    record_format::stamp(Kind::Card, &mut v);
    std::fs::write(&tmp, serde_json::to_string_pretty(&v).expect("JSON"))
        .and_then(|()| std::fs::rename(&tmp, &f))
        .map_err(|e| format!("writing {}: {e}", f.display()))
}

/// The one way an ask that is there changes: takes the lock beside its
/// file (an flock on `ID.lock`, which [`all`] doesn't list), reads it, runs
/// `change` on it and writes it back through a temp file and a rename. An
/// error from `change` writes nothing. The page's answer, the runner's
/// claim and its marks can't then write over each other.
pub fn update<R>(
    home: &Path,
    id: &str,
    change: impl FnOnce(&mut Value) -> Result<R, String>,
) -> Result<R, String> {
    let f = file(home, id).ok_or_else(|| format!("{id:?} isn't an ask's id"))?;
    if !f.is_file() {
        return Err(format!("there's no ask {id}"));
    }
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(f.with_extension("lock"))
        .map_err(|e| format!("opening the lock of ask {id}: {e}"))?;
    lock.lock().map_err(|e| format!("locking ask {id}: {e}"))?;
    let mut v =
        read(home, id).ok_or_else(|| format!("ask {id} doesn't parse; it is left as it is"))?;
    let was = v.clone();
    let r = change(&mut v)?;
    if v != was {
        write(home, &v)?;
    }
    Ok(r)
}

/// Every yes card, newest first: every ask but the questions of rows
/// ([`question`]), which have no command to run and no yes.
pub fn all(home: &Path) -> Vec<Value> {
    every(home)
        .into_iter()
        .filter(|v| !question::is_question(v))
        .collect()
}

/// Every ask, the yes cards and the rows' questions, newest first.
pub fn every(home: &Path) -> Vec<Value> {
    let mut out: Vec<Value> = std::fs::read_dir(dir(home))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|t| serde_json::from_str::<Value>(&t).ok())
        .filter_map(|v| {
            let id = v["id"].as_str().unwrap_or_default().to_owned();
            lined(&id, v)
        })
        .collect();
    out.sort_by_key(|v| std::cmp::Reverse(v["made_ms"].as_u64().unwrap_or(0)));
    out
}

/// Whether an ask still waits for the person. A card whose yes nothing ran
/// ([`reopen_unrun_yeses`]) waits its week from when it came back.
pub fn is_open(v: &Value, now: u64) -> bool {
    let since = v["made_ms"]
        .as_u64()
        .unwrap_or(0)
        .max(v["came_back"]["at_ms"].as_u64().unwrap_or(0));
    v["state"] == json!("open") && now.saturating_sub(since) < OPEN_FOR_MS
}

/// Whether an ask holds a yes not yet used and not too old. A yes the
/// runner holds until the cards it stands on land (`after_held_ms`, a gate
/// with `--after`) is as old as the runner's last look at those cards.
pub fn is_yes(v: &Value, now: u64) -> bool {
    v["state"] == json!("yes") && now.saturating_sub(yes_seen_ms(v)) < YES_FOR_MS
}

/// When a yes was last known to be in hand: the person's answer, the
/// runner's last look at the cards it stands on (`after_held_ms`, renewed
/// each pass while it holds it), the end of the minute a put-back yes
/// waits (`kept_until_ms`) or the end of the while a pose approval's card
/// is held for the approvals after it (`settles_ms`), whichever is latest.
pub fn yes_seen_ms(v: &Value) -> u64 {
    v["answered_ms"]
        .as_u64()
        .unwrap_or(0)
        .max(v["after_held_ms"].as_u64().unwrap_or(0))
        .max(v["kept_until_ms"].as_u64().unwrap_or(0))
        .max(v["settles_ms"].as_u64().unwrap_or(0))
}

/// How many times a yes whose gate failed for a cause outside its patch
/// is put back and run again before the failure uses it.
pub const KEPT_TRIES: u64 = 3;

/// How long after such a failure the runner runs the yes again.
pub const KEPT_WAIT_MS: u64 = 60 * 1000;

/// The words that end a gate's FAIL (ready) when the checkout it lands in
/// holds uncommitted changes to files its patch changes too (gp-cli's
/// gate::checkout_in_the_way says them).
pub const CHECKOUT_IN_THE_WAY: &str =
    "which the patch changes too: git merge --ff-only would refuse to land it there";

/// How many times a yes that couldn't land is put back, by why it couldn't
/// ([`not_the_patch`]): [`KEPT_TRIES`], or a day of minutes when the
/// checkout holds uncommitted changes to the patch's files. Those are the
/// person's work in progress, which they commit or set aside when they are
/// done, and the gate's dry run promised the landing waits for them (row
/// trouble-card-failed-in-the-last-hour-users-alex-981dc2: a pose
/// approval's yes was used up four minutes into an edit of a theme file).
pub fn kept_tries(why: &str) -> u64 {
    if why.contains(CHECKOUT_IN_THE_WAY) {
        24 * 60
    } else {
        KEPT_TRIES
    }
}

/// Whether a yes put back after a failure outside its patch ([`keep_yes`])
/// still waits its minute before the runner runs it again.
pub fn kept_waits(v: &Value, now: u64) -> bool {
    v["kept_until_ms"].as_u64().is_some_and(|t| now < t)
}

/// Why a gate's run failed for a cause outside its patch, from its JSON
/// output (`not_the_patch` with its `why`: a lock in the gate's tree, a
/// checkout with edits to the patch's files, a landing git refused, a tip
/// that kept moving); None for any other run, a failed check among them.
pub fn not_the_patch(out: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(out).ok()?;
    (v["not_the_patch"] == json!(true)).then(|| {
        v["why"]
            .as_str()
            .unwrap_or("the gate couldn't land it")
            .to_owned()
    })
}

/// Puts a yes back after its run failed for a cause outside its patch
/// (`why`): state `yes` again, its count in `kept`, why in `kept_why`, and
/// the runner runs it again from `kept_until_ms`, [`KEPT_WAIT_MS`] on. Ok
/// (false), writing nothing, once it was put back [`kept_tries`] times: the
/// failure then uses it, as any other does.
pub fn keep_yes(home: &Path, id: &str, why: &str) -> Result<bool, String> {
    update(home, id, |v| {
        let n = v["kept"].as_u64().unwrap_or(0);
        if n >= kept_tries(why) {
            return Ok(false);
        }
        v["state"] = json!("yes");
        v["kept"] = json!(n + 1);
        v["kept_why"] = json!(why);
        v["kept_until_ms"] = json!(now_ms() + KEPT_WAIT_MS);
        if let Some(o) = v.as_object_mut() {
            o.remove("ran");
            o.remove("used_ms");
        }
        Ok(true)
    })
}

/// The asks a person may still answer, and the yeses not yet used: what
/// the page shows and `next` lists.
pub fn pending(home: &Path) -> Vec<Value> {
    let now = now_ms();
    all(home)
        .into_iter()
        .filter(|v| is_open(v, now) || is_yes(v, now))
        .collect()
}

/// What the person answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
}

/// Whether an ask for `command` lands a change: a model gate (a game) or a
/// tool gate (Game Printer itself). Its card's buttons say what they do
/// ([`buttons`]).
pub fn is_gate(command: &str) -> bool {
    matches!(command, "model gate" | "tool gate")
}

/// One button of an open card: the word on it, the answer it sends to
/// POST /api/asks/ID (`yes`, `no`, `fix`: KEEP IT AND FIX THIS, or
/// `not_needed`: NOT NEEDED ANY MORE) and what it does, for its title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    pub word: String,
    pub answer: &'static str,
    pub title: &'static str,
}

/// The kind of card `a` is, as its top line says it: POSE (a pose
/// approval's landing, `approval`), GAME CHANGE (a model gate), TOOLS
/// CHANGE (a tool gate), TRAIN (the train of handed-in patches), PAID
/// PICTURES (a theme generate), else its command in capitals.
pub fn kind_of(a: &Value) -> String {
    let command = a["command"].as_str().unwrap_or("");
    if command == "model gate" && a["approval"].is_object() {
        return "POSE".to_owned();
    }
    kind(command)
}

/// [`kind_of`] from the command alone.
pub fn kind(command: &str) -> String {
    match command {
        "model gate" => "GAME CHANGE".to_owned(),
        "tool gate" => "TOOLS CHANGE".to_owned(),
        "loop train" => "TRAIN".to_owned(),
        "theme generate" => "PAID PICTURES".to_owned(),
        "" => "YOUR YES".to_owned(),
        c => c.to_uppercase(),
    }
}

/// The word on the yes of a card of `kind`: it says what the yes does.
fn yes_word(kind: &str) -> &'static str {
    match kind {
        "POSE" => "YES, USE IT",
        "GAME CHANGE" | "TOOLS CHANGE" => "YES, LAND IT",
        "TRAIN" => "YES, LAND THEM",
        _ => "YES",
    }
}

/// The buttons of an open card for `command`, in the order the page shows
/// them: the two primary answers, YES (worded for the kind: YES, LAND IT on
/// a gate's card) and NO, then the quieter two, KEEP IT AND FIX THIS and
/// NOT NEEDED ANY MORE. The page draws them (gp serve's `/api/asks` gives
/// them with each ask, [`buttons_json`]) and every word gp says about a
/// card names them from here ([`button_words`]), so the two can't drift
/// apart (gate-card-words-name-its-buttons). The owner, 2026-12-01: a card
/// had no answer for "I already fixed this" and DON'T LAND IT YET with a
/// fault in words led nowhere (GitHub issue 85).
pub fn buttons(command: &str) -> Vec<Button> {
    buttons_for(&kind(command))
}

fn buttons_for(kind: &str) -> Vec<Button> {
    let gate = matches!(kind, "POSE" | "GAME CHANGE" | "TOOLS CHANGE" | "TRAIN");
    vec![
        Button {
            word: yes_word(kind).to_owned(),
            answer: "yes",
            title: if gate {
                "Run the checks and land it on main: other landings wait behind it"
            } else {
                "Let your agent do this, once"
            },
        },
        Button {
            word: "NO".into(),
            answer: "no",
            title: "Nothing is done and the change is dropped; with words, its row goes back to its worker to do it again as you say",
        },
        Button {
            word: "KEEP IT AND FIX THIS".into(),
            answer: "fix",
            title: "Nothing lands and the change is kept: a worker takes up what you write, on top of it",
        },
        Button {
            word: "NOT NEEDED ANY MORE".into(),
            answer: "not_needed",
            title: "Closes the card and its row with your words. Nothing lands and no worker starts",
        },
    ]
}

/// The buttons of card `a` as JSON, `[{word, answer, title}]`, for the
/// page: [`buttons`] with the yes worded for the card's own kind
/// ([`kind_of`]: a pose's is YES, USE IT).
pub fn buttons_json(a: &Value) -> Value {
    Value::Array(
        buttons_for(&kind_of(a))
            .into_iter()
            .map(|b| json!({"word": b.word, "answer": b.answer, "title": b.title}))
            .collect(),
    )
}

/// The words on a card's buttons for `command`, in a sentence: "YES and
/// NO, with KEEP IT AND FIX THIS and NOT NEEDED ANY MORE under them" (a
/// gate's yes is YES, LAND IT), with `last` between each pair.
pub fn button_words(command: &str, last: &str) -> String {
    let w: Vec<String> = buttons(command).into_iter().map(|b| b.word).collect();
    format!(
        "{} {last} {}, with {} {last} {} under them",
        w[0], w[1], w[2], w[3]
    )
}

/// The page's YES or NO on an open ask.
pub fn answer(home: &Path, id: &str, a: Answer) -> Result<Value, String> {
    answer_with(home, id, a, "")
}

/// The longest the person's words on a card are kept, in characters.
pub const WORDS_MAX: usize = 2000;

/// [`answer`] with the person's words beside it (`words`, kept on the ask
/// when there are any): what is wrong with what the card showed, or what to
/// keep in mind with a yes.
pub fn answer_with(home: &Path, id: &str, a: Answer, words: &str) -> Result<Value, String> {
    answer_marked(home, id, a, words, &[])
}

/// The mark of a NO that keeps the change (KEEP IT AND FIX THIS).
pub const KEEP_GOING: &str = "keep_going";
/// The mark of a NO that closes the card and its row (NOT NEEDED ANY MORE).
pub const NOT_NEEDED: &str = "not_needed";

/// [`answer_with`], with `marks` set on the ask in the same write as the
/// answer: what kind of NO it is ([`KEEP_GOING`], [`NOT_NEEDED`],
/// `duplicate_of`). The marks were written after the answer, in a second
/// write, and the runner could settle the row between the two as a plain
/// NO, which sends it back to a worker: for NOT NEEDED ANY MORE that is
/// the opposite of what the button says.
pub fn answer_marked(
    home: &Path,
    id: &str,
    a: Answer,
    words: &str,
    marks: &[(&str, Value)],
) -> Result<Value, String> {
    update(home, id, |v| {
        if !is_open(v, now_ms()) {
            return Err(format!(
                "this card was answered already, or is too old ({})",
                v["state"].as_str().unwrap_or("?")
            ));
        }
        let words: String = words.trim().chars().take(WORDS_MAX).collect();
        if !words.is_empty() {
            v["words"] = json!(words);
        }
        v["state"] = json!(match a {
            Answer::Yes => "yes",
            Answer::No => "no",
        });
        v["answered_ms"] = json!(now_ms());
        for (k, mark) in marks {
            v[*k] = mark.clone();
        }
        // Answered again after its yes came back unrun: it no longer says so.
        if let Some(o) = v.as_object_mut() {
            o.remove("came_back");
        }
        Ok(v.clone())
    })
}

/// Whether the person closed card `a` as not needed any more.
pub fn is_not_needed(a: &Value) -> bool {
    a["state"] == json!("no") && a[NOT_NEEDED] == json!(true)
}

/// The words the person wrote with KEEP IT AND FIX THIS on card `a`: what
/// to fix on top of the kept change. None for any other answer, and for a
/// kept card with no words (one answered before the button asked for them).
pub fn fix_words(a: &Value) -> Option<&str> {
    if a["state"] != json!("no") || a[KEEP_GOING] != json!(true) {
        return None;
    }
    a["words"].as_str().map(str::trim).filter(|w| !w.is_empty())
}

/// The letters and digits of a card's short id: none that reads as another
/// (no 0 or O, no 1, I or L).
const SHORT_CHARS: &[u8] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";
/// How long a short id is, unless another card in play has the same.
pub const SHORT_LEN: usize = 4;
/// The longest a short id grows on a clash.
const SHORT_MAX: usize = 16;

/// The first `n` characters of the code of ask `id`: made from the id's
/// hash, so the same id always gives the same code, and a longer code
/// starts with the shorter.
pub fn short_code(id: &str, n: usize) -> String {
    sha2::Sha256::digest(id.as_bytes())
        .iter()
        .take(n.min(SHORT_MAX))
        .map(|b| SHORT_CHARS[usize::from(*b) % SHORT_CHARS.len()] as char)
        .collect()
}

/// The shortest code of `id`, from [`SHORT_LEN`] characters, that `taken`
/// doesn't hold.
fn free_short(id: &str, taken: impl Fn(&str) -> bool) -> String {
    (SHORT_LEN..SHORT_MAX)
        .map(|n| short_code(id, n))
        .find(|s| !taken(s))
        .unwrap_or_else(|| short_code(id, SHORT_MAX))
}

/// A card's short id, such as K7Q2: what the page shows on it and what the
/// person and an agent call it by ("card K7Q2"). The one [`make`] kept on
/// the ask (`short`), else the first [`SHORT_LEN`] characters of its code
/// (a card made before cards had one). The owner, 2026-12-01: a card had
/// no visible name, so they described it by its question and the session
/// guessed which one that was (GitHub issue 85).
pub fn short_of(a: &Value) -> String {
    match a["short"].as_str() {
        Some(s) if !s.is_empty() => s.to_owned(),
        _ => short_code(a["id"].as_str().unwrap_or(""), SHORT_LEN),
    }
}

/// Whether a card is in play: it waits for the person's answer, holds
/// their yes or runs on it.
pub fn in_play(a: &Value, now: u64) -> bool {
    is_open(a, now) || is_yes(a, now) || a["state"] == json!("running")
}

/// `cards` with each one's `short` set, no two alike: a card keeps the one
/// it was made with; one made before cards had short ids gets its code,
/// longer where another card of the list has the same (the older keeps the
/// shorter).
pub fn with_shorts(mut cards: Vec<Value>) -> Vec<Value> {
    let mut order: Vec<usize> = (0..cards.len()).collect();
    order.sort_by_key(|&i| {
        let c = &cards[i];
        (
            c["short"].as_str().is_none_or(str::is_empty),
            c["made_ms"].as_u64().unwrap_or(0),
            c["id"].as_str().unwrap_or("").to_owned(),
        )
    });
    let mut taken = std::collections::BTreeSet::new();
    for i in order {
        let s = match cards[i]["short"].as_str() {
            Some(s) if !s.is_empty() => s.to_owned(),
            _ => free_short(cards[i]["id"].as_str().unwrap_or(""), |s| taken.contains(s)),
        };
        taken.insert(s.clone());
        cards[i]["short"] = json!(s);
    }
    cards
}

/// The id of the card `word` names: an ask's own id, or a card's short id
/// in capitals or not ([`short_of`]; more of its code names it too). Among
/// cards with the same short id the one in play is meant, else the newest.
/// Err, in words, when no card has it or two cards in play do.
pub fn resolve(home: &Path, word: &str) -> Result<String, String> {
    let word = word.trim();
    if read(home, word).is_some() {
        return Ok(word.to_owned());
    }
    let w = word.to_ascii_uppercase();
    let none = || format!("there's no card {word}");
    if w.len() < SHORT_LEN || !w.bytes().all(|b| SHORT_CHARS.contains(&b)) {
        return Err(none());
    }
    let now = now_ms();
    let id_of = |v: &Value| v["id"].as_str().unwrap_or("").to_owned();
    let (live, rest): (Vec<Value>, Vec<Value>) =
        all(home).into_iter().partition(|v| in_play(v, now));
    // As the page shows them: no two cards in play share a short id there.
    let live = with_shorts(live);
    let named = |v: &&Value| v["short"].as_str() == Some(w.as_str()) || short_of(v) == w;
    let longer = |v: &&Value| short_code(v["id"].as_str().unwrap_or(""), SHORT_MAX).starts_with(&w);
    let mut found: Vec<&Value> = live.iter().filter(named).collect();
    if found.is_empty() {
        found = live.iter().filter(longer).collect();
    }
    match found.as_slice() {
        [one] => return Ok(id_of(one)),
        [] => {}
        many => {
            return Err(format!(
                "card {w} names {} cards in play ({}): say one by its whole id",
                many.len(),
                many.iter().map(|v| id_of(v)).collect::<Vec<_>>().join(", ")
            ));
        }
    }
    // None in play: the newest that had it (`all` is newest first).
    rest.iter()
        .find(|v| named(v) || longer(v))
        .map(id_of)
        .ok_or_else(none)
}

/// [`resolve`] where the caller says its own "no such card": `word` itself
/// when it names none.
pub fn resolve_or(home: &Path, word: &str) -> String {
    resolve(home, word).unwrap_or_else(|_| word.trim().to_owned())
}

/// Why a card whose yes nothing ran is open again, said on the card.
pub const CAME_BACK: &str = "Your yes to this was not run. A yes holds for 30 minutes, and in that time nothing took it up: the loop's runner was off, gp serve was not running, or the agent that asked never called for it. Nothing was done. Answer it again to run it now.";

/// Each yes nothing ran within [`YES_FOR_MS`] comes back as an open card
/// that says why (`came_back` {at_ms, said_ms, why: [`CAME_BACK`]}), for
/// the person to answer again. Before, such a yes stopped showing and was
/// dropped with no word (GitHub issue 85). Returns the ids that came back.
///
/// Only an ask in state `yes` is looked at, and its age is counted from
/// [`yes_seen_ms`]. So none of these is "nobody ran it": a yes the runner
/// took is `running` from its claim, however long its gate then stands in
/// line for a lock or runs (5 to 40 minutes, a train longer); a yes the
/// runner holds for the cards it stands on (`after_held_ms`) is renewed on
/// each of its passes; one put back after a failure outside its patch
/// waits a minute (`kept_until_ms`). What is left is a yes with no runner
/// and no agent's call for half an hour.
pub fn reopen_unrun_yeses(home: &Path) -> Vec<String> {
    let now = now_ms();
    let unrun = |v: &Value| {
        v["state"] == json!("yes")
            && v["ran"].is_null()
            && now.saturating_sub(yes_seen_ms(v)) >= YES_FOR_MS
    };
    let mut out = Vec::new();
    for v in all(home) {
        if !unrun(&v) {
            continue;
        }
        let id = v["id"].as_str().unwrap_or("").to_owned();
        // Read again under the card's lock: a yes taken since is left.
        let back = update(home, &id, |v| {
            if !unrun(v) {
                return Err(format!("ask {id} was taken up"));
            }
            let said = v["answered_ms"].clone();
            v["state"] = json!("open");
            v["came_back"] = json!({"at_ms": now, "said_ms": said, "why": CAME_BACK});
            if let Some(o) = v.as_object_mut() {
                // Who said the yes and what kept it alive go with it; the
                // person's words beside it stay on the card.
                for k in [
                    "answered_ms",
                    "answered_by",
                    "answered_why",
                    "after_held_ms",
                    "after_waits",
                    "kept_until_ms",
                    "settles_ms",
                ] {
                    o.remove(k);
                }
            }
            Ok(())
        });
        if back.is_ok() {
            out.push(id);
        }
    }
    out
}

/// What the runner finds for a call that needs a yes.
#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    /// A yes for this exact call, now used: run it.
    Yes(Value),
    /// The person said no to it lately.
    No(Value),
    /// It waits for the person's answer.
    Open(Value),
    /// The ask named is for another command or other arguments.
    Other(Value),
    /// Nothing yet.
    None,
}

/// Looks for the person's answer to a call with this key, by `id` when the
/// agent names an ask; a yes found is marked used, so it runs once.
pub fn find(home: &Path, id: Option<&str>, key: &str) -> Found {
    let now = now_ms();
    let candidates: Vec<Value> = match id {
        Some(id) => match read(home, id) {
            Some(v) if v["key"] != json!(key) => return Found::Other(v),
            Some(v) => vec![v],
            None => Vec::new(),
        },
        None => all(home)
            .into_iter()
            .filter(|v| v["key"] == json!(key))
            .collect(),
    };
    if let Some(c) = candidates.iter().find(|v| is_yes(v, now)) {
        // Used under the card's lock, so a yes the runner claimed since is
        // not used twice.
        let used = update(home, c["id"].as_str().unwrap_or_default(), |v| {
            if !is_yes(v, now) {
                return Err("used already".to_owned());
            }
            v["state"] = json!("used");
            v["used_ms"] = json!(now);
            Ok(v.clone())
        });
        if let Ok(v) = used {
            return Found::Yes(v);
        }
    }
    if let Some(v) = candidates.iter().find(|v| is_open(v, now)) {
        return Found::Open(v.clone());
    }
    if let Some(v) = candidates.iter().find(|v| {
        v["state"] == json!("no")
            && (id.is_some()
                || now.saturating_sub(v["answered_ms"].as_u64().unwrap_or(0)) < NO_FOR_MS)
    }) {
        return Found::No(v.clone());
    }
    Found::None
}

/// A new open ask.
pub struct New<'a> {
    pub command: &'a str,
    pub argv: &'a [String],
    pub values: &'a [(String, String)],
    pub about: &'a str,
    pub needs: Ask,
    pub cost: Option<String>,
    /// What the call would change of data already in the person's games,
    /// from its plan: `{says: [..], hash}`. Its words go on the card.
    pub plan: Option<Value>,
    /// A change gp_run's net held (`crate::held`): the ask's key is then
    /// [`held_key`]'s and the card says `held_says`.
    pub held: Option<(Value, String)>,
    /// The loop's step the call cited (gp_run's `step`), so the page can
    /// show the card with the quest-log row the step works on.
    pub step: Option<&'a str>,
}

/// The key of a change the net held for one exact call, apart from the
/// call's own asks.
pub fn held_key(command: &str, argv: &[String]) -> String {
    key(&format!("{command} (held)"), argv)
}

/// Marks an open ask used, when the call it asks for goes ahead on the
/// agent's confirmed_by_person with no page open.
pub fn mark_used(home: &Path, v: &Value) -> Result<(), String> {
    update(home, v["id"].as_str().unwrap_or_default(), |v| {
        v["state"] = json!("used");
        v["used_ms"] = json!(now_ms());
        Ok(())
    })
}

/// How long a call the runner ran on a yes still shows on the page once
/// it finished (the page itself drops it sooner).
pub const RAN_SHOWS_MS: u64 = 15 * 60 * 1000;

/// How long a run the runner started still shows as running with no end:
/// longer than a gate's time limit, so a run that died doesn't stay.
pub const RUNNING_SHOWS_MS: u64 = 2 * 60 * 60 * 1000;

/// How many times a yes's run may be cut off and run again before it
/// counts as failed.
pub const CUT_OFF_TRIES: u64 = 3;

/// Takes a yes for the loop's runner to run itself: state `running`, with
/// `ran` {state: "running", at_ms, pid}, so the yes runs once and gp_run's
/// later call with it finds what the runner did. The yes is used only
/// when the run ends ([`set_ran`]); a run its server stopped in is found
/// by the next one ([`end_dead_runs`]). None when it isn't a yes still to
/// use, or puts a held change back (gp_run's own road).
pub fn claim_for_runner(home: &Path, id: &str) -> Option<Value> {
    // Under the card's lock: two runners (or a runner and the page) that
    // both see the yes claim it once between them.
    update(home, id, |v| {
        if !is_yes(v, now_ms()) || v.get("held").is_some_and(|h| !h.is_null()) {
            return Ok(None);
        }
        let now = now_ms();
        v["state"] = json!("running");
        v["ran"] =
            json!({"by": "runner", "state": "running", "at_ms": now, "pid": std::process::id()});
        Ok(Some(v.clone()))
    })
    .ok()
    .flatten()
}

/// The files the runner's run of ask `id` writes its output and errors
/// to, beside the ask, so a run that outlives its server leaves its words
/// for the next one.
pub fn run_files(home: &Path, id: &str) -> (PathBuf, PathBuf) {
    let d = dir(home);
    (d.join(format!("{id}.out")), d.join(format!("{id}.err")))
}

/// The pid of the command the runner started for a yes (`ran.child`), so
/// a server that starts after this one stopped can wait for it.
pub fn set_child(home: &Path, id: &str, pid: u32) -> Result<(), String> {
    // When it started, so a later look can tell it from another process
    // given its pid once it has ended ([`child_runs`]).
    let started = crate::proc::started_ms(u64::from(pid));
    update(home, id, |v| {
        v["ran"]["child"] = json!(pid);
        if let Some(s) = started {
            v["ran"]["child_started_ms"] = json!(s);
        }
        Ok(())
    })
}

/// Whether the command the runner started for a yes (`ran.child`) still
/// runs: its pid is a live process, and that process started when the
/// command did (`ran.child_started_ms`, when [`set_child`] could tell), so
/// another process that got the pid later doesn't keep the card running.
fn child_runs(ran: &Value) -> bool {
    let Some(pid) = ran["child"].as_u64() else {
        return false;
    };
    if !crate::proc::alive(pid) {
        return false;
    }
    match ran["child_started_ms"].as_u64() {
        Some(s) => crate::proc::started_ms(pid).is_none_or(|now| now == s),
        None => true,
    }
}

/// What a run of a yes came to from its output, with its last lines: `ok`
/// is whether it exited 0, None when no one saw it exit (a run that
/// outlived its server), and then only its JSON says.
pub fn outcome(ok: Option<bool>, out: &[u8], err: &[u8]) -> (&'static str, Vec<String>) {
    let v: Value = serde_json::from_slice(out).unwrap_or(Value::Null);
    let mut lines: Vec<String> = v["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|l| l.as_str().map(str::to_owned))
        .collect();
    if lines.is_empty() {
        lines = String::from_utf8_lossy(err)
            .lines()
            .chain(String::from_utf8_lossy(out).lines())
            .filter(|l| !l.trim().is_empty())
            .map(str::to_owned)
            .collect();
    }
    let keep = lines.len().saturating_sub(6);
    let lines = lines.split_off(keep);
    let failed = match ok {
        Some(ok) => !ok,
        None => v["error"].is_string() || v["ok"] == json!(false),
    };
    let state = if failed || v["verdict"] == json!("FAIL") {
        "failed"
    } else if v["landed"].is_string() {
        "landed"
    } else {
        "passed"
    };
    (state, lines)
}

/// Why a run [`end_dead_runs`] ended failed: its card and its row say it.
const DIED: &str = "its run was cut off: gp serve stopped while it ran";

/// The runner's runs of a yes that a server stopped in before their result
/// was written (gp serve stopped, or moved onto a new build, while one
/// ran): each ask left `running` that `live` doesn't name, whose server
/// (`ran.pid`) is gone or is this one. A command it started that still
/// runs (`ran.child`, [`child_runs`]) is waited for however long it takes,
/// and never queued a second time: a train or a gate standing in line can
/// run past [`RUNNING_SHOWS_MS`], and its yes put back then started a
/// second run that failed on the first one's lock, marked the card failed
/// and deleted the first one's output (GitHub issue 85). One that
/// ended with its whole JSON in its [`run_files`] ends the card as that
/// says. Else the run was cut off, and the yes is a yes again for the
/// runner to run again (yes-survives-restart); once it was cut off
/// [`CUT_OFF_TRIES`] times it fails with why, ended when it started, so
/// its quest-log row goes back to next. Returns the ids it settled.
pub fn end_dead_runs(home: &Path, live: impl Fn(&str) -> bool) -> Vec<String> {
    let me = u64::from(std::process::id());
    let now = now_ms();
    let mut out = Vec::new();
    for v in all(home) {
        let id = v["id"].as_str().unwrap_or("").to_owned();
        let ran = &v["ran"];
        if ran["by"] != json!("runner")
            || ran["state"] != json!("running")
            || !ran["done_ms"].is_null()
            || live(&id)
        {
            continue;
        }
        if ran["pid"]
            .as_u64()
            .is_some_and(|p| p != me && crate::proc::alive(p))
        {
            continue;
        }
        let at = ran["at_ms"].as_u64().unwrap_or(0);
        if child_runs(ran) {
            continue;
        }
        let (out_f, err_f) = run_files(home, &id);
        let said = std::fs::read(&out_f).unwrap_or_default();
        let ended = serde_json::from_slice::<Value>(&said).is_ok_and(|j| j.is_object());
        let n = v["cut_off"].as_u64().unwrap_or(0) + 1;
        let wrote = if ended {
            let err = std::fs::read(&err_f).unwrap_or_default();
            let (state, mut lines) = outcome(None, &said, &err);
            lines.push("(it ended while gp serve was stopped)".into());
            end_run(home, &id, state, &lines, &said).map(|_| ())
        } else {
            // Read again under the card's lock: a run that ended since it
            // was listed is left as it ended.
            update(home, &id, |v| {
                if v["ran"]["state"] != json!("running") || !v["ran"]["done_ms"].is_null() {
                    return Err(format!("ask {id} isn't running any more"));
                }
                v["cut_off"] = json!(n);
                if n >= CUT_OFF_TRIES {
                    v["state"] = json!("used");
                    v["used_ms"] = json!(now);
                    v["ran"]["state"] = json!("failed");
                    v["ran"]["done_ms"] = json!(at);
                    v["ran"]["lines"] = json!([format!("{DIED} ({n} times)")]);
                } else {
                    v["state"] = json!("yes");
                    v["answered_ms"] = json!(now);
                    if let Some(o) = v.as_object_mut() {
                        o.remove("ran");
                        o.remove("used_ms");
                    }
                }
                Ok(())
            })
        };
        if wrote.is_ok() {
            let _ = std::fs::remove_file(&out_f);
            let _ = std::fs::remove_file(&err_f);
            out.push(id);
        }
    }
    out
}

/// What the runner's run of a yes came to: `landed`, `passed` or
/// `failed`, with its last lines. The yes is now used.
pub fn set_ran(home: &Path, id: &str, state: &str, lines: &[String]) -> Result<(), String> {
    update(home, id, |v| {
        let now = now_ms();
        v["state"] = json!("used");
        v["used_ms"] = json!(now);
        v["ran"]["state"] = json!(state);
        v["ran"]["done_ms"] = json!(now);
        v["ran"]["lines"] = json!(lines);
        Ok(())
    })
}

/// A gate's FAIL (phase `patch`) when its patch, applied or merged onto the
/// tip, changes nothing there: the tip has its change already.
pub const THERE_ALREADY: &str = "the patch changes nothing on the tip: it is there already";

/// Why a card closes as landed when its gate found the patch on the tip
/// already ([`THERE_ALREADY`]), the last of its `ran.lines`.
pub const LANDED_BEFORE: &str =
    "its change is on main already: the gate found its patch on the tip, changing nothing there";

/// Whether a gate's output (`out`, its JSON) is the FAIL of a patch whose
/// change is on the tip already ([`THERE_ALREADY`]).
pub fn there_already(out: &[u8]) -> bool {
    let v: Value = serde_json::from_slice(out).unwrap_or(Value::Null);
    v["verdict"] == json!("FAIL")
        && v["phase"] == json!("patch")
        && v["why"] == json!(THERE_ALREADY)
}

/// Ends the runner's run of a yes as [`set_ran`] does, but a gate that
/// failed only because its patch is on the tip already ([`there_already`])
/// ends its card as landed by main, as [`settle_on_main`] does, with
/// [`LANDED_BEFORE`] as its last line: the change the person said yes to is
/// on main, and its row follows it as done (row
/// trouble-card-failed-in-the-last-hour-fail-patch-076528: a pose approval
/// card waited on uncommitted edits to its files in the games checkout,
/// they were committed by hand, and its gate then failed, filed as
/// trouble). Returns the state written.
pub fn end_run(
    home: &Path,
    id: &str,
    state: &'static str,
    lines: &[String],
    out: &[u8],
) -> Result<&'static str, String> {
    if state != "failed" || !there_already(out) {
        return set_ran(home, id, state, lines).map(|()| state);
    }
    update(home, id, |v| {
        let now = now_ms();
        v["state"] = json!("used");
        v["used_ms"] = json!(now);
        v["ran"]["by"] = json!("main");
        v["ran"]["state"] = json!("landed");
        v["ran"]["done_ms"] = json!(now);
        let mut all = lines.to_vec();
        all.push(LANDED_BEFORE.to_owned());
        v["ran"]["lines"] = json!(all);
        Ok(())
    })
    .map(|()| "landed")
}

/// Why a card's run came to what it did: the last line of its `ran.lines`
/// that says something, skipping blanks and the runner's `(ran in DIR)`.
/// A command run with --json ends its output in JSON, so the last lines
/// are its tail (`}`, `],`, `"stopped": true`): a line of brackets alone or
/// a key with no text is passed over, and a JSON string, alone or as a
/// key's value, is read as its text (row
/// trouble-card-failed-in-the-last-hour-283280: health said a stopped
/// train's card failed with `}`).
pub fn ran_why(a: &Value) -> Option<String> {
    a["ran"]["lines"]
        .as_array()?
        .iter()
        .rev()
        .filter_map(Value::as_str)
        .filter(|l| !l.starts_with("(ran in "))
        .find_map(why_of_line)
}

/// A line's words for [`ran_why`], or None when it says nothing.
fn why_of_line(l: &str) -> Option<String> {
    let t = l.trim();
    if t.chars().all(|c| "{}[],".contains(c) || c.is_whitespace()) {
        return None;
    }
    let bare = t.strip_suffix(',').unwrap_or(t);
    match serde_json::from_str::<Value>(bare) {
        Ok(Value::String(s)) => return Some(s).filter(|s| !s.trim().is_empty()),
        Ok(_) => return None,
        Err(_) => {}
    }
    // `"key": value`, a line of a JSON object.
    if bare.starts_with('"')
        && let Ok(Value::Object(o)) = serde_json::from_str::<Value>(&format!("{{{bare}}}"))
    {
        return o
            .values()
            .next()
            .and_then(Value::as_str)
            .map(str::to_owned)
            .filter(|s| !s.trim().is_empty());
    }
    Some(t.to_owned())
}

/// Closes an open gate card, or one whose yes the runner has not taken,
/// whose change is on main already (`why`, with
/// the commit that has its message when one does): state `used`, `ran`
/// {by: "main", state: "landed", lines: [why]} and `landed`, so its row
/// follows it as landed and nothing runs it. The person's words, when
/// they answered it, are kept. Err when it is neither open nor a yes
/// waiting to run.
pub fn settle_on_main(
    home: &Path,
    id: &str,
    why: &str,
    commit: Option<&str>,
    words: &str,
) -> Result<Value, String> {
    update(home, id, |v| {
        let now = now_ms();
        // An open card, or a yes the runner has not taken yet: a pose
        // approval's card is answered by the loop as it is made and held
        // a while, and its change may land by `gp theme pose approve
        // --land --commit` meanwhile (GitHub issue 235).
        if !is_open(v, now) && !is_yes(v, now) {
            return Err(format!(
                "this ask was answered already, or is too old ({})",
                v["state"].as_str().unwrap_or("?")
            ));
        }
        let words: String = words.trim().chars().take(WORDS_MAX).collect();
        if !words.is_empty() {
            v["words"] = json!(words);
            v["answered_ms"] = json!(now);
        }
        v["state"] = json!("used");
        v["used_ms"] = json!(now);
        v["ran"] =
            json!({"by": "main", "state": "landed", "at_ms": now, "done_ms": now, "lines": [why]});
        if let Some(c) = commit {
            v["landed"] = json!(c);
        }
        Ok(v.clone())
    })
}

/// Sets one field of an ask (the runner's `row_settled`, once the card's
/// quest-log row has followed it).
pub fn mark(home: &Path, id: &str, key: &str, value: Value) -> Result<(), String> {
    update(home, id, |v| {
        v[key] = value;
        Ok(())
    })
}

/// The asks the page shows: [`pending`], the yeses the runner is running
/// (up to [`RUNNING_SHOWS_MS`]) and those it finished in the last
/// [`RAN_SHOWS_MS`].
pub fn shown(home: &Path) -> Vec<Value> {
    let now = now_ms();
    all(home).into_iter().filter(|v| is_shown(v, now)).collect()
}

fn is_shown(v: &Value, now: u64) -> bool {
    let ago = |k: &str| v["ran"][k].as_u64().map(|t| now.saturating_sub(t));
    is_open(v, now)
        || is_yes(v, now)
        || match ago("done_ms") {
            Some(d) => d < RAN_SHOWS_MS,
            None => ago("at_ms").is_some_and(|t| t < RUNNING_SHOWS_MS),
        }
}

/// Writes a new open ask and returns it.
pub fn make(home: &Path, n: &New) -> Result<Value, String> {
    let made = now_ms();
    let k = if n.held.is_some() {
        held_key(n.command, n.argv)
    } else {
        key(n.command, n.argv)
    };
    let id = format!("{}-{}", made, &k[..8]);
    let game = n
        .values
        .iter()
        .find(|(k, _)| matches!(k.as_str(), "game" | "template" | "run"))
        .map(|(_, v)| v.clone())
        .filter(|g| game_ok(g));
    let mut v = json!({
        "id": id,
        "command": n.command,
        "argv": n.argv,
        "key": k,
        "game": game,
        "needs": n.needs.name(),
        "says": capped(&n.held.as_ref().map_or_else(|| says(n), |(_, s)| s.clone())),
        "made_ms": made,
        "state": "open",
    });
    if let Some(c) = &n.cost {
        v["cost"] = json!(c);
    }
    // Its first line on the page, naming what this card does that another
    // of its command doesn't.
    if n.held.is_none()
        && let Some(l) = line(n)
    {
        v["line"] = json!(l);
    }
    if let Some(p) = &n.plan {
        v["plan"] = p.clone();
    }
    if let Some((h, _)) = &n.held {
        v["held"] = h.clone();
    }
    // The clip that shows the change: the card gets LOOK AT IT.
    if n.command == "model gate"
        && let Some(c) = gate_clip(n.values)
    {
        v["clip"] = c;
    }
    // The step the call cited, or a runner's worker's own: the page shows
    // the card with the step's quest-log row, and its list of workers this
    // worker as waiting for a yes.
    if let Some(st) = n.step.map(str::trim).filter(|s| !s.is_empty()) {
        v["step"] = json!(st);
    } else if let Ok(s) = std::env::var(crate::steps::STEP_ENV)
        && !s.trim().is_empty()
    {
        v["step"] = json!(s.trim());
    }
    // Its own copy of its patch, which its yes's run reads ([`run_argv`]).
    let id = v["id"].as_str().unwrap_or_default().to_owned();
    // Its short id, kept on it so it never changes: unlike that of every
    // card in play now ([`short_of`]).
    let taken: Vec<String> = all(home)
        .iter()
        .filter(|c| in_play(c, made) && c["id"] != json!(id))
        .map(short_of)
        .collect();
    v["short"] = json!(free_short(&id, |s| taken.iter().any(|t| t == s)));
    if let Some(copy) = keep_patch(home, &id, n.argv) {
        v["patch"] = json!(copy);
    }
    write(home, &v)?;
    Ok(v)
}

/// Where card `id` keeps its own copy of its patch.
pub fn patch_copy(home: &Path, id: &str) -> PathBuf {
    dir(home).join(format!("{id}.patch"))
}

/// The value of the first `--patch` in `argv`, with its place.
fn patch_arg(argv: &[String]) -> Option<(usize, &str)> {
    let i = argv.iter().position(|a| a == "--patch")?;
    argv.get(i + 1).map(|p| (i + 1, p.as_str()))
}

/// Copies the file a new card's `--patch` names to [`patch_copy`] and
/// returns the copy's path; None for a call with no `--patch`, or whose
/// file can't be read here (the card is made all the same, and its run
/// reads the file where the call named it). A card pointed at a file in
/// its worker's worktree, and three cards' patches were lost with their
/// trees: each landing then failed (GitHub issues 85 and 86).
fn keep_patch(home: &Path, id: &str, argv: &[String]) -> Option<String> {
    let (_, from) = patch_arg(argv)?;
    let to = patch_copy(home, id);
    std::fs::create_dir_all(dir(home)).ok()?;
    std::fs::copy(from, &to).ok()?;
    Some(to.to_string_lossy().into_owned())
}

/// The arguments a yes's run of card `a` gets: its `argv`, with the file
/// its `--patch` names replaced by the card's own copy (`patch`,
/// [`keep_patch`]) while that copy is there. The ask keeps the argv it was
/// made with, since its key is that exact call's.
pub fn run_argv(a: &Value) -> Vec<String> {
    let mut argv: Vec<String> = a["argv"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x.as_str().map(str::to_owned))
        .collect();
    if let Some(copy) = a["patch"].as_str().filter(|c| Path::new(c).is_file())
        && let Some((i, _)) = patch_arg(&argv)
    {
        argv[i] = copy.to_owned();
    }
    argv
}

/// How a card closed unrun by [`close_if_patch_gone`] begins its why.
pub const PATCH_GONE: &str = "not run: its patch is gone";

/// Why card `a`'s yes can't run: the file its `--patch` names (or its own
/// copy, [`run_argv`]) is not there, so its run would only fail with `No
/// such file or directory`. None when it has no `--patch`, the file is
/// there, or the path is relative (then it is read where the run is).
pub fn patch_gone(a: &Value) -> Option<String> {
    let argv = run_argv(a);
    let (_, p) = patch_arg(&argv)?;
    let path = Path::new(p);
    (path.is_absolute() && !path.exists()).then(|| {
        format!("{PATCH_GONE}: {p} is not there and the card kept no copy of it; make the change again on main")
    })
}

/// Closes yes `id` unrun when its patch is gone ([`patch_gone`]): it ends
/// `failed` with why, so its row takes it back, and gp loop health counts
/// it as no trouble of the loop's (row
/// trouble-card-failed-in-the-last-hour-gp-no-such-defe30: a card made
/// before cards kept their patch named a worker's scratch file, deleted
/// before the person's yes, and its run failed with only `gp: No such file
/// or directory (os error 2)`). True when it closed it.
pub fn close_if_patch_gone(home: &Path, a: &Value) -> bool {
    let Some(why) = patch_gone(a) else {
        return false;
    };
    let id = a["id"].as_str().unwrap_or("");
    claim_for_runner(home, id).is_some() && set_ran(home, id, "failed", &[why]).is_ok()
}

/// A model gate call's clip (its clip, frames and look), as the page reads
/// a row's: `{"n": N}`, `{"mechanic": ROW, "n": N}` or `{"id": ID}`, with
/// `from`, `to` and `look`. None without a clip or with one it can't read.
pub fn gate_clip(values: &[(String, String)]) -> Option<Value> {
    let clip = value(values, &["clip"])?.trim();
    let name = |s: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    let mut v = if let Ok(n) = clip.parse::<u64>() {
        json!({"n": n})
    } else if let Some((m, n)) = clip.split_once('/')
        && let Ok(n) = n.parse::<u64>()
        && name(m)
    {
        json!({"mechanic": m, "n": n})
    } else if name(clip) {
        json!({"id": clip})
    } else {
        return None;
    };
    if let Some(f) = value(values, &["frames"]) {
        let num = |s: &str| s.trim().parse::<u64>().ok();
        let (a, b) = match f.split_once('-') {
            Some((a, b)) => (num(a)?, num(b)?),
            None => (num(f)?, num(f)?),
        };
        if b < a {
            return None;
        }
        v["from"] = json!(a);
        v["to"] = json!(b);
    }
    if let Some(l) = value(values, &["look"]).map(str::trim).filter(|l| name(l)) {
        v["look"] = json!(l);
    }
    Some(v)
}

/// Why a model gate call may not put a card on the page, or None: a
/// landing changes what the person sees, so its card names the clip and
/// frames that show it (look-cards-carry-their-clip; owner 2026-11-20, "it
/// doesnt give me a clip to click"). An import or a score-only run lands
/// no change to judge (`switch` says whether a switch was given).
pub fn gate_card_refused(
    values: &[(String, String)],
    switch: impl Fn(&str) -> bool,
) -> Option<String> {
    if switch("dry-run") || switch("import") || switch("score-only") {
        return None;
    }
    if value(values, &["clip"]).is_none() {
        return Some("a model gate card names the clip that shows what the change does, so the person can watch it: add clip (N, ROW/N or a corpus clip's id, such as rooftop.attract.001), frames A-B and look (game, or the theme it is about). The card and its row then have LOOK AT IT".to_owned());
    }
    if gate_clip(values).is_none() || value(values, &["frames"]).is_none() {
        return Some("a model gate card's clip is N, ROW/N or a corpus clip's id, with frames A-B (or A) from the clip's start, so LOOK AT IT shows the frames in question".to_owned());
    }
    let see = value(values, &["see"]).map(str::trim).unwrap_or_default();
    if see.is_empty() {
        return Some(format!(
            "a model gate card asks the person in one plain sentence what they will see change in the game, not the commit's subject: add see SENTENCE, {SEE_PLAIN}"
        ));
    }
    if let Some(w) = not_plain(see) {
        return Some(format!(
            "the card's see sentence has `{w}` in it: {SEE_PLAIN}"
        ));
    }
    None
}

/// What a model gate's `see` sentence is (owner, 2026-11-25, of a card that
/// asked its commit's subject: "no fucking idea what it wants").
const SEE_PLAIN: &str = "written for someone who hasn't read the code (what they will see on the screen, with no clip ids, frame numbers, addresses, file or function names)";

/// The first word of `see` that is code, not plain words: an address, a
/// path in the code, a file, a name with `_`, or a corpus clip's id.
fn not_plain(see: &str) -> Option<&str> {
    see.split_whitespace().find(|w| {
        let w = w.trim_matches(|c: char| ",;:.!?()\"'".contains(c));
        let dotted = w.split('.').count() >= 3 && w.split('.').all(|p| !p.is_empty());
        w.contains("::")
            || w.contains('_')
            || w.starts_with("0x")
            || w.starts_with('$')
            || [".rs", ".toml", ".json", ".js"]
                .iter()
                .any(|x| w.ends_with(x))
            || dotted
    })
}

fn value<'a>(values: &'a [(String, String)], names: &[&str]) -> Option<&'a str> {
    values
        .iter()
        .find(|(k, _)| names.contains(&k.as_str()))
        .map(|(_, v)| v.as_str())
}

/// The files a patch (`git diff` output, or a format-patch mail) changes,
/// by the paths its `diff --git` lines name; none when it can't be read.
pub(crate) fn patch_files(path: &str) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for l in text.lines() {
        if let Some(rest) = l.strip_prefix("diff --git a/")
            && let Some((a, _)) = rest.split_once(" b/")
            && !out.iter().any(|x| x == a)
        {
            out.push(a.to_owned());
        }
    }
    out
}

/// The first sentence of `text` with its long asides in brackets left out
/// and no closing stop, at most 240 characters: a card's words are read at
/// a glance, and the whole text stays in the ask's own values.
pub(crate) fn brief(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text.trim();
    while let Some(open) = rest.find('(') {
        let Some(len) = rest[open..].find(')') else {
            break;
        };
        let keep = if len > 30 { open } else { open + len + 1 };
        out.push_str(&rest[..keep]);
        rest = &rest[open + len + 1..];
        if len > 30 {
            out.truncate(out.trim_end().len());
        }
    }
    out.push_str(rest);
    let first = out.split(". ").next().unwrap_or_default();
    let first = first.lines().next().unwrap_or_default().trim();
    let first = first.trim_end_matches('.');
    if first.chars().count() <= 240 {
        return first.to_owned();
    }
    let cut: String = first.chars().take(237).collect();
    format!("{}...", cut.trim_end())
}

/// The most words a card says (owner, 2026-11-25: "cards should have like
/// 150-200 words maximum, probably less").
pub const CARD_WORDS: usize = 150;

/// `text` as a card says it: its first [`CARD_WORDS`] words, with `...`
/// when it had more. The whole text stays in the ask's own values.
pub fn capped(text: &str) -> String {
    let mut words = text.split_whitespace();
    let kept: Vec<&str> = words.by_ref().take(CARD_WORDS).collect();
    if words.next().is_none() {
        return text.to_owned();
    }
    format!("{}...", kept.join(" "))
}

/// A list a card can show: all of up to three, or how many `kind` there are
/// and the first two.
pub(crate) fn few(all: &[&str], kind: &str, sep: &str) -> String {
    match all {
        [a, b, rest @ ..] if rest.len() > 1 => {
            format!("{} {kind} ({a}{sep}{b} and {} more)", all.len(), rest.len())
        }
        _ => all.join(sep),
    }
}

/// Every value the call gave argument `name`, in order (a repeated flag's
/// each).
fn values_of<'a>(values: &'a [(String, String)], name: &str) -> Vec<&'a str> {
    values
        .iter()
        .filter(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
        .collect()
}

/// A format-patch mail's subject, its `[PATCH ...]` left out and its folded
/// lines joined; None for a `git diff` patch or one that can't be read.
pub(crate) fn mail_subject(path: &str) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut lines = text.lines().take_while(|l| !l.is_empty());
    let mut subject = lines.find_map(|l| l.strip_prefix("Subject: "))?.to_owned();
    for l in lines {
        if !l.starts_with([' ', '\t']) {
            break;
        }
        subject.push(' ');
        subject.push_str(l.trim());
    }
    let subject = subject.trim();
    let subject = match subject.strip_prefix("[PATCH") {
        Some(rest) => rest.split_once(']').map_or(rest, |(_, r)| r),
        None => subject,
    };
    Some(subject.trim().to_owned()).filter(|s| !s.is_empty())
}

/// The most characters of a card's first line.
const LINE_CHARS: usize = 120;

/// `text`'s first sentence ([`brief`]) cut to one card line.
fn one_line(text: &str) -> String {
    let b = brief(text);
    if b.chars().count() <= LINE_CHARS {
        return b;
    }
    let cut: String = b.chars().take(LINE_CHARS - 3).collect();
    format!("{}...", cut.trim_end())
}

/// What a theme generate call pays for, from its arguments: the picture,
/// pieces or cells it makes (with its box and `again`), and the model when
/// the call names it or its default is known.
fn pays_for(n: &New) -> (String, Option<String>) {
    let v = |name: &str| value(n.values, &[name]);
    let only = values_of(n.values, "only");
    let only: Vec<&str> = only
        .iter()
        .flat_map(|o| o.split(','))
        .map(str::trim)
        .filter(|o| !o.is_empty())
        .collect();
    let enhance = n.argv.iter().any(|a| a == "--enhance");
    let again = n.argv.iter().any(|a| a == "--again");
    let mut what = if let Some(p) = v("picture") {
        format!("picture {p}")
    } else if let Some(f) = v("pieces") {
        if only.is_empty() {
            format!("the pieces in {f}")
        } else {
            format!("piece {}", few(&only, "pieces", ", "))
        }
    } else if !only.is_empty() {
        let kind = if enhance { "cells" } else { "calls" };
        let one = if enhance { "cell" } else { "call" };
        match only.as_slice() {
            [o] => format!("{one} {o}"),
            _ => format!("{kind} {}", few(&only, kind, ", ")),
        }
    } else if enhance && again {
        "the cells on the make-again list".to_owned()
    } else if enhance {
        "every cell".to_owned()
    } else {
        match v("style") {
            Some(s) => format!("every picture of a theme in style {s}"),
            None => "every picture of a theme".to_owned(),
        }
    };
    if let Some(b) = v("box") {
        what.push_str(&format!(" (box {b})"));
    }
    if again && !(enhance && only.is_empty() && v("picture").is_none()) {
        what.push_str(", made again");
    }
    let model = if v("picture").is_some() {
        Some(v("model").unwrap_or("gen4_image"))
    } else if enhance {
        Some(v("enhance-model").unwrap_or("seedream5.5"))
    } else {
        v("model")
    };
    (what, model.map(str::to_owned))
}

/// The rows a tool gate's patch is of (its `--batch`), by their names.
fn batch_rows<'a>(n: &New<'a>) -> Vec<&'a str> {
    values_of(n.values, "batch")
        .into_iter()
        .map(|r| r.rsplit('/').next().unwrap_or(r))
        .collect()
}

/// A tool gate's message: `--message`, else its format-patch mail's subject.
fn tool_gate_message(n: &New) -> Option<String> {
    value(n.values, &["message"])
        .map(str::to_owned)
        .or_else(|| value(n.values, &["patch"]).and_then(mail_subject))
        .filter(|m| !m.trim().is_empty())
}

/// A card's first line: what this call does that another call of the same
/// command doesn't, so cards of one command can be told apart at a glance
/// (card-first-lines-say-what-differs: three tool gate cards each read "Land
/// a change to Game Printer itself", three paid ones the same "Pay an image
/// service"). A tool gate's is its message's first sentence with the rows
/// it is for; a theme generate's names what it pays for, on which model,
/// and the cost. None for the other commands: the page builds theirs.
pub fn line(n: &New) -> Option<String> {
    match n.command {
        "tool gate" => {
            let what = one_line(&tool_gate_message(n)?);
            let rows = batch_rows(n);
            let rows = if rows.is_empty() {
                String::new()
            } else {
                format!(" (for {})", few(&rows, "rows", ", "))
            };
            Some(format!("Land in Game Printer: {what}{rows}"))
        }
        "theme generate" => {
            let (what, model) = pays_for(n);
            let of = value(n.values, &["game"])
                .map(|g| format!(" of {g}"))
                .unwrap_or_default();
            let on = model.map(|m| format!(" on {m}")).unwrap_or_default();
            let cost = n
                .cost
                .as_ref()
                .map(|c| format!(", {c}"))
                .unwrap_or_default();
            Some(format!("Pay Runway for {what}{of}{on}{cost}"))
        }
        _ => None,
    }
}

/// A card's words as argument name to values (`""` names the words before
/// any flag); a flag with no value has `""`.
fn by_argument(argv: &[Value]) -> std::collections::BTreeMap<String, Vec<String>> {
    let words: Vec<&str> = argv.iter().filter_map(Value::as_str).collect();
    let mut out: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    let mut i = 0;
    while i < words.len() {
        let w = words[i];
        if w.starts_with("--") {
            let val = words.get(i + 1).filter(|x| !x.starts_with("--"));
            out.entry(w.to_owned())
                .or_default()
                .push(val.map_or("", |x| *x).to_owned());
            i += if val.is_some() { 2 } else { 1 };
        } else {
            out.entry(String::new()).or_default().push(w.to_owned());
            i += 1;
        }
    }
    out
}

/// The page's cards (newest first) with the open ones of one row and
/// command that differ by one argument only marked as a group: each has
/// `group` {id (its newest card's), n, by (the flag, or "its words" for the
/// words before any flag), row} and `differs`, its own value of that
/// argument, so the page shows them under their row, each line with its
/// argument, with one YES for all (card-first-lines-say-what-differs).
pub fn mark_groups(mut cards: Vec<Value>) -> Vec<Value> {
    let open: Vec<usize> = (0..cards.len())
        .filter(|&i| {
            let c = &cards[i];
            c["state"] == json!("open") && c["ran"].is_null() && c["row"].is_string()
        })
        .collect();
    let args: Vec<_> = cards
        .iter()
        .map(|c| by_argument(c["argv"].as_array().map_or(&[][..], Vec::as_slice)))
        .collect();
    let mut taken = vec![false; cards.len()];
    for (k, &i) in open.iter().enumerate() {
        if taken[i] {
            continue;
        }
        let same = |j: usize| {
            !taken[j]
                && cards[j]["row"] == cards[i]["row"]
                && cards[j]["command"] == cards[i]["command"]
        };
        let mut names: Vec<&String> = open[k..]
            .iter()
            .filter(|&&j| same(j))
            .flat_map(|&j| args[j].keys())
            .collect();
        names.sort();
        names.dedup();
        let without = |j: usize, name: &str| {
            let mut a = args[j].clone();
            a.remove(name);
            a
        };
        let found = names.into_iter().find_map(|name| {
            let mine = without(i, name);
            let members: Vec<usize> = open[k..]
                .iter()
                .copied()
                .filter(|&j| {
                    j == i
                        || (same(j)
                            && args[j].get(name) != args[i].get(name)
                            && without(j, name) == mine)
                })
                .collect();
            (members.len() > 1).then(|| (name.clone(), members))
        });
        let Some((name, members)) = found else {
            continue;
        };
        let group = json!({
            "id": cards[i]["id"],
            "n": members.len(),
            "by": if name.is_empty() { "its words".to_owned() } else { name.clone() },
            "row": cards[i]["row"],
        });
        for j in members {
            taken[j] = true;
            let own = args[j]
                .get(&name)
                .map(|v| {
                    v.iter()
                        .filter(|x| !x.is_empty())
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let differs = match (own.is_empty(), args[j].contains_key(&name)) {
                (false, _) => own.join(", "),
                (true, true) => "given".to_owned(),
                (true, false) => "not given".to_owned(),
            };
            cards[j]["group"] = group.clone();
            cards[j]["differs"] = json!(differs);
        }
    }
    cards
}

/// What the ask says to the person: what it does, in words they can judge,
/// and what it publishes and where.
pub fn says(n: &New) -> String {
    let v = |names: &[&str]| value(n.values, names);
    let game = v(&["game", "template", "run"]);
    let of = game.map(|g| format!(" of {g}")).unwrap_or_default();
    let target = v(&["target", "registry", "to", "dest", "remote"]);
    let to = target.map(|t| format!(" to {t}")).unwrap_or_default();
    let main = match n.command {
        "capture background" => {
            let who = match v(&["agents"]).unwrap_or("1") {
                "1" => "a clip agent".to_owned(),
                k => format!("up to {k} clip agents"),
            };
            format!(
                "Let {who} work on the clips{of} the tools are stuck on. Each one is a Claude session that costs money on your account while it runs, up to an hour each."
            )
        }
        // What it pays for, so two cards for two pictures read apart.
        "theme generate" => {
            let (what, model) = pays_for(n);
            let on = model.map(|m| format!(" on {m}")).unwrap_or_default();
            let from = if n.argv.iter().any(|a| a == "--enhance") {
                "Each is redrawn from the original's own frame, from your ROM."
            } else {
                "The pictures are made from our own words, never the game's art."
            };
            format!("Pay an image service (Runway) to draw {what}{of}{on}. {from}")
        }
        // What the person will see change (the call's `see`, else what its
        // message says to expect), what LAND IT does, and the files it
        // changes; a call with neither says what lands in the message's
        // own words (cards-must-say-what-changes: the commit's subject as
        // the question told the owner nothing).
        "model gate" => {
            let message = v(&["message"]);
            let files = v(&["patch"]).map(patch_files).filter(|f| !f.is_empty());
            let files = files
                .map(|f| {
                    let f: Vec<&str> = f.iter().map(String::as_str).collect();
                    format!(" It changes {}.", few(&f, "files", ", "))
                })
                .unwrap_or_default();
            let see = v(&["see"])
                .map(brief)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    message
                        .and_then(|m| m.split_once("Expect: "))
                        .map(|(_, e)| brief(e))
                });
            match see {
                Some(see) => {
                    let into = game.unwrap_or("the game");
                    let only = if n.argv.iter().any(|a| a == "--clips-only") {
                        " Only clips that start in the middle of play change: a game played from power-on is as before."
                    } else {
                        ""
                    };
                    format!(
                        "What you will see: {see}. YES, LAND IT puts this change in {into} once it passes the game's checks.{only}{files}"
                    )
                }
                None => {
                    let what = message.map_or_else(
                        || format!("the changed model{of}"),
                        |m| format!("\"{}\"", brief(m)),
                    );
                    format!("Land {what}{of}, once it passes the game's checks.{files}")
                }
            }
        }
        "registry publish" => format!(
            "Publish{} in the registry{to}. Anyone who reads that registry can get it.",
            v(&["dir", "package", "path"])
                .map(|d| format!(" {d}"))
                .unwrap_or_default()
        ),
        "registry reindex" => format!("Rewrite the public index of the registry{to}."),
        "registry submit" => format!(
            "Send{} to the registry {} as a pull request on GitHub, from your fork (made if you have none). Everyone can see the pull request; the registry's owner decides whether it goes in.",
            v(&["name", "dir"])
                .map(|d| format!(" {d}"))
                .unwrap_or_default(),
            v(&["to"]).unwrap_or("named with --to")
        ),
        "registry yank" => format!(
            "Withdraw{} in the registry{to}. Players are told it was withdrawn.",
            v(&["version"]).map(|d| format!(" {d}")).unwrap_or_default()
        ),
        "registry grant" => format!(
            "Grant the namespace{} in the registry{to}, so packages under that name can be installed from it.",
            v(&["namespace"])
                .map(|d| format!(" {d}"))
                .unwrap_or_default()
        ),
        "theme recheck" => format!(
            "Record a recheck of the theme{} in its registry's list of themes{to}.",
            v(&["theme", "dir", "name"])
                .map(|d| format!(" {d}"))
                .unwrap_or_default()
        ),
        "game attest" => format!("Sign and publish a record that the game{of} plays as checked."),
        "game fetch" | "testroms fetch" | "testroms run" => format!(
            "Download files from the internet{}. It can be large.",
            v(&["name", "game", "theme", "url"])
                .map(|d| format!(": {d}"))
                .unwrap_or_default()
        ),
        "agent integrate" => "Land a clip agent's work in the game's code.".to_owned(),
        "corpus import" => {
            format!("Change or remove clips already in the corpus{of}, from the mechanic sessions.")
        }
        "self publish" => "Publish this build of Game Printer for others to install.".to_owned(),
        // The patch's own first sentence, its rows and its files, so the
        // cards of two rows' patches read apart.
        "tool gate" => {
            let what = tool_gate_message(n)
                .map(|m| format!(": \"{}\"", one_line(&m)))
                .unwrap_or_default();
            let rows = batch_rows(n);
            let rows = if rows.is_empty() {
                String::new()
            } else {
                format!(", for {}", few(&rows, "rows", ", "))
            };
            let files = v(&["patch"]).map(patch_files).filter(|f| !f.is_empty());
            let files = files
                .map(|f| {
                    let f: Vec<&str> = f.iter().map(String::as_str).collect();
                    format!(" It changes {}.", few(&f, "files", ", "))
                })
                .unwrap_or_default();
            format!(
                "Land a change to Game Printer itself once it passes its checks{what}{rows}.{files}"
            )
        }
        "tool release" => format!(
            "Release a new version of Game Printer ({}) for everyone who installs it: GitHub builds it, publishes the release and the Homebrew formula, and puts the version on main.",
            v(&["label"]).unwrap_or("the next patch version")
        ),
        "dataset grade" => {
            "Read the answer key of a test set, which the work is graded against.".to_owned()
        }
        "theme element keep" => {
            let ids = values_of(n.values, "ids");
            let which = match (v(&["plan"]), ids.is_empty()) {
                (Some(plan), _) => format!("the elements of the plan {plan}"),
                (None, true) => "the elements named".to_owned(),
                (None, false) => ids.join(", "),
            };
            let theme = v(&["theme"])
                .map(|t| format!(" of the theme {t}"))
                .unwrap_or_default();
            let why = v(&["why"])
                .map(|w| format!(" Why: {w}"))
                .unwrap_or_default();
            format!(
                "Write down, as decided by {}, that these pictures{theme}{of} are kept as they ship and counted, not made again: {which}.{why}",
                v(&["by"]).unwrap_or("the owner")
            )
        }
        "theme pose approve" => {
            let cells = values_of(n.values, "cells");
            let which = if cells.is_empty() {
                "the poses named".to_owned()
            } else {
                cells.join(", ")
            };
            let theme = v(&["theme"])
                .map(|t| format!(" of the theme {t}"))
                .unwrap_or_default();
            let has = |f: &str| {
                n.argv
                    .iter()
                    .any(|a| a == f || a.starts_with(&format!("{f}=")))
            };
            let then = match (has("--land"), has("--commit")) {
                (true, true) => {
                    " Then apply the approvals' patch in the games checkout and commit it there, without pushing."
                }
                (true, false) => {
                    " Then apply the approvals' patch in the games checkout, without committing."
                }
                _ => "",
            };
            format!(
                "Approve, as your picks, these poses{theme}{of}, each with its newest picture or the one named after =: {which}.{then}"
            )
        }
        "theme pose unapprove" => {
            let cells = values_of(n.values, "cells");
            let which = if cells.is_empty() {
                "the poses named".to_owned()
            } else {
                cells.join(", ")
            };
            let theme = v(&["theme"])
                .map(|t| format!(" of the theme {t}"))
                .unwrap_or_default();
            let why = v(&["why"])
                .map(|w| format!(" Why: {w}"))
                .unwrap_or_default();
            let has = |f: &str| {
                n.argv
                    .iter()
                    .any(|a| a == f || a.starts_with(&format!("{f}=")))
            };
            let then = match (has("--land"), has("--commit")) {
                (true, true) => {
                    " Then write the same into the theme's source in the games checkout and commit it there, without pushing."
                }
                (true, false) => {
                    " Then write the same into the theme's source in the games checkout, without committing."
                }
                _ => "",
            };
            format!(
                "Take the approval off, as your decision, these poses{theme}{of}: {which}. The theme's pictures are not changed.{why}{then}"
            )
        }
        "theme pending say" => {
            let ids = values_of(n.values, "keep-approved");
            let which = if ids.is_empty() {
                "the poses and elements named".to_owned()
            } else {
                ids.join(", ")
            };
            let theme = v(&["theme"])
                .map(|t| format!(" of the theme {t}"))
                .unwrap_or_default();
            format!(
                "Write down, as your decision, that what is approved stays for these{theme}{of}, and that the rounds made since its approval are turned down: {which}. Nothing is approved and no picture changes."
            )
        }
        "theme pose keep" => {
            let cells = values_of(n.values, "cells");
            let which = if cells.is_empty() {
                "the poses named".to_owned()
            } else {
                cells.join(", ")
            };
            let theme = v(&["theme"])
                .map(|t| format!(" of the theme {t}"))
                .unwrap_or_default();
            if n.argv.iter().any(|a| a == "--remove") {
                format!(
                    "Take back the decision that the approved pictures of these poses{theme}{of} stay as they are: {which}. They count as not done again where they did before it."
                )
            } else {
                let why = v(&["why"])
                    .map(|w| format!(" Why: {w}"))
                    .unwrap_or_default();
                format!(
                    "Write down, as decided by {}, that the approved pictures of these poses{theme}{of} stay as they are and are counted, not made again: {which}.{why}",
                    v(&["by"]).unwrap_or("the owner")
                )
            }
        }
        _ => {
            let about = brief(n.about);
            let lead = match n.needs {
                Ask::Publish => match crate::policy::public_address(n.values) {
                    Some(at) => format!("Make something public, at {at}"),
                    None => "Make something public".to_owned(),
                },
                Ask::Spend => "Spend money on a paid call".to_owned(),
                Ask::Replace => "Change or remove what is already in your games".to_owned(),
            };
            if about.is_empty() {
                format!("{lead}.")
            } else {
                format!("{lead}: {about}.")
            }
        }
    };
    let main = match n.plan.as_ref().and_then(|p| p["says"].as_array()) {
        Some(each) if !each.is_empty() => {
            let each: Vec<&str> = each.iter().filter_map(Value::as_str).collect();
            let each = match each.as_slice() {
                // The card lists them all under its plan; its words name two.
                [a, b, rest @ ..] if rest.len() > 1 => {
                    format!("{a}; it {b}; and {} more like these", rest.len())
                }
                _ => each.join("; it "),
            };
            format!("{main} It {each}.")
        }
        _ => main,
    };
    match &n.cost {
        Some(c) => format!("{main} Cost: {c}."),
        None => main,
    }
}

/// The cost a dry run reported, in words, when its JSON has one (theme
/// generate's `dollars` and `to_make`).
pub fn cost_of(dry: &Value) -> Option<String> {
    let dollars = dry["dollars"].as_f64()?;
    let calls = dry["to_make"].as_u64();
    Some(match calls {
        Some(k) => format!("about ${dollars:.2} for {k} pictures"),
        None => format!("about ${dollars:.2}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A card's buttons are its yes, worded for its kind (YES, LAND IT on
    /// a gate's, YES, USE IT on a pose's), NO, KEEP IT AND FIX THIS and
    /// NOT NEEDED ANY MORE, and the words gp says of a card name those
    /// (gate-card-words-name-its-buttons). Before the card was built to
    /// the mock of 2026-12-01 a gate's were LAND IT IN THE GAME, DON'T
    /// LAND IT YET and NO.
    #[test]
    fn a_cards_buttons_and_the_words_naming_them_agree() {
        assert_eq!(
            button_words("model gate", "or"),
            "YES, LAND IT or NO, with KEEP IT AND FIX THIS or NOT NEEDED ANY MORE under them"
        );
        assert_eq!(
            button_words("registry publish", "and"),
            "YES and NO, with KEEP IT AND FIX THIS and NOT NEEDED ANY MORE under them"
        );
        let answers: Vec<&str> = buttons("tool gate").iter().map(|b| b.answer).collect();
        assert_eq!(answers, ["yes", "no", "fix", "not_needed"]);
        let page = buttons_json(&json!({"command": "tool gate"}));
        assert_eq!(page[0]["word"], "YES, LAND IT");
        assert_eq!(page[2]["answer"], "fix");
        assert_eq!(
            buttons_json(&json!({"command": "corpus import"}))[0]["word"],
            "YES"
        );
        // The kind on the card's top line, and a pose's yes.
        let pose = json!({"command": "model gate", "approval": {"theme": "hilltop"}});
        assert_eq!(kind_of(&pose), "POSE");
        assert_eq!(buttons_json(&pose)[0]["word"], "YES, USE IT");
        assert_eq!(kind_of(&json!({"command": "model gate"})), "GAME CHANGE");
        assert_eq!(kind_of(&json!({"command": "tool gate"})), "TOOLS CHANGE");
        assert_eq!(
            kind_of(&json!({"command": "registry publish"})),
            "REGISTRY PUBLISH"
        );
    }

    /// A card's short id (GitHub issue 85: a card had no name to call it
    /// by): the same for the same ask every time, kept on the ask when it
    /// is made, made of letters and digits that don't read as each other,
    /// unlike every other card in play (longer on a clash), and it finds
    /// its card wherever a card's id is taken, in capitals or not.
    #[test]
    fn a_cards_short_id_is_stable_and_unique_and_finds_its_card() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        assert_eq!(short_code("1-aaaa", 4), short_code("1-aaaa", 4));
        assert!(short_code("1-aaaa", 9).starts_with(&short_code("1-aaaa", 4)));
        let mut made = Vec::new();
        for i in 0..40 {
            let argv = vec!["rooftop".to_owned(), format!("--n={i}")];
            let v = make(home, &new(&argv, &[])).unwrap();
            let short = v["short"].as_str().unwrap().to_owned();
            assert!(short.len() >= SHORT_LEN, "{short}");
            assert!(
                short.bytes().all(|b| SHORT_CHARS.contains(&b))
                    && !short.contains(['0', 'O', '1', 'I', 'L']),
                "{short}"
            );
            made.push((v["id"].as_str().unwrap().to_owned(), short));
        }
        let shorts: std::collections::BTreeSet<&String> = made.iter().map(|(_, s)| s).collect();
        assert_eq!(shorts.len(), made.len(), "no two open cards share one");
        for (id, short) in &made {
            // Read again from its file: it is the one it was made with.
            assert_eq!(short_of(&read(home, id).unwrap()), *short);
            assert_eq!(resolve(home, short).as_deref(), Ok(id.as_str()));
            assert_eq!(
                resolve(home, &short.to_lowercase()).as_deref(),
                Ok(id.as_str())
            );
            assert_eq!(resolve(home, id).as_deref(), Ok(id.as_str()));
        }
        assert!(resolve(home, "ZZ").is_err());
        assert_eq!(resolve_or(home, "no-such-card"), "no-such-card");

        // A clash: a new card whose code starts as an open card's short id
        // gets a longer one, and each still finds its own card.
        let (first, taken) = made[0].clone();
        let clash = free_short("x", |s| s == short_code("x", SHORT_LEN));
        assert_eq!(clash, short_code("x", SHORT_LEN + 1));
        // Cards made before cards had short ids (no `short` on file): the
        // page's list gives each its code, the older the shorter on a clash.
        let old = |id: &str, made_ms: u64| json!({"id": id, "made_ms": made_ms, "state": "open"});
        let listed = with_shorts(vec![old("b", 2), old("a", 1), old("a", 3)]);
        assert_eq!(listed[1]["short"], short_code("a", SHORT_LEN));
        assert_eq!(listed[2]["short"], short_code("a", SHORT_LEN + 1));
        assert_eq!(listed[0]["short"], short_code("b", SHORT_LEN));

        // Answered and gone from play, its short id still finds it; a card
        // in play with the same one is the one meant.
        answer(home, &first, Answer::No).unwrap();
        assert_eq!(resolve(home, &taken).as_deref(), Ok(first.as_str()));
        let twin = json!({"id": "9999999999999-twin", "made_ms": now_ms(), "state": "open", "short": taken});
        write(home, &twin).unwrap();
        assert_eq!(resolve(home, &taken).as_deref(), Ok("9999999999999-twin"));
    }

    /// The kinds of NO are written with the answer, in one write, and a
    /// card answered once can't be answered again (a second press while
    /// the first is on its way changes nothing).
    #[test]
    fn a_nos_marks_are_written_with_it_and_a_card_is_answered_once() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let argv = vec!["rooftop".to_owned()];
        let id = make(home, &new(&argv, &[])).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let said = answer_marked(
            home,
            &id,
            Answer::No,
            " fixed by hand ",
            &[(NOT_NEEDED, json!(true))],
        )
        .unwrap();
        assert_eq!(said["state"], "no");
        assert!(is_not_needed(&said) && is_not_needed(&read(home, &id).unwrap()));
        assert_eq!(said["words"], "fixed by hand");
        assert_eq!(fix_words(&said), None);
        // Answered: no second answer, and the second one's words and marks
        // are not written.
        let again = answer_marked(
            home,
            &id,
            Answer::Yes,
            "land it",
            &[(KEEP_GOING, json!(true))],
        );
        assert!(again.unwrap_err().contains("answered already"));
        let v = read(home, &id).unwrap();
        assert_eq!(
            (v["state"].as_str(), v["words"].as_str()),
            (Some("no"), Some("fixed by hand"))
        );
        assert!(v.get(KEEP_GOING).is_none());

        let argv = vec!["hilltop".to_owned()];
        let id = make(home, &new(&argv, &[])).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let kept = answer_marked(
            home,
            &id,
            Answer::No,
            "the gate swings the wrong way",
            &[(KEEP_GOING, json!(true))],
        )
        .unwrap();
        assert_eq!(fix_words(&kept), Some("the gate swings the wrong way"));
        assert!(!is_not_needed(&kept));
    }

    /// A run the runner started shows while it runs, past the time a
    /// finished one shows, and a finished one leaves after RAN_SHOWS_MS.
    #[test]
    fn a_running_card_stays_until_it_finishes() {
        let now = 10 * RUNNING_SHOWS_MS;
        let shows = |r: Value| is_shown(&json!({"state": "used", "ran": r}), now);
        let long = now - RAN_SHOWS_MS - 1;
        assert!(shows(json!({"state": "running", "at_ms": long})));
        assert!(!shows(
            json!({"state": "running", "at_ms": now - RUNNING_SHOWS_MS})
        ));
        assert!(shows(
            json!({"state": "landed", "at_ms": long, "done_ms": now - 1000})
        ));
        assert!(!shows(
            json!({"state": "landed", "at_ms": long, "done_ms": long})
        ));
    }

    /// A gate card's run that failed only because its patch is on the tip
    /// already ends landed by main, its row's why the last line, and not
    /// failed; any other failure ends as it said (row
    /// trouble-card-failed-in-the-last-hour-fail-patch-076528).
    #[test]
    fn a_gate_that_finds_its_patch_there_already_lands_its_card() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let now = now_ms();
        for id in ["a-1", "b-2"] {
            let ran = json!({"by": "runner", "state": "running", "at_ms": now - 1000});
            let v = json!({"id": id, "made_ms": 1, "state": "running", "ran": ran});
            write(home, &v).unwrap();
        }
        let line = format!("FAIL (patch): {THERE_ALREADY}");
        let there = json!({"verdict": "FAIL", "phase": "patch", "why": THERE_ALREADY,
            "lines": [line]})
        .to_string();
        let (state, mut lines) = outcome(Some(false), there.as_bytes(), b"");
        assert_eq!(state, "failed");
        lines.push("(ran in /games)".into());
        assert_eq!(
            end_run(home, "a-1", state, &lines, there.as_bytes()),
            Ok("landed")
        );
        let a = read(home, "a-1").unwrap();
        assert_eq!(a["state"], "used");
        assert_eq!(a["ran"]["state"], "landed");
        assert_eq!(a["ran"]["by"], "main");
        assert_eq!(ran_why(&a).as_deref(), Some(LANDED_BEFORE));

        let conflict = json!({"verdict": "FAIL", "phase": "patch",
            "why": "a three-way merge conflicts in art.txt"})
        .to_string();
        assert!(!there_already(conflict.as_bytes()));
        assert_eq!(
            end_run(home, "b-2", "failed", &lines, conflict.as_bytes()),
            Ok("failed")
        );
        let b = read(home, "b-2").unwrap();
        assert_eq!(b["ran"]["state"], "failed");
        assert_eq!(b["ran"]["by"], "runner");
        assert!(!there_already(br#"{"verdict": "PASS", "commit": "abc"}"#));
    }

    /// A yes left running by a server that is gone (or by this one, after
    /// it moved onto a new build) is a yes again, or ends as the JSON its
    /// command left says; one whose command still runs, one this server
    /// still runs, one another live server runs and a finished one stay.
    /// Taken again it is the person's yes until it ends, and cut off
    /// CUT_OFF_TRIES times it fails (docs/mcp.md, "Every command").
    #[cfg(unix)]
    #[test]
    fn a_yes_survives_its_server_stopping() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let me = u64::from(std::process::id());
        // Another live process: the test's parent (cargo).
        let other = u64::from(std::os::unix::process::parent_id());
        let now = now_ms();
        let none = json!(null);
        let runs = [
            ("a-1", "running", none.clone(), none.clone()),
            ("b-2", "running", json!(me), none.clone()),
            ("c-3", "running", json!(me), none.clone()),
            ("d-4", "running", json!(other), none.clone()),
            ("e-5", "landed", json!(me), none.clone()),
            ("f-6", "running", none.clone(), json!(other)),
            ("g-7", "running", none.clone(), none.clone()),
        ];
        for (id, state, pid, child) in &runs {
            let mut ran = json!({"by": "runner", "state": state, "at_ms": now - 1000,
                "pid": pid, "child": child});
            if *state == "landed" {
                ran["done_ms"] = json!(now);
            }
            let v = json!({"id": id, "made_ms": 1, "state": "running", "ran": ran});
            write(home, &v).unwrap();
        }
        let g_out = run_files(home, "g-7").0;
        std::fs::write(&g_out, r#"{"landed": "abc", "lines": ["PASS"]}"#).unwrap();
        let mut ended = end_dead_runs(home, |id| id == "c-3");
        ended.sort();
        assert_eq!(ended, ["a-1", "b-2", "g-7"]);
        // Cut off: a yes again.
        let a = read(home, "a-1").unwrap();
        assert!(is_yes(&a, now_ms()) && a["ran"].is_null(), "{a}");
        assert_eq!(a["cut_off"], 1);
        // Ended while no server watched: as its JSON says.
        let g = read(home, "g-7").unwrap();
        assert_eq!(g["state"], "used");
        assert_eq!(g["ran"]["state"], "landed");
        assert!(!g_out.exists());
        for id in ["c-3", "d-4", "f-6"] {
            assert_eq!(read(home, id).unwrap()["ran"]["state"], "running", "{id}");
        }
        assert_eq!(read(home, "e-5").unwrap()["ran"]["state"], "landed");
        // Taken again, it is running, not used, until its run ends.
        let v = claim_for_runner(home, "a-1").unwrap();
        assert_eq!(v["state"], "running");
        assert!(claim_for_runner(home, "a-1").is_none(), "taken once");
        // Cut off again and again: it fails rather than run forever.
        let cut = json!({"by": "runner", "state": "running", "at_ms": 5});
        mark(home, "a-1", "ran", cut).unwrap();
        mark(home, "a-1", "cut_off", json!(CUT_OFF_TRIES - 1)).unwrap();
        assert_eq!(end_dead_runs(home, |id| id == "c-3"), ["a-1"]);
        let a = read(home, "a-1").unwrap();
        assert_eq!(a["state"], "used");
        assert_eq!(a["ran"]["state"], "failed");
        assert_eq!(a["ran"]["done_ms"], 5);
        assert!(a["ran"]["lines"][0].as_str().unwrap().starts_with(DIED));
        // Once ended, it isn't ended again.
        assert!(end_dead_runs(home, |id| id == "c-3").is_empty());
    }

    /// GitHub issue 85: a yes not taken in 30 minutes stopped showing and
    /// was dropped with no word. It comes back as an open card that says
    /// why, to answer again. A yes still in hand stays a yes: a fresh one,
    /// one the runner holds for the cards it stands on, one put back for a
    /// minute. A yes the runner took is running, not a yes, however long
    /// its gate takes; and a run whose command is still alive is waited
    /// for past any time, never made a yes again to run beside itself.
    #[cfg(unix)]
    #[test]
    fn a_yes_nobody_ran_comes_back_as_an_open_card() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let now = now_ms();
        let old = now - YES_FOR_MS - 1000;
        let yes = |id: &str, extra: Value| {
            let mut v = json!({"id": id, "made_ms": old - 5000, "state": "yes",
                "answered_ms": old, "words": "the roof first"});
            for (k, x) in extra.as_object().unwrap() {
                v[k] = x.clone();
            }
            write(home, &v).unwrap();
        };
        yes("a-1", json!({"answered_by": "the gate"}));
        yes("b-2", json!({"answered_ms": now - 60_000}));
        yes("c-3", json!({"after_held_ms": now - 5000}));
        yes("d-4", json!({"kept_until_ms": now + 30_000}));
        // Taken by the runner 3 hours ago, its server gone, its command (a
        // gate in line behind another) still alive: this test's own process.
        let me = u64::from(std::process::id());
        let long = now - 3 * 60 * 60 * 1000;
        let run = json!({"id": "e-5", "made_ms": long, "state": "running", "answered_ms": long,
            "ran": {"by": "runner", "state": "running", "at_ms": long, "child": me}});
        write(home, &run).unwrap();
        // Before: a-1 was no yes and no open card, on no page and in no list.
        assert!(!shown(home).iter().any(|v| v["id"] == json!("a-1")));
        assert_eq!(reopen_unrun_yeses(home), ["a-1"]);
        let a = read(home, "a-1").unwrap();
        assert!(is_open(&a, now_ms()), "{a}");
        assert_eq!(a["came_back"]["why"], CAME_BACK);
        assert_eq!(a["came_back"]["said_ms"], old);
        assert!(a["answered_ms"].is_null() && a["answered_by"].is_null());
        assert_eq!(a["words"], "the roof first");
        assert!(shown(home).iter().any(|v| v["id"] == json!("a-1")));
        assert!(pending(home).iter().any(|v| v["id"] == json!("a-1")));
        for id in ["b-2", "c-3", "d-4"] {
            let v = read(home, id).unwrap();
            assert!(is_yes(&v, now_ms()) && v["came_back"].is_null(), "{v}");
        }
        // It came back once; answered again it is a yes with no such word.
        assert!(reopen_unrun_yeses(home).is_empty());
        let a = answer(home, "a-1", Answer::Yes).unwrap();
        assert!(is_yes(&a, now_ms()) && a["came_back"].is_null(), "{a}");
        // A card made a week ago waits its week again from when it came back.
        let week = json!({"id": "f-6", "made_ms": now - OPEN_FOR_MS - 1000, "state": "yes",
            "answered_ms": old});
        write(home, &week).unwrap();
        assert_eq!(reopen_unrun_yeses(home), ["f-6"]);
        assert!(is_open(&read(home, "f-6").unwrap(), now_ms()));
        // The run still alive: left running by the look for dead runs, and
        // by this one, so nothing queues it a second time.
        assert!(end_dead_runs(home, |_| false).is_empty());
        let e = read(home, "e-5").unwrap();
        assert_eq!(
            (&e["state"], &e["ran"]["state"]),
            (&json!("running"), &json!("running"))
        );
        assert!(claim_for_runner(home, "e-5").is_none());
        // Its pid given to another process since (the start doesn't match):
        // the run is over, and its yes is the runner's to run again.
        mark(
            home,
            "e-5",
            "ran",
            json!({"by": "runner", "state": "running", "at_ms": long,
            "child": me, "child_started_ms": 1}),
        )
        .unwrap();
        assert_eq!(end_dead_runs(home, |_| false), ["e-5"]);
        assert!(is_yes(&read(home, "e-5").unwrap(), now_ms()));
    }

    /// GitHub issues 85 and 86: a card named a patch in its worker's
    /// worktree, the tree was removed, and the landing failed (three cards).
    /// A card keeps its own copy from the moment it is made, and its yes's
    /// run reads that; the ask keeps the call's own arguments, which its
    /// key is made of.
    #[test]
    fn a_cards_patch_outlives_its_workers_tree() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let tree = d.path().join("trees/s1");
        std::fs::create_dir_all(&tree).unwrap();
        let patch = tree.join("fix.patch");
        let text = "--- a/rooftop/model.toml\n+++ b/rooftop/model.toml\n@@ -1 +1 @@\n-a\n+b\n";
        std::fs::write(&patch, text).unwrap();
        let p = patch.to_string_lossy().into_owned();
        let argv = vec!["rooftop".to_owned(), "--patch".to_owned(), p.clone()];
        let vals = vec![("game".to_owned(), "rooftop".to_owned())];
        let a = make(&home, &new(&argv, &vals)).unwrap();
        let id = a["id"].as_str().unwrap();
        let copy = patch_copy(&home, id);
        assert_eq!(a["patch"], json!(copy.to_string_lossy()));
        assert_eq!(a["argv"], json!(argv), "the call's own arguments");
        assert_eq!(a["key"], json!(key("registry publish", &argv)));
        // The worker's tree goes.
        std::fs::remove_dir_all(&tree).unwrap();
        let run = run_argv(&read(&home, id).unwrap());
        assert_eq!(run, ["rooftop", "--patch", copy.to_string_lossy().as_ref()]);
        assert_eq!(std::fs::read_to_string(&run[2]).unwrap(), text);
        // The copy is no card: the list of asks is as before.
        assert_eq!(all(&home).len(), 1);
        // A card with no patch, and one whose copy is gone, run as called.
        let plain = vec!["--target".to_owned(), "/tmp/r".to_owned()];
        let b = make(&home, &new(&plain, &[])).unwrap();
        assert!(b["patch"].is_null());
        assert_eq!(run_argv(&b), plain);
        std::fs::remove_file(&copy).unwrap();
        assert_eq!(run_argv(&read(&home, id).unwrap()), argv);
    }

    /// Row trouble-card-failed-in-the-last-hour-283280: a card whose
    /// command printed JSON failed with `}` as its why. Its last words are
    /// read out of the JSON's tail; a plain line is kept as it is.
    #[test]
    fn a_runs_why_is_read_out_of_its_json_tail() {
        let ran = |lines: Value| json!({"ran": {"state": "failed", "lines": lines}});
        let tail = ran(json!([
            "    \"FAIL (batch): still being built\",",
            "    \"the train was stopped before it decided this row\"",
            "  ],",
            "  \"stopped\": true",
            "}",
            "(ran in /g)"
        ]));
        assert_eq!(
            ran_why(&tail).as_deref(),
            Some("the train was stopped before it decided this row")
        );
        let keyed = ran(json!([
            "{",
            "  \"error\": \"no \\\"rooftop\\\" here\",",
            "  \"ok\": false",
            "}"
        ]));
        assert_eq!(ran_why(&keyed).as_deref(), Some("no \"rooftop\" here"));
        let plain = ran(json!([
            "FAIL (patch): it conflicts in x.rs",
            "",
            "(ran in /g)"
        ]));
        assert_eq!(
            ran_why(&plain).as_deref(),
            Some("FAIL (patch): it conflicts in x.rs")
        );
        assert_eq!(ran_why(&ran(json!(["}", "(ran in /g)"]))), None);
        assert_eq!(ran_why(&json!({})), None);
    }

    /// A card's read, change and write goes through its lock: two threads
    /// that each change it 100 times leave all 200 changes, a yes is claimed
    /// by one of many claimers, and a card that doesn't parse is left as it is.
    #[test]
    fn a_cards_changes_go_through_its_lock() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().to_path_buf();
        write(&home, &json!({"id": "t-1", "made_ms": 1, "state": "open"})).unwrap();
        let bumpers: Vec<_> = ["a", "b"]
            .into_iter()
            .map(|k| {
                let home = home.clone();
                std::thread::spawn(move || {
                    for _ in 0..100 {
                        update(&home, "t-1", |v| {
                            v[k] = json!(v[k].as_u64().unwrap_or(0) + 1);
                            Ok(())
                        })
                        .unwrap();
                    }
                })
            })
            .collect();
        for b in bumpers {
            b.join().unwrap();
        }
        let v = read(&home, "t-1").unwrap();
        assert_eq!((v["a"].as_u64(), v["b"].as_u64()), (Some(100), Some(100)));
        // Many claimers of one yes: one takes it.
        let yes = json!({"id": "y-1", "made_ms": 1, "state": "yes", "answered_ms": now_ms()});
        write(&home, &yes).unwrap();
        let claimers: Vec<_> = (0..8)
            .map(|_| {
                let home = home.clone();
                std::thread::spawn(move || claim_for_runner(&home, "y-1").is_some())
            })
            .collect();
        let took = claimers
            .into_iter()
            .map(|c| c.join().unwrap())
            .filter(|t| *t)
            .count();
        assert_eq!(took, 1);
        // A card that doesn't parse is an error and isn't written over.
        let f = file(&home, "t-1").unwrap();
        std::fs::write(&f, "{\"id\": \"t-1\", \"sta").unwrap();
        assert!(mark(&home, "t-1", "row_settled", json!(true)).is_err());
        assert_eq!(
            std::fs::read_to_string(&f).unwrap(),
            "{\"id\": \"t-1\", \"sta"
        );
    }

    /// A gate that couldn't land for a cause outside its patch keeps the
    /// person's yes: a yes again, waiting a minute, up to KEPT_TRIES times;
    /// then the failure uses it. A failed check is no such cause.
    #[test]
    fn a_yes_is_kept_when_its_gate_fails_outside_the_patch() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let v = json!({"id": "k-1", "made_ms": 1, "state": "yes",
            "answered_ms": now_ms(), "command": "tool gate"});
        write(home, &v).unwrap();
        let lock = br#"{"verdict": "FAIL", "phase": "ready", "not_the_patch": true,
            "why": "git's index.lock is there"}"#;
        let check = br#"{"verdict": "FAIL", "phase": "lanes", "not_the_patch": false,
            "why": "cargo test failed"}"#;
        assert_eq!(
            not_the_patch(lock).as_deref(),
            Some("git's index.lock is there")
        );
        assert_eq!(not_the_patch(check), None);
        assert_eq!(not_the_patch(b"not json"), None);
        for n in 1..=KEPT_TRIES {
            claim_for_runner(home, "k-1").unwrap();
            assert_eq!(keep_yes(home, "k-1", "git's index.lock is there"), Ok(true));
            let a = read(home, "k-1").unwrap();
            assert_eq!(a["state"], "yes");
            assert_eq!(a["kept"], n);
            assert!(a["ran"].is_null(), "{a}");
            assert!(is_yes(&a, now_ms()));
            assert!(kept_waits(&a, now_ms()), "it waits its minute");
            assert!(!kept_waits(&a, now_ms() + KEPT_WAIT_MS));
            // Kept past the yes's own half hour, it is still a yes.
            assert!(is_yes(&a, a["answered_ms"].as_u64().unwrap() + YES_FOR_MS));
        }
        claim_for_runner(home, "k-1").unwrap();
        assert_eq!(keep_yes(home, "k-1", "still locked"), Ok(false));
        assert_eq!(read(home, "k-1").unwrap()["state"], "running");
    }

    /// Row trouble-card-failed-in-the-last-hour-users-alex-981dc2: a yes
    /// whose gate couldn't land because the games checkout held uncommitted
    /// changes to a file of its patch was used up after KEPT_TRIES minutes,
    /// while the person was still at that file. It waits for them past
    /// that, a minute at a time, up to a day; any other cause still stops
    /// at KEPT_TRIES.
    #[test]
    fn a_yes_waits_on_a_checkout_with_the_patchs_files_changed() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let v = json!({"id": "k-2", "made_ms": 1, "state": "yes",
            "answered_ms": now_ms(), "command": "model gate"});
        write(home, &v).unwrap();
        let why = format!(
            "/g has uncommitted changes to hilltop/themes/dusk/theme/made-from.txt, {CHECKOUT_IN_THE_WAY}"
        );
        let out = json!({"verdict": "FAIL", "phase": "ready", "not_the_patch": true, "why": why});
        let why = not_the_patch(out.to_string().as_bytes()).unwrap();
        for n in 1..=KEPT_TRIES * 10 {
            claim_for_runner(home, "k-2").unwrap();
            assert_eq!(keep_yes(home, "k-2", &why), Ok(true), "try {n}");
            let a = read(home, "k-2").unwrap();
            assert_eq!((&a["state"], &a["kept"]), (&json!("yes"), &json!(n)));
            assert!(kept_waits(&a, now_ms()), "it waits its minute");
        }
        assert_eq!(kept_tries(&why), 24 * 60);
        assert_eq!(kept_tries("git's index.lock is there"), KEPT_TRIES);
        // A day of minutes on, the failure uses it.
        update(home, "k-2", |v| {
            v["kept"] = json!(kept_tries(&why));
            Ok(())
        })
        .unwrap();
        claim_for_runner(home, "k-2").unwrap();
        assert_eq!(keep_yes(home, "k-2", &why), Ok(false));
        assert_eq!(read(home, "k-2").unwrap()["state"], "running");
    }

    /// A run no one saw exit is judged by its JSON alone.
    #[test]
    fn a_run_that_outlived_its_server_ends_as_its_json_says() {
        let st = |out: &[u8]| outcome(None, out, b"").0;
        let landed = br#"{"landed": "abc", "lines": ["PASS"]}"#;
        assert_eq!(st(landed), "landed");
        assert_eq!(outcome(Some(false), landed, b"").0, "failed");
        assert_eq!(st(br#"{"error": "no"}"#), "failed");
        assert_eq!(st(br#"{"verdict": "FAIL"}"#), "failed");
        assert_eq!(st(br#"{"verdict": "PASS"}"#), "passed");
    }

    /// A gate's card says what lands in the patch's own words and the
    /// files it changes.
    #[test]
    fn a_gate_card_says_what_lands() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("x.patch");
        std::fs::write(&p, "diff --git a/g/model.toml b/g/model.toml\n--- a/g/model.toml\n+++ b/g/model.toml\n@@ -1 +1 @@\n-a\n+b\n").unwrap();
        let path = p.to_string_lossy().to_string();
        let argv: Vec<String> = Vec::new();
        let values = vec![
            ("game".to_owned(), "g".to_owned()),
            ("patch".to_owned(), path),
            ("message".to_owned(), "The ball bounces".to_owned()),
        ];
        let n = New {
            command: "model gate",
            needs: Ask::Publish,
            ..new(&argv, &values)
        };
        let s = says(&n);
        assert!(s.starts_with("Land \"The ball bounces\" of g"), "{s}");
        assert!(s.contains("It changes g/model.toml."), "{s}");
        // A long message: its first sentence and what to expect, in brief,
        // and the card's words within the most a card says.
        let long = format!(
            "The ball bounces (as the original's $1234 does over its sixteen frames of flight). {} Expect: the ball lands on frame 40. Checked: {}",
            "It reads the table again. ".repeat(80),
            "every clip. ".repeat(80)
        );
        let values = vec![
            ("game".to_owned(), "g".to_owned()),
            ("message".to_owned(), long),
        ];
        let n = New {
            command: "model gate",
            needs: Ask::Publish,
            ..new(&argv, &values)
        };
        let s = says(&n);
        assert_eq!(
            s,
            "What you will see: the ball lands on frame 40. YES, LAND IT puts this change in g once it passes the game's checks."
        );
        let many = "word ".repeat(400);
        let c = capped(&many);
        assert_eq!(c.split_whitespace().count(), CARD_WORDS);
        assert!(c.ends_with("word..."), "{c}");
        assert_eq!(capped("a few words"), "a few words");
    }

    /// A gate card's question is the call's plain `see` sentence and what
    /// LAND IT does, not the commit's subject (the owner, 2026-11-25: "the
    /// card on the screen right now, no fucking idea what it wants"); a
    /// clips-only change says a game from power-on is as before.
    #[test]
    fn a_gate_card_asks_what_the_person_will_see() {
        let message = "rooftop: a clip that starts while the roofer climbs puts the ladder at the wall at its start (Climb::loaded places ladder_layers' objects). Expect: in rooftop.climb-wall.001 the ladder stands at the wall. Checked: gp picture.";
        let see = "When a recording starts while the roofer is climbing, the ladder at the wall shows from its first picture, as in the original.";
        let values = vec![
            ("game".to_owned(), "rooftop".to_owned()),
            ("message".to_owned(), message.to_owned()),
            ("see".to_owned(), see.to_owned()),
        ];
        let argv: Vec<String> = vec!["--clips-only".into()];
        let n = New {
            command: "model gate",
            needs: Ask::Publish,
            ..new(&argv, &values)
        };
        assert_eq!(
            says(&n),
            "What you will see: When a recording starts while the roofer is climbing, the ladder at the wall shows from its first picture, as in the original. YES, LAND IT puts this change in rooftop once it passes the game's checks. Only clips that start in the middle of play change: a game played from power-on is as before."
        );
        // A card with no see is refused, and so is one with code in it.
        let s = |v: &[(&str, &str)]| -> Vec<(String, String)> {
            v.iter()
                .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                .collect()
        };
        let none = |_: &str| false;
        let card = [
            ("game", "rooftop"),
            ("clip", "rooftop.climb-wall.001"),
            ("frames", "0-2"),
            ("look", "game"),
        ];
        let why = gate_card_refused(&s(&card), none).unwrap();
        assert!(why.contains("add see SENTENCE"), "{why}");
        let seeing = |words: &str| {
            let mut v = s(&card);
            v.push(("see".to_owned(), words.to_owned()));
            gate_card_refused(&v, none)
        };
        for code in [
            "in rooftop.climb-wall.001 the ladder shows",
            "Climb::loaded places the ladder",
            "ladder_layers are read",
            "the byte at 0x1234 is set",
            "lib.rs reads it",
        ] {
            let why = seeing(code).unwrap_or_else(|| panic!("{code} passed"));
            assert!(why.contains("see sentence has"), "{why}");
        }
        assert!(seeing(see).is_none());
    }

    /// Cards of one command read apart (card-first-lines-say-what-differs:
    /// three tool gate cards each read "Land a change to Game Printer
    /// itself", three paid cards for three pictures the same): a tool
    /// gate's first line is its message's first sentence (or its mail's
    /// subject) with its rows; a paid generate's names the picture or
    /// cells, the model and the cost; and a row's open cards that differ by
    /// one argument are grouped, each with its own value of it.
    #[test]
    fn cards_of_one_command_say_what_differs() {
        let d = tempfile::tempdir().unwrap();
        let mail = d.path().join("train.patch");
        std::fs::write(
            &mail,
            "From 1234 Mon Sep 17 00:00:00 2001\nFrom: A <a@b>\nSubject: [PATCH] The ladder\n leans on the wall. Expect: it leans.\n\n---\ndiff --git a/crates/x/src/lib.rs b/crates/x/src/lib.rs\n",
        )
        .unwrap();
        let mail = mail.to_string_lossy().to_string();
        let s = |v: &[(&str, &str)]| -> Vec<(String, String)> {
            v.iter()
                .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                .collect()
        };
        let argv: Vec<String> = Vec::new();
        let gate = |values: &[(String, String)]| {
            let n = New {
                command: "tool gate",
                ..new(&argv, values)
            };
            (line(&n), says(&n))
        };
        let a = s(&[
            ("patch", "/nowhere/a.patch"),
            ("message", "Rooftop's roofer climbs. Expect: he climbs."),
            ("batch", "rooftop/roofer-climbs"),
        ]);
        let b = s(&[
            ("patch", "/nowhere/b.patch"),
            (
                "message",
                "Hilltop's goat jumps (a long aside about the goat's frames).",
            ),
            ("batch", "hilltop/goat-jumps"),
            ("batch", "hilltop/goat-lands"),
        ]);
        let c = s(&[("patch", &mail)]);
        let (la, sa) = gate(&a);
        let (lb, sb) = gate(&b);
        let (lc, sc) = gate(&c);
        assert_eq!(
            la.as_deref(),
            Some("Land in Game Printer: Rooftop's roofer climbs (for roofer-climbs)")
        );
        assert_eq!(
            lb.as_deref(),
            Some("Land in Game Printer: Hilltop's goat jumps (for goat-jumps, goat-lands)")
        );
        assert_eq!(
            lc.as_deref(),
            Some("Land in Game Printer: The ladder leans on the wall")
        );
        assert!(
            sa.contains("\"Rooftop's roofer climbs\", for roofer-climbs."),
            "{sa}"
        );
        assert!(sb.contains("goat-jumps"), "{sb}");
        assert!(sc.contains("It changes crates/x/src/lib.rs."), "{sc}");
        let long = "word ".repeat(60);
        let (ll, _) = gate(&s(&[("patch", "/p"), ("message", &long)]));
        let ll = ll.unwrap();
        assert!(
            ll.chars().count() <= LINE_CHARS + 22 && ll.ends_with("..."),
            "{ll}"
        );
        // A decision kept as the person's: which pictures, whose, why.
        let keep = |values: &[(String, String)]| {
            says(&New {
                command: "theme element keep",
                needs: Ask::Replace,
                ..new(&[], values)
            })
        };
        assert_eq!(
            keep(&s(&[
                ("game", "rooftop"),
                ("theme", "ink"),
                ("ids", "wall"),
                ("ids", "cup"),
                ("why", "They read well."),
            ])),
            "Write down, as decided by the owner, that these pictures of the theme ink of rooftop are kept as they ship and counted, not made again: wall, cup. Why: They read well."
        );
        assert_eq!(
            keep(&s(&[
                ("game", "rooftop"),
                ("theme", "ink"),
                ("plan", "keep.json"),
                ("by", "lead"),
            ])),
            "Write down, as decided by lead, that these pictures of the theme ink of rooftop are kept as they ship and counted, not made again: the elements of the plan keep.json."
        );
        // The same for poses' approved pictures, kept or taken back.
        let pose_keep = |argv: &[&str], values: &[(String, String)]| {
            let argv: Vec<String> = argv.iter().map(|x| (*x).to_owned()).collect();
            says(&New {
                command: "theme pose keep",
                needs: Ask::Replace,
                ..new(&argv, values)
            })
        };
        assert_eq!(
            pose_keep(
                &[],
                &s(&[
                    ("game", "rooftop"),
                    ("theme", "ink"),
                    ("cells", "R02"),
                    ("cells", "R05"),
                    ("why", "The old ones read better."),
                ])
            ),
            "Write down, as decided by the owner, that the approved pictures of these poses of the theme ink of rooftop stay as they are and are counted, not made again: R02, R05. Why: The old ones read better."
        );
        assert_eq!(
            pose_keep(
                &["--remove"],
                &s(&[("game", "rooftop"), ("theme", "ink"), ("cells", "R02")])
            ),
            "Take back the decision that the approved pictures of these poses of the theme ink of rooftop stay as they are: R02. They count as not done again where they did before it."
        );
        // Approvals entered for the owner: which poses, and what follows.
        let pose_approve = |argv: &[&str], values: &[(String, String)]| {
            let argv: Vec<String> = argv.iter().map(|x| (*x).to_owned()).collect();
            says(&New {
                command: "theme pose approve",
                needs: Ask::Replace,
                ..new(&argv, values)
            })
        };
        assert_eq!(
            pose_approve(
                &[],
                &s(&[
                    ("game", "rooftop"),
                    ("theme", "ink"),
                    ("cells", "R02"),
                    ("cells", "R05=ab12cd34"),
                ])
            ),
            "Approve, as your picks, these poses of the theme ink of rooftop, each with its newest picture or the one named after =: R02, R05=ab12cd34."
        );
        assert!(
            pose_approve(
                &["--land", "--commit", "Approve R02"],
                &s(&[("game", "rooftop"), ("theme", "ink"), ("cells", "R02")])
            )
            .ends_with(": R02. Then apply the approvals' patch in the games checkout and commit it there, without pushing.")
        );
        // An approval taken off for the owner: which poses, the why, and
        // what follows.
        let pose_unapprove = |argv: &[&str], values: &[(String, String)]| {
            let argv: Vec<String> = argv.iter().map(|x| (*x).to_owned()).collect();
            says(&New {
                command: "theme pose unapprove",
                needs: Ask::Replace,
                ..new(&argv, values)
            })
        };
        assert_eq!(
            pose_unapprove(
                &[],
                &s(&[
                    ("game", "rooftop"),
                    ("theme", "ink"),
                    ("cells", "W02"),
                    ("cells", "W03"),
                    ("why", "The earlier one reads better."),
                ])
            ),
            "Take the approval off, as your decision, these poses of the theme ink of rooftop: W02, W03. The theme's pictures are not changed. Why: The earlier one reads better."
        );
        assert!(
            pose_unapprove(
                &["--land", "--commit", "Take W02 off"],
                &s(&[("game", "rooftop"), ("theme", "ink"), ("cells", "W02"), ("why", "x")])
            )
            .ends_with("Why: x Then write the same into the theme's source in the games checkout and commit it there, without pushing.")
        );
        // Keeping what is approved over the rounds made since.
        let argv: Vec<String> = Vec::new();
        assert_eq!(
            says(&New {
                command: "theme pending say",
                needs: Ask::Replace,
                ..new(
                    &argv,
                    &s(&[
                        ("game", "rooftop"),
                        ("theme", "ink"),
                        ("keep-approved", "keg"),
                    ])
                )
            }),
            "Write down, as your decision, that what is approved stays for these of the theme ink of rooftop, and that the rounds made since its approval are turned down: keg. Nothing is approved and no picture changes."
        );
        // Paid generate cards: the picture or cells, the model, the cost.
        let paid = |args: &[&str], values: &[(String, String)], cost: Option<&str>| {
            let argv: Vec<String> = args.iter().map(|x| (*x).to_owned()).collect();
            let n = New {
                command: "theme generate",
                needs: Ask::Spend,
                cost: cost.map(str::to_owned),
                ..new(&argv, values)
            };
            (line(&n).unwrap(), says(&n))
        };
        let (l1, s1) = paid(
            &[],
            &s(&[
                ("game", "rooftop"),
                ("picture", "glass-break"),
                ("style", "ink"),
            ]),
            Some("about $0.40"),
        );
        assert_eq!(
            l1,
            "Pay Runway for picture glass-break of rooftop on gen4_image, about $0.40"
        );
        assert!(
            s1.contains("draw picture glass-break of rooftop on gen4_image."),
            "{s1}"
        );
        let (l2, s2) = paid(
            &["--enhance"],
            &s(&[
                ("game", "rooftop"),
                ("only", "R01,R02"),
                ("only", "R07"),
                ("enhance-model", "gpt_image_2"),
            ]),
            Some("about $0.30 for 3 pictures"),
        );
        assert_eq!(
            l2,
            "Pay Runway for cells R01, R02, R07 of rooftop on gpt_image_2, about $0.30 for 3 pictures"
        );
        assert!(s2.contains("from your ROM"), "{s2}");
        let (l3, _) = paid(&["--enhance", "--again"], &s(&[("game", "rooftop")]), None);
        assert_eq!(
            l3,
            "Pay Runway for the cells on the make-again list of rooftop on seedream5.5"
        );
        let (l4, _) = paid(&[], &s(&[("game", "hilltop"), ("style", "ink")]), None);
        assert_eq!(
            l4,
            "Pay Runway for every picture of a theme in style ink of hilltop"
        );
        // Other commands keep the page's own first line.
        assert!(line(&new(&argv, &[])).is_none());
        // A row's open cards that differ by one argument go together.
        let card = |id: &str, row: &str, argv: &[&str]| json!({"id": id, "command": "theme generate", "row": row, "state": "open", "argv": argv});
        let g = |only: &'static str| ["rooftop", "--style", "ink", "--enhance", "--only", only];
        let cards = vec![
            card("c3", "rooftop/bartender", &g("R03")),
            card("c2", "rooftop/bartender", &g("R02")),
            card("o1", "rooftop/guest", &g("G01")),
            card("c1", "rooftop/bartender", &g("R01")),
            // Two arguments apart from the others: on its own.
            card(
                "x1",
                "rooftop/bartender",
                &["rooftop", "--style", "pen", "--enhance", "--only", "R09"],
            ),
            // Answered: not grouped.
            json!({"id": "y1", "command": "theme generate", "row": "rooftop/bartender",
                "state": "yes", "argv": g("R04")}),
        ];
        let marked = mark_groups(cards);
        let of = |id: &str| {
            marked
                .iter()
                .find(|c| c["id"] == json!(id))
                .unwrap()
                .clone()
        };
        for (id, cell) in [("c3", "R03"), ("c2", "R02"), ("c1", "R01")] {
            let c = of(id);
            assert_eq!(
                c["group"],
                json!({"id": "c3", "n": 3, "by": "--only", "row": "rooftop/bartender"}),
                "{id}"
            );
            assert_eq!(c["differs"], json!(cell));
        }
        for id in ["o1", "x1", "y1"] {
            assert!(of(id)["group"].is_null(), "{id}");
        }
        // A switch one card has and another hasn't.
        let marked = mark_groups(vec![
            card("a", "hilltop/goat", &["hilltop", "--style", "ink"]),
            card(
                "b",
                "hilltop/goat",
                &["hilltop", "--style", "ink", "--again"],
            ),
        ]);
        assert_eq!(marked[0]["group"]["by"], json!("--again"));
        assert_eq!(marked[0]["differs"], json!("not given"));
        assert_eq!(marked[1]["differs"], json!("given"));
    }

    /// A model gate card carries the clip and frames its call names, and
    /// one with no clip (or no frames) is refused; a dry run, an import and
    /// a score-only run aren't (look-cards-carry-their-clip).
    #[test]
    fn a_gate_card_carries_its_clip() {
        let d = tempfile::tempdir().unwrap();
        let s = |v: &[(&str, &str)]| -> Vec<(String, String)> {
            v.iter()
                .map(|(a, b)| ((*a).to_owned(), (*b).to_owned()))
                .collect()
        };
        let none = |_: &str| false;
        let bare = s(&[("game", "rooftop"), ("patch", "x.patch")]);
        assert!(gate_card_refused(&bare, none).is_some());
        assert!(gate_card_refused(&bare, |n| n == "dry-run").is_none());
        assert!(gate_card_refused(&bare, |n| n == "import").is_none());
        let no_frames = s(&[("game", "rooftop"), ("clip", "rooftop.attract.001")]);
        assert!(gate_card_refused(&no_frames, none).is_some());
        let full = s(&[
            ("game", "rooftop"),
            ("clip", "rooftop.attract.001"),
            ("frames", "761-763"),
            ("look", "game"),
            ("see", "The roof's edge shows as in the original."),
        ]);
        assert!(gate_card_refused(&full, none).is_none());
        let argv: Vec<String> = Vec::new();
        let n = New {
            command: "model gate",
            ..new(&argv, &full)
        };
        let v = make(d.path(), &n).unwrap();
        assert_eq!(
            v["clip"],
            json!({"id": "rooftop.attract.001", "from": 761, "to": 763, "look": "game"})
        );
        assert_eq!(
            gate_clip(&s(&[("clip", "credit-line/2"), ("frames", "5")])),
            Some(json!({"mechanic": "credit-line", "n": 2, "from": 5, "to": 5}))
        );
        assert_eq!(gate_clip(&s(&[("clip", "3"), ("frames", "9-4")])), None);
    }

    fn new<'a>(argv: &'a [String], values: &'a [(String, String)]) -> New<'a> {
        New {
            command: "registry publish",
            argv,
            values,
            about: "Publish a package",
            needs: Ask::Publish,
            cost: None,
            plan: None,
            held: None,
            step: None,
        }
    }

    #[test]
    fn a_yes_is_used_once_and_a_no_keeps_refusing() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        let argv = vec!["--target".to_owned(), "/tmp/r".to_owned()];
        let vals = vec![("target".to_owned(), "/tmp/r".to_owned())];
        let k = key("registry publish", &argv);
        assert_eq!(find(home, None, &k), Found::None);
        let a = make(home, &new(&argv, &vals)).unwrap();
        let id = a["id"].as_str().unwrap();
        assert!(a["says"].as_str().unwrap().contains("to /tmp/r"));
        assert!(matches!(find(home, Some(id), &k), Found::Open(_)));
        assert_eq!(pending(home).len(), 1);
        answer(home, id, Answer::Yes).unwrap();
        assert!(answer(home, id, Answer::No).is_err(), "answered once");
        assert!(matches!(find(home, Some(id), &k), Found::Yes(_)));
        assert_eq!(find(home, Some(id), &k), Found::None, "used");
        assert!(pending(home).is_empty());
        // Another ask, answered no.
        let b = make(home, &new(&argv, &vals)).unwrap();
        let id = b["id"].as_str().unwrap();
        answer_with(home, id, Answer::No, "  the hat is too wide  ").unwrap();
        assert_eq!(
            read(home, id).unwrap()["words"],
            json!("the hat is too wide")
        );
        assert!(matches!(find(home, Some(id), &k), Found::No(_)));
        assert!(matches!(find(home, None, &k), Found::No(_)));
        // A changed argument is another call.
        let other = key("registry publish", &["--target".into(), "/tmp/s".into()]);
        assert!(matches!(find(home, Some(id), &other), Found::Other(_)));
        assert_eq!(find(home, None, &other), Found::None);
    }

    /// #175: gp serve's record is serve.json, with its pid, port and games
    /// checkout; a gp serve on an older build wrote page.json, which is
    /// read only when there is no serve.json. A dead pid is no gp serve.
    #[test]
    fn gp_serve_s_record_is_serve_json_and_page_json_still_reads() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        assert_eq!(served(home), None);
        assert!(!page_served(home));
        // An older gp serve's page.json: found, with no games.
        let serve_dir = home.join("work/serve");
        std::fs::create_dir_all(&serve_dir).unwrap();
        std::fs::write(
            old_serve_file(home),
            json!({"pid": std::process::id(), "port": 7796}).to_string(),
        )
        .unwrap();
        assert!(page_served(home));
        assert_eq!(served_port(home), Some(7796));
        assert_eq!(served_games(home), None);
        // A gp serve on this build: serve.json, read first, with its games.
        let games = home.join("games");
        mark_served(home, 7801, Some(&games)).unwrap();
        assert!(serve_file(home).ends_with("work/serve/serve.json"));
        assert_eq!(served_port(home), Some(7801));
        assert_eq!(served_games(home), Some(games));
        // A record whose process is gone is no gp serve.
        std::fs::write(
            serve_file(home),
            json!({"pid": u32::MAX, "port": 7801}).to_string(),
        )
        .unwrap();
        assert_eq!(served(home), None);
        assert_eq!(served_port(home), None);
    }

    /// GitHub issue 293: gp serve's record goes when it stops (only its
    /// own), an older build's page.json goes when it starts, and a record
    /// whose pid is gone, or is a later process's, is no server.
    #[test]
    fn a_stopped_gp_serve_s_record_is_no_server() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        std::fs::create_dir_all(home.join("work/serve")).unwrap();
        std::fs::write(
            old_serve_file(home),
            json!({"pid": u32::MAX, "port": 7796}).to_string(),
        )
        .unwrap();
        mark_served(home, 7801, None).unwrap();
        assert!(!old_serve_file(home).exists(), "the older record is gone");
        assert_eq!(served_port(home), Some(7801));
        unmark_served(home);
        assert!(!serve_file(home).exists());
        assert_eq!(served(home), None);
        // Another process's record is left.
        let other = json!({"pid": u32::MAX, "port": 7801}).to_string();
        std::fs::write(serve_file(home), &other).unwrap();
        unmark_served(home);
        assert_eq!(std::fs::read_to_string(serve_file(home)).unwrap(), other);
        // A pid gone is no server.
        let mut gone = std::process::Command::new("true").spawn().unwrap();
        let pid = gone.id();
        gone.wait().unwrap();
        std::fs::write(
            serve_file(home),
            json!({"pid": pid, "port": 7801, "started_ms": now_ms()}).to_string(),
        )
        .unwrap();
        assert_eq!(served(home), None);
        // A live pid that began after the record was written is another
        // process than the one that wrote it.
        std::fs::write(
            serve_file(home),
            json!({"pid": std::process::id(), "port": 7801, "started_ms": 1}).to_string(),
        )
        .unwrap();
        assert_eq!(served(home), None);
    }

    /// GitHub issue 293: the start time of a record's process is read once
    /// and kept a while, not on every call, and a pid a later process has
    /// is still no server, from what is kept as from a fresh read.
    #[test]
    fn a_reused_pid_is_no_server_and_its_start_is_read_once() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path();
        std::fs::create_dir_all(home.join("work/serve")).unwrap();
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let pid = u64::from(child.id());
        let kept = |pid: u64| {
            STARTS
                .lock()
                .unwrap()
                .iter()
                .find(|(p, _, _)| *p == pid)
                .map(|(_, at, s)| (*at, *s))
        };
        // A record written an hour before its pid's process began.
        let early = now_ms() - 3_600_000;
        std::fs::write(
            serve_file(home),
            json!({"pid": pid, "port": 7801, "started_ms": early}).to_string(),
        )
        .unwrap();
        assert_eq!(served(home), None, "a reused pid");
        let first = kept(pid).expect("its start is kept");
        assert!(first.1.is_some_and(|s| s > early + 1000), "{first:?}");
        assert_eq!(served(home), None, "a reused pid, from what is kept");
        assert_eq!(kept(pid), Some(first), "read once");
        // The record its own process wrote is a server, from what is kept.
        std::fs::write(
            serve_file(home),
            json!({"pid": pid, "port": 7801, "started_ms": now_ms()}).to_string(),
        )
        .unwrap();
        assert_eq!(served_port(home), Some(7801));
        assert_eq!(kept(pid), Some(first), "read once");
        // Its process gone, it is no server.
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(served(home), None, "its process is gone");
    }
}
