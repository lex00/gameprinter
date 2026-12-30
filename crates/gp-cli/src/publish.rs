//! The published gp: `$GP_HOME/bin/gp`, a link to `$GP_HOME/bin/gp-<commit>`,
//! which `gp self publish` moves (docs/landing.md, "Published builds").
//! A publish never goes backwards, and each one that takes the link is a
//! line of `$GP_HOME/bin/published.jsonl` (docs/loop.md, "One line
//! publishes gp").

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use clap::Subcommand;
use gp_evidence::Paths;
use serde_json::json;

use crate::Outcome;
use crate::git::git;

/// How many earlier builds are kept beside the linked one.
const KEEP: usize = 8;

#[derive(Subcommand)]
pub enum SelfCmd {
    /// Publish this binary as the build of the commit checked out here, as
    /// a change to gp is published once it lands (docs/landing.md, "A commit
    /// lands it"). `just publish` builds and publishes in one. Refuses a
    /// tree with uncommitted changes, a commit that doesn't contain the
    /// published one, and a binary built before the commit's sources last
    /// changed.
    Publish,
    /// Write the command list, CLI.md, from the commands gp has. With
    /// --check, fail if the file differs.
    Docs {
        /// The file to write or check (default CLI.md here).
        #[arg(default_value = "CLI.md")]
        file: PathBuf,
        /// Write nothing; exit 1 if the file differs.
        #[arg(long)]
        check: bool,
    },
    /// Write every format's JSON Schema into DIR, one file per format with
    /// no version in its name, as schema/README.md says. `just docs` runs
    /// it on the schema/ folder.
    Schemas {
        /// The folder to write or check (default schema here).
        #[arg(default_value = "schema")]
        dir: PathBuf,
        /// Write nothing; exit 1 if a file is stale or missing, or a JSON
        /// file in DIR is no format's.
        #[arg(long)]
        check: bool,
    },
    /// Print the named features this build knows as Markdown (the source
    /// of docs/features.md, which `just docs` writes).
    Features,
    /// Print every command this gp has, from its own command tree: each
    /// one's words, help, and arguments and flags with their kinds, for
    /// `gp mcp`'s gp_commands and gp_run (docs/mcp.md, "Every command").
    Commands,
    /// Write the runtime shell's generated files (docs/shell.md): the
    /// storage interface's bindings from wit/shell/storage.wit (a Rust
    /// trait in gp-present and the JavaScript host's check) and the web
    /// preview's copy of the key table (scripts/web/page/shell-keys.js).
    /// Run in the repo; `just docs` runs it.
    Shell {
        /// Write nothing; exit 1 if a file is stale.
        #[arg(long)]
        check: bool,
    },
    /// Say what works on this machine and what doesn't, in plain words:
    /// gp's home, an agent (whether one connected to gp mcp this week,
    /// which agents this machine has, and the line that connects one), your
    /// ROMs, a games folder, curl, git, Rust, the build sandbox, Node, a
    /// headless browser and MAME, each with what needs it and how to get
    /// it; then it uses what a released gp carries, from its bundle alone
    /// with the checkout gp was built from hidden: the page's files, the
    /// templates, the module kit, a module built from it (when Rust and the
    /// sandbox are here) and the page's server answering on a free port,
    /// each ready, failed with the path it tried, or skipped and why; then
    /// whether this machine is ready to make a theme, make a game, or port
    /// one. A gp built from source carries no bundle: it uses the checkout
    /// it was built from in its place, says so on its first line, and fails
    /// when that checkout is gone. A use it skipped is named on a line of
    /// its own at the end. Writes only under $GP_HOME. Exits 1 when gp
    /// can't write its home folder or a use failed (or, with --strict, was
    /// skipped). Example: gp self check
    Check {
        /// Check this gp as a released one, from its bundle alone with the
        /// checkout it was built from hidden, even when it was built from
        /// source (the release's own check of its archive).
        #[arg(long)]
        as_installed: bool,
        /// Count a use it skipped (a module built from the kit, on a
        /// machine without Rust or the sandbox) as failed, and exit 1 for
        /// it: the release job's check, where every use must run.
        #[arg(long)]
        strict: bool,
    },
}

pub(crate) fn run(cmd: &SelfCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
        SelfCmd::Check {
            as_installed,
            strict,
        } => crate::self_check::run(paths, *as_installed, *strict),
        SelfCmd::Publish => self_publish(paths),
        SelfCmd::Docs { file, check } => crate::cli_doc::run(file, *check),
        SelfCmd::Schemas { dir, check } => crate::schemas::run(dir, *check),
        SelfCmd::Commands => crate::cli_tree::run(),
        SelfCmd::Features => {
            let md = crate::schemas::features_markdown();
            Ok(Outcome::ok(
                serde_json::json!({ "markdown": md }),
                md.trim_end().to_owned(),
            ))
        }
        SelfCmd::Shell { check } => {
            let here = std::env::current_dir()?;
            let Some(repo) = here.ancestors().find(|d| d.join("wit/shell").is_dir()) else {
                anyhow::bail!(
                    "run gp self shell inside the gameprinter repo (it reads wit/shell/)"
                );
            };
            crate::docs_shell::run(repo, *check)
        }
    }
}

/// What `$GP_HOME/bin/gp` points at, with its commit.
fn commit_of(real: &Path) -> Option<String> {
    real.file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_prefix("gp-"))
        .map(str::to_owned)
}

/// Why the gp at `exe` can't be published as the build of `commit`: it
/// is a build published already, of another commit. Publishing it would
/// name an old build by the new commit, and the commit's change would be
/// missing from the published gp with nothing to show it (GitHub issue
/// 418).
fn not_this_commits(exe: &Path, bin: &Path, commit: &str) -> Option<String> {
    let real = fs::canonicalize(exe).unwrap_or_else(|_| exe.to_owned());
    let bin = fs::canonicalize(bin).unwrap_or_else(|_| bin.to_owned());
    let of = commit_of(&real).filter(|_| real.parent() == Some(bin.as_path()))?;
    (!commit.starts_with(&of)).then(|| {
        format!(
            "refused: this gp is the published build of {of}, not a build of {}. Build the commit and publish that: just publish (cargo build --profile fastdev -p gp-cli, then target/fastdev/gp self publish).",
            &commit[..commit.len().min(12)]
        )
    })
}

