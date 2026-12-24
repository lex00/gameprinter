//! The loop's steps (docs/loop.md, issue #43): every step `next` emits
//! gets a stable id, what it touches and the gp commands it runs, and the
//! steps that can run at once are all open, no two touching the same
//! thing. gp_run checks a write against them (gp_mcp::steps), and gp
//! serve's runner starts a worker on each open step of the agent's.
//!
//! An id is a hash of the step's subject, who does it, its command (its
//! words when it has none), what it touches and the facts the answer was
//! decided from, less the background's live counts, which differ between
//! the page's server and a terminal. So it stays the same while the facts
//! do, from the CLI, the MCP tool and the page alike, and a step decided
//! from facts that have changed since is a new one.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;

use clap::CommandFactory;
use serde_json::{Value, json};

use crate::next::{Act, Answer, Step, Who};

/// The id of one step decided from `facts`.
pub(crate) fn id_of(journey: &str, subject: Option<&str>, s: &Step, facts: &Value) -> String {
    let mut facts = facts.clone();
    if let Some(o) = facts.as_object_mut() {
        o.remove("background");
    }
    let what = match &s.how.cli {
        Some(c) => json!({"cli": c}),
        None => json!({"says": s.says}),
    };
    let key = json!({
        "journey": journey,
        "subject": subject,
        "who": s.who,
        "what": what,
        "touches": s.touches,
        "facts": facts,
    });
    let h = blake3::hash(key.to_string().as_bytes()).to_hex();
    format!("s{}", &h[..12])
}

/// gp's command tree, built once, on a deep thread. Building it takes about
/// 2 MB of stack in a debug build, which is all a thread from
/// `std::thread::spawn` or a test has: once the tree had grown,
/// journeys::tests::copies_are_found_where_the_tools_make_them, which gets
/// here a few calls down, overflowed its stack. Every test and every
/// thread that wants the tree takes it from here: on GitHub's Linux
/// runners hints::tests::every_command_in_the_table_is_in_the_clap_tree,
/// which built its own on the test's thread, overflowed on 2026-12-03.
pub(crate) fn root() -> &'static clap::Command {
    static ROOT: OnceLock<clap::Command> = OnceLock::new();
    ROOT.get_or_init(|| {
        crate::deep_thread::spawn(|| crate::cli_reach::hide(crate::Cli::command()))
            .join()
            .expect("building gp's command tree")
    })
}

/// `args` read as gp's command line, as `crate::Cli::try_parse_from` reads
/// them, but against [`root`], the tree built once on a deep thread. A
/// test that called `try_parse_from` built the whole tree again on its
/// own thread, 2 MB of stack: in a debug build the derive's
/// `augment_subcommands` of `gp`, `gp theme` and `gp theme look` take
/// about 640, 780 and 340 KB of it, and on 2026-12-09
/// theme_board::tests::a_box_of_a_screen_is_cut_into_a_small_piece
/// overflowed its stack there.
#[cfg(test)]
pub(crate) fn parse<I, T>(args: I) -> Result<crate::Cli, clap::Error>
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString> + Clone,
{
    use clap::FromArgMatches as _;
    let mut m = root().clone().try_get_matches_from(args)?;
    crate::Cli::from_arg_matches_mut(&mut m)
}

