//! `gp progress --next`: where the port of a game stands and the one next
//! thing, for the person and their agent (docs/progress.md, "What next").
//! The same answer is the page's status line (`GET /api/next`,
//! serve/next.rs) and the MCP tool `next`.
//!
//! It only reads: the game's folder, the quest log and its sessions, the
//! gate's scores, gp serve's background state, the last `gp progress
//! --measure` and a published record. It runs nothing (no score, no ROM, no
//! build), so a measure that is missing is named as the next step, and a new
//! conversation gets the same answer from the same files. It suggests; it
//! never starts work.
//!
//! [`answer`] is the computation, from [`Facts`] alone, so the tests give it
//! made-up inputs; [`gather`] reads the facts. The stages are the port's
//! road, gp_mcp::ladders::ROAD, from "which game" to "online"; an
//! answer's stage id is the rung's key. The next step is chosen in this order, the
//! first that applies: something that stops all work; a step that costs
//! money or publishes, which waits for the person's yes; a question only
//! the person can answer; a hand-off the agent hasn't answered; free work
//! for the tools; work for the agent; play only the person can give; the
//! stage's own step. When the next step is the tools' or the agent's, the
//! person's own item comes first among the others.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Result, bail};
use serde::Serialize;
use serde_json::{Value, json};

use crate::Outcome;
use gp_mcp::ladders::ROAD;

/// The answer's version: a change to its shape or stages bumps it.
pub(crate) const VERSION: &str = "next 4";
/// How old a question on REFINE is (seconds) before it earns a clue.
const QUESTION_CLUE_S: u64 = 600;
/// How many other steps the answer offers.
const ALSO: usize = 2;

/// Who does a step: the tools (free, unattended; the agent may start it
/// without asking), the agent, or the person.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Who {
    Tools,
    Agent,
    Person,
}

impl Who {
    pub(crate) fn words(self) -> &'static str {
        match self {
            Who::Tools => "the tools",
            Who::Agent => "your agent",
            Who::Person => "you",
        }
    }
}

/// Where a step is done: a button on the page, a command, an MCP tool.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub(crate) struct How {
    pub page: Option<String>,
    pub cli: Option<String>,
    /// The MCP call that does it, to make unchanged: `{"tool": "gp_run",
    /// "arguments": {"command", "args", "step"}}` for the first command of
    /// [`How::cli`] gp_run runs, or `{"tool": "next", ...}` for `gp
    /// progress --next` ([`mcp_call`], GitHub issue 184).
    pub mcp: Option<Value>,
}

/// What the page's button does for a step.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub(crate) enum Act {
    /// PLAY FROM HERE on a quest log row.
    PlayFrom { row: String },
    /// Open a tab.
    Tab { tab: &'static str },
    /// Start one of gp serve's page actions (serve/jobs.rs) by its name:
    /// LET THE TOOLS TRY is `triage`.
    Start { action: &'static str },
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Step {
    pub who: Who,
    pub says: String,
    pub how: How,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub act: Option<Act>,
    /// The step's id: a hash of its command and the facts it was decided
    /// from (crate::steps), the same while the facts are, which gp_run's
    /// `step` cites (docs/loop.md).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// What it touches: `game:NAME`, `row:GAME/ROW`, `copy:JOURNEY/NAME`,
    /// `tools` or `page`. Two steps that touch the same thing are not both
    /// open.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub touches: Vec<String>,
    /// The gp commands the step runs, by their path (`corpus import`),
    /// read from its `how.cli`: the writes a call citing it may make.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<String>,
    /// The step in one sentence to the agent ([`for_agent`]): `says` is
    /// written to the person.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub agent: String,
}

pub(crate) fn step(who: Who, says: impl Into<String>) -> Step {
    Step {
        who,
        says: says.into(),
        how: How::default(),
        act: None,
        id: String::new(),
        touches: Vec::new(),
        commands: Vec::new(),
        agent: String::new(),
    }
}

/// gp's commands as gp_run reads them (`gp self commands`, crate::cli_tree),
/// built once on a deep thread (building the tree takes most of a test
/// thread's stack: crate::steps::root).
fn command_defs() -> &'static [gp_mcp::run::CommandDef] {
    static DEFS: std::sync::OnceLock<Vec<gp_mcp::run::CommandDef>> = std::sync::OnceLock::new();
    DEFS.get_or_init(|| {
        let tree = crate::deep_thread::spawn(|| crate::cli_tree::tree(crate::steps::root()))
            .join()
            .expect("building gp's command tree");
        serde_json::from_value(tree["commands"].clone()).unwrap_or_default()
    })
}

/// A command line's words, a quoted run of words as one.
fn cli_words(cli: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut any = false;
    for c in cli.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(cur);
    }
    out
}

/// One `gp PATH ARGS` of a command line (`words` after its `gp`, up to
/// the end of its phrase) as gp_run's arguments, or None when its words
/// aren't one call gp_run would make unchanged: a flag the command hasn't,
/// more words than it takes, a required argument not given, or a command
/// the policy refuses from a tool.
fn gp_run_args(words: &[String]) -> Option<(String, serde_json::Map<String, Value>)> {
    let defs = command_defs();
    let def = (1..=words.len().min(4)).rev().find_map(|n| {
        let path = words[..n].join(" ");
        defs.iter().find(|d| d.path == path).map(|d| (n, d))
    });
    let (n, def) = def?;
    if gp_mcp::policy::row(&def.path)
        .is_some_and(|r| matches!(r.rule, gp_mcp::policy::Rule::Refuse(_)))
    {
        return None;
    }
    let mut args = serde_json::Map::new();
    let mut positionals: Vec<&gp_mcp::run::ArgDef> =
        def.args.iter().filter(|a| a.position.is_some()).collect();
    positionals.sort_by_key(|a| a.position);
    let mut next_positional = 0;
    let put = |args: &mut serde_json::Map<String, Value>, a: &gp_mcp::run::ArgDef, v: Value| {
        if a.repeat {
            let list = args.entry(a.name.clone()).or_insert_with(|| json!([]));
            if let Some(l) = list.as_array_mut() {
                l.push(v);
            }
        } else {
            args.insert(a.name.clone(), v);
        }
    };
    let mut rest = words[n..].iter();
    while let Some(w) = rest.next() {
        let flag = w
            .strip_prefix("--")
            .map(|l| (l.split_once('=').map_or(l, |(k, _)| k), true))
            .or_else(|| {
                w.strip_prefix('-')
                    .filter(|s| s.len() == 1 && !s.starts_with(|c: char| c.is_ascii_digit()))
                    .map(|s| (s, false))
            });
        if let Some((name, long)) = flag {
            let a = def.args.iter().find(|a| {
                if long {
                    a.long.as_deref() == Some(name)
                } else {
                    a.short.as_deref() == Some(name)
                }
            })?;
            if a.kind == "switch" || a.kind == "count" {
                args.insert(a.name.clone(), json!(true));
                continue;
            }
            let v = match w.split_once('=').filter(|_| long) {
                Some((_, v)) => v.to_owned(),
                None => rest.next()?.clone(),
            };
            put(&mut args, a, json!(v));
            continue;
        }
        let a = *positionals.get(next_positional)?;
        put(&mut args, a, json!(w));
        if !a.repeat {
            next_positional += 1;
        }
    }
    if def
        .args
        .iter()
        .any(|a| a.required && !args.contains_key(&a.name))
    {
        return None;
    }
    Some((def.path.clone(), args))
}

/// The words that end a command in a step's command line and start its
/// prose ("gp theme fit g for the new picture", "gp self publish and push
/// it to main").
const PROSE_ENDS: &[&str] = &[
    "and", "then", "or", "for", "with", "to", "in", "as", "if", "from", "into", "until", "when",
];

/// The MCP call that does a step whose command line is `cli` (GitHub
/// issue 184): the first `gp ...` in it that gp_run runs unchanged, as
/// `{"tool": "gp_run", "arguments": {"command", "args", "step"}}` citing
/// step `id`, or for `gp progress --next` the tool `next`. A command's
/// words end at a comma, a semicolon, a full stop, a bracket, the next
/// `gp` or a word of [`PROSE_ENDS`]. None when no command in it is one
/// call gp_run makes (`gp mechanic start`, which it refuses).
pub(crate) fn mcp_call(cli: &str, id: &str) -> Option<Value> {
    let words = cli_words(cli);
    let mut at = 0;
    while at < words.len() {
        if words[at] != "gp" {
            at += 1;
            continue;
        }
        let mut phrase: Vec<String> = Vec::new();
        let mut end = at + 1;
        while let Some(w) = words.get(end) {
            if w == "gp" || w.starts_with('(') || PROSE_ENDS.contains(&w.as_str()) {
                break;
            }
            end += 1;
            let cut = w.trim_end_matches([',', ';', '.', ')']);
            if !cut.is_empty() {
                phrase.push(cut.to_owned());
            }
            if cut.len() < w.len() {
                break;
            }
        }
        at = end;
        let Some((command, args)) = gp_run_args(&phrase) else {
            continue;
        };
        if command == "progress" && args.get("next") == Some(&json!(true)) {
            let mut a = serde_json::Map::new();
            if let Some(g) = args.get("template") {
                a.insert("game".into(), g.clone());
            }
            if let Some(c) = args.get("copy") {
                a.insert("copy".into(), c.clone());
            }
            return Some(json!({"tool": "next", "arguments": a}));
        }
        let mut call = json!({"command": command, "args": args});
        if !id.is_empty() {
            call["step"] = json!(id);
        }
        return Some(json!({"tool": "gp_run", "arguments": call}));
    }
    None
}

