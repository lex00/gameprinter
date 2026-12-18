//! `gp roms`: the ROMs a person owns, in `$GP_ROM_DIR`. `add` copies files
//! there, `scan` lists what's there, `clean` writes a copy without the junk
//! around a dump. Each file is named by the game whose `roms.toml` holds its
//! headerless hash (`sources`). No ROM byte is ever printed or written
//! anywhere but `$GP_ROM_DIR` or the path asked for, never in a repo.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use clap::Subcommand;
use gp_evidence::Paths;
use gp_evidence::registry::Registry;
use gp_evidence::source::{identify_nes, looks_like_nes};
use serde_json::{Value, json};

use crate::{Outcome, romclean};

#[derive(Subcommand)]
pub enum RomsCmd {
    /// Identify every NES image and arcade romset (a MAME zip) in
    /// $GP_ROM_DIR, whatever it's named, by the game whose roms.toml holds
    /// its hash, and report junk around an NES image's game data. Each is
    /// listed by its path in $GP_ROM_DIR, the path `gp game new --rom`
    /// takes; for a ROM no game names it prints the `gp game new` line to
    /// run.
    Scan {
        /// The games checkout whose roms.toml files name the ROMs (default:
        /// $GP_GAMES_DIR, else a `games` folder at or beside the current
        /// folder or one above it).
        #[arg(long)]
        games: Option<PathBuf>,
    },
    /// Copy ROM files you own into $GP_ROM_DIR/nes/, or a romset (a MAME
    /// zip) into $GP_ROM_DIR/arcade/, identifying each one. A ROM no game
    /// names yet is added too, as unknown, with the `gp game new` line that
    /// starts a game for it.
    Add {
        /// The ROM files to add.
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Move the files instead of copying them.
        #[arg(long = "move", conflicts_with = "clean")]
        move_files: bool,
        /// Add a cleaned copy instead, as `gp roms clean` writes it, with its
        /// sidecar. The original is left where it is. Exits 1 if a cleaned
        /// file matches no game's roms.toml.
        #[arg(long)]
        clean: bool,
        /// The games checkout (as for `scan`).
        #[arg(long)]
        games: Option<PathBuf>,
    },
    /// Write a cleaned copy of a NES image: header from the game's roms.toml
    /// (or the file's, by the header rules), no trainer, no trailing bytes.
    /// Never changes the input. Exits 1 when the cleaned data matches no
    /// game's roms.toml.
    Clean {
        /// The NES image to clean. It's only read.
        file: PathBuf,
        /// Where to write the cleaned copy, outside any git work tree. A
        /// sidecar, `<out>.clean.toml`, records what was removed.
        #[arg(short, long)]
        out: PathBuf,
        /// Replace the output and its sidecar if they exist.
        #[arg(long)]
        force: bool,
        /// The games checkout (as for `scan`).
        #[arg(long)]
        games: Option<PathBuf>,
    },
    /// Compare the PRG and CHR data of two NES images. Either side may be a
    /// raw PRG binary, such as a disassembly build.
    Diff(crate::romdiff::DiffArgs),
    /// The arcade romsets the tools know, by MAME's names: each one's
    /// title, its identity (the sha256 a game's roms.toml gives it) and the
    /// files its zip must hold, each with its size and SHA-1, from the
    /// [[source.chip]] rows of the games' roms.toml files. Reads no ROM:
    /// this is what to bring, not what you have. With no games checkout
    /// the tools know no set, and it says so.
    Sets {
        /// Only these sets, by MAME's name. Default: every one.
        names: Vec<String>,
        /// The games checkout, or one game's folder, whose roms.toml files
        /// list the sets (as for `scan`).
        #[arg(long)]
        games: Option<PathBuf>,
    },
}

pub fn run(cmd: &RomsCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
        RomsCmd::Scan { games } => {
            let (reg, from) = sources(games.as_deref())?;
            scan(paths, &reg, &from, games_dir(games.as_deref()).as_deref())
        }
        RomsCmd::Add {
            files,
            move_files,
            clean,
            games,
        } => {
            let (reg, from) = sources(games.as_deref())?;
            let games = games_dir(games.as_deref());
            add(
                files,
                *move_files,
                *clean,
                paths,
                &reg,
                &from,
                games.as_deref(),
            )
        }
        RomsCmd::Clean {
            file,
            out,
            force,
            games,
        } => {
            let (reg, _) = sources(games.as_deref())?;
            romclean::clean(file, out, *force, &reg)
        }
        RomsCmd::Diff(a) => crate::romdiff::run(a),
        RomsCmd::Sets { names, games } => {
            know_sets(games.as_deref())?;
            sets(names)
        }
    }
}

