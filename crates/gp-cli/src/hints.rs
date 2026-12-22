//! The hint a command prints first, on stderr: which ladder it belongs
//! to, which rung, the skill or MCP tool that drives it, and what usually
//! comes next, so an agent running one command knows where it is. stdout
//! and `--json` are left as they are. `GP_NO_HINTS=1` turns it off.
//!
//! The ladders and each command's place on one are gp_mcp::ladders
//! (`ALL` and `HINTS`), the one file that holds the order of work;
//! this module only words a hint. A command no ladder uses has no row and
//! prints nothing. The tests check every row's command against the clap
//! tree and every MCP tool against gp-mcp's list, so a renamed command or
//! tool fails them.

use gp_mcp::ladders::{HINTS, Hint};

/// A rung, or a range of them, in words.
fn step_words(h: &Hint) -> String {
    let l = h.ladder;
    let n = l.rungs.len();
    if h.at.is_empty() {
        format!("any step of {n}")
    } else if !h.to.is_empty() {
        format!("steps {} to {} of {n}", l.place(h.at), l.place(h.to))
    } else {
        format!("step {} of {n}, {}", l.place(h.at), l.rung(h.at).name)
    }
}

/// Who drives a row's step: its skill, MCP tools and page.
fn drivers(h: &Hint) -> String {
    let mut parts = Vec::new();
    if let Some(s) = h.ladder.skill {
        parts.push(format!("skill {s}"));
    }
    let tools: Vec<&str> = h.ladder.mcp.iter().chain(h.mcp).copied().collect();
    if !tools.is_empty() {
        parts.push(format!("MCP {}", tools.join(", ")));
    }
    if let Some(d) = h.ladder.doc {
        parts.push(d.to_owned());
    }
    parts.join("; ")
}

fn next_words(h: &Hint) -> String {
    if !h.next.is_empty() {
        return h.next.to_owned();
    }
    let last = if h.to.is_empty() { h.at } else { h.to };
    if last.is_empty() {
        return "the workflow's last step is done".to_owned();
    }
    let at = h.ladder.place(last);
    match h.ladder.rungs.get(at) {
        Some(r) => format!("step {}, {}", at + 1, r.name),
        None => "the workflow's last step is done".to_owned(),
    }
}

/// The hint for a command path (`theme sheet`), one or two lines, or
/// None for a command no ladder uses.
#[cfg(test)]
pub fn hint(cmd: &str) -> Option<String> {
    hint_for(cmd, None)
}

/// A ladder of porting a ROM: its steps say nothing true of a game with no
/// ROM.
fn of_a_port(h: &Hint) -> bool {
    matches!(h.ladder.kind, "port" | "port measure" | "rom theme")
}

/// [`hint`], for a command whose arguments name `own`, a game of the
/// person's own with no ROM (a copy under `$GP_HOME/work/mcp`): the rows of
/// a port's ladders are left out, and a command with no other row says
/// where the game's own steps are (GitHub issue 327: `gp model check` on
/// an original said "step 4 of 13, Finding the player").
pub fn hint_for(cmd: &str, own: Option<&str>) -> Option<String> {
    let mut rows = HINTS
        .iter()
        .filter(|r| r.cmd == cmd && (own.is_none() || !of_a_port(r)));
    let Some(first) = rows.next() else {
        let name = own?;
        HINTS.iter().find(|r| r.cmd == cmd)?;
        return Some(format!(
            "hint: {name} is a game of your own, with no ROM. Next: gp progress --next --copy {name} says its next step."
        ));
    };
    let mut out = format!(
        "hint: gp {cmd} belongs to {}, {} ({}). Next: {}.",
        first.ladder.name,
        step_words(first),
        drivers(first),
        next_words(first)
    );
    let also: Vec<String> = rows
        .map(|r| {
            let l = r.ladder;
            let at = if r.at.is_empty() {
                "any step".to_owned()
            } else if !r.to.is_empty() {
                format!("steps {} to {}", l.place(r.at), l.place(r.to))
            } else {
                format!("step {}", l.place(r.at))
            };
            format!("{} {at}", l.name)
        })
        .collect();
    if !also.is_empty() {
        out.push_str(&format!("\nhint: also {}.", also.join("; ")));
    }
    Some(out)
}

/// The person's own game the command line names, if any: an argument that
/// is a copy's name or its folder under `$GP_HOME/work/mcp`.
fn own_game() -> Option<String> {
    let root = gp_evidence::Paths::from_env()
        .ok()?
        .home
        .join("work")
        .join("mcp")
        .canonicalize()
        .ok()?;
    std::env::args().skip(1).find_map(|a| {
        if a.starts_with('-') {
            return None;
        }
        let dir = root.join(&a).canonicalize().ok()?;
        (dir.parent() == Some(root.as_path()) && dir.join("model.toml").is_file())
            .then(|| dir.file_name().map(|n| n.to_string_lossy().into_owned()))?
    })
}