/// Fills a step's MCP call from its command line and its sentence to the
/// agent (GitHub issue 184), once its id is known (crate::steps::settle).
pub(crate) fn for_agent(s: &mut Step) {
    s.how.mcp = s.how.cli.as_deref().and_then(|c| mcp_call(c, &s.id));
    let call = s.how.mcp.as_ref().map(|m| {
        let tool = m["tool"].as_str().unwrap_or("gp_run");
        match m["arguments"]["command"].as_str() {
            Some(c) => format!("{tool} with gp {c} (how.mcp, unchanged)"),
            None => format!("{tool} (how.mcp, unchanged)"),
        }
    });
    s.agent = match (s.who, call) {
        (Who::Person, _) => format!(
            "Tell the person in one line, and leave it to them: {}",
            s.says
        ),
        (Who::Tools, Some(c)) => format!("Start it yourself, unasked: call {c}."),
        (Who::Agent, Some(c)) => format!("Do it now: call {c}, then call next again."),
        (_, None) => format!("Do it now, then call next again: {}", s.says),
    };
}

impl Step {
    pub(crate) fn page(mut self, p: impl Into<String>) -> Self {
        self.how.page = Some(p.into());
        self
    }
    pub(crate) fn cli(mut self, c: impl Into<String>) -> Self {
        self.how.cli = Some(c.into());
        self
    }
    pub(crate) fn act(mut self, a: Act) -> Self {
        self.act = Some(a);
        self
    }
    /// A thing the step touches (see [`Step::touches`]); without one, the
    /// loop gives it its subject's (crate::steps).
    pub(crate) fn touch(mut self, t: impl Into<String>) -> Self {
        self.touches.push(t.into());
        self
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Running {
    pub what: String,
    pub look_again_s: u64,
}

/// A step that costs money or makes something public.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Yes {
    pub what: String,
    pub says: String,
    /// The ask `gp_run` left for it (gp_mcp::asks), which the page's card
    /// answers: its id, and `open` or `yes` (said yes, not used yet).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub game: Option<String>,
    /// A sound change the agent proposes for the person's copy
    /// (gp_mcp::sound_proposal), with `what` "sound": the proposal as
    /// stored, with its place in the queue when open. The page's card
    /// plays the sound now and the new one, with ACCEPT and REJECT.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<Value>,
    /// A sprite edit the agent proposes with `assets_edit` for the
    /// person's copy (gp_mcp::sprite_proposal), with `what` "sprite": the
    /// proposal, with its place in the queue when open. The page's card
    /// shows the sprite before and after, with ACCEPT and REJECT.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sprite: Option<Value>,
    /// An ask's buttons on its card (gp_mcp::asks::buttons_json): YES
    /// (worded for its kind: a gate's is YES, LAND IT), NO, KEEP IT AND FIX
    /// THIS and NOT NEEDED ANY MORE.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub buttons: Option<Value>,
}

/// The status line's entry for an ask `gp_run` left (`a`, as gp_mcp::asks
/// keeps it) and its step's words while it is open: press the buttons its
/// card has (gate-card-words-name-its-buttons).
pub(crate) fn ask_waits(a: &Value) -> (Yes, String) {
    let s = |k: &str| a[k].as_str().map(str::to_owned);
    let says = s("says").unwrap_or_default();
    let command = a["command"].as_str().unwrap_or("");
    let press = format!(
        "Your agent waits for your yes: {says} Press {} on the card.",
        gp_mcp::asks::button_words(command, "or")
    );
    let yes = Yes {
        what: s("needs").unwrap_or_default(),
        says,
        id: s("id"),
        state: s("state"),
        game: s("game"),
        sound: None,
        sprite: None,
        buttons: Some(gp_mcp::asks::buttons_json(a)),
    };
    (yes, press)
}

/// The status line's entry for a sprite edit the agent proposes
/// (gp_mcp::sprite_proposal), and the person's step when it is the card
/// to answer, or the agent's when an answer waits to be read.
pub(crate) fn sprite_wait(p: &Value) -> (Yes, Option<Step>) {
    let s = |k: &str| p[k].as_str().map(str::to_owned);
    let what = s("subject")
        .filter(|t| !t.is_empty())
        .map_or_else(|| "a sprite".into(), |t| format!("the {t}"));
    let copy = s("copy").unwrap_or_else(|| "your game".into());
    let state = s("state").unwrap_or_default();
    let says = match state.as_str() {
        "open" => format!(
            "A change to {what} in {copy}{}",
            s("why")
                .map(|w| w.trim().to_owned())
                .filter(|w| !w.is_empty())
                .map_or_else(
                    || ".".into(),
                    |w| {
                        let end = if w.ends_with(['.', '!', '?']) {
                            ""
                        } else {
                            "."
                        };
                        format!(": {w}{end}")
                    }
                )
        ),
        "accepted" => format!("You accepted the change to {what} in {copy}."),
        "rejected" => format!("You rejected the change to {what} in {copy}."),
        _ => format!("You put {what} in {copy} back as it was."),
    };
    let step = if state == "open" {
        (p["place"] == json!(1)).then(|| {
            step(
                Who::Person,
                format!(
                    "Your agent proposes a change to a sprite: {says} Look at it before and after and press ACCEPT or REJECT on the card."
                ),
            )
        })
    } else {
        Some(step(
            Who::Agent,
            format!("{says} Your agent reads your answer with assets_history."),
        ))
    };
    (
        Yes {
            what: "sprite".into(),
            says,
            id: s("id"),
            state: Some(state),
            game: None,
            sound: None,
            sprite: Some(p.clone()),
            buttons: None,
        },
        step,
    )
}

/// The status line's entry for a sound change the agent proposes
/// (gp_mcp::sound_proposal), and the person's step when it is the card
/// to answer, or the agent's when an answer waits to be read.
pub(crate) fn sound_wait(p: &Value) -> (Yes, Option<Step>) {
    let s = |k: &str| p[k].as_str().map(str::to_owned);
    let role = p["kind"] == json!("role");
    let song = if role {
        // A role's sound in a large-art theme (issue #30).
        format!(
            "\"{}\"{}",
            s("role").unwrap_or_default(),
            match p["take"].as_u64() {
                Some(t) if t > 1 => format!(" (take {t})"),
                _ => String::new(),
            }
        )
    } else {
        s("clip_song").map_or_else(|| "the sound".into(), |x| format!("\"{x}\""))
    };
    // The person's name for the game is the copy's; a theme's is its title.
    let title = if role {
        s("title").or_else(|| s("copy"))
    } else {
        s("copy").or_else(|| s("title"))
    }
    .filter(|t| !t.is_empty())
    .unwrap_or_else(|| "your game".into());
    let state = s("state").unwrap_or_default();
    let says = match state.as_str() {
        "open" => format!(
            "A new sound for {song} in {title}: {}",
            s("why").unwrap_or_default()
        ),
        "accepted" => format!("You accepted the new sound for {song} in {title}."),
        "rejected" => format!("You rejected the new sound for {song} in {title}."),
        "undone" => format!("You put the old sound for {song} back in {title}."),
        _ => format!("The new sound for {song} in {title} wasn't used: the sound changed first."),
    };
    let step = if state == "open" {
        (p["place"] == json!(1)).then(|| {
            step(
                Who::Person,
                format!(
                    "Your agent proposes a change to the sound: {says} Listen to both and press ACCEPT or REJECT on the card."
                ),
            )
        })
    } else {
        Some(
            step(
                Who::Agent,
                format!("{says} Your agent reads your answer with gp theme sound list."),
            )
            .cli("gp theme sound list"),
        )
    };
    (
        Yes {
            what: "sound".into(),
            says,
            id: s("id"),
            state: Some(state),
            game: None,
            sound: Some(p.clone()),
            sprite: None,
            buttons: None,
        },
        step,
    )
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Clue {
    pub signal: &'static str,
    pub says: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct StageId {
    pub id: String,
    pub n: u8,
    pub of: u8,
    pub name: &'static str,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct Answer {
    pub version: &'static str,
    pub journey: &'static str,
    pub subject: Option<String>,
    pub stage: StageId,
    pub stands: String,
    pub next: Step,
    pub also: Vec<Step>,
    /// Every step that can run at once, `next` first, each with its id and
    /// what it touches; no two touch the same thing (crate::steps). Empty
    /// while the loop is halted.
    pub open: Vec<Step>,
    /// Why the loop is halted: a step the person marked wrong, with their
    /// words (crate::steps). Null while it runs.
    pub halted: Option<Value>,
    pub running: Vec<Running>,
    pub waits_for_yes: Vec<Yes>,
    pub clue: Option<Clue>,
    /// A count the agent's changes to the game raise, so the page knows
    /// what it shows may be stale.
    pub changes: u64,
    /// The same for a button the person pressed (LET THE TOOLS TRY): the
    /// page refreshes its views with no note.
    pub page_changes: u64,
    pub facts: Value,
    /// A theme's or a new game's steps as the page lists them, with whose
    /// turn each is and which is now (crate::journeys); empty for a port,
    /// whose twelve stages are `stage`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<crate::journeys::JourneyStep>,
    /// Every copy the person has (a theme, a new game), where each stands
    /// and whose turn it is, so an agent arriving cold sees them all.
    pub copies: Vec<crate::journeys::Line>,
}

/// A quest log row as the loop reads it.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Row {
    pub mechanic: String,
    pub done: bool,
    pub triaged: bool,
    /// The triage's request when the row needs the person.
    pub you: Option<Request>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Request {
    pub start: String,
    pub todo: String,
    pub stop: String,
}

/// The clips' scores on the model as it stands.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Scores {
    pub clips: u64,
    pub exact: u64,
    /// The clip that goes wrong first, in words.
    pub first_wrong: Option<String>,
    /// Its id, for `gp agent brief --clip`.
    pub first_wrong_clip: Option<String>,
    /// Clips waiting to be scored on the model as it stands.
    pub to_score: u64,
    /// The scores are from an older model.
    pub stale: bool,
    /// The fidelity number: over the clips scored, the mean of how much of
    /// each plays the same as the original (an exact clip counts 1000).
    /// Behaviour only; pictures and sound aren't measured.
    pub fidelity_permille: u64,
}

/// The mean of some clips' permilles, rounded down (as the page does).
fn mean_permille(each: impl Iterator<Item = u64>) -> u64 {
    let (sum, n) = each.fold((0u64, 0u64), |(s, n), p| (s + p.min(1000), n + 1));
    sum.checked_div(n).unwrap_or(0)
}

/// A permille as a whole percent, rounded half up (as the page does).
fn percent(permille: u64) -> u64 {
    (permille + 5) / 10
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Question {
    pub clip: String,
    pub choices: usize,
    pub age_s: u64,
}

/// The whole-game measure (`gp progress --measure`, stage 9).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) enum Whole {
    #[default]
    NotMeasured,
    Stale,
    Parts {
        together: u64,
        of: u64,
        level: String,
    },
    Same,
}

/// gp serve's background work, as its page or its record says.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Background {
    pub on: bool,
    /// The clips a job has now.
    pub jobs: Vec<String>,
    pub error: Option<String>,
    /// Read from the server itself, so a page is open on it.
    pub page_open: bool,
}

/// What the page saw the person do, for a clue: one signal at a time.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PageSignal {
    /// `idle`, `drops`, `hops` or `away`.
    pub signal: String,
    /// The row it is about (drops).
    pub row: Option<String>,
    /// How many times this signal's clue was shown before.
    pub shown: u32,
}

