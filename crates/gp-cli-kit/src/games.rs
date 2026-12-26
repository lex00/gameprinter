//! Where the games checkout is: `--games`, $GP_GAMES_DIR, the one gp
//! serve runs with or records, the way up from the current folder, its
//! `games`, beside the checkout, or gp's own under its home (moved from
//! gp-cli's roms_cmd.rs, which re-exports it).

use std::fs;
use std::path::{Path, PathBuf};

use gp_evidence::Paths;

/// The games checkout `gp serve --games` was given, for the parts of the
/// server that find one as a command does.
static SERVED_GAMES: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Records the games checkout gp serve runs with; [`games_dir`] gives it
/// when none is named, after GP_GAMES_DIR.
pub fn serve_games(games: &Path) {
    let _ = SERVED_GAMES.set(games.to_path_buf());
}

/// The games checkout, if there is one: `--games`, $GP_GAMES_DIR, the one
/// this gp serve was started with, the one the gp serve running for the
/// home records (serve.json, gp_mcp::asks::served_games), else the current
/// folder or the nearest one above it that holds a game (`GAME/roms.toml`),
/// else the current folder's `games` ([`takes_games`]), else a `games`
/// folder beside the current checkout (the gameprinter checkout, or the
/// main checkout of a worktree of it) that holds one (#175), else gp's own,
/// `$GP_HOME/games`, once [`games_made`] has made it. A game's folder has any name, so each folder on the way up is
/// listed; from inside the machine's temp folder the way up ends below
/// that folder ([`games_above`]). [`games_looked`] says where it looked
/// when it finds none.
pub fn games_dir(given: Option<&Path>) -> Option<PathBuf> {
    find_games(&Places::here(given), holds_a_game).ok()
}

/// The games folder a command that needs one uses: [`games_dir`]'s, else
/// gp's own under the home, `$GP_HOME/games`, made here the first time (a
/// first port or a first `gp serve`, with no folder of the person's named).
pub fn games_made(given: Option<&Path>, home: &Path) -> std::io::Result<PathBuf> {
    if let Some(g) = games_dir(given) {
        return Ok(g);
    }
    let own = own_games(home);
    fs::create_dir_all(&own)?;
    Ok(own)
}

/// A person's copy named by its name alone, `$GP_HOME/work/mcp/NAME`
/// (where the MCP server and `gp game new --empty` keep them): its folder
/// when `name` is one word and a game is there.
pub fn copy_named(home: &Path, name: &Path) -> Option<PathBuf> {
    if name.components().count() != 1 {
        return None;
    }
    let copy = home.join("work").join("mcp").join(name);
    gp_model::parts::exists(&copy).then_some(copy)
}

/// The folder a game named `game` is in: the games checkout named
/// (`given`), else the one found when it holds the game, else the folder
/// of the person's copies when a copy has that name ([`copy_named`]), so a
/// command finds a copy by its name as it finds a game (GitHub issue 409).
/// With no copy of the name it is [`games_dir`]'s answer.
pub fn games_of(given: Option<&Path>, game: &str) -> Option<PathBuf> {
    let found = games_dir(given);
    if given.is_some() || found.as_ref().is_some_and(|d| d.join(game).is_dir()) {
        return found;
    }
    Paths::from_env()
        .ok()
        .and_then(|p| copy_named(&p.home, Path::new(game)))
        .and_then(|c| c.parent().map(Path::to_path_buf))
        .or(found)
}

/// gp's own games folder, in its home.
fn own_games(home: &Path) -> PathBuf {
    home.join("games")
}

/// Where [`games_dir`] looked, in words, when it found no games checkout:
/// for a "not found" error to name. Empty when it finds one.
pub fn games_looked(given: Option<&Path>) -> String {
    match find_games(&Places::here(given), holds_a_game) {
        Ok(_) => String::new(),
        Err(looked) => looked.join("; "),
    }
}

/// The places [`games_dir`] looks, gathered once, so [`find_games`] tests
/// with made-up ones.
#[derive(Debug, Default)]
pub struct Places {
    pub given: Option<PathBuf>,
    pub env: Option<PathBuf>,
    /// The games checkout this process serves, when it is gp serve.
    pub serving: Option<PathBuf>,
    /// The games checkout the gp serve running for the home records.
    pub record: Option<PathBuf>,
    /// The record's file, named when there is none.
    pub record_file: Option<PathBuf>,
    pub cwd: Option<PathBuf>,
    pub temps: Vec<PathBuf>,
    /// Whether to look beside the current checkout: not in a unit test,
    /// and not for a home in the machine's temp folder, which is a test's
    /// (a test's gp, run from inside this repo, would else find the games
    /// checkout of the machine it runs on).
    pub beside: bool,
    /// gp's own games folder ([`games_made`]), there or not.
    pub own: Option<PathBuf>,
}

