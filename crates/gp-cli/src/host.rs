//! `gp host`: the local runtime host (Milestone 3; docs/host.md). `serve`
//! runs it; `scenarios`, `record` and `search` are the same pieces run
//! once, without a server.
//!
//! Brought from game-printer's host.rs. gameprinter has no run recorder,
//! so `scenarios` no longer records metrics (its JSON is as before), and `--json` comes from main.rs through [`JSON_OUT`], since
//! `serve` prints its URL line as JSON with it.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use clap::{Args, Subcommand};
use serde_json::{Value, json};

use gp_evidence::Paths;
use gp_host::local::{HostConfig, LocalHost};
use gp_host::{Host, scenario};

use crate::Outcome;

/// Whether gp was given `--json`, set by main.rs before the command runs.
pub(crate) static JSON_OUT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[derive(Args, Clone)]
pub struct Where {
    /// The repo whose templates/ and baselines/ are read (default: the git
    /// work tree of the current directory).
    #[arg(long, value_name = "DIR")]
    repo: Option<PathBuf>,
    /// Where working copies are, outside any git work tree (default:
    /// $GP_HOME/work/mcp, the same as `gp mcp`).
    #[arg(long, value_name = "DIR")]
    work: Option<PathBuf>,
    /// The original's ROM, when it isn't found in $GP_ROM_DIR by hash.
    #[arg(long)]
    rom: Option<PathBuf>,
    /// The lifted assets (default: $GP_HOME/work/assets/<model.source>).
    #[arg(long, value_name = "DIR")]
    assets: Option<PathBuf>,
}

#[derive(Subcommand)]
pub enum HostCmd {
    /// Run the host on `127.0.0.1` for sessions and scenarios, background
    /// builds and playable links. It prints its URL, then serves until
    /// stopped.
    Serve {
        #[command(flatten)]
        at: Where,
        /// The port; 0 picks a free one.
        #[arg(long, default_value_t = 7710)]
        port: u16,
        /// Builds at once. They share one cargo target directory, so more
        /// than one mostly waits.
        #[arg(long, default_value_t = 1)]
        build_workers: usize,
        /// A build `build_publish` wrote (a folder holding manifest.json and
        /// index.html), made a playable link before the host serves, its
        /// address printed. Served under the public page's own headers
        /// (scripts/web/public/_headers), so it plays here as it would
        /// there. Example: --play $GP_HOME/work/mcp/.publish/my_hop/web-preview
        #[arg(long, value_name = "DIR")]
        play: Vec<PathBuf>,
        /// With --play: serve from a process of its own and return at once
        /// with each build's address and the PID. It stops by itself after
        /// --minutes. This is how an agent's tool serves a build.
        /// Example: --port 0 --background --play DIR
        #[arg(long, requires = "play")]
        background: bool,
        /// Stop serving after this many minutes (default: 60 with
        /// --background, else never).
        #[arg(long, value_name = "N")]
        minutes: Option<u64>,
    },
    /// Run a working copy's (or a template's) scenarios in parallel.
    Scenarios {
        #[command(flatten)]
        at: Where,
        /// The working copy, or with `--template` a template id.
        name: String,
        #[arg(long)]
        template: bool,
        /// Only these scenarios.
        #[arg(long = "scenario", value_name = "NAME")]
        names: Vec<String>,
    },
    /// Record a run of a working copy as a scenario in the copy: the
    /// variant's own baseline.
    Record {
        #[command(flatten)]
        at: Where,
        copy: String,
        /// The scenario's name.
        scenario: String,
        #[arg(long)]
        frames: Option<usize>,
        /// Button holds such as `right+b@10-`.
        #[arg(long = "hold", value_name = "SPAN")]
        holds: Vec<String>,
        #[arg(long)]
        baseline: Option<String>,
        /// State paths to pin (default: every counters. and rules. value).
        #[arg(long = "path", value_name = "PATH")]
        paths: Vec<String>,
        #[arg(long)]
        description: Option<String>,
    },
    /// Search for button holds that reach a goal in a working copy's own
    /// model, starting from a baseline's holds: a winning run for a
    /// variant, to record with `host record`.
    Search {
        #[command(flatten)]
        at: Where,
        copy: String,
        /// Start from this baseline of the model's source.
        #[arg(long)]
        baseline: Option<String>,
        /// Or from these holds (with `--frames`).
        #[arg(long = "hold", value_name = "SPAN")]
        holds: Vec<String>,
        #[arg(long)]
        frames: Option<usize>,
        /// The goal as PATH=VALUE, such as `rules.game.state=won`.
        #[arg(long, value_name = "PATH=VALUE")]
        goal: String,
        /// A number to push as far as it goes, such as `entities.player[0].x`.
        #[arg(long, value_name = "PATH")]
        progress: String,
        /// How far a hold's start may move either way, in frames.
        #[arg(long)]
        window: Option<i64>,
        #[arg(long)]
        rounds: Option<usize>,
    },
}

fn absolute(p: &Path) -> Result<PathBuf> {
    std::path::absolute(p).with_context(|| p.display().to_string())
}

