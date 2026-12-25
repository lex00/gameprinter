//! The build folders gp knows and the disk they fill (docs/loop.md,
//! "Build folders and the disk"; GitHub issue 120).
//!
//! On 2026-12-02 the owner's disk filled: fourteen agent worktrees under
//! the checkout's `.claude/worktrees` each held a cargo target folder of 7
//! to 49 GB, beside the checkout's own and the gate's. Nothing counted
//! them, since `gp loop clean` knows only what the loop's runner made.
//!
//! Here are:
//!
//! - `gp loop health`'s line on the disk ([`health`]): free space on the
//!   home's and the checkout's volume against a floor ([`floor_bytes`],
//!   50 GB unless loop.toml says), and under it the five largest build
//!   folders of [`known`], each measured for at most [`SIZE_LIMIT`].
//! - `gp loop trees clean` ([`clean`]): the target folders of worktrees
//!   under `.claude/worktrees` and of the loop's trees that nothing uses
//!   ([`in_use`]), listed with sizes and removed with `--write`. Only a
//!   target folder is ever removed, never a tree.
//! - [`remove_tree_target`], which the runner calls as a worker ends.
//! - [`old_builds`], which clears from the checkout's own target the object
//!   files later builds replaced, the compiled copies no build of the last
//!   day used and incremental data older than a day: gp loop clean's and
//!   the hourly sweep's (GitHub issue 363).
//! - The build folders over 5 GB with their owner and last build
//!   ([`big_folders_line`]), measured by gp serve's runner every hour
//!   ([`measure_and_keep`]), and the folders nothing used in days that `gp
//!   loop clean` removes ([`leftovers`]; GitHub issue 191).
//! - Whether the workers' builds share compiled crates through sccache
//!   ([`compile_cache_line`]; GitHub issue 166).
//! - The runner's hold ([`runner_hold`], [`runner_hold_now`]): gp serve's
//!   runner starts no new worker while a volume is under the floor (the
//!   issue's point 4; serve/runner_limits.rs asks).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};

use crate::Outcome;
use crate::builds::gb;

/// The floor of free disk when loop.toml names none, in GB.
pub(crate) const FLOOR_GB: u64 = 50;
/// The longest one folder's size is read for.
pub(crate) const SIZE_LIMIT: Duration = Duration::from_secs(5);
/// The longest all the folders of one listing are read for: the ones
/// left when it runs out are not measured.
const SIZES_LIMIT: Duration = Duration::from_secs(30);
/// A target folder something was built in this lately is in use.
pub(crate) const BUILT_LATELY: Duration = Duration::from_secs(10 * 60);
/// How many build folders the health's problem lists.
const LISTED: usize = 5;

/// The floor of free disk for `home`, in bytes: loop.toml's
/// `disk_floor_gb`, else [`FLOOR_GB`].
pub(crate) fn floor_bytes(home: &Path) -> u64 {
    let gb = match gp_mcp::steps::settings(home).disk_floor_gb {
        0 => FLOOR_GB,
        n => n,
    };
    gb.saturating_mul(1 << 30)
}

/// A folder's size, as far as it was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Size {
    Bytes(u64),
    /// Reading it took longer than this, and was stopped.
    Over(Duration),
    /// It was not read: the time for the whole listing had run out.
    Skipped,
}

impl Size {
    pub(crate) fn words(self) -> String {
        match self {
            Size::Bytes(n) => gb(n),
            Size::Over(d) => format!("over {} s, not measured", d.as_secs()),
            Size::Skipped => "not measured".to_owned(),
        }
    }

    fn bytes(self) -> Option<u64> {
        match self {
            Size::Bytes(n) => Some(n),
            _ => None,
        }
    }

    /// Its place in a list, largest first: a folder too large to read in
    /// time before any that was read, one never read last.
    fn rank(self) -> (u8, std::cmp::Reverse<u64>) {
        match self {
            Size::Over(_) => (0, std::cmp::Reverse(0)),
            Size::Bytes(n) => (1, std::cmp::Reverse(n)),
            Size::Skipped => (2, std::cmp::Reverse(0)),
        }
    }
}

/// The bytes under `p`, links not followed, read for at most `limit`.
pub(crate) fn measure(p: &Path, limit: Duration) -> Size {
    let start = Instant::now();
    let mut total = 0u64;
    let mut stack = vec![p.to_path_buf()];
    while let Some(d) = stack.pop() {
        if start.elapsed() >= limit {
            return Size::Over(limit);
        }
        let Ok(m) = fs::symlink_metadata(&d) else {
            continue;
        };
        if !m.is_dir() {
            total += m.len();
            continue;
        }
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => stack.push(e.path()),
                _ => {
                    total += e.metadata().map_or(0, |m| m.len());
                    if start.elapsed() >= limit {
                        return Size::Over(limit);
                    }
                }
            }
        }
    }
    Size::Bytes(total)
}

/// Each of `paths` measured, one after another, each for at most `limit`
/// and all for at most [`SIZES_LIMIT`].
fn measure_all(paths: &[PathBuf], limit: Duration) -> Vec<Size> {
    let start = Instant::now();
    paths
        .iter()
        .map(|p| {
            if start.elapsed() >= SIZES_LIMIT {
                Size::Skipped
            } else {
                measure(p, limit)
            }
        })
        .collect()
}

/// A build folder gp knows, and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Known {
    pub(crate) path: PathBuf,
    pub(crate) what: &'static str,
}

/// The folders of `dir`, by name.
fn folders_of(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()))
        .collect();
    out.sort();
    out
}

/// Where agents' worktrees are, under the checkout.
fn agent_trees(checkout: &Path) -> PathBuf {
    checkout.join(".claude").join("worktrees")
}

/// The build folders gp knows that are there: the checkout's target, each
/// agent worktree's (`.claude/worktrees/NAME/target`), each of the loop's
/// trees' own, each worker's build under the target root, and the gate's
/// under its home.
pub(crate) fn known(home: &Path, checkout: Option<&Path>, gate_home: Option<&Path>) -> Vec<Known> {
    let mut out: Vec<Known> = Vec::new();
    let mut add = |path: PathBuf, what: &'static str| {
        if fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir())
            && !out.iter().any(|k| k.path == path)
        {
            out.push(Known { path, what });
        }
    };
    if let Some(c) = checkout {
        add(c.join("target"), "the checkout's target");
        for t in folders_of(&agent_trees(c)) {
            add(t.join("target"), "an agent worktree's target");
        }
    }
    for t in folders_of(&crate::trees::trees_dir(home)) {
        add(t.join("target"), "a loop worktree's target");
    }
    for b in folders_of(&crate::builds::target_root(home)) {
        if b.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("loop-"))
        {
            add(b, "a loop worker's build");
        }
    }
    if let Some(g) = gate_home {
        for b in crate::builds::gate_folders(g) {
            add(b, "a build of the retired landing home");
        }
    }
    for (path, what) in leftover_places(home) {
        add(path, what);
    }
    add(
        home.join("work").join("release").join("target"),
        "the release's build",
    );
    out
}

/// Build folders of the home that nothing builds in any more, each with
/// what it was (GitHub issue 191, the leftovers of 2026-12-05): the old
/// release checkout's target (`just release` builds in
/// `work/release/target` since GitHub issue 192) and the deleted train's
/// folder (GitHub issue 202).
fn leftover_places(home: &Path) -> Vec<(PathBuf, &'static str)> {
    let work = home.join("work");
    vec![
        (
            work.join("release-main").join("target"),
            "the old release checkout's target, which nothing builds in",
        ),
        (
            gp_mcp::steps::loop_dir(home).join("train"),
            "the deleted train's folder",
        ),
    ]
}

/// How many days unused make a build folder a leftover `gp loop clean`
/// removes, when it isn't given `--days`.
pub(crate) const UNUSED_DAYS: u64 = 7;

/// A build folder `gp loop clean` removes: one not used in a number of
/// days that nothing uses.
#[derive(Debug, Clone)]
pub(crate) struct Leftover {
    pub(crate) path: PathBuf,
    pub(crate) what: &'static str,
    /// Its last build, as [`last_built`] reads it.
    pub(crate) last: Option<SystemTime>,
    pub(crate) size: Size,
}

impl Leftover {
    fn json(&self) -> Value {
        json!({
            "path": self.path,
            "what": self.what,
            "days_unused": self.last.and_then(|t| t.elapsed().ok()).map(|d| d.as_secs() / 86_400),
            "bytes": self.size.bytes(),
            "size": self.size.words(),
        })
    }
}

/// The build folders nothing has used in `unused` (GitHub issue 191): the
/// home's leftovers ([`leftover_places`]), the gate's builds (no gate
/// builds since the tool gate was deleted), and the target folder of each
/// agent worktree under the checkout's `.claude/worktrees` that
/// [`in_use`] finds unused with nothing built there in `unused`. The
/// trees themselves stay. Each is measured for at most `limit`.
pub(crate) fn leftovers(
    home: &Path,
    checkout: Option<&Path>,
    gate_home: Option<&Path>,
    unused: Duration,
    limit: Duration,
) -> Vec<Leftover> {
    let old = |p: &Path| {
        last_built(p)
            .and_then(|t| t.elapsed().ok())
            .is_none_or(|a| a >= unused)
    };
    let mut found: Vec<(PathBuf, &'static str)> = leftover_places(home)
        .into_iter()
        .chain(
            gate_home
                .map(crate::builds::gate_folders)
                .unwrap_or_default()
                .into_iter()
                .map(|p| {
                    (
                        p,
                        "a build of the retired landing home, which nothing builds in",
                    )
                }),
        )
        .filter(|(p, _)| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()) && old(p))
        .filter(|(p, _)| held_cargo_lock(p).is_none())
        .collect();
    if let Some(c) = checkout {
        for t in folders_of(&agent_trees(c)) {
            let target = t.join("target");
            if fs::symlink_metadata(&target).is_ok_and(|m| m.is_dir())
                && in_use(home, &t, unused).is_none()
            {
                found.push((target, "an agent worktree's target, its tree kept"));
            }
        }
    }
    let paths: Vec<PathBuf> = found.iter().map(|(p, _)| p.clone()).collect();
    found
        .into_iter()
        .zip(paths.iter().map(|p| measure(p, limit)))
        .map(|((path, what), size)| Leftover {
            last: last_built(&path),
            path,
            what,
            size,
        })
        .collect()
}