/// Why the gp at `exe` can't be published as the build of `commit`, the
/// one checked out clean in `tree`: cargo's own list of what it was built
/// from (the dep-info file cargo writes beside a binary, `gp.d`) doesn't
/// say it was built from these sources. One of them changed after it was
/// built, or the list names another checkout's, or there is no list (a
/// copy of a build). On 2026-12-27 a gp built five hours before
/// its commit was published under the commit's name, a flag the commit
/// added missing from it, with nothing to show it (GitHub issue 413). A
/// build made before the commit from the same files passes: a commit
/// doesn't touch them. None for the published build of `commit` itself,
/// checked when it was placed, and for a tree that isn't gp's source.
fn built_before(exe: &Path, bin: &Path, tree: &Path, commit: &str) -> Option<String> {
    let main = fs::canonicalize(tree.join("crates/gp-cli/src/main.rs")).ok()?;
    let real = fs::canonicalize(exe).unwrap_or_else(|_| exe.to_owned());
    let bin = fs::canonicalize(bin).unwrap_or_else(|_| bin.to_owned());
    if real.parent() == Some(bin.as_path()) && commit_of(&real).is_some() {
        return None;
    }
    let short = &commit[..commit.len().min(12)];
    let refused = |why: String| {
        Some(format!(
            "refused: {why}, so this gp ({}) can't be named a build of {short}. Build the commit and publish that: just publish (cargo build --profile fastdev -p gp-cli, then target/fastdev/gp self publish).",
            real.display()
        ))
    };
    let list = real.with_extension("d");
    let Ok(text) = fs::read_to_string(&list) else {
        return refused(format!(
            "cargo's list of the files it was built from ({}) isn't beside it",
            list.display()
        ));
    };
    let Ok(built) = fs::metadata(&real).and_then(|m| m.modified()) else {
        return refused("when it was built can't be read".to_owned());
    };
    // `TARGET: FILE FILE ...`, a space in a path written `\ `.
    let files: Vec<PathBuf> = text
        .lines()
        .filter_map(|l| l.split_once(": "))
        .flat_map(|(_, files)| {
            files
                .replace("\\ ", "\0")
                .split(' ')
                .filter(|f| !f.is_empty())
                .map(|f| PathBuf::from(f.replace('\0', " ")))
                .collect::<Vec<_>>()
        })
        .collect();
    if !files
        .iter()
        .any(|f| fs::canonicalize(f).is_ok_and(|f| f == main))
    {
        return refused(format!(
            "it wasn't built from {} (a build of another checkout)",
            tree.display()
        ));
    }
    // A listed file that is gone isn't held against it: the list also
    // holds what a build script asked cargo to watch, there or not, and a
    // source deleted takes its `mod` line with it, a change to a file
    // that is there.
    let newer = files.iter().find(|f| {
        fs::metadata(f)
            .and_then(|m| m.modified())
            .is_ok_and(|at| at > built)
    })?;
    refused(format!("{} changed after it was built", newer.display()))
}

fn self_publish(paths: &Paths) -> Result<Outcome> {
    let cwd = std::env::current_dir()?;
    let top = PathBuf::from(git(&cwd, &["rev-parse", "--show-toplevel"])?);
    // A loop worker never publishes from the release worktree (GitHub
    // issue 270).
    crate::release_tree::refuse_worker(&paths.home, &top, "publish")?;
    if !git(&top, &["status", "--porcelain"])?.is_empty() {
        bail!(
            "{} has uncommitted changes, so a build of it has no commit to be named by",
            top.display()
        );
    }
    let commit = git(&top, &["rev-parse", "HEAD"])?;
    let branch = git(&top, &["rev-parse", "--abbrev-ref", "HEAD"])?;
    let onto = (branch != "HEAD").then_some(branch.as_str());
    if let Some(why) = not_this_commits(&std::env::current_exe()?, &paths.home.join("bin"), &commit)
    {
        bail!(why);
    }
    if let Some(why) = built_before(
        &std::env::current_exe()?,
        &paths.home.join("bin"),
        &top,
        &commit,
    ) {
        bail!(why);
    }
    // The players the page plays with, built from this commit's sources
    // when target/play-web isn't, so they are published with the page that
    // calls them.
    let mut lines = Vec::new();
    if let Some(source) = players_source(&top).map_err(|e| anyhow::anyhow!(e))? {
        let built = ensure_players(&top, &source, |tree| {
            for args in [&[][..], &["--arcade"][..]] {
                eprintln!(
                    "building the players: scripts/web/build-play.sh {}",
                    args.join(" ")
                );
                let ok = std::process::Command::new("bash")
                    .arg(tree.join(BUILD_PLAY))
                    .args(args)
                    .current_dir(tree)
                    .status()
                    .map_err(|e| format!("{BUILD_PLAY}: {e}"))?
                    .success();
                if !ok {
                    return Err(format!("{BUILD_PLAY} {} failed", args.join(" ")));
                }
            }
            Ok(())
        })
        .map_err(|e| anyhow::anyhow!("{e}, so nothing is published"))?;
        lines.extend(built);
    }
    // The play build's pieces, from this commit's sources, so a game's
    // build never compiles gp from a checkout being changed (GitHub issue
    // 353), and the kit its own code is built from, for the same reason.
    if let Some(source) = play_build_source(&top).map_err(|e| anyhow::anyhow!(e))? {
        let built = ensure_made(&top, &PLAY_BUILD_MADE, &source, |tree| {
            build_play_build(tree, &paths.home)
        })
        .map_err(|e| anyhow::anyhow!("{e}, so nothing is published"))?;
        lines.push(built);
        let kit = crate::module::own_kit(&paths.home)?;
        lines.push(format!("the module kit of this gp is {}", kit.display()));
    }
    let line = publish(
        &paths.home,
        &std::env::current_exe()?,
        &commit,
        &top,
        &top,
        onto,
        &mut lines,
    )?;
    Ok(Outcome::ok(
        json!({"published": line.clone(), "lines": lines}),
        lines.join("\n"),
    ))
}

/// Copies `binary` to `home/bin/gp-<commit>`, and the page's files from
/// `tree` (the checkout it was built in, at `commit`) beside it, points the
/// link at it and adds its line to the publish log ([`log_file`]). A
/// publish never goes backwards: a `commit` that doesn't contain the one
/// published (the link's, else the log's last) is refused before anything
/// is written, naming both, whether it is older (a slow gate finishing
/// late) or of another line (a history rebased under the link, or a
/// branch the published one isn't on). `repo` answers which commit holds
/// which (issue 171: on 2026-12-05 two lines published gp in turn, five
/// builds in 21 minutes, none holding the one before). While the home has
/// an in-progress branch, a build landed on another branch is published
/// beside it and never takes the link (crate::in_progress::holds_link).
pub(crate) fn publish(
    home: &Path,
    binary: &Path,
    commit: &str,
    repo: &Path,
    tree: &Path,
    onto: Option<&str>,
    lines: &mut Vec<String>,
) -> Result<String> {
    let bin = home.join("bin");
    fs::create_dir_all(&bin)?;
    let short = &commit[..12];
    let link = bin.join("gp");
    // While a branch is in progress its builds hold the link: a build
    // landed on main (or any other branch) is published beside it only
    // (crate::in_progress).
    let beside = crate::in_progress::holds_link(home, onto);
    let held = fs::read_link(&link)
        .ok()
        .and_then(|p| commit_of(&p))
        .or_else(|| last_published(home));
    if beside.is_none()
        && let Some(old) = &held
    {
        refuse_backwards(repo, old, commit)?;
    }
    // The page's files first: a tree missing one publishes nothing, so no
    // build is ever published without them, and a gp serve that moves onto
    // the build finds them there.
    if let Some(l) = publish_pages(&bin, short, tree)? {
        lines.push(l);
    }
    let dest = bin.join(format!("gp-{short}"));
    // A new file renamed into place: rewriting a Mach-O in place keeps its
    // inode, and macOS kills its next launch for a stale signature.
    let tmp = bin.join(format!("gp-{short}.tmp{}", std::process::id()));
    fs::copy(binary, &tmp).with_context(|| format!("copying {}", binary.display()))?;
    fs::rename(&tmp, &dest)?;
    if let Some(why) = beside {
        let line = format!("published {short} at {}; {why}", dest.display());
        lines.push(line.clone());
        prune(&bin, &link);
        return Ok(line);
    }
    point_at(&bin, &link, short)?;
    let replaced = held
        .as_deref()
        .map(|old| git(repo, &["rev-parse", old]).unwrap_or_else(|_| old.to_owned()));
    if replaced.as_deref() != Some(commit) {
        append_log(home, commit, replaced.as_deref(), onto);
    }
    let line = format!("published {short} as {}", link.display());
    lines.push(line.clone());
    prune(&bin, &link);
    Ok(line)
}