/// `gp roms sets`: each set's name, title, identity and files, in the
/// order the roms.toml files list them. A name no game lists is an error
/// naming the ones known; with none known it says where sets come from.
fn sets(names: &[String]) -> Result<Outcome> {
    let all = gp_arcade::romset::known();
    let mut chosen = Vec::new();
    for n in names {
        match gp_arcade::romset::set(n) {
            Some(s) => chosen.push(s),
            None if all.is_empty() => bail!("no arcade set {n}: {}", gp_arcade::romset::NO_SETS),
            None => bail!(
                "no arcade set {n}: the games list {}",
                all.iter().map(|s| s.name).collect::<Vec<_>>().join(", ")
            ),
        }
    }
    if names.is_empty() {
        chosen.extend(all.iter().copied());
    }
    let mut text = Vec::new();
    let mut out = Vec::new();
    if all.is_empty() {
        text.push(gp_arcade::romset::NO_SETS.to_owned());
    }
    for s in chosen {
        let identity = s.identity();
        text.push(format!(
            "{} ({}): {} files, identity {identity}",
            s.name,
            s.title,
            s.chips.len()
        ));
        for c in s.chips {
            text.push(format!("  {}  {} bytes  sha1 {}", c.name, c.size, c.sha1));
        }
        out.push(json!({
            "name": s.name,
            "title": s.title,
            "sha256": identity,
            "files": s.chips.iter().map(|c| json!({"name": c.name, "size": c.size, "sha1": c.sha1})).collect::<Vec<_>>(),
        }));
    }
    let mut j = json!({ "sets": out });
    if all.is_empty() {
        j["note"] = json!(gp_arcade::romset::NO_SETS);
    }
    Ok(Outcome::ok(j, text.join("\n")))
}

/// Adds the arcade sets the games checkout's roms.toml files list
/// ([[source.chip]] rows) to those the board knows: `given` (a checkout
/// or one game's folder), else [`games_dir`]'s. With neither, nothing.
pub fn know_sets(given: Option<&Path>) -> Result<()> {
    if let Some(dir) = games_dir(given) {
        gp_arcade::romset::add_games_dir(&dir)
            .map_err(|e| anyhow::anyhow!("reading the arcade sets: {e}"))?;
    }
    Ok(())
}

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
/// else a `games` folder beside the current checkout (the gameprinter
/// checkout, or the main checkout of a worktree of it) that holds one
/// (#175). A game's folder has any name, so each folder on the way up is
/// listed; from inside the machine's temp folder the way up ends below
/// that folder ([`games_above`]). [`games_looked`] says where it looked
/// when it finds none.
pub fn games_dir(given: Option<&Path>) -> Option<PathBuf> {
    find_games(&Places::here(given), holds_a_game).ok()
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
pub(crate) struct Places {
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
}

impl Places {
    fn here(given: Option<&Path>) -> Places {
        // A unit test reads no record of the machine's own gp serve and
        // looks beside no checkout of it: the search is tested on made-up
        // places (find_games).
        let machine = !cfg!(test);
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
        }
    }
}