/// Stage 1's step: the person says where their copy of the game is. The
/// first screen says it in its own words already (serve's first_screen).
pub(crate) const BRING_YOUR_COPY: &str =
    "Tell your agent where your copy of the game is: a .nes file, or a .zip for an arcade game.";

/// What of one theme waits for the owner's verdict on the pending page
/// (crate::theme_pending): the poses and elements with a picture no
/// verdict was given on, and those pictures.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct VerdictsWait {
    pub game: String,
    pub theme: String,
    pub poses: usize,
    pub pose_pictures: usize,
    pub elements: usize,
    pub element_pictures: usize,
}

impl VerdictsWait {
    /// The pending page of the theme, as `gp theme pending` names it.
    pub(crate) fn address(&self) -> String {
        format!("screen.html?page=pending&look={}", self.theme)
    }

    /// What waits, in words: "3 poses (4 pictures) and 1 element (2
    /// pictures)".
    pub(crate) fn words(&self) -> String {
        let pics = |n: usize| n_of(n as u64, "picture", "pictures");
        let mut parts = Vec::new();
        if self.poses > 0 {
            parts.push(format!(
                "{} ({})",
                n_of(self.poses as u64, "pose", "poses"),
                pics(self.pose_pictures)
            ));
        }
        if self.elements > 0 {
            parts.push(format!(
                "{} ({})",
                n_of(self.elements as u64, "element", "elements"),
                pics(self.element_pictures)
            ));
        }
        parts.join(" and ")
    }
}

/// What waits for the owner's verdict in each theme run of `games` in the
/// home (`work/theme-runs/GAME/THEME`), read as `gp theme pending` reads
/// it. A game with no theme run, and a theme with nothing waiting, give
/// nothing.
pub(crate) fn verdicts_waiting(home: &Path, games: &[String]) -> Vec<VerdictsWait> {
    let mut out = Vec::new();
    for game in games {
        let dir = home.join("work/theme-runs").join(gp_mcp::pose::safe(game));
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut themes: Vec<String> = rd
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|t| !t.starts_with('.'))
            .collect();
        themes.sort();
        for theme in themes {
            let run = gp_mcp::pose::run_dir(home, game, &theme);
            let src = crate::theme_pose::src_of(game, &theme, None);
            let p = crate::theme_pending::list(&run, src.as_deref());
            let w = VerdictsWait {
                game: game.clone(),
                theme,
                poses: p.poses(),
                pose_pictures: p.pictures(true),
                elements: p.elements(),
                element_pictures: p.pictures(false),
            };
            if w.poses + w.elements > 0 {
                out.push(w);
            }
        }
    }
    out
}

/// Everything the answer reads.
#[derive(Debug, Clone, Default)]
pub(crate) struct Facts {
    pub game: Option<String>,
    pub title: String,
    /// The games in the games checkout.
    pub games: Vec<String>,
    /// The ROM files in the ROM folder, by name (read before any game).
    pub roms: Vec<String>,
    /// The new games those ROMs would make, by their known names
    /// (crate::new_game_name), for the ROMs no game names.
    pub new_games: Vec<crate::new_game_name::NewGame>,
    pub rom_found: bool,
    pub player: Option<String>,
    pub player_mapped: bool,
    pub rows: Vec<Row>,
    /// The game has a triage.toml.
    pub triage_plan: bool,
    /// The rows its items name, less those out of scope.
    pub triage_rows: Vec<String>,
    pub session_clips: u64,
    /// Session clips the corpus doesn't hold yet (`walk 3`).
    pub not_kept: Vec<String>,
    pub corpus_clips: u64,
    pub scores: Option<Scores>,
    pub questions: Vec<Question>,
    /// Rows the person handed to the agent that it hasn't answered.
    pub handoffs: Vec<String>,
    /// What the person told the agent about a clip on REFINE that it
    /// hasn't answered (serve/tell.rs): (tell number, clip, words), oldest
    /// first.
    pub tells: Vec<(u64, String, String)>,
    /// Rows where the agent asked the person and waits: (row, words).
    pub asked: Vec<(String, String)>,
    pub whole: Whole,
    pub published: Option<String>,
    pub background: Background,
    /// Words the person typed on the page, newest last.
    pub notes: Vec<String>,
    pub page: Option<PageSignal>,
    /// The asks `gp_run` left that wait for the person's yes, and the
    /// yeses not used yet (gp_mcp::asks), of every game.
    pub asks: Vec<Value>,
    /// The sound changes the agent proposes for the person's copies, the
    /// same way (gp_mcp::sound_proposal::for_next).
    pub sounds: Vec<Value>,
    /// The sprite edits the agent proposes for the person's copies, the
    /// same way (gp_mcp::sprite_proposal::for_next).
    pub sprites: Vec<Value>,
    /// What of each theme waits for the owner's verdict on the pending
    /// page, by game and theme, as `gp theme pending` counts it; a theme
    /// with nothing waiting is not here.
    pub verdicts: Vec<VerdictsWait>,
    /// The agent's calls running now (gp_mcp::activity): what, in words.
    pub agent_runs: Vec<(String, u64)>,
    /// The same calls started by a button on the page (serve/jobs.rs),
    /// which run in gp serve's own process.
    pub page_runs: Vec<String>,
    /// The facts of a game made here, with no ROM (no roms.toml), and
    /// whether its page has PLAY (crate::journeys::own_facts): it gets an
    /// original's steps, not a port's (GitHub issue 372).
    pub own: Option<(crate::journeys::NewFacts, bool)>,
    /// The game's open rows the runner starts no worker on, and why (a
    /// game with no ROM: crate::steps::runner_leaves).
    pub left: Option<(Vec<String>, String)>,
    /// How many times the agent changed the game through gp_run.
    pub changes: u64,
    /// How many times a button the person pressed changed it (the page
    /// refreshes quietly on these).
    pub page_changes: u64,
}

impl Facts {
    fn you_rows(&self) -> Vec<&Row> {
        self.rows
            .iter()
            .filter(|r| !r.done && r.you.is_some())
            .collect()
    }

    fn game(&self) -> &str {
        self.game.as_deref().unwrap_or("GAME")
    }
}

/// The names of a list: "a, b and 3 more".
fn few(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        [a, b, c] => format!("{a}, {b} and {c}"),
        [a, b, rest @ ..] => format!("{a}, {b} and {} more", rest.len()),
    }
}

/// "1 clip", "3 clips".
fn n_of(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// Words cut at about `max` characters, at a space.
pub(crate) fn cut(s: &str, max: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let head: String = s.chars().take(max).collect();
    let at = head.rfind(' ').unwrap_or(head.len());
    format!("{}...", head[..at].trim_end_matches([',', ';', ':', '.']))
}

/// The stage the port is at, by its key in the port's road
/// (gp_mcp::ladders::ROAD): the first of the road not passed.
fn stage(f: &Facts) -> &'static str {
    if f.game.is_none() {
        return if !f.games.is_empty() {
            "which_game"
        } else if f.roms.is_empty() {
            "no_rom"
        } else {
            "no_game"
        };
    }
    if !f.player_mapped {
        return "player";
    }
    if f.session_clips == 0 && f.corpus_clips == 0 {
        return "first_clips";
    }
    if !f.not_kept.is_empty() {
        return "keep_clips";
    }
    let Some(s) = &f.scores else { return "scoring" };
    if s.stale || s.to_score > 0 || s.clips == 0 {
        return "scoring";
    }
    if s.exact < s.clips {
        return if f.you_rows().is_empty() {
            "fixing"
        } else {
            "your_play"
        };
    }
    match f.whole {
        Whole::NotMeasured | Whole::Stale => "full_run",
        Whole::Parts { .. } => "run_parts",
        Whole::Same if f.published.is_none() => "ready",
        Whole::Same => "online",
    }
}