impl Places {
    fn here(given: Option<&Path>) -> Places {
        // A unit test reads no record of the machine's own gp serve and
        // looks beside no checkout of it: the search is tested on made-up
        // places (find_games).
        let machine = !cfg!(any(test, feature = "test-support"));
        let home = Paths::from_env().ok().map(|p| p.home);
        let temp = std::env::temp_dir();
        let temps = vec![temp.canonicalize().unwrap_or_else(|_| temp.clone()), temp];
        let test_home = home.as_deref().is_some_and(|h| {
            let h = h.canonicalize().unwrap_or_else(|_| h.to_path_buf());
            temps.iter().any(|t| h.starts_with(t))
        });
        Places {
            given: given.map(Path::to_path_buf),
            env: std::env::var_os("GP_GAMES_DIR")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
            serving: SERVED_GAMES.get().cloned(),
            record: home
                .as_deref()
                .filter(|_| machine)
                .and_then(gp_mcp::asks::served_games),
            record_file: home.as_deref().map(gp_mcp::asks::serve_file),
            cwd: std::env::current_dir().ok(),
            temps,
            beside: machine && !test_home,
            own: home.as_deref().map(own_games),
        }
    }
}

/// The games checkout from `p`, in [`games_dir`]'s order, or every place
/// looked, in words.
pub fn find_games(p: &Places, holds: impl Fn(&Path) -> bool) -> Result<PathBuf, Vec<String>> {
    if let Some(g) = &p.given {
        return Ok(g.clone());
    }
    if let Some(g) = p.env.as_ref().or(p.serving.as_ref()) {
        return Ok(g.clone());
    }
    let mut looked = vec!["$GP_GAMES_DIR (not set)".to_owned()];
    if let Some(g) = &p.record {
        return Ok(g.clone());
    }
    looked.push(match &p.record_file {
        Some(f) => format!(
            "the record of the gp serve running for this home ({}, or the older page.json beside it): none runs, or it names no games checkout",
            f.display()
        ),
        None => "the record of a running gp serve: no home to read it in".to_owned(),
    });
    let Some(cwd) = &p.cwd else {
        looked.push("the current folder, which couldn't be read".to_owned());
        return Err(looked);
    };
    if let Some(g) = games_above(cwd, &p.temps, &holds) {
        return Ok(g);
    }
    looked.push(format!(
        "{} and each folder above it, for one holding a game's folder (GAME/roms.toml)",
        cwd.display()
    ));
    let here = cwd.join("games");
    if takes_games(&here) {
        return Ok(here);
    }
    looked.push(format!("{}, empty or holding a game", here.display()));
    if p.beside {
        for b in beside_checkout(cwd) {
            if holds(&b) {
                return Ok(b);
            }
            looked.push(format!("{}, beside the checkout", b.display()));
        }
    }
    if let Some(own) = &p.own {
        if own.is_dir() {
            return Ok(own.clone());
        }
        looked.push(format!("{}, gp's own", own.display()));
    }
    Err(looked)
}

/// The `games` folders beside the checkout `cwd` is in: beside its root,
/// and for a worktree beside its main checkout too (a worktree's `.git` is
/// a file naming `MAIN/.git/worktrees/NAME`).
fn beside_checkout(cwd: &Path) -> Vec<PathBuf> {
    let Some(root) = cwd.ancestors().find(|d| d.join(".git").exists()) else {
        return Vec::new();
    };
    let mut roots = vec![root.to_path_buf()];
    if let Ok(t) = fs::read_to_string(root.join(".git"))
        && let Some(dir) = t.trim().strip_prefix("gitdir:")
        && let Some((main, _)) = dir.trim().split_once("/.git/worktrees/")
    {
        roots.push(PathBuf::from(main));
    }
    let mut out: Vec<PathBuf> = Vec::new();
    for r in roots {
        if let Some(b) = r.parent().map(|p| p.join("games"))
            && b != r
            && !out.contains(&b)
        {
            out.push(b);
        }
    }
    out
}

/// Whether the folder `d` can be the games folder by its name alone: it
/// holds a game, from a ROM or made here, or nothing yet. One that holds
/// other things only is some other folder called `games`.
fn takes_games(d: &Path) -> bool {
    let Ok(rd) = fs::read_dir(d) else {
        return false;
    };
    let mut empty = true;
    for e in rd.filter_map(Result::ok) {
        let p = e.path();
        if ["roms.toml", "package.toml"]
            .iter()
            .any(|f| p.join(f).is_file())
            || gp_model::parts::exists(&p)
        {
            return true;
        }
        empty &= e.file_name().to_string_lossy().starts_with('.');
    }
    empty
}

/// Whether a folder in `d` has a roms.toml. It lists `d` and looks into
/// every entry.
pub fn holds_a_game(d: &Path) -> bool {
    fs::read_dir(d).is_ok_and(|rd| {
        rd.filter_map(Result::ok)
            .any(|e| e.path().join("roms.toml").is_file())
    })
}

/// `cwd` or the nearest folder above it that `holds` a game. When `cwd` is
/// in one of `temps` (the machine's temp folder, as named and with its
/// links followed), that folder and the ones above it are not asked. Every
/// program of the machine shares it, it can hold hundreds of thousands of
/// entries, and `holds` looks into each one (GitHub issue 117). Games kept
/// loose in it are no checkout.
pub fn games_above(
    cwd: &Path,
    temps: &[PathBuf],
    holds: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let shared = |d: &Path| temps.iter().any(|t| cwd.starts_with(t) && t.starts_with(d));
    cwd.ancestors()
        .take_while(|d| !shared(d))
        .find(|d| holds(d))
        .map(Path::to_path_buf)
}
