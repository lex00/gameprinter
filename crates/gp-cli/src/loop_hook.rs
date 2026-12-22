//! `gp loop hook EVENT`: the hooks of the gp plugin (plugin/, docs/plugin.md)
//! for Claude Code. Each reads the hook's JSON on stdin and prints the
//! hook's answer on stdout, or nothing to let the agent go on.
//!
//! | Event | What it does |
//! |---|---|
//! | `session-start` | Puts the loop's state in the session: gp's and the plugin's versions, why the plugin's MCP server won't start in the session's folder when it won't, whether the runner works the rows, the open yeses, and `gp progress --next` |
//! | `user-prompt-submit` | Gives the agent the two or three pages, commands, tools or skills that gp search finds for the person's words, or nothing (crate::ask_first) |
//! | `pre-tool-use` | Refuses the first try to file an issue on gp's own repo, with what there is already for its title (crate::ask_first) |
//! | `pre-tool-use` | Refuses Edit, Write, MultiEdit and NotebookEdit on a file in a game's folder of a games checkout: a game changes through gp's tools or in a worktree of the games repo, where a commit lands it ([`gp_mcp::server::HOW_A_CHANGE_LANDS`]) |
//! | `stop` | Refuses the first stop while the person's yes to a paid call or a publish hasn't been used, or such a card raised in the last half hour waits for them; no other card holds a stop |
//!
//! A worker the runner started (`GP_STEP`) gets none of these: its tools
//! are scoped by the runner and its step ends with its report.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result};
use clap::ValueEnum;
use serde_json::{Value, json};

use crate::Outcome;

/// How long a card the agent raised holds its stop: it waits with `next`
/// that long at most, then may stop and say the card is up.
const CARD_HOLDS_STOP_MS: u64 = 30 * 60 * 1000;

/// Whether an ask is one of the two kinds that ask first, a paid call or
/// a publish (gp_mcp::policy::Ask::guarded): only those hold a stop.
fn guarded(a: &Value) -> bool {
    let needs = a["needs"].as_str().unwrap_or("");
    [gp_mcp::policy::Ask::Spend, gp_mcp::policy::Ask::Publish]
        .iter()
        .any(|k| k.name() == needs)
}

/// The hook events the plugin's hooks/hooks.json runs this for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum HookEvent {
    SessionStart,
    UserPromptSubmit,
    PreToolUse,
    Stop,
}

impl HookEvent {
    /// Claude Code's name for the event.
    pub fn claude_name(self) -> &'static str {
        match self {
            HookEvent::SessionStart => "SessionStart",
            HookEvent::UserPromptSubmit => "UserPromptSubmit",
            HookEvent::PreToolUse => "PreToolUse",
            HookEvent::Stop => "Stop",
        }
    }
}

/// What a hook decides from, gathered once so the decisions test without a
/// home of the person's.
pub struct Facts {
    /// The step of a worker the runner started (`GP_STEP`).
    pub step: Option<String>,
    /// The games checkout: `$GP_GAMES_DIR`, else the running gp serve's
    /// (its serve.json), else as gp finds one (crate::roms_cmd::games_dir).
    pub games: Option<PathBuf>,
    /// The record of the gp serve running for the home (gp_mcp::asks::served).
    pub serve: Option<Value>,
    /// The asks on the person's page that are no runner worker's, newest
    /// first (gp_mcp::asks).
    pub asks: Vec<Value>,
    pub now_ms: u64,
    /// Why the plugin's MCP server (`gp mcp` in the session's folder)
    /// won't start, when it won't (crate::mcp::wont_start).
    pub mcp_wont_start: Option<String>,
}

