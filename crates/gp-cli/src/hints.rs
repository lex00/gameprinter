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

use std::path::Path;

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

/// A ladder whose steps read a ROM or hold clips of one (improving a game
/// ends at `gp clip check`): they say nothing true of a game with no ROM.
fn of_a_port(h: &Hint) -> bool {
    matches!(
        h.ladder.kind,
        "port" | "port measure" | "rom theme" | "element" | "improve"
    )
}

/// A game of the person's own that a command line is about, and the option
/// of `gp progress --next` that names it.
#[derive(Debug, PartialEq, Eq)]
pub struct Own {
    pub name: String,
    pub by: &'static str,
}

/// [`hint`], for a command about `own`, a game of the person's own with no
/// ROM: the rows of a port's ladders are left out, and a command with no
/// other row says where the game's own steps are (GitHub issue 327: `gp
/// model check` on an original said "step 4 of 13, Finding the player").
pub fn hint_for(cmd: &str, own: Option<&Own>) -> Option<String> {
    let mut rows = HINTS
        .iter()
        .filter(|r| r.cmd == cmd && (own.is_none() || !of_a_port(r)));
    let Some(first) = rows.next() else {
        let Own { name, by } = own?;
        HINTS.iter().find(|r| r.cmd == cmd)?;
        return Some(format!(
            "hint: {name} is a game of your own, with no ROM. Next: gp progress --next {by} {name} says its next step."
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

/// The person's own game the command `cmd` with the arguments `args` is
/// about, if any: the one `gp game new --empty` makes; an argument that is a
/// copy's name or its folder under `$GP_HOME/work/mcp`, or a game with no
/// ROM of the games checkout `games`, by its name or its folder; and for
/// `gp progress`, which names none, the one it answers for.
fn own_game(cmd: &str, args: &[String], home: &Path, games: Option<&Path>) -> Option<Own> {
    let own = |name: String, by| Some(Own { name, by });
    let named = args.iter().filter(|a| !a.starts_with('-'));
    if cmd == "game new" {
        return args
            .iter()
            .any(|a| a == "--empty")
            .then(|| named.clone().nth(2).cloned())
            .flatten()
            .and_then(|n| own(n, "--copy"));
    }
    let root = crate::journeys::copies_root(home).canonicalize().ok();
    let checkout = games.and_then(|g| g.canonicalize().ok());
    // The name of the game folder `a` in `root`, given by name or path.
    let in_root = |root: &Path, a: &str| {
        let dir = root.join(a).canonicalize().ok()?;
        (dir.parent() == Some(root))
            .then(|| dir.file_name().map(|n| n.to_string_lossy().into_owned()))?
    };
    for a in named {
        if let Some(r) = &root
            && let Some(n) = in_root(r, a).filter(|n| gp_model::parts::exists(&r.join(n)))
        {
            return own(n, "--copy");
        }
        if let Some(g) = &checkout {
            let here = std::path::absolute(a).unwrap_or_default();
            let n = in_root(g, a).or_else(|| in_root(g, &here.to_string_lossy()));
            if let Some(n) = n.filter(|n| crate::steps::no_rom(Some(g), n)) {
                return own(n, "--template");
            }
        }
    }
    (cmd == "progress" && !args.iter().any(|a| a == "--template" || a == "--copy"))
        .then(|| crate::journeys::only_new(home, games))
        .flatten()
        .and_then(|c| own(c.name, "--copy"))
}

/// Prints a command's hint on stderr, unless GP_NO_HINTS is set.
pub fn print(cmd: &str) {
    if std::env::var("GP_NO_HINTS").is_ok_and(|v| !v.is_empty() && v != "0") {
        return;
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let own = gp_evidence::Paths::from_env().ok().and_then(|p| {
        let games = crate::roms_cmd::games_dir(None);
        own_game(cmd, &args, &p.home, games.as_deref())
    });
    // `gp progress` for a copy says that copy's next step itself.
    if cmd == "progress" && (own.is_some() || args.iter().any(|a| a.starts_with("--copy"))) {
        return;
    }
    if let Some(h) = hint_for(cmd, own.as_ref()) {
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
        let hop = Own {
            name: "my_hop".into(),
            by: "--copy",
        };
        let own = hint_for("model check", Some(&hop)).unwrap();
        assert!(!own.contains("of 13"), "{own}");
        assert!(own.contains("level design"), "{own}");
        // One with rows of a port alone says where the game's own steps are.
        let only = HINTS
            .iter()
            .find(|r| of_a_port(r) && HINTS.iter().filter(|o| o.cmd == r.cmd).all(of_a_port))
            .unwrap();
        let said = hint_for(only.cmd, Some(&hop)).unwrap();
        assert!(said.contains("--copy my_hop"), "{said}");
        // A command with a row of the new game's own ladder keeps it.
        let share = hint_for("game share", Some(&hop)).unwrap();
        assert!(share.contains(gp_mcp::ladders::NEW.name), "{share}");
        // A command no ladder uses stays quiet.
        assert!(hint_for("no such command", Some(&hop)).is_none());
        // Making one is the new game's own first step, and a check of one
        // ends at no clip (GitHub issue 400).
        let new = hint_for("game new", Some(&hop)).unwrap();
        assert!(!new.contains("of 13"), "{new}");
        assert!(new.contains(gp_mcp::ladders::NEW.name), "{new}");
        let check = hint_for("validate", Some(&hop)).unwrap();
        assert!(!check.contains("clip"), "{check}");
    }

    #[test]
    fn the_game_a_command_is_about_is_told_by_what_it_has() {
        let t = tempfile::tempdir().unwrap();
        let (home, games) = (t.path().join("home"), t.path().join("games"));
        let put = |p: std::path::PathBuf| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        };
        put(home.join("work/mcp/my_hop/model.toml"));
        std::fs::create_dir_all(&games).unwrap();
        let of = |cmd: &str, line: &str| {
            let args: Vec<String> = line.split(' ').map(str::to_owned).collect();
            own_game(cmd, &args, &home, Some(&games)).map(|o| format!("{} {}", o.by, o.name))
        };
        let hop = Some("--copy my_hop".to_owned());
        assert_eq!(of("validate", "validate my_hop"), hop);
        assert_eq!(of("game new", "game new my_hop --empty"), hop);
        assert_eq!(of("game new", "game new my_hop --rom x.nes"), None);
        // The only game answers where none is named.
        assert_eq!(of("progress", "progress --next"), hop);
        // One in the games checkout, made here or from a ROM.
        put(games.join("reef/model.toml"));
        put(games.join("rooftop/model.toml"));
        put(games.join("rooftop/roms.toml"));
        let reef = Some("--template reef".to_owned());
        assert_eq!(of("validate", "validate reef"), reef);
        let by_path = format!("validate {}", games.join("reef").display());
        assert_eq!(of("validate", &by_path), reef);
        assert_eq!(of("validate", "validate rooftop"), None);
        assert_eq!(of("progress", "progress --next"), None);
    }
}