fn config(at: &Where, paths: &Paths) -> Result<gp_mcp::Config> {
    let cwd = std::env::current_dir()?;
    let repo = crate::mcp::repo_for(at.repo.as_deref(), &cwd)?;
    let work = match &at.work {
        Some(w) => absolute(w)?,
        None => paths.home.join("work").join("mcp"),
    };
    let existing = work
        .ancestors()
        .find(|p| p.exists())
        .unwrap_or(Path::new("/"));
    if let Some(tree) = gp_evidence::paths::enclosing_git_work_tree(existing) {
        bail!(
            "{} is inside the git work tree {}; working copies go outside it",
            work.display(),
            tree.display()
        );
    }
    std::fs::create_dir_all(&work).with_context(|| format!("creating {}", work.display()))?;
    Ok(gp_mcp::Config {
        gp: std::env::current_exe().context("finding the gp binary")?,
        repo,
        work,
        home: paths.home.clone(),
        rom: at.rom.as_deref().map(absolute).transpose()?,
        assets: at.assets.as_deref().map(absolute).transpose()?,
        games: crate::roms_cmd::games_dir(None),
        worker_games: None,
    })
}

pub(crate) fn run(cmd: &HostCmd, paths: &Paths) -> Result<Outcome> {
    let json_out = JSON_OUT.load(std::sync::atomic::Ordering::Relaxed);
    match cmd {
        HostCmd::Serve {
            at,
            port,
            build_workers,
            play,
            background,
            minutes,
        } if *background => background_serve(
            at,
            (*port, play),
            *build_workers,
            minutes.unwrap_or(60),
            paths,
        ),
        HostCmd::Serve {
            at,
            port,
            build_workers,
            play,
            minutes,
            ..
        } => {
            if let Some(m) = *minutes {
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(m.saturating_mul(60)));
                    std::process::exit(0);
                });
            }
            serve(at, (*port, play), *build_workers, json_out, paths)
        }
        HostCmd::Scenarios {
            at,
            name,
            template,
            names,
        } => {
            let cfg = config(at, paths)?;
            let host = LocalHost::start(HostConfig::new(cfg)).map_err(anyhow::Error::msg)?;
            let r = host
                .run_scenarios(&scenario::Request {
                    copy: name.clone(),
                    template: *template,
                    names: names.clone(),
                    // gp --jobs N or GP_JOBS; else the cores, at most 8.
                    jobs: crate::pool::explicit(),
                })
                .map_err(anyhow::Error::msg)?;
            let mut text = String::new();
            for x in r["results"].as_array().into_iter().flatten() {
                let _ = writeln!(
                    text,
                    "{} {}",
                    if x["ok"] == true { "pass" } else { "FAIL" },
                    x["name"].as_str().unwrap_or("")
                );
                if let Some(e) = x["error"].as_str() {
                    let _ = writeln!(text, "    {e}");
                }
                for c in x["checks"].as_array().into_iter().flatten() {
                    if c["ok"] != true {
                        let _ = writeln!(
                            text,
                            "    {} (got {})",
                            c["expect"].as_str().unwrap_or(""),
                            c["got"]
                        );
                    }
                }
            }
            let _ = write!(
                text,
                "{} scenarios, {} passed, {} failed; {} threads, {} ms (serial {} ms); object {}",
                r["scenarios"],
                r["passed"],
                r["failed"],
                r["jobs"],
                r["millis"]["wall"],
                r["millis"]["serial"],
                r["store_object"].as_str().unwrap_or("")
            );
            Ok(Outcome {
                exit: u8::from(r["ok"] != true),
                json: r,
                text,
            })
        }
        HostCmd::Record {
            at,
            copy,
            scenario: name,
            frames,
            holds,
            baseline,
            paths: state_paths,
            description,
        } => {
            let cfg = config(at, paths)?;
            let host = LocalHost::start(HostConfig::new(cfg)).map_err(anyhow::Error::msg)?;
            let r = host
                .record_scenario(&scenario::Record {
                    copy: copy.clone(),
                    name: name.clone(),
                    description: description.clone(),
                    frames: *frames,
                    holds: holds.clone(),
                    baseline: baseline.clone(),
                    paths: state_paths.clone(),
                    overwrite: false,
                })
                .map_err(anyhow::Error::msg)?;
            let text = format!(
                "recorded `{name}` ({} frames, state hash {}) in {}",
                r["frames"],
                r["state_hash"].as_str().unwrap_or(""),
                r["written"].as_str().unwrap_or("")
            );
            Ok(Outcome::ok(r, text))
        }
        HostCmd::Search {
            at,
            copy,
            baseline,
            holds,
            frames,
            goal,
            progress,
            window,
            rounds,
        } => {
            let (goal_path, goal_value) = goal
                .split_once('=')
                .ok_or_else(|| anyhow!("--goal is PATH=VALUE, such as rules.game.state=won"))?;
            let cfg = config(at, paths)?;
            let host = LocalHost::start(HostConfig::new(cfg)).map_err(anyhow::Error::msg)?;
            let r = host
                .search_inputs(&gp_host::search::Search {
                    copy: copy.clone(),
                    baseline: baseline.clone(),
                    holds: holds.clone(),
                    frames: *frames,
                    goal_path: goal_path.to_owned(),
                    goal_value: goal_value.to_owned(),
                    progress_path: progress.clone(),
                    window: *window,
                    rounds: *rounds,
                })
                .map_err(anyhow::Error::msg)?;
            let hold_args: Vec<String> = r["holds"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|h| h.as_str().map(|h| format!("--hold {h}")))
                .collect();
            let text = format!(
                "{} after {} tries; progress {}; {}\nrecord it: gp host record {copy} NAME --frames {} {}",
                if r["goal_met"] == true {
                    "goal met"
                } else {
                    "goal NOT met"
                },
                r["tries"],
                r["progress"],
                r["note"].as_str().unwrap_or(""),
                r["frames"],
                hold_args.join(" ")
            );
            Ok(Outcome {
                exit: u8::from(r["goal_met"] != true),
                json: r,
                text,
            })
        }
    }
}