/// Where the work stands, in a sentence or two.
fn stands(f: &Facts, n: &str) -> String {
    let t = &f.title;
    let mut s = match n {
        "which_game" => format!(
            "{} are here: {}. None was opened on the page yet.",
            n_of(f.games.len() as u64, "game", "games"),
            few(&f.games)
        ),
        "no_rom" => "No game file is on this computer yet.".into(),
        "no_game" if f.roms.len() == 1 => format!(
            "Your game file {} is here, but no game is set up from it yet.",
            f.roms[0]
        ),
        "no_game" => format!(
            "{} game files are here, but no game is set up from them yet.",
            f.roms.len()
        ),
        "player" => {
            format!("{t} is set up. The tools haven't found the player in the game's memory yet.")
        }
        "first_clips" => {
            format!("The tools know where the player is in {t}. No play is recorded yet.")
        }
        "keep_clips" => {
            let k = f.not_kept.len() as u64;
            let verb = if k == 1 { "is" } else { "are" };
            match f.scores.as_ref().filter(|s| s.clips > 0) {
                Some(sc) => format!(
                    "{} of {} clips of {t} play the same on the model as on the original{}, and {k} more {verb} recorded but not in the game's tests yet.",
                    sc.exact,
                    sc.clips,
                    if sc.stale {
                        " (scored on an older model)"
                    } else {
                        ""
                    }
                ),
                None => format!(
                    "{} of {t} {verb} recorded but not in the game's tests yet.",
                    n_of(k, "clip", "clips")
                ),
            }
        }
        "scoring" => match &f.scores {
            Some(s) if !f.background.jobs.is_empty() => format!(
                "The tools are scoring {} of {t} on the model.",
                n_of(s.to_score.max(1), "clip", "clips")
            ),
            Some(s) if s.stale => format!(
                "The model of {t} changed since its clips were last scored. Then, {} of {} played the same as the original.",
                s.exact, s.clips
            ),
            Some(s) if s.to_score > 0 => format!(
                "{} of {t} haven't been scored on the model as it stands.",
                n_of(s.to_score, "clip", "clips")
            ),
            _ => format!(
                "{t} has {} in its tests, and none is scored yet.",
                n_of(f.corpus_clips.max(f.session_clips), "clip", "clips")
            ),
        },
        "fixing" | "your_play" => {
            let s = f.scores.clone().unwrap_or_default();
            format!(
                "On average, {}% of a clip of {t} plays the same on the model as on the original. {} of {} clips play the same all the way.",
                percent(s.fidelity_permille),
                s.exact,
                s.clips
            )
        }
        "full_run" => format!(
            "Every clip of {t} plays the same on the model. A full run hasn't been checked {}.",
            if f.whole == Whole::Stale {
                "since the last change"
            } else {
                "yet"
            }
        ),
        "run_parts" => match &f.whole {
            Whole::Parts {
                together,
                of,
                level,
            } => format!(
                "A full run of {t} plays the same for {together} of {of} frames, then the two part in {level}."
            ),
            _ => String::new(),
        },
        "ready" => {
            format!("A full run of {t} plays the same from start to end. It's ready to go online.")
        }
        _ => format!(
            "{t} is online at {}.",
            f.published.as_deref().unwrap_or("its link")
        ),
    };
    let you = f.you_rows().len() as u64;
    let at = ROAD.place(n);
    if (ROAD.place("player")..=ROAD.place("run_parts")).contains(&at) && you > 0 {
        s.push_str(&format!(
            " {} {} you: play the tools couldn't get.",
            n_of(you, "quest item", "quest items"),
            if you == 1 { "needs" } else { "need" }
        ));
    } else if at > ROAD.place("player") && !f.handoffs.is_empty() {
        s.push_str(&format!(
            " Your agent hasn't answered your hand-off on {} yet.",
            few(&f.handoffs)
        ));
    }
    s
}

/// The person's play for a row that needs them.
fn play_step(f: &Facts, r: &Row) -> Step {
    let q = r.you.clone().unwrap_or_default();
    let mut says = format!(
        "Click {} in the quest log, then press RECORD over THE ORIGINAL.",
        r.mechanic
    );
    if !q.todo.is_empty() {
        says.push_str(&format!(" {}", sentence(&q.todo)));
    }
    if !q.stop.is_empty() {
        says.push_str(&format!(" Stop: {}", sentence(&q.stop)));
    }
    says.push_str(" RECORD again sends it.");
    step(Who::Person, says)
        .page(format!("{} in the quest log, then RECORD", r.mechanic))
        .cli(format!("gp mechanic start {} {}", f.game(), r.mechanic))
        .act(Act::PlayFrom {
            row: r.mechanic.clone(),
        })
}

/// The open rows of game `g` of the games checkout `games` that the runner
/// starts no worker on, and why (crate::steps::runner_leaves), for
/// [`Facts::left`] and a copy's answer; None when it leaves none.
pub(crate) fn left_rows(home: &Path, games: &Path, g: &str) -> Option<(Vec<String>, String)> {
    let runner = gp_mcp::steps::settings(home).runner;
    let why = crate::steps::runner_leaves(&runner, Some(games), g)?;
    let q = home.join("mechanics").join(g).join("queue.json");
    let rows: Vec<String> = crate::mechanic::session::read_queue(&q)
        .iter()
        .filter(|r| {
            r["repo"] != json!("tools")
                && matches!(r["status"].as_str(), Some("next" | "agent working"))
                && !crate::steps::taken_by_hand(r)
        })
        .filter_map(|r| r["mechanic"].as_str().map(str::to_owned))
        .collect();
    (!rows.is_empty()).then_some((rows, why))
}

/// The step for those rows: how they are worked instead. Its touch is the
/// game's alone, so a game and the copy that is the same folder list it
/// once.
pub(crate) fn left_step(g: &str, title: &str, left: &(Vec<String>, String)) -> Step {
    let (rows, why) = left;
    step(
        Who::Agent,
        format!(
            "{} of {title} {} open ({}), and {why}.",
            n_of(rows.len() as u64, "quest item", "quest items"),
            if rows.len() == 1 { "is" } else { "are" },
            few(rows)
        ),
    )
    .page("PLAY")
    .cli(format!(
        "gp mechanic queue {g}, then with the game changed: gp game changed DIR, and on the person's word gp game keep DIR"
    ))
    .touch(format!("rows:{g}"))
}

/// Stage 2's step with one ROM: the agent sets the game up by the id and
/// title from the ROM's known name and the namespace game new gives it
/// (crate::new_game_name), so every agent on this ROM makes the same
/// folder.
fn set_up_step(f: &Facts) -> Step {
    let Some(ng) = f.new_games.first() else {
        return step(
            Who::Agent,
            format!(
                "Your agent can set up the game from {}. It takes about a minute and needs nothing from you.",
                f.roms[0]
            ),
        )
        .cli("gp roms scan, then gp game new GAME --rom ROM --genre other");
    };
    let p = &ng.proposal;
    let name = p
        .namespace
        .as_ref()
        .map_or_else(|| p.id.clone(), |ns| format!("{ns}/{}", p.id));
    step(
        Who::Agent,
        format!(
            "Your agent can set up {} from {} as {name}. It takes about a minute and needs nothing from you.",
            p.title(),
            ng.rom
        ),
    )
    .cli(p.line(&ng.rel))
}

/// How a step of the tool's own lands: the fix made in a gameprinter
/// worktree, in the words every agent-facing place uses for how a change
/// lands (gp_mcp::server::HOW_A_CHANGE_LANDS), so the step runs `self
/// publish`.
pub(crate) fn tool_fix_cli() -> String {
    format!(
        "the fix made in a worktree of gameprinter. {}",
        gp_mcp::server::HOW_A_CHANGE_LANDS
    )
}

/// The step when gp serve's background scoring stopped with an error (it
/// couldn't open the model): a game's model is scored by opening it, and
/// one that plays wrong shows as a clip's score, so the fault is in gp's
/// own work (the server's build, the loader) and the step is the tool's
/// own. It touches `tools`, which one such step holds at a time (the same
/// error on two games is most often one cause), and runs gp self publish.
fn tool_fault_step(error: &str) -> Step {
    step(
        Who::Agent,
        format!(
            "The tools stopped scoring: {}. Your agent can find why in Game Printer itself and fix it there.",
            cut(error, 120)
        ),
    )
    .page("REFINE")
    .cli(tool_fix_cli())
    .act(Act::Tab { tab: "refine" })
    .touch("tools")
}

/// The tools' quest-log step: free, so the page's LET THE TOOLS TRY starts
/// it (serve/jobs.rs, `triage`) and the agent may start it unasked.
fn triage_step(g: &str, what: &str) -> Step {
    step(Who::Tools, format!("{what} Your agent can start it."))
        .cli(format!("gp mechanic triage {g}"))
        .act(Act::Start { action: "triage" })
}

/// Words as a sentence: a capital first and a stop at the end.
fn sentence(s: &str) -> String {
    let s = s.trim();
    let mut c = s.chars();
    let mut out: String = c
        .next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default();
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}

/// The questions only the person can answer.
fn person_answers(f: &Facts) -> Vec<Step> {
    let mut out = Vec::new();
    for (row, words) in &f.asked {
        out.push(
            step(
                Who::Person,
                format!(
                    "Your agent asked about {row}: \"{}\" Click {row} in the quest log and answer in the box under it (SEND).",
                    cut(words, 140)
                ),
            )
            .page(format!("{row} in the quest log, then SEND"))
            .act(Act::Tab { tab: "clips" }),
        );
    }
    if let Some(q) = f.questions.first() {
        out.push(
            step(
                Who::Person,
                format!(
                    "The tools are stuck on {} and need you to pick one of {} answers. It takes a minute, on REFINE.",
                    q.clip,
                    q.choices.max(2)
                ),
            )
            .page("REFINE, the questions")
            .act(Act::Tab { tab: "refine" }),
        );
    }
    out
}

