//! `gp loop`: the loop's steps as the engine emits them (crate::steps,
//! docs/loop.md). `gp loop steps` lists the open steps of every game and
//! copy in the home, each with its id, who does it, what it touches and
//! the commands it runs. It reads files only, as `next` does. `gp loop
//! set` changes the home's loop settings (`$GP_HOME/loop.toml`,
//! gp_mcp::steps): whether gp_run needs a step for a write, and gp serve's
//! runner. `gp loop wrong` marks an open step wrong, which halts the loop,
//! and `gp loop resume` clears the halt once a landed change names the
//! objection (crate::wrong). Only the person runs these three: gp_run
//! refuses them.

use anyhow::Result;
use clap::Subcommand;
use serde_json::{Value, json};

use crate::Outcome;

// Parsed once a run: gp loop set's many flags make it far the largest.
#[allow(clippy::large_enum_variant)]
#[derive(Subcommand)]
pub enum LoopCmd {
    /// The open steps of every game and copy in the home (docs/loop.md):
    /// each with its id (a hash of its command and the facts it was
    /// decided from), who does it, what it says, what it touches and the gp
    /// commands it runs. No two open steps touch the same thing. gp_run's
    /// `step` cites one of these ids. Reads files only.
    Steps,
    /// Is the loop set up to run on its own? The checks the agent watching
    /// the loop runs instead of doing the work: a gp serve answering for
    /// the home on the published build, the runner on with a worker
    /// command, no halt, the yes cards taken and none failing, no row
    /// marked working with no worker on it, the games checkout clean
    /// (local changes block every landing), free disk on the home's and
    /// the checkout's volume over a floor (50 GB unless gp loop set
    /// --disk-floor says; under it, the five largest build folders gp
    /// knows with their sizes: the checkout's target, each agent
    /// worktree's under .claude/worktrees, the loop's trees' and workers'
    /// builds and the retired landing home's, a size read for at most 5 s a folder and
    /// said to be not measured past that), the workers' trees and
    /// branches left, how the last day's workers ended, the open rows with no
    /// target, whether the installed agent takes the flags the runner gives a
    /// worker, the workers' usage today and over 7 days (API-price
    /// estimates) split into game rows and gp's rows, how many rows are
    /// about gp and how many about the games, and, when nothing runs, what the loop waits on. Each problem says how to fix it. Then each game's
    /// scoreboard (GAME/scoreboard.toml's lines: the game state,
    /// background and sprites matched, and how each moved), as gp serve
    /// last measured it. Exits 1 on a problem. Reads only.
    Health,
    /// Clear the build folders the loop left: each ended worker's cargo
    /// target ($GP_HOME/work/target/loop-STEP, or under $GP_TARGET_DIR)
    /// and the folders of $GP_HOME/work/regenerate no run touched in six
    /// hours, and of those still in use (the retired landing home's too) the score
    /// cache files older than a day, and the worktrees
    /// ($GP_HOME/work/loop/trees/STEP) of workers that ended over six
    /// hours ago, each with its loop/STEP branch, unless a card open,
    /// holding a yes or running names its step, or a quest-log row names
    /// a file in it; and print what each freed.
    /// The *.patch files at a tree's top are copied to
    /// $GP_HOME/work/loop/tree-patches/STEP first. A live worker's build
    /// and worktree are kept. The branch (loop/STEP) of a worktree that
    /// went another way is deleted too, unless a card of its step still
    /// waits. In the gameprinter checkout's own target, unless a build
    /// runs there, the object files later builds replaced go too, with the
    /// compiled copies no build of the last day used and incremental data
    /// older than a day.
    /// gp serve's runner removes a worker's build itself when its step
    /// ends; this is for what is left (gp loop health says PROBLEM under
    /// its floor of free disk). The target folders of agents' worktrees
    /// are gp loop trees clean's.
    Clean {
        /// Also clear the build folders left in the retired landing home
        /// ($GP_GATE_HOME else ~/.gameprinter/gate): tool/target,
        /// tool/target-clippy, tool/target-tests and the builds in its
        /// trees (tool/tree/target, tool/tree-tool-lock/target). Nothing
        /// builds there now: a change lands as a commit.
        #[arg(long)]
        retired: bool,
        /// List what would be cleared, with sizes, and remove nothing.
        #[arg(long)]
        dry_run: bool,
        /// Also remove the build folders nothing has used in this many days
        /// (GitHub issue 191): the old release checkout's target
        /// ($GP_HOME/work/release-main/target), the deleted train's folder
        /// ($GP_HOME/work/loop/train), the retired landing home's builds, and the target
        /// folder of each agent worktree under the checkout's
        /// .claude/worktrees that nothing uses (gp loop trees clean's
        /// checks), the tree itself kept.
        #[arg(long, default_value_t = crate::build_folders::UNUSED_DAYS)]
        days: u64,
    },
    /// The worktrees' build folders (docs/loop.md, "Build folders and the
    /// disk").
    Trees {
        #[command(subcommand)]
        cmd: TreesCmd,
    },
    /// What the loop's workers cost and did over the last days: runs,
    /// landings (by workers and by hand), the cost of a worker's landing,
    /// the cost of the runs that landed nothing, the cache hit rate,
    /// refused tool calls and turns a run, and the median time a card
    /// waited for the person against the median time a worker worked, in
    /// all and for each day. Read from the runs ledger gp serve's runner
    /// writes as each worker's try ends ($GP_HOME/work/loop/runs.jsonl,
    /// from each log's result line), the old landing logs and the
    /// cards. It records each whole day's numbers in the metrics store
    /// (loop.workers.NAME), so a change to the brief, the tools or the
    /// model can be compared before and after. Reads only, but for those
    /// metrics.
    Stats {
        /// How many days back from now.
        #[arg(long, default_value_t = 7)]
        days: u64,
    },
    /// Score the workers by running one again on a finished row
    /// (docs/worker-evals.md). --pick N makes the replay set: N archived
    /// rows with a landed commit, spread across tool, page and model
    /// fixes, each with the commit before its landing as its base. ROW
    /// (GAME/ROW, or a row's name) runs its trials: a worker with today's
    /// brief and tools in a fresh worktree of the base, in a scratch home
    /// of its own, then the play check (a game's row) or just check (a
    /// tools row) on what it made. Nothing lands,
    /// and the trial's worktree and branch are removed. --report prints
    /// each label's pass rate, the share of tasks that pass every trial,
    /// and the mean turns, cost and refusals. With no row it lists the
    /// set. It starts paid workers: only the person runs it.
    Replay {
        /// The task: GAME/ROW, or the row's name when one task has it.
        row: Option<String>,
        /// Make the replay set from the archives: this many tasks.
        #[arg(long, value_name = "N", conflicts_with_all = ["row", "all", "report"])]
        pick: Option<usize>,
        /// Run every task of the set.
        #[arg(long, conflicts_with = "row")]
        all: bool,
        /// How many times each task is run.
        #[arg(long, default_value_t = 2)]
        trials: u32,
        /// The name the results are filed under ("before", "three tools"):
        /// run the set under one label on each side of a change.
        #[arg(long, default_value = "unnamed")]
        label: String,
        /// Print every label's score and run nothing.
        #[arg(long, conflicts_with_all = ["row", "all"])]
        report: bool,
        /// The worker's command (default: $GP_CLIP_AGENT, else claude).
        #[arg(long)]
        agent: Option<String>,
    },
    /// Set aside the games checkout's local changes under GAME/ (the files
    /// gp loop health names under its problem), so a landing there can go
    /// on: they go into a git stash of the checkout named for the game and
    /// the day, files git doesn't track too, and `git stash apply` brings
    /// them back. Nothing is removed. Through gp_run it needs the person's
    /// yes (its card lists the files), and runs in the person's checkout,
    /// never a worker's worktree.
    SetAside {
        /// The game's folder in the games checkout ("rooftop").
        game: String,
        /// List the files it would set aside, and change nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Change the home's loop settings ($GP_HOME/loop.toml) and print them.
    /// With no flag, print them. Only the person runs this: gp_run refuses
    /// it, so an agent can't turn the loop's rules off.
    Set {
        /// on: gp_run runs a call that writes, spends or publishes only
        /// citing an open step that runs its command (off by default).
        #[arg(long, value_parser = ["on", "off"])]
        steps_required: Option<String>,
        /// on: gp serve's runner starts a worker on each open step of the
        /// agent's, up to --max-workers (off by default; each worker is an
        /// agent, which costs).
        #[arg(long, value_parser = ["on", "off"])]
        runner: Option<String>,
        /// The most workers the runner has at once (default 2).
        #[arg(long)]
        max_workers: Option<u32>,
        /// A note on spending the page shows beside the runner ("about 5
        /// dollars a day"); gp loop stats counts what the workers cost.
        #[arg(long)]
        spending: Option<String>,
        /// The model every claude worker runs on (default opus); "" leaves
        /// it to the person's own Claude settings.
        #[arg(long)]
        model: Option<String>,
        /// The workers' effort (default high); "" leaves it to the person's
        /// own.
        #[arg(long, value_parser = ["", "low", "medium", "high", "xhigh", "max"])]
        effort: Option<String>,
        /// The most turns one run of a claude worker takes (default 300);
        /// 0 for no cap. A run past it is cut off and is a failed try.
        #[arg(long)]
        max_turns: Option<u32>,
        /// The most one run of a claude worker spends, in dollars (default
        /// 30); 0 for no cap.
        #[arg(long, value_name = "DOLLARS")]
        max_spend: Option<f64>,
        /// on (the default): the runner starts a worker on a quest-log row
        /// only when the row has a target or says what would measure it
        /// (gp mechanic queue GAME ROW --target or --measure-needed); gp
        /// loop health counts the rows that have neither. off: every open
        /// row gets a worker.
        #[arg(long, value_parser = ["on", "off"])]
        measure_required: Option<String>,
        /// How many failed tries of one step's workers make it a trouble row
        /// of the loop's own (default 3): its row then waits on that row, and
        /// the runner starts no worker on it until it is set next again; 0
        /// for no limit.
        #[arg(long, value_name = "N")]
        fail_tries: Option<u32>,
        /// The most all the workers' runs of a day spend, in dollars of
        /// Claude Code's API-price estimate, from the runs ledger: past it
        /// the runner starts no worker until the next day (UTC); 0 for the
        /// default, 100.
        #[arg(long, value_name = "DOLLARS")]
        day_spend: Option<f64>,
        /// The machine's 1-minute load over which the runner starts no new
        /// worker; 0 for the machine's cores (the default).
        #[arg(long, value_name = "N")]
        max_load: Option<f64>,
        /// The command a worker starts with, as words ("cauth -account NAME
        /// claude"): a launcher that names claude gets the runner's flags
        /// after its own words. "" goes back to gp serve's agent command,
        /// whose workers keep the CLAUDE_CONFIG_DIR gp serve started with.
        #[arg(long, value_name = "COMMAND", allow_hyphen_values = true)]
        worker_command: Option<String>,
        /// The games with no ROM whose quest-log rows the runner takes all
        /// the same, comma-separated ("my-hop"), "all" or "none" (the
        /// default). It starts no worker on the others' rows: such a game
        /// is worked by playing it (docs/originals.md, "Tuning it by
        /// playing").
        #[arg(long, value_name = "GAMES")]
        no_rom_games: Option<String>,
        /// The games whose quest-log items the loop works on, by name,
        /// comma-separated ("rooftop"); "all" for every game's.
        #[arg(long)]
        games: Option<String>,
        /// Hold the game work of these games, comma-separated ("rooftop"),
        /// or "all": the owner's "game work stops while the tooling is
        /// fixed". The runner starts no worker on their game rows (a worker
        /// at work goes on to its end), the finder makes no rows of their
        /// gaps, and no trouble is filed for their rows; their tool rows go
        /// on. Lift it with --go-on.
        #[arg(long, value_name = "GAMES")]
        hold: Option<String>,
        /// Lift the hold on these games, comma-separated, or "all": their
        /// game rows are the runner's again.
        #[arg(long, value_name = "GAMES")]
        go_on: Option<String>,
        /// End game GAME's port run ("all" for every game's): its workers
        /// stay on the gp the run started on, past the tool landings since,
        /// until its rows are done; after this its next worker starts on the
        /// newest published gp (crate::port_run).
        #[arg(long, value_name = "GAME")]
        move_on: Option<String>,
        /// The branch of gameprinter work is in progress on; "" for none.
        /// While it is set tools workers' trees start from it (made from
        /// main when the first starts), and its builds are the published gp
        /// and the page's. gp loop health calls a commit on main meanwhile a
        /// problem. It goes into main by a merge, like any change.
        #[arg(long, value_name = "BRANCH")]
        in_progress: Option<String>,
        /// The least free disk, in GB, on the home's and the checkout's
        /// volume (default 50): under it gp loop health says PROBLEM and
        /// lists the largest build folders, and gp serve's runner starts
        /// no new worker. 0 for the default.
        #[arg(long, value_name = "GB")]
        disk_floor: Option<u64>,
    },
    /// Mark an open step wrong, with why: the loop halts (next emits no
    /// steps, gp_run runs none, the runner starts no worker) until a change
    /// to the tool that names the objection's id lands as a commit.
    /// The page's WRONG does the same. Only the person runs this.
    Wrong {
        /// The step's id, from gp loop steps or next.
        step: String,
        /// What is wrong with it, in the person's words.
        #[arg(long)]
        why: String,
    },
    /// Clear objection ID once a commit on the tool's branch adds a line
    /// naming it (a test that pins the rule change). Run in the
    /// gameprinter checkout. Only the person runs
    /// this.
    Resume {
        /// The objection's id (w and 12 hex digits), from gp loop steps.
        id: String,
        /// The branch to look on (default: main).
        #[arg(long, default_value = "main")]
        onto: String,
    },
    /// The gp plugin's hooks for Claude Code (plugin/hooks/hooks.json,
    /// docs/plugin.md), and those gp mcp setup writes for another agent:
    /// reads the hook's JSON on stdin and prints its answer. session-start
    /// puts the loop's state and gp progress --next in the session;
    /// user-prompt-submit gives the agent what gp search finds for the
    /// person's words, or nothing; pre-tool-use refuses a hand edit in a
    /// game's folder of a games checkout, and the first try to file an issue
    /// on gp's own repo, with what there is already for its title; stop
    /// refuses the first stop while a yes waits to be used or a card raised
    /// in the last half hour waits for the person. A worker the runner
    /// started (GP_STEP) gets none of them. Writes only the search index and
    /// the titles it has shown.
    Hook {
        /// The hook's event.
        #[arg(value_enum)]
        event: crate::loop_hook::HookEvent,
        /// The agent it answers, in that agent's form.
        #[arg(long, value_enum, default_value = "claude")]
        agent: crate::ask_first::Agent,
    },
}

/// A worker setting as the text says it: empty is the person's own.
fn or_own(v: &str) -> &str {
    if v.is_empty() { "the person's own" } else { v }
}

/// The games a `--hold` or `--go-on` names: comma-separated, "all" alone.
fn game_list(v: &str) -> Vec<String> {
    let names: Vec<String> = v
        .split(',')
        .map(|x| x.trim().to_owned())
        .filter(|x| !x.is_empty())
        .collect();
    if names.iter().any(|n| n == "all") {
        vec!["all".into()]
    } else {
        names
    }
}

/// The hold after `--hold` adds `hold` and `--go-on` lifts `go_on`; Err
/// when a game is lifted while every game's work is held.
fn new_hold(
    was: &[String],
    hold: Option<&str>,
    go_on: Option<&str>,
) -> std::result::Result<Vec<String>, String> {
    let mut h: Vec<String> = was.to_vec();
    if let Some(v) = go_on {
        let lift = game_list(v);
        if lift.iter().any(|g| g == "all") {
            h.clear();
        } else if h.iter().any(|g| g == "all") {
            return Err(format!(
                "every game's work is held: lift it with --go-on all (then --hold the games to keep held), not --go-on {}",
                lift.join(",")
            ));
        } else {
            h.retain(|g| !lift.contains(g));
        }
    }
    if let Some(v) = hold {
        let add = game_list(v);
        if add.iter().any(|g| g == "all") {
            h = add;
        } else if !h.iter().any(|g| g == "all") {
            for g in add {
                if !h.contains(&g) {
                    h.push(g);
                }
            }
        }
    }
    Ok(h)
}

/// The hold in words, for gp loop set and gp loop health.
fn hold_text(s: &gp_mcp::steps::Settings) -> Option<String> {
    if s.hold.is_empty() {
        return None;
    }
    let which = if s.hold.iter().any(|g| g == "all") {
        "every game".to_owned()
    } else {
        s.hold.join(", ")
    };
    Some(format!(
        "game work held for {which}: the runner starts no worker on their game rows and the finder makes none; their tool rows go on (gp loop set --go-on to lift it)"
    ))
}

/// The runner's limits over all its workers (serve/runner_limits.rs).
fn limits_text(r: &gp_mcp::steps::Runner) -> String {
    format!(
        "a step becomes a trouble row after {}; the day's runs: {}; new workers wait over a load of {}",
        if r.fail_tries > 0 {
            format!("{} failed tries", r.fail_tries)
        } else {
            "no number of failed tries".to_owned()
        },
        if r.day_spend_usd > 0.0 {
            format!("at most {} dollars", r.day_spend_usd)
        } else {
            format!(
                "at most {} dollars (the default)",
                crate::serve::runner_limits::DAY_SPEND_DEFAULT_USD
            )
        },
        if r.max_load > 0.0 {
            r.max_load.to_string()
        } else {
            "the machine's cores".to_owned()
        }
    )
}

fn settings_text(s: &gp_mcp::steps::Settings) -> String {
    let w = |b: bool| if b { "on" } else { "off" };
    let cap = |n: f64, unit: &str| {
        if n > 0.0 {
            format!("{n} {unit}")
        } else {
            format!("no cap on {unit}")
        }
    };
    let limits = format!(
        "\na worker's run: {}, {}",
        cap(f64::from(s.runner.max_turns), "turns"),
        cap(s.runner.max_spend_usd, "dollars"),
    );
    let limits = format!(
        "{limits}\na row gets a worker {}",
        if s.runner.measure_required {
            "only with a target or words for what would measure it"
        } else {
            "with or without a measure"
        }
    );
    let limits = format!("{limits}\n{}", limits_text(&s.runner));
    let limits = if s.runner.command.is_empty() {
        format!(
            "{limits}\nworkers start with gp serve's agent command, signed in as gp serve's CLAUDE_CONFIG_DIR"
        )
    } else {
        format!(
            "{limits}\nworkers start with: {}",
            s.runner.command.join(" ")
        )
    };
    let limits = format!(
        "{limits}\nrows of games with no ROM get a worker: {}",
        if s.runner.no_rom_games.is_empty() {
            "none (they are worked by playing)".to_owned()
        } else {
            s.runner.no_rom_games.join(", ")
        }
    );
    let limits = if s.in_progress.trim().is_empty() {
        format!("{limits}\nin progress: no branch; tools workers start from main")
    } else {
        format!(
            "{limits}\nin progress: {}; tools workers start from it, and it goes into main by a merge",
            s.in_progress.trim()
        )
    };
    let limits = match s.disk_floor_gb {
        0 => limits,
        n => format!(
            "{limits}\ndisk floor: {n} GB free, under which gp loop health says PROBLEM and the runner starts no new worker"
        ),
    };
    format!(
        "steps required by gp_run: {}\nquest-log items of: {}{}\nrunner: {}, at most {} workers, model {}, effort {}{}{limits}",
        w(s.steps_required),
        if s.games.is_empty() {
            "every game".to_owned()
        } else {
            s.games.join(", ")
        },
        hold_text(s).map(|t| format!("\n{t}")).unwrap_or_default(),
        w(s.runner.on),
        s.runner.max_workers,
        or_own(&s.runner.model),
        or_own(&s.runner.effort),
        if s.runner.spending.is_empty() {
            String::new()
        } else {
            format!("; spending: {}", s.runner.spending)
        }
    )
}

/// The steps as JSON, for gp_run's check and the page.
pub(crate) fn steps_json(paths: &gp_evidence::Paths, games: Option<&std::path::Path>) -> Value {
    let t = std::time::Instant::now();
    let timing = std::env::var_os("GP_TIME_STEPS").is_some();
    let answers = crate::steps::answers(paths, games);
    if timing {
        eprintln!("steps_json: answers {:?}", t.elapsed());
    }
    // The runner's workers, newest first, with the live ones' steps.
    let mut workers = gp_mcp::steps::workers(&paths.home);
    workers.reverse();
    if timing {
        eprintln!("steps_json: workers {:?} ({})", t.elapsed(), workers.len());
    }
    let v = match crate::wrong::halt(&paths.home) {
        Some(h) => json!({"open": [], "halted": crate::wrong::halted_json(&h), "workers": workers}),
        None => json!({
            "open": open_with_rows(paths, games, &answers),
            "halted": null,
            "workers": workers,
        }),
    };
    if timing {
        eprintln!("steps_json: open rows {:?}", t.elapsed());
    }
    v
}

/// The engine's open steps, then the quest-log items' steps that touch
/// nothing those do (crate::steps::row_steps).
fn open_with_rows(
    paths: &gp_evidence::Paths,
    games: Option<&std::path::Path>,
    answers: &[crate::next::Answer],
) -> Vec<Value> {
    let mut open = crate::steps::open_of(answers, &gp_mcp::steps::held(&paths.home));
    // A row set back to the agent (status next) is the agent's: the
    // engine's step asking the person to play it gives way to the row's.
    let rows = crate::steps::row_steps(paths, games);
    let row_touch: std::collections::BTreeSet<String> = rows
        .iter()
        .flat_map(|s| s["touches"].as_array().cloned().unwrap_or_default())
        .filter_map(|t| {
            t.as_str()
                .filter(|t| t.starts_with("row:"))
                .map(str::to_owned)
        })
        .collect();
    open.retain(|s| {
        s["who"] != json!("person")
            || !s["touches"].as_array().is_some_and(|t| {
                t.iter()
                    .filter_map(Value::as_str)
                    .any(|t| row_touch.contains(t))
            })
    });
    // The engine's own steps on a game touch `game:NAME`, but the runner
    // never starts them (they are hints for an agent at the keyboard), so
    // they don't hold back the game's rows; the rows hold the game, or the
    // scoreboard line their target names, among themselves in the
    // runner's plan (crate::steps::clashes).
    let taken: std::collections::BTreeSet<String> = open
        .iter()
        .flat_map(|s| s["touches"].as_array().cloned().unwrap_or_default())
        .filter_map(|t| t.as_str().map(str::to_owned))
        .filter(|t| !t.starts_with("game:"))
        .collect();
    let free = |s: &Value| {
        s["touches"].as_array().is_some_and(|t| {
            t.iter()
                .filter_map(Value::as_str)
                .all(|t| !taken.contains(t))
        })
    };
    open.extend(
        crate::steps::row_steps(paths, games)
            .into_iter()
            .filter(free),
    );
    open
}

fn steps_text(v: &Value) -> String {
    if let Some(h) = v["halted"]["says"].as_str() {
        return h.to_owned();
    }
    let open = v["open"].as_array().cloned().unwrap_or_default();
    if open.is_empty() {
        return "No open steps.".into();
    }
    let mut out = vec![format!("{} open steps:", open.len())];
    for s in &open {
        let cmds = s["commands"]
            .as_array()
            .map(|c| {
                c.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        out.push(format!(
            "  {} ({}, {}): {}{}",
            s["id"].as_str().unwrap_or("?"),
            s["who"].as_str().unwrap_or("?"),
            s["subject"].as_str().unwrap_or("the home"),
            s["says"].as_str().unwrap_or(""),
            if cmds.is_empty() {
                String::new()
            } else {
                format!(" [runs {cmds}]")
            }
        ));
    }
    out.join("\n")
}

/// `gp loop trees`.
#[derive(Subcommand)]
pub enum TreesCmd {
    /// List the cargo target folders of worktrees that nothing uses, with
    /// their sizes, and with --write remove them: each worktree under the
    /// gameprinter checkout's .claude/worktrees (an agent's) and each of
    /// the loop's trees ($GP_HOME/work/loop/trees/STEP) that has a target
    /// folder of its own. Only the target folder goes, never a tree, its
    /// branch or any other file in it; the next build there makes it
    /// again. A tree is left, with why, when its work may not be finished
    /// or something may be using it: a change not committed (or a status
    /// git can't give), a lock on the worktree that names a process that
    /// runs or names no pid (an agent's tool locks its worktree with its
    /// pid), a loop worker at work on it, a cargo lock in the folder that
    /// a build holds, something built there in the last 10 minutes, a
    /// folder that is no git worktree, and a target that is a link. A size
    /// is read for at most 5 s a folder and said to be not measured past
    /// that. Without --write it lists and removes nothing.
    Clean {
        /// Remove the folders listed. Without it nothing is removed.
        #[arg(long)]
        write: bool,
        /// The gameprinter checkout whose .claude/worktrees to read
        /// (default: the one gp was built from).
        #[arg(long)]
        repo: Option<std::path::PathBuf>,
    },
}

pub(crate) fn run(cmd: &LoopCmd, paths: &gp_evidence::Paths) -> Result<Outcome> {
    match cmd {
        LoopCmd::Health => {
            // Read by hand, GitHub's checks (gameprinter's and the games
            // checkout's) are read first when the kept read is old (gp
            // serve's runner reads them in the background).
            crate::github_checks::refresh(&paths.home, &crate::github_checks::repos(None));
            let mut v = health(paths);
            // Read by hand only (it starts the agent's program once): does
            // the installed agent take the flags the runner gives a worker?
            // An agent that dropped one fails every worker at its start.
            let command = gp_mcp::steps::settings(&paths.home).runner.command;
            let words: Vec<String> = if command.is_empty() {
                std::env::var("GP_CLIP_AGENT")
                    .unwrap_or_else(|_| "claude".to_owned())
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect()
            } else {
                command
            };
            // A launcher (cauth -account NAME claude) is checked by the
            // claude it runs, the one on PATH.
            let agent = words
                .iter()
                .find(|w| crate::serve::clip_agent::is_claude(w))
                .cloned()
                .unwrap_or_default();
            if crate::serve::clip_agent::is_claude(&agent)
                && let Some(program) = crate::serve::clip_agent::find_program(&agent)
            {
                let line = match crate::serve::runner::agent_refuses(&program) {
                    Some(flag) => {
                        v["problems"] = json!(v["problems"].as_u64().unwrap_or(0) + 1);
                        format!(
                            "PROBLEM  {} doesn't take {flag}, which the runner gives every worker: no worker can start until the runner's flags and the agent agree (serve/runner.rs, claude_args).",
                            program.display()
                        )
                    }
                    None => format!(
                        "OK       {} takes the flags the runner gives a worker",
                        program.display()
                    ),
                };
                if let Some(l) = v["lines"].as_array_mut() {
                    l.push(json!(line));
                }
            }
            // Read by hand only: whether this session's agent has gp mcp
            // (GitHub issue 186), from Claude Code's account and the
            // checkout, or the call itself coming through gp_run.
            if let Some(user) = crate::mcp_setup::user_home() {
                let claude = crate::mcp_setup::Account::here(&user);
                let via_mcp = std::env::var(gp_mcp::CALLER_ENV).is_ok_and(|c| c == "mcp");
                let line = match crate::mcp_setup::session_line(&user, &claude, via_mcp) {
                    Ok(l) => format!("OK       {l}"),
                    Err(p) => {
                        v["problems"] = json!(v["problems"].as_u64().unwrap_or(0) + 1);
                        format!("PROBLEM  {p}")
                    }
                };
                if let Some(l) = v["lines"].as_array_mut() {
                    l.push(json!(line));
                }
                // And every other account on the machine: a session signed
                // in to one with no gp has no tools of its in a folder with
                // no .mcp.json, and nothing there says so (issue 389).
                let env = std::env::var_os("CLAUDE_CONFIG_DIR").map(std::path::PathBuf::from);
                for line in account_lines(&user, env.as_deref()) {
                    let bad = line.is_err();
                    let line = match line {
                        Ok(l) => format!("OK       {l}"),
                        Err(l) => format!("PROBLEM  {l}"),
                    };
                    v["problems"] = json!(v["problems"].as_u64().unwrap_or(0) + u64::from(bad));
                    if let Some(l) = v["lines"].as_array_mut() {
                        l.push(json!(line));
                    }
                }
            }
            let text = v["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("\n");
            let bad = v["problems"].as_u64().unwrap_or(0) > 0;
            let mut o = Outcome::ok(v, text);
            if bad {
                o.exit = 1;
            }
            Ok(o)
        }
        LoopCmd::Clean {
            retired,
            dry_run,
            days,
        } => {
            let home = &paths.home;
            let none = std::collections::BTreeSet::new();
            let gate_home = if *retired {
                crate::builds::old_gate_home()
            } else {
                None
            };
            let g = gate_home.as_deref();
            // The retired home's score cache is cleared with or without
            // --retired.
            let cache = match &gate_home {
                Some(h) => Some(h.clone()),
                None => crate::builds::old_gate_home(),
            };
            let (done, skipped) = if *dry_run {
                (
                    crate::builds::clearable(home, &none, g, cache.as_deref()),
                    Vec::new(),
                )
            } else {
                crate::builds::clean(home, &none, g, cache.as_deref())
            };
            // What later builds left behind in the checkout's own target; a
            // test's home in the temp folder has no checkout.
            let (old, held) = Some(home)
                .filter(|h| crate::trouble::live_home(h))
                .and_then(|_| own_checkout(None))
                .map(|c| crate::build_folders::old_builds(&c, !*dry_run))
                .unwrap_or_default();
            let mut o = clean_outcome(home, *dry_run, &done, &skipped);
            if let Some(l) = crate::build_folders::old_builds_words(&old, &held, *dry_run) {
                o.text = format!("{}\n{l}", o.text);
            }
            o.json["old_builds"] = old
                .iter()
                .map(|x| {
                    json!({
                        "path": x.profile,
                        "objects": x.objects,
                        "copies": x.copies,
                        "incremental": x.incremental,
                        "bytes": x.bytes,
                    })
                })
                .collect();
            o.json["old_builds_skipped"] = json!(held);
            // The branches (loop/STEP) of the worktrees cleared, now or
            // before: a branch stays while its tree does (crate::trees).
            let branches = crate::trees::prune_branches(
                home,
                &tree_repos(home, None),
                gp_mcp::asks::now_ms(),
                *dry_run,
            );
            if let Some(l) = crate::trees::words(&branches, *dry_run) {
                o.text = format!("{}\n{l}", o.text);
            }
            o.json["branches"] = json!(branches.gone);
            o.json["branches_kept"] = json!(branches.kept);
            // The build folders nothing used in --days days (GitHub issue
            // 191); the retired home's are --retired's when it is given. A test's home
            // in the temp folder has no checkout or gate of its own.
            let live = crate::trouble::live_home(home);
            let checkout = own_checkout(None).filter(|_| live);
            let gate_builds = if *retired || !live {
                None
            } else {
                crate::builds::old_gate_home()
            };
            let (l, v) = crate::build_folders::clean_leftovers(
                home,
                checkout.as_deref(),
                gate_builds.as_deref(),
                *days,
                *dry_run,
            );
            o.text = format!("{}\n{}", o.text, l.join("\n"));
            o.json["unused"] = v;
            Ok(o)
        }
        LoopCmd::Trees {
            cmd: TreesCmd::Clean { write, repo },
        } => {
            let checkout = own_checkout(repo.as_deref());
            let mut o = crate::build_folders::clean(
                &paths.home,
                checkout.as_deref(),
                *write,
                crate::build_folders::BUILT_LATELY,
                crate::build_folders::SIZE_LIMIT,
            );
            if checkout.is_none() {
                o.text.push_str(
                    "\nNo gameprinter checkout was found (--repo names one): only the loop's trees were read.",
                );
            }
            if let Some(v) = crate::build_folders::volume(&paths.home) {
                o.text.push_str(&format!(
                    "\n{} free on the home's disk ({})",
                    crate::builds::gb(v.free),
                    v.mount
                ));
            }
            o.json["checkout"] = json!(checkout);
            Ok(o)
        }
        LoopCmd::Replay {
            row,
            pick,
            all,
            trials,
            label,
            report,
            agent,
        } => crate::replay::run(
            &crate::replay::Ask {
                row: row.as_deref(),
                pick: *pick,
                all: *all,
                trials: *trials,
                label,
                report: *report,
                agent: agent.as_deref(),
            },
            paths,
        ),
        LoopCmd::Stats { days } => {
            let home = &paths.home;
            let runs = crate::worker_runs::lines_of(&crate::worker_runs::ledger(home));
            // The deleted gates' logs, kept as history: the model gate's
            // and the tool gate's.
            let logs: Vec<std::path::PathBuf> = crate::builds::old_gate_home()
                .map(|g| vec![g.join("steps.jsonl"), g.join("tool").join("steps.jsonl")])
                .unwrap_or_default();
            let landings = crate::worker_runs::landings(&logs);
            let now = gp_mcp::asks::now_ms();
            let v =
                crate::worker_runs::report(&runs, &landings, &gp_mcp::asks::all(home), *days, now);
            // Each whole day's numbers go in the metrics store; today's
            // are not whole yet.
            let today = crate::worker_runs::day_of(now);
            if let Some(day) = v["per_day"]
                .as_array()
                .into_iter()
                .flatten()
                .rfind(|d| d["day"] != json!(today.as_str()))
            {
                for (name, value, unit) in crate::worker_runs::metrics_of(day) {
                    crate::runrec::metric(name, value, unit);
                }
            }
            let text = v["lines"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("\n");
            Ok(Outcome::ok(v, text))
        }
        LoopCmd::SetAside { game, dry_run } => {
            let games = crate::roms_cmd::games_dir(None)
                .ok_or_else(|| anyhow::anyhow!("no games checkout: give $GP_GAMES_DIR"))?;
            let v = set_aside(&games, game, *dry_run, &crate::game_new::today())?;
            let text = v["says"].as_str().unwrap_or("").to_owned();
            Ok(Outcome::ok(v, text))
        }
        LoopCmd::Hook { event, agent } => crate::loop_hook::run(*event, *agent, paths),
        LoopCmd::Steps => {
            let v = steps_json(paths, None);
            let text = steps_text(&v);
            Ok(Outcome::ok(v, text))
        }
        LoopCmd::Set {
            steps_required,
            runner,
            max_workers,
            spending,
            model,
            effort,
            max_turns,
            max_spend,
            measure_required,
            fail_tries,
            day_spend,
            max_load,
            worker_command,
            no_rom_games,
            games,
            hold,
            go_on,
            move_on,
            in_progress,
            disk_floor,
        } => {
            let home = &paths.home;
            if let Some(b) = in_progress {
                crate::in_progress::set(home, b)?;
            }
            let was = gp_mcp::steps::settings(home);
            let held = new_hold(&was.hold, hold.as_deref(), go_on.as_deref())
                .map_err(anyhow::Error::msg)?;
            let mut moved = Vec::new();
            if let Some(g) = move_on {
                let g = g.trim();
                let which: Vec<String> = if g == "all" {
                    crate::port_run::all(home)
                        .iter()
                        .filter_map(|r| r["game"].as_str().map(str::to_owned))
                        .collect()
                } else {
                    vec![g.to_owned()]
                };
                for g in which {
                    if crate::port_run::end(home, &g) {
                        moved.push(g);
                    }
                }
            }
            let mut s = was;
            s.hold = held;
            if let Some(v) = steps_required {
                s.steps_required = v == "on";
            }
            if let Some(v) = runner {
                s.runner.on = v == "on";
            }
            if let Some(n) = max_workers {
                s.runner.max_workers = *n;
            }
            if let Some(w) = spending {
                s.runner.spending = w.trim().to_owned();
            }
            if let Some(m) = model {
                s.runner.model = m.trim().to_owned();
            }
            if let Some(e) = effort {
                s.runner.effort = e.clone();
            }
            if let Some(n) = max_turns {
                s.runner.max_turns = *n;
            }
            if let Some(d) = max_spend {
                if !d.is_finite() || *d < 0.0 {
                    anyhow::bail!("--max-spend is dollars, 0 or more (got {d})");
                }
                s.runner.max_spend_usd = *d;
            }
            if let Some(v) = measure_required {
                s.runner.measure_required = v == "on";
            }
            if let Some(n) = fail_tries {
                s.runner.fail_tries = *n;
            }
            for (flag, v, to) in [
                ("--day-spend", day_spend, &mut s.runner.day_spend_usd),
                ("--max-load", max_load, &mut s.runner.max_load),
            ] {
                if let Some(d) = v {
                    if !d.is_finite() || *d < 0.0 {
                        anyhow::bail!("{flag} is 0 or more (got {d})");
                    }
                    *to = *d;
                }
            }
            if let Some(c) = worker_command {
                let words: Vec<String> = c.split_whitespace().map(str::to_owned).collect();
                if let Some(first) = words.first()
                    && crate::serve::clip_agent::find_program(first).is_none()
                {
                    anyhow::bail!("--worker-command: {first} isn't on PATH or a file");
                }
                s.runner.command = words;
            }
            if let Some(g) = no_rom_games {
                s.runner.no_rom_games = match g.trim() {
                    "none" => Vec::new(),
                    g => game_list(g),
                };
            }
            if let Some(g) = games {
                s.games = if g.trim() == "all" {
                    Vec::new()
                } else {
                    g.split(',')
                        .map(|x| x.trim().to_owned())
                        .filter(|x| !x.is_empty())
                        .collect()
                };
            }
            if let Some(n) = disk_floor {
                s.disk_floor_gb = *n;
            }
            let changed = games.is_some()
                || disk_floor.is_some()
                || hold.is_some()
                || go_on.is_some()
                || steps_required.is_some()
                || runner.is_some()
                || max_workers.is_some()
                || spending.is_some()
                || model.is_some()
                || effort.is_some()
                || max_turns.is_some()
                || max_spend.is_some()
                || measure_required.is_some()
                || fail_tries.is_some()
                || day_spend.is_some()
                || max_load.is_some()
                || worker_command.is_some()
                || no_rom_games.is_some();
            if changed {
                gp_mcp::steps::save(home, &s).map_err(anyhow::Error::msg)?;
            }
            let mut text = settings_text(&s);
            if let Some(g) = move_on {
                text.push_str(&if moved.is_empty() {
                    format!("\nno port run of {} was on", g.trim())
                } else {
                    format!(
                        "\nmoved on: {}'s next worker starts on the newest gp",
                        moved.join(", ")
                    )
                });
            }
            let runs = crate::port_run::all(home);
            let workers = gp_mcp::steps::workers(home);
            for r in &runs {
                text.push('\n');
                text.push_str(&crate::port_run::says(home, r, &workers));
            }
            Ok(Outcome::ok(
                json!({"settings": s, "file": gp_mcp::steps::settings_file(home), "changed": changed, "moved_on": moved, "port_runs": runs}),
                text,
            ))
        }
        LoopCmd::Wrong { step, why } => {
            let v = crate::wrong::mark(paths, None, step, why)?;
            let text = crate::wrong::says(&v);
            Ok(Outcome::ok(v, text))
        }
        LoopCmd::Resume { id, onto } => {
            let cwd = std::env::current_dir()?;
            let repo =
                std::path::PathBuf::from(crate::git::git(&cwd, &["rev-parse", "--show-toplevel"])?);
            let v = crate::wrong::resume(&paths.home, &repo, onto, id)?;
            let text = format!(
                "The loop resumes: objection {id} is cleared by {}.",
                v["cleared"]["commit"].as_str().unwrap_or("?")
            );
            Ok(Outcome::ok(v, text))
        }
    }
}

/// The person's own gameprinter checkout, whose `.claude/worktrees` holds
/// the agents' worktrees: the one `repo` names, else the one gp was built
/// from, and of a worktree the checkout it is a worktree of.
pub(crate) fn own_checkout(repo: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
    repo.map(std::path::Path::to_path_buf)
        .or_else(crate::repo::built)
        .filter(|r| r.join(".git").exists())
        .map(|r| crate::serve::runner::tools_checkout(&r))
}

/// The checkouts that hold workers' branches: the games checkout and the
/// person's gameprinter checkout (the one gp was built from is a worktree
/// of it).
fn tree_repos(
    home: &std::path::Path,
    games_dir: Option<&std::path::Path>,
) -> Vec<std::path::PathBuf> {
    let mut repos = Vec::new();
    // A test's home in the temp folder has no checkout of its own: the
    // person's are not counted, or cleaned, for it.
    if !crate::trouble::live_home(home) {
        return repos;
    }
    if let Some(g) = crate::roms_cmd::games_dir(games_dir) {
        repos.push(g);
    }
    if let Some(r) = crate::repo::built().filter(|r| r.join(".git").exists()) {
        repos.push(crate::serve::runner::tools_checkout(&r));
    }
    repos
}

/// gp loop clean's outcome: what it cleared (or would), what it skipped
/// and the disk's free space after.
fn clean_outcome(
    home: &std::path::Path,
    dry_run: bool,
    done: &[crate::builds::Clear],
    skipped: &[String],
) -> Outcome {
    let gb = crate::builds::gb;
    let total: u64 = done.iter().map(|c| c.bytes).sum();
    let head = if done.is_empty() {
        "Nothing to clear.".to_owned()
    } else if dry_run {
        format!("Would clear {} in {} folders:", gb(total), done.len())
    } else {
        format!("Cleared {} in {} folders:", gb(total), done.len())
    };
    let mut lines = vec![head];
    for c in done {
        lines.push(format!(
            "  {} {}{}",
            gb(c.bytes),
            c.path.display(),
            if c.old_files {
                " (its files older than a day)"
            } else {
                ""
            }
        ));
    }
    for s in skipped {
        lines.push(format!("  skipped {s}"));
    }
    if let Some(f) = crate::builds::free_bytes(home) {
        lines.push(format!("{} free on the home's disk", gb(f)));
    }
    let cleared: Vec<Value> = done
        .iter()
        .map(|c| json!({"path": c.path, "bytes": c.bytes, "old_files": c.old_files}))
        .collect();
    Outcome::ok(
        json!({"dry_run": dry_run, "cleared": cleared, "bytes": total, "skipped": skipped}),
        lines.join("\n"),
    )
}

/// How the old model gate's card that fell with the card it stood on
/// began its why.
const FELL_WITH: &str = "it stands on card ";

/// A card that failed in the last hour, as gp loop health's problem, unless
/// its row took it back (the runner set the row next with why, or a newer
/// card of the row has it): then the loop takes it up again and nothing is
/// wrong with the loop. Nor is one that fell with the card it stands on
/// (`--after`): that card's own failure is the trouble, on its own line, and
/// a NO or a card run out is the person's (row
/// trouble-card-failed-in-the-last-hour-it-stands-534e39: five cards fell
/// with one whose gate was stopped, and each was filed as trouble again).
pub(crate) fn failed_card_problem(a: &Value, now: u64) -> Option<String> {
    if a["ran"]["state"] != json!("failed")
        || a["row_took_it"].as_bool() == Some(true)
        // A card void for a file that moved under it is its row's to make
        // again (serve::runner::void_why), not a problem.
        || a["void"].is_object()
        || now.saturating_sub(a["ran"]["done_ms"].as_u64().unwrap_or(0)) >= 3_600_000
    {
        return None;
    }
    let why = gp_mcp::asks::ran_why(a).unwrap_or_default();
    // A card closed unrun because its patch is gone is its row's to make
    // again, not the loop's (gp_mcp::asks::close_if_patch_gone).
    if why.starts_with(FELL_WITH) || why.starts_with(gp_mcp::asks::PATCH_GONE) {
        return None;
    }
    Some(format!(
        "Card {} failed in the last hour: {}",
        a["id"].as_str().unwrap_or(""),
        crate::next::cut(&why, 160)
    ))
}

/// Whether the call of card `a` was asked again in a newer card of
/// `cards` (the same key: the same command with the same arguments, such
/// as a gate on a patch file made again on the new tip). Then its failure
/// is taken up, as a row's is when the row takes its card back, and the
/// newer card's own end is what to watch (row
/// trouble-card-failed-in-the-last-hour-fail-patch-4257db: a card with no
/// row failed on a merge conflict, its maker asked again with the patch
/// rebased, and health still named the first for an hour). So is a gate
/// card whose patch file a newer card of the same command and game gates
/// again with other arguments, such as the `--removes-test` its FAIL asked
/// for (row trouble-card-failed-in-the-last-hour-fail-tests-5483c6: the
/// flag made another key, and health named the first card for an hour
/// while the second waited for the person's yes).
fn asked_again(a: &Value, cards: &[Value]) -> bool {
    let made = a["made_ms"].as_u64().unwrap_or(0);
    let patch = patch_arg(a);
    cards.iter().any(|b| {
        b["id"] != a["id"]
            && b["made_ms"].as_u64().unwrap_or(0) > made
            && ((a["key"].is_string() && b["key"] == a["key"])
                || (patch.is_some()
                    && patch_arg(b) == patch
                    && b["command"] == a["command"]
                    && b["game"] == a["game"]))
    })
}

/// The patch file a card's call gates (`--patch FILE` or `--patch=FILE`
/// of its argv, the path it was called with).
fn patch_arg(a: &Value) -> Option<&str> {
    let argv: Vec<&str> = a["argv"]
        .as_array()?
        .iter()
        .filter_map(Value::as_str)
        .collect();
    argv.iter().enumerate().find_map(|(i, s)| {
        s.strip_prefix("--patch=").or_else(|| {
            (*s == "--patch")
                .then(|| argv.get(i + 1).copied())
                .flatten()
        })
    })
}

/// `gp loop health`'s problem for a game whose clips gp serve's background
/// scores short of the bars, and the lines under it (the clips, their
/// rows). None when every kept score is exact or none is kept.
fn short_clips_problem(
    paths: &gp_evidence::Paths,
    games: &std::path::Path,
    g: &str,
) -> Option<(String, Vec<String>)> {
    let short = crate::mechanic::scores::short_clips(paths, games, g, None);
    if short.is_empty() {
        return None;
    }
    let rows: std::collections::BTreeSet<&str> = short.iter().map(|(_, r)| r.as_str()).collect();
    Some((
        format!(
            "{g} can't be published: clips don't meet the bars on gp serve's kept scores, and a game is published only when every clip does. Set each of their rows that is done or parked to next and fix the model."
        ),
        vec![
            format!(
                "           {} clip(s): {}",
                short.len(),
                short
                    .iter()
                    .map(|(id, _)| id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            format!(
                "           their rows: {}",
                rows.into_iter().collect::<Vec<_>>().join(", ")
            ),
        ],
    ))
}

/// The loop's health (`gp loop health`): each check's line, OK or PROBLEM
/// with how to fix it, and the count of problems. A problem the check
/// before printed too, a minute or more ago, is filed as a tools row of the
/// loop's own trouble (crate::trouble), and the open ones are counted.
pub(crate) fn health(paths: &gp_evidence::Paths) -> Value {
    health_in(paths, None)
}

/// [`health`] with the games checkout named (gp serve's runner runs it).
pub(crate) fn health_in(paths: &gp_evidence::Paths, games_dir: Option<&std::path::Path>) -> Value {
    let mut v = checks(paths, games_dir);
    let home = &paths.home;
    let problems: Vec<String> = v["lines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|l| l.strip_prefix("PROBLEM  "))
        .map(str::to_owned)
        .collect();
    // The claims held on assets, and the stale ones released (crate::claims).
    let (line, claims) = crate::claims::health_line(home, gp_mcp::asks::now_ms());
    if let Some(l) = v["lines"].as_array_mut() {
        l.push(json!(line));
    }
    v["claims"] = claims;
    let Some(game) = crate::trouble::loop_game(home, games_dir) else {
        return v;
    };
    // Only the published gp files what it sees: a checkout's build behind
    // main filed with its older rules (crate::trouble::health_files).
    let exe = std::env::current_exe().unwrap_or_default();
    let files = crate::trouble::health_files(home, &exe);
    if crate::trouble::live_home(home) && files {
        let held = crate::github_checks::held(home);
        let now = gp_mcp::asks::now_ms();
        crate::trouble::health_seen(paths, &game, &problems, held.as_deref(), now);
    }
    if !files && let Some(l) = v["lines"].as_array_mut() {
        l.push(json!(format!(
            "OK       This gp ({}) is not the published one, so its check files no trouble: the published gp's checks do (gp serve's runner's, a gp_run's)",
            exe.display()
        )));
    }
    let _ = game;
    if let Ok(f) = crate::trouble::tools_log_file(paths) {
        let q = crate::mechanic::session::read_queue(&f);
        let open = crate::trouble::open(&q);
        let line = if open.is_empty() {
            "OK       No row of the loop's own trouble is open".to_owned()
        } else {
            format!(
                "TROUBLE  {} row(s) of the loop's own trouble open in the tools log: {}",
                open.len(),
                open.iter()
                    .filter_map(|r| r["mechanic"].as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        if let Some(l) = v["lines"].as_array_mut() {
            l.push(json!(line));
        }
        v["trouble_open"] = json!(open.len());
    }
    v
}

/// The build a gp serve answers on (`build`, from its own file), in words,
/// against the published gp (`link`): "the published build" when it is that
/// file or none is published, else its path, and that its runner's work
/// runs on the published one all the same (serve::runner::loop_gp). A serve
/// started from a checkout's build was read as on the published build for
/// starting after the publish, while its yeses' gates ran it
/// (card-gate-runs-a-gp-older-than-main).
fn serve_build_words(build: &std::path::Path, link: &std::path::Path) -> String {
    let Ok(published) = std::fs::canonicalize(link) else {
        return "the published build".to_owned();
    };
    let build = std::fs::canonicalize(build).unwrap_or_else(|_| build.to_path_buf());
    if build == published {
        return "the published build".to_owned();
    }
    let name = published
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    format!(
        "its own build {}, not the published {name}: its page is that build's, and its runner starts its workers and runs each YES on {name}",
        build.display()
    )
}

/// What the published gp (`link`, $GP_HOME/bin/gp) lacks of the page's
/// files that go beside it (crate::publish::PAGES, in bin/gp-COMMIT.pages),
/// as a problem's words; None when it has them all, or no gp is published
/// as a link.
fn published_pages_problem(link: &std::path::Path) -> Option<String> {
    let real = std::fs::canonicalize(link).ok()?;
    let name = real.file_name()?.to_str()?.to_owned();
    if !name.starts_with("gp-") {
        return None;
    }
    let dir = real.with_file_name(format!("{name}.pages"));
    let missing: Vec<&str> = crate::publish::PAGES
        .into_iter()
        .filter(|rel| match *rel {
            "editor/dist" => !dir.join("editor/dist/index.html").is_file(),
            _ => !dir.join(rel).is_dir(),
        })
        .collect();
    if missing.is_empty() {
        return None;
    }
    Some(format!(
        "The published gp {name} has no {} in {}, so gp serve on it has no page of its own (no editor at /). To publish them, run `just publish` in a clean checkout of main.",
        missing.join(" and "),
        dir.display()
    ))
}

/// Where the published gp (`link`) stands against `branch` of `repo`: a
/// line when it is the branch's tip or behind it, or of another local
/// branch the branch doesn't hold yet (published by hand from a checkout
/// on it), a problem when no branch holds its commit (a history rebased
/// under the link), None when no gp is published as a link or `repo` has
/// no such branch.
fn published_against(
    link: &std::path::Path,
    repo: &std::path::Path,
    branch: &str,
) -> Option<Result<String, String>> {
    let real = std::fs::canonicalize(link).ok()?;
    let short = real.file_name()?.to_str()?.strip_prefix("gp-")?.to_owned();
    let git = |args: &[&str]| crate::git::git(repo, args).ok();
    let tip = git(&[
        "rev-parse",
        "--verify",
        "-q",
        &format!("refs/heads/{branch}"),
    ])?;
    let at = &tip[..tip.len().min(12)];
    if tip.starts_with(&short) {
        return Some(Ok(format!("The published gp {short} is {branch}'s tip")));
    }
    // The commit on the branch the published build is of: its own, or one
    // with the very same files (a commit published and then landed again as
    // another, as a squash or a rebase onto the same tree does), whose page
    // is the published one.
    let mut base = short.clone();
    let mut is = format!("is on {branch},");
    if git(&["merge-base", "--is-ancestor", &short, &tip]).is_none() {
        let Some(same) = same_files_on(repo, &short, &tip) else {
            if let Some(line) = on_a_branch_of_its_own(repo, &short, &tip, branch) {
                return Some(Ok(line));
            }
            return Some(Err(format!(
                "The published gp {short} is of a commit {branch} doesn't hold (a history rebased under it?), so gp serve serves a page {branch} ({at}) may no longer have. To move the link, run `just publish` in a clean checkout of {branch}."
            )));
        };
        let landed = &same[..12];
        if same == tip {
            return Some(Ok(format!(
                "The published gp {short} has the files of {branch}'s tip {at}, which landed them as a commit of its own"
            )));
        }
        is = format!(
            "has the files of {branch}'s {landed}, which landed them as a commit of its own, and is"
        );
        base = same;
    }
    let n = git(&["rev-list", "--count", &format!("{base}..{tip}")])?;
    let files = git(&["diff", "--name-only", &base, &tip])?;
    Some(Ok(if docs_only(&files) {
        format!(
            "The published gp {short} {is} {n} commit(s) behind its tip {at} by words alone (a words-only landing publishes nothing)"
        )
    } else {
        format!(
            "The published gp {short} {is} {n} commit(s) behind its tip {at}, which change more than words (landed by hand, or a release's version): `just publish` in a clean checkout of {branch} publishes them"
        )
    }))
}

/// Changed files `files` (one a line) are words alone: every one is
/// Markdown or a page of the docs site. CLI.md is generated from gp's
/// commands, so a change to it is not words alone.
pub(crate) fn docs_only(files: &str) -> bool {
    files.lines().all(|f| {
        f != "CLI.md"
            && (f.ends_with(".md")
                || f.starts_with("site/src/content/")
                || f.starts_with("site/public/"))
    })
}

/// Where the published `commit`, which `branch` (at `tip`) doesn't hold,
/// stands when a local branch of `repo` holds it: published by hand from a
/// checkout on a branch not landed yet, which is no fault of the loop's.
/// A branch that isn't a worker's (loop/) is named before one that is.
/// None when no other branch holds it (a history rebased under the link).
fn on_a_branch_of_its_own(
    repo: &std::path::Path,
    commit: &str,
    tip: &str,
    branch: &str,
) -> Option<String> {
    let git = |args: &[&str]| crate::git::git(repo, args).ok();
    let held = git(&[
        "for-each-ref",
        "--contains",
        commit,
        "--format=%(refname:short)",
        "refs/heads/",
    ])?;
    let names: Vec<&str> = held
        .lines()
        .map(str::trim)
        .filter(|b| !b.is_empty() && *b != branch)
        .collect();
    let on = names
        .iter()
        .find(|b| !b.starts_with("loop/"))
        .or(names.first())?;
    let fork = git(&["merge-base", commit, tip])?;
    let own = git(&["rev-list", "--count", &format!("{tip}..{commit}")])?;
    let past = git(&["rev-list", "--count", &format!("{commit}..{tip}")])?;
    Some(format!(
        "The published gp {commit} is of {on}, a branch {own} commit(s) past {branch}'s {} that {branch} doesn't hold yet (published from a checkout on it); {branch} is {past} commit(s) past where they part, at {}. The next publish from {branch} moves the link onto {branch}, without {on}'s commits",
        &fork[..fork.len().min(12)],
        &tip[..tip.len().min(12)],
    ))
}

/// The newest of the last 500 commits up to `tip` whose files (git's tree)
/// are `commit`'s, in full; None when there is none or git can't say.
fn same_files_on(repo: &std::path::Path, commit: &str, tip: &str) -> Option<String> {
    let git = |args: &[&str]| crate::git::git(repo, args).ok();
    let tree = git(&["rev-parse", &format!("{commit}^{{tree}}")])?;
    let log = git(&["log", "-n", "500", "--format=%H %T", tip])?;
    log.lines().find_map(|l| {
        let (c, t) = l.split_once(' ')?;
        (t == tree).then(|| c.to_owned())
    })
}

/// How long a row of the loop's own trouble may sit parked before gp loop
/// health says it is a problem: the loop files trouble rows to fix them,
/// and one parked for longer has stopped (issue 176).
const TROUBLE_PARKED_MS: u64 = 60 * 60 * 1000;

/// Whether `waits_on` ("GAME/ROW") names a row of the loop's own trouble.
fn waits_on_trouble(r: &Value) -> Option<&str> {
    let w = r["waits_on"].as_str()?;
    let row = w.rsplit('/').next().unwrap_or(w);
    row.starts_with("trouble-").then_some(w)
}

/// The problems of game `game`'s quest log `q` at `now`: each row of the
/// loop's own trouble parked over [`TROUBLE_PARKED_MS`] (one that says no
/// time, too), and each waiting on another trouble row, which never moves
/// (issue 176: four of #135's rows parked, one waiting on another, while
/// health said IDLE).
fn trouble_parked_problems(game: &str, q: &[Value], now: u64) -> Vec<String> {
    let mut out = Vec::new();
    for r in crate::trouble::open(q) {
        if r["scope"] == json!("out") || !crate::mechanic::is_parked(r) {
            continue;
        }
        let row = r["mechanic"].as_str().unwrap_or("?");
        if let Some(w) = waits_on_trouble(r) {
            out.push(format!(
                "{game}/{row}, a row of the loop's own trouble, waits on the trouble row {w}: trouble waiting on trouble never moves. Fix it, or set it next (gp mechanic queue {game} {row} --status next)."
            ));
            continue;
        }
        let since = r["parked_ms"]
            .as_u64()
            .or_else(|| r["waits_since"].as_u64());
        let how_long = match since {
            Some(t) if now.saturating_sub(t) <= TROUBLE_PARKED_MS => continue,
            Some(t) => format!("for {} h", now.saturating_sub(t) / 3_600_000),
            None => "since a time it doesn't say".to_owned(),
        };
        let why = r["parked"]
            .as_str()
            .or_else(|| r["waits_on"].as_str())
            .unwrap_or("no reason kept");
        out.push(format!(
            "{game}/{row}, a row of the loop's own trouble, has been parked {how_long} ({why}): the loop's trouble is the loop's to fix. Fix it, or set it next (gp mechanic queue {game} {row} --status next)."
        ));
    }
    out
}

/// The rows of game `game`'s quest log `q` parked behind a row of the
/// loop's own trouble not done yet, as `GAME/ROW (waits on W)`: one of
/// `q`'s own, or of `open` (the tools log's open trouble rows).
fn behind_trouble(game: &str, q: &[Value], open: &[String]) -> Vec<String> {
    let open: Vec<&str> = crate::trouble::open(q)
        .iter()
        .filter_map(|r| r["mechanic"].as_str())
        .chain(open.iter().map(String::as_str))
        .collect();
    q.iter()
        .filter(|r| r["status"] != json!("done"))
        .filter_map(|r| {
            let w = waits_on_trouble(r)?;
            let named = w.rsplit('/').next().unwrap_or(w);
            open.contains(&named).then(|| {
                format!(
                    "{game}/{} (waits on {w})",
                    r["mechanic"].as_str().unwrap_or("?")
                )
            })
        })
        .collect()
}

/// The rows about gp against the rows about the games, in all (quest
/// logs and archives): the tools log's against each game's of `games_dir`,
/// with how many of each are open (GitHub issue 197). Rows of gp's work
/// still in a game's quest log count as gp's and are named: gp serve's
/// runner moves them into the tools log, so a count that stays is said
/// (Err, a NOTE line, not a problem).
fn tools_share_line(
    paths: &gp_evidence::Paths,
    games_dir: Option<&std::path::Path>,
) -> Result<String, String> {
    use crate::mechanic::archive::read_archive;
    use crate::mechanic::session::{queue_file, read_queue};
    let tools = crate::trouble::TOOLS_LOG;
    let read = |g: &str| -> (Vec<Value>, Vec<Value>) {
        let q = queue_file(paths, g)
            .map(|f| read_queue(&f))
            .unwrap_or_default();
        (q, read_archive(&paths.home, g))
    };
    let open = |r: &&Value| r["status"] != json!("done");
    let (tq, ta) = read(tools);
    let (mut gp_all, mut gp_open) = (tq.len() + ta.len(), tq.iter().filter(open).count());
    let (mut game_all, mut game_open) = (0usize, 0usize);
    let mut left: Vec<String> = Vec::new();
    for g in crate::roms_cmd::games_dir(games_dir)
        .as_deref()
        .map(crate::next::games_in)
        .unwrap_or_default()
        .into_iter()
        .filter(|g| g != tools)
    {
        let (q, a) = read(&g);
        for r in &q {
            if crate::trouble::is_tools_row(r) {
                gp_all += 1;
                gp_open += usize::from(open(&r));
                left.push(format!("{g}/{}", r["mechanic"].as_str().unwrap_or("?")));
            } else {
                game_all += 1;
                game_open += usize::from(open(&r));
            }
        }
        let gp_archived = a.iter().filter(|r| crate::trouble::is_tools_row(r)).count();
        gp_all += gp_archived;
        game_all += a.len() - gp_archived;
    }
    let all = gp_all + game_all;
    if all == 0 {
        return Ok("Rows: none yet, about gp or the games".to_owned());
    }
    let says = format!(
        "Rows: {gp_all} about gp ({gp_open} open), {game_all} about the games ({game_open} open): {}% of all rows are gp's",
        gp_all * 100 / all
    );
    if left.is_empty() {
        return Ok(format!("{says}; every row of gp's is in the tools log"));
    }
    Err(format!(
        "NOTE     {says}; {} of gp's are still in a game's quest log, which gp serve's runner moves into the tools log: {}",
        left.len(),
        crate::next::cut(&left.join(", "), 400)
    ))
}

/// The workers' usage today and over the last 7 days, split into game
/// rows and gp's tools and trouble rows, against the day's cap
/// (crate::worker_runs::usage_line, GitHub issue 190): a USAGE line, no
/// problem; the cap's hold is the HELD line's.
fn usage_health_line(home: &std::path::Path, r: &gp_mcp::steps::Runner, now: u64) -> String {
    let lines = crate::worker_runs::lines_of(&crate::worker_runs::ledger(home));
    let cap = crate::serve::runner_limits::day_cap(r);
    match crate::worker_runs::usage_line(&lines, now, cap) {
        Ok(l) | Err(l) => format!("USAGE    {l}"),
    }
}

/// The build folders over 5 GB as gp serve's runner last measured them
/// (crate::build_folders::big_folders_line): a FOLDERS line, no problem
/// (the disk under its floor is one of its own); None before a
/// measurement.
fn big_folders_health_line(home: &std::path::Path, now: u64) -> Option<String> {
    crate::build_folders::big_folders_line(home, now).map(|l| format!("FOLDERS  {l}"))
}

/// Whether the workers' builds use the shared compile cache, sccache
/// (crate::build_folders::compile_cache_line), from this process's PATH
/// and environment, which gp serve's workers inherit: an OK line, or a
/// NOTE line saying why not.
fn compile_cache_health_line(home: &std::path::Path) -> String {
    let path = std::env::var_os("PATH");
    let env = |k: &str| std::env::var(k).ok();
    match crate::build_folders::compile_cache_line(home, path.as_deref(), &env) {
        Ok(l) => format!("OK       {l}"),
        Err(l) => format!("NOTE     {l}"),
    }
}

/// The search index's line (crate::index_cmd): OK when it is built from
/// the files as they are, a NOTE when it is stale or missing.
fn search_index_health_line(home: &std::path::Path, games: Option<&std::path::Path>) -> String {
    crate::index_cmd::health_line(home, games)
}

/// How many published builds a port run may be behind before gp loop
/// health says so (issue 176: a game's workers were pinned eight builds
/// back).
const PINNED_BEHIND_MAX: usize = 3;

/// A port run `r` against the published builds: a problem when its gp is
/// more than [`PINNED_BEHIND_MAX`] builds behind (`behind`, how many were
/// published after it; None when that can't be told).
fn pinned_problem(r: &Value, behind: Option<usize>) -> Option<String> {
    let n = behind.filter(|n| *n > PINNED_BEHIND_MAX)?;
    let g = r["game"].as_str().unwrap_or("?");
    let gp = r["gp"].as_str().unwrap_or("?");
    let name = std::path::Path::new(gp)
        .file_name()
        .map_or_else(|| gp.to_owned(), |n| n.to_string_lossy().into_owned());
    Some(format!(
        "{g}'s port run is pinned to {name}, {n} builds behind the published one (more than {PINNED_BEHIND_MAX}): its workers run the tools of then. Move it on: gp loop set --move-on {g}."
    ))
}

/// The worker records in a live state whose process is gone (`alive`
/// says of a pid), as a problem: the runner's count of workers and the
/// processes disagree (issue 176: a run's record said 1 worker while none
/// ran). A record with no pid yet is one being started.
fn worker_count_problem(workers: &[Value], alive: impl Fn(u64) -> bool) -> Option<String> {
    let gone: Vec<String> = workers
        .iter()
        .filter(|w| gp_mcp::steps::LIVE.contains(&w["state"].as_str().unwrap_or("")))
        .filter(|w| w["pid"].as_u64().is_some_and(|p| !alive(p)))
        .map(|w| {
            format!(
                "{} ({}, pid {})",
                w["step"]["id"].as_str().unwrap_or("?"),
                w["state"].as_str().unwrap_or("?"),
                w["pid"].as_u64().unwrap_or(0)
            )
        })
        .collect();
    if gone.is_empty() {
        return None;
    }
    Some(format!(
        "{} worker record(s) say at work with no process running: {}. The runner counts workers its processes don't have; gp serve's runner settles such records as it starts, so restart it on the published build if they stay.",
        gone.len(),
        gone.join(", ")
    ))
}

/// How far `of` is from `base` in `repo`: commits it has that `base`
/// lacks, and commits `base` has that it lacks. None when git can't say.
fn ahead_behind(repo: &std::path::Path, of: &str, base: &str) -> Option<(usize, usize)> {
    let out = crate::git::git(
        repo,
        &[
            "rev-list",
            "--left-right",
            "--count",
            &format!("{of}...{base}"),
        ],
    )
    .ok()?;
    let mut it = out.split_whitespace().map(str::parse::<usize>);
    Some((it.next()?.ok()?, it.next()?.ok()?))
}

/// Whether every file that differs between `a` and `b` in `repo` is
/// words (a .md file, or under docs/): a build behind by those alone is
/// the same gp.
fn words_only(repo: &std::path::Path, a: &str, b: &str) -> bool {
    crate::git::git(repo, &["diff", "--name-only", a, b]).is_ok_and(|files| {
        files
            .lines()
            .map(str::trim)
            .filter(|f| !f.is_empty())
            .all(|f| f.ends_with(".md") || f.starts_with("docs/"))
    })
}

/// Repo `name` at `repo` against origin/main, one line: its local main, its
/// `work` branch (the owner's line, pushed to main) and, for gameprinter,
/// the published gp (`published`, its commit), each ahead of or behind
/// origin/main as it was last fetched. A PROBLEM on any drift: local main
/// ahead or behind, work holding commits origin/main lacks (nothing lands
/// on a side branch), or the published gp ahead, or behind by more than
/// words (issue 171: on 2026-12-05 local main was 2 ahead and 8 behind,
/// and health compared with local main only). With `release`, the release
/// worktree (`$GP_HOME/work/release-main`, crate::release_tree) too: its
/// HEAD ahead or behind origin/main, or changes not committed, is drift
/// (issue 289, the line of 171's acceptance that named it). None when the
/// repo has no origin/main.
fn drift_line(
    name: &str,
    repo: &std::path::Path,
    published: Option<&str>,
    release: Option<&std::path::Path>,
) -> Option<Result<String, String>> {
    let git = |args: &[&str]| crate::git::git(repo, args).ok();
    let origin = git(&["rev-parse", "--verify", "-q", "refs/remotes/origin/main"])?;
    let at = &origin[..origin.len().min(12)];
    let mut said: Vec<String> = Vec::new();
    let mut drift = false;
    if git(&["rev-parse", "--verify", "-q", "refs/heads/main"]).is_some()
        && let Some((a, b)) = ahead_behind(repo, "refs/heads/main", &origin)
    {
        drift |= a > 0 || b > 0;
        said.push(match (a, b) {
            (0, 0) => "local main is origin/main".to_owned(),
            (a, 0) => format!("local main is {a} ahead"),
            (0, b) => format!("local main is {b} behind"),
            (a, b) => format!("local main is {a} ahead and {b} behind"),
        });
    }
    if git(&["rev-parse", "--verify", "-q", "refs/heads/work"]).is_some()
        && let Some((a, _)) = ahead_behind(repo, "refs/heads/work", &origin)
    {
        drift |= a > 0;
        said.push(if a > 0 {
            format!("work has {a} commit(s) origin/main lacks")
        } else {
            "work holds nothing origin/main lacks".to_owned()
        });
    }
    if let Some(p) = published {
        let p = &p[..p.len().min(12)];
        match ahead_behind(repo, p, &origin) {
            Some((0, 0)) => said.push(format!("the published gp {p} is origin/main")),
            Some((0, b)) if words_only(repo, p, &origin) => {
                said.push(format!("the published gp {p} is {b} behind by words alone"));
            }
            Some((a, b)) => {
                drift = true;
                said.push(match (a, b) {
                    (a, 0) => format!("the published gp {p} is {a} ahead"),
                    (0, b) => format!("the published gp {p} is {b} behind"),
                    (a, b) => format!("the published gp {p} is {a} ahead and {b} behind"),
                });
            }
            None => {
                drift = true;
                said.push(format!(
                    "the published gp {p} is of a commit this checkout doesn't have"
                ));
            }
        }
    }
    if let Some(r) = release {
        let (line, drifts) = release_drift(r, &origin);
        drift |= drifts;
        said.push(line);
    }
    if said.is_empty() {
        return None;
    }
    let words = format!("{name} against origin/main ({at}): {}", said.join("; "));
    Some(if drift {
        Err(format!(
            "{words}. One line lands work: the work branch, pushed to main. Push what is ahead and bring in what is behind{}.",
            if published.is_some() {
                ", then publish gp from it (gp self publish)"
            } else {
                ""
            }
        ))
    } else {
        Ok(words)
    })
}

/// The release worktree `r` against `origin` (a commit), in words, and
/// whether it drifts: its HEAD (its branch named) ahead or behind, or
/// files changed and not committed.
fn release_drift(r: &std::path::Path, origin: &str) -> (String, bool) {
    let git = |args: &[&str]| crate::git::git(r, args).ok();
    let what = format!("the release worktree {}", r.display());
    let Some(branch) = git(&["rev-parse", "--abbrev-ref", "HEAD"]) else {
        return (format!("{what} isn't a git checkout git can read"), true);
    };
    let on = if branch == "HEAD" {
        "a detached HEAD".to_owned()
    } else {
        branch
    };
    let mut parts = Vec::new();
    let mut drift = false;
    match ahead_behind(r, "HEAD", origin) {
        Some((0, 0)) => parts.push(format!("its {on} is origin/main")),
        Some((a, b)) => {
            drift = true;
            parts.push(match (a, b) {
                (a, 0) => format!("its {on} is {a} ahead"),
                (0, b) => format!("its {on} is {b} behind"),
                (a, b) => format!("its {on} is {a} ahead and {b} behind"),
            });
        }
        None => {
            drift = true;
            parts.push(format!("its {on} can't be compared with origin/main"));
        }
    }
    let changed = git(&["status", "--porcelain"]).map(|s| s.lines().count());
    match changed {
        Some(0) => parts.push("clean".to_owned()),
        Some(n) => {
            drift = true;
            parts.push(format!("dirty ({n} file(s) changed)"));
        }
        None => {
            drift = true;
            parts.push("its status can't be read".to_owned());
        }
    }
    (format!("{what}: {}", parts.join(", ")), drift)
}

/// Two or more gp serve on one home (one-serve-per-home), as a problem's
/// words: each has a runner, and two start workers on the same steps and
/// run a YES twice. `servers` is each live one's pid and port.
fn servers_problem(servers: &[(u64, Option<u64>)]) -> Option<String> {
    if servers.len() < 2 {
        return None;
    }
    let each: Vec<String> = servers
        .iter()
        .map(|(pid, port)| match port {
            Some(p) => format!("{pid} on port {p}"),
            None => pid.to_string(),
        })
        .collect();
    Some(format!(
        "{} gp serve run for this home ({}): each has a runner, and two start workers on the same steps and run a YES twice (a second runner once landed a card on a worker's branch). Stop all but one (kill PID); gp serve refuses to start beside another.",
        servers.len(),
        each.join(", ")
    ))
}

/// What is wrong with the games checkout gp serve `pid` serves (`games`,
/// from its own file), as a problem's words; None when nothing is. A
/// folder that holds no game, a worker's worktree, or another folder than
/// `expected` (the checkout this health was pointed at) gives the page the
/// wrong games and themes: a serve started away from the games checkout
/// once showed an empty theme menu.
fn serve_games_problem(
    pid: u64,
    games: &std::path::Path,
    expected: Option<&std::path::Path>,
    home: &std::path::Path,
) -> Option<String> {
    let canon = |p: &std::path::Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let fix = expected.map_or_else(
        || "--games set to the games checkout (or GP_GAMES_DIR)".to_owned(),
        |e| format!("--games {}", e.display()),
    );
    // A game by the one test every reader of the checkout uses, a game made
    // here with no roms.toml among them (GitHub issue 372).
    if crate::next::games_in(games).is_empty() {
        return Some(format!(
            "gp serve {pid} serves the games in {}, which holds no game (no folder with a package.toml or a model): its page has no games and no themes to pick. Restart it with {fix}.",
            games.display()
        ));
    }
    let g = canon(games);
    if g.starts_with(canon(&gp_mcp::steps::loop_dir(home).join("trees"))) {
        return Some(format!(
            "gp serve {pid} serves the games in {}, a loop worker's worktree, not the person's games checkout. Restart it with {fix}.",
            games.display()
        ));
    }
    if let Some(e) = expected
        && canon(e) != g
    {
        return Some(format!(
            "gp serve {pid} serves the games in {}, not the games checkout {} (--games or GP_GAMES_DIR): its page shows that folder's games and themes. Restart it with {fix}.",
            games.display(),
            e.display()
        ));
    }
    None
}

fn checks(paths: &gp_evidence::Paths, games_dir: Option<&std::path::Path>) -> Value {
    use std::fs;
    use std::time::UNIX_EPOCH;
    let home = &paths.home;
    let now = gp_mcp::asks::now_ms();
    let mut lines: Vec<String> = Vec::new();
    let mut problems = 0u64;
    let ok = |l: &mut Vec<String>, s: String| l.push(format!("OK       {s}"));
    let bad = |l: &mut Vec<String>, n: &mut u64, s: String| {
        *n += 1;
        l.push(format!("PROBLEM  {s}"));
    };
    // The servers: each heartbeat's process alive, fresh, and started after
    // the published gp was written (else it runs an older build).
    // The published gp ($GP_HOME/bin/gp, what the gates publish).
    let published = fs::metadata(home.join("bin").join("gp"))
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64);
    let dir = gp_mcp::steps::loop_dir(home);
    let mut live = 0;
    // Each live server's pid and port, and the games checkout it is held
    // to: the one this health was pointed at (--games, else GP_GAMES_DIR),
    // unless that is a worker's own worktree (a game step's GP_GAMES_DIR).
    let mut servers: Vec<(u64, Option<u64>)> = Vec::new();
    let trees = std::fs::canonicalize(dir.join("trees")).unwrap_or_else(|_| dir.join("trees"));
    let expected_games = games_dir
        .map(std::path::Path::to_path_buf)
        .or_else(|| {
            std::env::var_os("GP_GAMES_DIR")
                .filter(|v| !v.is_empty())
                .map(std::path::PathBuf::from)
        })
        .filter(|g| {
            !std::fs::canonicalize(g)
                .unwrap_or_else(|_| g.clone())
                .starts_with(&trees)
        });
    for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
        if !gp_mcp::steps::is_beat_name(&e.file_name().to_string_lossy()) {
            continue;
        }
        let Some(b) = fs::read(e.path())
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        else {
            continue;
        };
        let pid = b["pid"].as_u64().unwrap_or(0);
        let at_ms = b["at_ms"].as_u64().unwrap_or(0);
        // A pid given again to a newer process isn't the server that beat
        // (gp serve 52176's heartbeat, hours old, read as a stuck runner).
        if !gp_mcp::proc::alive_since(pid, at_ms) {
            continue;
        }
        live += 1;
        let age = now.saturating_sub(at_ms) / 1000;
        let started_ms = gp_mcp::proc::started_ms(pid).unwrap_or(0);
        let started = if started_ms > 0 {
            format!("{} s ago", now.saturating_sub(started_ms) / 1000)
        } else {
            "at a time ps doesn't say".to_owned()
        };
        // The server's own file (serve/reload.rs): a server that moved
        // onto a new gp keeps its pid and ps start time, so its start is
        // the file's; while it waits to move, the file says what for.
        let own: Value = fs::read(crate::serve::reload::file(home, pid as u32))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or(Value::Null);
        let started_ms = own["started_ms"].as_u64().unwrap_or(started_ms);
        servers.push((pid, own["port"].as_u64()));
        if let Some(g) = own["games"].as_str()
            && let Some(p) = serve_games_problem(
                pid,
                std::path::Path::new(g),
                expected_games.as_deref(),
                home,
            )
        {
            bad(&mut lines, &mut problems, p);
        }
        if age > 30 {
            bad(
                &mut lines,
                &mut problems,
                format!("gp serve {pid}: its runner last looked {age} s ago (stuck?). Restart it."),
            );
        } else if let Some(says) = own["moving"]["says"].as_str() {
            ok(&mut lines, format!("gp serve {pid}: {says}"));
        } else if started_ms > 0 && published > started_ms + 1000 {
            bad(
                &mut lines,
                &mut problems,
                format!(
                    "gp serve {pid} runs an older gp than the one published (started {started}). Restart it on the published build."
                ),
            );
        } else {
            let on = own["build"].as_str().map_or_else(
                || "the published build".to_owned(),
                |b| serve_build_words(std::path::Path::new(b), &home.join("bin").join("gp")),
            );
            ok(
                &mut lines,
                format!(
                    "gp serve {pid}: answering, on {on}{}",
                    if b["agent"] == json!(true) && b["command"].is_null() {
                        // A server from before 2026-12-05 doesn't say which.
                        ", worker command set".to_owned()
                    } else if b["agent"] == json!(true) {
                        format!(
                            ", workers start with `{}`{}, signed in as {}",
                            b["command"].as_str().unwrap_or("?"),
                            if b["from_loop_toml"] == json!(true) {
                                " (loop.toml)"
                            } else {
                                ""
                            },
                            b["account"].as_str().map_or_else(
                                || "claude's default account".to_owned(),
                                |a| format!("CLAUDE_CONFIG_DIR={a}")
                            )
                        )
                    } else {
                        ", no worker command".to_owned()
                    }
                ),
            );
        }
        // A worker couldn't sign in: one line saying to sign in, in place
        // of a trouble row a step (issue 135).
        if let Some(f) = crate::serve::runner_limits::sign_in_failure(home) {
            bad(
                &mut lines,
                &mut problems,
                format!(
                    "{}. Its last words: {}",
                    crate::serve::runner_limits::sign_in_words(&f),
                    f["said"].as_str().unwrap_or("none")
                ),
            );
        }
        // Its start line said "the editor isn't built" (a server from
        // before this has no `editor` in its file at all).
        if own.get("editor").is_some_and(Value::is_null) {
            bad(
                &mut lines,
                &mut problems,
                format!(
                    "gp serve {pid} serves no editor: it found no editor/dist, in the published gp's page files or the checkout. Restart it once the published gp has its page's files."
                ),
            );
        }
    }
    // The person's agents' gp mcp servers (gp_mcp::follow): one on an
    // older gp than the published one, with its pid and start, a problem
    // when it won't move onto it at its next call.
    for l in gp_mcp::follow::health(home, now) {
        match l {
            Ok(l) => ok(&mut lines, l),
            Err(p) => bad(&mut lines, &mut problems, p),
        }
    }
    // The page's files published beside the gp (crate::publish), which gp
    // serve serves the page from.
    if let Some(p) = published_pages_problem(&home.join("bin").join("gp")) {
        bad(&mut lines, &mut problems, p);
    }
    // Each game page's scripts: one the checkout's preview.js imports
    // that neither the checkout nor the game's preview build has.
    if let Some(repo) = own_checkout(None) {
        let said = crate::mechanic::live::page_problems(paths, &repo);
        if said.is_empty() {
            ok(
                &mut lines,
                "Every script the checkout's preview.js imports is in the checkout or each game's preview build".to_owned(),
            );
        }
        for p in said {
            bad(&mut lines, &mut problems, p);
        }
    }
    // The published gp against main's tip, in the checkout gp was built
    // from (it shares the repo's branches).
    if let Some(repo) = crate::repo::built().filter(|r| r.join(".git").exists()) {
        match published_against(&home.join("bin").join("gp"), &repo, "main") {
            Some(Ok(l)) => ok(&mut lines, l),
            Some(Err(p)) => bad(&mut lines, &mut problems, p),
            None => {}
        }
    }
    // One line a repo: the published gp (gameprinter's), local main and the
    // work branch against origin/main, a PROBLEM on drift (issue 171).
    if let Some(repo) = crate::repo::built().filter(|r| r.join(".git").exists()) {
        let published = fs::canonicalize(home.join("bin").join("gp"))
            .ok()
            .and_then(|p| {
                p.file_name()?
                    .to_str()?
                    .strip_prefix("gp-")
                    .map(str::to_owned)
            });
        // The release worktree's main too, when it is there (issue 289).
        let release = crate::release_tree::dir(home);
        let release = release.join(".git").exists().then_some(release.as_path());
        match drift_line("gameprinter", &repo, published.as_deref(), release) {
            Some(Ok(l)) => ok(&mut lines, l),
            Some(Err(p)) => bad(&mut lines, &mut problems, p),
            None => {}
        }
    }
    if let Some(g) = crate::roms_cmd::games_dir(games_dir).filter(|g| g.join(".git").exists()) {
        match drift_line("games", &g, None, None) {
            Some(Ok(l)) => ok(&mut lines, l),
            Some(Err(p)) => bad(&mut lines, &mut problems, p),
            None => {}
        }
    }
    crate::github_checks::refresh_behind(home, crate::github_checks::repos(games_dir));
    // GitHub's checks of main (check-web's browser checks run nowhere else),
    // gameprinter's and the games repo's: the last reads kept, a failure a
    // problem with its FAIL line under it, a run queued for over an hour a
    // problem naming the job that waits.
    for l in crate::github_checks::health_lines(home, now) {
        match l {
            Ok(l) => lines.push(l),
            Err((p, under)) => {
                bad(&mut lines, &mut problems, p);
                lines.extend(under);
            }
        }
    }
    if let Some(p) = servers_problem(&servers) {
        bad(&mut lines, &mut problems, p);
    }
    // gp serve's last move onto a published build, when it failed and that
    // build is still the published one (serve/reload.rs).
    if let Some(p) = fs::read(crate::serve::reload::move_failed_file(home))
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|rec| {
            let published = fs::canonicalize(home.join("bin").join("gp")).ok();
            crate::serve::reload::move_failed_problem(&rec, published.as_deref())
        })
    {
        bad(&mut lines, &mut problems, p);
    }
    if live == 0 {
        bad(&mut lines, &mut problems, "No gp serve runs for this home: start one (gp serve --port 7796 --games DIR --clip-agent claude).".into());
    }
    let s = gp_mcp::steps::settings(home);
    if s.runner.on {
        ok(
            &mut lines,
            format!(
                "Runner on, at most {} workers{}",
                s.runner.max_workers,
                if s.games.is_empty() {
                    String::new()
                } else {
                    format!(", games {}", s.games.join(", "))
                }
            ),
        );
    } else {
        bad(
            &mut lines,
            &mut problems,
            "The runner is off: gp loop set --runner on.".into(),
        );
    }
    if let Some(t) = hold_text(&s) {
        lines.push(format!("HELD     {t}"));
    }
    // The day's spend cap, the load ceiling and the disk under its floor
    // (serve/runner_limits.rs): a hold, said, not a problem to file. The
    // disk under the floor is a problem of its own, below.
    if s.runner.on
        && let Some(why) = crate::serve::runner_limits::held_now(home)
    {
        lines.push(crate::serve::runner_limits::health_line(&why));
    }
    lines.push(usage_health_line(home, &s.runner, now));
    if s.runner.max_workers == 0 {
        bad(
            &mut lines,
            &mut problems,
            "The runner may start no worker (max 0): gp loop set --max-workers 1 or more.".into(),
        );
    }
    if let Some(h) = crate::wrong::halt(home) {
        bad(
            &mut lines,
            &mut problems,
            format!(
                "The loop is halted: {}",
                crate::wrong::halted_json(&h)["says"].as_str().unwrap_or("")
            ),
        );
    }
    // The yes cards: taken within a minute, and none failing.
    let mut waiting = 0;
    let cards = gp_mcp::asks::all(home);
    for a in &cards {
        match yes_card_line(a, now) {
            Some(Ok(l)) => ok(&mut lines, l),
            Some(Err(p)) => bad(&mut lines, &mut problems, p),
            None => {}
        }
        if let Some(p) = failed_card_problem(a, now).filter(|_| !asked_again(a, &cards)) {
            bad(&mut lines, &mut problems, p);
        }
        if gp_mcp::asks::is_open(a, now) {
            waiting += 1;
        }
    }
    // Rows marked working with no live worker on them.
    let workers = gp_mcp::steps::workers(home);
    let held: std::collections::BTreeSet<String> = workers
        .iter()
        .filter(|w| gp_mcp::steps::holds(w))
        .flat_map(|w| w["step"]["touches"].as_array().cloned().unwrap_or_default())
        .filter_map(|t| t.as_str().map(str::to_owned))
        .collect();
    let games = crate::roms_cmd::games_dir(games_dir);
    let mut asking = Vec::new();
    // Rows parked behind a row of the loop's own trouble: no IDLE while any
    // is (issue 176).
    let mut behind = Vec::new();
    let (mut no_target, mut no_measure) = (0usize, Vec::<String>::new());
    // The tools log's rows (crate::trouble::TOOLS_LOG): its trouble rows
    // parked too long, and the names of those open, which game rows may
    // wait on.
    let tools_q = crate::trouble::tools_log_file(paths)
        .map(|f| crate::mechanic::session::read_queue(&f))
        .unwrap_or_default();
    for p in trouble_parked_problems(crate::trouble::TOOLS_LOG, &tools_q, now) {
        bad(&mut lines, &mut problems, p);
    }
    let open_trouble: Vec<String> = crate::trouble::open(&tools_q)
        .iter()
        .filter_map(|r| r["mechanic"].as_str().map(str::to_owned))
        .collect();
    behind.extend(behind_trouble(
        crate::trouble::TOOLS_LOG,
        &tools_q,
        &open_trouble,
    ));
    match tools_share_line(paths, games_dir) {
        Ok(l) => ok(&mut lines, l),
        Err(l) => lines.push(l),
    }
    for g in games
        .as_deref()
        .map(crate::next::games_in)
        .unwrap_or_default()
    {
        if !(s.games.is_empty() || s.games.contains(&g)) {
            continue;
        }
        let Ok(f) = crate::mechanic::session::queue_file(paths, &g) else {
            continue;
        };
        let q = crate::mechanic::session::read_queue(&f);
        for p in trouble_parked_problems(&g, &q, now) {
            bad(&mut lines, &mut problems, p);
        }
        behind.extend(behind_trouble(&g, &q, &open_trouble));
        for r in q {
            let row = r["mechanic"].as_str().unwrap_or("");
            // A held game's game row waits for the owner, not a worker.
            let waits = s.held(&g) && r["repo"] != json!("tools");
            if r["status"] == json!("agent working")
                && !waits
                && !crate::steps::taken_by_hand(&r)
                && !held.contains(&format!("row:{g}/{row}"))
            {
                bad(
                    &mut lines,
                    &mut problems,
                    format!(
                        "{g}/{row} is marked agent working, and no worker is on it: set it from its last worker's report."
                    ),
                );
            }
            if r["status"] == json!("asking you") {
                asking.push(format!("{g}/{row}"));
            }
            // Open rows with no target, and of those the ones with no
            // words for a measure either, which get no worker (issue 55).
            if r["status"] != json!("done") && !waits {
                if !r["target"].as_str().is_some_and(|t| !t.trim().is_empty()) {
                    no_target += 1;
                }
                if crate::steps::no_measure(&r) {
                    no_measure.push(format!("{g}/{row}"));
                }
            }
        }
        // Every clip at the bars on gp serve's kept scores: a game is
        // published only when they all are, so a clip short of them is work
        // the loop has, whatever its row's status says. No score kept: not
        // known, and not said.
        if let Some(d) = games.as_deref()
            && let Some((p, more)) = short_clips_problem(paths, d, &g)
        {
            bad(&mut lines, &mut problems, p);
            lines.extend(more);
        }
        // The games checkout clean: a landing whose patch changes a file
        // the checkout has changed waits (gate::landing_note).
        if let Some(d) = games.as_deref() {
            let out = std::process::Command::new("git")
                .args(["status", "--porcelain", "--", &g])
                .current_dir(d)
                .output()
                .ok()
                .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
                .unwrap_or_default();
            for (problem, line) in checkout_says(&g, &out) {
                if problem {
                    bad(&mut lines, &mut problems, line);
                } else if line.starts_with(' ') {
                    lines.push(line);
                } else {
                    ok(&mut lines, line);
                }
            }
        }
    }
    if let Some(l) = measure_line(no_target, &no_measure, s.runner.measure_required) {
        lines.push(l);
    }
    // Each game's port run, on the gp it started on (crate::port_run),
    // with its workers at work now, and a problem when its gp is too many
    // builds behind the published one.
    for r in crate::port_run::all(home) {
        ok(&mut lines, crate::port_run::says(home, &r, &workers));
        let newer = r["gp"]
            .as_str()
            .and_then(|gp| crate::publish::builds_after(home, std::path::Path::new(gp)));
        if let Some(p) = pinned_problem(&r, newer) {
            bad(&mut lines, &mut problems, p);
        }
    }
    if let Some(p) = worker_count_problem(&workers, gp_mcp::proc::alive) {
        bad(&mut lines, &mut problems, p);
    }
    // Free disk on the home's and the checkout's volume against the floor,
    // and under it the largest build folders (crate::build_folders): the
    // workers' builds fill it (loop-cleans-its-builds), and so do the
    // targets of agents' worktrees (GitHub issue 120). A test's home in
    // the temp folder has no checkout or gate of its own.
    let (checkout, gate_home) = if crate::trouble::live_home(home) {
        (own_checkout(None), crate::builds::old_gate_home())
    } else {
        (None, None)
    };
    match crate::build_folders::health(
        home,
        checkout.as_deref(),
        gate_home.as_deref(),
        crate::build_folders::floor_bytes(home),
        crate::build_folders::SIZE_LIMIT,
        &crate::build_folders::volume,
    ) {
        Some(Ok(l)) => ok(&mut lines, l),
        Some(Err(l)) => bad(&mut lines, &mut problems, l),
        None => {}
    }
    // The build folders over 5 GB, with owner and last build, as gp
    // serve's runner last measured them (GitHub issue 191).
    if let Some(l) = big_folders_health_line(home, now) {
        lines.push(l);
    }
    // Whether the workers' builds share compiled crates through sccache
    // (GitHub issue 166): a NOTE when they don't, no problem.
    lines.push(compile_cache_health_line(home));
    // Whether the search index is built from the files as they are
    // (GitHub issue 216): a NOTE when stale, no problem.
    lines.push(search_index_health_line(home, games_dir));
    // The workers' trees and branches left (crate::trees): the runner
    // removes each once its row closes or its card settles.
    match crate::trees::health_line(home, &tree_repos(home, games_dir)) {
        Ok(l) => ok(&mut lines, l),
        Err(l) => bad(&mut lines, &mut problems, l),
    }
    // The in-progress branch of gameprinter, and a landing on main while
    // it is set (crate::in_progress).
    let tool_repo = crate::repo::built().filter(|r| r.join(".git").exists());
    // Each tools worker's branch holding commits main lacks: nothing
    // merges one by itself since the tool gate went (issue 276), so the
    // person's agent merges or drops it. A test's home has no checkout.
    if crate::trouble::live_home(home)
        && let Some(r) = tool_repo.as_deref()
    {
        let tools = crate::serve::runner::tools_checkout(r);
        let at_work = |id: &str| {
            workers
                .iter()
                .any(|w| w["step"]["id"] == json!(id) && gp_mcp::steps::holds(w))
        };
        let left = crate::trees::unmerged(home, &tools, at_work);
        for l in crate::trees::unmerged_lines(&tools, &left) {
            bad(&mut lines, &mut problems, l);
        }
    }
    match crate::in_progress::health_line(home, tool_repo.as_deref()) {
        Some(Ok(l)) => ok(&mut lines, l),
        Some(Err(l)) => bad(&mut lines, &mut problems, l),
        None => {}
    }
    // Each game's scoreboard, as gp serve last measured it.
    if let Some(d) = games.as_deref() {
        for g in crate::next::games_in(d) {
            if (s.games.is_empty() || s.games.contains(&g))
                && let Some(b) = crate::scoreboard::board(home, d, &g)
            {
                lines.extend(crate::scoreboard::text(&b));
            }
        }
    }
    // How the workers of the last day ended, each ending its own state.
    if let Some(l) = ended_line(&workers, now) {
        lines.push(l);
    }
    // The open quest-log items, by the runner's own notion of open and
    // taken (serve/runner.rs, standing): one no worker has held for over
    // OPEN_UNHELD_MS is a problem naming the card and why.
    let open: Vec<Value> = if crate::wrong::halt(home).is_some() {
        Vec::new()
    } else {
        steps_json(paths, games_dir)["open"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    };
    let unheld = open_unheld(
        &open,
        &workers,
        &s.runner,
        || {
            s.runner
                .on
                .then(|| crate::serve::runner_limits::held_now(home))
                .flatten()
        },
        || crate::worker_runs::lines_of(&crate::worker_runs::ledger(home)),
        now,
    );
    for p in &unheld.problems {
        bad(&mut lines, &mut problems, p.clone());
    }
    if let Some(l) = queued_line(&unheld) {
        lines.push(l);
    }
    lines.extend(left_lines(&unheld));
    // The runner is on and pointed at a game with no ROM by name, with no
    // row of it open: it takes none that comes.
    for g in s.games.iter().filter(|_| s.runner.on) {
        let its = format!("{g}/");
        if !unheld.left.iter().any(|(row, _)| row.starts_with(&its))
            && let Some(why) = crate::steps::runner_leaves(&s.runner, games.as_deref(), g)
        {
            lines.push(format!(
                "NO ROM   The loop is set to work on {g} (gp loop set --games), but {why}."
            ));
        }
    }
    let at_work = workers.iter().filter(|w| gp_mcp::steps::holds(w)).count();
    if at_work > 0 {
        ok(&mut lines, format!("{at_work} worker(s) at work"));
    } else if !unheld.open.is_empty() {
        lines.push(format!(
            "OPEN     No worker at work, and {} item(s) are open: {}",
            unheld.open.len(),
            unheld.open.join(", ")
        ));
    } else if !behind.is_empty() {
        lines.push(format!(
            "PARKED   No worker at work, and {} row(s) are parked behind rows of the loop's own trouble: {}",
            behind.len(),
            behind.join(", ")
        ));
    } else if waiting > 0 || !asking.is_empty() {
        lines.push(format!("IDLE     No worker at work: the loop waits on the person ({waiting} card(s), rows asking: {})", if asking.is_empty() { "none".to_owned() } else { asking.join(", ") }));
    } else {
        lines.push("IDLE     No worker at work and nothing waits on the person: the quest log has no open item".into());
    }
    // The page's staged theme copies behind the games checkout (GitHub
    // issue 264): the page plays the copy, not what was committed since.
    for b in crate::theme_look::restage::behind(paths, None) {
        bad(&mut lines, &mut problems, b.words());
    }
    json!({"lines": lines, "problems": problems})
}

/// Whether the loop's runner takes row `row` of `game`, and if not why, in
/// words (`gp mechanic queue` prints it on filing). It asks what the
/// runner asks: the row open by crate::steps::row_open, its step among
/// [`steps_json`]'s open ones, and where that stands
/// (crate::serve::runner::standing).
pub(crate) fn runner_takes(
    paths: &gp_evidence::Paths,
    games: Option<&std::path::Path>,
    game: &str,
    row: &str,
) -> String {
    use crate::serve::runner::{Standing, standing};
    let home = &paths.home;
    let s = gp_mcp::steps::settings(home);
    let r = crate::mechanic::session::queue_file(paths, game)
        .map(|f| crate::mechanic::session::read_queue(&f))
        .unwrap_or_default()
        .into_iter()
        .find(|r| r["mechanic"] == json!(row));
    let Some(r) = r else {
        return format!("won't take it: {game} has no row {row}");
    };
    if let Err(why) = crate::steps::row_open(
        &s,
        game,
        &r,
        || crate::steps::talk_of(paths, game, row).0,
        || crate::mechanic::session::card_in_play(&paths.home, game, row),
    ) {
        return format!("won't take it: {why}.");
    }
    if let Some(h) = crate::wrong::halt(home) {
        return format!(
            "won't take it: the loop is halted ({}).",
            crate::wrong::halted_json(&h)["says"].as_str().unwrap_or("")
        );
    }
    let open: Vec<Value> = steps_json(paths, games)["open"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let touch = json!(format!("row:{game}/{row}"));
    if !open
        .iter()
        .any(|st| st["touches"].as_array().is_some_and(|t| t.contains(&touch)))
    {
        return "won't take it now: an open step of the game's engine touches what it claims, so the row's step waits for it (gp loop steps).".to_string();
    }
    let workers = gp_mcp::steps::workers(home);
    let none = std::collections::BTreeSet::new();
    let leaves = open
        .iter()
        .filter(|st| st["touches"].as_array().is_some_and(|t| t.contains(&touch)))
        .find_map(|st| st["no_worker"].as_str());
    let st = standing(
        &open,
        || crate::serve::runner_limits::held_now(home),
        || crate::worker_runs::lines_of(&crate::worker_runs::ledger(home)),
        &s.runner,
        &workers,
        &none,
        gp_mcp::asks::now_ms(),
    )
    .into_iter()
    .find(|(st, _)| st["touches"].as_array().is_some_and(|t| t.contains(&touch)))
    .map(|(_, x)| x);
    let says = match st {
        Some(Standing::AtWork) => "a worker is on it".to_owned(),
        Some(_) if leaves.is_some() => format!("won't take it: {}", leaves.unwrap_or("")),
        Some(_) if !s.runner.on => {
            "won't take it: the runner is off (gp loop set --runner on)".to_owned()
        }
        Some(Standing::Starts) => "takes it on its next look".to_owned(),
        Some(Standing::Queued(max)) => {
            format!("takes it once a worker slot frees: the runner's {max} are full")
        }
        Some(Standing::Resting(why)) => format!("won't take it yet: {why}"),
        Some(Standing::Not(why)) => format!("won't take it now: {why}"),
        None => "won't take it: its step isn't the agent's".to_owned(),
    };
    format!("{says}.")
}

/// How long an open quest-log item may stand with no worker holding it
/// before gp loop health calls it a problem.
pub(crate) const OPEN_UNHELD_MS: u64 = 10 * 60 * 1000;

/// The open quest-log items in gp loop health's words ([`open_unheld`]).
#[derive(Debug, Default)]
pub(crate) struct Unheld {
    /// Each open item no worker holds, as GAME/ROW.
    pub open: Vec<String>,
    /// A problem line for each of them unheld past [`OPEN_UNHELD_MS`].
    pub problems: Vec<String>,
    /// Those of them that wait only for a worker slot, as GAME/ROW, and the
    /// runner's slots: no problem, however long they have waited.
    pub queued: Vec<String>,
    pub slots: usize,
    /// Those of a game with no ROM, as GAME/ROW, and why they get no worker
    /// (crate::steps::runner_leaves): no problem.
    pub left: Vec<(String, String)>,
}

/// The open quest-log items of `open` (crate::loop_cmd::steps_json's) and
/// where each stands with the runner (crate::serve::runner::standing, the
/// same call the runner's look starts workers by): each that no live
/// worker holds is open, and one unheld for over [`OPEN_UNHELD_MS`],
/// counted from its row's last change or the end of its last worker, is a
/// problem naming the row and why no worker took it.
pub(crate) fn open_unheld(
    open: &[Value],
    workers: &[Value],
    runner: &gp_mcp::steps::Runner,
    held: impl FnOnce() -> Option<String>,
    ledger: impl FnOnce() -> Vec<Value>,
    now: u64,
) -> Unheld {
    use crate::serve::runner::{Standing, standing};
    let mut out = Unheld::default();
    let none = std::collections::BTreeSet::new();
    for (s, st) in standing(open, held, ledger, runner, workers, &none, now) {
        if st == Standing::AtWork {
            continue;
        }
        let row = s["touches"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .find(|t| t.starts_with("row:"))
            .map(str::to_owned);
        let name = row
            .as_deref()
            .and_then(|r| r.strip_prefix("row:"))
            .unwrap_or_else(|| s["id"].as_str().unwrap_or("a step"))
            .to_owned();
        // Unheld since the row's last change, or the end of the last
        // worker on its row, whichever is later.
        let ended = workers
            .iter()
            .filter(|w| {
                row.as_ref().is_some_and(|r| {
                    w["step"]["touches"]
                        .as_array()
                        .is_some_and(|t| t.iter().any(|t| t.as_str() == Some(r)))
                }) || w["step"]["id"] == s["id"]
            })
            .filter_map(|w| w["last_ms"].as_u64().or_else(|| w["started_ms"].as_u64()))
            .max()
            .unwrap_or(0);
        let since = s["since_ms"].as_u64().unwrap_or(0).max(ended);
        let unheld = now.saturating_sub(since);
        out.open.push(name.clone());
        // Of a game the runner leaves to the person's playing: no fault.
        if let Some(why) = s["no_worker"].as_str() {
            out.left.push((name, why.to_owned()));
            continue;
        }
        // Waiting its turn for a slot is the runner at work, not a fault.
        if let Standing::Queued(max) = st {
            out.queued.push(name);
            out.slots = max;
            continue;
        }
        // Resting after its last worker: the runner takes it once the wait
        // is over, so health counts it as open, no problem.
        if let Standing::Resting(_) = st {
            continue;
        }
        if unheld <= OPEN_UNHELD_MS {
            continue;
        }
        let why = match st {
            Standing::Not(why) => why,
            _ if !runner.on => "the runner is off (gp loop set --runner on)".into(),
            _ => "the runner's look would start it, yet none did: is a gp serve's runner looking, with a worker command set?".into(),
        };
        let status = s["status"]
            .as_str()
            .filter(|t| !t.is_empty())
            .unwrap_or("open");
        out.problems.push(format!(
            "{name} is {status} and no worker has held it for {} min: {why}.",
            unheld / 60_000
        ));
    }
    out
}

/// gp loop health's line for the open items that wait only for a worker
/// slot ([`Unheld::queued`]), None when none does. It is no PROBLEM, so
/// the trouble finder files no row for it.
fn queued_line(u: &Unheld) -> Option<String> {
    (!u.queued.is_empty()).then(|| {
        format!(
            "WAITING  {} row(s) wait for a worker slot, the runner's {} being full (gp loop set --max-workers N for more): {}",
            u.queued.len(),
            u.slots,
            u.queued.join(", ")
        )
    })
}

/// The Claude Code accounts on the machine, each its CLAUDE_CONFIG_DIR (None
/// for the user's own, `~/.claude` with `~/.claude.json`): the user's own,
/// this session's (`env`) and each folder of an account switcher
/// (`~/.config/TOOL/accounts/NAME`), those with a config of Claude Code's.
fn accounts(
    user: &std::path::Path,
    env: Option<&std::path::Path>,
) -> Vec<Option<std::path::PathBuf>> {
    let under = |d: std::path::PathBuf| {
        let mut out: Vec<_> = std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        out.sort();
        out
    };
    let mut dirs: Vec<std::path::PathBuf> = env
        .filter(|d| !d.as_os_str().is_empty())
        .map(std::path::Path::to_path_buf)
        .into_iter()
        .chain(
            under(user.join(".config"))
                .into_iter()
                .flat_map(|tool| under(tool.join("accounts"))),
        )
        .filter(|d| d.join(".claude.json").is_file())
        .collect();
    let mut seen = std::collections::BTreeSet::new();
    dirs.retain(|d| seen.insert(std::fs::canonicalize(d).unwrap_or_else(|_| d.clone())));
    user.join(".claude.json")
        .is_file()
        .then_some(None)
        .into_iter()
        .chain(dirs.into_iter().map(Some))
        .collect()
}

/// gp loop health's line on each of the machine's Claude Code [`accounts`]:
/// Ok for one with gp's server or its plugin, else the problem with the
/// command that sets it up. No checkout counts here: a session elsewhere
/// has only its account's.
fn account_lines(
    user: &std::path::Path,
    env: Option<&std::path::Path>,
) -> Vec<std::result::Result<String, String>> {
    accounts(user, env)
        .into_iter()
        .map(|dir| {
            let a = crate::mcp_setup::Account::of(user, dir.clone(), None);
            let at = a.dir.display();
            if crate::mcp_setup::session_line(user, &a, false).is_ok() {
                return Ok(format!("The Claude Code account at {at} has gp"));
            }
            let with = match &dir {
                Some(d) => format!("CLAUDE_CONFIG_DIR='{}'", d.display()),
                None => "env -u CLAUDE_CONFIG_DIR".to_owned(),
            };
            Err(format!(
                "The Claude Code account at {at} has no gp mcp: a session signed in to it has gp's tools only in a folder whose .mcp.json names gp. Run {with} gp mcp setup --harness claude --write"
            ))
        })
        .collect()
}

/// gp loop health's lines for the open rows of games with no ROM
/// ([`Unheld::left`]), one a game: why no worker takes them and what to do
/// instead. No PROBLEM, so the trouble finder files no row for it.
fn left_lines(u: &Unheld) -> Vec<String> {
    let mut by: std::collections::BTreeMap<&str, Vec<&str>> = Default::default();
    for (name, why) in &u.left {
        by.entry(why).or_default().push(name);
    }
    by.iter()
        .map(|(why, rows)| {
            format!(
                "NO ROM   {} row(s) open ({}): {why}.",
                rows.len(),
                rows.join(", ")
            )
        })
        .collect()
}

/// gp loop health's count of the open rows with no target (`no_target`),
/// and of those the rows with no words for what would measure them either
/// (`no_measure`, by name), which the runner starts no worker on while
/// `required`; None when every open row has a target.
fn measure_line(no_target: usize, no_measure: &[String], required: bool) -> Option<String> {
    if no_target == 0 && no_measure.is_empty() {
        return None;
    }
    let mut l = format!("MEASURE  {no_target} open row(s) have no target");
    if !no_measure.is_empty() {
        l.push_str(&format!(
            "; {} of them don't say what would measure them either{}: {}. Give each a target (gp mechanic queue GAME ROW --target \"LINE sprites at least N of M\") or say what would measure it (--measure-needed WORDS)",
            no_measure.len(),
            if required {
                ", so the runner starts no worker on them"
            } else {
                " (the runner starts them all the same: gp loop set --measure-required on holds them)"
            },
            no_measure.join(", ")
        ));
    }
    Some(l)
}

/// gp loop health's line on how the workers that ended in the last day
/// ended, by state (done, cut off by a cap, errored, no result line in
/// the log, stopped); None when none ended.
fn ended_line(workers: &[Value], now: u64) -> Option<String> {
    let mut by: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for w in workers {
        let at = w["last_ms"]
            .as_u64()
            .or_else(|| w["started_ms"].as_u64())
            .unwrap_or(0);
        let state = w["state"].as_str().unwrap_or("");
        if gp_mcp::steps::LIVE.contains(&state)
            || state.is_empty()
            || now.saturating_sub(at) >= 24 * 3_600_000
        {
            continue;
        }
        *by.entry(state).or_default() += 1;
    }
    if by.is_empty() {
        return None;
    }
    let said: Vec<String> = ["done", "cut off", "errored", "no result", "stopped"]
        .iter()
        .filter_map(|s| by.get(s).map(|n| format!("{n} {s}")))
        .collect();
    Some(format!(
        "ENDED    Workers that ended in the last day: {}",
        said.join(", ")
    ))
}

/// A yes card the runner hasn't started, for gp loop health: a problem
/// once a minute has gone by with nothing in hand; an OK line while the
/// runner holds it for the cards it stands on (`--after`, its
/// `after_held_ms` renewed each pass) or while a put-back yes waits its
/// minute. None for a card that isn't such a yes, or is younger.
fn yes_card_line(a: &Value, now: u64) -> Option<Result<String, String>> {
    if !gp_mcp::asks::is_yes(a, now) {
        return None;
    }
    let id = a["id"].as_str().unwrap_or("");
    let answered = a["answered_ms"].as_u64().unwrap_or(0);
    if now.saturating_sub(answered) <= 60_000 {
        return None;
    }
    if now.saturating_sub(gp_mcp::asks::yes_seen_ms(a)) > 60_000 {
        return Some(Err(format!(
            "Card {id}: the person said yes over a minute ago and no runner has taken it."
        )));
    }
    if gp_mcp::asks::kept_waits(a, now) {
        return Some(Ok(format!(
            "Card {id}: its yes runs again within a minute ({})",
            a["kept_why"].as_str().unwrap_or("it couldn't land")
        )));
    }
    if crate::mechanic::approve_card::settling(a, now) {
        return Some(Ok(format!(
            "Card {id}: the runner holds it a little for the pose approvals made after it"
        )));
    }
    Some(Ok(format!(
        "Card {id}: the runner holds its yes until {}",
        a["after_waits"]
            .as_str()
            .unwrap_or("the cards it stands on land")
            .trim_start_matches("it stands on ")
    )))
}

/// What gp loop health says of the games checkout's local changes under
/// `game`/ (`porcelain` is `git status --porcelain` of it), as (problem,
/// line) pairs; a line that starts with a space goes under the one before.
/// A change under `game`/themes/ is a theme's work in progress, which gp's
/// theme commands write in the checkout (gp theme element generate keeps
/// each candidate beside its record there) and which only a landing whose
/// patch changes the same file waits on, its dry run saying so first: it
/// is named on an OK line. Any other change is a problem, since the loop's
/// landings change a game's model, corpus and quest log
/// (trouble-the-games-checkout-has-local-changes-475c14).
fn checkout_says(game: &str, porcelain: &str) -> Vec<(bool, String)> {
    // Local changes are the person's work, never a problem: a change to a
    // game is a commit pushed to main (the owner, 2026-12-03).
    let changes: String = porcelain
        .lines()
        .filter(|l| l.len() > 3)
        .map(|l| format!("{l}\n"))
        .collect();
    let n = changes.lines().count();
    if n == 0 {
        return vec![(false, format!("The games checkout is clean under {game}/"))];
    }
    vec![
        (
            false,
            format!("The games checkout has {n} local changes under {game}/, not committed yet"),
        ),
        (false, format!("           {}", local_changes(&changes))),
    ]
}

/// The local changes `git status --porcelain` printed, for the line under
/// the games checkout's problem: the files git changed, then the ones it
/// doesn't track, the first few of each by path, so whoever clears them
/// knows what they are without a shell in the checkout.
fn local_changes(porcelain: &str) -> String {
    const SHOWN: usize = 8;
    let (mut changed, mut untracked) = (Vec::new(), Vec::new());
    for l in porcelain.lines().filter(|l| l.len() > 3) {
        let (how, path) = l.split_at(3);
        if how.starts_with("??") {
            untracked.push(path.trim());
        } else {
            changed.push(path.trim());
        }
    }
    let part = |what: &str, files: &[&str]| {
        let more = files.len().saturating_sub(SHOWN);
        let mut s = format!(
            "{what} ({}): {}",
            files.len(),
            files[..files.len().min(SHOWN)].join(", ")
        );
        if more > 0 {
            s.push_str(&format!(" and {more} more"));
        }
        s
    };
    let mut parts = Vec::new();
    if !changed.is_empty() {
        parts.push(part("changed", &changed));
    }
    if !untracked.is_empty() {
        parts.push(part("not in git", &untracked));
    }
    parts.join("; ")
}

/// `git status --porcelain` of `game`/ in the games checkout, every file
/// git doesn't track named on its own.
fn game_status(games: &std::path::Path, game: &str) -> Result<String> {
    let o = std::process::Command::new("git")
        .args(["status", "--porcelain", "--untracked-files=all", "--", game])
        .current_dir(games)
        .output()?;
    if !o.status.success() {
        anyhow::bail!(
            "git status in {} failed: {}",
            games.display(),
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&o.stdout).into_owned())
}

/// gp loop set-aside: the games checkout's local changes under `game`/
/// put in a git stash of the checkout named for the game and `day`, files
/// git doesn't track too, so nothing is lost and a landing there goes on;
/// with `dry_run` only listed. `replaces` names each file with `says`:
/// gp_run's card shows it as the plan, and the person's yes holds only
/// while the plan is the same (trouble-the-games-checkout-has-local-changes:
/// a refused corpus import stayed in the person's checkout for a day, since
/// no worker may run git stash and no gp command put it aside).
fn set_aside(games: &std::path::Path, game: &str, dry_run: bool, day: &str) -> Result<Value> {
    if game.is_empty()
        || game.starts_with('.')
        || game.contains(['/', '\\'])
        || !games.join(game).is_dir()
    {
        anyhow::bail!(
            "{game} is no game's folder in the games checkout {}",
            games.display()
        );
    }
    let out = game_status(games, game)?;
    let files: Vec<&str> = out
        .lines()
        .filter(|l| l.len() > 3)
        .map(|l| l[3..].trim())
        .collect();
    let replaces: Vec<Value> = out
        .lines()
        .filter(|l| l.len() > 3)
        .map(|l| {
            let path = l[3..].trim();
            let how = if l.starts_with("??") {
                "not in git"
            } else {
                "changed"
            };
            json!({"path": path, "says": format!("{path} ({how}): set aside in a git stash")})
        })
        .collect();
    let dir = games.display().to_string();
    let mut v = json!({
        "game": game, "games": dir, "dry_run": dry_run,
        "files": files, "replaces": replaces, "stash": null,
    });
    let n = files.len();
    if n == 0 {
        v["says"] = json!(format!(
            "Nothing to set aside: the games checkout is clean under {game}/."
        ));
        return Ok(v);
    }
    let named = local_changes(&out);
    if dry_run {
        v["says"] = json!(format!(
            "Would set aside {n} local changes under {game}/ in a git stash of the games checkout ({dir}): {named}"
        ));
        return Ok(v);
    }
    let message = format!("gp loop set-aside {game} {day}: {n} local changes");
    let o = std::process::Command::new("git")
        .args([
            "stash",
            "push",
            "--include-untracked",
            "-m",
            &message,
            "--",
            game,
        ])
        .current_dir(games)
        .output()?;
    if !o.status.success() {
        anyhow::bail!(
            "git stash in {dir} failed, and nothing was set aside: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    let left = game_status(games, game)?.lines().count();
    v["stash"] = json!(message);
    v["left"] = json!(left);
    v["says"] = json!(format!(
        "Set aside {n} local changes under {game}/ in a git stash of the games checkout ({dir}), \"{message}\" in git stash list: {named}. `git stash apply` with that entry brings them back.{}",
        if left == 0 {
            format!(" The checkout is clean under {game}/.")
        } else {
            format!(" {left} are still there.")
        }
    ));
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Issue 176, with a state like 2026-12-03's: trouble rows parked for
    /// days and one waiting on another are each a problem naming the row;
    /// one parked under an hour, a done one and a row of the person's are
    /// none. The rows parked behind them are listed for the line that
    /// stands in for IDLE.
    #[test]
    fn trouble_rows_parked_over_an_hour_or_on_trouble_are_problems() {
        let now = 30 * 24 * 3_600_000;
        let trouble = |name: &str, extra: Value| {
            let mut r = json!({
                "mechanic": name, "status": "in line", "repo": "tools",
                "trouble": {"key": name, "count": 1},
            });
            for (k, v) in extra.as_object().unwrap() {
                r[k] = v.clone();
            }
            r
        };
        let q = vec![
            trouble(
                "trouble-workers-failed-aaaaaa",
                json!({"parked": "its workers failed too many tries", "parked_ms": now - 14 * 24 * 3_600_000}),
            ),
            trouble(
                "trouble-workers-failed-bbbbbb",
                json!({"parked": "waits", "parked_ms": now - 60_000, "waits_on": "hilltop/trouble-workers-failed-aaaaaa"}),
            ),
            trouble(
                "trouble-fresh-cccccc",
                json!({"parked": "just now", "parked_ms": now - 60_000}),
            ),
            trouble(
                "trouble-done-dddddd",
                json!({"status": "done", "parked": "old", "parked_ms": 0}),
            ),
            json!({"mechanic": "jump", "status": "in line", "parked": "the person's", "parked_ms": 0,
                   "waits_on": "hilltop/trouble-workers-failed-aaaaaa"}),
        ];
        let p = trouble_parked_problems("hilltop", &q, now);
        assert_eq!(p.len(), 2, "{p:?}");
        assert!(
            p[0].starts_with("hilltop/trouble-workers-failed-aaaaaa, a row of the loop's own trouble, has been parked for 336 h"),
            "{}",
            p[0]
        );
        assert!(
            p[1].contains("hilltop/trouble-workers-failed-bbbbbb, a row of the loop's own trouble, waits on the trouble row hilltop/trouble-workers-failed-aaaaaa"),
            "{}",
            p[1]
        );
        assert_eq!(
            behind_trouble("hilltop", &q, &[]),
            [
                "hilltop/trouble-workers-failed-bbbbbb (waits on hilltop/trouble-workers-failed-aaaaaa)",
                "hilltop/jump (waits on hilltop/trouble-workers-failed-aaaaaa)"
            ]
        );
        // A row waiting on a trouble row that is done is behind nothing.
        let mut done = q.clone();
        done[0]["status"] = json!("done");
        assert!(behind_trouble("hilltop", &done[4..], &[]).is_empty());
        assert!(
            !behind_trouble("hilltop", &done, &[])
                .iter()
                .any(|l| l.contains("jump"))
        );
        // A game's row waiting on an open trouble row of the tools log.
        let game = [json!({"mechanic": "jump", "status": "in line",
                           "waits_on": "tools/trouble-workers-failed-aaaaaa"})];
        let open = ["trouble-workers-failed-aaaaaa".to_owned()];
        assert_eq!(
            behind_trouble("hilltop", &game, &open),
            ["hilltop/jump (waits on tools/trouble-workers-failed-aaaaaa)"]
        );
        assert!(behind_trouble("hilltop", &game, &[]).is_empty());
    }

    /// Issue 176: a port run pinned more than three builds back is a
    /// problem; three or fewer, or a count gp can't tell, is none. A worker
    /// record at work whose process is gone is a problem naming it.
    #[test]
    fn a_pin_too_old_and_a_worker_count_with_no_process_are_problems() {
        let r = json!({"game": "hilltop", "gp": "/h/bin/gp-1fbfcc79aaaa"});
        assert_eq!(pinned_problem(&r, Some(3)), None);
        assert_eq!(pinned_problem(&r, None), None);
        let p = pinned_problem(&r, Some(8)).unwrap();
        assert!(
            p.starts_with("hilltop's port run is pinned to gp-1fbfcc79aaaa, 8 builds behind"),
            "{p}"
        );
        assert!(p.contains("--move-on hilltop"), "{p}");
        let w = |id: &str, state: &str, pid: Option<u64>| json!({"step": {"id": id}, "state": state, "pid": pid});
        let workers = [
            w("s1", "working", Some(11)),
            w("s2", "working", Some(22)),
            w("s3", "done", Some(33)),
            w("s4", "working", None),
        ];
        assert_eq!(worker_count_problem(&workers, |_| true), None);
        let p = worker_count_problem(&workers, |p| p == 11).unwrap();
        assert!(
            p.starts_with(
                "1 worker record(s) say at work with no process running: s2 (working, pid 22)"
            ),
            "{p}"
        );
    }

    /// Issue 171: a repo's line against origin/main is OK when local main,
    /// work and the published gp are on it, and a PROBLEM naming each that
    /// drifts: main ahead and behind, work with commits origin/main lacks,
    /// the published gp ahead. A published gp behind by words alone is no
    /// drift; one behind by code is.
    #[test]
    fn health_says_drift_from_origin_main_per_repo() {
        let d = tempfile::tempdir().unwrap();
        let repo = d.path();
        let git = |args: &[&str]| crate::git::git(repo, args).unwrap();
        git(&["init", "-q", "-b", "main"]);
        git(&["config", "user.email", "test@example.invalid"]);
        git(&["config", "user.name", "drift test"]);
        let commit = |file: &str| {
            std::fs::create_dir_all(repo.join(file).parent().unwrap()).unwrap();
            std::fs::write(repo.join(file), file).unwrap();
            git(&["add", file]);
            git(&["commit", "-q", "-m", file]);
            git(&["rev-parse", "HEAD"])
        };
        assert_eq!(
            drift_line("gameprinter", repo, None, None),
            None,
            "no origin/main"
        );
        let one = commit("src/one.rs");
        git(&["update-ref", "refs/remotes/origin/main", &one]);
        git(&["branch", "work"]);
        let l = drift_line("gameprinter", repo, Some(&one), None)
            .unwrap()
            .unwrap();
        assert!(l.starts_with("gameprinter against origin/main"), "{l}");
        assert!(l.contains("local main is origin/main"), "{l}");
        assert!(l.contains("work holds nothing origin/main lacks"), "{l}");
        // Words on origin/main past the published build: no drift.
        let words = commit("docs/a.md");
        git(&["update-ref", "refs/remotes/origin/main", &words]);
        let l = drift_line("gameprinter", repo, Some(&one), None)
            .unwrap()
            .unwrap();
        assert!(l.contains("behind by words alone"), "{l}");
        // Code on origin/main the published build lacks is drift.
        let code = commit("src/two.rs");
        git(&["update-ref", "refs/remotes/origin/main", &code]);
        let p = drift_line("gameprinter", repo, Some(&one), None)
            .unwrap()
            .unwrap_err();
        assert!(
            p.contains(&format!("the published gp {} is 2 behind", &one[..12])),
            "{p}"
        );
        // Local main and work ahead of origin/main, origin/main past them.
        git(&["update-ref", "refs/remotes/origin/main", &words]);
        let p = drift_line("gameprinter", repo, Some(&code), None)
            .unwrap()
            .unwrap_err();
        assert!(p.contains("local main is 1 ahead"), "{p}");
        assert!(
            p.contains(&format!("the published gp {} is 1 ahead", &code[..12])),
            "{p}"
        );
        git(&["checkout", "-q", "work"]);
        commit("src/work.rs");
        git(&["checkout", "-q", "main"]);
        let p = drift_line("games", repo, None, None).unwrap().unwrap_err();
        assert!(p.contains("work has 1 commit(s) origin/main lacks"), "{p}");
        assert!(!p.contains("publish gp"), "{p}");
        let other = commit("src/other.rs");
        git(&["update-ref", "refs/remotes/origin/main", &other]);
        git(&["reset", "-q", "--hard", &words]);
        commit("src/diverged.rs");
        let p = drift_line("games", repo, None, None).unwrap().unwrap_err();
        assert!(p.contains("local main is 1 ahead and 2 behind"), "{p}");
    }

    /// Issue 289: the drift line says the release worktree's main against
    /// origin/main, and makes a PROBLEM of it ahead, behind or dirty.
    #[test]
    fn health_says_the_release_worktrees_drift() {
        let d = tempfile::tempdir().unwrap();
        let repo = d.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        let git = |dir: &std::path::Path, args: &[&str]| crate::git::git(dir, args).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["config", "user.email", "test@example.invalid"]);
        git(&repo, &["config", "user.name", "drift test"]);
        let commit = |dir: &std::path::Path, file: &str| {
            std::fs::write(dir.join(file), file).unwrap();
            git(dir, &["add", file]);
            git(dir, &["commit", "-q", "-m", file]);
            git(dir, &["rev-parse", "HEAD"])
        };
        let one = commit(&repo, "one.rs");
        git(&repo, &["update-ref", "refs/remotes/origin/main", &one]);
        git(&repo, &["checkout", "-q", "-b", "work"]);
        let release = d.path().join("home/work/release-main");
        git(
            &repo,
            &["worktree", "add", "-q", &release.to_string_lossy(), "main"],
        );
        let line = |r| drift_line("gameprinter", &repo, None, Some(r)).unwrap();
        let l = line(&release).unwrap();
        assert!(
            l.contains(&format!(
                "the release worktree {}: its main is origin/main, clean",
                release.display()
            )),
            "{l}"
        );
        // Dirty.
        std::fs::write(release.join("one.rs"), "changed").unwrap();
        let p = line(&release).unwrap_err();
        assert!(
            p.contains("its main is origin/main, dirty (1 file(s) changed)"),
            "{p}"
        );
        git(&release, &["checkout", "-q", "--", "one.rs"]);
        // A commit on it: ahead.
        commit(&release, "two.rs");
        let p = line(&release).unwrap_err();
        assert!(p.contains("its main is 1 ahead, clean"), "{p}");
        // origin/main moved on past it: behind.
        let three = git(&release, &["rev-parse", "HEAD"]);
        git(&repo, &["update-ref", "refs/remotes/origin/main", &three]);
        git(&release, &["reset", "-q", "--hard", &one]);
        let p = line(&release).unwrap_err();
        assert!(p.contains("its main is 1 behind, clean"), "{p}");
        // Without it the line says nothing of it.
        let l = drift_line("gameprinter", &repo, None, None);
        assert!(!format!("{l:?}").contains("release worktree"), "{l:?}");
    }

    /// one-serve-per-home: two servers on a home are a problem naming each
    /// pid and port; one is none.
    #[test]
    fn two_servers_on_one_home_are_a_problem() {
        assert_eq!(servers_problem(&[]), None);
        assert_eq!(servers_problem(&[(41, Some(7796))]), None);
        let p = servers_problem(&[(41, Some(7796)), (52, None)]).unwrap();
        assert!(
            p.starts_with("2 gp serve run for this home (41 on port 7796, 52)"),
            "{p}"
        );
        assert!(p.contains("Stop all but one"), "{p}");
    }

    /// Each Claude Code account on the machine is listed, and one with no gp
    /// is a problem with the command that gives it gp (GitHub issue 389).
    #[test]
    fn every_claude_account_with_no_gp_is_a_problem() {
        let t = tempfile::tempdir().unwrap();
        let user = t.path();
        assert!(account_lines(user, None).is_empty());
        let put = |dir: &str, text: &str| {
            std::fs::create_dir_all(user.join(dir)).unwrap();
            std::fs::write(user.join(dir).join(".claude.json"), text).unwrap();
        };
        let gp = r#"{"mcpServers": {"gp": {"command": "gp", "args": ["mcp"]}}}"#;
        put("", "{}");
        put(".config/switcher/accounts/one", gp);
        put(".config/switcher/accounts/two", "{}");
        // Folders that are no account of Claude Code's.
        std::fs::create_dir_all(user.join(".config/switcher/accounts/none")).unwrap();
        std::fs::create_dir_all(user.join(".config/other")).unwrap();
        let two = user.join(".config/switcher/accounts/two");
        // The session's own is one of them, and is said once.
        let lines = account_lines(user, Some(&two));
        assert_eq!(lines.len(), 3, "{lines:?}");
        let own = lines[0].as_ref().unwrap_err();
        assert!(
            own.contains("env -u CLAUDE_CONFIG_DIR gp mcp setup --harness claude --write"),
            "{own}"
        );
        let of = |name: &str| {
            let has = |l: &&std::result::Result<String, String>| {
                l.as_ref()
                    .unwrap_or_else(|e| e)
                    .contains(&format!("accounts/{name}"))
            };
            lines.iter().find(has).unwrap()
        };
        assert!(of("one").is_ok());
        let e = of("two").as_ref().unwrap_err();
        assert!(
            e.contains(&format!(
                "Run CLAUDE_CONFIG_DIR='{}' gp mcp setup",
                two.display()
            )),
            "{e}"
        );
        // An account elsewhere is found by the session's environment.
        put("away", gp);
        let lines = account_lines(user, Some(&user.join("away")));
        assert_eq!(lines.iter().filter(|l| l.is_ok()).count(), 2);
    }

    /// one-serve-per-home: a serve's games folder is a problem when it
    /// holds no game, is a worker's worktree, or isn't the checkout health
    /// was pointed at; the right checkout is none.
    #[test]
    fn a_serve_away_from_the_games_checkout_is_a_problem() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let games = t.path().join("games");
        let game = |root: &std::path::Path| {
            std::fs::create_dir_all(root.join("rooftop")).unwrap();
            std::fs::write(root.join("rooftop/package.toml"), "").unwrap();
        };
        game(&games);
        assert_eq!(serve_games_problem(7, &games, Some(&games), &home), None);
        assert_eq!(serve_games_problem(7, &games, None, &home), None);

        let empty = t.path().join("elsewhere");
        std::fs::create_dir_all(&empty).unwrap();
        // A folder of games made here, with no roms.toml, holds games.
        let own = t.path().join("own");
        std::fs::create_dir_all(own.join("my_hop")).unwrap();
        std::fs::write(own.join("my_hop/model.toml"), "").unwrap();
        assert_eq!(serve_games_problem(7, &own, Some(&own), &home), None);
        let p = serve_games_problem(7, &empty, Some(&games), &home).unwrap();
        assert!(p.contains("holds no game"), "{p}");
        assert!(p.contains(&format!("--games {}", games.display())), "{p}");

        let tree = gp_mcp::steps::loop_dir(&home).join("trees/s1");
        game(&tree);
        let p = serve_games_problem(7, &tree, None, &home).unwrap();
        assert!(p.contains("a loop worker's worktree"), "{p}");

        let other = t.path().join("other");
        game(&other);
        let p = serve_games_problem(7, &other, Some(&games), &home).unwrap();
        assert!(
            p.contains(&format!("not the games checkout {}", games.display())),
            "{p}"
        );
    }

    /// The line under the games checkout's problem names the files, git's
    /// changed ones apart from those it doesn't track, a few of each.
    #[test]
    fn the_checkouts_local_changes_are_named() {
        let mut out = String::from(" M rooftop/model.toml\nA  rooftop/new.toml\n");
        for i in 0..10 {
            out.push_str(&format!("?? rooftop/inputs/c{i}.presses\n"));
        }
        let said = local_changes(&out);
        assert!(
            said.starts_with("changed (2): rooftop/model.toml, rooftop/new.toml; not in git (10): rooftop/inputs/c0.presses"),
            "{said}"
        );
        assert!(
            said.ends_with("rooftop/inputs/c7.presses and 2 more"),
            "{said}"
        );
        assert_eq!(local_changes("?? rooftop/a\n"), "not in git (1): rooftop/a");
    }

    /// Local changes in the games checkout are named on an OK line with
    /// their files, never as a problem.
    #[test]
    fn local_changes_in_the_checkout_are_no_problem() {
        assert_eq!(
            checkout_says("rooftop", ""),
            vec![(
                false,
                "The games checkout is clean under rooftop/".to_owned()
            )]
        );
        let says = checkout_says(
            "rooftop",
            " M rooftop/model.toml\n?? rooftop/themes/dusk-src/elements/\n",
        );
        assert!(says.iter().all(|(p, _)| !p), "{says:?}");
        assert_eq!(
            says[0].1,
            "The games checkout has 2 local changes under rooftop/, not committed yet"
        );
        assert_eq!(
            says[1].1,
            "           changed (1): rooftop/model.toml; not in git (1): rooftop/themes/dusk-src/elements/"
        );
    }

    /// gp loop set-aside puts a game's local changes, untracked files too,
    /// in a named git stash and leaves the checkout clean under the game;
    /// another game's changes stay, a dry run changes nothing, and
    /// `git stash apply` brings them back.
    #[test]
    fn set_aside_stashes_a_games_local_changes_and_nothing_else() {
        let t = tempfile::tempdir().unwrap();
        let g = t.path();
        let git = |args: &[&str]| {
            let o = std::process::Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(args)
                .current_dir(g)
                .output()
                .unwrap();
            assert!(o.status.success(), "git {args:?}: {o:?}");
            String::from_utf8_lossy(&o.stdout).into_owned()
        };
        git(&["init", "-q", "-b", "main"]);
        for d in ["rooftop/inputs", "other"] {
            std::fs::create_dir_all(g.join(d)).unwrap();
        }
        std::fs::write(g.join("rooftop/corpus.toml"), "a\n").unwrap();
        std::fs::write(g.join("other/model.toml"), "a\n").unwrap();
        git(&["add", "."]);
        git(&["commit", "-qm", "first"]);

        let v = set_aside(g, "rooftop", false, "2026-11-25").unwrap();
        assert_eq!(v["files"], json!([]), "{v}");
        assert!(
            v["says"]
                .as_str()
                .unwrap()
                .starts_with("Nothing to set aside")
        );

        std::fs::write(g.join("rooftop/corpus.toml"), "b\n").unwrap();
        std::fs::write(g.join("rooftop/inputs/c1.presses"), "p\n").unwrap();
        std::fs::write(g.join("other/model.toml"), "b\n").unwrap();
        let dry = set_aside(g, "rooftop", true, "2026-11-25").unwrap();
        assert_eq!(
            dry["files"],
            json!(["rooftop/corpus.toml", "rooftop/inputs/c1.presses"])
        );
        assert_eq!(dry["replaces"].as_array().unwrap().len(), 2);
        assert_eq!(game_status(g, "rooftop").unwrap().lines().count(), 2);

        let done = set_aside(g, "rooftop", false, "2026-11-25").unwrap();
        assert_eq!(done["left"], json!(0), "{done}");
        assert_eq!(
            done["replaces"], dry["replaces"],
            "the card's plan is the run's"
        );
        assert_eq!(game_status(g, "rooftop").unwrap(), "");
        assert_eq!(game_status(g, "other").unwrap().lines().count(), 1);
        assert!(
            git(&["stash", "list"])
                .contains("gp loop set-aside rooftop 2026-11-25: 2 local changes")
        );
        git(&["stash", "apply", "-q"]);
        assert_eq!(
            std::fs::read_to_string(g.join("rooftop/corpus.toml")).unwrap(),
            "b\n"
        );
        assert!(g.join("rooftop/inputs/c1.presses").is_file());

        for bad in ["", "../x", ".git", "nope"] {
            assert!(set_aside(g, bad, true, "d").is_err(), "{bad}");
        }
    }

    /// A yes the runner holds for the cards it stands on, or a put-back
    /// yes waiting its minute, is an OK line; once the runner's last look
    /// at it is a minute old, or with nothing in hand, it is a problem.
    #[test]
    fn a_yes_held_for_the_cards_it_stands_on_is_not_a_problem() {
        let now = 10_000_000;
        let young = json!({"id": "y", "state": "yes", "answered_ms": now - 30_000});
        assert_eq!(yes_card_line(&young, now), None);
        let stuck = json!({"id": "s", "state": "yes", "answered_ms": now - 600_000});
        let said = yes_card_line(&stuck, now).unwrap().unwrap_err();
        assert!(said.contains("no runner has taken it"), "{said}");

        let held = json!({
            "id": "h", "state": "yes", "answered_ms": now - 600_000,
            "after_held_ms": now - 3_000,
            "after_waits": "it stands on cards not landed yet: 1-base (a fix)",
        });
        let said = yes_card_line(&held, now).unwrap().unwrap();
        assert!(
            said.contains("holds its yes until cards not landed yet: 1-base"),
            "{said}"
        );
        // The runner stopped looking: the hold is a minute stale.
        let stale = json!({
            "id": "h", "state": "yes", "answered_ms": now - 600_000,
            "after_held_ms": now - 90_000,
        });
        let said = yes_card_line(&stale, now).unwrap().unwrap_err();
        assert!(said.contains("no runner has taken it"), "{said}");

        let kept = json!({
            "id": "k", "state": "yes", "answered_ms": now - 600_000,
            "kept_until_ms": now + 20_000, "kept_why": "the tip kept moving",
        });
        let said = yes_card_line(&kept, now).unwrap().unwrap();
        assert!(
            said.contains("runs again within a minute (the tip kept moving)"),
            "{said}"
        );
        let running = json!({"id": "r", "state": "running", "answered_ms": now - 600_000});
        assert_eq!(yes_card_line(&running, now), None);
    }

    /// A published build whose .pages lacks the built editor is a problem
    /// naming it, and saying how to publish its pages; with
    /// mechanic/ and editor/dist/index.html beside it, none.
    #[cfg(unix)]
    #[test]
    fn a_published_gp_with_no_editor_dist_is_a_problem_until_its_pages_are_whole() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        let pages = bin.join("gp-abc123def456.pages");
        std::fs::create_dir_all(pages.join("mechanic")).unwrap();
        std::fs::write(bin.join("gp-abc123def456"), "gp").unwrap();
        let link = bin.join("gp");
        std::os::unix::fs::symlink("gp-abc123def456", &link).unwrap();
        let said = published_pages_problem(&link).unwrap();
        assert!(said.contains("has no editor/dist"), "{said}");
        assert!(
            said.contains("run `just publish` in a clean checkout of main"),
            "{said}"
        );
        std::fs::create_dir_all(pages.join("editor/dist")).unwrap();
        std::fs::write(pages.join("editor/dist/index.html"), "editor").unwrap();
        assert_eq!(published_pages_problem(&link), None);
    }

    /// A gp serve on a checkout's build, not the published one, is said
    /// so with the build its runner's work runs on
    /// (card-gate-runs-a-gp-older-than-main).
    #[cfg(unix)]
    #[test]
    fn a_serve_on_a_checkouts_build_says_its_yeses_run_on_the_published_one() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let link = bin.join("gp");
        let checkout = tmp.path().join("target/fastdev/gp");
        std::fs::create_dir_all(checkout.parent().unwrap()).unwrap();
        std::fs::write(&checkout, "gp").unwrap();
        // Nothing published.
        assert_eq!(serve_build_words(&checkout, &link), "the published build");
        std::fs::write(bin.join("gp-abc123def456"), "gp").unwrap();
        std::os::unix::fs::symlink("gp-abc123def456", &link).unwrap();
        assert_eq!(
            serve_build_words(&bin.join("gp-abc123def456"), &link),
            "the published build"
        );
        let said = serve_build_words(&checkout, &link);
        assert!(
            said.contains("target/fastdev/gp, not the published gp-abc123def456"),
            "{said}"
        );
        assert!(said.contains("runs each YES on gp-abc123def456"), "{said}");
    }

    /// The published gp at main's tip is said so; behind it by words or by
    /// more, each said; on a commit main lost in a rebase, a problem.
    #[cfg(unix)]
    #[test]
    fn a_published_gp_main_no_longer_holds_is_a_problem() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        let run = |args: &[&str]| {
            let o = std::process::Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(args)
                .output()
                .unwrap();
            assert!(o.status.success(), "{o:?}");
            String::from_utf8_lossy(&o.stdout).trim().to_owned()
        };
        run(&["init", "-q", "-b", "main"]);
        run(&["config", "user.email", "test@example.invalid"]);
        run(&["config", "user.name", "health test"]);
        run(&["commit", "-q", "--allow-empty", "-m", "one"]);
        let one = run(&["rev-parse", "HEAD"]);
        let bin = tmp.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let link = bin.join("gp");
        let publish = |c: &str| {
            let name = format!("gp-{}", &c[..12]);
            std::fs::write(bin.join(&name), "gp").unwrap();
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(&name, &link).unwrap();
        };
        publish(&one);
        let said = published_against(&link, &repo, "main").unwrap().unwrap();
        assert!(said.contains("is main's tip"), "{said}");
        assert!(published_against(&link, &repo, "trunk").is_none());

        std::fs::write(repo.join("notes.md"), "words").unwrap();
        run(&["add", "notes.md"]);
        run(&["commit", "-q", "-m", "words"]);
        let said = published_against(&link, &repo, "main").unwrap().unwrap();
        assert!(
            said.contains("1 commit(s) behind") && said.contains("words alone"),
            "{said}"
        );
        std::fs::write(repo.join("main.rs"), "code").unwrap();
        run(&["add", "main.rs"]);
        run(&["commit", "-q", "-m", "code"]);
        let said = published_against(&link, &repo, "main").unwrap().unwrap();
        assert!(said.contains("more than words"), "{said}");

        // Rebased: the published commit is no longer on main.
        let lost = run(&["rev-parse", "HEAD"]);
        publish(&lost);
        run(&["reset", "-q", "--hard", &one]);
        run(&["commit", "-q", "--allow-empty", "-m", "version"]);
        let said = published_against(&link, &repo, "main")
            .unwrap()
            .unwrap_err();
        assert!(said.contains("main doesn't hold"), "{said}");

        // A wip commit published, then landed on main as another commit
        // with the same files: the published page is main's.
        run(&["checkout", "-q", "-b", "wip"]);
        std::fs::write(repo.join("main.rs"), "landed code").unwrap();
        run(&["add", "main.rs"]);
        run(&["commit", "-q", "-m", "wip"]);
        let wip = run(&["rev-parse", "HEAD"]);
        publish(&wip);
        run(&["checkout", "-q", "main"]);
        run(&["checkout", "-q", "wip", "--", "main.rs"]);
        run(&["commit", "-q", "-m", "the landing"]);
        let said = published_against(&link, &repo, "main").unwrap().unwrap();
        assert!(said.contains("files of main's tip"), "{said}");
        std::fs::write(repo.join("main.rs"), "comment fixed").unwrap();
        run(&["commit", "-q", "-am", "after"]);
        let said = published_against(&link, &repo, "main").unwrap().unwrap();
        assert!(
            said.contains("which landed them as a commit of its own, and is 1 commit(s) behind")
                && said.contains("more than words"),
            "{said}"
        );
    }

    /// Row trouble-the-published-gp-is-of-a-commit-main-e9e950: a gp
    /// published by hand from a checkout on a branch of its own, not landed
    /// on main, is said to be that branch's, no problem; once no branch
    /// holds it, it is the problem it was.
    #[cfg(unix)]
    #[test]
    fn a_gp_published_from_a_branch_of_its_own_is_no_problem() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        let run = |args: &[&str]| {
            let o = std::process::Command::new("git")
                .arg("-C")
                .arg(&repo)
                .args(args)
                .output()
                .unwrap();
            assert!(o.status.success(), "{o:?}");
            String::from_utf8_lossy(&o.stdout).trim().to_owned()
        };
        run(&["init", "-q", "-b", "main"]);
        run(&["config", "user.email", "test@example.invalid"]);
        run(&["config", "user.name", "health test"]);
        run(&["commit", "-q", "--allow-empty", "-m", "one"]);
        let one = run(&["rev-parse", "HEAD"]);
        // The person's branch: two commits of its own, published from it.
        run(&["checkout", "-q", "-b", "rooftop-batch"]);
        std::fs::write(repo.join("theme.rs"), "fit").unwrap();
        run(&["add", "theme.rs"]);
        run(&["commit", "-q", "-m", "fit"]);
        std::fs::write(repo.join("theme.rs"), "fit again").unwrap();
        run(&["commit", "-q", "-am", "fit again"]);
        let wip = run(&["rev-parse", "HEAD"]);
        // A worker's branch made from it holds it too; the person's is named.
        run(&["branch", "loop/s0123456789ab"]);
        // Main goes on with three landings of its own.
        run(&["checkout", "-q", "main"]);
        for n in ["two", "three", "four"] {
            std::fs::write(repo.join("main.rs"), n).unwrap();
            run(&["add", "main.rs"]);
            run(&["commit", "-q", "-m", n]);
        }
        let tip = run(&["rev-parse", "HEAD"]);
        let bin = tmp.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let link = bin.join("gp");
        let name = format!("gp-{}", &wip[..12]);
        std::fs::write(bin.join(&name), "gp").unwrap();
        std::os::unix::fs::symlink(&name, &link).unwrap();

        let said = published_against(&link, &repo, "main").unwrap().unwrap();
        assert!(
            said.contains(&format!(
                "is of rooftop-batch, a branch 2 commit(s) past main's {}",
                &one[..12]
            )) && said.contains(&format!(
                "main is 3 commit(s) past where they part, at {}",
                &tip[..12]
            )) && said.contains("without rooftop-batch's commits"),
            "{said}"
        );

        // Only the worker's branch holds it: that one is named.
        run(&["branch", "-q", "-D", "rooftop-batch"]);
        let said = published_against(&link, &repo, "main").unwrap().unwrap();
        assert!(said.contains("is of loop/s0123456789ab"), "{said}");

        // No branch holds it: a problem.
        run(&["branch", "-q", "-D", "loop/s0123456789ab"]);
        let said = published_against(&link, &repo, "main")
            .unwrap()
            .unwrap_err();
        assert!(said.contains("main doesn't hold"), "{said}");
    }

    /// #276: health says a game can't be published while gp serve's
    /// background keeps scores of its clips short of the bars, naming the
    /// clips and rows; with none kept, or all exact, it says nothing.
    #[test]
    fn health_says_clips_short_of_the_bars_on_the_kept_scores() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let games = d.path().join("games");
        let paths = crate::serve::background::paths_of(&home);
        std::fs::create_dir_all(games.join("hop")).unwrap();
        std::fs::write(games.join("hop/package.toml"), "").unwrap();
        std::fs::write(games.join("hop/model.toml"), "# a model\n").unwrap();
        assert_eq!(short_clips_problem(&paths, &games, "hop"), None);
        crate::serve::background::keep_for_test(&home, &games, "hop", &[("hop.walk.001", 1000)]);
        assert_eq!(short_clips_problem(&paths, &games, "hop"), None);
        crate::serve::background::keep_for_test(
            &home,
            &games,
            "hop",
            &[
                ("hop.walk.001", 1000),
                ("hop.jump.001", 900),
                ("hop.jump.002", 10),
            ],
        );
        let (p, more) = short_clips_problem(&paths, &games, "hop").unwrap();
        assert!(
            p.starts_with("hop can't be published: clips don't meet the bars"),
            "{p}"
        );
        assert_eq!(more[0], "           2 clip(s): hop.jump.001, hop.jump.002");
        assert_eq!(more[1], "           their rows: jump");
    }

    /// Issue 55: gp loop health counts the open rows with no target, and
    /// names those with no words for a measure either.
    #[test]
    fn health_counts_the_open_rows_with_no_target() {
        assert_eq!(measure_line(0, &[], true), None);
        assert_eq!(
            measure_line(3, &[], true).unwrap(),
            "MEASURE  3 open row(s) have no target"
        );
        let l = measure_line(3, &["g/a".into(), "g/b".into()], true).unwrap();
        assert!(
            l.starts_with("MEASURE  3 open row(s) have no target; 2 of them"),
            "{l}"
        );
        assert!(
            l.contains("the runner starts no worker on them: g/a, g/b."),
            "{l}"
        );
        assert!(l.contains("--measure-needed WORDS"), "{l}");
        let off = measure_line(3, &["g/a".into()], false).unwrap();
        assert!(off.contains("gp loop set --measure-required on"), "{off}");
    }

    /// Issue 49: gp loop health says how the last day's workers ended, each
    /// ending counted as its own state.
    #[test]
    fn health_counts_how_the_last_days_workers_ended() {
        let now = 100 * 3_600_000;
        let w = |state: &str, hours_ago: u64| json!({"state": state, "last_ms": now - hours_ago * 3_600_000});
        let workers = [
            w("done", 1),
            w("done", 2),
            w("cut off", 3),
            w("errored", 4),
            w("no result", 5),
            w("stopped", 6),
            w("done", 30),
            w("working", 0),
        ];
        assert_eq!(
            ended_line(&workers, now).unwrap(),
            "ENDED    Workers that ended in the last day: 2 done, 1 cut off, 1 errored, 1 no result, 1 stopped"
        );
        assert_eq!(ended_line(&[w("working", 0), w("done", 30)], now), None);
    }

    /// --hold adds games (all holds every one), --go-on lifts them, and a
    /// game can't be lifted alone out of every game's hold.
    #[test]
    fn hold_adds_games_and_go_on_lifts_them() {
        let h = |was: &str, hold, go| {
            let was: Vec<String> = game_list(was);
            new_hold(&was, hold, go).map(|x| x.join(","))
        };
        let ok = |s: &str| Ok(s.to_owned());
        assert_eq!(h("", Some("hilltop, rooftop"), None), ok("hilltop,rooftop"));
        assert_eq!(h("hilltop", Some("hilltop"), None), ok("hilltop"));
        assert_eq!(h("hilltop", None, Some("hilltop")), ok(""));
        assert_eq!(h("hilltop", Some("all"), None), ok("all"));
        assert_eq!(h("all", Some("hilltop"), None), ok("all"));
        assert_eq!(h("all", None, Some("all")), ok(""));
        assert_eq!(h("a,b", None, Some("all")), ok(""));
        assert!(h("all", None, Some("hilltop")).is_err());
        // Lifting all and holding one at once leaves the one.
        assert_eq!(h("all", Some("rooftop"), Some("all")), ok("rooftop"));
        let s = gp_mcp::steps::Settings {
            hold: game_list("hilltop"),
            ..Default::default()
        };
        let t = settings_text(&s);
        assert!(t.contains("game work held for hilltop"), "{t}");
        assert!(t.contains("--go-on"), "{t}");
        assert!(!settings_text(&Default::default()).contains("held"));
    }

    #[test]
    fn a_failed_card_its_row_took_is_no_problem() {
        let now = 10_000_000;
        let lines = json!([
            "FAIL (patch): a three-way merge conflicts in x.rs",
            "(ran in /g)"
        ]);
        let failed =
            json!({"id": "c1", "ran": {"state": "failed", "done_ms": now - 1000, "lines": lines}});
        assert_eq!(
            failed_card_problem(&failed, now).as_deref(),
            Some(
                "Card c1 failed in the last hour: FAIL (patch): a three-way merge conflicts in x.rs"
            )
        );
        // Its row went back to next with why: the loop has it again.
        let mut took = failed.clone();
        took["row_took_it"] = json!(true);
        assert_eq!(failed_card_problem(&took, now), None);
        // Only settled (no row to take it) is still a problem.
        let mut settled = failed.clone();
        settled["row_settled"] = json!(true);
        assert!(failed_card_problem(&settled, now).is_some());
        // Over an hour ago, or landed, isn't.
        assert_eq!(failed_card_problem(&failed, now + 3_600_000), None);
        let landed = json!({"id": "c2", "ran": {"state": "landed", "done_ms": now}});
        assert_eq!(failed_card_problem(&landed, now), None);
        // A command that printed JSON: its why is read out of the JSON,
        // not its closing `}` (trouble-card-failed-in-the-last-hour-283280).
        let json_tail = json!({"id": "c3", "ran": {"state": "failed", "done_ms": now - 1000,
            "lines": ["  \"rows\": [", "    \"the train was stopped\"", "  ]", "}", "(ran in /g)"]}});
        assert_eq!(
            failed_card_problem(&json_tail, now).as_deref(),
            Some("Card c3 failed in the last hour: the train was stopped")
        );
    }

    /// Row trouble-card-failed-in-the-last-hour-fail-patch-4257db: a gate
    /// card with no row failed on a three-way merge conflict, and its maker
    /// asked the same call again with the patch made on the new tip. The
    /// first card is no problem once the newer one is there; a card of
    /// another call, or the newer card's own failure, still is.
    #[test]
    fn a_failed_card_asked_again_is_no_problem() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let now = gp_mcp::asks::now_ms();
        let dir = gp_mcp::asks::dir(home);
        std::fs::create_dir_all(&dir).unwrap();
        let card = |id: &str, key: &str, made: u64, ran: Value| {
            // A key is its call's (gp_mcp::asks::key): another key, another
            // patch.
            let patch = format!("/w/{key}.patch");
            let a = json!({"id": id, "command": "model gate", "game": null, "key": key,
                "argv": ["--patch", patch, "--onto", "main"],
                "made_ms": made, "state": "used", "row_settled": true, "ran": ran});
            std::fs::write(dir.join(format!("{id}.json")), a.to_string()).unwrap();
        };
        let conflict = json!({"state": "failed", "done_ms": now - 5000, "lines": [
            "FAIL (patch): a three-way merge conflicts in docs/page.md", "(ran in /g)"]});
        card("1-first", "k1", now - 9000, conflict.clone());
        card("1-other", "k2", now - 9500, conflict.clone());
        let failed = |id: &str| {
            let cards = gp_mcp::asks::all(home);
            let a = cards.iter().find(|a| a["id"] == json!(id)).unwrap().clone();
            failed_card_problem(&a, now).filter(|_| !asked_again(&a, &cards))
        };
        // Alone, it is the loop's problem (no row took it).
        assert!(failed("1-first").is_some());
        // The same call asked again, running: the first is taken up.
        card(
            "2-again",
            "k1",
            now - 2000,
            json!({"state": "running", "at_ms": now - 1000}),
        );
        assert_eq!(failed("1-first"), None);
        // Another call's failure is still named.
        assert!(failed("1-other").is_some());
        // The newer card failing is a problem of its own.
        card("2-again", "k1", now - 2000, conflict.clone());
        assert!(failed("2-again").is_some());
        assert_eq!(failed("1-first"), None);
    }

    /// Row trouble-card-failed-in-the-last-hour-fail-tests-5483c6: a gate
    /// card failed because its patch took an assertion out unnamed,
    /// and its maker gated the same patch file again with the
    /// `--removes-test` the FAIL asked for. The flag makes another key, and
    /// the first card is taken up all the same; a card of another patch,
    /// command or game, or an older one, takes up nothing.
    #[test]
    fn a_card_asked_again_with_a_flag_more_is_taken_up() {
        let now = gp_mcp::asks::now_ms();
        let fewer = json!({"state": "failed", "done_ms": now - 5000, "lines": [
            "FAIL (tests): the patch leaves crates/x/src/lib.rs with 1 fewer assertion(s), and doesn't name it",
            "(ran in /g)"]});
        let card = |id: &str, command: &str, game: Value, made: u64, argv: &[&str]| {
            let argv: Vec<String> = argv.iter().map(|s| s.to_string()).collect();
            json!({"id": id, "command": command, "game": game,
                "key": gp_mcp::asks::key(command, &argv), "argv": argv,
                "made_ms": made, "state": "used", "row_settled": true, "ran": fewer})
        };
        let first = card(
            "1-first",
            "model gate",
            Value::Null,
            now - 9000,
            &["--patch", "/w/batch/0002.patch", "--onto", "main"],
        );
        let problem = |cards: &[Value]| {
            failed_card_problem(&first, now).filter(|_| !asked_again(&first, cards))
        };
        assert!(problem(std::slice::from_ref(&first)).is_some());
        let again = card(
            "2-again",
            "model gate",
            Value::Null,
            now - 2000,
            &[
                "--patch",
                "/w/batch/0002.patch",
                "--onto",
                "main",
                "--removes-test",
                "crates/x/src/lib.rs",
            ],
        );
        assert_ne!(again["key"], first["key"]);
        assert_eq!(problem(&[first.clone(), again.clone()]), None);
        // The patch given as --patch=FILE is the same file.
        let eq = card(
            "2-eq",
            "model gate",
            Value::Null,
            now - 2000,
            &["--patch=/w/batch/0002.patch", "--removes-test", "x"],
        );
        assert_eq!(problem(&[first.clone(), eq]), None);
        // Not taken up by another patch, command or game, nor by an older
        // card.
        for other in [
            card(
                "2-patch",
                "model gate",
                Value::Null,
                now - 2000,
                &["--patch", "/w/batch/0003.patch"],
            ),
            card(
                "2-command",
                "theme generate",
                Value::Null,
                now - 2000,
                &["--patch", "/w/batch/0002.patch"],
            ),
            card(
                "2-game",
                "model gate",
                json!("hilltop"),
                now - 2000,
                &["--patch", "/w/batch/0002.patch"],
            ),
            card(
                "0-older",
                "model gate",
                Value::Null,
                now - 20000,
                &["--patch", "/w/batch/0002.patch", "--removes-test", "x"],
            ),
            card(
                "2-none",
                "model gate",
                Value::Null,
                now - 2000,
                &["--onto", "main"],
            ),
        ] {
            assert!(
                problem(&[first.clone(), other.clone()]).is_some(),
                "{other}"
            );
        }
        // A card with no patch is asked again only by its own key.
        let plain = card("1-plain", "tool release", Value::Null, now - 9000, &["v1"]);
        let later = card("2-plain", "tool release", Value::Null, now - 2000, &["v2"]);
        assert!(!asked_again(&plain, &[plain.clone(), later]));
        let same = card("3-plain", "tool release", Value::Null, now - 1000, &["v1"]);
        assert!(asked_again(&plain, &[plain.clone(), same]));
    }

    /// Row trouble-card-failed-in-the-last-hour-it-stands-534e39: a card
    /// the runner failed because the card it stands on failed is no trouble
    /// of its own; the card under it, failed by its gate, still is.
    #[test]
    fn a_card_that_fell_with_the_card_it_stands_on_is_no_problem() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let now = gp_mcp::asks::now_ms();
        let base = json!({"id": "1-base", "command": "model gate", "state": "used",
            "ran": {"state": "failed", "done_ms": now - 1000,
                    "lines": ["gate: model gate gives up gate.lock"]}});
        let dir = gp_mcp::asks::dir(home);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("1-base.json"), base.to_string()).unwrap();
        let why = format!("{FELL_WITH}1-base, which the gate refused");
        let top = json!({"id": "2-top", "ran": {"state": "failed", "done_ms": now - 500,
            "lines": [why]}});
        assert_eq!(failed_card_problem(&top, now), None);
        assert!(
            failed_card_problem(&base, now)
                .unwrap()
                .starts_with("Card 1-base failed in the last hour: gate:")
        );
    }

    /// Row trouble-card-failed-in-the-last-hour-gp-no-such-defe30: a yes
    /// on a gate card whose patch file is gone, with no copy kept, is
    /// closed without running, says why, and is no trouble of the loop's;
    /// a card whose copy is there still runs.
    #[test]
    fn a_card_whose_patch_is_gone_is_closed_unrun_and_is_not_loop_trouble() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let dir = gp_mcp::asks::dir(home);
        std::fs::create_dir_all(&dir).unwrap();
        let now = gp_mcp::asks::now_ms();
        let gone = home.join("scratch").join("fix.patch");
        let card = |id: &str, patch: Option<&std::path::Path>| {
            let mut a = json!({"id": id, "command": "model gate", "state": "yes",
                "made_ms": now - 1000, "answered_ms": now - 500, "key": id,
                "argv": ["--patch", gone.to_string_lossy(), "--message", "m", "rooftop"]});
            if let Some(p) = patch {
                a["patch"] = json!(p.to_string_lossy());
            }
            std::fs::write(dir.join(format!("{id}.json")), a.to_string()).unwrap();
            a
        };
        let old = card("c-gone", None);
        assert!(gp_mcp::asks::close_if_patch_gone(home, &old));
        let a = gp_mcp::asks::read(home, "c-gone").unwrap();
        assert_eq!(a["state"], json!("used"));
        assert_eq!(a["ran"]["state"], json!("failed"));
        assert!(a["ran"]["child"].is_null(), "nothing was started: {a}");
        let why = gp_mcp::asks::ran_why(&a).unwrap();
        assert!(why.starts_with(gp_mcp::asks::PATCH_GONE), "{why}");
        assert!(why.contains("fix.patch"), "{why}");
        assert_eq!(failed_card_problem(&a, now + 1), None);
        // Run once: a second look finds it used and leaves it.
        assert!(!gp_mcp::asks::close_if_patch_gone(home, &a));
        // A card that kept its own copy runs from it.
        let copy = gp_mcp::asks::patch_copy(home, "c-kept");
        std::fs::write(&copy, "diff").unwrap();
        let kept = card("c-kept", Some(&copy));
        assert_eq!(gp_mcp::asks::patch_gone(&kept), None);
        assert!(!gp_mcp::asks::close_if_patch_gone(home, &kept));
        assert_eq!(
            gp_mcp::asks::read(home, "c-kept").unwrap()["state"],
            json!("yes")
        );
        // A gate's own failure is still trouble.
        let failed = json!({"id": "c-fail", "ran": {"state": "failed", "done_ms": now - 1000,
            "lines": ["gp: No such file or directory (os error 2)"]}});
        assert!(failed_card_problem(&failed, now).is_some());
    }

    /// Health and the runner share one notion of open: an open card no
    /// worker has held for over ten minutes is a PROBLEM naming it and
    /// why; a newer one is open but no problem yet; one a live worker
    /// holds is neither.
    #[test]
    fn health_reports_an_open_unheld_card_older_than_ten_minutes() {
        let now = 50 * 3_600_000u64;
        let step = |since: u64| {
            json!({"id": "s0000000000a1", "journey": "quest log", "who": "agent",
                "subject": "hilltop", "says": "Work on build-it.", "touches": ["row:hilltop/build-it"],
                "status": "next", "since_ms": since, "no_measure": false})
        };
        let r = gp_mcp::steps::Runner {
            on: true,
            max_workers: 2,
            fail_tries: 0,
            ..gp_mcp::steps::Runner::default()
        };
        let look = |open: &[Value], workers: &[Value]| {
            open_unheld(open, workers, &r, || None, Vec::new, now)
        };
        let old = look(&[step(now - OPEN_UNHELD_MS - 60_000)], &[]);
        assert_eq!(old.open, ["hilltop/build-it"]);
        assert_eq!(old.problems.len(), 1, "{:?}", old.problems);
        let p = &old.problems[0];
        assert!(
            p.starts_with("hilltop/build-it is next and no worker")
                && p.contains("no worker has held it for 11 min"),
            "{p}"
        );
        // Held back by the runner's own reason: health says that reason.
        let mut no = step(now - OPEN_UNHELD_MS - 60_000);
        no["no_measure"] = json!(true);
        let req = gp_mcp::steps::Runner {
            measure_required: true,
            ..r.clone()
        };
        let u = open_unheld(&[no], &[], &req, || None, Vec::new, now);
        assert!(
            u.problems[0].contains("what would measure it"),
            "{:?}",
            u.problems
        );
        // Newer than ten minutes: open, no problem yet.
        let new = look(&[step(now - 60_000)], &[]);
        assert_eq!(new.open.len(), 1);
        assert!(new.problems.is_empty(), "{:?}", new.problems);
        // A worker that ended a minute ago restarts the count.
        let ended = [json!({"step": step(0), "state": "done", "last_ms": now - 60_000})];
        assert!(look(&[step(0)], &ended).problems.is_empty());
        // A live worker on its row: neither open nor a problem.
        let live = [json!({"step": step(0), "state": "working", "pid": std::process::id()})];
        let held = look(&[step(0)], &live);
        assert!(held.open.is_empty() && held.problems.is_empty(), "{held:?}");
        // Nothing open: nothing.
        assert!(look(&[], &[]).open.is_empty());
    }

    /// On 2026-11-30 health filed a trouble row for a row 11 min after its
    /// last worker ended, while the runner
    /// still waited out its 15 min before the next. A row in that wait is
    /// open and no problem; past it, unheld, it is one again.
    #[test]
    fn a_row_resting_after_its_last_worker_is_no_problem() {
        use crate::serve::runner::AGAIN_AFTER_MS;
        let now = 50 * 3_600_000u64;
        let step = json!({"id": "s0000000000a1", "journey": "quest log", "who": "agent",
            "subject": "hilltop", "says": "Work on build-it.", "touches": ["row:hilltop/build-it"],
            "status": "next", "since_ms": now - 60 * 60_000, "no_measure": false});
        let r = gp_mcp::steps::Runner {
            on: true,
            max_workers: 2,
            fail_tries: 0,
            ..gp_mcp::steps::Runner::default()
        };
        let ended =
            |ago: u64| [json!({"step": step.clone(), "state": "done", "last_ms": now - ago})];
        let resting = open_unheld(
            std::slice::from_ref(&step),
            &ended(OPEN_UNHELD_MS + 60_000),
            &r,
            || None,
            Vec::new,
            now,
        );
        const { assert!(OPEN_UNHELD_MS + 60_000 < AGAIN_AFTER_MS) };
        assert_eq!(resting.open, ["hilltop/build-it"]);
        assert!(resting.problems.is_empty(), "{:?}", resting.problems);
        let past = open_unheld(
            std::slice::from_ref(&step),
            &ended(AGAIN_AFTER_MS + OPEN_UNHELD_MS + 60_000),
            &r,
            || None,
            Vec::new,
            now,
        );
        assert_eq!(past.problems.len(), 1, "{past:?}");
    }

    /// A row the runner passes over only because every worker slot is
    /// taken waits its turn: health lists it on a WAITING line and calls
    /// it no problem however long it has waited, so the trouble finder
    /// files no row (which would only wait for a slot too).
    #[test]
    fn a_row_waiting_for_a_full_runner_is_no_problem() {
        let now = 50 * 3_600_000u64;
        let step = |id: &str, row: &str| {
            json!({"id": id, "journey": "quest log", "who": "agent",
                "subject": "hilltop", "says": "Work on it.", "touches": [format!("row:hilltop/{row}")],
                "status": "next", "since_ms": now - 17 * 60_000, "no_measure": false})
        };
        let r = gp_mcp::steps::Runner {
            on: true,
            max_workers: 1,
            fail_tries: 0,
            ..gp_mcp::steps::Runner::default()
        };
        let busy = step("s0000000000b1", "at-work");
        let live = [json!({"step": busy, "state": "working", "pid": std::process::id()})];
        let waits = step("s0000000000b2", "waits");
        let u = open_unheld(&[busy, waits], &live, &r, || None, Vec::new, now);
        assert_eq!(u.open, ["hilltop/waits"]);
        assert!(u.problems.is_empty(), "{:?}", u.problems);
        assert_eq!(u.queued, ["hilltop/waits"]);
        let l = queued_line(&u).unwrap();
        assert!(
            l.starts_with("WAITING  1 row(s) wait for a worker slot, the runner's 1 being full")
                && l.ends_with(": hilltop/waits"),
            "{l}"
        );
        // A free slot: the runner starts it, and nothing waits.
        let two = gp_mcp::steps::Runner {
            max_workers: 2,
            ..r.clone()
        };
        let waits = step("s0000000000b2", "waits");
        let u = open_unheld(&[waits], &live, &two, || None, Vec::new, now);
        assert!(u.queued.is_empty() && queued_line(&u).is_none(), "{u:?}");
    }
}
