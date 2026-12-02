//! `gp tool release [LABEL]`: a release of gp on the person's yes, from a
//! card on their page (release-ask-has-no-card). `just release` is the
//! person's to run (scripts/release/person-only.sh); in an agent's shell
//! it goes on only with GP_RELEASE_ASK naming an ask for a release the
//! person said yes to. This command is that ask: gp_run refuses it for want
//! of the person's yes and puts it on the page as a card, and on their YES
//! the loop's runner (or gp_run, called again with the ask's id) runs it
//! with the ask's id in [`gp_mcp::asks::ASK_ENV`]. It then runs `just
//! release LABEL` in the gameprinter checkout it is run in, with
//! GP_RELEASE_ASK set to that id, so person-only.sh finds the yes. `just
//! release` runs `gp tool preflight LABEL` (crate::tool_preflight) before
//! it dispatches anything, and stops when that refuses.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context as _, Result, bail};
use clap::Args;
use serde_json::json;

use crate::Outcome;
use crate::gate::git;

#[derive(Args)]
pub struct ToolReleaseArgs {
    /// auto (the next patch from the commits since the last release) or a
    /// version such as 0.2.0, as `just release` takes it.
    #[arg(default_value = "auto")]
    pub label: String,
    /// Say what it would run and on which ask, and run nothing.
    #[arg(long)]
    pub dry_run: bool,
}

/// A label `just release` takes: auto, or a version's letters, digits,
/// dots and dashes, not starting with a dash.
pub(crate) fn label_ok(l: &str) -> bool {
    !l.is_empty()
        && l.len() <= 32
        && !l.starts_with('-')
        && l.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
}

/// `just release LABEL` in `top`, with GP_RELEASE_ASK set to `ask` when
/// there is one.
pub(crate) fn release_command(top: &Path, label: &str, ask: Option<&str>) -> Command {
    let mut c = Command::new("just");
    c.arg("release")
        .arg(label)
        .current_dir(top)
        .stdin(Stdio::null());
    if let Some(id) = ask {
        c.env("GP_RELEASE_ASK", id);
    }
    c
}

/// The ask this run is the person's yes to, from the runner or gp_run.
fn ask_given() -> Option<String> {
    std::env::var(gp_mcp::asks::ASK_ENV)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

pub(crate) fn run(a: &ToolReleaseArgs) -> Result<Outcome> {
    if !label_ok(&a.label) {
        bail!(
            "{:?} isn't a release's label: auto, or a version such as 0.2.0",
            a.label
        );
    }
    let cwd = std::env::current_dir()?;
    let top = PathBuf::from(
        git(&cwd, &["rev-parse", "--show-toplevel"])
            .context("gp tool release runs in the gameprinter checkout")?,
    );
    if !top.join("scripts/release/person-only.sh").is_file() || !top.join("justfile").is_file() {
        bail!(
            "{} isn't the gameprinter checkout (no justfile and scripts/release/person-only.sh): gp tool release runs there",
            top.display()
        );
    }
    let ask = ask_given();
    let words = format!("just release {}", a.label);
    let on = ask.as_deref().map_or_else(
        || "with no ask named".to_owned(),
        |id| format!("on ask {id}"),
    );
    if a.dry_run {
        return Ok(Outcome::ok(
            json!({"would_run": words, "in": top, "ask": ask}),
            format!("would run {words} in {} {on}", top.display()),
        ));
    }
    let out = release_command(&top, &a.label, ask.as_deref())
        .output()
        .context("running just (the release is `just release`)")?;
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stderr),
        String::from_utf8_lossy(&out.stdout)
    );
    let all: Vec<&str> = said.lines().filter(|l| !l.trim().is_empty()).collect();
    let lines: Vec<String> = all[all.len().saturating_sub(12)..]
        .iter()
        .map(|l| (*l).to_owned())
        .collect();
    let ok = out.status.success();
    let head = if ok {
        format!("ran {words} {on}")
    } else {
        format!("{words} failed {on}")
    };
    Ok(Outcome {
        json: json!({"ran": words, "in": top, "ask": ask, "ok": ok, "lines": lines}),
        text: std::iter::once(head)
            .chain(lines)
            .collect::<Vec<_>>()
            .join("\n"),
        exit: if ok { 0 } else { 1 },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The release runs `just release LABEL` with the ask the person said
    /// yes to as GP_RELEASE_ASK, and a label that could be a flag is refused
    /// (release-ask-has-no-card).
    #[test]
    fn a_release_runs_just_release_with_its_ask() {
        let c = release_command(Path::new("/repo"), "0.2.0", Some("123-abc"));
        assert_eq!(c.get_program(), "just");
        let args: Vec<_> = c.get_args().collect();
        assert_eq!(args, ["release", "0.2.0"]);
        let ask = c
            .get_envs()
            .find(|(k, _)| *k == "GP_RELEASE_ASK")
            .and_then(|(_, v)| v);
        assert_eq!(ask.and_then(|v| v.to_str()), Some("123-abc"));
        let none = release_command(Path::new("/repo"), "auto", None);
        assert!(none.get_envs().all(|(k, _)| k != "GP_RELEASE_ASK"));
        for l in ["auto", "0.2.0", "1.0.0-rc.1"] {
            assert!(label_ok(l), "{l}");
        }
        for l in ["", "--yes", "a b", "0.2.0;x"] {
            assert!(!label_ok(l), "{l}");
        }
    }
}