/// The gp commands a step's command line runs: each `gp` in it followed
/// by the longest path of words that is one of gp's commands with no
/// subcommands of its own. "gp mechanic show GAME ROW, then gp mechanic
/// say ..." runs `mechanic show` and `mechanic say`.
pub(crate) fn commands_of(cli: &str) -> Vec<String> {
    let root = root();
    let words: Vec<&str> = cli
        .split_whitespace()
        .map(|w| w.trim_end_matches([',', '.', ';', ':']))
        .collect();
    let mut out: Vec<String> = Vec::new();
    for (i, w) in words.iter().enumerate() {
        if *w != "gp" {
            continue;
        }
        let mut at = root;
        let mut path: Vec<&str> = Vec::new();
        for x in &words[i + 1..] {
            match at.find_subcommand(x) {
                Some(c) if c.get_name() != "help" => {
                    at = c;
                    path.push(x);
                }
                _ => break,
            }
        }
        let leaf = at.get_subcommands().all(|c| c.get_name() == "help");
        if !path.is_empty() && leaf {
            let p = path.join(" ");
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out
}

/// What a step touches when it names nothing itself: the row a person
/// plays, the page for the person's other steps, and the subject for
/// the agent's and the tools' (a game's folder, or one of the person's
/// copies).
fn default_touches(journey: &str, subject: Option<&str>, s: &Step) -> Vec<String> {
    match (s.who, &s.act, subject) {
        (Who::Person, Some(Act::PlayFrom { row }), Some(g)) => vec![format!("row:{g}/{row}")],
        (Who::Person, _, _) => vec!["page".into()],
        (_, _, Some(g)) if journey == "port" => vec![format!("game:{g}")],
        (_, _, Some(c)) => vec![format!("copy:{journey}/{c}")],
        (_, _, None) => vec!["home".into()],
    }
}

/// Fills in each candidate's touches, commands and id, in the order the
/// rules put them, and returns the open ones: the first, then each that
/// touches nothing an earlier open one does.
pub(crate) fn settle(
    journey: &str,
    subject: Option<&str>,
    facts: &Value,
    steps: &mut [Step],
) -> Vec<Step> {
    let mut taken: BTreeSet<String> = BTreeSet::new();
    let mut open = Vec::new();
    for s in steps.iter_mut() {
        if s.touches.is_empty() {
            s.touches = default_touches(journey, subject, s);
        }
        s.commands = s.how.cli.as_deref().map(commands_of).unwrap_or_default();
        s.id = id_of(journey, subject, s, facts);
        crate::next::for_agent(s);
        if s.touches.iter().all(|t| !clashes(&taken, t)) {
            taken.extend(s.touches.iter().cloned());
            open.push(s.clone());
        }
    }
    open
}

/// One open step as `gp loop steps` lists it, with the answer it is from.
/// A step that touches `tools` is a change to gp itself: it is listed with
/// `repo` "tools", as a tool row's step is, so its worker gets a worktree
/// of the gameprinter checkout (serve/runner.rs, in_games).
pub(crate) fn listed(a: &Answer, s: &Step) -> Value {
    let mut v = json!({
        "id": s.id,
        "journey": a.journey,
        "subject": a.subject,
        "who": s.who,
        "says": s.says,
        "commands": s.commands,
        "touches": s.touches,
        "how": s.how,
    });
    if s.touches.iter().any(|t| t == "tools") {
        v["repo"] = json!("tools");
    }
    v
}

/// What a quest-log item's step may run: the item's own record and the
/// checks, among them the play check after its commit.
pub(crate) const ROW_CLI: &str = "gp mechanic show GAME ROW, gp mechanic start GAME ROW, gp mechanic busy GAME ROW, gp mechanic log GAME ROW, gp mechanic say GAME ROW, gp mechanic queue GAME ROW, gp mechanic probe GAME, gp clip presses GAME, gp corpus import GAME, gp clip check GAME";

/// The same for a row of a game made here, with no ROM: its own checks in
/// place of a port's presses, clips and screens (crate::land::own_checks).
pub(crate) const OWN_ROW_CLI: &str = "gp mechanic show GAME ROW, gp mechanic start GAME ROW, gp mechanic busy GAME ROW, gp mechanic log GAME ROW, gp mechanic say GAME ROW, gp mechanic queue GAME ROW, gp validate GAME, gp interp baselines GAME, gp game test GAME";

/// What a row gp loop health filed runs besides: the set-aside its problem
/// names for the games checkout's local changes, a card for the person's
/// yes. A step's `*` covers no ask, so without it the row's worker had
/// nothing to raise that card with (docs/agents.md).
pub(crate) const HEALTH_ROW_CLI: &str = ", gp loop set-aside GAME";

/// What a game row whose work is a paid gp theme generate runs besides
/// ([`makes_pictures`]): the call itself. A step's `*` covers no spend, so
/// without it gp_run refused even the call that would put the spend on
/// the page as a YES card, and the row couldn't start (row
/// row-step-asks-to-spend).
pub(crate) const THEME_ROW_CLI: &str = ", gp theme generate GAME";

/// Whether a row's work is gp theme generate: its note, its measure (a
/// target or the words for what would measure it) or where it came from
/// names the command.
pub(crate) fn makes_pictures(r: &Value) -> bool {
    ["note", "measure_needed", "target", "from"]
        .iter()
        .filter_map(|k| r[*k].as_str())
        .any(|w| w.contains("gp theme generate"))
}

/// The game's scoreboard lines as a row's claim reads them: each line's
/// name, lower case as targets are read, and the corpus clip it measures.
pub(crate) fn board_lines(game_dir: &Path) -> Vec<(String, String)> {
    crate::scoreboard::lines(game_dir)
        .and_then(Result::ok)
        .unwrap_or_default()
        .into_iter()
        .map(|l| (l.name.to_lowercase(), l.clip))
        .collect()
}

/// The files whose change is the whole game's: a row whose note or where
/// it came from names one of them claims the game.
const WHOLE_GAME: [&str; 4] = ["model.toml", "model/", "mapping.toml", "ext/"];

/// What a game's quest-log row claims besides itself, the narrowest thing
/// that holds its work: the scoreboard line its target names
/// (`line:GAME/LINE`, the line lower case, as targets are read), else the
/// line of the clip it was filed with (its `clip`, a corpus clip one of
/// `lines` measures, in the game's own look: a clip in a theme's look is
/// no claim) or of the gap it was found on (`line`, from `gp
/// picture --propose --line`); and with it the line of every corpus clip
/// it was seen in (`seen_in`, and its `clip`), or `clip:GAME/ID` for a clip
/// no line measures. Two rows seen in one clip claim the same thing, so the
/// second waits for the first's worker and starts from its pending patch
/// (two rows of one cause on two lines' targets went to two workers who
/// each brought the same fix: docs/loop.md). With
/// none of these, a row whose note or from names model.toml, mapping.toml
/// or ext/ claims the whole game (`game:GAME`); else nothing but the row.
pub(crate) fn claim_of(game: &str, row: &Value, lines: &[(String, String)]) -> Vec<String> {
    let line = |l: &str| format!("line:{game}/{}", l.trim().to_lowercase());
    let line_of_clip = |id: &str| lines.iter().find(|(_, c)| c == id).map(|(n, _)| line(n));
    let mut out: Vec<String> = Vec::new();
    let mut add = |c: String| {
        if !out.contains(&c) {
            out.push(c);
        }
    };
    // A clip filed in a theme's look (its `look` a theme, not game) shows
    // the theme's pictures, which no line measures: rows on different
    // pictures of one theme don't bring one fix, and on 2026-11-30 three
    // pose rows filed on one bonus round's clip ran one at a time.
    let clip = row["clip"]["id"]
        .as_str()
        .filter(|_| row["clip"]["look"].as_str().unwrap_or("game") == "game");
    if let Some(t) = row["target"]
        .as_str()
        .and_then(|t| crate::scoreboard::parse_target(t).ok())
    {
        add(line(&t.line));
    } else if let Some(l) = clip.and_then(line_of_clip) {
        add(l);
    } else if let Some(l) = row["line"].as_str().filter(|l| !l.trim().is_empty()) {
        add(line(l));
    }
    let seen = row["seen_in"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str);
    for id in clip.into_iter().chain(seen) {
        let id = id.trim();
        if !id.is_empty() {
            add(line_of_clip(id).unwrap_or_else(|| format!("clip:{game}/{id}")));
        }
    }
    if out.is_empty() {
        let said = format!(
            "{} {}",
            row["note"].as_str().unwrap_or(""),
            row["from"].as_str().unwrap_or("")
        );
        if WHOLE_GAME.iter().any(|f| said.contains(f)) {
            out.push(format!("game:{game}"));
        }
    }
    out
}

/// The source files a claim of a tools row is made of: code, not the docs
/// and data files nearly every row names (docs/loop.md, scoreboard.toml).
const SOURCE: [&str; 7] = [".rs", ".js", ".ts", ".py", ".sh", ".css", ".html"];

/// A row's words, as `gp mechanic propose` reads them for its near rows.
fn row_words(r: &Value) -> String {
    ["note", "measure_needed", "from", "what"]
        .iter()
        .filter_map(|k| r[*k].as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

/// What a tools row claims besides itself (row
/// tools-rows-claim-their-files): `file:NAME` for each source file its
/// words name (a file by its last part, as `gp mechanic propose` names
/// them: crate::mechanic::propose::code_names), and for each file a near
/// row names, one of `others` (the other open tools rows) whose words
/// share a file or function name with this row's. Two tools rows that
/// will change one file so claim the same thing, and the second waits for
/// the first's worker to end. A row
/// naming no file claims only itself.
pub(crate) fn file_claims(row: &Value, others: &[&Value]) -> Vec<String> {
    use crate::mechanic::propose::code_names;
    let is_file = |n: &String| SOURCE.iter().any(|x| n.ends_with(x));
    let mine = code_names(&row_words(row));
    let mut files: BTreeSet<String> = mine.iter().filter(|n| is_file(n)).cloned().collect();
    for o in others {
        if o["mechanic"] == row["mechanic"] || o["status"] == json!("done") {
            continue;
        }
        let theirs = code_names(&row_words(o));
        if theirs.intersection(&mine).next().is_some() {
            files.extend(theirs.into_iter().filter(is_file));
        }
    }
    files.into_iter().map(|f| format!("file:{f}")).collect()
}

/// Whether a row is taken by hand: "agent working" with a worker that
/// isn't one of the loop's (`loop-ID`), set by a session that works it
/// itself (`gp mechanic queue GAME ROW --status "agent working" --worker
/// NAME`). The loop starts no worker on it and `gp loop health` doesn't
/// call it stale; another status hands it back (a worker repeated a row a
/// session was doing by hand: docs/loop.md).
pub(crate) fn taken_by_hand(row: &Value) -> bool {
    row["status"] == json!("agent working")
        && row["worker"]
            .as_str()
            .map(str::trim)
            .is_some_and(|w| !w.is_empty() && !w.starts_with("loop-"))
}

/// Whether a step claims a whole game (`game:GAME`).
pub(crate) fn claims_game(step: &Value) -> bool {
    step["touches"].as_array().is_some_and(|t| {
        t.iter()
            .any(|t| t.as_str().is_some_and(|t| t.starts_with("game:")))
    })
}

/// Why open step `s` waits for a live worker's step (`held`), in words:
/// the first of them whose claim clashes with one of `s`'s, as "waits for
/// ROW, which holds the game" (or "the line LINE", or "the row"; "which
/// changes FILE" for a tools row's file claim). None
/// when nothing live holds what it claims.
pub(crate) fn waits_for(s: &Value, held: &[Value]) -> Option<String> {
    let mine: Vec<&str> = s["touches"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    for h in held {
        if h["id"].is_string() && h["id"] == s["id"] {
            continue;
        }
        let theirs: BTreeSet<String> = h["touches"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| t.as_str().map(str::to_owned))
            .collect();
        // The row's own worker, on a step of its row from before its
        // status changed, is the row at work, not a wait.
        if mine
            .iter()
            .any(|t| t.starts_with("row:") && theirs.contains(*t))
        {
            continue;
        }
        // What it holds that this step claims: the game, a line, the row.
        let Some(x) = theirs.iter().find(|x| {
            mine.iter()
                .any(|t| clashes(&BTreeSet::from([(*x).clone()]), t))
        }) else {
            continue;
        };
        let row = theirs
            .iter()
            .find_map(|t| t.strip_prefix("row:"))
            .map(|r| r.split_once('/').map_or(r, |(_, r)| r).to_owned())
            .unwrap_or_else(|| h["id"].as_str().unwrap_or("another step").to_owned());
        // A tools row's file claim: the first changes it.
        if let Some(f) = x.strip_prefix("file:") {
            return Some(format!("Waits for {row}, which changes {f}."));
        }
        let what = if x.starts_with("game:") {
            "the game".to_owned()
        } else if let Some((_, l)) = x.strip_prefix("line:").and_then(|l| l.split_once('/')) {
            format!("the line {l}")
        } else if let Some((_, c)) = x.strip_prefix("clip:").and_then(|c| c.split_once('/')) {
            format!("the clip {c}")
        } else {
            "the row".to_owned()
        };
        return Some(format!("Waits for {row}, which holds {what}."));
    }
    None
}

/// Whether claim `t` clashes with one in `taken`: the same claim, or a
/// game's whole claim (`game:GAME`) and a line or clip of it
/// (`line:GAME/LINE`, `clip:GAME/ID`).
pub(crate) fn clashes(taken: &BTreeSet<String>, t: &str) -> bool {
    if taken.contains(t) {
        return true;
    }
    if let Some(g) = t.strip_prefix("game:") {
        let (lines, clips) = (format!("line:{g}/"), format!("clip:{g}/"));
        return taken
            .iter()
            .any(|x| x.starts_with(&lines) || x.starts_with(&clips));
    }
    if let Some((g, _)) = ["line:", "clip:"]
        .iter()
        .find_map(|k| t.strip_prefix(k))
        .and_then(|l| l.split_once('/'))
    {
        return taken.contains(&format!("game:{g}"));
    }
    false
}

/// Whether quest-log row `r` has no measurable done: neither a target (a
/// measure on the scoreboard, which closes it) nor `measure_needed` (why
/// it has none and what would measure it). A row the loop's own trouble
/// filed has its measure in the trouble itself: it closes when its
/// problem is gone (crate::trouble). The runner starts no worker on a row
/// with no measure, since a worker that picks its own finish line picks a
/// near one (issue 55).
pub(crate) fn no_measure(r: &Value) -> bool {
    let has = |k: &str| r[k].as_str().is_some_and(|v| !v.trim().is_empty());
    !has("target") && !has("measure_needed") && !r["trouble"].is_object()
}

/// Whether `game`'s folder in the games checkout `games` is a game made
/// here, with no ROM: a game's folder with no `roms.toml`.
pub(crate) fn no_rom(games: Option<&Path>, game: &str) -> bool {
    games.map(|d| d.join(game)).is_some_and(|d| {
        (d.join("package.toml").is_file() || gp_model::parts::exists(&d))
            && !d.join("roms.toml").is_file()
    })
}

/// Why the runner starts no worker on the rows of `game`, a game with no
/// ROM the person hasn't set it to take (GitHub issue 384), and what to do
/// instead, in words; None for any other game. The row, the page, `next`,
/// `gp loop steps` and `gp loop health` all say these.
pub(crate) fn runner_leaves(
    r: &gp_mcp::steps::Runner,
    games: Option<&Path>,
    game: &str,
) -> Option<String> {
    if r.takes_no_rom(game) || !no_rom(games, game) {
        return None;
    }
    let mut take = r.no_rom_games.clone();
    take.push(game.to_owned());
    Some(format!(
        "the runner starts no worker on {game}, a game with no ROM. Work it by playing: the person plays it on PLAY and says what feels wrong, an agent in a session changes the game's files, and PLAY builds each change (docs/originals.md, \"Tuning it by playing\"). Only the person can have the runner take its rows all the same: gp loop set --no-rom-games {}",
        take.join(",")
    ))
}

/// Whether quest-log row `r` of game `g` is open for the runner: the one
/// test [`row_steps`] makes a step by and `gp mechanic queue` reports by.
/// Ok with whether the person's turn woke it, else why not in words.
/// `last` reads the last turn of the row's talk, only when the cheaper
/// reasons don't settle it. `card_in_play` says whether the row's card
/// still waits for the person, holds their yes or runs on it, asked only
/// of a row their words alone would open: such words start no worker, the
/// card is theirs to answer first (GitHub issue 85: words on five rows
/// with open cards sent each to a worker and left the cards up).
pub(crate) fn row_open(
    s: &gp_mcp::steps::Settings,
    g: &str,
    r: &Value,
    last: impl FnOnce() -> Option<Value>,
    card_in_play: impl FnOnce() -> bool,
) -> Result<bool, String> {
    // The tools log is every game's (crate::trouble::TOOLS_LOG).
    if !(s.games.is_empty() || s.games.iter().any(|x| x == g) || g == crate::trouble::TOOLS_LOG) {
        return Err(format!(
            "the loop works only {} (gp loop set --games)",
            s.games.join(", ")
        ));
    }
    // The game's work is held (gp loop set --hold): its game rows wait,
    // answered or not, until the owner lifts it; its tool rows go on.
    if s.held(g) && r["repo"] != json!("tools") {
        return Err(format!("{g}'s game rows are held (gp loop set --hold)"));
    }
    // The owner's yes to a look waits for gp serve's runner to lock it
    // (serve/runner.rs, run_confirms): no worker's.
    if r["confirmed"].is_object() {
        return Err("the person's yes to its look waits for gp serve to lock it".into());
    }
    // A session works the row by hand ([`taken_by_hand`]): no worker's,
    // until another status hands it back.
    if taken_by_hand(r) {
        return Err(format!(
            "a session works it by hand ({})",
            r["worker"].as_str().unwrap_or("")
        ));
    }
    let status = r["status"].as_str().unwrap_or("");
    // The person's turn is the last in the row's talk: they answered or
    // asked, so the row is the agent's whatever its status says. A row in
    // line was parked (on a card, a row, a stop, a duplicate NO): the
    // person's words written before the park don't wake it, words after
    // it do (their COMMENT, a card's answer box). Its park time is
    // `parked_ms`, else when it last changed.
    let parked_at = r["parked_ms"]
        .as_u64()
        .or_else(|| r["changed_ms"].as_u64())
        .unwrap_or(0);
    let woke =
        |t: &Value| status != "in line" || t["at_ms"].as_u64().is_some_and(|at| at > parked_at);
    let answered = status != "done"
        && last()
            .as_ref()
            .filter(|t| t["by"] == json!("player"))
            .is_some_and(woke);
    if !answered && !matches!(status, "next" | "agent working") {
        return Err(format!(
            "its status is {}: the runner takes rows that are next, or that the person answered in their talk",
            if status.is_empty() { "unset" } else { status }
        ));
    }
    if answered && !matches!(status, "next" | "agent working") && card_in_play() {
        return Err(
            "its card is in play: the person's words wait in its talk until the card is answered and settled"
                .into(),
        );
    }
    Ok(answered)
}

/// The talk of row `row` of game `g`: its last turn and how many turns.
pub(crate) fn talk_of(paths: &gp_evidence::Paths, g: &str, row: &str) -> (Option<Value>, usize) {
    let talk = std::fs::read_to_string(
        paths
            .home
            .join("mechanics")
            .join(g)
            .join(row)
            .join("talk.ndjson"),
    )
    .unwrap_or_default();
    let last = talk
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .and_then(|l| serde_json::from_str(l).ok());
    (last, talk.lines().filter(|l| !l.trim().is_empty()).count())
}

/// The quest-log items that wait for work, as steps of the agent's: each
/// game's rows that are next or being worked on, in the log's order, one
/// step each, touching `row:GAME/ROW`. A step's id holds while the row's
/// status does, so a worker that ends with its row still open isn't
/// started again on it until the row's status or note changes.
pub(crate) fn row_steps(paths: &gp_evidence::Paths, games: Option<&Path>) -> Vec<Value> {
    let dir = crate::roms_cmd::games_dir(games);
    let all = dir
        .as_deref()
        .map(crate::next::games_in)
        .unwrap_or_default();
    let s = gp_mcp::steps::settings(&paths.home);
    let mut out = Vec::new();
    // The tools log's rows, each a tools row (crate::trouble::TOOLS_LOG),
    // with every game's.
    let tools_log = crate::trouble::TOOLS_LOG.to_owned();
    let queues: Vec<(&String, Vec<Value>)> = all
        .iter()
        .filter(|g| s.games.is_empty() || s.games.contains(g))
        .chain(std::iter::once(&tools_log))
        .filter_map(|g| {
            let f = crate::mechanic::session::queue_file(paths, g).ok()?;
            let mut q = crate::mechanic::session::read_queue(&f);
            if *g == tools_log {
                q.iter_mut().for_each(|r| r["repo"] = json!("tools"));
            }
            Some((g, q))
        })
        .collect();
    // Every game's open tools rows, the near rows a tools row's file claim
    // reads ([`file_claims`]): they all change the one gameprinter.
    let tool_rows: Vec<&Value> = queues
        .iter()
        .flat_map(|(_, q)| q.iter())
        .filter(|r| r["repo"] == json!("tools"))
        .collect();
    for (g, q) in &queues {
        let g = g.as_str();
        // A game with no ROM is worked by playing it: its rows stay open
        // steps, for an agent at the keyboard, and get no worker.
        let leaves = runner_leaves(&s.runner, dir.as_deref(), g);
        let mut lines: Option<Vec<(String, String)>> = None;
        for r in q.iter().cloned() {
            let Some(row) = r["mechanic"].as_str() else {
                continue;
            };
            // Open by the one test (row_open); the talk is read only when
            // the cheaper reasons don't settle it.
            let mut talk = None;
            let Ok(answered) = row_open(
                &s,
                g,
                &r,
                || {
                    let t = talk_of(paths, g, row);
                    let last = t.0.clone();
                    talk = Some(t);
                    last
                },
                || crate::mechanic::session::card_in_play(&paths.home, g, row),
            ) else {
                continue;
            };
            // A row a session claims (crate::claims) is the session's: no
            // worker of the loop's (whose own claims are its workers').
            if crate::claims::of(
                &paths.home,
                &crate::claims::row_asset(g, row),
                gp_mcp::asks::now_ms(),
            )
            .is_some_and(|c| !c.holder.starts_with("loop-"))
            {
                continue;
            }
            let (last, turns) = talk.unwrap_or_else(|| talk_of(paths, g, row));
            let status = r["status"].as_str().unwrap_or("");
            // Since when the row has stood open: its last change, or the
            // person's turn that woke it (gp loop health's unheld time).
            let woke_at = last
                .as_ref()
                .filter(|_| answered)
                .and_then(|t| t["at_ms"].as_u64())
                .unwrap_or(0);
            let since_ms = r["changed_ms"].as_u64().unwrap_or(0).max(woke_at);
            let cli = if r["repo"] != json!("tools") && no_rom(dir.as_deref(), g) {
                OWN_ROW_CLI
            } else {
                ROW_CLI
            };
            let cli = cli.replace("GAME", g).replace("ROW", row);
            let note = r["note"].as_str().unwrap_or("");
            // A row the answer set next has the words on its note already
            // (mechanic::session::answered_row).
            let note = if answered && !note.starts_with(crate::mechanic::session::ANSWERED) {
                format!(
                    "The person answered in the row's talk: \"{}\". Act on it now. {note}",
                    crate::next::cut(
                        last.as_ref().and_then(|t| t["text"].as_str()).unwrap_or(""),
                        300
                    )
                )
            } else {
                note.to_owned()
            };
            let note = note.as_str();
            let says = if note.is_empty() {
                format!("Work on {row}.")
            } else {
                format!("Work on {row}: {}", crate::next::cut(note, 200))
            };
            // A row of the tool's work holds its row and the source files
            // its words name, with those of the near rows that share a name
            // with it ([`file_claims`]): two tools rows that change one file
            // went side by side, and one was sent back for clashing (16 of
            // 40 on 2026-11-30). Now the second waits for the first's
            // worker; tools rows that name no file in common run side by
            // side up to the runner's limit.
            // A game's row holds the narrowest thing its work needs
            // ([`claim_of`]): the scoreboard line its target or clip is on
            // (`line:GAME/LINE`) and the lines of the clips it was seen in,
            // so rows of other lines of the game run beside it; the whole game only for a row that names
            // model.toml, mapping.toml or ext/, which every line of it
            // clashes with ([`clashes`]); else only itself. Each worker's
            // tree has the game's pending patches (serve/runner.rs,
            // pending_patches) and the gate's order settles their patches.
            let tools = r["repo"] == json!("tools");
            let mut touches = vec![format!("row:{g}/{row}")];
            if tools {
                touches.extend(file_claims(&r, &tool_rows));
            } else {
                let lines = lines.get_or_insert_with(|| {
                    dir.as_deref()
                        .map(|d| board_lines(&d.join(g)))
                        .unwrap_or_default()
                });
                touches.extend(claim_of(g, &r, lines));
            }
            let leaves = leaves.as_ref().filter(|_| !tools);
            let says = if leaves.is_some() {
                // `no_worker`, and the game's own step, say it in full.
                format!(
                    "{says} (The runner starts no worker on it: {g} has no ROM, so it is worked by playing it, docs/originals.md, \"Tuning it by playing\".)"
                )
            } else {
                says
            };
            let cli = if r["trouble"]["kind"] == json!("health") {
                format!("{cli}{}", HEALTH_ROW_CLI.replace("GAME", g))
            } else {
                cli
            };
            let cli = if makes_pictures(&r) {
                format!("{cli}{}", THEME_ROW_CLI.replace("GAME", g))
            } else {
                cli
            };
            let mut commands = commands_of(&cli);
            commands.push("*".into());
            // The note is in the key: a row reopened with new words is a new
            // step, which the runner starts again.
            let key = json!({"journey": "quest log", "game": g, "row": row, "status": status, "note": note, "turns": turns});
            let h = blake3::hash(key.to_string().as_bytes()).to_hex();
            let id = format!("s{}", &h[..12]);
            let mcp = crate::next::mcp_call(&cli, &id);
            out.push(json!({
                "id": id,
                "journey": "quest log",
                "subject": g,
                "who": "agent",
                "says": says,
                "commands": commands,
                "touches": touches,
                "how": {"cli": cli, "mcp": mcp},
                "repo": if tools { "tools" } else { "games" },
                // The row's measure, for the runner (issue 55): a row with
                // neither a target nor words for what would measure it
                // gets no worker ([`no_measure`]).
                "target": r["target"],
                "measure_needed": r["measure_needed"],
                // Its measure, landed as ignored tests: the work is what
                // takes their ignore off.
                "measure_tests": r["measure_tests"],
                // Why the row is iterating.
                "iterating": r["iterating"],
                "no_measure": no_measure(&r),
                // Why the runner starts no worker on it ([`runner_leaves`]).
                "no_worker": leaves,
                // For gp loop health: the row's status, and since when it
                // has stood open.
                "status": status,
                "since_ms": since_ms,
            }));
        }
    }
    out
}

/// Every answer the home has: each game's port, each theme of a game that
/// has a source folder in the games checkout, and each of the person's
/// new games.
pub(crate) fn answers(paths: &gp_evidence::Paths, games: Option<&Path>) -> Vec<Answer> {
    let mut out = Vec::new();
    let dir = crate::roms_cmd::games_dir(games);
    let all = dir
        .as_deref()
        .map(crate::next::games_in)
        .unwrap_or_default();
    let timing = std::env::var_os("GP_TIME_STEPS").is_some();
    for g in &all {
        let t = std::time::Instant::now();
        if let Ok(f) = crate::next::gather(paths, games, Some(g), None) {
            out.push(crate::next::answer(&f));
        }
        if timing {
            eprintln!("answers: gather {g} {:?}", t.elapsed());
        }
    }
    if all.is_empty()
        && let Ok(f) = crate::next::gather(paths, games, None, None)
    {
        out.push(crate::next::answer(&f));
    }
    // Each game's themes that have a source folder: the first unfinished
    // stage of the theme's ladder, derived now (crate::theme_ladder).
    if let Some(dir) = &dir {
        let t = std::time::Instant::now();
        out.extend(crate::theme_ladder_loop::answers(paths, dir, &all));
        if timing {
            eprintln!("answers: theme ladders {:?}", t.elapsed());
        }
    }
    // Each new game of the person's. A theme copy has steps only through
    // its theme's ladder, above: one with no ladder (a theme under
    // $GP_HOME/work/themes that no games checkout folder holds) is no
    // step of the loop's (GitHub issue 276, found in #184). `next --copy`
    // still answers for it when asked.
    use crate::journeys as j;
    let copies = j::list(&paths.home, games);
    // One that is a game of the checkout has that game's answer, above.
    let new = copies
        .iter()
        .filter(|c| c.kind != j::Kind::Theme && j::game_of(games, c).is_none());
    for c in new {
        out.push(j::answer(
            &j::gather(paths, &copies, c),
            &j::around(&paths.home, games, c),
        ));
    }
    out
}

/// The open steps of every answer, no two touching the same thing: an
/// answer's steps that touch something an earlier answer's open step
/// does (the page, a card of every game) are left for later, and so are
/// steps that touch what a step the runner's live workers hold (`held`)
/// touches, but for that step itself.
pub(crate) fn open_of(answers: &[Answer], held: &[Value]) -> Vec<Value> {
    let ids: BTreeSet<&str> = held.iter().filter_map(|s| s["id"].as_str()).collect();
    let mut taken: BTreeSet<String> = held
        .iter()
        .flat_map(|s| s["touches"].as_array().cloned().unwrap_or_default())
        .filter_map(|t| t.as_str().map(str::to_owned))
        .collect();
    let mut out = Vec::new();
    for a in answers {
        for s in &a.open {
            if ids.contains(s.id.as_str()) || s.touches.iter().all(|t| !clashes(&taken, t)) {
                taken.extend(s.touches.iter().cloned());
                out.push(listed(a, s));
            }
        }
    }
    out
}

/// Whether gp_run's step check (gp_mcp::policy::decide_step, as with
/// steps_required on) lets a write of gp `path` run citing step `cited`
/// among the `open` steps, as `gp loop steps` lists them.
#[cfg(test)]
pub(crate) fn step_allows(open: &[Value], cited: &str, path: &str) -> bool {
    use gp_mcp::policy::{Decision, Steps, decide_step};
    let st = Steps {
        cited: Some(cited),
        open,
        held: &[],
        halted: None,
        bound: None,
    };
    !matches!(
        decide_step(Decision::Run { writes: true }, path, &st),
        Decision::Refused(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::next::step;

    /// The owner's rule (2026-11-22): the person's words on a parked row
    /// reach a worker (their COMMENT, a card's answer box), unless the row
    /// was parked after they wrote them. A comment on a parked row gives a
    /// step; parking it after the comment gives none; a second comment
    /// gives one again; a row that goes in line is parked from then.
    #[test]
    fn a_comment_on_a_parked_row_is_a_step_unless_the_park_came_after() {
        use crate::mechanic::session::{queue_file, read_queue, write_queue};
        let t = tempfile::tempdir().unwrap();
        let p = crate::test_paths(&t.path().join("home"));
        let games = t.path().join("games");
        let g = games.join("g");
        std::fs::create_dir_all(&g).unwrap();
        std::fs::write(g.join(gp_model::MODEL_FILE), "# a model\n").unwrap();
        let q = queue_file(&p, "g").unwrap();
        let d = p.home.join("mechanics").join("g").join("parked");
        std::fs::create_dir_all(&d).unwrap();
        let talk = d.join("talk.ndjson");
        let turn = |at: u64| format!("{{\"by\":\"player\",\"text\":\"the rim\",\"at_ms\":{at}}}\n");
        let r = |at: u64| vec![json!({"mechanic": "parked", "status": "in line", "parked_ms": at})];
        let named = || -> Vec<String> {
            row_steps(&p, Some(&games))
                .iter()
                .filter_map(|s| s["touches"][0].as_str().map(str::to_owned))
                .collect()
        };
        write_queue(&q, &r(1000)).unwrap();
        std::fs::write(&talk, turn(2000)).unwrap();
        assert_eq!(named(), ["row:g/parked"], "a comment after the park");
        write_queue(&q, &r(3000)).unwrap();
        assert!(named().is_empty(), "parked after the comment");
        std::fs::write(&talk, format!("{}{}", turn(2000), turn(4000))).unwrap();
        assert_eq!(named(), ["row:g/parked"], "a second comment");
        // While the row's card is in play the comment starts no worker
        // (words_on_a_row_with_an_open_card_start_no_worker); once the
        // card is answered no, it does again.
        let now = gp_mcp::asks::now_ms();
        crate::serve::runner::test_card(&p.home, 1, now, "g", "parked", json!({"state": "open"}));
        assert!(named().is_empty(), "its card is open");
        let no = json!({"state": "no", "answered_ms": now});
        crate::serve::runner::test_card(&p.home, 1, now, "g", "parked", no);
        assert_eq!(named(), ["row:g/parked"], "its card was refused");
        std::fs::remove_dir_all(gp_mcp::asks::dir(&p.home)).unwrap();
        // A row set in line with no park time of its own is parked now.
        let next = json!({"mechanic": "parked", "status": "next", "note": "card up"});
        write_queue(&q, std::slice::from_ref(&next)).unwrap();
        let mut back = next;
        back["status"] = json!("in line");
        write_queue(&q, &[back]).unwrap();
        let at = read_queue(&q)[0]["parked_ms"].as_u64().unwrap();
        assert!(at > 4000, "{at}");
        assert!(named().is_empty());
    }

    /// A held game's game rows make no step while its tool rows do, and
    /// another game's rows go on; lifting the hold gives the rows back.
    #[test]
    fn a_held_games_game_rows_wait_and_its_tool_rows_go_on() {
        let t = tempfile::tempdir().unwrap();
        let p = crate::test_paths(&t.path().join("home"));
        let games = t.path().join("games");
        for g in ["hilltop", "rooftop"] {
            std::fs::create_dir_all(games.join(g)).unwrap();
            std::fs::write(games.join(g).join("package.toml"), "").unwrap();
            let q = json!([
                {"mechanic": "fix-art", "status": "next", "note": "a game row"},
                {"mechanic": "fix-tool", "status": "next", "note": "a tool row", "repo": "tools"},
            ]);
            let f = crate::mechanic::session::queue_file(&p, g).unwrap();
            crate::mechanic::session::write_queue(&f, q.as_array().unwrap()).unwrap();
        }
        let rows = |p: &gp_evidence::Paths| -> Vec<String> {
            row_steps(p, Some(&games))
                .iter()
                .filter_map(|s| s["touches"][0].as_str().map(str::to_owned))
                .collect()
        };
        let every = [
            "row:hilltop/fix-art",
            "row:hilltop/fix-tool",
            "row:rooftop/fix-art",
            "row:rooftop/fix-tool",
        ];
        assert_eq!(rows(&p), every);
        let mut s = gp_mcp::steps::settings(&p.home);
        s.hold = vec!["hilltop".into()];
        gp_mcp::steps::save(&p.home, &s).unwrap();
        assert_eq!(
            rows(&p),
            [
                "row:hilltop/fix-tool",
                "row:rooftop/fix-art",
                "row:rooftop/fix-tool"
            ]
        );
        s.hold = vec!["all".into()];
        gp_mcp::steps::save(&p.home, &s).unwrap();
        assert_eq!(rows(&p), ["row:hilltop/fix-tool", "row:rooftop/fix-tool"]);
        s.hold.clear();
        gp_mcp::steps::save(&p.home, &s).unwrap();
        assert_eq!(rows(&p), every);
    }

    /// A row gp loop health filed has gp loop set-aside of its game among its
    /// step's commands, the card its problem names; another tool row and a
    /// trouble row from the page don't.
    #[test]
    fn a_health_rows_step_can_set_aside_the_games_checkout() {
        let t = tempfile::tempdir().unwrap();
        let p = crate::test_paths(&t.path().join("home"));
        let games = t.path().join("games");
        std::fs::create_dir_all(games.join("g")).unwrap();
        std::fs::write(games.join("g").join("package.toml"), "").unwrap();
        let q = json!([
            {"mechanic": "trouble-checkout", "status": "next", "repo": "tools", "trouble": {"kind": "health"}},
            {"mechanic": "trouble-page", "status": "next", "repo": "tools", "trouble": {"kind": "page"}},
            {"mechanic": "fix-tool", "status": "next", "repo": "tools"},
        ]);
        let f = crate::mechanic::session::queue_file(&p, "g").unwrap();
        crate::mechanic::session::write_queue(&f, q.as_array().unwrap()).unwrap();
        let steps = row_steps(&p, Some(&games));
        let sets_aside = |row: &str| {
            let s = steps
                .iter()
                .find(|s| s["touches"][0] == json!(format!("row:g/{row}")))
                .unwrap();
            s["commands"]
                .as_array()
                .unwrap()
                .contains(&json!("loop set-aside"))
        };
        assert!(sets_aside("trouble-checkout"));
        assert!(!sets_aside("trouble-page"));
        assert!(!sets_aside("fix-tool"));
        let s = &steps[0];
        assert!(
            s["how"]["cli"]
                .as_str()
                .unwrap()
                .ends_with(", gp loop set-aside g"),
            "{s}"
        );
    }

    /// A game row whose work is a paid gp theme generate (its note, its
    /// measure or where it came from names the command) has theme generate
    /// of its game among its step's commands, so gp_run of a paid call
    /// citing it is put on the page as a YES card, not refused for its step
    /// (row row-step-asks-to-spend). A row that doesn't name it gets the
    /// refusal still: a step's `*` covers no spend.
    #[test]
    fn a_theme_rows_step_can_ask_to_spend_on_theme_generate() {
        use gp_mcp::policy::{Ask, Decision, Steps, decide_step};
        let t = tempfile::tempdir().unwrap();
        let p = crate::test_paths(&t.path().join("home"));
        let games = t.path().join("games");
        std::fs::create_dir_all(games.join("g")).unwrap();
        std::fs::write(games.join("g").join("package.toml"), "").unwrap();
        let q = json!([
            {"mechanic": "by-note", "status": "next", "note": "Next: three paid gp theme generate --picture calls."},
            {"mechanic": "by-measure", "status": "next", "measure_needed": "each frame drawn with a picture generated through gp theme generate"},
            {"mechanic": "by-from", "status": "next", "measure_needed": "the look", "from": "step s000000000000: gp theme generate g --style dusk --dry-run"},
            {"mechanic": "plain", "status": "next", "note": "a sprite's timing", "measure_needed": "line sprites"},
        ]);
        let f = crate::mechanic::session::queue_file(&p, "g").unwrap();
        crate::mechanic::session::write_queue(&f, q.as_array().unwrap()).unwrap();
        let steps = row_steps(&p, Some(&games));
        let spend = |row: &str| {
            let s = steps
                .iter()
                .find(|s| s["touches"][0] == json!(format!("row:g/{row}")))
                .unwrap();
            let st = Steps {
                cited: s["id"].as_str(),
                open: &steps,
                held: &[],
                halted: None,
                bound: None,
            };
            let d = decide_step(Decision::NeedsYes(Ask::Spend), "theme generate", &st);
            (s.clone(), !matches!(d, Decision::Refused(_)))
        };
        for row in ["by-note", "by-measure", "by-from"] {
            let (s, asks) = spend(row);
            assert!(asks, "{row}: {s}");
            assert!(
                s["how"]["cli"]
                    .as_str()
                    .unwrap()
                    .ends_with(", gp theme generate g"),
                "{s}"
            );
        }
        let (s, asks) = spend("plain");
        assert!(!asks, "a row that names no theme generate: {s}");
    }

    /// A row a session takes by hand ("agent working" with a worker that
    /// isn't the loop's) makes no step, answered or not; a loop worker's row
    /// and a row with no worker do, and another status hands it back.
    #[test]
    fn a_row_taken_by_hand_makes_no_step() {
        let t = tempfile::tempdir().unwrap();
        let p = crate::test_paths(&t.path().join("home"));
        let games = t.path().join("games");
        std::fs::create_dir_all(games.join("g")).unwrap();
        std::fs::write(games.join("g").join("package.toml"), "").unwrap();
        let f = crate::mechanic::session::queue_file(&p, "g").unwrap();
        let rows = |q: Value| -> Vec<String> {
            crate::mechanic::session::write_queue(&f, q.as_array().unwrap()).unwrap();
            row_steps(&p, Some(&games))
                .iter()
                .filter_map(|s| s["touches"][0].as_str().map(str::to_owned))
                .collect()
        };
        let by_hand =
            json!({"mechanic": "space-bar", "status": "agent working", "worker": "a-session"});
        assert!(taken_by_hand(&by_hand));
        // The person's words in its talk don't hand it to a worker.
        let d = p.home.join("mechanics/g/space-bar");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(
            d.join("talk.ndjson"),
            "{\"by\":\"player\",\"text\":\"the bar\",\"at_ms\":5}\n",
        )
        .unwrap();
        let q = json!([
            by_hand,
            {"mechanic": "a", "status": "agent working", "worker": "loop-s0123"},
            {"mechanic": "b", "status": "agent working"},
            {"mechanic": "c", "status": "next", "worker": "a-session"},
        ]);
        assert_eq!(rows(q), ["row:g/a", "row:g/b", "row:g/c"]);
        let back = json!([{"mechanic": "space-bar", "status": "next", "worker": "a-session"}]);
        assert_eq!(rows(back), ["row:g/space-bar"]);
    }

    #[test]
    fn a_command_line_names_the_commands_it_runs() {
        assert_eq!(
            commands_of("gp mechanic show g row, then gp mechanic say g row WORDS"),
            ["mechanic show", "mechanic say"]
        );
        assert_eq!(commands_of("gp corpus import g --write"), ["corpus import"]);
        assert_eq!(
            commands_of("gp progress --template g --run g --measure"),
            ["progress"]
        );
        // A group alone, or no gp at all, runs nothing.
        assert!(commands_of("gp mechanic").is_empty());
        assert!(commands_of("LET THE TOOLS TRY").is_empty());
    }

    #[test]
    fn the_id_holds_while_the_facts_do_and_the_background_is_left_out() {
        let s = step(Who::Agent, "Add the clips.").cli("gp corpus import g --write");
        let f1 = json!({"not_kept": ["a 1"], "background": {"on": true, "jobs": 3}});
        let f2 = json!({"not_kept": ["a 1"], "background": {"on": false, "jobs": 0}});
        let f3 = json!({"not_kept": ["a 1", "a 2"], "background": {"on": false, "jobs": 0}});
        let id = id_of("port", Some("g"), &s, &f1);
        assert!(id.starts_with('s') && id.len() == 13, "{id}");
        assert_eq!(id, id_of("port", Some("g"), &s, &f2));
        assert_ne!(id, id_of("port", Some("g"), &s, &f3));
        assert_ne!(id, id_of("port", Some("h"), &s, &f1));
    }

    #[test]
    fn two_steps_that_touch_the_same_thing_are_not_both_open() {
        let mut steps = vec![
            step(Who::Agent, "Add the clips.").cli("gp corpus import g --write"),
            step(Who::Tools, "Score them."),
            step(Who::Agent, "Answer the hand-off.").touch("row:g/jump"),
            step(Who::Person, "Play the jump.").act(Act::PlayFrom { row: "jump".into() }),
            step(Who::Person, "Press YES on the card."),
        ];
        let open = settle("port", Some("g"), &json!({}), &mut steps);
        let says: Vec<&str> = open.iter().map(|s| s.says.as_str()).collect();
        // The tools' step touches the game's folder as the first does.
        assert_eq!(
            says,
            [
                "Add the clips.",
                "Answer the hand-off.",
                "Press YES on the card."
            ]
        );
        assert_eq!(open[0].touches, ["game:g"]);
        assert_eq!(open[0].commands, ["corpus import"]);
        assert!(steps.iter().all(|s| !s.id.is_empty()));
        let ids: BTreeSet<&str> = steps.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids.len(), steps.len(), "every step has its own id");
    }
}
