//! gp_run's rules (gp_mcp::policy) for a gp an agent runs from its own
//! shell (agent-shell-runs-gp-run-policy). gp_run decides each call by the
//! policy table: a dry run before a write, the person's yes on a landing or
//! a spend, an open step while the home's loop.toml has steps_required on.
//! An agent with a shell could run the same command beside it, with --yes
//! and no dry run, and no one was asked. Now gp itself makes the same
//! decision when an agent runs it (`GP_CALLER`, `AI_AGENT` or `CLAUDECODE`
//! set, and no gp above it): a read runs, and anything gp_run would hold,
//! ask or refuse is refused with the way through gp_run. A `--yes` from an
//! agent counts for nothing: only the person's YES on the card gp_run
//! raises does.
//!
//! A gp a gp started (gp_run's own commands, a gate's checks, gp serve's
//! children) was decided where it was started, a test's home (in the temp
//! folder) is a test's, and a gp `just check` or `just check-web` started
//! (gp_mcp::steps::in_check) is the recipe's own line, and so is one a
//! GitHub Actions job started (gp_mcp::steps::in_actions_job: a
//! self-hosted runner's job inherits an agent's variables), so none is
//! checked here. A write given the flag that makes it write nothing (`--check`,
//! `--dry-run`: gp_mcp::policy::READS_WITH) is decided as a read
//! (read-only-flags-are-decided-as-reads).

use std::collections::BTreeSet;

use clap::{ArgAction, ArgMatches, Command, parser::ValueSource};
use gp_mcp::policy::{self, Decision};

/// The variable that says an agent is running gp: `GP_CALLER`, which gp mcp
/// sets on every gp it runs, or `AI_AGENT` or `CLAUDECODE`, which agents'
/// shells set. Empty or `0` doesn't count.
pub(crate) fn agent_caller(
    var: &dyn Fn(&str) -> Option<std::ffi::OsString>,
) -> Option<&'static str> {
    ["GP_CALLER", "AI_AGENT", "CLAUDECODE"]
        .into_iter()
        .find(|k| var(k).is_some_and(|v| !v.is_empty() && v != "0"))
}

/// The commands that are gp's own front ends, not a call gp_run decides:
/// the MCP server itself and its setup, the person's page, the worker's
/// shell tools (`worker confined` is for the shell only) and help.
fn front_end(name: &str) -> bool {
    matches!(
        name.split(' ').next().unwrap_or(""),
        "" | "mcp" | "serve" | "worker" | "help"
    )
}

/// What the call gives, by the names gp_run uses (a flag's long name, a
/// positional's id with dashes): the flags and arguments given on the
/// command line, and every value they pass.
pub(crate) fn call_of(cmd: &Command, m: &ArgMatches) -> (BTreeSet<String>, Vec<(String, String)>) {
    let (mut cmd, mut m) = (cmd, m);
    while let Some((n, sub)) = m.subcommand() {
        match cmd.find_subcommand(n) {
            Some(c) => (cmd, m) = (c, sub),
            None => break,
        }
    }
    let mut given = BTreeSet::new();
    let mut values = Vec::new();
    for arg in cmd.get_arguments() {
        let id = arg.get_id().as_str();
        if m.value_source(id) != Some(ValueSource::CommandLine) {
            continue;
        }
        let name = match arg.get_long() {
            Some(l) => l.to_owned(),
            None => id.replace('_', "-"),
        };
        match arg.get_action() {
            ArgAction::SetTrue => {
                if m.get_flag(id) {
                    given.insert(name);
                }
            }
            ArgAction::SetFalse => {}
            ArgAction::Count => {
                if m.get_count(id) > 0 {
                    given.insert(name);
                }
            }
            _ => {
                for v in m.get_raw(id).into_iter().flatten() {
                    values.push((name.clone(), v.to_string_lossy().into_owned()));
                }
                given.insert(name);
            }
        }
    }
    (given, values)
}