/// The answer, from the facts alone.
pub(crate) fn answer(f: &Facts) -> Answer {
    // A game made here: its own ladder's rung, words and steps.
    let own = f
        .own
        .as_ref()
        .map(|(o, page)| (crate::journeys::new_answer(o), *page));
    let n = own.as_ref().map_or_else(|| stage(f), |((n, _, _), _)| n);
    let g = f.game().to_owned();
    let t = &f.title;
    let mut running = Vec::new();
    let mut waits = Vec::new();
    let you = f.you_rows();
    let to_score = f
        .scores
        .as_ref()
        .map_or(0, |s| if s.stale { s.clips.max(1) } else { s.to_score });
    for (what, _secs) in &f.agent_runs {
        running.push(Running {
            what: format!("your agent: {what}"),
            look_again_s: 30,
        });
    }
    for what in &f.page_runs {
        running.push(Running {
            what: format!("started on the page: {what}"),
            look_again_s: 30,
        });
    }
    let scoring_now = f.background.on && (to_score > 0 || !f.background.jobs.is_empty());
    if scoring_now {
        let k = to_score.max(f.background.jobs.len() as u64);
        running.push(Running {
            what: format!("scoring {} on the model", n_of(k, "clip", "clips")),
            look_again_s: (k * 3).clamp(60, 600),
        });
    }

    // Candidates, in the order of the rules; the first is next.
    let mut steps: Vec<Step> = Vec::new();
    // 1. Something stops all work.
    if f.game.is_some() && f.own.is_none() && !f.rom_found {
        steps.push(step(
            Who::Person,
            format!("Game Printer can't find your copy of {t} on this computer. Tell your agent where the file is: a .zip for an arcade game, a .nes file otherwise."),
        ));
    }
    if let Some(e) = &f.background.error {
        steps.push(tool_fault_step(e));
    }
    // 2. A step that costs money or publishes: the agent's asks first.
    for a in &f.asks {
        let (yes, press) = ask_waits(a);
        let says = yes.says.clone();
        waits.push(yes);
        steps.push(if a["state"] == json!("open") {
            step(Who::Person, press)
        } else {
            let s = step(
                Who::Agent,
                format!("You said yes, so your agent can go ahead: {says}"),
            );
            // The call the yes is for is the step's command, so a call
            // citing the step may make it.
            match a["command"].as_str() {
                Some(c) => s.cli(format!("gp {c}")),
                None => s,
            }
        });
    }
    // 2c. A sound change the agent proposes for the person's copy, the
    // same way.
    for p in &f.sounds {
        let (y, st) = sound_wait(p);
        waits.push(y);
        steps.extend(st);
    }
    // 2d. A sprite edit it proposes for the person's copy, the same way.
    for p in &f.sprites {
        let (y, st) = sprite_wait(p);
        waits.push(y);
        steps.extend(st);
    }
    // 2e. Pictures of a theme that wait for the owner's verdict on the
    // pending page (issue 240's leftover: next counted only asks).
    for v in &f.verdicts {
        steps.push(
            step(
                Who::Person,
                format!(
                    "{} of {} ({}) wait for your verdict on the pending page: {}",
                    v.words(),
                    v.theme,
                    v.game,
                    v.address()
                ),
            )
            .page(v.address())
            .cli(format!("gp theme pending {} {}", v.game, v.theme)),
        );
    }
    if n == "ready" {
        waits.push(Yes {
            what: "publish".into(),
            says: format!("Puts {t} online as a link. Anyone with the link can open it and play with their own copy of the game."),
            id: None,
            state: None,
            game: None,
            sound: None,
            sprite: None,
            buttons: None,
        });
        steps.push(step(
            Who::Person,
            format!("Say yes and your agent will put {t} online as a link. Anyone with the link can open it."),
        ));
    }
    // 3. A question only the person can answer.
    steps.extend(person_answers(f));
    // 3b. A hand-off the agent hasn't answered.
    if !f.handoffs.is_empty() {
        let first = &f.handoffs[0];
        steps.push(
            step(
                Who::Agent,
                format!(
                    "Your agent can answer your hand-off on {}. If it hasn't yet, tell it you handed it over.",
                    few(&f.handoffs)
                ),
            )
            .cli(format!(
                "gp mechanic show {g} {first}, then gp mechanic say {g} {first} WORDS"
            ))
            .touch(format!("row:{g}/{first}")),
        );
    }
    // 3c. What the person told the agent about a clip, not answered.
    if let Some((id, clip, words)) = f.tells.first() {
        let more = f.tells.len() - 1;
        steps.push(
            step(
                Who::Agent,
                if more == 0 {
                    format!(
                        "Your agent can answer what you told it about {clip}: \"{}\" If it hasn't yet, ask it to read your note.",
                        cut(words, 120)
                    )
                } else {
                    format!(
                        "Your agent can answer what you told it about {clip} and {}. If it hasn't yet, ask it to read your notes.",
                        n_of(more as u64, "other clip", "other clips")
                    )
                },
            )
            .cli(format!(
                "gp agent tells --run {g} --open, then gp agent note --run {g} --clip {clip} --reply-to {id} WORDS"
            ))
            .touch(format!("tells:{g}")),
        );
    }
    // 3d. Rows the runner leaves, a game's with no ROM: how they are worked.
    steps.extend(f.left.as_ref().map(|l| left_step(&g, t, l)));
    // 4. Free work for the tools that isn't running.
    if f.game.is_some() && f.own.is_none() && f.player_mapped {
        // The items triage.toml has a test for that no triage has tried
        // yet: a row added after the first triage is tried on its own.
        let fresh: Vec<String> = f
            .triage_rows
            .iter()
            .filter(|w| {
                !f.rows
                    .iter()
                    .any(|r| &r.mechanic == *w && (r.triaged || r.done))
            })
            .cloned()
            .collect();
        if f.triage_plan && !f.rows.iter().any(|r| r.triaged) {
            steps.push(triage_step(
                &g,
                "The tools can try to get each quest item on their own, then list the few they can't.",
            ));
        } else if !fresh.is_empty() {
            steps.push(
                triage_step(
                    &g,
                    &format!(
                        "The tools can try to get {} on their own ({}), then say if they need you.",
                        n_of(fresh.len() as u64, "new quest item", "new quest items"),
                        few(&fresh)
                    ),
                )
                .cli(format!("gp mechanic triage {g} {}", fresh.join(" "))),
            );
        }
        if n == "scoring" && !scoring_now && (to_score > 0 || f.corpus_clips > 0) {
            let k = if to_score > 0 {
                to_score
            } else {
                f.corpus_clips
            };
            steps.push(
                step(
                    Who::Tools,
                    format!(
                        "{} can be scored on the model as it stands. Your agent can start the tools on them.",
                        n_of(k, "clip", "clips")
                    ),
                )
                .cli(format!("gp corpus score {g} --run {g}"))
                .act(Act::Tab { tab: "refine" }),
            );
        }
        if n == "full_run" {
            steps.push(
                step(
                    Who::Tools,
                    "Your agent can start this now. The tools play a full run on the original and on the model and compare them. It takes 2 to 5 minutes.",
                )
                .cli(format!("gp progress --template {g} --run {g} --measure")),
            );
        }
    }
    // 5. Work for the agent.
    match n {
        "player" => steps.push(
            step(
                Who::Agent,
                "Your agent can find where the game keeps the player. A short walk left and right on CLIPS helps.",
            )
            .cli(format!("gp model blind DIR --rom ROM, then the player's fields into games/{g}/mapping.toml")),
        ),
        "keep_clips" => steps.push(
            step(
                Who::Agent,
                format!(
                    "Your agent can add {} to the game's tests ({}). Then the tools can score {}.",
                    n_of(f.not_kept.len() as u64, "new clip", "new clips"),
                    few(&f.not_kept),
                    if f.not_kept.len() == 1 { "it" } else { "them" }
                ),
            )
            .cli(format!("gp corpus import {g} --write")),
        ),
        "fixing" | "your_play" => {
            let s = f.scores.clone().unwrap_or_default();
            if let Some(w) = &s.first_wrong {
                steps.push(
                    step(
                        Who::Agent,
                        format!("Your agent can read the game's code behind {w}, the clip that goes wrong first. You can watch on REFINE."),
                    )
                    .page("REFINE")
                    .cli(match &s.first_wrong_clip {
                        Some(c) => format!("gp agent brief --run {g} --clip {c}, then the fix committed in a worktree of the games repo and held there by gp clip check {g} --since main; the commit lands it, pushed to main"),
                        None => format!("the fix committed in a worktree of the games repo and held there by gp clip check {g} --since main; the commit lands it, pushed to main"),
                    }),
                );
            }
        }
        "run_parts" => {
            if let Whole::Parts { together, level, .. } = &f.whole {
                steps.push(step(
                    Who::Agent,
                    format!("Your agent can find why the two part after {together} frames in {level}. It may ask you for a clip of that spot."),
                ));
            }
        }
        _ => {}
    }
    // 6. Play only the person can give.
    for r in you.iter().filter(|_| f.own.is_none()) {
        steps.push(play_step(f, r));
    }
    // 7. The stage's own step.
    match n {
        "which_game" => steps.push(
            step(
                Who::Person,
                format!("Say which game to work on: {}.", few(&f.games)),
            )
            .cli("gp progress --next --template GAME"),
        ),
        "no_rom" => steps.push(step(Who::Person, BRING_YOUR_COPY)),
        "no_game" if f.roms.len() == 1 => steps.push(set_up_step(f)),
        "no_game" => steps.push(step(
            Who::Person,
            format!("Say which of them to bring over: {}.", few(&f.roms)),
        )),
        "first_clips" => steps.push(triage_step(
            &g,
            "The tools can try to record each quest item on their own, then list the few they can't.",
        )),
        "scoring" if scoring_now => steps.push(step(
            Who::Tools,
            format!(
                "Nothing for you right now. Look again in about {} min.",
                running.first().map_or(1, |r| r.look_again_s.div_ceil(60))
            ),
        )),
        "online" => steps.push(step(
            Who::Person,
            "Share the link, or ask your agent for a new look on THEMES.",
        )),
        _ => {}
    }
    if let (Some(((_, _, its), page)), Some((o, _))) = (&own, &f.own) {
        if *page {
            steps.extend(its.iter().cloned());
        } else {
            steps.push(step(
                Who::Agent,
                format!(
                    "Your agent can give {t} its page, where you play it and each change is built: link its folder {} at $GP_HOME/work/mcp/{g}, then open /start/?copy=new/{g}&tab=play.",
                    o.dir.display()
                ),
            ));
        }
    }
    if steps.is_empty() {
        steps.push(step(
            Who::Agent,
            "Your agent can look at what the tools say on REFINE and pick the next fix.",
        ));
    }
    // Never two steps alike.
    let mut seen = BTreeSet::new();
    steps.retain(|s| seen.insert(s.says.clone()));
    let s = f.scores.clone().unwrap_or_default();
    let mut facts = json!({
        "title": f.title,
        "rom_found": f.rom_found,
        "player_mapped": f.player_mapped,
        "rows": f.rows.len(),
        "rows_done": f.rows.iter().filter(|r| r.done).count(),
        "needs_you": you.iter().map(|r| r.mechanic.clone()).collect::<Vec<_>>(),
        "handoffs": f.handoffs,
        "tells": f.tells.iter().map(|t| json!({"id": t.0, "clip": t.1})).collect::<Vec<_>>(),
        "asked": f.asked.iter().map(|a| a.0.clone()).collect::<Vec<_>>(),
        "session_clips": f.session_clips,
        "corpus_clips": f.corpus_clips,
        "not_kept": f.not_kept,
        "scores": f.scores.as_ref().map(|_| json!({
            "clips": s.clips, "exact": s.exact, "to_score": s.to_score,
            "stale": s.stale, "first_wrong": s.first_wrong,
            "fidelity_permille": s.fidelity_permille})),
        "questions": f.questions.len(),
        "whole": match &f.whole {
            Whole::NotMeasured => json!("not measured"),
            Whole::Stale => json!("on an older model"),
            Whole::Parts { together, of, level } => json!({"together": together, "of": of, "level": level}),
            Whole::Same => json!("the same"),
        },
        "published": f.published,
        "background": {"on": f.background.on, "jobs": f.background.jobs.len()},
        "verdicts_waiting": f.verdicts.iter().map(|v| json!({
            "game": v.game, "theme": v.theme, "poses": v.poses,
            "pose_pictures": v.pose_pictures, "elements": v.elements,
            "element_pictures": v.element_pictures, "page": v.address()})).collect::<Vec<_>>(),
    });
    if !f.new_games.is_empty() {
        facts["new_games"] = f
            .new_games
            .iter()
            .map(|ng| {
                let mut v = ng.proposal.json();
                v["rom"] = json!(ng.rel);
                v["game_new"] = json!(ng.proposal.line(&ng.rel));
                v
            })
            .collect();
    }
    if own.is_some() {
        facts["no_rom"] = json!(true);
    }
    let journey = if own.is_some() { "new" } else { "port" };
    let open = crate::steps::settle(journey, f.game.as_deref(), &facts, &mut steps);
    let next = steps.remove(0);
    // The others, the person's first when the next isn't theirs.
    let mut also: Vec<Step> = Vec::new();
    if next.who != Who::Person {
        also.extend(steps.iter().filter(|s| s.who == Who::Person).cloned());
    }
    let rest: Vec<Step> = steps.into_iter().filter(|s| !also.contains(s)).collect();
    also.extend(rest);
    also.truncate(ALSO);

    let ladder = if own.is_some() {
        &gp_mcp::ladders::NEW
    } else {
        &ROAD
    };
    let clue = own.is_none().then(|| clue(f, n, &next)).flatten();
    Answer {
        version: VERSION,
        journey,
        subject: f.game.clone(),
        stage: StageId {
            id: n.to_owned(),
            n: ladder.place(n) as u8,
            of: ladder.rungs.len() as u8,
            name: ladder.rung(n).name,
        },
        stands: match &own {
            Some(((_, says, _), true)) => says.clone(),
            Some(_) => {
                format!("{t} is a game made here, with no ROM. It has no page to play it on yet.")
            }
            None => stands(f, n),
        },
        next,
        also,
        open,
        halted: None,
        running,
        waits_for_yes: waits,
        clue,
        changes: f.changes,
        page_changes: f.page_changes,
        steps: Vec::new(),
        copies: Vec::new(),
        facts,
    }
}