/// Prints a command's hint on stderr, unless GP_NO_HINTS is set.
pub fn print(cmd: &str) {
    if std::env::var("GP_NO_HINTS").is_ok_and(|v| !v.is_empty() && v != "0") {
        return;
    }
    if let Some(h) = hint_for(cmd, own_game().as_deref()) {
        eprintln!("{h}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gp_mcp::ladders::ALL;
    use std::collections::BTreeSet;

    fn paths(c: &clap::Command, prefix: &str, out: &mut BTreeSet<String>) {
        for s in c.get_subcommands() {
            let p = if prefix.is_empty() {
                s.get_name().to_owned()
            } else {
                format!("{prefix} {}", s.get_name())
            };
            paths(s, &p, out);
            out.insert(p);
        }
    }

    #[test]
    fn every_command_in_the_table_is_in_the_clap_tree() {
        let mut all = BTreeSet::new();
        paths(crate::steps::root(), "", &mut all);
        let missing: Vec<&str> = HINTS
            .iter()
            .map(|r| r.cmd)
            .filter(|c| !all.contains(*c))
            .collect();
        assert!(
            missing.is_empty(),
            "hints name commands gp lacks: {missing:?}"
        );
    }

    #[test]
    fn every_mcp_tool_cited_is_served() {
        let served: BTreeSet<&str> = gp_mcp::tools::list().iter().map(|t| t.name).collect();
        let cited = ALL
            .iter()
            .flat_map(|l| l.mcp.iter())
            .chain(HINTS.iter().flat_map(|r| r.mcp.iter()));
        let missing: Vec<&&str> = cited.filter(|t| !served.contains(**t)).collect();
        assert!(
            missing.is_empty(),
            "the ladders cite MCP tools gp mcp lacks: {missing:?}"
        );
    }

    #[test]
    fn every_skill_cited_is_in_the_repo() {
        let skills = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.claude/skills");
        for l in ALL {
            if let Some(s) = l.skill {
                assert!(skills.join(s).join("SKILL.md").is_file(), "no skill {s}");
            }
        }
    }

    #[test]
    fn rungs_are_the_ladders_and_rows_are_once_per_rung() {
        let mut seen = BTreeSet::new();
        for r in HINTS {
            for k in [r.at, r.to].into_iter().filter(|k| !k.is_empty()) {
                assert!(r.ladder.at(k).is_some(), "{}: no rung {k}", r.cmd);
            }
            if !r.to.is_empty() {
                assert!(r.ladder.place(r.to) > r.ladder.place(r.at), "{}", r.cmd);
            }
            assert!(
                seen.insert((r.cmd, r.ladder.kind, r.at)),
                "{} twice at {} of {}",
                r.cmd,
                r.at,
                r.ladder.kind
            );
        }
    }

    #[test]
    fn hints_are_short_plain_ascii() {
        for r in HINTS {
            let h = hint(r.cmd).unwrap();
            assert!(h.lines().count() <= 2, "{h}");
            assert!(h.is_ascii(), "{h}");
        }
        assert!(hint("noop").is_none());
        let look = gp_mcp::ladders::ROM_THEME.rung("look").name;
        assert_eq!(
            hint("theme sheet").unwrap(),
            format!(
                "hint: gp theme sheet belongs to the theme procedure, step 2 of 12, {look} (skill theme-generation; MCP next). Next: paid art after the person's yes, then gp theme fit."
            )
        );
    }

    #[test]
    fn a_game_with_no_rom_gets_no_step_of_a_port() {
        let port = hint("model check").unwrap();
        assert!(port.contains("of 13"), "{port}");
        let own = hint_for("model check", Some("my_hop")).unwrap();
        assert!(!own.contains("of 13"), "{own}");
        assert!(own.contains("level design"), "{own}");
        // One with rows of a port alone says where the game's own steps are.
        let only = HINTS
            .iter()
            .find(|r| of_a_port(r) && HINTS.iter().filter(|o| o.cmd == r.cmd).all(of_a_port))
            .unwrap();
        let said = hint_for(only.cmd, Some("my_hop")).unwrap();
        assert!(said.contains("--copy my_hop"), "{said}");
        // A command with a row of the new game's own ladder keeps it.
        let share = hint_for("game share", Some("my_hop")).unwrap();
        assert!(share.contains(gp_mcp::ladders::NEW.name), "{share}");
        // A command no ladder uses stays quiet.
        assert!(hint_for("no such command", Some("my_hop")).is_none());
    }
}