/// gp_run's decision on the call: the command's row (or one guessed from
/// its words when the table has none) and what the call gives.
pub(crate) fn decision(cmd: &Command, m: &ArgMatches, name: &str) -> Decision {
    let (given, values) = call_of(cmd, m);
    let row = policy::row(name)
        .copied()
        .unwrap_or_else(|| policy::row_or_guess(name, ""));
    policy::decide(&row, &|n| given.contains(n), &values)
}

/// Why an agent's shell may not run the call gp_run decided as
/// `decision`, in the words the agent reads; None when it runs. With
/// `steps_required`, a write runs only as a step the loop gave, which a
/// shell can't cite.
pub(crate) fn refusal(name: &str, decision: &Decision, steps_required: bool) -> Option<String> {
    let through = "Run it with the gp_run tool (gp's MCP server; gp mcp setup connects it), which decides it by the same rules";
    match decision {
        Decision::Run { writes: false } => None,
        Decision::Run { writes: true } if !steps_required => None,
        Decision::Run { writes: true } => Some(format!(
            "gp {name} writes, and this home's loop.toml has steps_required on: a write runs only as a step the loop gave, which a shell can't cite. {through}, citing the step's id (next and gp loop steps list the open ones)."
        )),
        Decision::RunHeld => Some(format!(
            "gp {name} writes the person's games, copies or home, and from an agent only gp_run runs it: it holds a change to a file already in their games checkout for their yes (gp_run's net), which a shell has no way to. {through}; give its dry-run flag first where it has one."
        )),
        Decision::NeedsYes(ask) => Some(format!(
            "gp {name} needs the person's yes: {}. An agent's --yes, or any flag of its own, isn't their yes; only their YES on the card gp_run raises is. {through}: its refusal raises the card and gives its ask_id. Its dry-run flag, where it has one, runs here at once.",
            ask.before()
        )),
        Decision::Refused(why) => Some(format!("gp {name} isn't run by an agent: {why}")),
    }
}