/// `gp loop clean`'s part for [`leftovers`]: lists them with their sizes
/// and days unused, and unless `dry_run` removes each, looked at once more
/// just before it goes. Says the lines and the JSON.
pub(crate) fn clean_leftovers(
    home: &Path,
    checkout: Option<&Path>,
    gate_home: Option<&Path>,
    days: u64,
    dry_run: bool,
) -> (Vec<String>, Value) {
    let unused = Duration::from_secs(days.saturating_mul(86_400));
    let all = leftovers(home, checkout, gate_home, unused, SIZE_LIMIT);
    let mut gone = Vec::new();
    let mut left = Vec::new();
    for l in all {
        if dry_run {
            gone.push(l);
            continue;
        }
        let tree = l.path.parent().map(Path::to_path_buf);
        let again = if l.what.starts_with("an agent worktree") {
            tree.as_deref().and_then(|t| in_use(home, t, unused))
        } else {
            held_cargo_lock(&l.path)
                .map(|p| format!("a build holds its cargo lock ({})", p.display()))
        };
        match again {
            Some(why) => left.push((l, why)),
            None => match fs::remove_dir_all(&l.path) {
                Ok(()) => gone.push(l),
                Err(e) => left.push((l, format!("it couldn't be removed: {e}"))),
            },
        }
    }
    let total: u64 = gone.iter().filter_map(|l| l.size.bytes()).sum();
    let mut lines = vec![if gone.is_empty() {
        format!("No build folder unused for {days} days or more.")
    } else {
        format!(
            "{} {} build folder(s) unused for {days} days or more, {}{}:",
            if dry_run { "Would remove" } else { "Removed" },
            gone.len(),
            gb(total),
            if dry_run {
                " (gp loop clean without --dry-run removes them)"
            } else {
                ""
            }
        )
    }];
    for l in &gone {
        lines.push(format!(
            "  {}  {} ({}, {})",
            l.size.words(),
            l.path.display(),
            l.what,
            last_words(l.last)
        ));
    }
    for (l, why) in &left {
        lines.push(format!("  left {} ({}): {why}", l.path.display(), l.what));
    }
    let v = json!({
        "days": days,
        "removed": gone.iter().map(Leftover::json).collect::<Vec<_>>(),
        "left": left.iter().map(|(l, why)| { let mut v = l.json(); v["why"] = json!(why); v }).collect::<Vec<_>>(),
        "bytes": total,
    });
    (lines, v)
}

/// A folder's last build in words: `last built N days ago`.
fn last_words(last: Option<SystemTime>) -> String {
    match last.and_then(|t| t.elapsed().ok()) {
        Some(a) if a.as_secs() >= 86_400 => format!("last built {} days ago", a.as_secs() / 86_400),
        Some(a) => format!("last built {} h ago", a.as_secs() / 3_600),
        None => "no build time read".to_owned(),
    }
}

/// Whether the workers' builds share compiled crates through sccache, the
/// one compile cache of every worktree (GitHub issue 166): each worktree
/// keeps a target of its own (crate::builds: cargo mixes checkouts that
/// share one), and the locked cargo (`scripts/cargo/locked.py`, installed
/// as `$GP_HOME/bin/locked/cargo` by `just setup`, first on a worker's
/// PATH) runs rustc through sccache when it is on PATH, `RUSTC_WRAPPER` is
/// unset and `GP_SCCACHE` isn't 0, with its cache in `$GP_HOME/work/sccache`.
/// Read from `path` (the PATH a worker inherits) and `env` (a variable's
/// value). Ok when they do, Err with why not.
pub(crate) fn compile_cache_line(
    home: &Path,
    path: Option<&std::ffi::OsStr>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Result<String, String> {
    let locked = home.join("bin").join("locked").join("cargo");
    if !locked.is_file() {
        return Err(format!(
            "The workers' builds share no compile cache: there is no locked cargo at {} (just setup installs it), so each worktree compiles every crate itself",
            locked.display()
        ));
    }
    if let Some(w) = env("RUSTC_WRAPPER") {
        return if w.contains("sccache") {
            Ok(format!(
                "The workers' builds share compiled crates through sccache ({w}, RUSTC_WRAPPER)"
            ))
        } else {
            Err(format!(
                "The workers' builds share no compile cache: RUSTC_WRAPPER is set to {w:?}, which the locked cargo keeps in place of sccache"
            ))
        };
    }
    if env("GP_SCCACHE").as_deref() == Some("0") {
        return Err(
            "The workers' builds share no compile cache: GP_SCCACHE=0 turns sccache off".to_owned(),
        );
    }
    let found = path
        .into_iter()
        .flat_map(std::env::split_paths)
        .map(|d| d.join("sccache"))
        .find(|p| p.is_file());
    match found {
        Some(p) => Ok(format!(
            "The workers' builds share compiled crates through sccache ({}), its cache in {} (10 GB at most)",
            p.display(),
            crate::builds::compile_cache(home).display()
        )),
        None => Err(
            "The workers' builds share no compile cache: sccache is not on PATH (brew install sccache, or cargo install sccache), so each worktree compiles every crate itself".to_owned(),
        ),
    }
}

/// The size over which `gp loop health` lists a build folder.
pub(crate) const BIG_BYTES: u64 = 5 << 30;
/// How long one folder is measured for the kept listing: the runner's
/// hourly sweep measures them on its own thread, so it may take long.
const KEPT_LIMIT: Duration = Duration::from_secs(120);

/// The file the measured build folders are kept in for `gp loop health`.
fn sizes_file(home: &Path) -> PathBuf {
    gp_mcp::steps::loop_dir(home).join("build-folders.json")
}

/// Measures every build folder of [`known`], each for at most `limit`,
/// and keeps them, with each one's owner and last build, for
/// [`big_folders_line`]. gp serve's runner calls it from its hourly sweep.
pub(crate) fn measure_and_keep(
    home: &Path,
    checkout: Option<&Path>,
    gate_home: Option<&Path>,
    limit: Duration,
) {
    let leftover: Vec<PathBuf> = leftover_places(home).into_iter().map(|(p, _)| p).collect();
    let folders: Vec<Value> = known(home, checkout, gate_home)
        .into_iter()
        .map(|k| {
            let size = measure(&k.path, limit);
            json!({
                "path": k.path,
                "what": k.what,
                "bytes": size.bytes(),
                "size": size.words(),
                "last_ms": last_built(&k.path)
                    .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64),
                "leftover": leftover.contains(&k.path),
            })
        })
        .collect();
    let v = json!({"at_ms": gp_mcp::asks::now_ms(), "folders": folders});
    let f = sizes_file(home);
    if let Some(d) = f.parent() {
        let _ = fs::create_dir_all(d);
    }
    let _ = fs::write(f, serde_json::to_vec_pretty(&v).unwrap_or_default());
}

/// [`measure_and_keep`] with the hourly sweep's limit.
pub(crate) fn measure_and_keep_now(home: &Path, checkout: Option<&Path>, gate_home: Option<&Path>) {
    measure_and_keep(home, checkout, gate_home, KEPT_LIMIT);
}

