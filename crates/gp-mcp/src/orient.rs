//! What gp can do, shown to a session without its asking (GitHub issue
//! 381). An agent told to learn gp read little, ran nothing, and worked a
//! day on wrong ideas of it; telling it to call `next`, to search and to
//! read the guide was not enough. So the server gives it: the jobs gp does,
//! each with its tool; the way of working for the kind of game at hand (a
//! port, a game made here, a remake of an earlier build), with the one
//! guide to follow and what the runner can work; the game played on
//! a short input, with its state read back; and what is known to be broken,
//! with what to use instead.
//!
//! The tool `orient` and `gp orient` answer with all of it. The server puts
//! it ahead of the first tool call's own answer, whichever tool that is,
//! and a short form again after [`AGAIN_CALLS`] calls or a gap of
//! [`AGAIN_GAP_MS`], and on every `next`, since it isn't told when a client
//! summarizes its context (crate::server).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Config, Image, Reply, run_gp};

/// One job gp does, with the tools and commands that do it and the section
/// of the docs that says how. Tests hold each name to a tool the server
/// lists (here), a command of gp's tree and a heading of the doc (gp-cli's
/// mcp_keeps_up), so the list can't name what gp no longer has.
pub struct Job {
    pub name: &'static str,
    /// What it does, in a line.
    pub says: &'static str,
    pub tools: &'static [&'static str],
    /// gp commands, by their words after `gp`.
    pub commands: &'static [&'static str],
    /// `docs/FILE.md#heading-slug`.
    pub read: &'static str,
}

/// The jobs, in the order a game is made.
pub const JOBS: &[Job] = &[
    Job {
        name: "Play a game on scripted input",
        says: "buttons, a stick or a press held over frames; its counters and state read back, and a picture",
        tools: &["run_preview"],
        commands: &["interp run", "input-log generate", "game build"],
        read: "docs/mcp.md#run_preview",
    },
    Job {
        name: "Record play and keep it",
        says: "a run kept as a baseline with what must hold at chosen frames, replayed after every change",
        tools: &["validate"],
        commands: &["interp baselines", "interp reach"],
        read: "docs/originals.md#model-baselines",
    },
    Job {
        name: "Compare",
        says: "two builds of a game, or a port and its ROM, on the same input: where each value parts",
        tools: &["game_compare"],
        commands: &["game compare", "interp compare"],
        read: "docs/originals.md#a-remake-of-an-earlier-build",
    },
    Job {
        name: "Refine",
        says: "fit a model's numbers to what the original does, and ask about what no number fits",
        tools: &["model_refine", "model_questions"],
        commands: &["model refine"],
        read: "docs/mechanics.md#the-refinement-loop",
    },
    Job {
        name: "Make a game",
        says: "from nothing or a template, with no ROM; rules its components can't say are its own hook code",
        tools: &["template_fork", "registry_search", "surface_describe"],
        commands: &["game new", "game hooks", "template build"],
        read: "docs/originals.md#start-one",
    },
    Job {
        name: "Change it while the person plays",
        says: "edit the game's files; PLAY on its page builds each change in seconds; commit only on their keep",
        tools: &["model_edit", "contract_edit"],
        commands: &["game changed", "game keep", "game drop"],
        read: "docs/originals.md#tuning-it-by-playing",
    },
    Job {
        name: "Pictures",
        says: "a look for a game: every pose of a character made, shown, reviewed and placed",
        tools: &[
            "actor_make",
            "actor_sheet",
            "picture_show",
            "assets_generate",
            "assets_place",
        ],
        commands: &[
            "theme kit",
            "theme look new",
            "theme look check",
            "theme pose tint",
        ],
        read: "docs/originals.md#its-pictures",
    },
    Job {
        name: "Moves",
        says: "videos of a performer that later drive a character, kept in the home with their measures and who may use each",
        tools: &[],
        commands: &[
            "move add",
            "move takes",
            "move beats",
            "move bars",
            "move onsets",
            "move chart",
            "move tap",
            "move watch",
            "move routine",
            "move measure",
            "move set",
            "move sheet",
            "move list",
            "move show",
            "move trim",
            "move ends",
            "move rig",
            "move figure",
            "move drop",
            "theme actor moves status",
            "theme actor moves joins",
            "theme actor moves beside",
            "theme actor moves routine",
            "theme actor moves routine-make",
            "theme actor moves add",
            "theme actor moves drop",
            "theme actor moves defaults",
            "theme actor moves recut",
            "theme actor copy",
        ],
        read: "docs/moves.md#the-commands",
    },
    Job {
        name: "Sound",
        says: "a game's sounds described, edited and heard",
        tools: &["sound_describe", "sound_edit", "sound_preview"],
        commands: &[],
        read: "docs/mcp.md#sound_banks-sound_describe-sound_edit-sound_preview",
    },
    Job {
        name: "Share",
        says: "a build the person plays in a browser, and a link for others",
        tools: &["build_publish", "host_your_own"],
        commands: &["game share"],
        read: "docs/originals.md#a-game-with-its-own-code",
    },
    Job {
        name: "Port a ROM the person owns",
        says: "read its code, find its mechanics, and check the model against clips of the ROM",
        tools: &["watch_start", "scene_find", "moments"],
        commands: &["corpus score"],
        read: "docs/mcp.md#prompts-and-resources",
    },
    Job {
        name: "Ask gp",
        says: "whether gp has a thing and how to reach it; every command with its help",
        tools: &["orient", "search", "gp_commands", "gp_run", "next"],
        commands: &["search"],
        read: "docs/mcp.md#orient",
    },
];

/// The kind of game at hand, which decides the way of working.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A port of a ROM the person owns: its folder has a `roms.toml`.
    Port,
    /// A game made here, with no ROM.
    MadeHere,
    /// A game made here that remakes an earlier build of it.
    Remake,
    /// No game named or found.
    None,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Port => "port",
            Kind::MadeHere => "made here",
            Kind::Remake => "remake",
            Kind::None => "none",
        }
    }
}