/// Refuses `commit` unless it contains `published` (the build published
/// now, a commit or its first 12 digits): the same commit, or one after it
/// on its line. Its error names both.
fn refuse_backwards(repo: &Path, published: &str, commit: &str) -> Result<()> {
    let short = &commit[..commit.len().min(12)];
    let old = &published[..published.len().min(12)];
    if git(
        repo,
        &["cat-file", "-e", &format!("{published}^{{commit}}")],
    )
    .is_err()
    {
        bail!(
            "refused: the published gp is of {old}, a commit {} doesn't have, so it can't say that {short} contains it. Fetch it (git fetch origin), or publish from the checkout that has it.",
            repo.display()
        );
    }
    if git(repo, &["merge-base", "--is-ancestor", published, commit]).is_err() {
        bail!(
            "refused: {short} doesn't contain the published {old}, so publishing it would take gp backwards or onto another line. Publish a commit that holds {old}: merge or rebase onto it (one line publishes gp: the owner's work branch, pushed to main)."
        );
    }
    Ok(())
}

/// The publish log, `$GP_HOME/bin/published.jsonl`: a line per build that
/// took the link, `{"commit", "replaced", "at_ms", "branch"}` (issue 171).
/// "Never backwards" is a check over it ([`log_goes_forward`]), and gp
/// serve's move, a port run's pin and gp loop health read it.
pub(crate) fn log_file(home: &Path) -> PathBuf {
    home.join("bin").join("published.jsonl")
}

/// The publish log's lines, oldest first; empty when there is none.
pub(crate) fn published_log(home: &Path) -> Vec<serde_json::Value> {
    fs::read_to_string(log_file(home))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// The commit the publish log names last.
pub(crate) fn last_published(home: &Path) -> Option<String> {
    published_log(home)
        .last()
        .and_then(|l| l["commit"].as_str().map(str::to_owned))
}

fn append_log(home: &Path, commit: &str, replaced: Option<&str>, branch: Option<&str>) {
    let line = json!({
        "commit": commit,
        "replaced": replaced,
        "at_ms": gp_mcp::asks::now_ms(),
        "branch": branch,
    });
    let _ = gp_evidence::jsonl::append_value(&log_file(home), &line);
}

/// Whether the publish log goes forward: each line's `replaced` is the
/// line before's `commit`. The first line that doesn't, as words; Ok when
/// every one does.
pub(crate) fn log_goes_forward(log: &[serde_json::Value]) -> std::result::Result<(), String> {
    for w in log.windows(2) {
        let (before, after) = (&w[0]["commit"], &w[1]["replaced"]);
        if before != after {
            return Err(format!(
                "the publish log's line for {} replaced {}, not the {} published before it",
                w[1]["commit"].as_str().unwrap_or("?"),
                after.as_str().unwrap_or("nothing"),
                before.as_str().unwrap_or("?")
            ));
        }
    }
    Ok(())
}

/// How many builds were published after `build` (a `bin/gp-COMMIT` file of
/// `home`): the publish log's lines after its commit's last one, else (a
/// build from before the log) the builds in bin/ written after it. None
/// when it can't be told. Pruning keeps [`KEEP`] builds beside the linked
/// one, so a count by the files past that reads as at least that many.
pub(crate) fn builds_after(home: &Path, build: &Path) -> Option<usize> {
    let bin = home.join("bin");
    let name = build.file_name()?.to_str()?;
    if let Some(short) = name.strip_prefix("gp-").filter(|s| !s.is_empty()) {
        let log = published_log(home);
        if let Some(i) = log
            .iter()
            .rposition(|l| l["commit"].as_str().is_some_and(|c| c.starts_with(short)))
        {
            return Some(log.len() - 1 - i);
        }
    }
    let at = fs::metadata(bin.join(name)).ok()?.modified().ok()?;
    let n = fs::read_dir(&bin)
        .ok()?
        .flatten()
        .filter(|e| {
            e.file_name().to_str().is_some_and(|n| {
                n.starts_with("gp-") && !n.contains(".tmp") && !n.ends_with(".pages")
            })
        })
        .filter_map(|e| e.metadata().ok()?.modified().ok())
        .filter(|t| *t > at)
        .count();
    Some(n)
}

/// The page's own files a published gp serves, from the tree it was
/// built in. They are copied beside the build so the page changes only
/// when gp is published, whatever that tree holds after.
pub(crate) const PAGES: [&str; 2] = ["mechanic", "editor/dist"];

/// The player modules the page plays with, as scripts/web/build-play.sh
/// builds them into [`PLAY_WEB`]: the NES player, the arcade player (an
/// arcade game's sound board among its exports) and the controls. gp serve
/// serves the ones published beside it (crate::repo::player_file).
pub(crate) const PLAYERS: [&str; 3] = ["gp_play.wasm", "gp_arcade_play.wasm", "gp_controls.wasm"];

/// Where a tree's players are built, and the folder they are published in
/// beside the page's files.
pub(crate) const PLAY_WEB: &str = "target/play-web";

/// The script that builds the players.
const BUILD_PLAY: &str = "scripts/web/build-play.sh";

/// The crates the players are built from: theirs and every crate they
/// depend on by path, not their dev-dependencies.
const PLAYER_CRATES: [&str; 3] = [
    "crates/gp-play",
    "crates/gp-arcade-play",
    "crates/gp-controls",
];

/// The script that builds the play build's modules.
const BUILD_PREVIEW: &str = "scripts/web/build-preview.sh";

/// The play build's pieces (gp_mcp::publish::PLAY_BUILD), as
/// [`build_play_build`] makes them in a tree.
const PLAY_BUILD_MADE: Made = Made {
    what: "the play build's pieces",
    dir: "target/play-build",
    files: &[
        "gp-web-prep",
        "web/index.html",
        "web/preview.js",
        "web/gp_web.wasm",
        "web/gp_board.wasm",
        "web/gp_controls.wasm",
    ],
};

/// The players ([`PLAYERS`]).
const PLAYERS_MADE: Made = Made {
    what: "the players",
    dir: PLAY_WEB,
    files: &PLAYERS,
};

/// Files a tree builds into a folder of its target/, which a
/// `.built-from` there says the sources of.
struct Made {
    what: &'static str,
    dir: &'static str,
    files: &'static [&'static str],
}

impl Made {
    fn mark(&self, tree: &Path) -> PathBuf {
        tree.join(self.dir).join(".built-from")
    }

    /// The first of the files the folder lacks.
    fn missing(&self, tree: &Path) -> Option<&'static str> {
        self.files
            .iter()
            .copied()
            .find(|f| !tree.join(self.dir).join(f).is_file())
    }

    /// Whether the folder holds every file, built from `source`.
    fn is_from(&self, tree: &Path, source: &str) -> bool {
        self.missing(tree).is_none()
            && fs::read_to_string(self.mark(tree)).is_ok_and(|s| s.trim() == source.trim())
    }
}