/// The games checkout from `p`, in [`games_dir`]'s order, or every place
/// looked, in words.
pub(crate) fn find_games(
    p: &Places,
    holds: impl Fn(&Path) -> bool,
) -> Result<PathBuf, Vec<String>> {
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
    if p.beside {
        for b in beside_checkout(cwd) {
            if holds(&b) {
                return Ok(b);
            }
            looked.push(format!("{}, beside the checkout", b.display()));
        }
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

/// Whether a folder in `d` has a roms.toml. It lists `d` and looks into
/// every entry.
fn holds_a_game(d: &Path) -> bool {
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
fn games_above(cwd: &Path, temps: &[PathBuf], holds: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let shared = |d: &Path| temps.iter().any(|t| cwd.starts_with(t) && t.starts_with(d));
    cwd.ancestors()
        .take_while(|d| !shared(d))
        .find(|d| holds(d))
        .map(Path::to_path_buf)
}

/// Every game's roms.toml in the games checkout, as one registry, and what
/// it was read from in words. With no checkout the registry is empty and
/// every ROM is reported as unknown.
pub fn sources(given: Option<&Path>) -> Result<(Registry, String)> {
    match games_dir(given) {
        Some(dir) => {
            know_sets(Some(&dir))?;
            let reg = Registry::load_games(&dir)
                .with_context(|| format!("reading the roms.toml files in {}", dir.display()))?;
            let from = format!("the roms.toml of each game in {}", dir.display());
            Ok((reg, from))
        }
        None => Ok((
            Registry::default(),
            format!(
                "no games checkout (pass --games or set GP_GAMES_DIR; looked in: {}), so no ROM is named",
                games_looked(given)
            ),
        )),
    }
}

/// The game id `gp roms scan` proposes for a ROM no game names and no list
/// knows, from its file name: lower-case letters and digits, dashes between
/// (`Rooftop (USA).nes` gives `rooftop-usa`).
pub(crate) fn game_id_of(rel: &Path) -> String {
    let stem = rel
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut id = String::new();
    for c in stem.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            id.push(c);
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    id.truncate(64);
    let id = id.trim_end_matches('-').to_owned();
    if id.is_empty() { "my-game".into() } else { id }
}

/// A path as a shell word: bare when it is plain, else in single quotes.
fn shell_word(p: &Path) -> String {
    let s = p.to_string_lossy();
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./+@%:,".contains(c))
    {
        s.into_owned()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// The `gp game new` line that starts a port of a ROM no game names, with
/// the path relative to the ROM folder as `scan` prints it, which `game new
/// --rom` takes as it is. The id is from the file name, or, with `named`,
/// the ROM's known id and title (crate::new_game_name). The genre is the
/// person's choice, so it's GENRE.
pub fn game_new_line(rel: &Path, named: Option<(&str, &str)>) -> String {
    match named {
        None => format!(
            "gp game new {} --rom {} --genre GENRE",
            game_id_of(rel),
            shell_word(rel)
        ),
        Some((id, title)) => format!(
            "gp game new {id} --rom {} --genre GENRE --title {}",
            shell_word(rel),
            shell_word(Path::new(title))
        ),
    }
}

/// What `scan` and `add` give a ROM no game names: the line that starts
/// its port, the note that says so, and what its game is called
/// (crate::new_game_name), the same for everyone with this ROM.
fn unknown(
    games: Option<&Path>,
    rel: &Path,
    sha256: &str,
    system: Option<&str>,
) -> (String, String, Value) {
    let p = crate::new_game_name::propose(games, rel, sha256, system);
    let line = p.line(rel);
    let note = format!(
        "unknown: start its port with {line} (GENRE one of {})",
        crate::game_new::GENRES.join(", ")
    );
    (line, note, p.json())
}

fn known_json(reg: &Registry, sha256: &str) -> Value {
    reg.by_sha256(sha256)
        .map_or(Value::Null, |k| json!({ "id": k.id, "title": k.title }))
}

/// What `scan` and `add` say of a romset: its set, its identity and what
/// else the zip held. Never its bytes.
fn romset_json(set: &gp_arcade::Romset, rel: &Path, reg: &Registry, games: Option<&Path>) -> Value {
    let title = gp_arcade::romset::set(set.name).map_or("", |s| s.title);
    let mut notes: Vec<String> = vec![format!("{} ({title})", set.name)];
    if set.ssio_prom.is_none() {
        notes.push(
            "no SSIO PROM (82s123.12d) in the zip: the sound's volumes come from it, so the board plays silent".into(),
        );
    }
    notes.extend(set.extras.iter().cloned());
    let known = known_json(reg, &set.identity);
    let (mut game_new, mut new_game) = (Value::Null, Value::Null);
    if known.is_null() {
        let (line, note, named) = unknown(games, rel, &set.identity, Some(set.name));
        notes.push(note);
        (game_new, new_game) = (json!(line), named);
    }
    json!({
        "path": rel,
        "romset": {"system": set.name, "title": title, "identity": set.identity, "ssio_prom": set.ssio_prom.is_some(), "extras": set.extras},
        "known": known,
        "notes": notes,
        "game_new": game_new,
        "new_game": new_game,
    })
}

fn scan(paths: &Paths, reg: &Registry, from: &str, games: Option<&Path>) -> Result<Outcome> {
    if !paths.roms.is_dir() {
        return Ok(Outcome::ok(
            json!({ "roms_dir": paths.roms, "exists": false, "roms": [] }),
            format!(
                "No ROM folder at {}. `gp roms add FILE` makes it and copies a ROM you own there; ROMs never go in a repo.",
                paths.roms.display()
            ),
        ));
    }
    let mut files = Vec::new();
    crate::files::walk_unsealed(&paths.roms, &mut files)?;
    files.sort();
    let (mut roms, mut romsets, mut problems, mut skipped) =
        (Vec::new(), Vec::new(), Vec::new(), 0u64);
    for path in &files {
        let rel = path.strip_prefix(&paths.roms).unwrap_or(path).to_path_buf();
        let mut head = [0u8; 4];
        let read = fs::File::open(path)
            .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut head))
            .is_ok();
        if read && gp_arcade::romset::looks_like_zip(&head) {
            let bytes = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
            match gp_arcade::Romset::from_zip(&bytes) {
                Ok(set) => romsets.push(romset_json(&set, &rel, reg, games)),
                Err(e) => problems.push(
                    json!({ "path": rel, "error": e.to_string(), "line": format!("a zip that is no romset gp knows: {e}") }),
                ),
            }
            continue;
        }
        if !(read && looks_like_nes(&head)) {
            skipped += 1;
            continue;
        }
        let bytes = fs::read(path).with_context(|| format!("reading {}", path.display()))?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        match identify_nes(&bytes) {
            Ok(img) => {
                let known = known_json(reg, &img.sha256);
                let (report, mut notes) = romclean::scan_findings(&bytes, &name, reg)?;
                let (mut game_new, mut new_game) = (Value::Null, Value::Null);
                if known.is_null() {
                    let (line, note, named) = unknown(games, &rel, &img.sha256, None);
                    notes.push(note);
                    (game_new, new_game) = (json!(line), named);
                }
                roms.push(json!({ "path": rel, "image": img, "known": known, "report": report, "notes": notes, "game_new": game_new, "new_game": new_game }));
            }
            Err(e) => problems.push(
                json!({ "path": rel, "error": e.to_string(), "line": romclean::problem_line(&e) }),
            ),
        }
    }
    let mut text = format!(
        "{} NES images and {} arcade romsets in {} ({} other files skipped), named from {from}",
        roms.len(),
        romsets.len(),
        paths.roms.display(),
        skipped
    );
    for r in &roms {
        let img = &r["image"];
        let h = &img["header"];
        text.push_str(&format!(
            "\n  {}  mapper {:<3} PRG {:>4}K CHR {:>4}K  {:<22} {}",
            &img["sha256"].as_str().unwrap_or_default()[..16],
            h["mapper"],
            h["prg_rom_bytes"].as_u64().unwrap_or(0) / 1024,
            h["chr_rom_bytes"].as_u64().unwrap_or(0) / 1024,
            r["known"]["id"].as_str().unwrap_or("unknown"),
            r["path"].as_str().unwrap_or_default(),
        ));
        for line in r["notes"].as_array().into_iter().flatten() {
            text.push_str(&format!("\n      {}", line.as_str().unwrap_or_default()));
        }
    }
    for r in &romsets {
        text.push_str(&format!(
            "\n  {}  arcade {:<9} {:<22} {}",
            &r["romset"]["identity"].as_str().unwrap_or_default()[..16],
            r["romset"]["system"].as_str().unwrap_or_default(),
            r["known"]["id"].as_str().unwrap_or("unknown"),
            r["path"].as_str().unwrap_or_default(),
        ));
        for line in r["notes"].as_array().into_iter().flatten() {
            text.push_str(&format!("\n      {}", line.as_str().unwrap_or_default()));
        }
    }
    for p in &problems {
        text.push_str(&format!(
            "\n  problem: {}: {}",
            p["path"].as_str().unwrap_or_default(),
            p["line"].as_str().unwrap_or_default()
        ));
    }
    Ok(Outcome::ok(
        json!({ "roms_dir": paths.roms, "exists": true, "roms": roms, "romsets": romsets, "problems": problems, "skipped": skipped, "named_from": from }),
        text,
    ))
}

fn add(
    files: &[PathBuf],
    move_files: bool,
    clean: bool,
    paths: &Paths,
    reg: &Registry,
    from: &str,
    games: Option<&Path>,
) -> Result<Outcome> {
    let dir = paths.roms.join("nes");
    if let Some(repo) = gp_evidence::paths::enclosing_git_work_tree(&paths.roms) {
        bail!(
            "$GP_ROM_DIR ({}) is inside the git work tree at {}; ROMs never go in a repo",
            paths.roms.display(),
            repo.display()
        );
    }
    let (mut results, mut text) = (Vec::new(), vec![format!("named from {from}")]);
    let mut unknown_cleaned = 0u64;
    for file in files {
        let original = fs::read(file).with_context(|| format!("reading {}", file.display()))?;
        if gp_arcade::romset::looks_like_zip(&original) {
            if clean {
                bail!(
                    "{} is an arcade romset: --clean is for NES images only",
                    file.display()
                );
            }
            let (r, line) = add_romset(file, &original, move_files, paths, reg, games)?;
            text.extend(line);
            results.push(r);
            continue;
        }
        fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        let img = identify_nes(&original).map_err(|e| {
            anyhow::anyhow!(
                "{} is not a usable NES image: {}",
                file.display(),
                romclean::problem_line(&e)
            )
        })?;
        let name = file
            .file_name()
            .with_context(|| format!("{} has no file name", file.display()))?;
        let dest = dir.join(name);
        // With --clean, the cleaned copy goes in, through the same code as
        // `gp roms clean`; the original stays where it is.
        let job = if clean {
            Some(
                romclean::prepare(&original, reg)
                    .map_err(|e| anyhow::anyhow!("{}: {e}", file.display()))?,
            )
        } else {
            None
        };
        let bytes = job.as_ref().map_or(&original[..], |j| &j.cleaned.bytes[..]);
        let mut sidecar = None;
        let action = if dest.exists() {
            if fs::read(&dest)? == bytes {
                "already there"
            } else {
                bail!(
                    "{} already exists with other contents; rename one of them",
                    dest.display()
                );
            }
        } else if let Some(job) = &job {
            if romclean::sidecar_path(&dest).exists() {
                bail!(
                    "{} already exists; move it away first",
                    romclean::sidecar_path(&dest).display()
                );
            }
            sidecar = Some(romclean::write(job, file, &dest, reg)?);
            "cleaned"
        } else {
            let tmp = dir.join(format!(".{}.partial", name.to_string_lossy()));
            fs::write(&tmp, bytes).with_context(|| format!("writing {}", tmp.display()))?;
            if fs::read(&tmp)? != bytes {
                let _ = fs::remove_file(&tmp);
                bail!("the copy of {} didn't read back the same", file.display());
            }
            fs::rename(&tmp, &dest).with_context(|| format!("writing {}", dest.display()))?;
            if move_files { "moved" } else { "copied" }
        };
        if move_files && gp_evidence::paths::real_path(file) != gp_evidence::paths::real_path(&dest)
        {
            fs::remove_file(file).with_context(|| format!("removing {}", file.display()))?;
        }
        let known = reg.by_sha256(&img.sha256);
        if clean && known.is_none() {
            unknown_cleaned += 1;
        }
        text.push(format!(
            "{action:<14} {}  {}  {}",
            &img.sha256[..16],
            known.map_or("unknown", |k| k.id.as_str()),
            dest.display()
        ));
        let (report, mut notes) = romclean::scan_findings(&original, &name.to_string_lossy(), reg)?;
        let rel = dest.strip_prefix(&paths.roms).unwrap_or(&dest);
        let (mut game_new, mut new_game) = (Value::Null, Value::Null);
        if known.is_none() {
            let (line, note, named) = unknown(games, rel, &img.sha256, None);
            notes.push(note);
            (game_new, new_game) = (json!(line), named);
        }
        text.extend(notes.iter().map(|l| format!("      {l}")));
        results.push(json!({
            "file": file,
            "dest": dest,
            "action": action,
            "image": img,
            "known": known_json(reg, &img.sha256),
            "report": report,
            "removed": job.as_ref().map(|j| j.cleaned.removed()),
            "sidecar": sidecar,
            "game_new": game_new,
            "new_game": new_game,
        }));
    }
    if unknown_cleaned > 0 {
        text.push(format!(
            "{unknown_cleaned} cleaned file(s) match no game's roms.toml (exit 1)"
        ));
    }
    Ok(Outcome {
        json: json!({ "added": results, "named_from": from }),
        text: text.join("\n"),
        exit: u8::from(unknown_cleaned > 0),
    })
}

/// Copies (or moves) a file into `dir` under its own name: nothing is
/// written over, and the copy must read back the same. Returns the
/// destination and what was done.
fn put_in(
    dir: &Path,
    file: &Path,
    bytes: &[u8],
    move_files: bool,
) -> Result<(PathBuf, &'static str)> {
    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let name = file
        .file_name()
        .with_context(|| format!("{} has no file name", file.display()))?;
    let dest = dir.join(name);
    let action = if dest.exists() {
        if fs::read(&dest)? != bytes {
            bail!(
                "{} already exists with other contents; rename one of them",
                dest.display()
            );
        }
        "already there"
    } else {
        let tmp = dir.join(format!(".{}.partial", name.to_string_lossy()));
        fs::write(&tmp, bytes).with_context(|| format!("writing {}", tmp.display()))?;
        if fs::read(&tmp)? != bytes {
            let _ = fs::remove_file(&tmp);
            bail!("the copy of {} didn't read back the same", file.display());
        }
        fs::rename(&tmp, &dest).with_context(|| format!("writing {}", dest.display()))?;
        if move_files { "moved" } else { "copied" }
    };
    if move_files && gp_evidence::paths::real_path(file) != gp_evidence::paths::real_path(&dest) {
        fs::remove_file(file).with_context(|| format!("removing {}", file.display()))?;
    }
    Ok((dest, action))
}

/// `add` for an arcade romset: checked against the sets gp-arcade knows,
/// then copied whole into $GP_ROM_DIR/arcade/.
fn add_romset(
    file: &Path,
    bytes: &[u8],
    move_files: bool,
    paths: &Paths,
    reg: &Registry,
    games: Option<&Path>,
) -> Result<(Value, Vec<String>)> {
    let set = gp_arcade::Romset::from_zip(bytes)
        .map_err(|e| anyhow::anyhow!("{} is not a romset gp knows: {e}", file.display()))?;
    let (dest, action) = put_in(&paths.roms.join("arcade"), file, bytes, move_files)?;
    let known = reg.by_sha256(&set.identity);
    let rel = dest
        .strip_prefix(&paths.roms)
        .unwrap_or(&dest)
        .to_path_buf();
    let mut r = romset_json(&set, &rel, reg, games);
    let mut lines = vec![format!(
        "{action:<14} {}  {}  {}",
        &set.identity[..16],
        known.map_or("unknown", |k| k.id.as_str()),
        dest.display()
    )];
    lines.extend(
        r["notes"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|l| format!("      {}", l.as_str().unwrap_or_default())),
    );
    r["file"] = json!(file);
    r["dest"] = json!(dest);
    r["action"] = json!(action);
    Ok((r, lines))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_paths as paths;

    /// A made-up NROM image: a header and filler, never a real game's bytes.
    fn image(fill: u8) -> Vec<u8> {
        let mut rom = b"NES\x1a\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00".to_vec();
        rom.extend(vec![fill; 16384 + 8192]);
        rom
    }

    fn games_with(dir: &Path, id: &str, rom: &[u8]) {
        let sha = identify_nes(rom).unwrap().sha256;
        fs::create_dir_all(dir.join(id)).unwrap();
        fs::write(
            dir.join(id).join("roms.toml"),
            format!("[[source]]\nid = \"{id}\"\ntitle = \"A Test\"\nplatform = \"nes\"\nregion = \"ntsc\"\nsha256 = \"{sha}\"\nmapper = 0\nstatus = \"unverified\"\nevidence = \"made in a test\"\n"),
        )
        .unwrap();
    }

    /// GitHub issue 117: a test's home is in the machine's temp folder,
    /// which held 195,000 entries, and every gp call there listed it.
    #[test]
    fn the_way_up_to_a_games_checkout_never_lists_the_temp_folder() {
        let d = tempfile::tempdir().unwrap();
        // A made-up temp folder, crowded, with a game loose in it.
        let shared = d.path().join("shared");
        for n in 0..40 {
            fs::create_dir_all(shared.join(format!("other-{n}"))).unwrap();
        }
        games_with(&shared, "loose", &image(1));
        let run = shared.join("run");
        let work = run.join("person/work");
        let games = run.join("games");
        let levels = games.join("hop/levels");
        let tools = run.join("tools");
        for f in [&work, &levels, &tools] {
            fs::create_dir_all(f).unwrap();
        }
        games_with(&games, "hop", &image(2));

        let asked = std::cell::RefCell::new(Vec::new());
        let holds = |f: &Path| {
            asked.borrow_mut().push(f.to_path_buf());
            holds_a_game(f)
        };
        let temps = [shared.clone()];

        // A home with no checkout: every folder below the temp folder is
        // asked, the temp folder and those above it are not.
        assert_eq!(games_above(&work, &temps, holds), None);
        assert_eq!(
            *asked.borrow(),
            [work.clone(), run.join("person"), run.clone()]
        );
        // From the checkout, a game's folder or below it, the checkout.
        for from in [&games, &games.join("hop"), &levels] {
            assert_eq!(
                games_above(from, &temps, holds).as_ref(),
                Some(&games),
                "{}",
                from.display()
            );
        }
        // A folder beside the checkout finds none, as before.
        assert_eq!(games_above(&tools, &temps, holds), None);
        // The temp folder itself is not asked from inside it or from it.
        assert_eq!(games_above(&shared, &temps, holds), None);
        assert!(
            asked.borrow().iter().all(|f| f.starts_with(&run)),
            "{:?}",
            asked.borrow()
        );

        // A working folder that is in no temp folder is asked all the way
        // up, as before: the nearest folder that holds a game.
        asked.borrow_mut().clear();
        assert_eq!(games_above(&work, &[], holds), Some(shared.clone()));
        assert_eq!(asked.borrow().last(), Some(&shared));
        let elsewhere = [d.path().join("another-temp")];
        assert_eq!(games_above(&work, &elsewhere, holds), Some(shared));
    }

    /// #175: from the gameprinter checkout, or a worktree of it, the games
    /// checkout beside it is found; the running gp serve's record comes
    /// before the way up; and with none found the error names every place
    /// looked.
    #[test]
    fn the_games_checkout_is_found_beside_the_checkout_and_by_serve_s_record() {
        let d = tempfile::tempdir().unwrap();
        let top = d.path();
        let tools = top.join("tools");
        let games = top.join("games");
        fs::create_dir_all(tools.join(".git/worktrees/w1")).unwrap();
        fs::create_dir_all(tools.join("crates/x")).unwrap();
        games_with(&games, "hop", &image(3));
        let wt = tools.join(".claude/worktrees/w1");
        fs::create_dir_all(wt.join("crates")).unwrap();
        fs::write(
            wt.join(".git"),
            format!("gitdir: {}\n", tools.join(".git/worktrees/w1").display()),
        )
        .unwrap();
        let at = |cwd: &Path| Places {
            cwd: Some(cwd.to_path_buf()),
            // The way up stops at the test's own folder.
            temps: vec![top.to_path_buf()],
            beside: true,
            ..Places::default()
        };
        // From the checkout and from a worktree of it.
        assert_eq!(
            find_games(&at(&tools.join("crates/x")), holds_a_game),
            Ok(games.clone())
        );
        assert_eq!(
            find_games(&at(&wt.join("crates")), holds_a_game),
            Ok(games.clone())
        );
        // The record of the running gp serve comes first.
        let served = top.join("elsewhere");
        let p = Places {
            record: Some(served.clone()),
            ..at(&tools)
        };
        assert_eq!(find_games(&p, holds_a_game), Ok(served));
        // None found: every place looked is named.
        fs::remove_dir_all(&games).unwrap();
        let p = Places {
            record_file: Some(top.join("home/work/serve/serve.json")),
            ..at(&tools.join("crates/x"))
        };
        let looked = find_games(&p, holds_a_game).unwrap_err().join("; ");
        assert!(looked.contains("GP_GAMES_DIR"), "{looked}");
        assert!(looked.contains("serve.json"), "{looked}");
        assert!(
            looked.contains(&tools.join("crates/x").display().to_string()),
            "{looked}"
        );
        assert!(looked.contains(&games.display().to_string()), "{looked}");
    }

    #[test]
    fn add_copies_a_rom_in_and_names_it_by_the_games_roms_toml() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (image(1), image(2));
        let games = d.path().join("games");
        games_with(&games, "a-test", &a);
        fs::write(d.path().join("a.nes"), &a).unwrap();
        fs::write(d.path().join("b.nes"), &b).unwrap();
        let p = paths(d.path());
        let (reg, from) = sources(Some(&games)).unwrap();
        let out = add(
            &[d.path().join("a.nes"), d.path().join("b.nes")],
            false,
            false,
            &p,
            &reg,
            &from,
            Some(&games),
        )
        .unwrap();
        assert_eq!(out.exit, 0);
        assert_eq!(fs::read(p.roms.join("nes/a.nes")).unwrap(), a);
        assert_eq!(out.json["added"][0]["known"]["id"], "a-test");
        assert!(out.json["added"][1]["known"].is_null());
        let line = "gp game new b --rom nes/b.nes --genre GENRE";
        assert!(
            out.text
                .contains(&format!("unknown: start its port with {line}")),
            "{}",
            out.text
        );
        assert_eq!(out.json["added"][1]["game_new"], line);
        assert!(out.json["added"][0]["game_new"].is_null());
        // Again: already there, and the originals are untouched.
        let again = add(
            &[d.path().join("a.nes")],
            false,
            false,
            &p,
            &reg,
            &from,
            None,
        )
        .unwrap();
        assert_eq!(again.json["added"][0]["action"], "already there");
        assert!(d.path().join("a.nes").is_file());
        // Scan finds both, one named, and gives the unknown one the line
        // to run, whose --rom path `gp game new` takes as it is, and what
        // its game is called: by its file's name, in the namespace game new
        // gives a checkout's first game.
        let s = scan(&p, &reg, &from, Some(&games)).unwrap();
        assert_eq!(s.json["roms"].as_array().unwrap().len(), 2);
        assert!(s.text.contains("a-test"));
        assert!(s.text.contains(line), "{}", s.text);
        assert_eq!(s.json["roms"][1]["path"], "nes/b.nes");
        assert_eq!(s.json["roms"][1]["game_new"], line);
        assert!(s.json["roms"][0]["new_game"].is_null());
        assert_eq!(s.json["roms"][1]["new_game"]["id"], "b");
        assert_eq!(s.json["roms"][1]["new_game"]["namespace"], "local");
        assert_eq!(
            crate::game_new::rom_file(Path::new("nes/b.nes"), &p.roms).unwrap(),
            p.roms.join("nes/b.nes")
        );
        // With the games checkout's known list naming it, by that name, on
        // every scan alike.
        fs::create_dir_all(games.join("known")).unwrap();
        let sha = identify_nes(&b).unwrap().sha256;
        fs::write(
            games.join(crate::game_new::KNOWN_FILE),
            format!("[[source]]\nid = \"hilltop-usa\"\ntitle = \"Hill Top\"\nplatform = \"nes\"\nregion = \"ntsc\"\nsha256 = \"{sha}\"\nstatus = \"unverified\"\n"),
        )
        .unwrap();
        let s = scan(&p, &reg, &from, Some(&games)).unwrap();
        let ng = &s.json["roms"][1]["new_game"];
        assert_eq!(
            (ng["id"].as_str(), ng["title"].as_str()),
            (Some("hilltop-usa"), Some("Hill Top"))
        );
        let again = scan(&p, &reg, &from, Some(&games)).unwrap();
        assert_eq!(ng, &again.json["roms"][1]["new_game"]);
        let line = "gp game new hilltop-usa --rom nes/b.nes --genre GENRE --title 'Hill Top'";
        assert_eq!(s.json["roms"][1]["game_new"], line);
        assert!(s.text.contains(line), "{}", s.text);
    }

    /// The id proposed from a file name, and a path with a space or a
    /// quote in it, quoted so the line runs as printed; a known name gives
    /// its id and its title.
    #[test]
    fn the_game_new_line_proposes_an_id_and_quotes_the_path() {
        assert_eq!(
            game_new_line(Path::new("nes/Rooftop (USA) [!].nes"), None),
            "gp game new rooftop-usa --rom 'nes/Rooftop (USA) [!].nes' --genre GENRE"
        );
        assert_eq!(
            game_new_line(Path::new("nes/it's.nes"), None),
            r"gp game new it-s --rom 'nes/it'\''s.nes' --genre GENRE"
        );
        assert_eq!(
            game_new_line(Path::new("arcade/hilltop.zip"), None),
            "gp game new hilltop --rom arcade/hilltop.zip --genre GENRE"
        );
        assert_eq!(
            game_new_line(Path::new("nes/x.nes"), Some(("hilltop-usa", "Hill Top"))),
            "gp game new hilltop-usa --rom nes/x.nes --genre GENRE --title 'Hill Top'"
        );
        assert_eq!(game_id_of(Path::new("nes/___.nes")), "my-game");
    }

    #[test]
    fn add_refuses_a_name_that_holds_another_rom_and_move_removes_the_original() {
        let d = tempfile::tempdir().unwrap();
        let p = paths(d.path());
        let (reg, from) = (Registry::default(), String::new());
        fs::write(d.path().join("a.nes"), image(1)).unwrap();
        let a = [d.path().join("a.nes")];
        add(&a, true, false, &p, &reg, &from, None).unwrap();
        assert!(!d.path().join("a.nes").exists());
        fs::write(d.path().join("a.nes"), image(2)).unwrap();
        assert!(add(&a, false, false, &p, &reg, &from, None).is_err());
    }

    #[test]
    fn a_rom_folder_inside_a_repo_is_refused() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join(".git")).unwrap();
        let p = paths(d.path());
        fs::write(d.path().join("a.nes"), image(1)).unwrap();
        let err = add(
            &[d.path().join("a.nes")],
            false,
            false,
            &p,
            &Registry::default(),
            "",
            None,
        )
        .err()
        .unwrap();
        assert!(err.to_string().contains("never go in a repo"), "{err}");
    }

    /// A zip that is no set gp-arcade knows (an empty one, made here) is a
    /// problem for scan and refused by add; NES files beside it still read.
    #[test]
    fn a_zip_that_is_no_known_romset_is_a_problem_and_is_not_added() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let p = paths(&home);
        fs::create_dir_all(p.roms.join("arcade")).unwrap();
        let mut empty_zip = b"PK\x05\x06".to_vec();
        empty_zip.resize(22, 0);
        fs::write(p.roms.join("arcade/nothing.zip"), &empty_zip).unwrap();
        fs::create_dir_all(p.roms.join("nes")).unwrap();
        fs::write(p.roms.join("nes/a.nes"), image(1)).unwrap();
        let out = scan(&p, &Registry::default(), "nowhere", None).unwrap();
        assert_eq!(out.json["roms"].as_array().unwrap().len(), 1);
        assert_eq!(out.json["romsets"].as_array().unwrap().len(), 0);
        let problem = out.json["problems"][0]["line"].as_str().unwrap();
        // Refused either way: as no known set, or, with no games checkout
        // at all, as no set known.
        assert!(
            problem.contains("no set gp-arcade knows")
                || problem.contains("no arcade romset is known"),
            "{problem}"
        );
        let src = d.path().join("other.zip");
        fs::write(&src, &empty_zip).unwrap();
        let reg = Registry::default();
        let e = add(&[src], false, false, &p, &reg, "nowhere", None)
            .err()
            .unwrap();
        assert!(e.to_string().contains("not a romset gp knows"), "{e}");
    }

    #[test]
    fn scan_with_no_rom_folder_says_how_to_make_one() {
        let d = tempfile::tempdir().unwrap();
        let s = scan(&paths(d.path()), &Registry::default(), "", None).unwrap();
        assert_eq!(s.json["exists"], false);
        assert!(s.text.contains("gp roms add"));
    }

    /// `gp roms sets` names each set's files from a game's roms.toml, with
    /// an identity that is the set's, and refuses a name no game lists,
    /// naming the ones it does.
    #[test]
    fn sets_lists_each_sets_files_and_identity() {
        let d = tempfile::tempdir().unwrap();
        let g = d.path().join("made-up");
        fs::create_dir_all(&g).unwrap();
        let (toml, _) = gp_arcade::testrom::made_up_set("madeuproms");
        fs::write(g.join("roms.toml"), toml).unwrap();
        know_sets(Some(d.path())).unwrap();
        let o = sets(&["madeuproms".to_owned()]).unwrap();
        let s = &o.json["sets"][0];
        let info = gp_arcade::romset::set("madeuproms").unwrap();
        assert_eq!(s["name"], "madeuproms");
        assert_eq!(s["sha256"], info.identity());
        assert_eq!(s["files"].as_array().unwrap().len(), 3);
        assert_eq!(s["files"][0]["name"], info.chips[0].name);
        assert!(
            o.text.starts_with("madeuproms (Made Up (madeuproms))"),
            "{}",
            o.text
        );
        assert!(
            !sets(&[]).unwrap().json["sets"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        let e = sets(&["nosuchset".to_owned()]).err().unwrap().to_string();
        assert!(
            e.contains("no arcade set nosuchset") && e.contains("madeuproms"),
            "{e}"
        );
    }
}