/// Words that show the person expects a ROM file or an install out of
/// this: Game Printer's result is a page that plays in a browser.
const OFF_TARGET: &[&str] = &[
    "download",
    "install",
    "compile",
    "emulator",
    "rom hack",
    "new rom",
    "edit the rom",
    "patch the rom",
    ".nes file",
    "cartridge",
];

/// The explanation of what Game Printer makes (PRODUCT-REVIEW.md, 2d).
const EXPLAIN: &str = "Game Printer lets you create original games that run in your browser with nothing to install. It has powerful tools to help you port mechanics from your old ROMs and breathe new life into old games. It never writes or changes a ROM file.";

/// One clue, when one applies: what the page saw first, then what the
/// files show.
fn clue(f: &Facts, n: &str, next: &Step) -> Option<Clue> {
    let mk = |signal, says: String| Some(Clue { signal, says });
    let you = f.you_rows();
    if let Some(p) = &f.page {
        let again = p.shown >= 3;
        match p.signal.as_str() {
            "idle" => {
                if let Some(r) = you.first() {
                    return mk(
                        "idle",
                        if again {
                            format!(
                                "If {} is hard to play, say so in the box under the quest log (SEND) and your agent will look for another way, or pick another row.",
                                r.mechanic
                            )
                        } else if p.shown % 2 == 1 {
                            format!(
                                "{} still needs a bit of play. Click it in the quest log and press R to record; R again sends it.",
                                r.mechanic
                            )
                        } else {
                            format!(
                                "One bit of play would help: {}. Click it in the quest log, then RECORD.",
                                r.mechanic
                            )
                        },
                    );
                }
            }
            "drops" => {
                let row = p.row.clone().unwrap_or_else(|| "this row".into());
                let stop = f
                    .rows
                    .iter()
                    .find(|r| r.mechanic == row)
                    .and_then(|r| r.you.as_ref())
                    .map(|q| q.stop.trim_end_matches('.').to_owned())
                    .filter(|s| !s.is_empty());
                return mk(
                    "drops",
                    if again {
                        format!(
                            "{row} is a hard one to get. Say so in the box under the quest log (SEND) and your agent will look for another way."
                        )
                    } else {
                        match stop {
                            Some(s) => format!("The clip can be short. You only need to reach the stop: {s}. F5 saves a spot, F8 goes back to it."),
                            None => "The clip can be short: only the part that shows it. F5 saves a spot, F8 goes back to it.".into(),
                        }
                    },
                );
            }
            "hops" => {
                return mk(
                    "hops",
                    format!("Looking for where to start? Right now: {}", next.says),
                );
            }
            "away" => {
                if let Some((row, words)) = f.asked.first() {
                    return mk(
                        "away",
                        format!(
                            "Your agent asked about {row}: \"{}\" Answer it in the box under the quest log (SEND).",
                            cut(words, 100)
                        ),
                    );
                }
            }
            _ => {}
        }
    }
    if let Some(q) = f.questions.iter().find(|q| q.age_s >= QUESTION_CLUE_S)
        && f.background.jobs.is_empty()
    {
        return mk(
            "question",
            format!(
                "The tools are stuck on {} and need you to pick one of {} answers. It takes a minute, on REFINE.",
                q.clip,
                q.choices.max(2)
            ),
        );
    }
    if f.background.page_open && !f.background.on && n == "scoring" {
        return mk(
            "paused",
            "The tools are paused since the page started. Ask your agent to start them and they'll score your clips while you play.".into(),
        );
    }
    if let Some(note) = f.notes.last() {
        let low = note.to_lowercase();
        if OFF_TARGET.iter().any(|w| low.contains(w)) {
            return mk("words", EXPLAIN.into());
        }
    }
    None
}

/// The answer as text, for a terminal.
pub(crate) fn text_of(a: &Answer) -> String {
    let lead = match a.journey {
        "theme" => "your theme ",
        "new" => "your new game ",
        _ => "",
    };
    // The first line, whatever the answer (GitHub issue 253): where an
    // ask about a picture goes, read again after a context summary.
    let mut out = vec![
        gp_mcp::server::PICTURE_ASK.to_owned(),
        format!(
            "{lead}{}{} {} of {}: {}",
            a.subject
                .as_deref()
                .map(|s| format!("{s}, "))
                .unwrap_or_default(),
            if a.journey == "port" { "stage" } else { "step" },
            a.stage.n,
            a.stage.of,
            a.stage.name
        ),
        a.stands.clone(),
        String::new(),
    ];
    let line = |s: &Step, lead: &str| {
        let mut l = vec![format!("{lead} ({}): {}", s.who.words(), s.says)];
        if let Some(c) = &s.how.cli {
            l.push(format!("  in a terminal: {c}"));
        }
        l
    };
    out.extend(line(&a.next, "Next"));
    for s in &a.also {
        out.extend(line(s, "Or"));
    }
    for r in &a.running {
        out.push(format!(
            "Running: {}. Look again in about {} min.",
            r.what,
            r.look_again_s.div_ceil(60)
        ));
    }
    for y in &a.waits_for_yes {
        if y.what == "sound" {
            let id = y.id.as_deref().unwrap_or("?");
            let what = &y.what;
            out.push(match y.state.as_deref() {
                Some("open") => {
                    format!("Waits for your ACCEPT or REJECT ({what} {id}): {}", y.says)
                }
                _ => format!(
                    "Answered, not read by your agent yet ({what} {id}): {}",
                    y.says
                ),
            });
            continue;
        }
        match (&y.id, y.state.as_deref()) {
            (Some(id), Some("yes")) => {
                out.push(format!("Said yes, not used yet (ask {id}): {}", y.says));
            }
            (Some(id), _) => out.push(format!("Waits for your yes (ask {id}): {}", y.says)),
            _ => out.push(format!("Waits for your yes: {}", y.says)),
        }
    }
    if let Some(c) = &a.clue {
        out.push(format!("Clue: {}", c.says));
    }
    if !a.steps.is_empty() {
        out.push(String::new());
        out.push("The steps:".into());
        for s in &a.steps {
            out.push(format!(
                "  {}. {} ({}): {}",
                s.n,
                s.name,
                s.who.words(),
                s.state
            ));
        }
    }
    if !a.copies.is_empty() {
        out.push(String::new());
        out.push("Your copies (gp progress --next --copy NAME for one):".into());
        for c in &a.copies {
            let from = c
                .from
                .as_ref()
                .map(|f| format!(" (from {})", f.title))
                .unwrap_or_default();
            // A theme copy listed here has no ladder (one with a ladder is
            // the ladder's): it is no step, here or in the loop's list
            // (GitHub issue 276). The JSON keeps its line for the page.
            if c.journey == "theme" {
                out.push(format!(
                    "  theme {}{from}: no step of the loop's, as no games checkout folder holds its ladder; gp progress --next --copy {} answers for it",
                    c.name, c.name
                ));
                continue;
            }
            out.push(format!(
                "  new game {}{from}: step {} of {}, {}; next ({}): {}",
                c.name,
                c.stage.n,
                c.stage.of,
                c.stage.name,
                c.who.words(),
                c.says
            ));
        }
    }
    out.join("\n")
}