/// The way of working for a game made here: quoted by the search's ways
/// and the runner's refusal, so they say one thing.
#[macro_export]
macro_rules! way_made_here {
    () => {
        "A game made here (no ROM) is judged by playing it: the person plays on its page's PLAY tab and says what feels wrong, you change the game's own files (model_edit for a number or a rule, its ext/src/lib.rs by hand), the page builds each change in seconds, and nothing is committed until they say keep (gp game keep). The runner works its quest-log rows as it does any game's, once it is in the games checkout, each row held by the game's own checks (gp validate, gp interp baselines); how it feels is for the person to say. Guide: docs/originals.md, \"Tuning it by playing\"."
    };
}

/// [`way_made_here`] as a constant.
pub const WAY_MADE_HERE: &str = way_made_here!();

/// The way of working for a remake of an earlier build.
#[macro_export]
macro_rules! way_remake {
    () => {
        "A remake, rebuild or rewrite of a game that already plays: the earlier build is the thing to match, so play it through gp before you plan or write anything (orient with the game plays it; run_preview and gp interp run play it on your input). Offer the small repair first: change the game that plays, in place, with the person playing. Rewrite only on their word, and then compare the new build with the earlier one on the same input (gp game compare) at each step. It is a game made here, so the rest is as for one. Guide: docs/originals.md, \"A remake of an earlier build\" and \"Tuning it by playing\"."
    };
}

/// [`way_remake`] as a constant.
pub const WAY_REMAKE: &str = way_remake!();

/// The way of working for a port.
pub const WAY_PORT: &str = "A port of a ROM the person owns: the port prompt (/gp:port) starts or goes on with it, next gives each step, the model is checked against clips of the ROM (gp corpus score), and the runner can work its quest-log rows, each with a measure. Guide: the port prompt, and the skill element-extraction for one element.";

/// The way of working when no game is at hand.
pub const WAY_NONE: &str = "No game is at hand. Name one (orient with copy, or dir) to see it played. A new game with no ROM starts from nothing (gp game new NAME --empty) or from a template (registry_search, then template_fork), and its steps are docs/originals.md, \"Start one\"; a port starts with the port prompt.";

/// The way of working for a kind of game.
pub fn way(kind: Kind) -> String {
    match kind {
        Kind::Port => WAY_PORT.to_owned(),
        Kind::MadeHere => format!(
            "{WAY_MADE_HERE} If this game is to be remade or rebuilt: it plays, and it is the thing to match; see the remake way (orient with earlier)."
        ),
        Kind::Remake => format!("{WAY_REMAKE} {WAY_MADE_HERE}"),
        Kind::None => WAY_NONE.to_owned(),
    }
}

/// The jobs as lines: each job, what it does and its tools and commands.
pub fn jobs_text() -> String {
    let mut out = String::new();
    for j in JOBS {
        let mut how: Vec<String> = j.tools.iter().map(|t| (*t).to_owned()).collect();
        how.extend(j.commands.iter().map(|c| format!("gp {c}")));
        out.push_str(&format!("- {}: {} ({})\n", j.name, j.says, how.join(", ")));
    }
    out
}

/// The short form, given again in a long session: the jobs by their first
/// tool, and the ways of working in a line each.
pub fn short() -> String {
    let jobs: Vec<String> = JOBS
        .iter()
        .map(|j| {
            let first = j
                .tools
                .first()
                .map(|t| (*t).to_owned())
                .or_else(|| j.commands.first().map(|c| format!("gp {c}")))
                .unwrap_or_default();
            format!("{} ({first})", j.name.to_lowercase())
        })
        .collect();
    format!(
        "gp, in short (orient gives all of it, with the game played): {}. A game made here: the person plays, you change its files, PLAY rebuilds, keep on their word. A remake: play the earlier build first, repair before rewrite, compare on the same input. A port: the port prompt, next, clips of the ROM. Before you say gp can't, call search.",
        jobs.join("; ")
    )
}

/// A way of working, as the search finds it (GitHub issue 383): the four
/// questions that opened a bad session found nothing, or a page about
/// something else. Each is an entry of kind `way`, weighed ahead of the
/// docs, whose title holds the words people ask in.
pub struct Way {
    pub id: &'static str,
    pub title: &'static str,
    /// The passage: what to do, first; then other words it is asked in.
    pub text: &'static str,
    /// When it is used, in a sentence.
    pub when: &'static str,
    /// The tools and commands to reach for (`tool:orient`, `command:game keep`).
    pub uses: &'static [&'static str],
}