/// The sources `tree`'s play build pieces are built from, as
/// [`players_source`] says the players'. None when `tree` has no
/// [`BUILD_PREVIEW`].
fn play_build_source(tree: &Path) -> std::result::Result<Option<String>, String> {
    if !tree.join(BUILD_PREVIEW).is_file() {
        return Ok(None);
    }
    sources_of(
        tree,
        &["crates/gp-web", "crates/gp-web-board", "crates/gp-controls"],
        &["Cargo.lock", BUILD_PREVIEW, "scripts/web/page"],
    )
    .map(Some)
}

/// Builds [`PLAY_BUILD_MADE`] in `tree`: the page's modules and scripts by
/// [`BUILD_PREVIEW`], shrunk when this machine has the web tools, and
/// gp-web-prep in the profile published builds have.
fn build_play_build(tree: &Path, home: &Path) -> std::result::Result<(), String> {
    use gp_mcp::publish::{PREP, SHRUNK, WEB, web_tools_here};
    let out = tree.join(PLAY_BUILD_MADE.dir);
    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let run = |c: &mut std::process::Command, what: &str| {
        eprintln!("building the play build's pieces: {what}");
        match c.current_dir(tree).status() {
            Ok(s) if s.success() => Ok(()),
            Ok(s) => Err(format!("{what} failed ({s})")),
            Err(e) => Err(format!("{what}: {e}")),
        }
    };
    let tools = web_tools_here(home);
    let mut modules = std::process::Command::new("bash");
    modules.arg(tree.join(BUILD_PREVIEW)).arg(out.join(WEB));
    if let Some(t) = &tools {
        modules.env("WEB_TOOLS", t);
    }
    run(&mut modules, BUILD_PREVIEW)?;
    let target = tree.join("target");
    let mut prep = std::process::Command::new("cargo");
    prep.args(["build", "-q", "--locked", "--profile", "fastdev"])
        .args(["-p", "gp-web", "--bin", PREP, "--target-dir"])
        .arg(&target);
    run(&mut prep, "cargo build --bin gp-web-prep")?;
    let exe = format!("{PREP}{}", std::env::consts::EXE_SUFFIX);
    let built = target.join("fastdev").join(exe);
    fs::copy(&built, out.join(PREP)).map_err(|e| format!("copying {}: {e}", built.display()))?;
    if tools.is_some() {
        fs::write(out.join(SHRUNK), "").map_err(|e| format!("{SHRUNK}: {e}"))?;
    }
    Ok(())
}

/// The sources `tree`'s players are built from, at its HEAD: each folder
/// of [`PLAYER_CRATES`] and the crates they depend on by path, the lock
/// and [`BUILD_PLAY`], one `PATH HASH` line each (git's hash of it), in
/// order. A change anywhere else builds nothing. None when `tree` has no
/// [`BUILD_PLAY`].
pub(crate) fn players_source(tree: &Path) -> std::result::Result<Option<String>, String> {
    if !tree.join(BUILD_PLAY).is_file() {
        return Ok(None);
    }
    sources_of(tree, &PLAYER_CRATES, &["Cargo.lock", BUILD_PLAY]).map(Some)
}

/// `crates` of `tree` and every crate they depend on by path, and `files`
/// (or folders), at its HEAD: one `PATH HASH` line each, in order.
fn sources_of(tree: &Path, crates: &[&str], files: &[&str]) -> std::result::Result<String, String> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut todo: Vec<PathBuf> = crates.iter().map(PathBuf::from).collect();
    while let Some(dir) = todo.pop() {
        if dirs.contains(&dir) {
            continue;
        }
        let toml = tree.join(&dir).join("Cargo.toml");
        let text = fs::read_to_string(&toml).map_err(|e| format!("{}: {e}", toml.display()))?;
        let doc: toml::Table =
            toml::from_str(&text).map_err(|e| format!("{}: {e}", toml.display()))?;
        let mut deps: Vec<&toml::Value> = Vec::new();
        for (k, v) in &doc {
            if k == "dependencies" || k == "build-dependencies" {
                deps.extend(v.as_table().into_iter().flat_map(|t| t.values()));
            } else if k == "target" {
                for t in v.as_table().into_iter().flat_map(|t| t.values()) {
                    for key in ["dependencies", "build-dependencies"] {
                        deps.extend(
                            t.get(key)
                                .and_then(|d| d.as_table())
                                .into_iter()
                                .flat_map(|d| d.values()),
                        );
                    }
                }
            }
        }
        for d in deps {
            if let Some(path) = d.get("path").and_then(|p| p.as_str()) {
                // Normal form, inside the tree: `crates/a/../b` is `crates/b`.
                let mut out = PathBuf::new();
                for c in dir.join(path).components() {
                    match c {
                        std::path::Component::ParentDir => {
                            out.pop();
                        }
                        std::path::Component::CurDir => {}
                        c => out.push(c),
                    }
                }
                todo.push(out);
            }
        }
        dirs.push(dir);
    }
    let mut parts: Vec<String> = dirs
        .iter()
        .map(|d| d.to_string_lossy().into_owned())
        .chain(files.iter().map(|f| (*f).to_owned()))
        .collect();
    parts.sort();
    let mut lines = Vec::new();
    for rel in parts {
        let hash =
            git(tree, &["rev-parse", &format!("HEAD:{rel}")]).map_err(|e| format!("{e:#}"))?;
        lines.push(format!("{rel} {hash}"));
    }
    Ok(lines.join("\n"))
}

/// Makes sure `tree`'s [`PLAY_WEB`] holds the [`PLAYERS`] built from
/// `source` ([`players_source`]), by [`ensure_made`]; `build` runs
/// [`BUILD_PLAY`], NES and arcade. A player built by hand, with no mark, is
/// built again, since nothing says what it was built from: on 2026-12-09 gp
/// serve served a gp_arcade_play.wasm built on 2026-12-03 beside a page of
/// f56f64c7 that called its new exports, and a theme's scene tune played
/// silent.
pub(crate) fn ensure_players(
    tree: &Path,
    source: &str,
    build: impl FnOnce(&Path) -> std::result::Result<(), String>,
) -> std::result::Result<Option<String>, String> {
    ensure_made(tree, &PLAYERS_MADE, source, build).map(Some)
}

/// Makes sure `tree` holds `made`'s files built from `source`: kept when
/// its mark names `source`, else `build` runs in `tree`, which must leave
/// every file, and the folder is marked with `source`.
fn ensure_made(
    tree: &Path,
    made: &Made,
    source: &str,
    build: impl FnOnce(&Path) -> std::result::Result<(), String>,
) -> std::result::Result<String, String> {
    let Made { what, dir, .. } = made;
    if made.is_from(tree, source) {
        return Ok(format!("{what} kept: {dir} is built from these sources"));
    }
    // A build that stops half way leaves no mark, so the next one builds.
    let mark = made.mark(tree);
    let _ = fs::remove_file(&mark);
    build(tree)?;
    if let Some(f) = made.missing(tree) {
        return Err(format!("the build of {what} left no {dir}/{f}"));
    }
    fs::write(&mark, format!("{}\n", source.trim()))
        .map_err(|e| format!("{}: {e}", mark.display()))?;
    Ok(format!("{what} built into {dir} from their sources"))
}

