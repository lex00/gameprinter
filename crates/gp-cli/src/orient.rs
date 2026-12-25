//! `gp orient`: what gp can do and how to work on the game at hand, with
//! the game played (GitHub issue 381; gp_mcp::orient is the tool). And the
//! same, without the play, on stderr ahead of the first gp command an
//! agent's session runs from a shell: a session that works past the MCP
//! server is still shown it once.

use std::path::{Path, PathBuf};

use anyhow::Result;
use clap::Args;
use gp_evidence::Paths;
use gp_mcp::orient::{self, OrientArgs as ToolArgs};

use crate::Outcome;

#[derive(Args, Clone)]
pub struct OrientArgs {
    /// The game at hand: a copy's name (a folder under $GP_HOME/work/mcp)
    /// or a folder that holds a model.toml. Left out, the game in the
    /// current folder, else none.
    pub game: Option<String>,
    /// For a remake: the earlier build, a copy's name or a folder. Both are
    /// played.
    #[arg(long)]
    pub earlier: Option<String>,
    /// Leave the play out: the jobs and the way of working only.
    #[arg(long)]
    pub no_play: bool,
    /// Print a guide instead: a doc orient names, whole or one section
    /// (`docs/originals.md#tuning-it-by-playing`). gp carries them, so no
    /// checkout is needed.
    #[arg(long, value_name = "NAME")]
    pub guide: Option<String>,
}

fn config(paths: &Paths) -> gp_mcp::Config {
    let cwd = std::env::current_dir().unwrap_or_default();
    gp_mcp::Config {
        gp: std::env::current_exe().unwrap_or_else(|_| "gp".into()),
        repo: crate::mcp::repo_for(None, &cwd).unwrap_or(cwd),
        work: paths.home.join("work").join("mcp"),
        home: paths.home.clone(),
        rom: None,
        assets: None,
        games: crate::roms_cmd::games_dir(None),
        worker_games: None,
    }
}

/// `game` as the tool's `copy` or `dir`: a folder when it is one.
fn copy_or_dir(game: Option<&str>) -> (Option<String>, Option<String>) {
    match game {
        Some(g) if Path::new(g).is_dir() => {
            let d = std::path::absolute(g).unwrap_or_else(|_| PathBuf::from(g));
            (None, Some(d.to_string_lossy().into_owned()))
        }
        Some(g) => (Some(g.to_owned()), None),
        None => (None, None),
    }
}

pub fn orient_cmd(a: &OrientArgs, paths: &Paths) -> Result<Outcome> {
    let (copy, dir) = copy_or_dir(a.game.as_deref());
    let args = ToolArgs {
        copy,
        dir,
        earlier: a.earlier.clone(),
        play: a.no_play.then_some(false),
        guide: a.guide.clone(),
    };
    let r = orient::orient_with(&config(paths), &args, None).map_err(anyhow::Error::msg)?;
    let text = r.json["text"].as_str().unwrap_or_default().to_owned();
    Ok(Outcome::ok(r.json, text))
}

/// The variables an agent's shell carries that name its session.
const SESSION_ENVS: &[&str] = &[
    "CLAUDE_CODE_SESSION_ID",
    "CODEX_SESSION_ID",
    "GEMINI_SESSION_ID",
];

/// The session a shell's gp command runs in, when it can be told: an
/// agent's session id, as a file name.
fn session() -> Option<String> {
    let id = SESSION_ENVS
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))?;
    let safe: String = id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(80)
        .collect();
    (!safe.is_empty()).then_some(safe)
}

/// Where a session is noted as shown what gp can do.
fn shown_file(home: &Path, session: &str) -> PathBuf {
    home.join("work").join("oriented").join(session)
}

/// What the first gp command of an agent's session prints ahead of its
/// own output, or None: not for orient itself, the MCP server, a worker,
/// a gp that a gp started, a test's home, or with GP_NO_HINTS.
pub fn first_use_text(name: &str, home: &Path, session: Option<&str>) -> Option<String> {
    let first = name.split(' ').next().unwrap_or("");
    if matches!(
        first,
        "" | "orient" | "mcp" | "worker" | "help" | "self" | "loop"
    ) {
        return None;
    }
    let f = shown_file(home, session?);
    if f.exists() {
        return None;
    }
    std::fs::create_dir_all(f.parent()?).ok()?;
    std::fs::write(&f, name).ok()?;
    let kind = std::env::current_dir()
        .ok()
        .and_then(|d| orient::game_under(&d))
        .map_or(orient::Kind::None, |d| orient::kind_of(&d));
    Some(format!(
        "gp: this is the first gp command of this session from a shell, so here is what gp can do.\n{}\nThe way of working ({}): {}\ngp orient [GAME] gives this with the game played. Run it before you plan or write anything.",
        orient::jobs_text(),
        kind.name(),
        orient::way(kind)
    ))
}

/// Prints [`first_use_text`] on stderr for the command `name`.
pub fn first_use(name: &str) {
    if std::env::var("GP_NO_HINTS").is_ok_and(|v| !v.is_empty() && v != "0")
        || std::env::var_os(gp_mcp::CALLER_ENV).is_some()
        || std::env::var_os(gp_mcp::steps::CHECK_ENV).is_some()
        || gp_mcp::steps::test_home()
    {
        return;
    }
    let Ok(p) = Paths::from_env() else { return };
    if let Some(t) = first_use_text(name, &p.home, session().as_deref()) {
        eprintln!("{t}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GitHub issue 381: the first gp command an agent's session runs from
    /// a shell is shown what gp can do, once, and a shell with no session
    /// to tell is shown nothing.
    #[test]
    fn a_sessions_first_shell_command_is_shown_what_gp_can_do_once() {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        assert_eq!(first_use_text("template build", h, None), None);
        assert_eq!(first_use_text("orient", h, Some("s1")), None);
        assert_eq!(first_use_text("mcp", h, Some("s1")), None);
        let t = first_use_text("template build", h, Some("s1")).unwrap();
        for w in [
            "Play a game on scripted input",
            "run_preview",
            "gp orient",
            "before you plan",
        ] {
            assert!(t.contains(w), "{w}: {t}");
        }
        assert_eq!(first_use_text("game build", h, Some("s1")), None);
        assert!(first_use_text("game build", h, Some("s2")).is_some());
    }

    /// Every command a job names is a command of gp's tree.
    #[test]
    fn every_job_names_commands_gp_has() {
        let tree = crate::cli_tree::tree(crate::steps::root());
        let have: Vec<&str> = tree["commands"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|c| c["path"].as_str())
            .collect();
        for j in orient::JOBS {
            for c in j.commands {
                assert!(
                    have.contains(c),
                    "the job {:?} names gp {c}, no command",
                    j.name
                );
            }
        }
        for w in orient::WAYS {
            for u in w.uses {
                if let Some(c) = u.strip_prefix("command:") {
                    assert!(have.contains(&c), "{} names gp {c}, no command", w.id);
                }
            }
        }
        assert!(have.contains(&"orient"));
    }
}