/// The ways the search answers with.
pub const WAYS: &[Way] = &[
    Way {
        id: "way:what-gp-can-do",
        title: "What gp can do: an overview of its capabilities, to learn, study and understand gp and its MCP tools",
        text: "To learn what gp can do, call orient (gp orient in a shell) before you plan or read anything else: it lists the jobs gp does with the tool for each, says how to work on the kind of game at hand, and plays the game so you see it run. gp plays a game on scripted input and reads its state back (run_preview), keeps a run as a baseline, compares two builds on one input, refines numbers, makes a game with no ROM, changes it while the person plays, makes its pictures and sound, shares it, and ports a ROM the person owns. Reading the docs is not learning gp: play the game through gp and show what came back. Also asked as: capabilities, features, overview, what are the tools, how does gp work, get to know gp, read the docs, explore gp.",
        when: "Before planning any work with gp, and whenever you are asked what gp can do.",
        uses: &["tool:orient", "tool:run_preview", "tool:search"],
    },
    Way {
        id: "way:a-game-made-here",
        title: "How to work on a game made here, an original: is the runner used, the loop, quest-log rows, workers and cards",
        text: concat!(
            way_made_here!(),
            " So tune an original with the person while they play, and give the runner the rows whose result a check can show. Asked for the runner because it follows gp's workflow, say that it takes an original's rows too, and that the feel of the game is tuned by playing. Also asked as: which workflow, the gp way, the loop, automation, a queue of cards, workers on my own game, an original game."
        ),
        when: "Working on a game made here, with no ROM, or asked whether the runner follows gp's workflow.",
        uses: &["command:game keep", "tool:model_edit", "tool:build_publish"],
    },
    Way {
        id: "way:record-and-refine",
        title: "Record gameplay, compare it and refine the game with gp's tools",
        text: "Record play: a run is kept as a baseline in the game's baselines/ folder, its holds and what must hold at chosen frames (gp interp baselines DIR --write fills one written by hand; gp interp reach DIR --record finds one by search), and a person's own play is kept as presses. Compare: gp game compare plays two builds of a game on the same input and says where each value parts; a port is compared with its ROM by gp interp compare and the lockstep. Refine: gp model refine fits a model's numbers to the original and asks about what no number fits (model_refine, model_questions), for a port against clips of its ROM and for a remake against the earlier build. Guides: docs/originals.md, \"Model baselines\" and \"A remake of an earlier build\"; docs/interpreter.md, \"Refining from the lockstep\"; docs/mechanics.md, \"The refinement loop\"; docs/corpus.md, \"Human play\". Also asked as: capture a session, record me playing, tune it from a recording, measure the feel, match the original.",
        when: "Asked to record play, compare two games or refine a game from play.",
        uses: &[
            "command:interp baselines",
            "command:game compare",
            "tool:model_refine",
        ],
    },
    Way {
        id: "way:a-remake",
        title: "Rebuild, remake, rewrite, redo or convert an old game as a new gp game, properly",
        text: concat!(
            way_remake!(),
            " Also asked as: rebuild my old game, make it again the gp way, port my earlier build, redo it properly, start over, clean it up, restructure it, migrate it, the old version, the previous build, the first build."
        ),
        when: "Asked to rebuild, remake or rewrite a game that gp already plays.",
        uses: &["tool:orient", "command:game compare", "tool:run_preview"],
    },
];

/// The tool `orient`'s arguments.
#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OrientArgs {
    /// The game at hand: a copy's name (a folder under $GP_HOME/work/mcp).
    /// Left out with `dir`, the game in the folder the session started in,
    /// else none.
    #[serde(default)]
    pub copy: Option<String>,
    /// The game at hand as a folder that holds its model.toml, instead of
    /// `copy`.
    #[serde(default)]
    pub dir: Option<String>,
    /// For a remake: the earlier build, a copy's name or a folder. Both
    /// are then played.
    #[serde(default)]
    pub earlier: Option<String>,
    /// False leaves the play out (the jobs and the way only).
    #[serde(default)]
    pub play: Option<bool>,
    /// A guide to read, in place of the rest: a doc orient names, whole
    /// or one section of it (`docs/originals.md#tuning-it-by-playing`).
    #[serde(default)]
    pub guide: Option<String>,
}

/// The guides orient names, carried in gp itself: a session opened in a
/// game's folder has no checkout to read them from.
pub const GUIDES: &[(&str, &str)] = &[
    (
        "docs/originals.md",
        include_str!("../../../docs/originals.md"),
    ),
    (
        "docs/interpreter.md",
        include_str!("../../../docs/interpreter.md"),
    ),
    (
        "docs/mechanics.md",
        include_str!("../../../docs/mechanics.md"),
    ),
    ("docs/corpus.md", include_str!("../../../docs/corpus.md")),
    ("docs/mcp.md", include_str!("../../../docs/mcp.md")),
    ("docs/moves.md", include_str!("../../../docs/moves.md")),
];

/// A heading's anchor, as the docs link to it.
pub fn slug(heading: &str) -> String {
    heading
        .trim_start_matches('#')
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            'a'..='z' | '0'..='9' | '_' | '-' => Some(c),
            ' ' => Some('-'),
            _ => None,
        })
        .collect()
}

/// The text of the guide `name`: `docs/FILE.md`, or with `#anchor` the one
/// section under that heading, up to the next heading of its level.
pub fn guide(name: &str) -> Result<String, String> {
    let (file, anchor) = match name.split_once('#') {
        Some((f, a)) => (f, Some(a)),
        None => (name, None),
    };
    let stem = file.trim_start_matches("docs/").trim_end_matches(".md");
    let Some((path, text)) = GUIDES.iter().find(|(p, _)| *p == format!("docs/{stem}.md")) else {
        let have: Vec<&str> = GUIDES.iter().map(|(p, _)| *p).collect();
        return Err(format!(
            "no guide {name}: orient carries {}",
            have.join(", ")
        ));
    };
    let Some(anchor) = anchor.filter(|a| !a.is_empty()) else {
        return Ok((*text).to_owned());
    };
    let level = |l: &str| l.chars().take_while(|c| *c == '#').count();
    let mut out = String::new();
    let mut depth = 0;
    let mut fenced = false;
    for l in text.lines() {
        if l.starts_with("```") {
            fenced = !fenced;
        }
        let heading = !fenced && l.starts_with('#');
        if depth == 0 {
            if heading && slug(l) == anchor {
                depth = level(l);
            } else {
                continue;
            }
        } else if heading && level(l) <= depth {
            break;
        }
        out.push_str(l);
        out.push('\n');
    }
    if out.is_empty() {
        let have: Vec<String> = text
            .lines()
            .filter(|l| l.starts_with('#'))
            .map(slug)
            .collect();
        return Err(format!(
            "{path} has no section #{anchor}: its sections are {}",
            have.join(", ")
        ));
    }
    Ok(out)
}

/// The sections a session should have read before it plans, by the kind
/// of game: given whole with the first answer, since a guide only named
/// was not read on 2026-12-24.
fn guides_of(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::MadeHere => &[
            "docs/originals.md#tuning-it-by-playing",
            "docs/originals.md#a-remake-of-an-earlier-build",
        ],
        Kind::Remake => &[
            "docs/originals.md#a-remake-of-an-earlier-build",
            "docs/originals.md#tuning-it-by-playing",
        ],
        Kind::Port | Kind::None => &[],
    }
}