/// `gp loop health`'s line of the build folders over [`BIG_BYTES`]
/// (GitHub issue 191), from the kept listing at `now`: each with its
/// size, owner and last build, largest first, a leftover named so. A
/// folder too large to measure in time is listed too. None when nothing
/// was measured yet.
pub(crate) fn big_folders_line(home: &Path, now: u64) -> Option<String> {
    let v: Value = serde_json::from_slice(&fs::read(sizes_file(home)).ok()?).ok()?;
    let at = v["at_ms"].as_u64().unwrap_or(0);
    let mut big: Vec<&Value> = v["folders"]
        .as_array()?
        .iter()
        .filter(|f| f["bytes"].as_u64().is_none_or(|b| b >= BIG_BYTES))
        .collect();
    big.sort_by_key(|f| std::cmp::Reverse(f["bytes"].as_u64().unwrap_or(u64::MAX)));
    let ago = |ms: u64| {
        let d = now.saturating_sub(ms) / 1000;
        if d >= 86_400 {
            format!("{} days ago", d / 86_400)
        } else {
            format!("{} h ago", d / 3_600)
        }
    };
    let when = format!("measured {} min ago", now.saturating_sub(at) / 60_000);
    if big.is_empty() {
        return Some(format!(
            "No build folder gp knows is over {} ({when})",
            gb(BIG_BYTES)
        ));
    }
    let total: u64 = big.iter().filter_map(|f| f["bytes"].as_u64()).sum();
    Some(format!(
        "{} build folder(s) over {}, {} in all ({when}): {}",
        big.len(),
        gb(BIG_BYTES),
        gb(total),
        big.iter()
            .map(|f| format!(
                "{} {} ({}, {}{})",
                f["path"].as_str().unwrap_or("?"),
                f["size"].as_str().unwrap_or("?"),
                f["what"].as_str().unwrap_or("?"),
                f["last_ms"].as_u64().map_or_else(
                    || "no build time read".to_owned(),
                    |t| format!("last built {}", ago(t))
                ),
                if f["leftover"] == json!(true) {
                    "; a leftover gp loop clean removes"
                } else {
                    ""
                }
            ))
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

/// A volume's free space and where it is mounted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Volume {
    pub(crate) free: u64,
    pub(crate) mount: String,
}

/// The volume holding `p`, from `df -Pk`: of its nearest folder that is
/// there, since a home not made yet is on its parent's volume.
pub(crate) fn volume(p: &Path) -> Option<Volume> {
    let there = p.ancestors().find(|a| a.exists())?;
    let o = std::process::Command::new("df")
        .arg("-Pk")
        .arg(there)
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    parse_volume(&String::from_utf8_lossy(&o.stdout))
}

/// `df -Pk`'s one line: the free kilobytes in bytes, and the mount point.
fn parse_volume(text: &str) -> Option<Volume> {
    let words: Vec<&str> = text.lines().nth(1)?.split_whitespace().collect();
    let kb: u64 = words.get(3)?.parse().ok()?;
    let mount = words.get(5..)?.join(" ");
    (!mount.is_empty()).then_some(Volume {
        free: kb * 1024,
        mount,
    })
}

/// The volumes of `read`, each once with whose it is (`the home's`, `the
/// checkout's`): two places on one mount are one volume with both names,
/// and a place whose volume could not be read (None) is left out.
fn each_once(read: &[(&'static str, Option<Volume>)]) -> Vec<(Vec<&'static str>, Volume)> {
    let mut volumes: Vec<(Vec<&'static str>, Volume)> = Vec::new();
    for (whose, v) in read {
        let Some(v) = v else {
            continue;
        };
        match volumes.iter_mut().find(|(_, x)| x.mount == v.mount) {
            Some((names, _)) => names.push(whose),
            None => volumes.push((vec![whose], v.clone())),
        }
    }
    volumes
}

/// A volume in words: `the home's and the checkout's disk (MOUNT)`.
fn named(names: &[&str], v: &Volume) -> String {
    format!("{} disk ({})", names.join(" and "), v.mount)
}

/// Why gp serve's runner starts no new worker, or None: a volume of `read`
/// (each place with its volume as [`volume`] read it) has less than
/// `floor` bytes free. The words name each such volume, its free space
/// and the floor. A volume with exactly the floor free is not under it,
/// as in [`health`], and one that could not be read (None) holds nothing:
/// a `df` that fails must not stop the loop.
pub(crate) fn runner_hold(read: &[(&'static str, Option<Volume>)], floor: u64) -> Option<String> {
    let low: Vec<String> = each_once(read)
        .iter()
        .filter(|(_, v)| v.free < floor)
        .map(|(n, v)| format!("{} has {} free", named(n, v), gb(v.free)))
        .collect();
    (!low.is_empty()).then(|| {
        format!(
            "{}, under the floor of {} (gp loop set --disk-floor): no new worker starts until it is over the floor again (gp loop trees clean --write and gp loop clean free space)",
            low.join(" and "),
            gb(floor)
        )
    })
}

/// How long a read of the volumes for the runner's hold is kept: the
/// runner looks every few seconds and the page asks as often, and each
/// read runs `df`.
const HOLD_KEPT: Duration = Duration::from_secs(30);

/// The last [`runner_hold_now`]: when, for which home and floor, and what.
type KeptHold = (Instant, PathBuf, u64, Option<String>);
static HOLD: Mutex<Option<KeptHold>> = Mutex::new(None);

/// [`runner_hold`] for `home` now: its floor ([`floor_bytes`]) against the
/// home's volume and the volume of `checkout` (the gameprinter checkout,
/// as `gp loop health` finds it; asked for only when the disk is read).
/// The read is kept for [`HOLD_KEPT`], so the runner starts workers again
/// by itself within that of the disk being over the floor.
pub(crate) fn runner_hold_now(
    home: &Path,
    checkout: impl FnOnce() -> Option<PathBuf>,
) -> Option<String> {
    let floor = floor_bytes(home);
    let mut kept = HOLD.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, h, f, why)) = kept.as_ref()
        && at.elapsed() < HOLD_KEPT
        && h == home
        && *f == floor
    {
        return why.clone();
    }
    let why = runner_hold(
        &[
            ("the home's", volume(home)),
            ("the checkout's", checkout().as_deref().and_then(volume)),
        ],
        floor,
    );
    *kept = Some((Instant::now(), home.to_path_buf(), floor, why.clone()));
    why
}

/// `gp loop health`'s line on the disk: Ok(line), or Err(problem) when
/// the home's or the checkout's volume has less than `floor` free, with
/// the [`LISTED`] largest build folders of [`known`], each measured for at
/// most `limit`. The sizes are read only under the floor. None when no
/// volume could be read. `volume_of` is [`volume`].
pub(crate) fn health(
    home: &Path,
    checkout: Option<&Path>,
    gate_home: Option<&Path>,
    floor: u64,
    limit: Duration,
    volume_of: &dyn Fn(&Path) -> Option<Volume>,
) -> Option<Result<String, String>> {
    let volumes = each_once(&[
        ("the home's", volume_of(home)),
        ("the checkout's", checkout.and_then(volume_of)),
    ]);
    if volumes.is_empty() {
        return None;
    }
    let low: Vec<&(Vec<&str>, Volume)> = volumes.iter().filter(|(_, v)| v.free < floor).collect();
    if low.is_empty() {
        return Some(Ok(format!(
            "{}, over the floor of {}",
            volumes
                .iter()
                .map(|(n, v)| format!("{} free on {}", gb(v.free), named(n, v)))
                .collect::<Vec<_>>()
                .join(" and "),
            gb(floor)
        )));
    }
    let folders = known(home, checkout, gate_home);
    let paths: Vec<PathBuf> = folders.iter().map(|k| k.path.clone()).collect();
    let mut sized: Vec<(Known, Size)> = folders
        .into_iter()
        .zip(measure_all(&paths, limit))
        .collect();
    sized.sort_by(|a, b| a.1.rank().cmp(&b.1.rank()).then(a.0.path.cmp(&b.0.path)));
    let list = if sized.is_empty() {
        "gp knows no build folder there, so free space elsewhere".to_owned()
    } else {
        format!(
            "The largest build folders gp knows: {}{}",
            sized
                .iter()
                .take(LISTED)
                .map(|(k, s)| format!("{} {} ({})", k.path.display(), s.words(), k.what))
                .collect::<Vec<_>>()
                .join(", "),
            match sized.len().saturating_sub(LISTED) {
                0 => String::new(),
                n => format!("; and {n} more"),
            }
        )
    };
    Some(Err(format!(
        "{}, under the floor of {} (disk_floor_gb in loop.toml, gp loop set --disk-floor). {list}. gp loop trees clean lists the target folders of worktrees nothing uses, with sizes, and --write removes them; gp loop clean clears ended workers' builds, old regenerate folders, module kits and score cache files older than a day, the worktrees of workers that ended over 6 hours ago and the object files later builds replaced in the checkout's target (--retired also the retired landing home's builds).",
        capital(
            &low.iter()
                .map(|(n, v)| format!("{} has {} free", named(n, v), gb(v.free)))
                .collect::<Vec<_>>()
                .join(" and ")
        ),
        gb(floor)
    )))
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// The pid a worktree's lock names (`... (pid 123 start ...)`).
fn lock_pid(text: &str) -> Option<u64> {
    let rest = &text[text.find("pid ")? + 4..];
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// The newest change time of a target folder's own top folders: the
/// folder, each profile's, and each profile's `deps`, `build`,
/// `incremental` and `.fingerprint`. A few reads, whatever its size.
fn last_built(target: &Path) -> Option<SystemTime> {
    let mut dirs = vec![target.to_path_buf()];
    for profile in folders_of(target) {
        for sub in ["deps", "build", "incremental", ".fingerprint"] {
            dirs.push(profile.join(sub));
        }
        dirs.push(profile);
    }
    dirs.iter()
        .filter_map(|d| fs::metadata(d).ok()?.modified().ok())
        .max()
}

/// A cargo lock file of `target` that a process holds now: cargo locks
/// `.cargo-lock` in a profile's folder while it builds there. A lock it
/// could take it lets go with an unlock: one only dropped stays held while
/// a child started in that moment, which has a copy, hasn't exec'd yet.
fn held_cargo_lock(target: &Path) -> Option<PathBuf> {
    let mut locks = vec![target.join(".cargo-lock")];
    for profile in folders_of(target) {
        locks.push(profile.join(".cargo-lock"));
        // A target triple's folder holds profiles of its own.
        locks.extend(
            folders_of(&profile)
                .into_iter()
                .map(|p| p.join(".cargo-lock")),
        );
    }
    locks.into_iter().find(|l| {
        fs::File::open(l).is_ok_and(|f| match f.try_lock() {
            Ok(()) => {
                let _ = f.unlock();
                false
            }
            Err(e) => matches!(e, fs::TryLockError::WouldBlock),
        })
    })
}

/// Why worktree `tree`'s target folder is in use or its work not
/// finished, decided so that a doubt leaves it: None only when every
/// check passed.
///
/// - A loop tree whose worker's record is live with its process running.
/// - No git record of the worktree (its `.git` file names none).
/// - A lock on the worktree (`git worktree lock`, which an agent's tool
///   writes with its pid) that names a live process, or names no pid.
/// - A change not committed, or a status git can't give.
/// - A cargo lock in the target folder that a process holds.
/// - Something built there within `built_lately`.
pub(crate) fn in_use(home: &Path, tree: &Path, built_lately: Duration) -> Option<String> {
    let target = tree.join("target");
    if tree.parent() == Some(crate::trees::trees_dir(home).as_path()) {
        let id = tree.file_name()?.to_string_lossy().into_owned();
        let at_work = gp_mcp::steps::workers(home)
            .into_iter()
            .find(|w| w["step"]["id"] == json!(id) && gp_mcp::steps::holds(w));
        if let Some(w) = at_work {
            return Some(format!(
                "its worker is at work (pid {})",
                w["pid"].as_u64().unwrap_or(0)
            ));
        }
    }
    let Some(gitdir) = crate::builds::worktree_gitdir(tree).filter(|d| d.is_dir()) else {
        return Some("it is no git worktree gp can read (its .git file names no record), so nothing says its work is finished".to_owned());
    };
    if let Ok(lock) = fs::read_to_string(gitdir.join("locked")) {
        let lock = lock.trim();
        match lock_pid(lock) {
            Some(pid) if gp_mcp::proc::alive(pid) => {
                return Some(format!(
                    "its lock names a process that runs (pid {pid}): {lock}"
                ));
            }
            Some(_) => {}
            None => {
                return Some(format!(
                    "it is locked, and the lock names no pid to check: {lock:?}"
                ));
            }
        }
    }
    match crate::serve::work::git_ok(tree, &["status", "--porcelain"]) {
        Err(e) => return Some(format!("git can't give its status ({e:#})")),
        Ok(s) if !s.trim().is_empty() => {
            return Some(format!(
                "{} not committed",
                match s.lines().filter(|l| !l.trim().is_empty()).count() {
                    1 => "1 change is".to_owned(),
                    n => format!("{n} changes are"),
                }
            ));
        }
        Ok(_) => {}
    }
    if let Some(l) = held_cargo_lock(&target) {
        return Some(format!("a build holds its cargo lock ({})", l.display()));
    }
    if !built_lately.is_zero()
        && let Some(age) = last_built(&target).and_then(|t| t.elapsed().ok())
        && age < built_lately
    {
        return Some(format!(
            "something was built there {} min ago (under {} min)",
            age.as_secs() / 60,
            built_lately.as_secs() / 60
        ));
    }
    None
}

/// One worktree's target folder, for `gp loop trees clean`.
#[derive(Debug, Clone)]
pub(crate) struct TreeTarget {
    pub(crate) tree: PathBuf,
    pub(crate) target: PathBuf,
    /// `an agent worktree` or `a loop worktree`.
    pub(crate) kind: &'static str,
    /// Why it is left; None when it can go.
    pub(crate) in_use: Option<String>,
    pub(crate) size: Size,
}

impl TreeTarget {
    fn json(&self) -> Value {
        json!({
            "tree": self.tree,
            "target": self.target,
            "kind": self.kind,
            "bytes": self.size.bytes(),
            "size": self.size.words(),
            "why": self.in_use,
        })
    }
}

/// The target folder of each worktree under the checkout's
/// `.claude/worktrees` and of each of the loop's trees, with why it is in
/// use ([`in_use`]) and its size, read for at most `limit`. A tree with
/// no target folder is not listed; a target that is a link is left.
pub(crate) fn tree_targets(
    home: &Path,
    checkout: Option<&Path>,
    built_lately: Duration,
    limit: Duration,
) -> Vec<TreeTarget> {
    let mut trees: Vec<(PathBuf, &'static str)> = Vec::new();
    if let Some(c) = checkout {
        trees.extend(
            folders_of(&agent_trees(c))
                .into_iter()
                .map(|t| (t, "an agent worktree")),
        );
    }
    trees.extend(
        folders_of(&crate::trees::trees_dir(home))
            .into_iter()
            .map(|t| (t, "a loop worktree")),
    );
    trees.retain(|(t, _)| fs::symlink_metadata(t.join("target")).is_ok());
    let targets: Vec<PathBuf> = trees.iter().map(|(t, _)| t.join("target")).collect();
    trees
        .into_iter()
        .zip(measure_all(&targets, limit))
        .map(|((tree, kind), size)| {
            let target = tree.join("target");
            let in_use = if fs::symlink_metadata(&target).is_ok_and(|m| m.is_dir()) {
                in_use(home, &tree, built_lately)
            } else {
                Some("its target is a link or a file, not a folder".to_owned())
            };
            TreeTarget {
                tree,
                target,
                kind,
                in_use,
                size,
            }
        })
        .collect()
}

/// `gp loop trees clean [--write]`: lists the target folders of
/// [`tree_targets`] that nothing uses, with sizes, and those left with
/// why; with `write` removes the first, each checked once more just
/// before it goes. A tree itself is never removed.
pub(crate) fn clean(
    home: &Path,
    checkout: Option<&Path>,
    write: bool,
    built_lately: Duration,
    limit: Duration,
) -> Outcome {
    let all = tree_targets(home, checkout, built_lately, limit);
    let (mut gone, mut left): (Vec<TreeTarget>, Vec<TreeTarget>) =
        all.into_iter().partition(|t| t.in_use.is_none());
    if write {
        let mut kept = Vec::new();
        gone.retain_mut(|t| {
            // Something may have begun to use it since the list was made.
            if let Some(why) = in_use(home, &t.tree, built_lately) {
                t.in_use = Some(format!("in use again: {why}"));
            } else if let Err(e) = fs::remove_dir_all(&t.target) {
                t.in_use = Some(format!("it couldn't be removed: {e}"));
            }
            if t.in_use.is_some() {
                kept.push(t.clone());
            }
            t.in_use.is_none()
        });
        left.extend(kept);
    }
    let total: u64 = gone.iter().filter_map(|t| t.size.bytes()).sum();
    let unmeasured = gone.iter().filter(|t| t.size.bytes().is_none()).count();
    let folders = |n: usize| format!("{n} target {}", if n == 1 { "folder" } else { "folders" });
    let mut lines = vec![if gone.is_empty() {
        "No worktree's target folder to remove.".to_owned()
    } else {
        format!(
            "{} {}, {}{}{}:",
            if write { "Removed" } else { "Would remove" },
            folders(gone.len()),
            gb(total),
            match unmeasured {
                0 => String::new(),
                n => format!(" and {n} not measured"),
            },
            if write {
                ""
            } else {
                " (gp loop trees clean --write removes them; each tree stays)"
            }
        )
    }];
    for t in &gone {
        lines.push(format!(
            "  {}  {} ({})",
            t.size.words(),
            t.target.display(),
            t.kind
        ));
    }
    if !left.is_empty() {
        lines.push(format!("Left, {}:", folders(left.len())));
        for t in &left {
            lines.push(format!(
                "  {}  {} ({}): {}",
                t.size.words(),
                t.target.display(),
                t.kind,
                t.in_use.as_deref().unwrap_or("")
            ));
        }
    }
    Outcome::ok(
        json!({
            "write": write,
            "removed": gone.iter().map(TreeTarget::json).collect::<Vec<_>>(),
            "left": left.iter().map(TreeTarget::json).collect::<Vec<_>>(),
            "bytes": total,
            "not_measured": unmeasured,
        }),
        lines.join("\n"),
    )
}

/// Removes the target folder inside worktree `tree`, once its worker
/// ended: the runner calls it for a loop tree as it removes the worker's
/// build under the target root. Gives the bytes it held, as far as they
/// were read in [`SIZE_LIMIT`]; None when there was no such folder or it
/// couldn't be removed. The tree and everything else in it stay.
pub(crate) fn remove_tree_target(tree: &Path) -> Option<Size> {
    let target = tree.join("target");
    if !fs::symlink_metadata(&target).is_ok_and(|m| m.is_dir()) {
        return None;
    }
    let size = measure(&target, SIZE_LIMIT);
    fs::remove_dir_all(&target).ok().map(|()| size)
}

/// What [`old_builds`] clears of one profile's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OldBuilds {
    pub(crate) profile: PathBuf,
    /// Object files a later build replaced.
    pub(crate) objects: usize,
    /// Compiled copies (one package's build of one hash) no build of the
    /// last day used.
    pub(crate) copies: usize,
    /// Crates' incremental data older than a day.
    pub(crate) incremental: usize,
    /// What removing them frees: a file with a link that stays frees
    /// nothing.
    pub(crate) bytes: u64,
}

/// How long a compiled copy or a crate's incremental data stays unused.
const BUILDS_KEPT: Duration = Duration::from_secs(86_400);

/// The profile folders under `target` that cargo builds in, each with a
/// `.cargo-lock` and a `deps` folder: `target/debug`, a triple's
/// (`target/TRIPLE/debug`), and those of a target folder kept inside it
/// (`target/NAME/debug`, `target/NAME/TRIPLE/debug`). Links not followed.
fn profiles(target: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut level = vec![target.to_path_buf()];
    for _ in 0..3 {
        let mut below = Vec::new();
        for d in level.iter().flat_map(|d| folders_of(d)) {
            if d.join(".cargo-lock").is_file() && d.join("deps").is_dir() {
                out.push(d);
            } else {
                below.push(d);
            }
        }
        level = below;
    }
    out.sort();
    out
}

/// The object files in `deps` that a later build of the same crate
/// replaced. An incremental build of a binary or a test leaves its objects
/// there as `CRATE-HASH.UNIT.BUILD.rcgu.o`, one set a build (BUILD is the
/// rustc run's), and the linked file reads its debug info from the set it
/// was linked from. The next build writes a set under another BUILD and
/// neither rustc nor cargo removes the one before. Kept for each
/// CRATE-HASH is the set with the newest file, and every set whose newest
/// file is as new: an object no edit changed is a link to the build
/// before's, with its time. A file whose time can't be read leaves the
/// whole folder as it is.
fn old_object_files(deps: &Path) -> Vec<(PathBuf, fs::Metadata)> {
    type Set = (SystemTime, Vec<(PathBuf, fs::Metadata)>);
    let mut crates: BTreeMap<String, BTreeMap<String, Set>> = BTreeMap::new();
    for e in fs::read_dir(deps).into_iter().flatten().flatten() {
        let file = e.file_name().to_string_lossy().into_owned();
        let parts: Vec<&str> = file.split('.').collect();
        let [krate, _unit, build, "rcgu", "o"] = parts[..] else {
            continue;
        };
        let Ok(m) = fs::symlink_metadata(e.path()) else {
            return Vec::new();
        };
        let Ok(at) = m.modified() else {
            return Vec::new();
        };
        let set = crates
            .entry(krate.to_owned())
            .or_default()
            .entry(build.to_owned())
            .or_insert((at, Vec::new()));
        set.0 = set.0.max(at);
        set.1.push((e.path(), m));
    }
    let mut out = Vec::new();
    for sets in crates.into_values() {
        let newest = sets.values().map(|(at, _)| *at).max();
        out.extend(
            sets.into_values()
                .filter(|(at, _)| Some(*at) != newest)
                .flat_map(|(_, files)| files),
        );
    }
    out
}

/// The bytes removing all of `files` frees. Sets share the objects no edit
/// changed as hard links, so a file counts once, and only when every link
/// to it is among them (2026-12-17: 51 GB of old objects by their sizes
/// held 23 GB).
fn freed_by(files: &[(PathBuf, fs::Metadata)]) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let mut seen: BTreeMap<(u64, u64), (u64, u64, u64)> = BTreeMap::new();
        for (_, m) in files {
            seen.entry((m.dev(), m.ino()))
                .or_insert((0, m.nlink(), m.len()))
                .0 += 1;
        }
        seen.values()
            .filter(|(here, links, _)| here >= links)
            .map(|(_, _, len)| len)
            .sum()
    }
    #[cfg(not(unix))]
    {
        files.iter().map(|(_, m)| m.len()).sum()
    }
}

/// Every file under `p`, or `p` itself when it is no folder; links not
/// followed.
fn files_under(p: &Path) -> Vec<(PathBuf, fs::Metadata)> {
    let mut out = Vec::new();
    let mut stack = vec![p.to_path_buf()];
    while let Some(p) = stack.pop() {
        match fs::symlink_metadata(&p) {
            Ok(m) if m.is_dir() => stack.extend(
                fs::read_dir(&p)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.path()),
            ),
            Ok(m) => out.push((p, m)),
            Err(_) => {}
        }
    }
    out
}

/// Whether nothing directly in `dir`, nor `dir` itself, changed within
/// [`BUILDS_KEPT`]. A time that can't be read is no sign of age.
fn unchanged_for_a_day(dir: &Path) -> bool {
    let entries = fs::read_dir(dir).into_iter().flatten().flatten();
    std::iter::once(dir.to_path_buf())
        .chain(entries.map(|e| e.path()))
        .all(|p| {
            fs::symlink_metadata(&p)
                .and_then(|m| m.modified())
                .is_ok_and(|at| at.elapsed().is_ok_and(|a| a >= BUILDS_KEPT))
        })
}

/// The hash cargo names a build by: `crate-HASH` in a file's name before
/// its first dot, 16 hex digits.
fn build_hash(name: &str) -> Option<&str> {
    let (_, hash) = name.split('.').next()?.rsplit_once('-')?;
    (hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit())).then_some(hash)
}

/// The compiled copies in a profile's `deps` that no build of the last day
/// used, each with its files there and its fingerprint folder. Every other
/// `-p` selection or feature set gives a crate another hash and leaves its
/// copy beside the ones before.
///
/// Cargo writes no time when it finds a build fresh, so use is read from
/// its records (`.fingerprint/PACKAGE-HASH`): one written within
/// [`BUILDS_KEPT`] was built then, and used every build its JSON's `deps`
/// name by their fingerprints, and those theirs. A build that compiled
/// nothing leaves no trace, so what it alone used goes, and is compiled
/// once more when next asked for. A file no record names stays.
fn unused_copies(profile: &Path) -> Vec<(PathBuf, Vec<PathBuf>)> {
    struct Record {
        dir: PathBuf,
        deps: Vec<u64>,
        files: Vec<PathBuf>,
    }
    let mut records: BTreeMap<String, Record> = BTreeMap::new();
    let mut by_print: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    let mut reached: Vec<String> = Vec::new();
    for dir in folders_of(&profile.join(".fingerprint")) {
        let name = dir.file_name().unwrap_or_default().to_string_lossy();
        let Some(hash) = build_hash(&name).map(str::to_owned) else {
            continue;
        };
        let mut deps = Vec::new();
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let json = e.path();
            if json.extension().is_none_or(|x| x != "json") {
                continue;
            }
            // Beside NAME.json, NAME holds the build's own fingerprint:
            // the hex of its number's bytes, the lowest first.
            if let Some(n) = fs::read_to_string(json.with_extension(""))
                .ok()
                .and_then(|t| u64::from_str_radix(t.trim(), 16).ok())
            {
                by_print
                    .entry(n.swap_bytes())
                    .or_default()
                    .push(hash.clone());
            }
            let v: Value = fs::read(&json)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            // Each is [package, name, public, fingerprint].
            deps.extend(
                v["deps"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|d| d[3].as_u64()),
            );
        }
        if !unchanged_for_a_day(&dir) {
            reached.push(hash.clone());
        }
        records.insert(
            hash,
            Record {
                dir,
                deps,
                files: Vec::new(),
            },
        );
    }
    let mut used: BTreeSet<String> = BTreeSet::new();
    while let Some(hash) = reached.pop() {
        if let Some(r) = records.get(&hash)
            && used.insert(hash)
        {
            reached.extend(
                r.deps
                    .iter()
                    .filter_map(|d| by_print.get(d))
                    .flatten()
                    .cloned(),
            );
        }
    }
    records.retain(|hash, _| !used.contains(hash));
    for e in fs::read_dir(profile.join("deps"))
        .into_iter()
        .flatten()
        .flatten()
    {
        if let Some(r) =
            build_hash(&e.file_name().to_string_lossy()).and_then(|h| records.get_mut(h))
        {
            r.files.push(e.path());
        }
    }
    records
        .into_values()
        .filter(|r| !r.files.is_empty())
        .map(|r| (r.dir, r.files))
        .collect()
}

/// Removes a file, or a folder with all in it.
fn remove(p: &Path) -> bool {
    if fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()) {
        fs::remove_dir_all(p).is_ok()
    } else {
        fs::remove_file(p).is_ok()
    }
}

/// What later builds left behind in every profile of the checkout's own
/// target folder, removed with `write`: the object files a later build
/// replaced ([`old_object_files`]), the compiled copies no build of the
/// last day used ([`unused_copies`]), and the incremental data of each
/// crate not built for a day. gp loop clean and gp serve's hourly sweep
/// call it. Nothing cleared that folder: on 2026-12-17 it was 102 GB with
/// the disk under its floor
/// (trouble-the-home-s-and-the-checkout-s-disk-349dd5), and on 2026-12-22
/// it grew by 50 GB in a day (GitHub issue 363). Each profile's cargo lock
/// is held meanwhile, so no build starts there, and a profile a build
/// holds is skipped. What each profile had, and those skipped with why. A
/// target that is a link is left.
pub(crate) fn old_builds(checkout: &Path, write: bool) -> (Vec<OldBuilds>, Vec<String>) {
    let (mut gone, mut skipped) = (Vec::new(), Vec::new());
    let target = checkout.join("target");
    if !fs::symlink_metadata(&target).is_ok_and(|m| m.is_dir()) {
        return (gone, skipped);
    }
    for profile in profiles(&target) {
        let Some(held) = fs::File::open(profile.join(".cargo-lock"))
            .ok()
            .filter(|f| f.try_lock().is_ok())
        else {
            skipped.push(format!(
                "{}: a build holds its cargo lock",
                profile.display()
            ));
            continue;
        };
        let go = |p: &Path| !write || remove(p);
        let mut files = Vec::new();
        let mut copies = 0;
        for (record, built) in unused_copies(&profile) {
            let mut all = true;
            for p in built {
                let under = files_under(&p);
                if go(&p) {
                    files.extend(under);
                } else {
                    all = false;
                }
            }
            // Its record last, so what couldn't go is found again.
            if all && go(&record) {
                copies += 1;
            }
        }
        let taken: BTreeSet<PathBuf> = files.iter().map(|(p, _)| p.clone()).collect();
        let mut objects = old_object_files(&profile.join("deps"));
        objects.retain(|(p, _)| !taken.contains(p) && go(p));
        let mut incremental = 0;
        for krate in folders_of(&profile.join("incremental")) {
            if unchanged_for_a_day(&krate) {
                let under = files_under(&krate);
                if go(&krate) {
                    incremental += 1;
                    files.extend(under);
                }
            }
        }
        // Unlocked, not only dropped ([`held_cargo_lock`]).
        let _ = held.unlock();
        let found = OldBuilds {
            profile,
            objects: objects.len(),
            copies,
            incremental,
            bytes: {
                files.append(&mut objects);
                freed_by(&files)
            },
        };
        if !files.is_empty() || found.copies + found.incremental > 0 {
            gone.push(found);
        }
    }
    (gone, skipped)
}

/// The lines on [`old_builds`], for gp loop clean and gp serve's log; None
/// when there is nothing to say.
pub(crate) fn old_builds_words(
    gone: &[OldBuilds],
    skipped: &[String],
    dry_run: bool,
) -> Option<String> {
    let mut lines: Vec<String> = gone
        .iter()
        .map(|o| {
            format!(
                "{} {} of old builds in {}: {} object files a later build replaced, {} compiled copies no build of the last day used, {} crates' incremental data older than a day",
                if dry_run { "Would clear" } else { "Cleared" },
                gb(o.bytes),
                o.profile.display(),
                o.objects,
                o.copies,
                o.incremental
            )
        })
        .collect();
    lines.extend(skipped.iter().map(|s| format!("  skipped {s}")));
    (!lines.is_empty()).then(|| lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    fn git_t(dir: &Path, args: &[&str]) {
        let ok = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .status()
            .unwrap()
            .success();
        assert!(ok, "git {args:?}");
    }

    /// A folder with one file of `bytes` bytes under a profile's folder.
    fn build(target: &Path, bytes: usize) {
        fs::create_dir_all(target.join("debug")).unwrap();
        fs::write(target.join("debug/gp"), vec![0u8; bytes]).unwrap();
    }

    const LONG: Duration = Duration::from_secs(60);

    /// GitHub issue 166: health says whether the workers' builds use
    /// sccache: with the locked cargo and sccache on PATH they do; with no
    /// locked cargo, sccache missing, GP_SCCACHE=0 or another wrapper they
    /// don't, and the line says why.
    #[test]
    fn health_says_whether_workers_builds_use_sccache() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let bin = t.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        let none = |_: &str| None;
        let path = std::ffi::OsString::from(bin.as_os_str());
        let no_lock = compile_cache_line(&home, Some(&path), &none).unwrap_err();
        assert!(no_lock.contains("no locked cargo"), "{no_lock}");
        fs::create_dir_all(home.join("bin/locked")).unwrap();
        fs::write(home.join("bin/locked/cargo"), "").unwrap();
        let missing = compile_cache_line(&home, Some(&path), &none).unwrap_err();
        assert!(missing.contains("sccache is not on PATH"), "{missing}");
        fs::write(bin.join("sccache"), "").unwrap();
        let ok = compile_cache_line(&home, Some(&path), &none).unwrap();
        assert!(
            ok.contains("share compiled crates through sccache") && ok.contains("work/sccache"),
            "{ok}"
        );
        let off = |k: &str| (k == "GP_SCCACHE").then(|| "0".to_owned());
        assert!(
            compile_cache_line(&home, Some(&path), &off)
                .unwrap_err()
                .contains("GP_SCCACHE=0")
        );
        let other = |k: &str| (k == "RUSTC_WRAPPER").then(|| "/usr/bin/other".to_owned());
        assert!(compile_cache_line(&home, Some(&path), &other).is_err());
    }

    /// GitHub issue 191: the old release checkout's target and the deleted
    /// train's folder are leftovers once unused for the days given; a
    /// fresh one isn't. gp loop clean's dry run lists them and removes
    /// nothing, and the run removes them.
    #[test]
    fn leftovers_unused_for_days_are_listed_then_removed() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let release = home.join("work/release-main/target");
        let train = gp_mcp::steps::loop_dir(home).join("train");
        build(&release, 1000);
        build(&train.join("target-web"), 500);
        let day = Duration::from_secs(86_400);
        assert!(
            leftovers(home, None, None, day, LONG).is_empty(),
            "built just now"
        );
        let found = leftovers(home, None, None, Duration::ZERO, LONG);
        let paths: Vec<&Path> = found.iter().map(|l| l.path.as_path()).collect();
        assert_eq!(paths, [release.as_path(), train.as_path()]);
        assert_eq!(found[0].size, Size::Bytes(1000));

        let (lines, v) = clean_leftovers(home, None, None, 0, true);
        assert!(
            lines[0].starts_with("Would remove 2 build folder(s) unused for 0 days"),
            "{lines:?}"
        );
        assert_eq!(v["bytes"], 1500);
        assert!(
            release.is_dir() && train.is_dir(),
            "a dry run removes nothing"
        );
        let (lines, _) = clean_leftovers(home, None, None, 0, false);
        assert!(lines[0].starts_with("Removed 2"), "{lines:?}");
        assert!(!release.exists() && !train.exists());
        assert!(
            home.join("work/release-main").is_dir(),
            "only the target goes"
        );
    }

    /// GitHub issue 191: health lists the kept folders over 5 GB, largest
    /// first, each with its owner and last build, a leftover named so; a
    /// folder too large to measure is listed too, and nothing is said
    /// before a measurement.
    #[test]
    fn health_lists_the_big_build_folders() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path();
        let now = 100 * 86_400_000u64;
        assert_eq!(big_folders_line(home, now), None);
        let f = sizes_file(home);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        let v = json!({"at_ms": now - 120_000, "folders": [
            {"path": "/c/target", "what": "the checkout's target", "bytes": 80u64 << 30, "size": "80.0 GB", "last_ms": now - 3_600_000, "leftover": false},
            {"path": "/h/work/release-main/target", "what": "the old release checkout's target", "bytes": 33u64 << 30, "size": "33.0 GB", "last_ms": now - 12 * 86_400_000, "leftover": true},
            {"path": "/h/small", "what": "a loop worker's build", "bytes": 1u64 << 30, "size": "1.0 GB", "last_ms": now, "leftover": false},
            {"path": "/h/huge", "what": "a build of the retired landing home", "bytes": null, "size": "over 120 s, not measured", "last_ms": null, "leftover": false},
        ]});
        fs::write(&f, v.to_string()).unwrap();
        let l = big_folders_line(home, now).unwrap();
        assert!(
            l.starts_with(
                "3 build folder(s) over 5.0 GB, 113.0 GB in all (measured 2 min ago): /h/huge"
            ),
            "{l}"
        );
        assert!(
            l.contains("/c/target 80.0 GB (the checkout's target, last built 1 h ago)"),
            "{l}"
        );
        assert!(l.contains("/h/work/release-main/target 33.0 GB (the old release checkout's target, last built 12 days ago; a leftover gp loop clean removes)"), "{l}");
        assert!(!l.contains("/h/small"), "{l}");
    }

    /// GitHub issue 120: the floor is 50 GB unless the home's loop.toml
    /// names another, and `df`'s line gives the free bytes and the mount.
    #[test]
    fn the_floor_is_50_gb_unless_loop_toml_names_one() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(floor_bytes(t.path()), 50 << 30);
        fs::write(t.path().join("loop.toml"), "disk_floor_gb = 80\n").unwrap();
        assert_eq!(floor_bytes(t.path()), 80 << 30);
        fs::write(t.path().join("loop.toml"), "disk_floor_gb = 0\n").unwrap();
        assert_eq!(floor_bytes(t.path()), 50 << 30);
        // The setting is written back only when it is set.
        let mut s = gp_mcp::steps::Settings::default();
        assert!(!toml::to_string(&s).unwrap().contains("disk_floor_gb"));
        s.disk_floor_gb = 80;
        assert!(toml::to_string(&s).unwrap().contains("disk_floor_gb = 80"));
        assert_eq!(
            parse_volume(
                "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/disk3s5 971350180 900000000 9437184 99% /System/Volumes/Data\n"
            ),
            Some(Volume {
                free: 9_437_184 * 1024,
                mount: "/System/Volumes/Data".into()
            })
        );
        assert_eq!(parse_volume(""), None);
        // The volume of a folder not made yet is its parent's.
        let v = volume(&t.path().join("not/made/yet")).unwrap();
        assert_eq!(v.mount, volume(t.path()).unwrap().mount);
    }

    /// GitHub issue 120: a folder's size is read for a limited time, and
    /// past it the folder is said to be not measured.
    #[test]
    fn a_size_is_read_for_a_limited_time() {
        let t = tempfile::tempdir().unwrap();
        build(&t.path().join("target"), 3000);
        fs::write(t.path().join("target/top"), vec![0u8; 500]).unwrap();
        assert_eq!(measure(&t.path().join("target"), LONG), Size::Bytes(3500));
        assert_eq!(
            measure(&t.path().join("target"), Duration::ZERO),
            Size::Over(Duration::ZERO)
        );
        assert_eq!(
            Size::Over(Duration::from_secs(5)).words(),
            "over 5 s, not measured"
        );
        assert_eq!(Size::Bytes(3 << 29).words(), "1.5 GB");
        assert_eq!(measure(&t.path().join("none"), LONG), Size::Bytes(0));
    }

    /// GitHub issue 120: gp loop health names a volume under the floor as
    /// a problem with the five largest build folders gp knows, largest
    /// first, and says nothing of sizes while every volume is over it. A
    /// folder whose size could not be read in time is listed before the
    /// ones that could.
    #[test]
    fn health_names_a_volume_under_the_floor_and_the_five_largest_build_folders() {
        if std::env::var_os("GP_TARGET_DIR").is_some_and(|v| !v.is_empty()) {
            return;
        }
        let t = tempfile::tempdir().unwrap();
        let (home, co, gate) = (
            t.path().join("home"),
            t.path().join("checkout"),
            t.path().join("home/gate"),
        );
        build(&co.join("target"), 5000);
        for (name, bytes) in [("a", 7000), ("b", 1000), ("c", 100)] {
            build(&agent_trees(&co).join(name).join("target"), bytes);
        }
        // A worktree that never built has no target and is not known.
        fs::create_dir_all(agent_trees(&co).join("d")).unwrap();
        let tree = crate::trees::trees_dir(&home).join("s00000000ee01");
        build(&tree.join("target"), 2000);
        build(
            &crate::builds::target_root(&home).join("loop-s00000000ee02"),
            6000,
        );
        build(&gate.join("tool/target"), 4000);
        build(&gate.join("tool/target-tests"), 3000);
        let all = known(&home, Some(&co), Some(&gate));
        assert_eq!(all.len(), 8);
        assert_eq!(all[0].what, "the checkout's target");

        let floor = 50 << 30;
        let one = |free: u64| {
            move |_: &Path| {
                Some(Volume {
                    free,
                    mount: "/".into(),
                })
            }
        };
        // Over the floor: one line, and the two places are one volume.
        assert_eq!(
            health(&home, Some(&co), Some(&gate), floor, LONG, &one(60 << 30)),
            Some(Ok(
                "60.0 GB free on the home's and the checkout's disk (/), over the floor of 50.0 GB"
                    .to_owned()
            ))
        );
        // Under it: the problem, with the five largest.
        let p = health(&home, Some(&co), Some(&gate), floor, LONG, &one(9 << 30))
            .unwrap()
            .unwrap_err();
        let d = |p: PathBuf| p.display().to_string();
        assert_eq!(
            p,
            format!(
                "The home's and the checkout's disk (/) has 9.0 GB free, under the floor of 50.0 GB (disk_floor_gb in loop.toml, gp loop set --disk-floor). The largest build folders gp knows: {} 0.0 GB (an agent worktree's target), {} 0.0 GB (a loop worker's build), {} 0.0 GB (the checkout's target), {} 0.0 GB (a build of the retired landing home), {} 0.0 GB (a build of the retired landing home); and 3 more. gp loop trees clean lists the target folders of worktrees nothing uses, with sizes, and --write removes them; gp loop clean clears ended workers' builds, old regenerate folders, module kits and score cache files older than a day, the worktrees of workers that ended over 6 hours ago and the object files later builds replaced in the checkout's target (--retired also the retired landing home's builds).",
                d(agent_trees(&co).join("a/target")),
                d(crate::builds::target_root(&home).join("loop-s00000000ee02")),
                d(co.join("target")),
                d(gate.join("tool/target")),
                d(gate.join("tool/target-tests")),
            )
        );
        // Two volumes, the checkout's under the floor: it alone is named.
        let two = |p: &Path| {
            Some(if p.ends_with("home") {
                Volume {
                    free: 70 << 30,
                    mount: "/h".into(),
                }
            } else {
                Volume {
                    free: 10 << 30,
                    mount: "/c".into(),
                }
            })
        };
        let p = health(&home, Some(&co), None, 80 << 30, LONG, &two)
            .unwrap()
            .unwrap_err();
        assert!(
            p.starts_with("The home's disk (/h) has 70.0 GB free and the checkout's disk (/c) has 10.0 GB free, under the floor of 80.0 GB "),
            "{p}"
        );
        let p = health(&home, Some(&co), None, floor, LONG, &two)
            .unwrap()
            .unwrap_err();
        assert!(
            p.starts_with("The checkout's disk (/c) has 10.0 GB free, under the floor of 50.0 GB "),
            "{p}"
        );
        assert_eq!(
            health(&home, Some(&co), None, 5 << 30, LONG, &two),
            Some(Ok(
                "70.0 GB free on the home's disk (/h) and 10.0 GB free on the checkout's disk (/c), over the floor of 5.0 GB"
                    .to_owned()
            ))
        );
        // No time to read a size: each is said to be not measured.
        let p = health(&home, Some(&co), None, floor, Duration::ZERO, &one(9 << 30))
            .unwrap()
            .unwrap_err();
        assert!(
            p.contains(&format!(
                "The largest build folders gp knows: {} over 0 s, not measured (an agent worktree's target), ",
                d(agent_trees(&co).join("a/target"))
            )),
            "{p}"
        );
        // No build folder known, and no volume read.
        let bare = t.path().join("bare");
        let p = health(&bare, None, None, floor, LONG, &one(1 << 30))
            .unwrap()
            .unwrap_err();
        assert!(
            p.contains("gp knows no build folder there, so free space elsewhere. "),
            "{p}"
        );
        assert_eq!(health(&bare, None, None, floor, LONG, &|_| None), None);
    }

    /// GitHub issue 120, point 4: the runner starts no new worker while a
    /// volume is under the floor, and the reason names the volume, its
    /// free space and the floor. A volume at the floor or over it, and one
    /// that could not be read, hold nothing.
    #[test]
    fn a_volume_under_the_floor_holds_the_runner_and_the_reason_names_it() {
        let floor = 50 << 30;
        let v = |free: u64, mount: &str| {
            Some(Volume {
                free,
                mount: mount.into(),
            })
        };
        let both = |home: Option<Volume>, checkout: Option<Volume>| {
            runner_hold(&[("the home's", home), ("the checkout's", checkout)], floor)
        };
        // Under: held, and the words name the volume, the space, the floor.
        assert_eq!(
            both(v(9 << 30, "/"), v(9 << 30, "/")).as_deref(),
            Some(
                "the home's and the checkout's disk (/) has 9.0 GB free, under the floor of 50.0 GB (gp loop set --disk-floor): no new worker starts until it is over the floor again (gp loop trees clean --write and gp loop clean free space)"
            )
        );
        // One byte under is under; equal and over are not.
        assert!(both(v(floor - 1, "/"), None).is_some());
        assert_eq!(both(v(floor, "/"), v(floor, "/")), None);
        assert_eq!(both(v(floor + 1, "/"), v(60 << 30, "/c")), None);
        // Two volumes: only the one under the floor is named.
        let why = both(v(70 << 30, "/h"), v(10 << 30, "/c")).unwrap();
        assert!(
            why.starts_with(
                "the checkout's disk (/c) has 10.0 GB free, under the floor of 50.0 GB "
            ),
            "{why}"
        );
        let two = both(v(1 << 30, "/h"), v(10 << 30, "/c")).unwrap();
        assert!(
            two.starts_with("the home's disk (/h) has 1.0 GB free and the checkout's disk (/c) has 10.0 GB free, under the floor of 50.0 GB "),
            "{two}"
        );
        // Unreadable: no hold, and a volume read beside it still counts.
        assert_eq!(both(None, None), None);
        assert_eq!(both(None, v(60 << 30, "/c")), None);
        assert_eq!(both(None, v(10 << 30, "/c")), Some(why.clone()));
        // Another floor.
        assert!(
            runner_hold(&[("the home's", v(60 << 30, "/"))], 80 << 30)
                .unwrap()
                .contains("has 60.0 GB free, under the floor of 80.0 GB ")
        );
        // As gp loop health's HELD line gives it.
        let line = crate::serve::runner_limits::health_line(&why);
        assert!(
            line.starts_with("HELD     the runner starts no worker: the checkout's disk (/c) "),
            "{line}"
        );
    }

    /// GitHub issue 120: gp loop trees clean lists the target folders of
    /// worktrees nothing uses and removes them only with --write, and
    /// never a tree. A tree is left when it has a change not committed,
    /// when its lock names a process that runs or no pid, when a build
    /// holds its cargo lock, when its loop worker is at work, when it is
    /// no git worktree, and when something built there lately.
    #[test]
    fn trees_clean_lists_then_removes_targets_and_leaves_a_tree_in_use() {
        let t = tempfile::tempdir().unwrap();
        let (home, co) = (t.path().join("home"), t.path().join("checkout"));
        fs::create_dir_all(&co).unwrap();
        git_t(&co, &["init", "-q", "-b", "main"]);
        fs::write(co.join(".gitignore"), "target\n.claude\n").unwrap();
        fs::write(co.join("a.txt"), "a\n").unwrap();
        git_t(&co, &["add", "."]);
        git_t(&co, &["commit", "-qm", "first"]);
        let agents = agent_trees(&co);
        fs::create_dir_all(&agents).unwrap();
        let loops = crate::trees::trees_dir(&home);
        fs::create_dir_all(&loops).unwrap();
        let add = |dir: &Path, name: &str| {
            let tree = dir.join(name);
            git_t(
                &co,
                &[
                    "worktree",
                    "add",
                    "-q",
                    "-b",
                    &format!("b-{name}"),
                    tree.to_str().unwrap(),
                ],
            );
            build(&tree.join("target"), 1000);
            tree
        };
        // A process that ended: its pid names nothing that runs.
        let mut gone = Command::new("true").spawn().unwrap();
        let dead = gone.id();
        gone.wait().unwrap();
        let done = add(&agents, "done");
        let ended = add(&agents, "ended");
        git_t(
            &co,
            &[
                "worktree",
                "lock",
                "--reason",
                &format!("agent ended (pid {dead} start then)"),
                ended.to_str().unwrap(),
            ],
        );
        let dirty = add(&agents, "dirty");
        fs::write(dirty.join("a.txt"), "changed\n").unwrap();
        fs::write(dirty.join("new.txt"), "new\n").unwrap();
        let live = add(&agents, "live");
        git_t(
            &co,
            &[
                "worktree",
                "lock",
                "--reason",
                &format!("agent live (pid {} start now)", std::process::id()),
                live.to_str().unwrap(),
            ],
        );
        let locked = add(&agents, "locked");
        git_t(&co, &["worktree", "lock", locked.to_str().unwrap()]);
        let building = add(&agents, "building");
        let lock_file = building.join("target/debug/.cargo-lock");
        fs::write(&lock_file, "").unwrap();
        let held = fs::File::open(&lock_file).unwrap();
        held.lock().unwrap();
        // A folder that is no worktree, and a worktree that never built.
        let plain = agents.join("plain");
        build(&plain.join("target"), 1000);
        git_t(
            &co,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "b-unbuilt",
                agents.join("unbuilt").to_str().unwrap(),
            ],
        );
        // The loop's trees: one whose worker ended, one at work.
        let (over, at_work) = ("s00000000ee01", "s00000000ee02");
        let loop_done = add(&loops, over);
        let loop_live = add(&loops, at_work);
        fs::create_dir_all(gp_mcp::steps::workers_dir(&home)).unwrap();
        for (id, state, pid) in [
            (over, "done", json!(null)),
            (at_work, "working", json!(std::process::id())),
        ] {
            fs::write(
                gp_mcp::steps::workers_dir(&home).join(format!("{id}.json")),
                json!({"step": {"id": id}, "state": state, "pid": pid}).to_string(),
            )
            .unwrap();
        }
        let why = |o: &Outcome, tree: &Path| -> String {
            o.json["left"]
                .as_array()
                .unwrap()
                .iter()
                .find(|l| l["tree"] == json!(tree))
                .unwrap_or_else(|| panic!("{} is not left: {}", tree.display(), o.text))["why"]
                .as_str()
                .unwrap()
                .to_owned()
        };
        let removed = |o: &Outcome| -> Vec<PathBuf> {
            o.json["removed"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| PathBuf::from(r["target"].as_str().unwrap()))
                .collect()
        };
        let can_go = [
            done.join("target"),
            ended.join("target"),
            loop_done.join("target"),
        ];

        // Without --write: listed with sizes, and nothing removed.
        let o = clean(&home, Some(&co), false, Duration::ZERO, LONG);
        assert_eq!(removed(&o), can_go);
        assert_eq!(o.json["bytes"], 3000);
        assert_eq!(o.json["write"], false);
        assert_eq!(
            o.text.lines().next().unwrap(),
            "Would remove 3 target folders, 0.0 GB (gp loop trees clean --write removes them; each tree stays):"
        );
        assert_eq!(
            o.text.lines().nth(1).unwrap(),
            format!(
                "  0.0 GB  {} (an agent worktree)",
                done.join("target").display()
            )
        );
        assert!(o.text.contains("\nLeft, 6 target folders:\n"), "{}", o.text);
        for tree in [
            &done, &ended, &dirty, &live, &locked, &building, &plain, &loop_done, &loop_live,
        ] {
            assert!(tree.join("target/debug/gp").is_file(), "{}", tree.display());
        }
        assert_eq!(why(&o, &dirty), "2 changes are not committed");
        assert_eq!(
            why(&o, &live),
            format!(
                "its lock names a process that runs (pid {0}): agent live (pid {0} start now)",
                std::process::id()
            )
        );
        assert!(
            why(&o, &locked).starts_with("it is locked, and the lock names no pid to check: "),
            "{}",
            why(&o, &locked)
        );
        assert_eq!(
            why(&o, &building),
            format!("a build holds its cargo lock ({})", lock_file.display())
        );
        assert!(
            why(&o, &plain).starts_with("it is no git worktree gp can read"),
            "{}",
            why(&o, &plain)
        );
        assert_eq!(
            why(&o, &loop_live),
            format!("its worker is at work (pid {})", std::process::id())
        );
        // Built lately: every one is left.
        let o = clean(&home, Some(&co), true, Duration::from_secs(3600), LONG);
        assert_eq!(removed(&o), Vec::<PathBuf>::new());
        assert_eq!(
            why(&o, &done),
            "something was built there 0 min ago (under 60 min)"
        );
        assert_eq!(
            o.text.lines().next().unwrap(),
            "No worktree's target folder to remove."
        );
        assert!(done.join("target/debug/gp").is_file());
        // A time limit of nothing: not measured, and still listed.
        let o = clean(&home, Some(&co), false, Duration::ZERO, Duration::ZERO);
        assert_eq!(o.json["not_measured"], 3);
        assert!(
            o.text
                .contains("Would remove 3 target folders, 0.0 GB and 3 not measured ("),
            "{}",
            o.text
        );
        assert!(
            o.text.contains(&format!(
                "  over 0 s, not measured  {} (a loop worktree)",
                loop_done.join("target").display()
            )),
            "{}",
            o.text
        );

        // With --write: the three go, their trees and the rest stay.
        let o = clean(&home, Some(&co), true, Duration::ZERO, LONG);
        assert_eq!(removed(&o), can_go);
        assert_eq!(
            o.text.lines().next().unwrap(),
            "Removed 3 target folders, 0.0 GB:"
        );
        for tree in [&done, &ended, &loop_done] {
            assert!(!tree.join("target").exists(), "{}", tree.display());
            assert!(tree.join("a.txt").is_file(), "{}", tree.display());
            assert!(tree.join(".git").is_file(), "{}", tree.display());
        }
        for tree in [&dirty, &live, &locked, &building, &plain, &loop_live] {
            assert!(tree.join("target/debug/gp").is_file(), "{}", tree.display());
        }
        assert!(agents.join("unbuilt/a.txt").is_file());
        assert!(dirty.join("new.txt").is_file());
        // Again: nothing more to remove. The lock let go, the build's
        // tree goes too.
        let o = clean(&home, Some(&co), true, Duration::ZERO, LONG);
        assert_eq!(removed(&o), Vec::<PathBuf>::new());
        held.unlock().unwrap();
        let o = clean(&home, Some(&co), true, Duration::ZERO, LONG);
        assert_eq!(removed(&o), [building.join("target")]);
        assert!(building.join("a.txt").is_file());
    }

    /// Row trouble-the-home-s-and-the-checkout-s-disk-349dd5: each debug
    /// build of the checkout left its objects beside the next build's, and
    /// nothing cleared them. The sets a later build replaced go; the newest
    /// set of each crate, one as new as it, and every other file stay, and
    /// a folder a build holds isn't touched. A file counts as freed only
    /// when its last link goes.
    #[test]
    fn old_objects_in_the_checkouts_target_go_and_each_crates_newest_set_stays() {
        let t = tempfile::tempdir().unwrap();
        let co = t.path().join("checkout");
        let debug = co.join("target/debug");
        let page = co.join("target/page-target/wasm32-unknown-unknown/debug");
        let busy = co.join("target/fastdev");
        let write = |profile: &Path, name: &str, bytes: usize, hours: u64| {
            let p = profile.join("deps").join(name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(profile.join(".cargo-lock"), "").unwrap();
            fs::write(&p, vec![0u8; bytes]).unwrap();
            fs::File::options()
                .write(true)
                .open(&p)
                .unwrap()
                .set_modified(SystemTime::now() - Duration::from_secs(hours * 3600))
                .unwrap();
            p
        };
        let app = "app-0123456789abcdef";
        // Three builds of one crate. The second's unit u2 is a link to the
        // first's, the third's to a file of its own build alone.
        let mut old = vec![
            write(&debug, &format!("{app}.u1.build1.rcgu.o"), 1000, 30),
            write(&debug, &format!("{app}.u2.build1.rcgu.o"), 200, 30),
            write(&debug, &format!("{app}.u3.build1.rcgu.o"), 50, 30),
            write(&debug, &format!("{app}.u1.build2.rcgu.o"), 1000, 20),
        ];
        let deps = debug.join("deps");
        let link = |from: &str, to: &str| {
            let to = deps.join(format!("{app}.{to}.rcgu.o"));
            fs::hard_link(deps.join(format!("{app}.{from}.rcgu.o")), &to).unwrap();
            to
        };
        old.push(link("u2.build1", "u2.build2"));
        let mut kept = vec![
            write(&debug, &format!("{app}.u1.build3.rcgu.o"), 1000, 2),
            link("u3.build1", "u3.build3"),
            // A build that changed nothing: its set is as new as the third.
            link("u1.build3", "u1.build4"),
            // Another build of the crate (a test's), older: its only set.
            write(&debug, "app-fedcba9876543210.u1.build0.rcgu.o", 70, 90),
            // What isn't an incremental build's object.
            write(&debug, app, 400, 90),
            write(&debug, &format!("{app}.d"), 5, 90),
            write(&debug, &format!("lib{app}.rlib"), 5, 90),
            write(
                &debug,
                &format!("{app}.app.5ea6b532528bcc05-cgu.06.rcgu.o"),
                5,
                90,
            ),
        ];
        // A target folder inside the target, for another triple.
        let paged = write(&page, "page-00.u1.build1.rcgu.o", 30, 9);
        kept.push(write(&page, "page-00.u1.build2.rcgu.o", 30, 1));
        // A profile a build holds now.
        kept.push(write(&busy, "app-11.u1.build1.rcgu.o", 10, 9));
        kept.push(write(&busy, "app-11.u1.build2.rcgu.o", 10, 1));
        let held = fs::File::open(busy.join(".cargo-lock")).unwrap();
        held.lock().unwrap();
        old.push(paged.clone());

        // u1 of two builds, and u2 once; u3 has a link that stays.
        let freed = if cfg!(unix) { 2200 } else { 2450 };
        let want = vec![
            OldBuilds {
                profile: debug.clone(),
                objects: 5,
                copies: 0,
                incremental: 0,
                bytes: freed,
            },
            OldBuilds {
                profile: page.clone(),
                objects: 1,
                copies: 0,
                incremental: 0,
                bytes: 30,
            },
        ];
        let skip = vec![format!("{}: a build holds its cargo lock", busy.display())];
        // Listed, and nothing removed.
        assert_eq!(old_builds(&co, false), (want.clone(), skip.clone()));
        assert!(old.iter().chain(&kept).all(|p| p.is_file()));
        assert_eq!(
            old_builds_words(&want[1..], &skip, true).unwrap(),
            format!(
                "Would clear 0.0 GB of old builds in {}: 1 object files a later build replaced, 0 compiled copies no build of the last day used, 0 crates' incremental data older than a day\n  skipped {}",
                page.display(),
                skip[0]
            )
        );
        // Removed, and nothing more to remove.
        assert_eq!(old_builds(&co, true), (want, skip.clone()));
        for p in &old {
            assert!(!p.exists(), "{}", p.display());
        }
        for p in &kept {
            assert!(p.is_file(), "{}", p.display());
        }
        assert_eq!(old_builds(&co, true), (Vec::new(), skip));
        // The build over, its old set goes too.
        held.unlock().unwrap();
        let (gone, skipped) = old_builds(&co, true);
        assert_eq!((gone.len(), gone[0].bytes), (1, 10));
        assert!(skipped.is_empty(), "{skipped:?}");
        assert_eq!(old_builds_words(&[], &[], false), None);
        // No target folder: nothing to say.
        assert_eq!(
            old_builds(&t.path().join("none"), true),
            (Vec::new(), Vec::new())
        );
    }

    /// GitHub issue 363: a made-up target as cargo leaves it. The copy of a
    /// crate no build of the last day used goes, with its record, and so
    /// does incremental data older than a day. What was built in the last
    /// day stays, with everything it was built from however old, and so
    /// does a file no record names.
    #[test]
    fn copies_no_build_of_the_last_day_used_and_old_incremental_data_go() {
        let t = tempfile::tempdir().unwrap();
        let co = t.path().join("checkout");
        let debug = co.join("target/debug");
        let aged = |p: &Path, hours: u64| {
            fs::File::open(p)
                .unwrap()
                .set_modified(SystemTime::now() - Duration::from_secs(hours * 3600))
                .unwrap();
        };
        let write = |name: &str, bytes: usize, hours: u64| {
            let p = debug.join(name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, vec![0u8; bytes]).unwrap();
            aged(&p, hours);
            p
        };
        // A record as cargo writes it: the build's own fingerprint in hex,
        // lowest byte first, and those of what it was built from.
        let record = |name: &str, print: u64, deps: &[u64], hours: u64| {
            let dir = debug.join(".fingerprint").join(name);
            fs::create_dir_all(&dir).unwrap();
            let hex: String = print
                .to_le_bytes()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            let deps: Vec<Value> = deps.iter().map(|d| json!([1, "d", false, d])).collect();
            fs::write(dir.join("lib-x"), hex).unwrap();
            fs::write(dir.join("lib-x.json"), json!({"deps": deps}).to_string()).unwrap();
            for f in ["lib-x", "lib-x.json", ""] {
                aged(&dir.join(f), hours);
            }
            dir
        };
        write(".cargo-lock", 0, 0);
        // The app built an hour ago from mid, and mid from low, both days
        // old; mid's other copy, with low's, was for a build of days ago.
        let big = 0xfedc_ba98_7654_3210;
        let kept_records = [
            record("app-00000000000000a1", 11, &[big], 1),
            record("mid-00000000000000b1", big, &[13], 70),
            record("low-00000000000000c1", 13, &[], 70),
        ];
        let old_records = [
            record("mid-00000000000000b2", 22, &[23], 70),
            record("low-00000000000000c2", 23, &[], 70),
        ];
        let kept = [
            write("deps/app-00000000000000a1", 10, 1),
            write("deps/libmid-00000000000000b1.rlib", 10, 70),
            write("deps/liblow-00000000000000c1.rmeta", 10, 70),
            write("deps/lost-00000000000000d1.d", 10, 70),
            write("incremental/app-1abc/s-1-x/dep-graph.bin", 10, 1),
        ];
        // The app's incremental folder is new by its session's.
        let old = [
            write("deps/libmid-00000000000000b2.rlib", 1000, 70),
            write("deps/mid-00000000000000b2.d", 100, 70),
            write("deps/mid-00000000000000b2.u1.build1.rcgu.o", 10, 71),
            write("deps/mid-00000000000000b2.u1.build2.rcgu.o", 10, 70),
            write("deps/liblow-00000000000000c2.rmeta", 200, 70),
            write("incremental/mid-2abc/s-1-x/dep-graph.bin", 3000, 70),
        ];
        aged(&debug.join("incremental/mid-2abc/s-1-x"), 70);
        aged(&debug.join("incremental/mid-2abc"), 70);

        let want = vec![OldBuilds {
            profile: debug.clone(),
            objects: 0,
            copies: 2,
            incremental: 1,
            bytes: 4320,
        }];
        assert_eq!(old_builds(&co, false), (want.clone(), Vec::new()));
        assert!(old.iter().chain(&kept).all(|p| p.is_file()));
        assert_eq!(old_builds(&co, true), (want, Vec::new()));
        for p in old.iter().chain(&old_records) {
            assert!(!p.exists(), "{}", p.display());
        }
        assert!(!debug.join("incremental/mid-2abc").exists());
        for p in kept.iter().chain(&kept_records) {
            assert!(p.exists(), "{}", p.display());
        }
        assert_eq!(old_builds(&co, true), (Vec::new(), Vec::new()));
    }

    /// Row tests-that-let-a-lock-go-fail-beside-forks: a child started
    /// while a cargo lock is looked at has a copy of the open file until it
    /// execs, and a lock only dropped stays held by that copy, so the next
    /// look said a build held it. Here nothing else takes the lock while
    /// other threads start processes: every look finds it free.
    #[test]
    fn a_cargo_lock_looked_at_is_free_again_beside_forks() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let t = tempfile::tempdir().unwrap();
        let co = t.path().join("checkout");
        let debug = co.join("target/debug");
        fs::create_dir_all(debug.join("deps")).unwrap();
        fs::write(debug.join(".cargo-lock"), "").unwrap();
        let over = AtomicBool::new(false);
        let (mut looks, mut held) = (0, 0);
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    while !over.load(Ordering::SeqCst) {
                        let _ = Command::new("true").output();
                    }
                });
            }
            let began = std::time::Instant::now();
            while began.elapsed() < Duration::from_millis(500) {
                looks += 2;
                held += usize::from(held_cargo_lock(&co.join("target")).is_some());
                held += old_builds(&co, false).1.len();
            }
            over.store(true, Ordering::SeqCst);
        });
        assert_eq!(held, 0, "of {looks} looks");
    }

    /// GitHub issue 120: as a loop worker ends, the target folder inside
    /// its tree goes and the tree stays.
    #[test]
    fn a_finished_trees_target_goes_and_the_tree_stays() {
        let t = tempfile::tempdir().unwrap();
        let tree = t.path().join("s00000000ee03");
        build(&tree.join("target"), 1234);
        fs::write(tree.join("change.patch"), "p\n").unwrap();
        assert_eq!(remove_tree_target(&tree), Some(Size::Bytes(1234)));
        assert!(!tree.join("target").exists());
        assert!(tree.join("change.patch").is_file());
        assert_eq!(remove_tree_target(&tree), None);
        // A target that is a link is not followed or removed.
        let elsewhere = t.path().join("elsewhere");
        build(&elsewhere, 10);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&elsewhere, tree.join("target")).unwrap();
            assert_eq!(remove_tree_target(&tree), None);
            assert!(elsewhere.join("debug/gp").is_file());
        }
    }
}