/// The refusal for this process's call, when an agent runs it from its own
/// shell; None when it may go on. A call on a bench's own home
/// (`gp_mcp::steps::BENCH_HOME`) isn't checked: it is a stage tool the
/// bench runs, and it inherits the agent's variables
/// (bench-scratch-fails-on-refused-tools).
pub(crate) fn check(cmd: &Command, m: &ArgMatches, name: &str) -> Option<String> {
    if front_end(name)
        || agent_caller(&|k| std::env::var_os(k)).is_none()
        || gp_mcp::steps::in_bench_home()
    {
        return None;
    }
    let d = decision(cmd, m, name);
    if d == (Decision::Run { writes: false }) {
        return None;
    }
    // Only now the costlier checks: the process table and the home.
    if gp_mcp::steps::test_home()
        || gp_mcp::steps::inside()
        || gp_mcp::steps::in_check()
        || gp_mcp::steps::in_actions_job()
    {
        return None;
    }
    let steps_required = gp_evidence::Paths::from_env()
        .is_ok_and(|p| gp_mcp::steps::settings(&p.home).steps_required);
    let why = refusal(name, &d, steps_required)?;
    Some(format!(
        "{why} (an agent's shell: {} is set)",
        agent_caller(&|k| std::env::var_os(k)).unwrap_or("?")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(argv: &[&str]) -> (Command, ArgMatches) {
        let cmd = <crate::Cli as clap::CommandFactory>::command();
        let m = cmd
            .clone()
            .try_get_matches_from(argv)
            .unwrap_or_else(|e| panic!("{argv:?}: {e}"));
        (cmd, m)
    }

    fn decided(argv: &[&str]) -> (String, Decision) {
        let (cmd, m) = parsed(argv);
        let name = crate::runrec::command_name(&m);
        let d = decision(&cmd, &m, &name);
        (name, d)
    }

    /// The decision gp_run makes on a call is the one gp makes on the same
    /// call from an agent's shell, and everything but a read is refused
    /// there with the way through gp_run.
    #[test]
    fn an_agents_shell_gets_gp_runs_decision() {
        // A landing: refused without its dry run, whatever the agent adds.
        let (name, d) = decided(&["gp", "tool", "gate", "--patch", "p.diff", "-m", "m"]);
        assert_eq!(name, "tool gate");
        assert!(matches!(d, Decision::NeedsYes(_)), "{d:?}");
        let why = refusal(&name, &d, false).unwrap();
        assert!(why.contains("gp_run") && why.contains("ask_id"), "{why}");
        let (_, d) = decided(&[
            "gp",
            "tool",
            "gate",
            "--patch",
            "p.diff",
            "-m",
            "m",
            "--dry-run",
        ]);
        assert_eq!(d, Decision::Run { writes: false });
        assert_eq!(refusal("tool gate", &d, true), None);
        // A spend with the agent's own --yes is still the person's to say.
        let (name, d) = decided(&[
            "gp", "theme", "generate", "rooftop", "--style", "chalk", "--yes",
        ]);
        assert!(matches!(d, Decision::NeedsYes(_)), "{name}: {d:?}");
        assert!(
            refusal(&name, &d, false)
                .unwrap()
                .contains("An agent's --yes")
        );
        // A read runs; a write to the person's games goes through gp_run's
        // net; one gp_run refuses is refused here too.
        let (name, d) = decided(&["gp", "mechanic", "show", "rooftop", "jump"]);
        assert_eq!(refusal(&name, &d, true), None, "{name}");
        let (name, d) = decided(&["gp", "mechanic", "busy", "rooftop", "jump", "words"]);
        assert_eq!(d, Decision::RunHeld, "{name}");
        assert!(refusal(&name, &d, false).unwrap().contains("gp_run's net"));
        let (name, d) = decided(&["gp", "loop", "set", "--runner", "on"]);
        assert!(matches!(d, Decision::Refused(_)), "{name}: {d:?}");
        assert!(
            refusal(&name, &d, false)
                .unwrap()
                .starts_with("gp loop set isn't run by an agent")
        );
        // A write gp_run runs unheld still needs a step with steps_required.
        let w = Decision::Run { writes: true };
        assert_eq!(refusal("corpus import", &w, false), None);
        assert!(
            refusal("corpus import", &w, true)
                .unwrap()
                .contains("steps_required")
        );
    }

    /// A call whose flag makes it write nothing runs from an agent's shell
    /// as a read; the same command without it is still the write it is
    /// (read-only-flags-are-decided-as-reads).
    #[test]
    fn read_only_flags_are_decided_as_reads() {
        let read = Decision::Run { writes: false };
        for argv in [
            &["gp", "model", "fmt", "--check", "templates/rooftop"][..],
            &["gp", "self", "docs", "--check", "CLI.md"],
            &["gp", "self", "schemas", "--check", "schema"],
            &["gp", "theme", "fit", "rooftop", "-o", "out", "--dry-run"],
        ] {
            let (name, d) = decided(argv);
            assert_eq!(d, read, "{argv:?}");
            assert_eq!(refusal(&name, &d, true), None, "{argv:?}");
            let (c, m) = parsed(argv);
            let (given, _) = call_of(&c, &m);
            let row = gp_mcp::policy::row(&name).unwrap();
            assert!(
                gp_mcp::policy::reads(row, &|n| given.contains(n)),
                "{argv:?}"
            );
        }
        for argv in [
            &["gp", "model", "fmt", "templates/rooftop"][..],
            &["gp", "self", "docs", "CLI.md"],
        ] {
            let (name, d) = decided(argv);
            assert_eq!(d, Decision::RunHeld, "{argv:?}");
            assert!(refusal(&name, &d, false).is_some(), "{argv:?}");
        }
    }

    /// GitHub issue 116, landing 2: gp progress with its subject (a
    /// theme's ladder, or a game's) is a read, with --next too, so an
    /// agent's shell runs it; the command without one is the write it
    /// was, and a subject is refused beside each of the writing flags.
    #[test]
    fn progress_with_a_subject_is_a_read() {
        for argv in [
            &["gp", "progress", "mosshop/hilltop"][..],
            &["gp", "progress", "mosshop/hilltop", "--next"],
            &["gp", "progress", "mosshop"],
            &["gp", "progress", "mosshop", "--next"],
        ] {
            let (name, d) = decided(argv);
            assert_eq!(name, "progress");
            assert_eq!(d, Decision::Run { writes: false }, "{argv:?}");
            assert_eq!(refusal(&name, &d, true), None, "{argv:?}");
        }
        for argv in [
            &["gp", "progress", "--template", "mosshop"][..],
            &["gp", "progress", "--next"],
            &[
                "gp",
                "progress",
                "--template",
                "mosshop",
                "--run",
                "mosshop",
                "--measure",
            ],
        ] {
            let (_, d) = decided(argv);
            assert_ne!(d, Decision::Run { writes: false }, "{argv:?}");
        }
        let cmd = <crate::Cli as clap::CommandFactory>::command();
        for flags in [
            &["--measure"][..],
            &["--write-ignore", "m.toml"],
            &["--propose-mapping", "p.toml"],
            &["--template", "mosshop"],
            &["--next", "--copy", "clay"],
        ] {
            let argv = [&["gp", "progress", "mosshop/hilltop"][..], flags].concat();
            assert!(cmd.clone().try_get_matches_from(&argv).is_err(), "{argv:?}");
        }
    }

    /// Each flag that makes a write a read is one its command has, and its
    /// help says the call writes nothing.
    #[test]
    fn each_read_only_flag_says_it_writes_nothing() {
        let tree = crate::cli_tree::tree(&<crate::Cli as clap::CommandFactory>::command());
        let commands = tree["commands"].as_array().unwrap();
        for (path, flags) in gp_mcp::policy::READS_WITH {
            let c = commands
                .iter()
                .find(|c| c["path"] == *path)
                .unwrap_or_else(|| panic!("gp {path} is no command"));
            for f in *flags {
                let arg = c["args"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|a| a["name"] == *f)
                    .unwrap_or_else(|| panic!("gp {path} has no --{f}"));
                // A switch, or the argument a form of the command is
                // given by (gp progress SUBJECT), which clap refuses
                // beside the command's writing flags.
                assert!(
                    arg["kind"] == "switch" || !arg["position"].is_null(),
                    "gp {path} --{f}"
                );
                let help = arg["help"].as_str().unwrap_or("").to_lowercase();
                assert!(
                    [
                        "write nothing",
                        "writes nothing",
                        "remove nothing",
                        "removes nothing"
                    ]
                    .iter()
                    .any(|w| help.contains(w)),
                    "gp {path} --{f}'s help must say it writes nothing: {help:?}"
                );
            }
        }
    }

    #[test]
    fn an_agent_is_known_by_its_variables() {
        let env = |set: &'static [(&'static str, &'static str)]| {
            move |k: &str| {
                set.iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, v)| std::ffi::OsString::from(v))
            }
        };
        assert_eq!(agent_caller(&env(&[])), None);
        assert_eq!(
            agent_caller(&env(&[("CLAUDECODE", "1")])),
            Some("CLAUDECODE")
        );
        assert_eq!(agent_caller(&env(&[("AI_AGENT", "0")])), None);
        assert_eq!(
            agent_caller(&env(&[("GP_CALLER", "mcp")])),
            Some("GP_CALLER")
        );
        // gp's own front ends aren't calls gp_run decides.
        for n in ["mcp", "mcp setup", "serve", "worker confined", "help", ""] {
            assert!(front_end(n), "{n}");
        }
        assert!(!front_end("loop train") && !front_end("tool gate"));
    }
}