impl Facts {
    fn gather(paths: &gp_evidence::Paths, cwd: Option<&Path>, event: HookEvent) -> Facts {
        let home = &paths.home;
        let mcp_wont_start = (event == HookEvent::SessionStart)
            .then(|| {
                cwd.map(Path::to_path_buf)
                    .or_else(|| std::env::current_dir().ok())
            })
            .flatten()
            .and_then(|d| crate::mcp::wont_start(&d, paths));
        let workers: std::collections::BTreeSet<String> = gp_mcp::steps::workers(home)
            .iter()
            .filter_map(|w| w["step"]["id"].as_str().map(str::to_owned))
            .collect();
        let asks = gp_mcp::asks::all(home)
            .into_iter()
            .filter(|a| !a["step"].as_str().is_some_and(|s| workers.contains(s)))
            .collect();
        Facts {
            step: std::env::var(gp_mcp::steps::STEP_ENV)
                .ok()
                .filter(|s| !s.trim().is_empty()),
            games: crate::roms_cmd::games_dir(None),
            serve: gp_mcp::asks::served(home),
            asks,
            now_ms: gp_mcp::asks::now_ms(),
            mcp_wont_start,
        }
    }
}

/// The game folder `file` is in, when it is a game's folder (it holds
/// roms.toml) of a games checkout (its parent is `$GP_GAMES_DIR` or a git
/// work tree's root).
pub fn game_folder_of(file: &Path, games: Option<&Path>) -> Option<PathBuf> {
    let d = file
        .ancestors()
        .skip(1)
        .find(|d| d.join("roms.toml").is_file())?;
    let parent = d.parent()?;
    let checkout = parent.join(".git").exists() || games.is_some_and(|g| same_dir(g, parent));
    checkout.then(|| d.to_path_buf())
}

fn same_dir(a: &Path, b: &Path) -> bool {
    let c = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    c(a) == c(b)
}

/// PreToolUse: a hand edit in a game's folder is refused.
pub fn pre_tool_use(input: &Value, f: &Facts) -> Option<Value> {
    if f.step.is_some() {
        return None;
    }
    let tool = input["tool_name"].as_str()?;
    if !matches!(tool, "Edit" | "Write" | "MultiEdit" | "NotebookEdit") {
        return None;
    }
    let ti = &input["tool_input"];
    let p = ti["file_path"].as_str().or(ti["notebook_path"].as_str())?;
    let mut path = PathBuf::from(p);
    if path.is_relative()
        && let Some(cwd) = input["cwd"].as_str()
    {
        path = Path::new(cwd).join(path);
    }
    let game = game_folder_of(&path, f.games.as_deref())?;
    let name = game
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    Some(json!({
        "hookSpecificOutput": {
            "hookEventName": HookEvent::PreToolUse.claude_name(),
            "permissionDecision": "deny",
            "permissionDecisionReason": format!(
                "{} is in {name}'s folder of the games checkout, which you don't edit by hand: \
                 change the game through gp's tools (model_edit, contract_edit, assets_place) \
                 or in a worktree of the games repo, where a commit lands it. {}",
                path.display(),
                gp_mcp::server::HOW_A_CHANGE_LANDS
            ),
        }
    }))
}

/// Stop: the first stop is refused while the person's yes to a paid call
/// or a publish waits to be used, or such a card the agent just raised
/// waits for them. No other card holds a stop (decision 12 of #170).
pub fn stop(input: &Value, f: &Facts) -> Option<Value> {
    if f.step.is_some() || input["stop_hook_active"].as_bool() == Some(true) {
        return None;
    }
    let what = |a: &Value| {
        let c = a["command"].as_str().unwrap_or("?");
        let says = a["says"].as_str().unwrap_or("");
        let id = a["id"].as_str().unwrap_or("?");
        if says.is_empty() {
            format!("gp {c} (ask {id})")
        } else {
            format!("gp {c} (ask {id}: {says})")
        }
    };
    if let Some(a) = f
        .asks
        .iter()
        .find(|a| guarded(a) && gp_mcp::asks::is_yes(a, f.now_ms))
    {
        return Some(json!({
            "decision": "block",
            "reason": format!(
                "The person said yes on their page to {} and it hasn't run. Call gp_run again with the same command, arguments and ask_id, then stop.",
                what(a)
            ),
        }));
    }
    let fresh = f.asks.iter().find(|a| {
        guarded(a)
            && gp_mcp::asks::is_open(a, f.now_ms)
            && f.now_ms.saturating_sub(a["made_ms"].as_u64().unwrap_or(0)) < CARD_HOLDS_STOP_MS
    });
    fresh.map(|a| {
        json!({
            "decision": "block",
            "reason": format!(
                "A card waits for the person's yes on their page: {}. Wait for it with the next tool (wait_s {}), and run the call again with its ask_id on a yes; or tell the person in one line that the card is up and stop.",
                what(a),
                gp_mcp::next::MAX_WAIT.as_secs()
            ),
        })
    })
}

