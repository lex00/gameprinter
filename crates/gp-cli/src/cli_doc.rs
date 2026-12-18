//! `gp self docs`: CLI.md, generated from gp's own commands, so the list
//! can't drift. It lists the public commands, those a ladder, an MCP tool,
//! the page or a person's setup reaches (crate::cli_reach, issue 204); a
//! command with no row in that list fails `just check` until it has one.

use std::fs;
use std::path::Path;

use anyhow::{Context as _, Result, bail};
use serde_json::json;

use crate::Outcome;

/// Walks the commands under `cmd`, calling `f` with each one's words, the
/// command, and whether it is a leaf (has no subcommands). The walk
/// CLI.md and `gp self commands` share.
pub(crate) fn walk<'a>(
    cmd: &'a clap::Command,
    words: &str,
    f: &mut impl FnMut(&str, &'a clap::Command, bool),
) {
    let mut subs = cmd
        .get_subcommands()
        .filter(|c| c.get_name() != "help")
        .peekable();
    let leaf = subs.peek().is_none();
    f(words, cmd, leaf);
    for c in subs {
        let w = if words.is_empty() {
            c.get_name().to_owned()
        } else {
            format!("{words} {}", c.get_name())
        };
        walk(c, &w, f);
    }
}

fn render() -> Result<String> {
    render_of(crate::steps::root())
}

/// CLI.md as gp's commands give it: each shown command's words and first
/// help line. An `Err` names a command with no row in crate::cli_reach.
fn render_of(cli: &clap::Command) -> Result<String> {
    let mut shown = Vec::new();
    let mut hidden = 0;
    let mut unreached = Vec::new();
    walk(cli, "", &mut |w, c, leaf| {
        if w.is_empty() {
            return;
        }
        if crate::cli_tree::runnable(c, leaf) && crate::cli_reach::of(w).is_empty() {
            unreached.push(w.to_owned());
        }
        if !leaf {
            return;
        }
        if c.is_hide_set() {
            hidden += 1;
            return;
        }
        let about = c.get_about().map(|a| a.to_string()).unwrap_or_default();
        let first = about.lines().next().unwrap_or("").trim().to_owned();
        shown.push((w.to_owned(), first));
    });
    if !unreached.is_empty() {
        bail!(
            "commands with no row in crates/gp-cli/src/cli_reach.rs REACH (say what reaches each): {}",
            unreached.join(", ")
        );
    }
    shown.sort();
    let mut table = String::from("| Command | What it does |\n|---|---|\n");
    for (name, about) in &shown {
        table.push_str(&format!(
            "| `gp {name}` | {} |\n",
            about.replace('|', "\\|")
        ));
    }
    Ok(format!(
        "# The gp commands\n\n\
         Generated from gp's own commands by `gp self docs`; `just check` fails if it differs. Edit the commands, not this file.\n\n\
         These are the public commands: a step of a ladder, an MCP tool, the page or a person's setup reaches each one (crates/gp-cli/src/cli_reach.rs says which). \
         gp has {hidden} more that only gp itself, the repo's scripts, the tests or a guide run. They still run, and `gp self commands` lists them too, each marked hidden.\n\n\
         {table}"
    ))
}

pub(crate) fn run(file: &Path, check: bool) -> Result<Outcome> {
    let want = render()?;
    if check {
        let have = fs::read_to_string(file).with_context(|| file.display().to_string())?;
        if have != want {
            return Ok(Outcome {
                json: json!({"ok": false, "file": file}),
                text: format!(
                    "{} differs from gp's commands; run `gp self docs {}` and commit it",
                    file.display(),
                    file.display()
                ),
                exit: 1,
            });
        }
        return Ok(Outcome::ok(
            json!({"ok": true, "file": file}),
            format!("{} matches gp's commands", file.display()),
        ));
    }
    fs::write(file, &want).with_context(|| file.display().to_string())?;
    Ok(Outcome::ok(
        json!({"file": file}),
        format!("wrote {}", file.display()),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every command is placed, and CLI.md is what gp generates. A new
    /// command with no row of what reaches it fails here before `just
    /// check` does.
    #[test]
    fn the_command_list_is_placed_and_current() {
        let doc = render().expect("every command placed");
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../CLI.md");
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            doc,
            "CLI.md is out of date: run `gp self docs`"
        );
    }

    #[test]
    fn a_command_no_row_reaches_is_named() {
        let bad = crate::steps::root()
            .clone()
            .subcommand(clap::Command::new("brand-new"));
        let err = render_of(&bad).unwrap_err().to_string();
        assert!(err.contains("brand-new"), "{err}");
    }

    #[test]
    fn a_hidden_command_is_left_out() {
        let doc = render().unwrap();
        assert!(
            doc.contains("| `gp corpus score` |"),
            "a public command is listed"
        );
        assert!(!doc.contains("| `gp store gc` |"), "a hidden one isn't");
    }
}