/// The answer as JSON, with its text.
pub(crate) fn json_of(a: &Answer) -> Value {
    let mut v = serde_json::to_value(a).expect("the answer serializes");
    v["text"] = json!(text_of(a));
    v
}

// Reading the facts.

/// The games of the games checkout: folders holding package.toml or
/// model.toml.
pub(crate) fn games_in(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let p = e.path();
            p.join("package.toml").is_file() || gp_model::parts::exists(&p)
        })
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter(|n| !n.starts_with('.'))
        .collect();
    out.sort();
    out
}

/// The ROM files in the ROM folder and its folders, by name; not the
/// sealed or patched ones.
fn rom_files(dir: &Path) -> Vec<String> {
    rom_paths(dir)
        .iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect()
}

/// The same files' paths, by name.
fn rom_paths(dir: &Path) -> Vec<PathBuf> {
    fn walk(d: &Path, depth: u8, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                let skip = ["sealed", "patched", "patches"]
                    .iter()
                    .any(|s| name.eq_ignore_ascii_case(s));
                if depth < 2 && !skip && !name.starts_with('.') {
                    walk(&p, depth + 1, out);
                }
            } else if crate::roms::is_rom_file(&p) {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, 0, &mut out);
    out.sort_by_key(|p| p.file_name().map(std::ffi::OsStr::to_os_string));
    out
}

fn read_json(p: &Path) -> Value {
    std::fs::read(p)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or(Value::Null)
}

fn age_s(p: &Path) -> u64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .map_or(0, |d| d.as_secs())
}

/// Whether a process is running, for the background's record.
fn alive(pid: u64) -> bool {
    gp_mcp::proc::alive(pid)
}

/// The last turn of a session's talk: who, the words and when it was
/// said (ms since 1970, 0 when the turn doesn't say). A tell about a clip
/// echoed there (serve/tell.rs) is skipped: its own step says it.
fn last_turn_at(dir: &Path) -> Option<(String, String, u64)> {
    let t = std::fs::read_to_string(dir.join("talk.ndjson")).ok()?;
    let v: Value = t
        .lines()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|v| v.get("tell").is_none())?;
    Some((
        v["by"].as_str()?.to_owned(),
        v["text"].as_str().unwrap_or("").to_owned(),
        v["at_ms"].as_u64().unwrap_or(0),
    ))
}

/// How long after the person's turn a change to its row still counts as
/// the page's own answer to it (the page sets an answered row next when
/// the person writes): a later change was the agent taking it up.
const TAKEN_UP_MS: u64 = 5 * 60 * 1000;

/// Whether the person's last turn on a row, said at `said_ms`, is a
/// hand-off still open: nothing changed the row since, beyond the page's
/// own answer within [`TAKEN_UP_MS`]. A row changed later (its status set,
/// its note written, its card raised again) was taken up by the agent,
/// whose work then is the row's, not an answer to the hand-off (GitHub
/// issue 184: a hand-off of 2026-11-30 led `next` a week after its work
/// landed).
pub(crate) fn hand_off_open(said_ms: u64, row_changed_ms: Option<u64>) -> bool {
    match row_changed_ms {
        Some(c) if said_ms > 0 => c <= said_ms.saturating_add(TAKEN_UP_MS),
        _ => true,
    }
}

/// What the person typed (not the page's own words for a hand-off).
fn typed(text: &str) -> bool {
    !text.is_empty()
        && !["Let's do ", "Here is clip", "A sealed run"]
            .iter()
            .any(|p| text.starts_with(p))
}

/// gp serve's background scores for the run, on the model as it stands,
/// when it has any.
fn background_scores(paths: &gp_evidence::Paths, games: &Path, game: &str) -> Option<Scores> {
    let ctx = crate::serve::Ctx::for_cli(paths, Some(games)).ok()?;
    let run = crate::serve::game::run_named(&ctx, game).ok()?;
    let state = read_json(&run.dir.join("background").join("state.json"));
    let scores = state["scores"].as_object().filter(|s| !s.is_empty())?;
    let model = crate::serve::background::model_key(&ctx, &run);
    let active = crate::serve::background::active_now(&ctx, &run);
    let on_model: Vec<(&str, &Value)> = active
        .iter()
        .filter_map(|a| scores.get(&a.id).map(|s| (a.name.as_str(), s)))
        .filter(|(_, s)| s["model"].as_str() == Some(model.as_str()) && s["error"].is_null())
        .collect();
    let first_wrong_clip = active
        .iter()
        .filter_map(|a| scores.get(&a.id).map(|s| (a.id.as_str(), s)))
        .filter(|(_, s)| s["model"].as_str() == Some(model.as_str()) && s["error"].is_null())
        .find(|(_, s)| s["exact"] != json!(true))
        .map(|(id, _)| id.to_owned());
    if on_model.is_empty() {
        return None;
    }
    Some(Scores {
        clips: on_model.len() as u64,
        exact: on_model
            .iter()
            .filter(|s| s.1["exact"] == json!(true))
            .count() as u64,
        first_wrong: on_model
            .iter()
            .find(|s| s.1["exact"] != json!(true))
            .map(|s| s.0.to_owned()),
        first_wrong_clip,
        to_score: (active.len() - on_model.len()) as u64,
        stale: false,
        fidelity_permille: mean_permille(on_model.iter().map(|s| {
            if s.1["exact"] == json!(true) {
                1000
            } else {
                s.1["permille"].as_u64().unwrap_or(0)
            }
        })),
    })
}