/// The plugin's version, from the plugin.json beside its hooks
/// (`$CLAUDE_PLUGIN_ROOT/.claude-plugin/plugin.json`).
fn plugin_version(root: &Path) -> Option<String> {
    let t = std::fs::read_to_string(root.join(".claude-plugin").join("plugin.json")).ok()?;
    let v: Value = serde_json::from_str(&t).ok()?;
    v["version"].as_str().map(str::to_owned)
}

/// The line on gp's and the plugin's versions: they come out together, so
/// a difference says which to update.
pub fn versions_line(plugin: Option<&str>) -> String {
    let gp = env!("CARGO_PKG_VERSION");
    match plugin {
        Some(p) if p != gp => format!(
            "Game Printer: gp is {gp} and the gp plugin is {p}; they are released together. Update the one that is older (brew upgrade gp, or /plugin update gp) so everyone porting a ROM has the same tools."
        ),
        Some(_) => format!("Game Printer: gp {gp} with the gp plugin of the same release."),
        None => format!("Game Printer: gp {gp}."),
    }
}

/// The line on the gp tools when the plugin's MCP server won't start: why,
/// what fixes it, and that Claude Code keeps the failure until /mcp
/// reconnects it.
pub fn mcp_line(why: &str) -> String {
    format!(
        "The gp tools (the plugin's MCP server, gp mcp) won't start in this folder: {why}. \
         Tell the person that in one line with the fix it names; once it is fixed, /mcp \
         reconnects the gp server (Claude Code keeps a failed start for a while)."
    )
}

/// The line on gp serve: the one running for the home, from its record,
/// with its port and games checkout, so the session finds it and never
/// starts a second; or that none runs, and where that was read.
pub fn serve_line(home: &Path, serve: Option<&Value>, games: Option<&Path>) -> String {
    let games = games.map_or_else(
        || {
            format!(
                "no games checkout was found (looked in: {})",
                crate::roms_cmd::games_looked(None)
            )
        },
        |g| format!("the games checkout is {}", g.display()),
    );
    match serve {
        Some(v) => format!(
            "gp serve runs for this home at http://127.0.0.1:{}/ (pid {}, recorded in {}); never start a second one. {}.",
            v["port"].as_u64().unwrap_or(0),
            v["pid"].as_u64().unwrap_or(0),
            gp_mcp::asks::serve_file(home).display(),
            sentence_case(&games)
        ),
        None => format!(
            "No gp serve runs for this home ({} records none). {}.",
            gp_mcp::asks::serve_file(home).display(),
            sentence_case(&games)
        ),
    }
}