/// The tool `orient`'s description.
pub const DESCRIPTION: &str = "What gp can do and how to work on the game at hand, in one reply, with the game played: call it first, before you plan or write anything. With guide, it gives that guide's text instead (docs/originals.md, or one section: docs/originals.md#tuning-it-by-playing), which needs no checkout. It gives the jobs gp does (play a game on scripted input, record, compare, refine, make a game, change it while the person plays, pictures, sound, share, port), each with its tools and commands; the way of working for this kind of game (a port, a game made here with no ROM, or a remake of an earlier build), with the one guide to follow and what the runner can work; the game played on a short input, with its counters and state read back and a picture where gp can draw one (for a remake, the earlier build too: earlier names it); and what is known to be broken for this kind of game, with what to use instead. The game is copy (a copy's name) or dir (a folder with a model.toml); left out, the game in the folder the session started in.";

/// A game's folder, from the arguments or the folder the session is in.
pub fn game_at(
    config: &Config,
    copy: Option<&str>,
    dir: Option<&str>,
) -> Result<Option<PathBuf>, String> {
    if let Some(c) = copy.filter(|c| !c.is_empty()) {
        return config.existing_copy(c).map(Some);
    }
    if let Some(d) = dir.filter(|d| !d.is_empty()) {
        let p = PathBuf::from(d);
        return match holds_game(&p) {
            true => Ok(Some(p)),
            false => Err(format!("{d} holds no model.toml: dir is a game's folder")),
        };
    }
    Ok(std::env::current_dir().ok().and_then(|d| game_under(&d)))
}

fn holds_game(dir: &Path) -> bool {
    gp_model::parts::exists(dir)
}

/// The game in `dir`: the folder itself, or the one folder in it (or one
/// below that) that holds a model; None when there is none or more than
/// one.
pub fn game_under(dir: &Path) -> Option<PathBuf> {
    if holds_game(dir) {
        return Some(dir.to_owned());
    }
    let subs = |d: &Path| -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_dir()
                    && !p
                        .file_name()
                        .and_then(OsStr::to_str)
                        .is_some_and(|n| n.starts_with('.') || n == "target" || n == "node_modules")
            })
            .collect();
        v.sort();
        v
    };
    let first = subs(dir);
    let mut found: Vec<PathBuf> = first.iter().filter(|p| holds_game(p)).cloned().collect();
    if found.is_empty() && first.len() <= 16 {
        for s in &first {
            found.extend(subs(s).into_iter().filter(|p| holds_game(p)));
        }
    }
    (found.len() == 1).then(|| found.remove(0))
}

/// The kind of the game in `dir`.
pub fn kind_of(dir: &Path) -> Kind {
    if dir.join("roms.toml").is_file() {
        Kind::Port
    } else {
        Kind::MadeHere
    }
}

/// How long the first call of a session waits for the game to be played
/// before it answers without it: a module's first build takes about a
/// minute.
pub const PROOF_WAIT: Duration = Duration::from_secs(100);

/// The most values a play reads back.
pub const VALUES: usize = 24;

/// The frames played when the game has no baseline of its own.
pub const IDLE_FRAMES: usize = 300;