/// Reads the facts. `game` is the game asked for; without it, the game
/// whose page was opened last, or the only game. `live` is gp serve's
/// background as its server knows it; without it, its record.
pub(crate) fn gather(
    paths: &gp_evidence::Paths,
    games: Option<&Path>,
    game: Option<&str>,
    live: Option<Background>,
) -> Result<Facts> {
    let home = &paths.home;
    let games_dir = crate::roms_cmd::games_dir(games);
    let all = games_dir.as_deref().map(games_in).unwrap_or_default();
    let last = std::fs::read_to_string(home.join("work/serve/last-game"))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|g| all.contains(g));
    let subject = match game {
        Some(g) if all.iter().any(|x| x == g) => Some(g.to_owned()),
        Some(g) => match games_dir.as_deref() {
            Some(d) => bail!(
                "no game {g} in the games checkout {} (its games: {})",
                d.display(),
                if all.is_empty() {
                    "none".to_owned()
                } else {
                    all.join(", ")
                }
            ),
            None => bail!(
                "no game {g}: no games checkout was found. Looked in: {}",
                crate::roms_cmd::games_looked(games)
            ),
        },
        None => last.or_else(|| (all.len() == 1).then(|| all[0].clone())),
    };
    // A call a button on the page started (serve/jobs.rs) is the
    // person's; the others are the agent's.
    let runs: Vec<Value> = gp_mcp::activity::running(home)
        .into_iter()
        .filter(|r| game.is_none_or(|g| r["game"].as_str().is_none_or(|x| x == g)))
        .collect();
    let by_page = |r: &Value| r["by"] == json!("page");
    let mut f = Facts {
        games: all.clone(),
        asks: gp_mcp::asks::pending(home),
        sounds: gp_mcp::sound_proposal::for_next(home),
        sprites: gp_mcp::sprite_proposal::for_next(home),
        agent_runs: runs
            .iter()
            .filter(|r| !by_page(r))
            .map(|r| {
                (
                    r["what"].as_str().unwrap_or("").to_owned(),
                    gp_mcp::asks::now_ms().saturating_sub(r["started_ms"].as_u64().unwrap_or(0))
                        / 1000,
                )
            })
            .collect(),
        page_runs: runs
            .iter()
            .filter(|r| by_page(r))
            .map(|r| r["what"].as_str().unwrap_or("").to_owned())
            .collect(),
        changes: gp_mcp::activity::changes(home, None),
        verdicts: verdicts_waiting(home, &all),
        ..Facts::default()
    };
    let (Some(g), Some(gd)) = (subject, games_dir) else {
        if all.is_empty() {
            f.roms = rom_files(&paths.roms);
            if f.roms.len() == 1 {
                let files = rom_paths(&paths.roms);
                f.new_games = crate::new_game_name::new_games(games, &paths.roms, &files, 1);
            }
        }
        return Ok(f);
    };
    let gdir = gd.join(&g);
    f.game = Some(g.clone());
    f.changes = gp_mcp::activity::changes(home, Some(&g));
    f.page_changes = gp_mcp::activity::page_changes(home, Some(&g));
    let manifest: toml::Value = std::fs::read_to_string(gdir.join("template.toml"))
        .ok()
        .and_then(|t| toml::from_str(&t).ok())
        .unwrap_or(toml::Value::Table(Default::default()));
    f.title = manifest
        .get("template")
        .and_then(|t| t.get("title"))
        .and_then(|v| v.as_str())
        .unwrap_or(&g)
        .to_owned();
    let accepts: Vec<String> = manifest
        .get("source")
        .and_then(|s| s.get("accepts"))
        .and_then(|v| v.as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    f.rom_found = !accepts.is_empty()
        && crate::roms::find(&accepts, &[], &paths.roms).is_ok_and(|m| !m.is_empty());
    // A plan with no items (gp game new's) gives the triage nothing to try.
    // The rows the loop proposed have their items in the home's file.
    let home_tests = home.join("mechanics").join(&g).join("triage.toml");
    let item_rows = crate::mechanic::triage::item_rows(&gdir, &home_tests);
    f.triage_plan = !item_rows.is_empty();

    // The model and mapping the run plays: the working copy once there is one.
    let rdir = home.join("work/serve").join(&g);
    let mdir = if gp_model::parts::exists(&rdir.join("model")) {
        rdir.join("model")
    } else {
        gdir.clone()
    };
    let model = crate::mechanics::load_model(&mdir).ok();
    f.player = model.as_ref().and_then(gp_interp::scenario::player);
    let mapping = std::fs::read_to_string(mdir.join(gp_interp::mapping::MAPPING_FILE))
        .ok()
        .and_then(|t| gp_interp::mapping::Mapping::parse(&t).ok());
    f.player_mapped = match (&f.player, &mapping) {
        (Some(p), Some(m)) => m.fields.iter().any(|x| {
            x.path
                .strip_prefix("entities.")
                .and_then(|r| r.strip_prefix(p.as_str()))
                .is_some_and(|r| r.starts_with(['[', '.']))
        }),
        _ => false,
    };

    // The quest log and its sessions.
    let mdirs = home.join("mechanics").join(&g);
    let queue = crate::mechanic::scores::scored_queue(home, &g);
    let out_of_scope: BTreeSet<String> = queue
        .iter()
        .filter(|r| r["scope"] == json!("out"))
        .filter_map(|r| r["mechanic"].as_str().map(str::to_owned))
        .collect();
    f.triage_rows = item_rows
        .into_iter()
        .filter(|r| !out_of_scope.contains(r))
        .collect();
    f.left = left_rows(home, &gd, &g);
    if crate::steps::no_rom(Some(&gd), &g) {
        f.own = Some(crate::journeys::own_facts(home, Some(&gd), &g, &gdir));
    }
    for r in &queue {
        let Some(m) = r["mechanic"].as_str() else {
            continue;
        };
        if out_of_scope.contains(m) {
            continue;
        }
        let t = &r["triage"];
        let req = &t["request"];
        let s = |v: &Value| v.as_str().unwrap_or("").to_owned();
        f.rows.push(Row {
            mechanic: m.to_owned(),
            done: r["status"] == json!("done"),
            triaged: t["by"].is_string(),
            you: (t["by"] == json!("you")).then(|| Request {
                start: if req["where"].is_string() {
                    s(&req["where"])
                } else {
                    s(&req["from"])
                },
                todo: s(&req["do"]),
                stop: s(&req["stop"]),
            }),
        });
        if m.starts_with("sealed") || r["status"] == json!("done") {
            continue;
        }
        let waits = r["status"] == json!("asking you");
        match last_turn_at(&mdirs.join(m)) {
            Some((by, _, at)) if by == "player" => {
                if hand_off_open(at, r["changed_ms"].as_u64()) {
                    f.handoffs.push(m.to_owned());
                }
            }
            // The agent's last turn asks the person only when the row waits
            // on them or the turn is a question: a report has nothing to
            // answer.
            Some((by, text, _)) if by == "agent" && (waits || text.trim_end().ends_with('?')) => {
                f.asked.push((m.to_owned(), text))
            }
            _ => {}
        }
    }
    // Typed notes, oldest first, from the open mechanic's talk.
    if let Ok(cur) = std::fs::read_to_string(mdirs.join("current"))
        && let Ok(t) = std::fs::read_to_string(mdirs.join(cur.trim()).join("talk.ndjson"))
    {
        f.notes = t
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|v| v["by"] == json!("player"))
            .filter_map(|v| v["text"].as_str().map(str::to_owned))
            .filter(|t| typed(t))
            .collect();
    }

    // Clips: the sessions' and the corpus's.
    let set = crate::clipset::read_game(&gdir).ok();
    let kept: BTreeSet<(String, u64)> = set
        .iter()
        .flat_map(|s| &s.clips)
        .filter_map(|c| {
            let p: Vec<&str> = c.id.split('.').collect();
            let n = p.last()?.parse().ok()?;
            (p.len() >= 3).then(|| (p[1..p.len() - 1].join("."), n))
        })
        .collect();
    f.corpus_clips = set.as_ref().map_or(0, |s| s.clips.len() as u64);
    let excluded: BTreeSet<String> = set
        .as_ref()
        .and_then(|s| s.import.as_ref())
        .and_then(|i| i.get("exclude"))
        .and_then(|e| e.as_array())
        .into_iter()
        .flatten()
        .filter_map(|e| e.get("what").and_then(|w| w.as_str()).map(str::to_owned))
        .collect();
    let mut sessions: Vec<PathBuf> = std::fs::read_dir(&mdirs)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("clips").is_dir())
        .collect();
    sessions.sort();
    for s in sessions {
        let name = s
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_owned();
        let mut nums: Vec<u64> = std::fs::read_dir(s.join("clips"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                (p.extension()? == "toml")
                    .then(|| p.file_stem()?.to_str()?.parse().ok())
                    .flatten()
            })
            .collect();
        nums.sort();
        f.session_clips += nums.len() as u64;
        if name.starts_with("sealed") || out_of_scope.contains(&name) || excluded.contains(&name) {
            continue;
        }
        for n in nums {
            if !kept.contains(&(name.clone(), n)) && !excluded.contains(&format!("{name}.{n:03}")) {
                f.not_kept.push(format!("{name} {n}"));
            }
        }
    }

    // Scores, questions, the background.
    // The clips' scores are gp serve's background's, the store they are
    // kept in; none kept is no score (the old gate's status.json is gone).
    f.scores = background_scores(paths, &gd, &g);
    let run = crate::serve::game::Run {
        name: g.clone(),
        game: gdir.clone(),
        dir: rdir.clone(),
    };
    f.tells = crate::serve::tell::open(&run)
        .into_iter()
        .filter_map(|t| Some((t.id?, t.clip?, t.text)))
        .collect();
    let qage = age_s(&run.copy_dir().join("questions.toml"));
    f.questions = crate::serve::background::open_questions(&run)
        .into_iter()
        .filter(|q| q["answer"].is_null())
        .map(|q| Question {
            clip: q["clip"]
                .as_str()
                .filter(|c| !c.is_empty())
                .or(q["path"].as_str())
                .unwrap_or("a clip")
                .to_owned(),
            choices: q["choices"].as_array().map_or(0, Vec::len),
            age_s: qage,
        })
        .collect();
    f.background = live.unwrap_or_else(|| {
        let l = &read_json(&rdir.join("background").join("state.json"))["live"];
        Background {
            on: l["on"] == json!(true) && l["pid"].as_u64().is_some_and(alive),
            // The error that stopped it, kept until the queue starts again.
            error: l["error"].as_str().map(str::to_owned),
            ..Background::default()
        }
    });

    // The whole game, and online.
    if let Some(m) = crate::progress_measure::load(paths, &gdir, Some(&g))
        && let Some(w) = &m.whole
    {
        f.whole = if m.model != crate::progress_measure::model_key(&mdir) {
            Whole::Stale
        } else {
            match &w.first {
                None if w.compared > 0 => Whole::Same,
                None => Whole::NotMeasured,
                Some(s) => Whole::Parts {
                    together: s.at,
                    of: w.compared,
                    level: model.as_ref().map_or_else(
                        || s.level.clone(),
                        |md| gp_interp::scenario::level_words(md, &s.level),
                    ),
                },
            }
        };
    }
    f.published = published_link(home, &g);
    Ok(f)
}

/// The link a game's published record gives
/// (`$GP_HOME/work/published/GAME.json`, which `gp registry reindex`
/// writes when it lists a game version), if any.
pub(crate) fn published_link(home: &Path, game: &str) -> Option<String> {
    read_json(&home.join("work/published").join(format!("{game}.json")))["link"]
        .as_str()
        .map(str::to_owned)
}

/// The answer for one of the person's copies (a theme, a new game:
/// crate::journeys): the one `copy` names, else, when no game is named
/// either, the copy opened last on the page if that was after the last
/// game. None when the answer is a port's.
pub(crate) fn copy_answer(
    paths: &gp_evidence::Paths,
    games: Option<&Path>,
    game: Option<&str>,
    copy: Option<&str>,
) -> Result<Option<Answer>> {
    use crate::journeys as j;
    let name = match (copy, game) {
        (Some(c), _) => c.to_owned(),
        (None, None) => match j::last_copy(&paths.home) {
            Some(c) => c,
            None => return Ok(None),
        },
        _ => return Ok(None),
    };
    let c = match j::find(&paths.home, games, &name) {
        Ok(c) => c,
        Err(e) if copy.is_some() => return Err(e),
        Err(_) => return Ok(None),
    };
    let all = j::list(&paths.home, games);
    let mut a = j::answer(
        &j::gather(paths, &all, &c),
        &j::around(&paths.home, games, &c),
    );
    a.copies = j::lines(paths, &all);
    crate::wrong::apply_home(&paths.home, &mut a);
    Ok(Some(a))
}

/// `gp progress --next [--template GAME | --copy NAME]`.
pub(crate) fn run(
    paths: &gp_evidence::Paths,
    game: Option<&str>,
    copy: Option<&str>,
) -> Result<Outcome> {
    let a = match copy_answer(paths, None, game, copy)? {
        Some(a) => a,
        None => {
            let mut a = answer(&gather(paths, None, game, None)?);
            a.copies = crate::journeys::lines(paths, &crate::journeys::list(&paths.home, None));
            crate::wrong::apply_home(&paths.home, &mut a);
            a
        }
    };
    Ok(Outcome::ok(json_of(&a), text_of(&a)))
}

#[cfg(test)]
mod tests;