fn sentence_case(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// SessionStart: the loop's state, as context for the session.
fn session_start(home: &Path, f: &Facts) -> Value {
    let mut lines = vec![versions_line(
        std::env::var_os("CLAUDE_PLUGIN_ROOT")
            .and_then(|r| plugin_version(Path::new(&r)))
            .as_deref(),
    )];
    let mcp = f.mcp_wont_start.as_deref().filter(|_| f.step.is_none());
    if let Some(why) = mcp {
        lines.push(mcp_line(why));
    }
    if let Some(s) = &f.step {
        lines.push(format!(
            "You are a worker of the loop on step {s}: do that step and nothing else, then stop with a report."
        ));
    } else {
        lines.push(serve_line(home, f.serve.as_ref(), f.games.as_deref()));
        let st = gp_mcp::steps::settings(home);
        if st.runner.on && gp_mcp::steps::why_no_runner(home).is_none() {
            lines.push("The loop's runner is on: its workers do the quest log's rows. Your job is the setup: run gp loop health (gp_run) now and after anything changes, fix each PROBLEM it lists, and put what the person reports into the quest log as a row.".into());
        } else {
            lines.push("No runner works the rows: call the next tool now and after each step, tell the person where things stand, and stop and ask before anything in waits_for_yes.".into());
        }
        let yes: Vec<&Value> = f
            .asks
            .iter()
            .filter(|a| guarded(a) && gp_mcp::asks::is_yes(a, f.now_ms))
            .collect();
        for a in yes {
            lines.push(format!(
                "A yes waits to be used: gp {} (ask {}). Run it with gp_run and its ask_id.",
                a["command"].as_str().unwrap_or("?"),
                a["id"].as_str().unwrap_or("?")
            ));
        }
        if let Some(next) = progress_next(home) {
            lines.push(format!("gp progress --next:\n{next}"));
        }
    }
    session_answer(&lines, mcp)
}

/// SessionStart's answer: `lines` as the session's context, and when the
/// MCP server won't start, why, as a message the person sees too.
fn session_answer(lines: &[String], mcp: Option<&str>) -> Value {
    let mut out = json!({
        "hookSpecificOutput": {
            "hookEventName": HookEvent::SessionStart.claude_name(),
            "additionalContext": lines.join("\n"),
        }
    });
    if let Some(why) = mcp {
        out["systemMessage"] = json!(format!("gp: the gp tools won't start here: {why}"));
    }
    out
}

/// `gp progress --next`'s words, its first 40 lines.
fn progress_next(home: &Path) -> Option<String> {
    let me = std::env::current_exe().ok()?;
    let out = Command::new(me)
        .args(["progress", "--next"])
        .env("GP_HOME", home)
        .env("GP_NO_HINTS", "1")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let t = String::from_utf8_lossy(&out.stdout);
    let t: Vec<&str> = t.lines().take(40).collect();
    (out.status.success() && !t.is_empty()).then(|| t.join("\n"))
}

pub(crate) fn run(
    event: HookEvent,
    agent: crate::ask_first::Agent,
    paths: &gp_evidence::Paths,
) -> Result<Outcome> {
    let mut raw = String::new();
    if event != HookEvent::SessionStart || !std::io::IsTerminal::is_terminal(&std::io::stdin()) {
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut raw)
            .context("reading the hook's input")?;
    }
    let input: Value = if raw.trim().is_empty() {
        json!({})
    } else {
        serde_json::from_str(&raw).context("the hook's input isn't JSON")?
    };
    let worker = std::env::var(gp_mcp::steps::STEP_ENV).is_ok_and(|s| !s.trim().is_empty());
    let sources = || crate::index_cmd::Sources::here(&paths.home, None);
    let facts = || Facts::gather(paths, input["cwd"].as_str().map(Path::new), event);
    let answer = match event {
        HookEvent::SessionStart => {
            // The prompts of the session search the index as it is.
            if !worker {
                let _ = crate::index_cmd::ensure(&sources());
            }
            Some(session_start(&paths.home, &facts()))
        }
        HookEvent::UserPromptSubmit if worker => None,
        HookEvent::UserPromptSubmit => {
            crate::ask_first::on_prompt(&input, &sources(), agent).or_else(|| agent.pass())
        }
        HookEvent::PreToolUse => match crate::ask_first::filing(&input).filter(|_| !worker) {
            Some(title) => crate::ask_first::on_filing(
                &title,
                &input,
                &sources(),
                agent,
                &crate::index_cmd::fetch_issues,
            ),
            None => pre_tool_use(&input, &facts()),
        }
        .or_else(|| agent.pass()),
        HookEvent::Stop => stop(&input, &facts()),
    };
    // The hook's answer is the whole of stdout, as Claude Code reads it.
    let text = answer.as_ref().map_or_else(String::new, Value::to_string);
    Ok(Outcome::ok(answer.unwrap_or(Value::Null), text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(asks: Vec<Value>) -> Facts {
        Facts {
            step: None,
            games: None,
            serve: None,
            asks,
            now_ms: 10 * CARD_HOLDS_STOP_MS,
            mcp_wont_start: None,
        }
    }

    #[test]
    fn session_start_says_why_the_gp_tools_wont_start() {
        let why = crate::mcp::NO_REPO;
        let v = session_answer(&[mcp_line(why)], Some(why));
        let ctx = v["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap();
        assert!(ctx.contains("won't start") && ctx.contains("/mcp"), "{ctx}");
        assert!(ctx.contains("install a released gp"), "{ctx}");
        assert!(v["systemMessage"].as_str().unwrap().contains(why));
        assert!(
            session_answer(&["x".into()], None)
                .get("systemMessage")
                .is_none()
        );
        // A runner worker's server is the runner's: no line about it.
        let t = tempfile::tempdir().unwrap();
        let w = Facts {
            step: Some("s0123456789ab".into()),
            mcp_wont_start: Some(why.into()),
            ..facts(vec![])
        };
        let v = session_start(t.path(), &w);
        assert!(v.get("systemMessage").is_none());
        assert!(
            !v["hookSpecificOutput"]["additionalContext"]
                .as_str()
                .unwrap()
                .contains("won't start")
        );
    }

    fn edit(path: &Path) -> Value {
        json!({"tool_name": "Edit", "tool_input": {"file_path": path.display().to_string()}})
    }

    #[test]
    fn an_edit_in_a_games_checkouts_game_folder_is_refused() {
        let t = tempfile::tempdir().unwrap();
        let games = t.path().join("games");
        let game = games.join("rooftop");
        std::fs::create_dir_all(games.join(".git")).unwrap();
        std::fs::create_dir_all(game.join("model")).unwrap();
        std::fs::write(game.join("roms.toml"), "").unwrap();
        let f = facts(vec![]);
        let v = pre_tool_use(&edit(&game.join("model/model.toml")), &f).unwrap();
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");
        let why = v["hookSpecificOutput"]["permissionDecisionReason"]
            .as_str()
            .unwrap();
        // It sends the agent to gp's tools or a worktree and a commit, in
        // the words every agent-facing place uses; no gate, no card.
        assert!(
            why.contains("model_edit") && why.contains("worktree"),
            "{why}"
        );
        assert!(why.contains(gp_mcp::server::HOW_A_CHANGE_LANDS), "{why}");
        assert!(!why.contains("gate") && !why.contains("card"), "{why}");
        // A relative path is read from the session's folder.
        let rel = json!({"tool_name": "Write", "cwd": games.display().to_string(),
            "tool_input": {"file_path": "rooftop/notes.md"}});
        assert!(pre_tool_use(&rel, &f).is_some());
        // Outside the game's folder, another tool, or a worker: let through.
        assert!(pre_tool_use(&edit(&games.join("README.md")), &f).is_none());
        let read = json!({"tool_name": "Read", "tool_input": {"file_path": game.join("roms.toml").display().to_string()}});
        assert!(pre_tool_use(&read, &f).is_none());
        let w = Facts {
            step: Some("s0123456789ab".into()),
            ..facts(vec![])
        };
        assert!(pre_tool_use(&edit(&game.join("model/model.toml")), &w).is_none());
        // A copy of a game outside any checkout is the person's to edit.
        let copy = t.path().join("copies").join("rooftop");
        std::fs::create_dir_all(&copy).unwrap();
        std::fs::write(copy.join("roms.toml"), "").unwrap();
        assert!(pre_tool_use(&edit(&copy.join("model.toml")), &f).is_none());
        // Unless it is $GP_GAMES_DIR's.
        let g = Facts {
            games: Some(t.path().join("copies")),
            ..facts(vec![])
        };
        assert!(pre_tool_use(&edit(&copy.join("model.toml")), &g).is_some());
    }

    #[test]
    fn stop_waits_for_a_fresh_card_and_an_unused_yes_once() {
        let now = 10 * CARD_HOLDS_STOP_MS;
        let open = |made: u64| json!({"id": "a1", "command": "theme generate", "needs": "spends", "state": "open", "made_ms": made});
        let stop_in = json!({"stop_hook_active": false});
        // A card made a minute ago holds the stop, and the wait it names
        // is next's longest.
        let v = stop(&stop_in, &facts(vec![open(now - 60_000)])).unwrap();
        assert_eq!(v["decision"], "block");
        let why = v["reason"].as_str().unwrap();
        assert!(why.contains("next tool"), "{why}");
        assert!(
            why.contains(&format!("wait_s {}", gp_mcp::next::MAX_WAIT.as_secs())),
            "{why}"
        );
        // An hour-old card doesn't: the agent said it is up and may stop.
        assert!(stop(&stop_in, &facts(vec![open(now - 2 * CARD_HOLDS_STOP_MS)])).is_none());
        // Only a paid call's and a publish's card holds it: any other
        // card, fresh or answered, lets the agent stop.
        for needs in ["replaces", "land", "records a decision"] {
            let other = json!({"id": "a3", "command": "corpus import", "needs": needs, "state": "open", "made_ms": now - 60_000});
            assert!(stop(&stop_in, &facts(vec![other])).is_none(), "{needs}");
            let other_yes = json!({"id": "a4", "command": "corpus import", "needs": needs, "state": "yes", "made_ms": 1, "answered_ms": now - 1000});
            assert!(stop(&stop_in, &facts(vec![other_yes])).is_none(), "{needs}");
        }
        // A yes not used holds it, however old the card.
        let yes = json!({"id": "a2", "command": "registry publish", "needs": "publishes", "state": "yes", "made_ms": 1, "answered_ms": now - 1000});
        let v = stop(&stop_in, &facts(vec![yes.clone()])).unwrap();
        assert!(v["reason"].as_str().unwrap().contains("ask_id"));
        // The second stop in a row goes, and a worker's always does.
        assert!(
            stop(
                &json!({"stop_hook_active": true}),
                &facts(vec![yes.clone()])
            )
            .is_none()
        );
        let w = Facts {
            step: Some("s0123456789ab".into()),
            ..facts(vec![yes])
        };
        assert!(stop(&stop_in, &w).is_none());
        assert!(stop(&stop_in, &facts(vec![])).is_none());
    }

    /// #174: the plugin's hook and `next` quote how a change lands word
    /// for word, as the instructions, port.md, porter.md and the skills do
    /// (gp_mcp::server's test holds those), and the plugin's own docs say
    /// no other way.
    #[test]
    fn the_hook_and_next_quote_how_a_change_lands() {
        let t = tempfile::tempdir().unwrap();
        let game = t.path().join("games").join("rooftop");
        std::fs::create_dir_all(t.path().join("games/.git")).unwrap();
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("roms.toml"), "").unwrap();
        let v = pre_tool_use(&edit(&game.join("model.toml")), &facts(vec![])).unwrap();
        let why = v["hookSpecificOutput"]["permissionDecisionReason"]
            .as_str()
            .unwrap();
        assert!(why.contains(gp_mcp::server::HOW_A_CHANGE_LANDS), "{why}");
        assert!(crate::next::tool_fix_cli().contains(gp_mcp::server::HOW_A_CHANGE_LANDS));
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for f in ["docs/plugin.md", "plugin/hooks/hooks.json"] {
            let text = std::fs::read_to_string(repo.join(f)).unwrap();
            for gone in [
                "through the gate",
                "through a gate",
                "gp model gate",
                "a card just raised",
            ] {
                assert!(!text.contains(gone), "{f} says {gone:?}");
            }
        }
    }

    /// #175: the session starts knowing the gp serve that runs for the
    /// home, on whatever port its record says, and its games checkout, so
    /// it never starts a second; with none it says so and where it read.
    #[test]
    fn session_start_names_the_running_serve_and_its_games() {
        let t = tempfile::tempdir().unwrap();
        let games = t.path().join("games");
        let rec = json!({"pid": 4242, "port": 7796, "games": games.display().to_string()});
        let line = serve_line(t.path(), Some(&rec), Some(&games));
        assert!(line.contains("http://127.0.0.1:7796/"), "{line}");
        assert!(line.contains("never start a second"), "{line}");
        assert!(line.contains(&games.display().to_string()), "{line}");
        assert!(line.contains("serve.json"), "{line}");
        let none = serve_line(t.path(), None, Some(&games));
        assert!(none.starts_with("No gp serve runs"), "{none}");
        assert!(!none.contains("never start"), "{none}");
        // The record gp serve writes is the one read, with its games.
        gp_mcp::asks::mark_served(t.path(), 7796, Some(&games)).unwrap();
        let v = gp_mcp::asks::served(t.path()).unwrap();
        assert_eq!(v["port"], 7796);
        assert_eq!(gp_mcp::asks::served_games(t.path()), Some(games));
    }

    #[test]
    fn the_versions_line_says_which_to_update() {
        let gp = env!("CARGO_PKG_VERSION");
        assert!(versions_line(Some(gp)).contains("same release"));
        assert!(versions_line(Some("0.0.0")).contains("Update the one that is older"));
    }

    /// The plugin in the repo: released with gp (the same version), its
    /// hooks the events this command answers, its skills the repo's.
    #[test]
    fn the_plugin_is_released_with_gp_and_runs_these_hooks() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let plugin = repo.join("plugin");
        assert_eq!(
            plugin_version(&plugin).as_deref(),
            Some(env!("CARGO_PKG_VERSION")),
            "plugin/.claude-plugin/plugin.json's version is gp-cli's: bump them together"
        );
        let market: Value = serde_json::from_str(
            &std::fs::read_to_string(repo.join(".claude-plugin/marketplace.json")).unwrap(),
        )
        .unwrap();
        let entry = &market["plugins"][0];
        assert_eq!(entry["name"], "gp");
        assert_eq!(entry["source"], "./plugin");
        assert_eq!(entry["version"], env!("CARGO_PKG_VERSION"));
        let hooks: Value = serde_json::from_str(
            &std::fs::read_to_string(plugin.join("hooks/hooks.json")).unwrap(),
        )
        .unwrap();
        for e in HookEvent::value_variants() {
            let name = e.to_possible_value().unwrap().get_name().to_owned();
            let cmd = hooks["hooks"][e.claude_name()][0]["hooks"][0]["command"]
                .as_str()
                .unwrap_or_else(|| panic!("hooks.json runs nothing on {}", e.claude_name()));
            assert!(
                cmd.ends_with(&format!("loop hook {name}")),
                "{}: {cmd}",
                e.claude_name()
            );
        }
        let skills = repo.join(".claude/skills");
        for s in std::fs::read_dir(&skills).unwrap().flatten() {
            assert!(
                plugin
                    .join("skills")
                    .join(s.file_name())
                    .join("SKILL.md")
                    .is_file(),
                "the plugin has every skill of .claude/skills: {:?}",
                s.file_name()
            );
        }
        for f in ["agents/porter.md", "commands/port.md", "bin/gp"] {
            assert!(plugin.join(f).is_file(), "plugin/{f}");
        }
        // Its MCP server is gp's, named gp, started through bin/gp.
        let manifest: Value = serde_json::from_str(
            &std::fs::read_to_string(plugin.join(".claude-plugin/plugin.json")).unwrap(),
        )
        .unwrap();
        let mcp = &manifest["mcpServers"]["gp"];
        assert_eq!(mcp["args"][0], "${CLAUDE_PLUGIN_ROOT}/bin/gp");
        assert_eq!(mcp["args"][1], "mcp");
        assert!(repo.join("AGENTS.md").is_file());
    }

    /// Every place a porting agent reads first says what a port is, so a
    /// fresh session starts porting the person's own ROM instead of taking
    /// it for recreating someone else's game.
    #[test]
    fn every_agent_entry_says_what_a_port_is() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let says = [
            "the way an emulator does",
            "checked against clips of that ROM",
            "No ROM bytes, art lifted from the ROM or built game go in any repo",
            "plays only for someone who has the ROM",
            "not recreating someone else's game",
        ];
        let files = [
            "plugin/commands/port.md",
            "plugin/agents/porter.md",
            "AGENTS.md",
        ];
        let mut texts = vec![(
            "gp mcp's instructions",
            gp_mcp::server::INSTRUCTIONS.to_owned(),
        )];
        for f in files {
            texts.push((f, std::fs::read_to_string(repo.join(f)).unwrap()));
        }
        for (name, text) in &texts {
            let text = text.to_lowercase();
            for s in says {
                let said = text.contains(&s.to_lowercase());
                assert!(said, "{name} doesn't say {s:?}");
            }
        }
    }

    /// The plugin's install lines a page gives: each `/plugin marketplace
    /// add X` and `/plugin install X`, as the line it is.
    fn plugin_install_lines(text: &str) -> std::collections::BTreeSet<String> {
        let mut out = std::collections::BTreeSet::new();
        for verb in ["/plugin marketplace add ", "/plugin install "] {
            for (at, _) in text.match_indices(verb) {
                let rest = &text[at + verb.len()..];
                let arg: String = rest
                    .chars()
                    .take_while(|c| !c.is_whitespace() && *c != '`' && *c != ')')
                    .collect();
                let arg = arg.trim_end_matches(['.', ',', ';']);
                out.insert(format!("{verb}{arg}"));
            }
        }
        out
    }

    #[test]
    fn the_site_and_docs_give_the_same_plugin_install_lines() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let market: Value = serde_json::from_str(
            &std::fs::read_to_string(repo.join(".claude-plugin/marketplace.json")).unwrap(),
        )
        .unwrap();
        let plugin = market["plugins"][0]["name"].as_str().unwrap();
        let place = market["name"].as_str().unwrap();
        let mut want = std::collections::BTreeSet::new();
        want.insert("/plugin marketplace add lex00/gameprinter".to_owned());
        want.insert(format!("/plugin install {plugin}@{place}"));
        let pages = [
            "docs/plugin.md",
            "site/src/content/docs/install.md",
            "AGENTS.md",
        ];
        for page in pages {
            let text = std::fs::read_to_string(repo.join(page)).unwrap();
            assert_eq!(
                plugin_install_lines(&text),
                want,
                "{page} gives the plugin's install lines docs/plugin.md and marketplace.json give"
            );
        }
        // The site's first steps name the plugin and /gp:port.
        let install = std::fs::read_to_string(repo.join(pages[1])).unwrap();
        let start = install
            .find("## Start here")
            .expect("install.md has Start here");
        let by_hand = install.find("## Connect your AI agent").unwrap();
        assert!(
            start < by_hand,
            "Start here comes before connecting an agent by hand"
        );
        let rest = &install[start + 3..];
        let first = &rest[..rest.find("\n## ").unwrap_or(rest.len())];
        for word in [
            "brew install lex00/tap/gp",
            "/gp:port",
            "gp serve",
            "AGENTS.md",
        ] {
            assert!(first.contains(word), "install.md's Start here names {word}");
        }
        assert!(repo.join("plugin/commands/port.md").is_file());
    }
}