/// The parts of [`PAGES`] `tree` must publish: mechanic/ when it has one,
/// and editor/dist when it has the editor (editor/package.json) or a
/// built one. The tool's own tree has both; a tree with neither has no page.
fn page_parts(tree: &Path) -> Vec<&'static str> {
    PAGES
        .into_iter()
        .filter(|rel| {
            let there = tree.join(rel).is_dir();
            there || (*rel == "editor/dist" && tree.join("editor/package.json").is_file())
        })
        .collect()
}

/// Copies the page's files ([`page_parts`]) from `tree` to
/// bin/gp-<short>.pages/, whole or not at all (crate::repo::page_files
/// reads them): one missing, such as an editor/dist never built, fails
/// the publish naming it, and nothing is copied. None when `tree` has no
/// page.
fn publish_pages(bin: &Path, short: &str, tree: &Path) -> Result<Option<String>> {
    let parts = page_parts(tree);
    if parts.is_empty() {
        return Ok(None);
    }
    let missing: Vec<&str> = parts
        .iter()
        .copied()
        .filter(|rel| match *rel {
            "editor/dist" => !tree.join("editor/dist/index.html").is_file(),
            _ => !tree.join(rel).is_dir(),
        })
        .collect();
    if !missing.is_empty() {
        bail!(
            "the page's files aren't all in {}: {} missing (`just editor` builds editor/dist), so nothing is published",
            tree.display(),
            missing.join(" and ")
        );
    }
    let dest = bin.join(format!("gp-{short}.pages"));
    let tmp = bin.join(format!("gp-{short}.pages.tmp{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let mut copied = Vec::new();
    for rel in parts {
        let from = tree.join(rel);
        crate::serve::game::copy_tree(&from, &tmp.join(rel))
            .with_context(|| format!("copying {}", from.display()))?;
        copied.push(rel);
    }
    // The players, when they are marked as built from the tree's sources
    // (ensure_players): a gp serve of this build serves these, never an
    // older build left in the checkout. Unmarked ones aren't published,
    // and gp serve reads the checkout's as before.
    let play = tree.join(PLAY_WEB);
    if PLAYERS_MADE.mark(tree).is_file() && PLAYERS_MADE.missing(tree).is_none() {
        fs::create_dir_all(tmp.join("play-web"))?;
        for f in PLAYERS {
            fs::copy(play.join(f), tmp.join("play-web").join(f))
                .with_context(|| format!("copying {}", play.join(f).display()))?;
        }
        copied.push("play-web");
    }
    // The play build's pieces, when they are this commit's.
    if let Ok(Some(source)) = play_build_source(tree)
        && PLAY_BUILD_MADE.is_from(tree, &source)
    {
        let name = gp_mcp::publish::PLAY_BUILD;
        crate::serve::game::copy_tree(&tree.join(PLAY_BUILD_MADE.dir), &tmp.join(name))
            .context("copying the play build's pieces")?;
        copied.push(name);
    }
    // A build of this commit published before: its files are the same
    // commit's, so the new copy replaces them.
    let _ = fs::remove_dir_all(&dest);
    fs::rename(&tmp, &dest)?;
    Ok(Some(format!(
        "the page's files ({}) published in {}",
        copied.join(", "),
        dest.display()
    )))
}

/// Points `link` (bin/gp) at bin/gp-<short>: a symlink, renamed into
/// place so the swap is whole.
#[cfg(unix)]
fn point_at(bin: &Path, link: &Path, short: &str) -> Result<()> {
    let tmp = bin.join(format!("gp.new{}", std::process::id()));
    std::os::unix::fs::symlink(format!("gp-{short}"), &tmp)?;
    fs::rename(&tmp, link)?;
    Ok(())
}

/// On Windows a symlink needs developer mode or an administrator, so
/// bin/gp.exe is a copy of the build. The copy holds no commit, so the
/// next publish always moves it.
#[cfg(not(unix))]
fn point_at(bin: &Path, _link: &Path, short: &str) -> Result<()> {
    let tmp = bin.join(format!("gp.new{}.exe", std::process::id()));
    fs::copy(bin.join(format!("gp-{short}")), &tmp)?;
    fs::rename(&tmp, bin.join("gp.exe"))
        .context("replacing bin/gp.exe (is a gp from it still running?)")?;
    Ok(())
}

/// The command line of every process on this machine (`ps -axo command=`),
/// for [`prune`]: empty when ps can't be run, and then no build is known
/// to be running.
fn running_commands() -> Vec<String> {
    std::process::Command::new("ps")
        .args(["-axo", "command="])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Whether a process in `running` was started as the build file `build`:
/// its command line begins with the file's path.
fn runs(running: &[String], build: &Path) -> bool {
    let path = build.to_string_lossy();
    running.iter().any(|c| {
        c.strip_prefix(path.as_ref())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
    })
}

/// Keeps the newest [`KEEP`] builds, the linked one, the ones a game's
/// port run is on (crate::port_run), which its workers still start on, and
/// any a process is running now.
fn prune(bin: &Path, link: &Path) {
    prune_but(bin, link, &running_commands());
}

/// [`prune`] with the machine's running command lines given. A build a
/// live process runs is kept however old: a train keeps the gp it started
/// on for every gate of its run, and the ninth publish during one train
/// removed that file from under it (GitHub issue 85).
fn prune_but(bin: &Path, link: &Path, running: &[String]) {
    let mut keep = bin
        .parent()
        .map(crate::port_run::builds)
        .unwrap_or_default();
    keep.extend(
        fs::read_link(link)
            .ok()
            .and_then(|p| p.file_name().map(|n| n.to_owned())),
    );
    let Ok(rd) = fs::read_dir(bin) else {
        return;
    };
    let mut builds: Vec<(std::time::SystemTime, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let n = e.file_name();
            let n = n.to_str()?;
            let build = n.starts_with("gp-") && !n.contains(".tmp") && !n.ends_with(".pages");
            build.then_some(())?;
            Some((e.metadata().ok()?.modified().ok()?, e.path()))
        })
        .collect();
    builds.sort();
    for (_, p) in builds.iter().rev().skip(KEEP) {
        if p.file_name().is_none_or(|n| !keep.contains(n)) && !runs(running, p) {
            let _ = fs::remove_file(p);
        }
    }
    // A build's page files go with it.
    let Ok(rd) = fs::read_dir(bin) else {
        return;
    };
    for e in rd.flatten() {
        let n = e.file_name();
        let orphan = n
            .to_str()
            .and_then(|n| n.strip_suffix(".pages"))
            .is_some_and(|b| b.starts_with("gp-") && !bin.join(b).is_file());
        if orphan {
            let _ = fs::remove_dir_all(e.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn init(dir: &Path) {
        let run = |args: &[&str]| {
            let o = std::process::Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(args)
                .output()
                .unwrap();
            assert!(o.status.success(), "{o:?}");
        };
        run(&["init", "-q"]);
        run(&["config", "user.email", "test@example.invalid"]);
        run(&["config", "user.name", "publish test"]);
        run(&["commit", "-q", "--allow-empty", "-m", "one"]);
        run(&["commit", "-q", "--allow-empty", "-m", "two"]);
    }

    /// The link moves forward and never back; a build published out of
    /// order stays beside it and the link still names its file.
    #[test]
    fn the_link_only_moves_forward() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        fs::create_dir(&repo).unwrap();
        init(&repo);
        let exe = dir.path().join("exe");
        fs::write(&exe, b"binary").unwrap();
        let home = dir.path().join("home");
        let commit = |n: &str| git(&repo, &["rev-parse", n]).unwrap();
        let older = commit("HEAD~1");
        let newer = commit("HEAD");
        assert!(!home.join("bin/gp").exists());
        let mut lines = Vec::new();
        publish(&home, &exe, &newer, &repo, &repo, None, &mut lines).unwrap();
        let published = home.join("bin").join(format!("gp-{}", &newer[..12]));
        assert!(published.is_file());
        // The published build publishes its own commit again, and not
        // another's: that would name an old build by a new commit. A build
        // not yet published publishes any.
        let bin = home.join("bin");
        assert_eq!(not_this_commits(&bin.join("gp"), &bin, &newer), None);
        assert_eq!(not_this_commits(&exe, &bin, &older), None);
        let why = not_this_commits(&bin.join("gp"), &bin, &older).unwrap();
        assert!(why.contains("just publish"), "{why}");
        // Issue 413: in gp's own tree a build is published only when
        // cargo's list of its sources (gp.d beside it) says it was built
        // from the tree's files as they are.
        let src = repo.join("crates/gp-cli/src");
        fs::create_dir_all(&src).unwrap();
        let (main, lib) = (src.join("main.rs"), src.join("with space.rs"));
        fs::write(&main, "").unwrap();
        fs::write(&lib, "").unwrap();
        let built = dir.path().join("target/debug/gp");
        fs::create_dir_all(built.parent().unwrap()).unwrap();
        fs::write(&built, b"binary").unwrap();
        let list = built.with_extension("d");
        let listed = |files: &[&Path]| {
            let files: Vec<String> = files
                .iter()
                .map(|f| f.display().to_string().replace(' ', "\\ "))
                .collect();
            fs::write(&list, format!("{}: {}\n", built.display(), files.join(" "))).unwrap();
        };
        let at = |f: &Path, secs: u64| {
            let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + secs);
            fs::File::options()
                .write(true)
                .open(f)
                .unwrap()
                .set_modified(t)
                .unwrap();
        };
        let why = || built_before(&built, &bin, &repo, &newer);
        // Built after its sources last changed (a commit made since
        // touches no file): published.
        listed(&[&main, &lib]);
        at(&main, 0);
        at(&lib, 0);
        at(&built, 10);
        assert_eq!(why(), None);
        // A source changed after it was built: refused, naming the file.
        at(&lib, 20);
        let e = why().unwrap();
        assert!(e.contains("with space.rs changed after"), "{e}");
        assert!(
            e.contains(&newer[..12]) && e.contains("just publish"),
            "{e}"
        );
        at(&lib, 0);
        // A listed file that is gone (one a build script watches for)
        // isn't held against it.
        listed(&[&main, &lib, &src.join("gone.rs")]);
        assert_eq!(why(), None);
        // A build of another checkout's sources.
        let other = dir.path().join("other.rs");
        fs::write(&other, "").unwrap();
        at(&other, 0);
        listed(&[&other]);
        assert!(why().unwrap().contains("another checkout"), "{:?}", why());
        // A copy of a build, with no list beside it.
        fs::remove_file(&list).unwrap();
        assert!(why().unwrap().contains("isn't beside it"), "{:?}", why());
        // The published build of the commit publishes it again, and a
        // tree that isn't gp's source is not looked at.
        assert_eq!(built_before(&bin.join("gp"), &bin, &repo, &newer), None);
        assert_eq!(built_before(&built, &bin, dir.path(), &newer), None);
        assert!(
            crate::repo::pages_beside(&published).is_none(),
            "a tree with no page publishes none"
        );
        assert_eq!(
            fs::canonicalize(home.join("bin/gp")).unwrap(),
            fs::canonicalize(&published).unwrap()
        );
        // Issue 171: an older commit is refused, naming both, and nothing
        // of it is written.
        let e = publish(&home, &exe, &older, &repo, &repo, None, &mut lines)
            .unwrap_err()
            .to_string();
        assert!(e.contains(&older[..12]) && e.contains(&newer[..12]), "{e}");
        assert!(e.contains("doesn't contain the published"), "{e}");
        assert_eq!(
            fs::canonicalize(home.join("bin/gp")).unwrap(),
            fs::canonicalize(&published).unwrap(),
            "an older commit doesn't take the link"
        );
        assert!(
            !home
                .join("bin")
                .join(format!("gp-{}", &older[..12]))
                .exists()
        );
        // The log has the one publish, which replaced nothing.
        let log = published_log(&home);
        assert_eq!(log.len(), 1, "{log:?}");
        assert_eq!(log[0]["commit"], json!(newer));
        assert!(log[0]["replaced"].is_null());
    }

    /// Issue 171: after a rebase the published commit is still in the
    /// object store but no longer on the branch: a landing of the rebased
    /// line is refused, naming both, and the link stays. A commit after the
    /// published one takes the link and its log line names the one it
    /// replaced.
    #[test]
    fn a_commit_of_another_line_is_refused_and_one_after_is_logged() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        fs::create_dir(&repo).unwrap();
        init(&repo);
        let exe = dir.path().join("exe");
        fs::write(&exe, b"binary").unwrap();
        let home = dir.path().join("home");
        let run = |args: &[&str]| git(&repo, args).unwrap();
        let branch = run(&["rev-parse", "--abbrev-ref", "HEAD"]);
        let first = run(&["rev-parse", "HEAD~1"]);
        let lost = run(&["rev-parse", "HEAD"]);
        let mut lines = Vec::new();
        publish(&home, &exe, &lost, &repo, &repo, Some(&branch), &mut lines).unwrap();
        // The history rebased: `lost` replaced by a new commit after `first`.
        run(&["reset", "-q", "--hard", &first]);
        run(&["commit", "-q", "--allow-empty", "-m", "two, rebased"]);
        let landed = run(&["rev-parse", "HEAD"]);
        let linked = || fs::canonicalize(home.join("bin/gp")).unwrap();
        let build = |c: &str| fs::canonicalize(home.join(format!("bin/gp-{}", &c[..12]))).unwrap();
        for onto in [None, Some(branch.as_str())] {
            let e = publish(&home, &exe, &landed, &repo, &repo, onto, &mut lines)
                .unwrap_err()
                .to_string();
            assert!(e.contains(&landed[..12]) && e.contains(&lost[..12]), "{e}");
            assert_eq!(linked(), build(&lost));
        }
        // Back on the published line, the next commit takes the link.
        run(&["reset", "-q", "--hard", &lost]);
        run(&["commit", "-q", "--allow-empty", "-m", "three"]);
        let next = run(&["rev-parse", "HEAD"]);
        let said = publish(&home, &exe, &next, &repo, &repo, Some(&branch), &mut lines).unwrap();
        assert!(said.contains("as "), "{said}");
        assert_eq!(linked(), build(&next));
        let log = published_log(&home);
        assert_eq!(log.len(), 2, "{log:?}");
        assert_eq!(log[1]["replaced"], json!(lost));
        assert_eq!(log[1]["commit"], json!(next));
        assert_eq!(log_goes_forward(&log), Ok(()));
        assert_eq!(builds_after(&home, &build(&lost)), Some(1));
        // A log whose line replaced another than the one before goes back.
        let mut bent = log.clone();
        bent[1]["replaced"] = json!(first);
        assert!(log_goes_forward(&bent).unwrap_err().contains(&first));
    }

    /// Issue 176: the builds published after one are counted by when each
    /// was written, the page folders and half-copied files left out.
    #[test]
    fn builds_after_counts_the_builds_written_since() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir(&bin).unwrap();
        for i in 0..6u64 {
            let p = bin.join(format!("gp-{i:012}"));
            fs::write(&p, b"x").unwrap();
            let t = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000 + i);
            fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(t)
                .unwrap();
        }
        fs::create_dir(bin.join("gp-000000000005.pages")).unwrap();
        fs::write(bin.join("gp-000000000009.tmp1"), b"x").unwrap();
        let after = |i: u64| builds_after(dir.path(), &bin.join(format!("gp-{i:012}")));
        assert_eq!(after(1), Some(4));
        assert_eq!(after(5), Some(0));
        assert_eq!(builds_after(dir.path(), &bin.join("gp-gone")), None);
    }

    #[cfg(unix)]
    #[test]
    fn prune_keeps_the_linked_build() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir(&bin).unwrap();
        for i in 0..12 {
            let p = bin.join(format!("gp-{i:012}"));
            fs::write(&p, b"x").unwrap();
            let t =
                std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000 + i as u64);
            fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(t)
                .unwrap();
        }
        let link = bin.join("gp");
        std::os::unix::fs::symlink(format!("gp-{:012}", 0), &link).unwrap();
        // A port run on an old build keeps it too.
        let run_on = bin.join(format!("gp-{:012}", 2));
        crate::port_run::gp_for(dir.path(), "rooftop", &run_on, 1);
        prune(&bin, &link);
        assert!(
            bin.join(format!("gp-{:012}", 0)).is_file(),
            "the linked one stays"
        );
        assert!(run_on.is_file(), "the port run's stays");
        assert!(bin.join(format!("gp-{:012}", 11)).is_file());
        assert!(!bin.join(format!("gp-{:012}", 1)).exists());
    }

    /// A build a live process runs is kept however old (a train's gp, a
    /// gp serve that hasn't moved yet); one nothing runs goes as before.
    #[cfg(unix)]
    #[test]
    fn a_build_a_running_train_started_on_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir(&bin).unwrap();
        for i in 0..12 {
            let p = bin.join(format!("gp-{i:012}"));
            fs::write(&p, b"x").unwrap();
            let t =
                std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000 + i as u64);
            fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(t)
                .unwrap();
        }
        let link = bin.join("gp");
        std::os::unix::fs::symlink(format!("gp-{:012}", 11), &link).unwrap();
        let old = bin.join(format!("gp-{:012}", 1));
        let other = bin.join(format!("gp-{:012}", 2));
        let running = vec![
            format!("{} --json loop train --repo /made/up", old.display()),
            // Another file whose name only starts the same isn't it.
            format!("{}0 serve", other.display()),
            "/usr/bin/some other thing".to_owned(),
        ];
        assert!(runs(&running, &old));
        assert!(!runs(&running, &other));
        prune_but(&bin, &link, &running);
        assert!(old.is_file(), "the train's build stays");
        assert!(!other.exists(), "one nothing runs goes");
        assert!(!bin.join(format!("gp-{:012}", 0)).exists());
        assert!(bin.join(format!("gp-{:012}", 11)).is_file());
    }

    /// Publishing is all or nothing: a tree with mechanic/ and the editor's
    /// sources but no built editor/dist publishes no build, no page and no
    /// link, saying what is missing; once dist is built it publishes both.
    #[test]
    fn a_tree_with_no_dist_publishes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (home, tree) = (dir.path().join("home"), dir.path().join("tree"));
        fs::create_dir_all(tree.join("mechanic")).unwrap();
        fs::write(tree.join("mechanic/screen.js"), "page").unwrap();
        fs::create_dir_all(tree.join("editor")).unwrap();
        fs::write(tree.join("editor/package.json"), "{}").unwrap();
        let exe = dir.path().join("exe");
        fs::write(&exe, b"binary").unwrap();
        let commit = "0123456789ab0123456789ab0123456789ab0123";
        let bin = home.join("bin");
        let err = publish(&home, &exe, commit, &tree, &tree, None, &mut Vec::new()).unwrap_err();
        let err = format!("{err:#}");
        assert!(err.contains("editor/dist missing"), "{err}");
        assert!(
            !bin.join("gp-0123456789ab").exists(),
            "no build without its page"
        );
        assert!(!bin.join("gp-0123456789ab.pages").exists());
        assert!(
            fs::symlink_metadata(bin.join("gp")).is_err(),
            "the link didn't move"
        );

        fs::create_dir_all(tree.join("editor/dist")).unwrap();
        fs::write(tree.join("editor/dist/index.html"), "editor").unwrap();
        let mut lines = Vec::new();
        publish(&home, &exe, commit, &tree, &tree, None, &mut lines).unwrap();
        assert!(lines[0].contains("mechanic, editor/dist"), "{lines:?}");
        let pages = crate::repo::pages_beside(&bin.join("gp-0123456789ab")).unwrap();
        assert!(pages.join("editor/dist/index.html").is_file());
        assert!(pages.join("mechanic/screen.js").is_file());
    }

    /// The players gp serve hands the page are the ones published with
    /// it, built from the commit's own sources: on 2026-12-09 a published
    /// gp served a checkout's gp_arcade_play.wasm six days older than its
    /// page, which called exports it hadn't got, and a scene's tune played
    /// silent. An unmarked player (built by hand) is built again; marked
    /// ones are kept while the sources of the player crates stay, built
    /// again when one of them or a crate they depend on changes, not for
    /// another crate; and the marked players are published beside the
    /// build, where gp serve reads them before the checkout's.
    #[test]
    fn the_players_are_built_from_the_commit_and_served_from_beside_its_build() {
        let dir = tempfile::tempdir().unwrap();
        let tree = dir.path().join("tree");
        let write = |rel: &str, text: &str| {
            let p = tree.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        };
        let krate = |name: &str, deps: &str| {
            write(
                &format!("crates/{name}/Cargo.toml"),
                &format!(
                    "[package]\nname = \"{name}\"\n[dependencies]\n{deps}\n[dev-dependencies]\ngp-tests = {{ path = \"../gp-tests\" }}\n"
                ),
            );
            write(&format!("crates/{name}/src/lib.rs"), "");
        };
        krate("gp-play", "gp-nes = { path = \"../gp-nes\" }");
        krate("gp-arcade-play", "gp-arcade = { path = \"../gp-arcade\" }");
        krate("gp-controls", "");
        krate("gp-nes", "");
        krate("gp-arcade", "");
        krate("gp-tests", "");
        krate("gp-cli", "");
        write("Cargo.lock", "");
        write(BUILD_PLAY, "");
        write("mechanic/screen.js", "page");
        let commit = |msg: &str| {
            git(&tree, &["add", "-A"]).unwrap();
            git(
                &tree,
                &[
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "commit",
                    "-qm",
                    msg,
                ],
            )
            .unwrap();
        };
        git(&tree, &["init", "-q"]).unwrap();
        commit("one");

        let builds = std::cell::Cell::new(0);
        let build = |t: &Path| -> std::result::Result<(), String> {
            builds.set(builds.get() + 1);
            for f in PLAYERS {
                fs::write(t.join(PLAY_WEB).join(f), format!("{f} {}", builds.get())).unwrap();
            }
            Ok(())
        };
        // Players built by hand, from no one knows what: built again.
        fs::create_dir_all(tree.join(PLAY_WEB)).unwrap();
        for f in PLAYERS {
            fs::write(tree.join(PLAY_WEB).join(f), "old").unwrap();
        }
        let one = players_source(&tree).unwrap().unwrap();
        assert!(one.contains("crates/gp-arcade "), "{one}");
        assert!(
            !one.contains("gp-tests") && !one.contains("gp-cli"),
            "{one}"
        );
        let said = ensure_players(&tree, &one, build).unwrap().unwrap();
        assert!(said.contains("built"), "{said}");
        assert_eq!(builds.get(), 1);
        assert!(
            ensure_players(&tree, &one, build)
                .unwrap()
                .unwrap()
                .contains("kept")
        );
        assert_eq!(builds.get(), 1, "the same sources build nothing");

        write("crates/gp-cli/src/lib.rs", "// gp's own");
        commit("two");
        assert_eq!(
            players_source(&tree).unwrap().unwrap(),
            one,
            "another crate's change"
        );
        write("crates/gp-arcade/src/lib.rs", "// the board");
        commit("three");
        let three = players_source(&tree).unwrap().unwrap();
        assert_ne!(
            three, one,
            "a crate the arcade player is built from changed"
        );
        ensure_players(&tree, &three, build).unwrap();
        assert_eq!(builds.get(), 2);
        let failed = ensure_players(&tree, "other", |_| Err("cargo failed".into()));
        assert_eq!(failed, Err("cargo failed".into()));
        ensure_players(&tree, &three, build).unwrap();
        assert_eq!(builds.get(), 3, "after a failed build the next one builds");

        // Published beside the build; gp serve reads them before the
        // checkout's.
        let home = dir.path().join("home");
        let exe = dir.path().join("exe");
        fs::write(&exe, b"binary").unwrap();
        let mut lines = Vec::new();
        publish(
            &home,
            &exe,
            "0123456789ab0123456789ab0123456789ab0123",
            &tree,
            &tree,
            None,
            &mut lines,
        )
        .unwrap();
        assert!(lines[0].contains("mechanic, play-web"), "{lines:?}");
        let pages = crate::repo::pages_beside(&home.join("bin/gp-0123456789ab")).unwrap();
        let checkout = dir.path().join("checkout");
        let served = crate::repo::player_in(Some(&pages), &checkout, "gp_arcade_play.wasm");
        assert_eq!(
            fs::read_to_string(&served).unwrap(),
            "gp_arcade_play.wasm 3"
        );
        assert_eq!(
            crate::repo::player_in(None, &checkout, "gp_arcade_play.wasm"),
            checkout.join("target/play-web/gp_arcade_play.wasm"),
            "a gp published without them reads the checkout's"
        );
    }

    /// GitHub issue 353: the play build's pieces are published beside the
    /// build when they were built from the commit's own sources, the page's
    /// scripts among them, and left out when they weren't.
    #[test]
    fn the_play_builds_pieces_are_published_with_the_sources_they_are_from() {
        let dir = tempfile::tempdir().unwrap();
        let tree = dir.path().join("tree");
        let write = |rel: &str, text: &str| {
            let p = tree.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        };
        for (name, deps) in [
            ("gp-web", "gp-sim = { path = \"../gp-sim\" }"),
            ("gp-web-board", ""),
            ("gp-controls", ""),
            ("gp-sim", ""),
        ] {
            write(
                &format!("crates/{name}/Cargo.toml"),
                &format!("[package]\nname = \"{name}\"\n[dependencies]\n{deps}\n"),
            );
        }
        write("Cargo.lock", "");
        write(BUILD_PREVIEW, "");
        write("scripts/web/page/preview.js", "one");
        write("mechanic/screen.js", "page");
        write(".gitignore", "target\n");
        let commit = |msg: &str| {
            let who = ["-c", "user.name=t", "-c", "user.email=t@t"];
            git(&tree, &["add", "-A"]).unwrap();
            git(&tree, &[&who[..], &["commit", "-qm", msg]].concat()).unwrap();
        };
        git(&tree, &["init", "-q"]).unwrap();
        commit("one");
        let build = |t: &Path| -> std::result::Result<(), String> {
            for f in PLAY_BUILD_MADE.files {
                let p = t.join(PLAY_BUILD_MADE.dir).join(f);
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                fs::write(p, "made").unwrap();
            }
            Ok(())
        };
        let one = play_build_source(&tree).unwrap().unwrap();
        assert!(one.contains("crates/gp-sim "), "{one}");
        assert!(one.contains("scripts/web/page "), "{one}");
        ensure_made(&tree, &PLAY_BUILD_MADE, &one, build).unwrap();
        let bin = dir.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let said = publish_pages(&bin, "000000000000", &tree).unwrap().unwrap();
        assert!(said.contains("mechanic, play-build"), "{said}");
        let pieces = bin.join("gp-000000000000.pages/play-build");
        assert!(pieces.join("gp-web-prep").is_file());
        assert!(pieces.join("web/gp_web.wasm").is_file());

        write("scripts/web/page/preview.js", "two");
        commit("two");
        let said = publish_pages(&bin, "111111111111", &tree).unwrap().unwrap();
        assert!(!said.contains("play-build"), "{said}");
    }

    /// The page's files are published beside the build, are not a build
    /// of their own when pruning, and go with their build.
    #[cfg(unix)]
    #[test]
    fn the_page_is_published_beside_its_build_and_pruned_with_it() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        let tree = dir.path().join("tree");
        fs::create_dir_all(tree.join("mechanic")).unwrap();
        fs::create_dir_all(tree.join("editor/dist")).unwrap();
        fs::write(tree.join("mechanic/screen.js"), "landed").unwrap();
        fs::write(tree.join("editor/dist/index.html"), "editor").unwrap();
        fs::create_dir_all(&bin).unwrap();
        let said = publish_pages(&bin, "000000000000", &tree).unwrap();
        let said = said.unwrap();
        assert!(said.contains("mechanic, editor/dist"), "{said}");
        let build = bin.join("gp-000000000000");
        fs::write(&build, b"x").unwrap();
        let pages = crate::repo::pages_beside(&build);
        let pages = pages.unwrap();
        assert_eq!(pages, bin.join("gp-000000000000.pages"));
        // The tree moving on (a gate's next try) leaves the copy alone.
        fs::write(tree.join("mechanic/screen.js"), "tried").unwrap();
        let read = |rel: &str| fs::read_to_string(pages.join(rel)).unwrap();
        assert_eq!(read("mechanic/screen.js"), "landed");
        assert_eq!(read("editor/dist/index.html"), "editor");
        // A build whose binary was pruned loses its page; the linked
        // one's stays, and the folder counts as no build.
        fs::create_dir_all(bin.join("gp-111111111111.pages/mechanic")).unwrap();
        let link = bin.join("gp");
        std::os::unix::fs::symlink("gp-000000000000", &link).unwrap();
        prune(&bin, &link);
        assert!(pages.join("mechanic/screen.js").is_file());
        assert!(!bin.join("gp-111111111111.pages").exists());
        assert!(crate::repo::pages_beside(&dir.path().join("gp")).is_none());
    }
}