/// `gp host serve --background`: the host started as a process of its
/// own, which stops after `minutes`, and each build's address once it
/// answers (GitHub issue 469).
fn background_serve(
    at: &Where,
    (port, play): (u16, &[PathBuf]),
    build_workers: usize,
    minutes: u64,
    paths: &Paths,
) -> Result<Outcome> {
    let dir = paths.home.join("work").join("host");
    std::fs::create_dir_all(&dir).with_context(|| dir.display().to_string())?;
    let log_file = dir.join(format!("serve-{}.log", std::process::id()));
    let log = std::fs::File::create(&log_file)?;
    let mut cmd = std::process::Command::new(std::env::current_exe()?);
    cmd.args(["--json", "host", "serve", "--port"])
        .arg(port.to_string())
        .arg("--build-workers")
        .arg(build_workers.to_string())
        .arg("--minutes")
        .arg(minutes.to_string());
    for (flag, v) in [
        ("--repo", &at.repo),
        ("--work", &at.work),
        ("--rom", &at.rom),
        ("--assets", &at.assets),
    ] {
        if let Some(v) = v {
            cmd.arg(flag).arg(absolute(v)?);
        }
    }
    for p in play {
        cmd.arg("--play").arg(absolute(p)?);
    }
    cmd.stdin(std::process::Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    gp_mcp::proc::own_group(&mut cmd);
    let mut child = cmd.spawn().context("starting the host")?;
    // Its first line is its address and each build's.
    let t0 = std::time::Instant::now();
    let said = loop {
        let text = std::fs::read_to_string(&log_file).unwrap_or_default();
        let line = (text.lines()).find_map(|l| serde_json::from_str::<Value>(l).ok());
        if let Some(v) = line.filter(|v| v["listening"] == true) {
            break v;
        }
        if child.try_wait()?.is_some() || t0.elapsed() > std::time::Duration::from_secs(30) {
            let _ = child.kill();
            bail!(
                "the host didn't start serving: {}",
                text.trim().lines().last().unwrap_or("it said nothing")
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    let pid = child.id();
    let mut text = String::new();
    for (p, g) in play
        .iter()
        .zip(said["play"].as_array().into_iter().flatten())
    {
        let _ = writeln!(
            text,
            "playing {} at {}",
            p.display(),
            g.as_str().unwrap_or("")
        );
    }
    let _ = write!(
        text,
        "Served under the page's own headers from PID {pid} for {minutes} minutes, then it stops by itself; `kill {pid}` stops it sooner."
    );
    Ok(Outcome::ok(
        json!({ "url": said["url"], "play": said["play"], "pid": pid, "minutes": minutes }),
        text,
    ))
}

fn serve(
    at: &Where,
    (port, play): (u16, &[PathBuf]),
    build_workers: usize,
    json_out: bool,
    paths: &Paths,
) -> Result<Outcome> {
    let cfg = config(at, paths)?;
    let mut hc = HostConfig::new(cfg);
    hc.build_workers = build_workers;
    let shown = json!({ "repo": hc.mcp.repo, "work": hc.mcp.work, "dir": hc.dir });
    let host = LocalHost::start(hc).map_err(anyhow::Error::msg)?;
    let mut links = Vec::new();
    for dir in play {
        links.push(host.register_link(dir).map_err(anyhow::Error::msg)?);
    }
    gp_host::http::serve(host, port, |addr| {
        // The first line is the URL, for a script that started the host;
        // then each build's address, opened from its own files.
        let games: Vec<String> = links
            .iter()
            .map(|l| format!("http://{addr}{}index.html?files=here", l.path))
            .collect();
        if json_out {
            println!(
                "{}",
                json!({ "url": format!("http://{addr}"), "listening": true, "play": games })
            );
        } else {
            println!("gp host listening on http://{addr}/");
            for (l, g) in links.iter().zip(&games) {
                println!("playing {} at {g}", l.dir.display());
            }
        }
        let _ = std::io::Write::flush(&mut std::io::stdout());
    })
    .map_err(anyhow::Error::msg)?;
    Ok(Outcome::ok(shown as Value, String::new()))
}