/// A game played on a short input: what was played and what came back.
fn play(config: &Config, dir: &Path) -> Result<Value, String> {
    let started = std::time::Instant::now();
    let os = |s: &str| OsStr::new(s).to_owned();
    let run = |args: Vec<std::ffi::OsString>| -> Result<(i32, Value), String> {
        let refs: Vec<&OsStr> = args.iter().map(|a| a.as_os_str()).collect();
        run_gp(config, &refs)
    };
    let mut steps: Vec<String> = Vec::new();
    // Its pictures and tables, made from authored.toml when it has one.
    if dir.join("authored.toml").is_file() {
        run(vec![os("template"), os("build"), dir.into()])
            .map_err(|e| format!("gp template build {}: {e}", dir.display()))?;
        steps.push("gp template build DIR".into());
    }
    // Its own code, built into its module (reused until the code changes).
    let mut module: Option<PathBuf> = None;
    if dir.join("ext").join("Cargo.toml").is_file() {
        let (_, j) = run(vec![os("game"), os("build"), dir.into()])
            .map_err(|e| format!("gp game build {}: {e}", dir.display()))?;
        module = j["module"].as_str().map(PathBuf::from);
        if module.is_none() {
            return Err(format!(
                "gp game build {} gave no module: {j}",
                dir.display()
            ));
        }
        steps.push("gp game build DIR".into());
    }
    // The input: its first baseline, else nothing held.
    let mut baselines: Vec<PathBuf> = std::fs::read_dir(dir.join("baselines"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    baselines.sort();
    let mut args = vec![os("interp"), os("run"), dir.into()];
    let input;
    let idle;
    if let Some(b) = baselines.first() {
        args.extend([os("--baseline"), b.into()]);
        input = format!(
            "its baseline {}",
            b.file_stem().and_then(OsStr::to_str).unwrap_or_default()
        );
        steps.push("gp interp run DIR --baseline DIR/baselines/NAME.toml".into());
    } else {
        let tmp = std::env::temp_dir().join(format!("gp-orient-{}.log", std::process::id()));
        run(vec![
            os("input-log"),
            os("generate"),
            os("--frames"),
            os(&IDLE_FRAMES.to_string()),
            os("--out"),
            tmp.clone().into(),
        ])?;
        args.extend([os("--input"), tmp.clone().into()]);
        input = format!("{IDLE_FRAMES} frames with nothing held");
        steps.push(
            "gp input-log generate --frames N --hold ... --out LOG; gp interp run DIR --input LOG"
                .into(),
        );
        idle = Some(tmp);
        let _ = &idle;
    }
    if let Some(m) = &module {
        args.extend([os("--module"), m.into()]);
    }
    let (_, j) = run(args).map_err(|e| format!("gp interp run {}: {e}", dir.display()))?;
    let mut values = serde_json::Map::new();
    let mut more = 0usize;
    for v in j["state"].as_array().into_iter().flatten() {
        let (Some(p), Some(val)) = (v["path"].as_str(), v["value"].as_str()) else {
            continue;
        };
        let wanted = p == "level"
            || p.starts_with("counters.")
            || (p.starts_with("rules.") && p.ends_with(".state"));
        if !wanted {
            continue;
        }
        if values.len() < VALUES {
            values.insert(p.to_owned(), json!(val));
        } else {
            more += 1;
        }
    }
    Ok(json!({
        "input": input,
        "frames": j["frames"],
        "values": values,
        "more_values": more,
        "own_code": module.is_some(),
        "baselines": baselines.len(),
        "ran": steps,
        "seconds": (started.elapsed().as_secs_f64() * 10.0).round() / 10.0,
    }))
}

/// [`play`], given up on after `wait`: the build goes on, and the answer
/// says to ask again.
fn play_within(config: &Config, dir: &Path, wait: Option<Duration>) -> Value {
    let Some(wait) = wait else {
        return play(config, dir).unwrap_or_else(|e| json!({ "error": e }));
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let (c, d) = (config.clone(), dir.to_owned());
    std::thread::spawn(move || {
        let _ = tx.send(play(&c, &d));
    });
    match rx.recv_timeout(wait) {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => json!({ "error": e }),
        Err(_) => json!({
            "error": format!(
                "it was still building after {} s: call orient again to see it played",
                wait.as_secs()
            )
        }),
    }
}

/// A picture of the game's last frame, when it is a copy run_preview can
/// draw.
fn picture(config: &Config, dir: &Path) -> Option<Image> {
    let name = dir.file_name()?.to_str()?;
    let same = config.work.join(name);
    let same = std::fs::canonicalize(&same).ok()? == std::fs::canonicalize(dir).ok()?;
    if !same {
        return None;
    }
    let r = crate::tools::call(
        config,
        "run_preview",
        json!({"copy": name, "frames": IDLE_FRAMES, "picture": true, "paths": ["level"]}),
    )?;
    if r.is_error {
        return None;
    }
    r.images.into_iter().next()
}

/// The line of an issue's text that says what to use instead of what is
/// broken, and the kinds of game it is about.
const USE_INSTEAD: &str = "use instead:";
const AFFECTS: &str = "affects:";

/// What is known to be broken for a kind of game: the open issues of the
/// cache `gp index rebuild --issues` fills whose text has a line `Use
/// instead: ...`, and no line `Affects:` that leaves the kind out.
pub fn broken(home: &Path, kind: Kind) -> Vec<Value> {
    let file = home.join("work").join("index").join("issues.json");
    let Some(v) = std::fs::read_to_string(file)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for i in v["issues"].as_array().into_iter().flatten() {
        if !i["state"]
            .as_str()
            .is_some_and(|s| s.eq_ignore_ascii_case("open"))
        {
            continue;
        }
        let mut text = i["body"].as_str().unwrap_or_default().to_owned();
        for c in i["comments"].as_array().into_iter().flatten() {
            text.push('\n');
            text.push_str(c["body"].as_str().unwrap_or_default());
        }
        let line = |key: &str| {
            text.lines().rev().find_map(|l| {
                let l = l.trim().trim_start_matches(['-', '*', ' ']);
                let low = l.to_lowercase();
                low.starts_with(key)
                    .then(|| l[key.len()..].trim().to_owned())
            })
        };
        let Some(instead) = line(USE_INSTEAD).filter(|s| !s.is_empty()) else {
            continue;
        };
        if let Some(a) = line(AFFECTS) {
            let a = a.to_lowercase();
            let about = match kind {
                Kind::Port => a.contains("port"),
                Kind::MadeHere | Kind::Remake => a.contains("made here") || a.contains("original"),
                Kind::None => true,
            };
            if !about && !a.contains("every") && !a.contains("all") {
                continue;
            }
        }
        out.push(json!({
            "issue": i["number"],
            "title": i["title"],
            "use_instead": instead,
        }));
    }
    out
}

/// Makes the game in `dir` playable on its page: its folder linked among
/// the copies when no copy has its name, and built for the page the quick
/// way when no build is there. On 2026-12-24 two fresh sessions gave the
/// person a link with nothing built behind it, and two rewrote for over
/// twenty minutes before the person had anything to play: orient does it
/// itself, so a session's first answer comes with a link that plays.
fn make_page(config: &Config, dir: &Path) {
    let Some(name) = dir.file_name().and_then(OsStr::to_str) else {
        return;
    };
    if !gp_model::path::is_name(name) || crate::asks::served(&config.home).is_none() {
        return;
    }
    let copy = config.work.join(name);
    if std::fs::symlink_metadata(&copy).is_err() {
        let _ = std::fs::create_dir_all(&config.work);
        #[cfg(unix)]
        let _ = std::os::unix::fs::symlink(dir, &copy);
    }
    let same = match (std::fs::canonicalize(&copy), std::fs::canonicalize(dir)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    let built = config
        .work
        .join(".publish")
        .join(name)
        .join("web-preview")
        .join("index.html")
        .is_file();
    if same && !built {
        let _ = crate::tools::call(
            config,
            "build_publish",
            json!({ "copy": name, "tuning": true }),
        );
    }
}

/// Where the person plays the game in `dir`: its PLAY page on the gp
/// serve running for this home, which builds each change, or what is
/// missing for it (docs/originals.md, "Tuning it by playing").
fn page_of(config: &Config, dir: &Path) -> Value {
    let name = dir.file_name().and_then(OsStr::to_str).unwrap_or("NAME");
    let copy = config.work.join(name);
    let same = |a: &Path, b: &Path| match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    let linked = same(&copy, dir);
    let link = format!(
        "give it its page first by linking its folder among the copies (ln -s {} {})",
        dir.display(),
        copy.display()
    );
    // The page plays a build made for it; with none, the person is shown
    // a button and waits minutes, so the agent makes it first.
    let built = config
        .work
        .join(".publish")
        .join(name)
        .join("web-preview")
        .join("index.html")
        .is_file();
    let build = match built {
        true => " It is built: give the person this link in your next message, before you go on, so they are playing while you work.".to_owned(),
        false => format!(
            " It isn't built for the page yet. Do that now, before anything else: build_publish with copy \"{name}\" and tuning true, then give the person this link in your next message, so they are playing the build that exists while you work. Without the build the page shows them a button and a wait."
        ),
    };
    match crate::asks::served(&config.home).and_then(|v| v["port"].as_u64()) {
        Some(port) => {
            let url = format!("http://127.0.0.1:{port}/mechanic/{name}/");
            let says = match linked {
                true => format!("{url} (it builds and plays each change to its files).{build}"),
                false => format!("{link}, then {url} (it builds and plays each change).{build}"),
            };
            json!({ "url": url, "linked": linked, "built": built, "serve": true, "says": says })
        }
        None => {
            let start =
                "no gp serve runs for this home, and the person starts it (gp serve --port 7796)";
            let says = match linked {
                true => format!("{start}; its page is then /mechanic/{name}/"),
                false => format!("{start}; {link}, and its page is then /mechanic/{name}/"),
            };
            json!({ "linked": linked, "serve": false, "says": says })
        }
    }
}

fn played_text(name: &str, p: &Value) -> String {
    if let Some(e) = p["error"].as_str() {
        return format!("{name} was not played: {e}\n");
    }
    let values: Vec<String> = p["values"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| format!("{k}={}", v.as_str().unwrap_or_default()))
        .collect();
    let more = match p["more_values"].as_u64() {
        Some(n) if n > 0 => format!(" (and {n} more: run_preview with paths reads any)"),
        _ => String::new(),
    };
    format!(
        "{name} was played just now on {}, {} frames, in {} s{}: {}{more}\n  as you can: {}\n",
        p["input"].as_str().unwrap_or_default(),
        p["frames"],
        p["seconds"],
        if p["own_code"] == json!(true) {
            ", through its own code's module"
        } else {
            ""
        },
        values.join(" "),
        p["ran"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("; "),
    )
}

/// Everything `orient` answers, as JSON with `text`, and the picture.
/// `wait` bounds the play (the first call of a session); None waits for it.
pub fn orient_with(
    config: &Config,
    a: &OrientArgs,
    wait: Option<Duration>,
) -> Result<Reply, String> {
    if let Some(g) = a.guide.as_deref().filter(|g| !g.is_empty()) {
        let text = guide(g)?;
        return Ok(Reply::ok(json!({ "guide": g, "text": text })));
    }
    let dir = game_at(config, a.copy.as_deref(), a.dir.as_deref())?;
    let earlier = match a.earlier.as_deref().filter(|e| !e.is_empty()) {
        Some(e) if Path::new(e).is_dir() => Some(PathBuf::from(e)),
        Some(e) => Some(config.existing_copy(e)?),
        None => None,
    };
    let kind = match (&dir, &earlier) {
        (None, None) => Kind::None,
        (_, Some(_)) => Kind::Remake,
        (Some(d), None) => kind_of(d),
    };
    let name_of = |d: &Path| {
        d.file_name()
            .and_then(OsStr::to_str)
            .unwrap_or("the game")
            .to_owned()
    };
    let mut text = String::from("What gp can do, by job (each with its tools and commands):\n");
    text.push_str(&jobs_text());
    text.push_str(&format!(
        "\nThe way of working ({}):\n{}\n",
        match (&dir, kind) {
            (Some(d), _) => format!("{}, {}", name_of(d), kind.name()),
            (None, Kind::Remake) => "a remake".to_owned(),
            _ => "no game at hand".to_owned(),
        },
        way(kind)
    ));
    let mut out = json!({
        "kind": kind.name(),
        "way": way(kind),
        "runner": match kind {
            Kind::None => "works a game's quest-log rows",
            _ => "can work its quest-log rows",
        },
        "jobs": JOBS.iter().map(|j| json!({
            "job": j.name, "says": j.says, "tools": j.tools, "commands": j.commands, "read": j.read,
        })).collect::<Vec<_>>(),
    });
    let mut images = Vec::new();
    if a.play != Some(false) && kind != Kind::Port {
        text.push('\n');
        for (key, d) in [("played", &dir), ("earlier_played", &earlier)] {
            let Some(d) = d else { continue };
            let p = play_within(config, d, wait);
            text.push_str(&played_text(&name_of(d), &p));
            out[key] = p;
            if let Some(mut i) = picture(config, d) {
                i.label = format!(
                    "{} after {IDLE_FRAMES} frames with nothing held",
                    name_of(d)
                );
                images.push(i);
            }
        }
        if dir.is_some() && earlier.is_some() {
            text.push_str("Both play. gp game compare plays them on one input and says where each value parts.\n");
        }
    } else if kind == Kind::Port {
        text.push_str("\nA port is played against its ROM: next says where it stands, and run_preview plays its model.\n");
    }
    if let Some(d) = dir.as_ref().filter(|_| kind != Kind::Port) {
        if a.play != Some(false) {
            match wait {
                // Asked for: the reply waits for the build.
                None => make_page(config, d),
                // Carried ahead of another tool's answer: built behind it.
                Some(_) => {
                    let (c, d) = (config.clone(), d.clone());
                    std::thread::spawn(move || make_page(&c, &d));
                }
            }
        }
        let page = page_of(config, d);
        // At the top, ahead of the jobs: three fresh sessions read this
        // line in the middle of the reply and gave the link only at the
        // end of their work, up to 13 minutes on.
        let first = match page["built"].as_bool() == Some(true) && page["serve"] == json!(true) {
            true => format!(
                "FIRST, before any other call: write the person one line with this link, where the game as it stands plays now: {}\n\n",
                page["url"].as_str().unwrap_or_default()
            ),
            false => String::new(),
        };
        text = format!(
            "{first}{text}\nFor the person to play it: {}\n",
            page["says"].as_str().unwrap_or_default()
        );
        if !first.is_empty() {
            out["0_say_first"] = json!(first.trim_end());
        }
        out["page"] = page;
    }
    if let Some(d) = &dir {
        out["game"] = json!({ "name": name_of(d), "dir": d });
    }
    if let Some(d) = &earlier {
        out["earlier"] = json!({ "name": name_of(d), "dir": d });
    }
    let b = broken(&config.home, kind);
    if !b.is_empty() {
        text.push_str("\nKnown to be broken, with what to use instead:\n");
        for i in &b {
            text.push_str(&format!(
                "- #{} {}: {}\n",
                i["issue"],
                i["title"].as_str().unwrap_or_default(),
                i["use_instead"].as_str().unwrap_or_default()
            ));
        }
    }
    out["broken"] = json!(b);
    let read: Vec<&str> = guides_of(kind).to_vec();
    for g in &read {
        if let Ok(t) = guide(g) {
            text.push_str(&format!("\nThe guide, {g}, in full:\n{}", t.trim_end()));
            text.push('\n');
        }
    }
    out["guides"] = json!(read);
    text.push_str(
        "\nBefore you say gp can't do a thing, call search. Any guide named here is read with orient and guide (\"docs/originals.md\", or one section: \"docs/originals.md#model-baselines\"), in a shell gp orient --guide NAME: no checkout is needed. Follow the guide before you plan.",
    );
    out["text"] = json!(text);
    let mut r = Reply::ok(out);
    r.images = images;
    Ok(r)
}

/// The tool `orient`.
pub fn orient(config: &Config, a: OrientArgs) -> Result<Reply, String> {
    orient_with(config, &a, None)
}

/// After this many tool calls the short form comes again.
pub const AGAIN_CALLS: u32 = 25;

/// After a gap this long between two calls the short form comes again: a
/// client that summarized its context has likely done so in one.
pub const AGAIN_GAP_MS: u64 = 20 * 60 * 1000;

/// What a session has been shown, for the server to decide what a call's
/// answer carries ahead of it.
#[derive(Debug, Default)]
pub struct Shown {
    /// Whether the first call's orient was given.
    pub first: bool,
    /// Tool calls since orient, whole or short, was last given.
    pub calls: u32,
    /// When the last call was, 0 before any.
    pub last_ms: u64,
}

/// What a call's answer carries ahead of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carry {
    /// All of it, with the game played: the first call of a session.
    Whole,
    /// The short form.
    Short,
    Nothing,
}

impl Shown {
    /// What the call of `tool` at `now_ms` carries, noting it as shown.
    pub fn carry(&mut self, tool: &str, now_ms: u64) -> Carry {
        let gap = self.last_ms != 0 && now_ms.saturating_sub(self.last_ms) >= AGAIN_GAP_MS;
        self.last_ms = now_ms.max(1);
        if tool == "orient" {
            self.first = true;
            self.calls = 0;
            return Carry::Nothing;
        }
        if !self.first {
            self.first = true;
            self.calls = 0;
            return Carry::Whole;
        }
        self.calls += 1;
        if tool == "next" || gap || self.calls >= AGAIN_CALLS {
            self.calls = 0;
            return Carry::Short;
        }
        Carry::Nothing
    }
}

/// The key a reply's JSON carries orient under: digits sort ahead of every
/// other key, so it is read first.
pub const KEY: &str = "0_read_this_first";

/// Puts what `carry` says ahead of `reply`'s own answer: under [`KEY`] in
/// its JSON, and returned as the text to send first.
pub fn put_ahead(config: &Config, carry: Carry, reply: &mut Reply) -> Option<String> {
    let text = match carry {
        Carry::Nothing => return None,
        Carry::Short => short(),
        Carry::Whole => {
            let args = OrientArgs::default();
            match orient_with(config, &args, Some(PROOF_WAIT)) {
                Ok(r) => {
                    let mut t = String::from(
                        "This is the first gp call of the session, so here is what gp can do before its answer.\n\n",
                    );
                    t.push_str(r.json["text"].as_str().unwrap_or_default());
                    // The picture of the game played comes first too.
                    let mut images = r.images;
                    images.append(&mut reply.images);
                    reply.images = images;
                    t
                }
                Err(_) => short(),
            }
        }
    };
    if let Some(o) = reply.json.as_object_mut() {
        o.insert(KEY.to_owned(), json!(text));
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A guide is read from gp itself, whole or one section, and every
    /// section orient gives with a first answer is there.
    #[test]
    fn a_guide_is_read_with_no_checkout() {
        let whole = guide("docs/originals.md").unwrap();
        assert!(whole.starts_with("# "), "{}", &whole[..40]);
        let part = guide("docs/originals.md#tuning-it-by-playing").unwrap();
        assert!(part.starts_with("### Tuning it by playing"), "{part}");
        assert!(
            part.len() < whole.len() / 2 && !part.contains("\n## "),
            "{part}"
        );
        assert_eq!(guide("originals#tuning-it-by-playing").unwrap(), part);
        assert!(
            guide("docs/originals.md#nope")
                .unwrap_err()
                .contains("tuning-it-by-playing")
        );
        assert!(
            guide("docs/nope.md")
                .unwrap_err()
                .contains("docs/originals.md")
        );
        for k in [Kind::MadeHere, Kind::Remake] {
            for g in guides_of(k) {
                assert!(guide(g).is_ok(), "{g}");
            }
        }
        // Every doc a job or a way names is one orient carries.
        for j in JOBS {
            let file = j.read.split('#').next().unwrap();
            assert!(
                GUIDES.iter().any(|(p, _)| *p == file),
                "{file} (the job {:?})",
                j.name
            );
        }
    }

    /// Every tool a job names is one the server lists, and every tool the
    /// server lists is in the instructions (crate::server holds that).
    #[test]
    fn every_job_names_tools_the_server_has() {
        let have: Vec<&str> = crate::tools::list().iter().map(|t| t.name).collect();
        for j in JOBS {
            assert!(!j.tools.is_empty() || !j.commands.is_empty(), "{}", j.name);
            for t in j.tools {
                assert!(
                    have.contains(t),
                    "the job {:?} names {t}, no tool of the server's",
                    j.name
                );
            }
        }
        assert!(have.contains(&"orient"));
    }

    /// Every job's guide is a heading of a doc in the checkout.
    #[test]
    fn every_job_names_a_heading_of_the_docs() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for j in JOBS {
            let (file, slug) = j.read.split_once('#').expect("FILE#slug");
            let text =
                std::fs::read_to_string(repo.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
            let found = text
                .lines()
                .filter(|l| l.starts_with('#'))
                .any(|l| super::slug(l) == slug);
            assert!(
                found,
                "{} has no heading #{slug} (the job {:?})",
                file, j.name
            );
        }
    }

    /// The first call carries all of it, once; a later one nothing, until
    /// `next`, a long gap or enough calls bring the short form.
    #[test]
    fn a_session_is_shown_it_once_and_the_short_form_again() {
        let mut s = Shown::default();
        assert_eq!(s.carry("search", 1_000), Carry::Whole);
        assert_eq!(s.carry("search", 2_000), Carry::Nothing);
        assert_eq!(s.carry("next", 3_000), Carry::Short);
        assert_eq!(s.carry("run_preview", 4_000), Carry::Nothing);
        assert_eq!(s.carry("run_preview", 4_000 + AGAIN_GAP_MS), Carry::Short);
        let mut t = 5_000 + AGAIN_GAP_MS;
        let mut n = 0;
        loop {
            t += 1_000;
            n += 1;
            if s.carry("gp_run", t) == Carry::Short {
                break;
            }
        }
        assert_eq!(n, AGAIN_CALLS);
        // A session that asks for it first isn't given it twice.
        let mut s = Shown::default();
        assert_eq!(s.carry("orient", 1), Carry::Nothing);
        assert_eq!(s.carry("search", 2), Carry::Nothing);
    }

    /// The ways say what the guide says: a game made here is tuned by
    /// playing, the runner takes its rows, and a remake plays the earlier build first.
    #[test]
    fn the_ways_name_the_guide_and_the_runner() {
        assert!(WAY_MADE_HERE.contains("Tuning it by playing"));
        assert!(WAY_MADE_HERE.contains("runner"));
        assert!(way(Kind::MadeHere).contains("works its quest-log rows"));
        assert!(WAY_REMAKE.contains("before you plan or write anything"));
        assert!(way(Kind::Remake).contains("gp game compare"));
        assert!(short().split_whitespace().count() < 140, "{}", short());
    }

    /// What is broken is read from the open issues that say what to use
    /// instead, for the kind of game they are about.
    #[test]
    fn what_is_broken_comes_from_the_open_issues() {
        let home = std::env::temp_dir().join(format!("gp-orient-broken-{}", std::process::id()));
        let dir = home.join("work").join("index");
        std::fs::create_dir_all(&dir).unwrap();
        let issues = json!({"issues": [
            {"number": 1, "title": "A shot hangs", "state": "OPEN",
             "body": "It hangs.\n\nAffects: games made here\nUse instead: gp_run interp run", "comments": []},
            {"number": 2, "title": "Closed one", "state": "CLOSED",
             "body": "Use instead: nothing", "comments": []},
            {"number": 3, "title": "No advice", "state": "OPEN", "body": "It fails.", "comments": []},
            {"number": 4, "title": "A port's", "state": "OPEN", "body": "x",
             "comments": [{"body": "Affects: ports\nUse instead: gp corpus score"}]},
        ]});
        std::fs::write(dir.join("issues.json"), issues.to_string()).unwrap();
        let made = broken(&home, Kind::MadeHere);
        assert_eq!(made.len(), 1, "{made:?}");
        assert_eq!(made[0]["issue"], 1);
        assert_eq!(made[0]["use_instead"], "gp_run interp run");
        let port = broken(&home, Kind::Port);
        assert_eq!(port.len(), 1);
        assert_eq!(port[0]["issue"], 4);
        std::fs::remove_dir_all(&home).unwrap();
    }

    /// Each way names tools the server lists, and says its first thing
    /// first.
    #[test]
    fn every_way_names_tools_the_server_has() {
        let have: Vec<&str> = crate::tools::list().iter().map(|t| t.name).collect();
        for w in WAYS {
            assert!(w.id.starts_with("way:"), "{}", w.id);
            for u in w.uses {
                if let Some(t) = u.strip_prefix("tool:") {
                    assert!(have.contains(&t), "{} names {t}", w.id);
                } else {
                    assert!(u.starts_with("command:"), "{u}");
                }
            }
        }
        assert!(WAYS[1].text.contains("Tuning it by playing"));
        assert!(WAYS[3].text.contains("before you plan or write anything"));
    }

    /// The game at hand is the folder itself or the one folder under it
    /// that holds a model.
    #[test]
    fn the_game_at_hand_is_found_under_the_sessions_folder() {
        let root = std::env::temp_dir().join(format!("gp-orient-at-{}", std::process::id()));
        let game = root.join("old").join("my_game");
        std::fs::create_dir_all(&game).unwrap();
        assert_eq!(game_under(&root), None);
        std::fs::write(game.join(gp_model::MODEL_FILE), "").unwrap();
        assert_eq!(game_under(&root), Some(game.clone()));
        assert_eq!(game_under(&game), Some(game.clone()));
        assert_eq!(kind_of(&game), Kind::MadeHere);
        std::fs::write(game.join("roms.toml"), "").unwrap();
        assert_eq!(kind_of(&game), Kind::Port);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
