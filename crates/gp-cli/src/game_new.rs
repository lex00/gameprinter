//! `gp game new GAME --rom ROM --genre G`: a new game's package folder in a
//! games checkout, everything it needs before its first clip. Brought over
//! from game-printer's command of the same name, which wrote into the tool
//! repo's templates/ and sources/; a game is a package in the games repo
//! now, so this writes the package's own files instead.
//!
//! | Written | What |
//! |---|---|
//! | `package.toml` | The package: its name, version 0.1.0, the ROM entry with its pins |
//! | `roms.toml` | The ROM's `[[source]]`: its hashes and header facts, unverified |
//! | `template.toml` | The template manifest, pinned to the ROM, the asset map and the lift |
//! | `assets/SOURCE.toml` | An asset map of what the iNES header says: the CHR ROM as tiles, when there is one. For an arcade game, the board's: every tile and sprite by region and index (gp_assets::arcade) |
//! | `model.toml` | The genre's header, the pad, a player and an empty level, each a placeholder its evidence says is one |
//! | `mapping.toml`, `observe.toml`, `probes.toml`, `profiles.toml`, `fidelity.toml` | Empty or default, each saying what goes in it |
//! | `corpus.toml` | The corpus plan with no clips |
//! | `scoreboard.toml`, `triage.toml` | The scoreboard and the triage plan, with no lines and no items until the first clips |
//! | `$GP_HOME/mechanics/GAME/` | The quest log seeded from the genre's checklist (mechanic/checklists.toml), each row saying what would measure it, and a mechanic session for each row |
//!
//! Nothing is written over: a folder that exists is refused, and the quest
//! log only gains the rows it lacks. No ROM byte is written; the lift's
//! digest is a hash of what the ROM gives, made here. `--source` names the
//! ROM's source ID (default: the game's id), and the genres are game-
//! printer's: platformer, topdown, gridhop, events, and other.
//!
//! On an NES ROM the state mapping gets the draw sites `gp interp draws
//! --find` finds on an idle run from power-on, with `score_draws`, for
//! review (`--no-draws` leaves the search out), as game-printer's did. It
//! writes the level kit's stub rules and the kit (docs/level-kit.md). Left
//! for later steps (~/.gameprinter/notes/bring-PLAN.md): the theme kit;
//! `--branch` and the loop.toml it wrote went with `gp loop`.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, bail};
use gp_evidence::Paths;
use gp_evidence::source::NesImage;
use gp_model::model::Device;
use serde_json::json;

use crate::Outcome;
use crate::template::sha256_hex;

/// What `gp game new` was asked.
pub struct New<'a> {
    pub game: &'a str,
    pub rom: &'a Path,
    pub genre: &'a str,
    pub title: Option<&'a str>,
    /// The package's namespace (`NS/GAME`).
    pub namespace: Option<&'a str>,
    /// The games checkout.
    pub games: Option<&'a Path>,
    /// The source ID the ROM is registered under (default: the game's id).
    pub source: Option<&'a str>,
    /// Today, for the evidence lines.
    pub date: &'a str,
    /// Search an idle run for draw sites (an NES ROM's).
    pub draws: bool,
    /// The person named the game's id: take it even where it isn't the
    /// one `gp roms scan` gives the ROM (crate::new_game_name).
    pub own_id: bool,
}

/// How many frames of no input the draw search runs from power-on: a
/// minute, long enough for most attract demos to start.
const IDLE_FRAMES: usize = 3600;

/// The draw sites an idle run of an NES image finds, as `[[draws]]`
/// entries, and a line saying what was found.
fn idle_draws(bytes: &[u8]) -> (Option<String>, usize, String) {
    let idle = vec![gp_evidence::input_log::InputFrame::default(); IDLE_FRAMES];
    let found = if gp_arcade::romset::looks_like_zip(bytes) {
        gp_arcade::Romset::from_zip(bytes)
            .map_err(anyhow::Error::from)
            .and_then(|set| crate::draws_find_z80::find(&set, &idle, 0))
    } else {
        crate::draws_find::find(bytes, &idle, 0)
    };
    let draws = match found {
        Ok(f) if f.proposed().next().is_some() => Some(crate::draws_find::proposal(&f, &[])),
        Ok(_) => None,
        Err(e) => return (None, 0, format!("the idle run failed: {e}")),
    };
    let n = draws
        .as_deref()
        .map_or(0, |d| d.matches("[[draws]]").count());
    let line = if n > 0 {
        format!(
            "{n} draw sites found on {IDLE_FRAMES} idle frames, in mapping.toml with score_draws for review"
        )
    } else {
        format!(
            "none found on {IDLE_FRAMES} idle frames: run `gp interp draws --find ROM --input LOG` on the first clips"
        )
    };
    (draws, n, line)
}

/// The genres a skeleton can start from.
pub const GENRES: &[&str] = &["platformer", "topdown", "gridhop", "events", "other"];

/// What a genre gives the model's header.
struct Shape {
    view: &'static str,
    extension: Option<&'static gp_model::platformer::Extension>,
}

fn shape(genre: &str) -> Shape {
    let ext = |n: &str| gp_model::validate::EXTENSIONS.iter().find(|e| e.name == n);
    match genre {
        "platformer" => Shape {
            view: "side",
            extension: ext("platformer"),
        },
        "topdown" => Shape {
            view: "top-down",
            extension: ext("topdown"),
        },
        // A hop on a grid of cells, seen at an angle: no extension yet, and the
        // model's view has no `isometric`, so top-down.
        "gridhop" => Shape {
            view: "top-down",
            extension: None,
        },
        _ => Shape {
            view: "side",
            extension: None,
        },
    }
}

fn name_ok(game: &str) -> bool {
    !game.is_empty()
        && game.len() <= 64
        && game
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !game.starts_with('-')
        && !game.ends_with('-')
}

/// The model's name: the game's id with `_` for `-`.
fn model_name(game: &str) -> String {
    game.replace('-', "_")
}

/// A TOML string, quoted.
fn q(s: &str) -> String {
    toml::Value::String(s.to_owned()).to_string()
}

/// The namespace a person's first game takes, in a games checkout with no
/// game yet: the one `gp game share` publishes to on this computer.
pub const FIRST_NAMESPACE: &str = "local";

/// The namespace a new game takes when `--namespace` names none: the one
/// the other games in the checkout share, or [`FIRST_NAMESPACE`] when there
/// is no game yet. Games under more than one namespace are refused, naming
/// them.
pub(crate) fn default_namespace(games: &Path) -> Result<String> {
    let seen = namespaces(games);
    match seen.len() {
        0 => Ok(FIRST_NAMESPACE.to_owned()),
        1 => Ok(seen.into_iter().next().unwrap_or_default()),
        _ => bail!(
            "the games in {} are under more than one namespace ({}): pass --namespace with the one this game takes",
            games.display(),
            seen.into_iter().collect::<Vec<_>>().join(", ")
        ),
    }
}

/// The namespaces of the game packages in the checkout.
fn namespaces(games: &Path) -> std::collections::BTreeSet<String> {
    let mut seen = std::collections::BTreeSet::new();
    let Ok(entries) = fs::read_dir(games) else {
        return seen;
    };
    for e in entries.filter_map(Result::ok) {
        let Ok(text) = fs::read_to_string(e.path().join("package.toml")) else {
            continue;
        };
        let Ok(t) = text.parse::<toml::Table>() else {
            continue;
        };
        if t.get("package")
            .and_then(|p| p.get("kind"))
            .and_then(toml::Value::as_str)
            != Some("game")
        {
            continue;
        }
        if let Some((ns, _)) = t
            .get("package")
            .and_then(|p| p.get("name"))
            .and_then(toml::Value::as_str)
            .and_then(|n| n.split_once('/'))
        {
            seen.insert(ns.to_owned());
        }
    }
    seen
}

/// The ROM file `--rom` names: the path as given when it is a file there,
/// else, for a relative path, the same path in the ROM folder, which is how
/// `gp roms scan` prints it (`nes/rooftop.nes`). Neither: an error naming
/// both places and `gp roms scan`.
pub fn rom_file(given: &Path, roms: &Path) -> Result<PathBuf> {
    if given.is_file() {
        return Ok(given.to_path_buf());
    }
    let in_roms = roms.join(given);
    if given.is_relative() && in_roms.is_file() {
        return Ok(in_roms);
    }
    if given.is_relative() {
        bail!(
            "no ROM at {} nor at {} in $GP_ROM_DIR: `gp roms scan` lists the ROMs there by the path --rom takes",
            given.display(),
            in_roms.display()
        );
    }
    bail!(
        "no ROM at {}: `gp roms scan` lists the ROMs in $GP_ROM_DIR ({}) by the path --rom takes",
        given.display(),
        roms.display()
    );
}

pub fn run(a: &New<'_>, paths: &Paths) -> Result<Outcome> {
    let game = a.game;
    if !name_ok(game) {
        bail!("a game's id is lower-case letters, digits and dashes: {game}");
    }
    crate::trouble::refuse_tools_name(game)?;
    if !GENRES.contains(&a.genre) {
        bail!("no genre {}: one of {}", a.genre, GENRES.join(", "));
    }
    let games: PathBuf = crate::roms_cmd::games_made(a.games, &paths.home)
        .context("making gp's own games folder")?;
    let dir = games.join(game);
    if dir.exists() {
        bail!(
            "{} exists already: gp game new writes over nothing",
            dir.display()
        );
    }
    let namespace = match a.namespace {
        Some(n) => n.to_owned(),
        None => default_namespace(&games)?,
    };

    // The ROM, by its hash, in $GP_ROM_DIR, and named by no game yet.
    let rom_path = rom_file(a.rom, &paths.roms)?;
    let bytes = fs::read(&rom_path).with_context(|| format!("reading {}", rom_path.display()))?;
    // An arcade set: whether a board of gp's runs it, said at once.
    let board_line = if gp_arcade::romset::looks_like_zip(&bytes) {
        Some(board_line(&bytes, gp_arcade::mamelist::from_env()).map_err(anyhow::Error::msg)?)
    } else {
        None
    };
    let rom = crate::roms::Rom::of_bytes(bytes)
        .map_err(|e| anyhow::anyhow!("{}: {e:#}", rom_path.display()))?;
    let sha = rom.sha256.clone();
    let found = crate::roms::find(std::slice::from_ref(&sha), &[], &paths.roms)?;
    if !found.contains_key(&sha) {
        bail!(
            "{} isn't in $GP_ROM_DIR ({}): add it with `gp roms add {}` first",
            rom_path.display(),
            paths.roms.display(),
            rom_path.display()
        );
    }
    let (reg, _) = crate::roms_cmd::sources(Some(&games))?;
    if let Some(k) = reg.by_sha256(&sha) {
        bail!(
            "the game whose roms.toml names {} has this ROM already: work in that package",
            k.id
        );
    }
    let source = a.source.unwrap_or(game);
    if !name_ok(source) {
        bail!("a source ID is lower-case letters, digits and dashes: {source}");
    }
    if reg.by_id(source).is_some() {
        bail!(
            "a roms.toml in {} has a source named {source} already: give --source",
            games.display()
        );
    }
    // What `gp roms scan` calls this ROM's game: its id is the game's, so
    // two people porting one ROM get one folder, unless the person named
    // another (row game-new-keeps-the-roms-id). Its title is the game's
    // when none is given, else the id.
    let rel = rom_path.strip_prefix(&paths.roms).unwrap_or(&rom_path);
    let proposal =
        crate::new_game_name::propose(Some(games.as_path()), rel, &sha, rom.system.as_deref());
    if !a.own_id && proposal.id != game {
        bail!(
            "gp roms scan names this ROM's game {} ({}): start it with `{}`, or pass --own-id to name it {game} yourself",
            proposal.id,
            proposal.from,
            proposal.line(rel)
        );
    }
    let title = a.title.map_or_else(
        || proposal.title.clone().unwrap_or_else(|| game.to_owned()),
        str::to_owned,
    );
    let shape = shape(a.genre);
    let name = model_name(game);
    let (files, about) = match rom.platform {
        crate::roms::Platform::Nes => {
            let image = gp_evidence::source::identify_nes(&rom.bytes)
                .map_err(|e| anyhow::anyhow!("{}: {e}", rom_path.display()))?;
            nes_files(a, &namespace, &title, &shape, &name, &image, &rom.bytes)?
        }
        crate::roms::Platform::Arcade => arcade_files(a, &namespace, &title, &shape, &name, &rom)?,
    };
    write_package(&games, &dir, game, &files)?;
    // Any session opened in the game's folder has gp's server, as in one
    // made with no ROM (GitHub issue 389).
    gp_mcp::server::write_project(&dir).map_err(anyhow::Error::msg)?;
    // The level kit (docs/level-kit.md): a rules file whose parts are all
    // open, and the kit from what the model knows.
    let ldir = dir.join(crate::level_kit::DIR);
    fs::create_dir_all(&ldir)?;
    fs::write(
        ldir.join(crate::level_kit::RULES_FILE),
        crate::level_kit::stub_rules(game),
    )?;
    let (m, _) = crate::theme::read_model(&dir)?;
    crate::level_kit::write(&dir, &m, &ldir)?;
    let (qdir, rows, added) = crate::mechanic::seed_quest_log(paths, game, a.genre, &sha)?;
    let mut text = vec![
        format!(
            "{namespace}/{game}: a skeleton for the genre {} in {}",
            a.genre,
            dir.display()
        ),
        format!(
            "  model    {} ({}), view {}: {}, a player and an empty level, each a placeholder",
            name,
            shape.extension.map_or_else(
                || "core only".to_owned(),
                |e| format!("{} {}", e.name, e.version)
            ),
            shape.view,
            about.input
        ),
        format!(
            "  rom      {source} ({}), {}, in roms.toml{}",
            &sha[..16],
            known_entry(&known_text(a.games), &sha)
                .and_then(|b| b.lines().find_map(|l| l.strip_prefix("status = ")))
                .map_or("unverified", |v| v.trim_matches('"')),
            if known_entry(&known_text(a.games), &sha).is_some() {
                " (its entry from the games checkout's known/sources.toml)"
            } else {
                ""
            }
        ),
        format!("  assets   {}", about.assets),
    ];
    text.extend(board_line.map(|l| format!("  board    {l}")));
    text.extend([
        format!("  draws    {}", about.draws_line),
        "  corpus   no clips yet".into(),
        format!(
            "  quest    {} rows from the {} checklist ({added} new), a session for each, in {}",
            rows.len(),
            a.genre,
            qdir.display()
        ),
        String::new(),
        "Wrote:".into(),
    ]);
    text.extend(files.iter().map(|(f, _)| format!("  {game}/{f}")));
    text.push(format!("  {game}/{}", gp_mcp::server::PROJECT_FILE));
    text.push(format!("  {game}/{}/", crate::level_kit::DIR));
    text.extend([
        String::new(),
        format!(
            "Next: gp model check {game}; gp template check {game} --rom ROM; gp package scan {game}. Then find the player's bytes and map them in mapping.toml before the first clip. Then record the quest log's rows with gp mechanic start {game}."
        ),
    ]);
    Ok(Outcome::ok(
        json!({
            "game": game, "package": format!("{namespace}/{game}"), "genre": a.genre,
            "platform": rom.platform.name(), "system": rom.system,
            "rom": sha, "dir": dir, "wrote": files.iter().map(|(f, _)| f).collect::<Vec<_>>(),
            "lifted_sha256": about.lifted, "draws": about.draws,
            "quest_log": rows.iter().map(|r| r.row.clone()).collect::<Vec<_>>(),
        }),
        text.join("\n"),
    ))
}

/// Whether a board of gp's runs an arcade romset zip, in one line: Ok
/// names the board, Err says the set's board isn't one gp emulates, or
/// that the set is known to neither the games checkout nor MAME's list.
/// With MAME's list (`$GP_MAME_LIST`, [`gp_arcade::mamelist`]) the set is
/// found there by its chips, and a set a board runs is added to the sets
/// the tools know, its chip list MAME's own, so no list is written by hand.
pub(crate) fn board_line(
    zip: &[u8],
    mame: Option<std::result::Result<Vec<gp_arcade::mamelist::MameSet>, String>>,
) -> std::result::Result<String, String> {
    let gp_emulates = || {
        gp_arcade::board::boards()
            .iter()
            .map(|b| b.name)
            .collect::<Vec<_>>()
            .join(", ")
    };
    if let Some(list) = mame {
        let list = list?;
        let have = gp_arcade::mamelist::zip_sha1s(zip)?;
        if let Some(set) = gp_arcade::mamelist::find(&list, &have) {
            return match set.board() {
                Ok(b) => {
                    gp_arcade::mamelist::add_supported(std::slice::from_ref(set));
                    Ok(format!(
                        "{} ({}) runs on {}: supported",
                        set.name, set.description, b.name
                    ))
                }
                Err(why) => Err(format!(
                    "{} ({}) isn't supported: {why}; gp emulates {}",
                    set.name,
                    set.description,
                    gp_emulates()
                )),
            };
        }
    }
    match gp_arcade::Romset::from_zip(zip) {
        Ok(set) => {
            let b = gp_arcade::board::spec_of_set(&set);
            Ok(format!("{} runs on {}: supported", set.name, b.name))
        }
        Err(e) => Err(format!(
            "this romset's board isn't known: {e}; point $GP_MAME_LIST at a `mame -listxml` output to say which board it needs"
        )),
    }
}

/// What `run` says of the files a platform's skeleton has.
struct About {
    input: &'static str,
    assets: String,
    lifted: Option<String>,
    /// The draw sites the idle run found, and what to say of them.
    draws: usize,
    draws_line: String,
}

/// An NES game's files: the package with its pins, the asset map of what
/// the iNES header says, and the rest.
fn nes_files(
    a: &New<'_>,
    namespace: &str,
    title: &str,
    shape: &Shape,
    name: &str,
    image: &NesImage,
    bytes: &[u8],
) -> Result<(Vec<(String, String)>, About)> {
    let game = a.game;
    let source = a.source.unwrap_or(game);
    let sha = image.sha256.clone();
    let title = title.to_owned();
    let namespace = namespace.to_owned();
    // The asset map and what it lifts, for the pins.
    let map_rel = format!("assets/{source}.toml");
    let map_text = asset_map(source, &title, image);
    let map = gp_assets::AssetMap::parse(&map_text).context("the skeleton's asset map")?;
    let (lifted, _) =
        gp_assets::lift(bytes, &map, &map_text).context("lifting with the skeleton's asset map")?;
    let lifted: BTreeMap<String, Vec<u8>> = lifted.into_iter().map(|f| (f.name, f.bytes)).collect();
    let lifted_sha = crate::template::lifted_digest(&lifted);
    let map_sha = sha256_hex(map_text.as_bytes());
    let recipes = crate::plan::recipe_set_hash(&BTreeMap::new());
    let (draws, n_draws, draws_line) = if a.draws {
        idle_draws(bytes)
    } else {
        (None, 0, "not searched (--no-draws)".to_owned())
    };
    let known = known_text(a.games);

    let mut files: Vec<(String, String)> = vec![
        (
            "package.toml".into(),
            package_toml(
                &namespace,
                (game, source),
                &title,
                image,
                &map_rel,
                &map_sha,
                &lifted_sha,
                &recipes,
            ),
        ),
        (
            "roms.toml".into(),
            roms_toml(&known, source, &title, image, a.date)?,
        ),
        (
            "template.toml".into(),
            template_toml(
                (game, source),
                &title,
                &sha,
                &map_rel,
                &map_sha,
                &lifted_sha,
            ),
        ),
        (map_rel.clone(), map_text.clone()),
        (
            "model.toml".into(),
            model_toml(name, &title, source, a.genre, shape, Device::NesPad),
        ),
        (
            "mapping.toml".into(),
            mapping_toml(name, source, Device::NesPad, Some(draws.as_deref())),
        ),
        ("fidelity.toml".into(), fidelity_toml(name, &title)),
        ("observe.toml".into(), observe_toml(name, &title)),
        ("probes.toml".into(), probes_toml(game, &title)),
        ("profiles.toml".into(), profiles_toml(&title)),
        (
            "corpus.toml".into(),
            corpus_toml(source, &title, &sha, &recipes),
        ),
        (crate::scoreboard::FILE.into(), scoreboard_toml(&title)),
        ("triage.toml".into(), triage_toml(&title)),
    ];
    // A game with no folder yet may have a coverage definition waiting
    // in the games checkout (known/coverage/<id>.toml): it comes with the
    // entry, under the new game's source id.
    if let Some(def) = known_entry(&known, &sha).and_then(|b| known_coverage(a.games, b)) {
        let def: String = def
            .lines()
            .map(|l| {
                if l.starts_with("source = ") {
                    format!("source = {}\n", q(source))
                } else {
                    format!("{l}\n")
                }
            })
            .collect();
        files.push((format!("coverage/{source}.toml"), def));
    }
    let about = About {
        input: "a pad",
        assets: format!(
            "{map_rel}: {}",
            if image.header.chr_rom_bytes > 0 {
                format!("{} tiles of CHR ROM", image.header.chr_rom_bytes / 16)
            } else {
                "no CHR ROM: the game's tiles are for the tools to find".into()
            }
        ),
        lifted: Some(lifted_sha),
        draws: n_draws,
        draws_line,
    };
    Ok((files, about))
}

/// An arcade game's files: the package entry and roms.toml source name
/// the romset's set and identity; the asset map is the board's, every
/// tile and sprite by region and index, pinned with what it lifts from
/// this set; the model reads the arcade device.
fn arcade_files(
    a: &New<'_>,
    namespace: &str,
    title: &str,
    shape: &Shape,
    name: &str,
    rom: &crate::roms::Rom,
) -> Result<(Vec<(String, String)>, About)> {
    let game = a.game;
    let source = a.source.unwrap_or(game);
    let system = rom.system.clone().unwrap_or_default();
    let set = gp_arcade::romset::set(&system)
        .with_context(|| format!("no arcade set {system}: {}", gp_arcade::romset::NO_SETS))?;
    let recipes = crate::plan::recipe_set_hash(&BTreeMap::new());
    let map_rel = format!("assets/{game}.toml");
    let sets: Vec<&str> = gp_arcade::romset::known().iter().map(|s| s.name).collect();
    let map_text = gp_assets::arcade::mcr_91490_map(game, title, &sets);
    let (lifted, _) = crate::assets::lift_files(&rom.bytes, &map_text)
        .context("lifting with the skeleton's asset map")?;
    let lifted: BTreeMap<String, Vec<u8>> = lifted.into_iter().map(|f| (f.name, f.bytes)).collect();
    let lifted_sha = crate::template::lifted_digest(&lifted);
    let map_sha = sha256_hex(map_text.as_bytes());
    let (draws, n_draws, draws_line) = if a.draws {
        idle_draws(&rom.bytes)
    } else {
        (None, 0, "not searched (--no-draws)".to_owned())
    };
    let files: Vec<(String, String)> = vec![
        (
            "package.toml".into(),
            format!(
                "# {namespace}/{game}: written by gp game new. A commercial game: the package holds\n\
                 # no game data, only facts about the romset and the model made from it.\n\
                 [package]\nname = {}\nversion = \"0.1.0\"\nkind = \"game\"\ntitle = {}\ntier = \"commercial\"\n\n\
                 [rom]\nhow_to_get = \"\"\"\nSay here which romset this game reads and how a player gets their own copy.\n\"\"\"\n\n\
                 # The romset's identity: the SHA-256 of its chips' SHA-1s, sorted\n\
                 # (gp_arcade::romset). The asset map names pictures by region and\n\
                 # index; lifted_sha256 is what it lifts from this set.\n\
                 [[rom.entry]]\nid = {}\nrole = \"scored\"\ntitle = {}\nsha256 = {}\nplatform = \"arcade\"\nsystem = {}\n\
                 board_status = \"unverified\"\n\
                 asset_map = {}\nasset_map_sha256 = {}\nlifted_sha256 = {}\n\n\
                 [corpus]\nname = {}\nversion = \"0.1.0\"\nrecipes = {}\n",
                q(&format!("{namespace}/{game}")),
                q(title),
                q(source),
                q(set.title),
                q(&rom.sha256),
                q(&system),
                q(&map_rel),
                q(&map_sha),
                q(&lifted_sha),
                q(game),
                q(&recipes),
            ),
        ),
        (
            "roms.toml".into(),
            arcade_roms_toml(source, title, rom, set, a.date)?,
        ),
        (
            "template.toml".into(),
            format!(
                "# Template manifest for {title}, a commercial game, written by gp game new:\n\
                 # it ships with no assets and no facts.\n\
                 [template]\nformat = \"0.3.1\"\nid = {}\ntitle = {}\ntier = \"commercial\"\nmodel = \"model.toml\"\n\
                 contract = \"fidelity.toml\"\nclips = \"corpus.toml\"\ngame = {}\n\n\
                 [source]\nid = {}\nplatform = \"arcade\"\nsystem = {}\nhow = \"rom\"\naccepts = [{}]\n\n\
                 [recipe]\nasset_map = {}\nasset_map_sha256 = {}\nlifted_sha256 = {}\n",
                q(game),
                q(title),
                q(game),
                q(source),
                q(&system),
                q(&rom.sha256),
                q(&map_rel),
                q(&map_sha),
                q(&lifted_sha),
            ),
        ),
        (map_rel.clone(), map_text.clone()),
        (
            "model.toml".into(),
            model_toml(name, title, source, a.genre, shape, Device::Arcade),
        ),
        (
            "mapping.toml".into(),
            mapping_toml(name, source, Device::Arcade, Some(draws.as_deref())),
        ),
        ("fidelity.toml".into(), fidelity_toml(name, title)),
        ("observe.toml".into(), observe_toml(name, title)),
        ("probes.toml".into(), probes_toml(game, title)),
        ("profiles.toml".into(), profiles_toml(title)),
        (
            "corpus.toml".into(),
            corpus_toml(game, title, &rom.sha256, &recipes),
        ),
        (crate::scoreboard::FILE.into(), scoreboard_toml(title)),
        ("triage.toml".into(), triage_toml(title)),
    ];
    let about = About {
        input: "the arcade controls (coin, start1, a joystick and button1)",
        assets: format!("{map_rel}: 1024 tiles (gfx1) and 256 sprites (gfx2) of the {system} set"),
        lifted: Some(lifted_sha),
        draws: n_draws,
        draws_line,
    };
    Ok((files, about))
}

/// The scoreboard with no lines yet: a line needs a clip of the corpus,
/// and a new game has none.
fn scoreboard_toml(title: &str) -> String {
    format!(
        "# The scoreboard of {title}, written by gp game new (docs/loop.md, \"The scoreboard\").\n\
         # Each [[line]] is a part of the game measured on one clip of corpus.toml;\n\
         # a quest-log row's target is a measure on a line (\"level 1 sprites at\n\
         # least 330 of 336\"), and the row closes when the board gets there.\n\
         # Add a line as each part's first clip lands:\n\
         #\n\
         # [[line]]\n\
         # name = \"level 1\"\n\
         # level = \"1\"            # or clip = \"ID\"\n"
    )
}

/// The triage plan with no items yet (mechanic/triage.rs has the format):
/// `gp mechanic propose` adds a row's test here.
fn triage_toml(title: &str) -> String {
    format!(
        "# The triage plan of {title}, written by gp game new (gp mechanic triage).\n\
         # Each [[item]] is a quest-log row's test on RAM, with the names in [watch];\n\
         # gp mechanic propose adds a row's test here.\n\
         [watch]\n"
    )
}

fn arcade_roms_toml(
    id: &str,
    title: &str,
    rom: &crate::roms::Rom,
    set: &gp_arcade::romset::SetInfo,
    date: &str,
) -> Result<String> {
    let mut s = String::from("# Hashes and facts only: never the game itself.\n[[source]]\n");
    let _ = writeln!(s, "id = {}", q(id));
    let _ = writeln!(s, "title = {}", q(title));
    s += "platform = \"arcade\"\nregion = \"us\"\n";
    let _ = writeln!(s, "revision = {}", q(set.title));
    let _ = writeln!(s, "system = {}", q(set.name));
    let _ = writeln!(s, "sha256 = {}", q(&rom.sha256));
    s += "status = \"unverified\"\n";
    let _ = writeln!(
        s,
        "evidence = {}",
        q(&format!(
            "Measured {date} by gp game new on the owner's romset: every chip of MAME 0.276's {} list matched by SHA-1. The sha256 is the set's identity, the SHA-256 of its chips' SHA-1s sorted (gp_arcade::romset).",
            set.name
        ))
    );
    let _ = writeln!(
        s,
        "notes = {}",
        q(&format!(
            "MAME's {} ({}), Midway MCR boards 91490 and 90913: a 512x480 screen at 30 frames a second. The region is a guess.",
            set.name, set.title
        ))
    );
    // The set's chips, as the roms.toml it came from lists them: what the
    // tools know the set by (docs/sources.md, "Arcade chips").
    for c in set.chips {
        let _ = write!(
            s,
            "\n[[source.chip]]\nname = {}\nregion = {}\noffset = {:#07x}\nsize = {:#06x}\nsha1 = {}\n",
            q(c.name),
            q(c.region.name()),
            c.offset,
            c.size,
            q(c.sha1)
        );
    }
    gp_evidence::registry::Registry::from_toml(&s, Path::new("roms.toml"))
        .map_err(|e| anyhow::anyhow!("the new roms.toml doesn't read back: {e}"))?;
    Ok(s)
}

/// Writes the package's files into a folder beside the target first,
/// renamed into place once every file is written, so a failure leaves
/// nothing half made.
fn write_package(games: &Path, dir: &Path, game: &str, files: &[(String, String)]) -> Result<()> {
    let tmp = games.join(format!(".{game}.new"));
    if tmp.exists() {
        bail!(
            "{} is left from an earlier run; move it away",
            tmp.display()
        );
    }
    let write_all = || -> Result<()> {
        for (f, body) in files {
            let p = tmp.join(f);
            if let Some(parent) = p.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&p, body).with_context(|| format!("writing {}", p.display()))?;
        }
        fs::create_dir_all(tmp.join("inputs"))?;
        Ok(())
    };
    if let Err(e) = write_all() {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e);
    }
    fs::rename(&tmp, dir).with_context(|| format!("writing {}", dir.display()))?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn package_toml(
    ns: &str,
    (game, source): (&str, &str),
    title: &str,
    image: &NesImage,
    map: &str,
    map_sha: &str,
    lifted_sha: &str,
    recipes: &str,
) -> String {
    let h = &image.header;
    format!(
        "# {ns}/{game}: written by gp game new. A commercial game: the package holds\n\
         # no game data, only facts about the ROM and the model made from it.\n\
         [package]\nname = {}\nversion = \"0.1.0\"\nkind = \"game\"\ntitle = {}\ntier = \"commercial\"\n\n\
         [rom]\nhow_to_get = \"\"\"\nSay here which release this game reads and how a player gets their own copy.\n\"\"\"\n\n\
         [[rom.entry]]\nid = {}\nrole = \"scored\"\ntitle = {}\nsha256 = {}\nplatform = \"nes\"\nmapper = {}\n\
         prg_rom_bytes = {}\nchr_rom_bytes = {}\nboard_status = \"unverified\"\n\
         asset_map = {}\nasset_map_sha256 = {}\nlifted_sha256 = {}\n\n\
         [corpus]\nname = {}\nversion = \"0.1.0\"\nrecipes = {}\n",
        q(&format!("{ns}/{game}")),
        q(title),
        q(source),
        q(title),
        q(&image.sha256),
        h.mapper,
        h.prg_rom_bytes,
        h.chr_rom_bytes,
        q(map),
        q(map_sha),
        q(lifted_sha),
        q(game),
        q(recipes),
    )
}

/// Where the games checkout keeps the ROM entries of games that have no
/// folder yet (game-printer's registered NES entries), and their coverage
/// definitions (`known/coverage/<id>.toml`).
pub(crate) const KNOWN_FILE: &str = "known/sources.toml";

/// The games checkout's [`KNOWN_FILE`], or nothing.
fn known_text(games: Option<&Path>) -> String {
    crate::roms_cmd::games_dir(games)
        .and_then(|g| fs::read_to_string(g.join(KNOWN_FILE)).ok())
        .unwrap_or_default()
}

/// The entry of the known list with this headerless SHA-256, as its
/// text, from its `id` line to its last.
fn known_entry<'a>(known: &'a str, sha256: &str) -> Option<&'a str> {
    let line = format!("sha256 = {}", q(sha256));
    known
        .split("\n[[source]]\n")
        .skip(1)
        .find(|b| b.lines().any(|l| l == line))
}

/// The coverage definition waiting for a known entry (its `id`), in the
/// games checkout's `known/coverage/`.
fn known_coverage(games: Option<&Path>, block: &str) -> Option<String> {
    let id = block
        .lines()
        .find_map(|l| l.strip_prefix("id = "))?
        .trim_matches('"');
    let dir = crate::roms_cmd::games_dir(games)?;
    fs::read_to_string(dir.join("known/coverage").join(format!("{id}.toml"))).ok()
}

fn roms_toml(known: &str, id: &str, title: &str, image: &NesImage, date: &str) -> Result<String> {
    if let Some(block) = known_entry(known, &image.sha256) {
        // The known entry, under the new game's source id.
        let mut s = String::from(
            "# Hashes and facts only: never the game itself. Copied by gp game new from the games checkout's known/sources.toml, which game-printer's sources/nes.toml registered.\n[[source]]\n",
        );
        for l in block.trim_end().lines() {
            if l.starts_with("id = ") {
                let _ = writeln!(s, "id = {}", q(id));
            } else {
                s.push_str(l);
                s.push('\n');
            }
        }
        gp_evidence::registry::Registry::from_toml(&s, Path::new("roms.toml"))
            .map_err(|e| anyhow::anyhow!("the new roms.toml doesn't read back: {e}"))?;
        return Ok(s);
    }
    let h = &image.header;
    let k = |n: u64| n / 1024;
    let mut s = String::from("# Hashes and facts only: never the game itself.\n[[source]]\n");
    let _ = writeln!(s, "id = {}", q(id));
    let _ = writeln!(s, "title = {}", q(title));
    s += "platform = \"nes\"\nregion = \"ntsc\"\n";
    let _ = writeln!(s, "sha256 = {}", q(&image.sha256));
    let _ = writeln!(s, "mapper = {}", h.mapper);
    s += "status = \"unverified\"\n";
    let _ = writeln!(
        s,
        "evidence = {}",
        q(&format!(
            "Measured {date} by gp game new on the owner's dump. Not yet checked against a published checksum or a cartridge database."
        ))
    );
    let _ = writeln!(
        s,
        "notes = {}",
        q(&format!(
            "Its header says mapper {}, {}K PRG and {}K CHR. The region is a guess; no board facts until a cartridge database confirms them.",
            h.mapper,
            k(h.prg_rom_bytes),
            k(h.chr_rom_bytes)
        ))
    );
    gp_evidence::registry::Registry::from_toml(&s, Path::new("roms.toml"))
        .map_err(|e| anyhow::anyhow!("the new roms.toml doesn't read back: {e}"))?;
    Ok(s)
}

fn asset_map(source: &str, title: &str, image: &NesImage) -> String {
    let chr = image.header.chr_rom_bytes;
    let mut s = format!(
        "# Asset map for {title} ({source}), written by gp game new: only what the\n\
         # iNES header says. Where the game keeps its levels, palettes and sprites\n\
         # is for the tools to find.\n\
         schema = 1\nsource = {}\ntitle = {}\nsha256 = {}\n",
        q(source),
        q(title),
        q(&image.sha256)
    );
    if chr > 0 {
        let _ = write!(
            s,
            "\n# {}KB of CHR ROM: {} tiles.\n[[asset]]\nname = \"tiles\"\nformat = \"chr-2bpp\"\nregion = \"chr\"\noffset = 0x0000\ntiles = {}\ntiles_per_row = 16\n",
            chr / 1024,
            chr / 16,
            chr / 16
        );
    } else {
        s += "\n# No CHR ROM: the game draws its tiles into CHR RAM from PRG, so the\n# tiles are for the tools to find.\nasset = []\n";
    }
    s
}

fn template_toml(
    (game, source): (&str, &str),
    title: &str,
    sha: &str,
    map: &str,
    map_sha: &str,
    lifted: &str,
) -> String {
    format!(
        "# Template manifest for {title}, a commercial game, written by gp game new:\n\
         # it ships with no assets and no facts.\n\
         [template]\nformat = \"0.3.1\"\nid = {}\ntitle = {}\ntier = \"commercial\"\nmodel = \"model.toml\"\n\
         contract = \"fidelity.toml\"\nclips = \"corpus.toml\"\ngame = {}\n\n\
         [source]\nid = {}\nplatform = \"nes\"\nhow = \"rom\"\naccepts = [{}]\n\n\
         [recipe]\nasset_map = {}\nasset_map_sha256 = {}\nlifted_sha256 = {}\n",
        q(game),
        q(title),
        q(game),
        q(source),
        q(sha),
        q(map),
        q(map_sha),
        q(lifted)
    )
}

const BUTTONS: &[&str] = &["left", "right", "up", "down", "a", "b", "start", "select"];

/// The arcade skeleton's actions: each named for its button but the
/// button, which is the game's to name (a tap, a jump).
const ARCADE_ACTIONS: &[(&str, &str)] = &[
    ("coin", "coin"),
    ("start1", "start1"),
    ("left", "left"),
    ("right", "right"),
    ("up", "up"),
    ("down", "down"),
    ("button1", "button1"),
];

fn model_toml(
    name: &str,
    title: &str,
    source: &str,
    genre: &str,
    shape: &Shape,
    device: Device,
) -> String {
    let mut systems: Vec<&str> = vec!["rules", "entity_states", "counters", "spawn"];
    if let Some(e) = shape.extension {
        systems.extend(e.systems);
    }
    systems.extend(["exits", "camera"]);
    let systems = systems.iter().map(|s| q(s)).collect::<Vec<_>>().join(", ");
    let says = format!(
        "{title} ({source}), a skeleton for the {genre} genre written by gp game new. The system order is a placeholder until it's measured from the ROM's frame. The pad, the player and the empty level are placeholders too, so the model runs and its clips can be scored from the first one: their evidence says so, and each is replaced as it's measured"
    );
    let mut s = format!(
        "[model]\nschema = {}\nname = {}\ntitle = {}\nsource = {}\nview = {}\nframe_rate = {}\nsystems = [{systems}]\ndescription = {}\n",
        q(gp_model::CORE_VERSION),
        q(name),
        q(title),
        q(source),
        q(shape.view),
        q(match device {
            // A port is of a console's ROM or a board's: no lanes.
            Device::NesPad | Device::Lanes4 => "39375000/655171",
            Device::Arcade => "30",
        }),
        q(&says)
    );
    if let Some(e) = shape.extension {
        let _ = write!(s, "\n[model.extensions]\n{} = {}\n", e.name, q(e.version));
    }
    match device {
        Device::NesPad | Device::Lanes4 => {
            s += "\n[input]\ndevice = \"nes-pad\"\n\n[input.actions]\n";
            for b in BUTTONS {
                let _ = writeln!(s, "{b} = {}", q(b));
            }
        }
        Device::Arcade => {
            s += "\n[input]\ndevice = \"arcade\"\n\n[input.actions]\n";
            for (a, b) in ARCADE_ACTIONS {
                let _ = writeln!(s, "{a} = {}", q(b));
            }
        }
    }
    s += "\n[entities.player]\ndescription = \"The player, not measured yet\"\nrole = \"player\"\nsize = [16, 16]\nhitbox = { x = 0, y = 0, w = 16, h = 16 }\n";
    // A screen of 32 by 30 tiles of 8 units: the NES's pixels (256 by
    // 240), and on Midway's MCR the board's own units, half a screen pixel
    // each way (its 512 by 480 screen), which the mapping's board_units
    // says the model is in. A sprite there is 16 by 16 units.
    let tile = 8;
    let _ = write!(
        s,
        "\n[levels.main]\ndescription = \"The first level, not lifted yet: no tiles\"\nempty = true\nsize = [32, 30]\ntile_size = {tile}\n\n[[levels.main.spawn]]\nentity = \"player\"\nx = 0\ny = 0\n"
    );
    if device == Device::Arcade {
        s += "\n[present.screen]\nsize = [512, 480]\n";
    }
    if device == Device::Arcade {
        s += "\n[evidence.\"present.screen\"]\nsource = \"inferred\"\nconfidence = 90\nnote = \"From the board, not this game: MAME 0.276's mcr.cpp: Midway MCR's screen is 512 by 480 at 30 frames a second, and gp-arcade's frames match MAME's\"\nrefs = [{ at = \"mame-0.276:mcr.cpp\" }]\n";
    }
    for part in ["input", "entities.player", "levels.main"] {
        let _ = write!(
            s,
            "\n[evidence.{}]\nsource = \"inferred\"\nconfidence = 0\nnote = \"A placeholder from gp game new: nothing here is measured yet\"\n",
            q(part)
        );
    }
    gp_model::Model::parse(&s)
        .map(|m| m.to_toml())
        .expect("the skeleton's model parses")
}

/// The state mapping. `draws` is `None` where no draw search ran (an
/// arcade original, which has no draw search yet); `Some(sites)` the
/// search's `[[draws]]` entries, if it found any.
fn mapping_toml(name: &str, source: &str, device: Device, draws: Option<Option<&str>>) -> String {
    let (platform, example) = match device {
        Device::NesPad | Device::Lanes4 => ("", "ram[0x0000]"),
        Device::Arcade => (
            "# An arcade original: ram[...] reads the main CPU's addresses (work RAM\n\
             # at 0xE000 on Midway MCR).\nplatform = \"arcade\"\n\
             # The model's positions are the board's own units (feature\n\
             # platform.board_units): from the screen's top left with y down, half a\n\
             # screen pixel each way, 256 by 240 with tiles of 8. An object slot holds\n\
             # the bytes the board's sprite RAM gets, which it draws at x - 3 and\n\
             # 241 - y, so the place's fields turn those bytes into units, as:\n\
             # [[field]]\n\
             # path = \"entities.player[0].x\"\n\
             # ram = [0xE000]\n\
             # offset = -3\n\
             #\n\
             # [[field]]\n\
             # path = \"entities.player[0].y\"\n\
             # ram = [0xE001]\n\
             # scale = -1\n\
             # offset = 241\n\
             # (`gp track` proposes them when it sees a y that counts up the screen.)\n\
             board_units = true\n",
            "ram[0xE000]",
        ),
    };
    let text = format!(
        "# The state mapping, written by gp game new: where the game's RAM holds\n\
         # each part of the model's state. Nothing is mapped yet. Add the player's\n\
         # place first, before the first clip: a clip scored over no fields agrees\n\
         # on every frame, and the play check would then hold every clip to it.\n\
         schema = {}\nmodel = {}\nsource = {}\ndescription = \"Nothing measured yet\"\nalign = \"polled\"\n\
         # No fields yet: replace this line with the first [[field]] tables.\nfield = []\n\n\
         {}\
         # Where a run leaves what the template holds: scoring stops at the first\n\
         # frame out of scope. Set it once the level or stage byte is known, as:\n\
         # [scope]\n\
         # leaves = [\"{example}\"]\n",
        gp_interp::mapping::SCHEMA,
        q(name),
        q(source),
        draws_text(draws),
    );
    format!("{platform}{text}")
}

/// The mapping's draws section: the sites an idle run found, or how to
/// find them.
fn draws_text(draws: Option<Option<&str>>) -> String {
    let Some(found) = draws else {
        return String::new();
    };
    let mut s = "# A clip's score takes the original's random draws at the [[draws]] sites\n\
                 # (feature draws.score, docs/formats/draws.md), so the rebuild makes the\n\
                 # original's random choices from the first clip.\n"
        .to_owned();
    match found {
        Some(d) => {
            let _ = write!(
                s,
                "# The sites below were found by `gp interp draws --find` on {IDLE_FRAMES} frames\n# of no input from power-on.\n{d}"
            );
        }
        None => {
            s += "# None were found on an idle run from power-on. Run `gp interp draws --find\n\
                  # ROM --input LOG` on the first clips (`gp clip log GAME CLIP`) and\n\
                  # paste what it proposes here, with:\n\
                  # score_draws = true\n";
        }
    }
    s + "\n"
}

fn fidelity_toml(name: &str, title: &str) -> String {
    let text = format!(
        "[contract]\nschema = {}\nmodel = {}\ndefault = \"exact\"\ndescription = {}\n\n\
         [corpus]\ntogether = \"100%\"\nlongest_stretch = \"10s\"\n\
         note = \"Every clip at 100% of its frames together straight through from its start, and each long run (over 600 frames) with a longest exact stretch of 10 s or more in resync mode\"\n",
        q(gp_contract::VERSION),
        q(name),
        q(&format!(
            "{title}: the original's play frame for frame through the state mapping, its random choices given. The corpus bars are what `gp corpus score` holds every clip to: the owner's bar of 2026-11-02 for the first game ported, every game's default until its own is set (written by gp game new)"
        ))
    );
    gp_contract::Contract::parse(&text)
        .map(|c| c.to_toml())
        .expect("the skeleton's contract parses")
}

fn observe_toml(name: &str, title: &str) -> String {
    format!(
        "# What the tools read from {title} beyond its state mapping, written by\n\
         # gp game new. Add the level or stage byte once it's found, with the\n\
         # source of each fact, as:\n\
         # [level]\n\
         # ram = [0x0000]\n\
         # when = \"ram[0x0000] >= 1\"\n\
         # names = [[\"0x01\", \"first\"]]\n\
         schema = 0\nmodel = {}\n",
        q(name)
    )
}

fn probes_toml(game: &str, title: &str) -> String {
    format!(
        "# Probe recipes for {title} ({game}), written empty by gp game new. Each is\n\
         # a start and presses that reproduce an evidence clip, and the\n\
         # measurements its evidence quotes with the value each must have.\n\
         \n\
         # RAM addresses by name, each from the model's evidence or the mapping.\n\
         [watch]\n"
    )
}

fn profiles_toml(title: &str) -> String {
    format!(
        "# Profiles for {title}, written by gp game new. The model as written is\n\
         # \"retro\", every switch off, and every comparison and score uses it.\n\
         #\n\
         # \"normal\" is the game with no lag and none of the console's quirks. It\n\
         # turns nothing on yet. When the model gains an option for a quirk of the\n\
         # original, add a switch that turns it off, in the group \"timing\" for\n\
         # frame timing and lag, else in a group such as \"fixes\", and list it in\n\
         # \"normal\".\n\
         \n\
         format = \"{}\"\n\
         \n\
         [presets.normal]\n\
         description = \"No lag and no console quirks\"\n\
         switches = []\n",
        gp_model::profile::FORMAT
    )
}

fn corpus_toml(game: &str, title: &str, sha: &str, recipes: &str) -> String {
    format!(
        "# The corpus plan (format {}): the recipes that make this game's clips.\n\
         # Written empty by gp game new. Each clip is presses from power-on and\n\
         # presses from there, as canonical `.presses` files in inputs/, with a\n\
         # frame count. Curves are never kept here: `gp game score` derives them\n\
         # from your own ROM.\n\
         \n\
         [corpus]\nformat = {}\nname = {}\nversion = \"0.1.0\"\ntitle = {}\nrecipes = {}\n\n\
         [target]\ngame = {}\nrom = {}\n",
        crate::plan::FORMAT,
        q(crate::plan::FORMAT),
        q(game),
        q(title),
        q(recipes),
        q(game),
        q(sha),
    )
}

pub use gp_cli_kit::dates::{date_of_days, today};

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up romset's zip and a MAME list naming it, its CPUs' clock
    /// given: two chips of program, one of sound, one of each graphics.
    fn made_up_listed(set: &str, clock: u32) -> (Vec<u8>, String) {
        let regions = [
            ("maincpu", 0x2000),
            ("ssio:cpu", 0x1000),
            ("gfx1", 0x2000),
            ("gfx2", 0x8000),
        ];
        let mut files = Vec::new();
        let mut xml = format!(
            "<?xml version=\"1.0\"?>\n<mame build=\"0.276\">\n\t<machine name=\"{set}\" sourcefile=\"midway/mcr.cpp\">\n\t\t<description>Made Up ({set})</description>\n"
        );
        let salt = set
            .bytes()
            .fold(0u8, |a, b| a.wrapping_mul(31).wrapping_add(b));
        for (i, (region, size)) in regions.iter().enumerate() {
            let data: Vec<u8> = (0..*size)
                .map(|k: usize| (k as u8) ^ (k >> 8) as u8 ^ (i as u8 * 31) ^ salt)
                .collect();
            let sha1: String = gp_arcade::sha1::sha1(&data)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            let name = format!("{set}.{i}");
            xml += &format!(
                "\t\t<rom name=\"{name}\" size=\"{size}\" sha1=\"{sha1}\" region=\"{region}\" offset=\"0\"/>\n"
            );
            files.push((name, data));
        }
        xml += &format!(
            "\t\t<chip type=\"cpu\" tag=\"maincpu\" name=\"Zilog Z80\" clock=\"{clock}\"/>\n\t\t<chip type=\"cpu\" tag=\"ssio:cpu\" name=\"Zilog Z80\" clock=\"2000000\"/>\n\t</machine>\n</mame>\n"
        );
        (gp_arcade::testrom::zip(&files), xml)
    }

    #[test]
    fn game_new_says_in_one_line_whether_a_sets_board_is_supported() {
        let (zip, xml) = made_up_listed("madeupq", 5_000_000);
        let list = gp_arcade::mamelist::parse(&xml).unwrap();
        let line = board_line(&zip, Some(Ok(list))).unwrap();
        assert_eq!(
            line,
            "madeupq (Made Up (madeupq)) runs on Midway MCR (91490 CPU board, 90913 SSIO sound board): supported"
        );
        // Found by MAME's list, the set is known to the tools now.
        assert!(gp_arcade::romset::set("madeupq").is_some());

        let (zip, xml) = made_up_listed("madeupr", 2_496_000);
        let list = gp_arcade::mamelist::parse(&xml).unwrap();
        let e = board_line(&zip, Some(Ok(list))).unwrap_err();
        assert!(!e.contains('\n'), "{e}");
        assert!(
            e.starts_with("madeupr (Made Up (madeupr)) isn't supported: "),
            "{e}"
        );
        assert!(e.contains("2496000 Hz"), "{e}");
        assert!(gp_arcade::romset::set("madeupr").is_none());

        // Without MAME's list, a set no roms.toml lists is said to be unknown.
        let (zip, _) = made_up_listed("madeups", 5_000_000);
        let e = board_line(&zip, None).unwrap_err();
        assert!(e.starts_with("this romset's board isn't known: "), "{e}");
        assert!(e.contains("$GP_MAME_LIST"), "{e}");
    }

    #[test]
    fn the_date_agrees_with_the_truncating_form_sealed_and_corpus_score_used() {
        // The civil-date arithmetic `gp sealed`'s ledger time and
        // `gp corpus score`'s date carried before they called this, with
        // `/` where this has `div_euclid`: equal for every day from 1970.
        let old = |days: i64| {
            let z = days + 719_468;
            let era = z / 146_097;
            let doe = z - era * 146_097;
            let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let d = doy - (153 * mp + 2) / 5 + 1;
            let m = if mp < 10 { mp + 3 } else { mp - 9 };
            let y = yoe + era * 400 + i64::from(m <= 2);
            format!("{y:04}-{m:02}-{d:02}")
        };
        for days in (0..1_000_000)
            .step_by(7)
            .chain([0, 59, 60, 365, 11_016, 20_770])
        {
            assert_eq!(date_of_days(days), old(days), "day {days}");
        }
        assert_eq!(date_of_days(0), "1970-01-01");
        assert_eq!(date_of_days(11_016), "2000-02-29");
        assert_eq!(date_of_days(20_770), "2026-11-13");
    }

    /// A made-up NROM image: a header and filler, never a real game's bytes.
    fn image() -> Vec<u8> {
        let mut rom = b"NES\x1a\x02\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00".to_vec();
        rom.extend((0..32768 + 8192).map(|i| (i * 7 % 251) as u8));
        rom
    }

    #[test]
    fn a_new_game_is_a_package_the_tools_accept_and_nothing_is_written_over() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let paths = Paths {
            home: home.clone(),
            store: home.join("store"),
            roms: home.join("roms"),
        };
        fs::create_dir_all(paths.roms.join("nes")).unwrap();
        let rom = paths.roms.join("nes/test.nes");
        fs::write(&rom, image()).unwrap();
        let games = d.path().join("games");
        fs::create_dir_all(&games).unwrap();
        // A path that is nowhere is refused, naming both places and scan.
        let e = rom_file(Path::new("nes/none.nes"), &paths.roms)
            .err()
            .unwrap()
            .to_string();
        assert!(
            e.contains("nes/none.nes") && e.contains("gp roms scan"),
            "{e}"
        );
        // The ROM by its path in the ROM folder, as `gp roms scan` prints it.
        let a = New {
            game: "test-hop",
            rom: Path::new("nes/test.nes"),
            genre: "platformer",
            title: Some("Test Hop"),
            namespace: Some("someone"),
            games: Some(&games),
            source: None,
            date: "2026-11-11",
            draws: true,
            own_id: true,
        };
        let out = run(&a, &paths).unwrap();
        assert_eq!(out.json["package"], "someone/test-hop");
        let dir = games.join("test-hop");
        // The model and contract read, the package loads, the template's pins
        // hold against the ROM, the roms.toml names the ROM.
        crate::model::check(&dir, None).unwrap();
        let pkg = crate::package::Package::load(&dir).unwrap();
        assert_eq!(pkg.entries.len(), 1);
        assert!(pkg.roms_toml_disagreements().unwrap().is_empty());
        // A session opened in its folder has gp's server (GitHub issue 400).
        assert_eq!(
            fs::read_to_string(dir.join(gp_mcp::server::PROJECT_FILE)).unwrap(),
            gp_mcp::server::project_file_text()
        );
        let t = crate::template::check(&dir, &rom).unwrap();
        assert_eq!(t.exit, 0, "{}", t.text);
        let (reg, _) = crate::roms_cmd::sources(Some(&games)).unwrap();
        assert_eq!(reg.by_id("test-hop").unwrap().sha256, out.json["rom"]);
        // No ROM byte in any file written.
        let rom_bytes = image();
        for f in out.json["wrote"].as_array().unwrap() {
            let text = fs::read(dir.join(f.as_str().unwrap())).unwrap();
            assert!(
                !text
                    .windows(32)
                    .any(|w| rom_bytes[16..].windows(32).any(|r| r == w))
            );
        }
        // The quest log: the genre's rows, each next with a session.
        let q: Vec<serde_json::Value> = serde_json::from_str(
            &fs::read_to_string(home.join("mechanics/test-hop/queue.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(q.len(), out.json["quest_log"].as_array().unwrap().len());
        assert_eq!(q[1]["mechanic"], "walk");
        assert_eq!(q[1]["status"], "next");
        let s: toml::Table = toml::from_str(
            &fs::read_to_string(home.join("mechanics/test-hop/walk/session.toml")).unwrap(),
        )
        .unwrap();
        assert_eq!(s["rom"].as_str(), out.json["rom"].as_str());
        // The scoreboard and the triage plan are there and read, empty
        // until the first clips; each row says what would measure it.
        assert_eq!(crate::scoreboard::lines(&dir), Some(Ok(vec![])));
        let t: toml::Table =
            toml::from_str(&fs::read_to_string(dir.join("triage.toml")).unwrap()).unwrap();
        assert!(t.contains_key("watch") && !t.contains_key("item"), "{t:?}");
        assert!(q.iter().all(|r| r["measure_needed"].is_string()), "{q:?}");
        // Again: refused, and nothing changed.
        assert!(run(&a, &paths).is_err());
        // A ROM a game names already is refused.
        let b = New {
            game: "test-hop-two",
            ..a
        };
        assert!(
            run(&b, &paths)
                .err()
                .unwrap()
                .to_string()
                .contains("has this ROM already")
        );
    }

    /// An arcade game from a made-up game's zip
    /// (gp_arcade::testrom::made_up_game): the package names the set by
    /// its identity, the model reads the arcade device at 30 frames a
    /// second, and no chip's bytes are in any file written.
    #[test]
    fn a_new_arcade_game_names_its_romset_and_reads_the_arcade_controls() {
        let set_name = "madeupnew";
        let zip = gp_arcade::testrom::known_made_up_game(set_name);
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let paths = Paths {
            home: home.clone(),
            store: home.join("store"),
            roms: home.join("roms"),
        };
        fs::create_dir_all(paths.roms.join("arcade")).unwrap();
        let rom = paths.roms.join(format!("arcade/{set_name}.zip"));
        fs::write(&rom, &zip).unwrap();
        let games = d.path().join("games");
        fs::create_dir_all(&games).unwrap();
        let a = New {
            game: "made-up",
            rom: &rom,
            genre: "other",
            title: Some("Made Up"),
            namespace: Some("someone"),
            games: Some(&games),
            source: None,
            date: "2026-11-11",
            draws: true,
            own_id: true,
        };
        let out = run(&a, &paths).unwrap();
        assert_eq!(out.json["platform"], "arcade");
        assert_eq!(out.json["system"], set_name);
        assert_eq!(
            out.json["rom"],
            gp_arcade::romset::set(set_name).unwrap().identity()
        );
        let dir = games.join("made-up");
        crate::model::check(&dir, None).unwrap();
        let m =
            gp_model::Model::parse(&fs::read_to_string(dir.join("model.toml")).unwrap()).unwrap();
        assert_eq!(m.model.frame_rate.to_string(), "30");
        assert_eq!(m.input.as_ref().unwrap().device, Device::Arcade);
        let pkg = crate::package::Package::load(&dir).unwrap();
        assert_eq!(pkg.platform().unwrap(), crate::roms::Platform::Arcade);
        let mapping = gp_interp::mapping::Mapping::parse(
            &fs::read_to_string(dir.join("mapping.toml")).unwrap(),
        )
        .unwrap();
        assert_eq!(mapping.platform.as_deref(), Some("arcade"));
        // In the board's own units: a grid of 8, a sprite's hitbox of 16.
        assert!(mapping.board_units);
        assert_eq!(m.levels["main"].core.tile_size, 8);
        assert_eq!(pkg.entries[0].system.as_deref(), Some(set_name));
        // The new game lists its set's chips, as its source's roms.toml did.
        let roms = fs::read_to_string(dir.join("roms.toml")).unwrap();
        let listed = gp_arcade::romset::sets_from_roms_toml(&roms).unwrap();
        assert_eq!(
            listed[0].identity(),
            gp_arcade::romset::set(set_name).unwrap().identity()
        );
        assert!(pkg.roms_toml_disagreements().unwrap().is_empty());
        let t = crate::template::check(&dir, &rom).unwrap();
        assert_eq!(t.exit, 0, "{}", t.text);
        let chips = crate::roms::Rom::read(&rom).unwrap();
        for f in out.json["wrote"].as_array().unwrap() {
            let text = fs::read(dir.join(f.as_str().unwrap())).unwrap();
            assert!(
                !text
                    .windows(32)
                    .any(|w| chips.data().windows(32).any(|r| r == w))
            );
        }
    }

    /// A ROM with an entry in the games checkout's known list gets that
    /// entry, and its coverage definition when one waits, under the new
    /// game's id (a made-up entry and definition).
    #[test]
    fn a_known_entry_and_its_coverage_are_found_in_the_games_checkout() {
        let d = tempfile::tempdir().unwrap();
        let sha = "ab".repeat(32);
        fs::create_dir_all(d.path().join("known/coverage")).unwrap();
        fs::write(
            d.path().join(KNOWN_FILE),
            format!("# made up\n[[source]]\nid = \"made-up-a\"\ntitle = \"Made Up\"\nplatform = \"nes\"\nregion = \"ntsc\"\nsha256 = \"{sha}\"\nstatus = \"unverified\"\n"),
        )
        .unwrap();
        fs::write(
            d.path().join("known/coverage/made-up-a.toml"),
            "schema = 1\nsource = \"made-up-a\"\n",
        )
        .unwrap();
        let known = known_text(Some(d.path()));
        let reg =
            gp_evidence::registry::Registry::from_toml(&known, Path::new(KNOWN_FILE)).unwrap();
        assert_eq!(reg.sources.len(), 1);
        let block = known_entry(&known, &sha).unwrap();
        assert!(block.starts_with("id = \"made-up-a\""));
        assert!(known_entry(&known, &"0".repeat(64)).is_none());
        assert!(
            known_coverage(Some(d.path()), block)
                .unwrap()
                .contains("made-up-a")
        );
        assert!(known_text(Some(&d.path().join("none"))).is_empty());
    }

    /// The state mapping parses with the draw search's sites, without them,
    /// and with no search (an arcade original), as game-printer's test had.
    #[test]
    fn the_mapping_parses_with_or_without_draw_sites() {
        let found = "score_draws = true\n\n[[draws]]\nsite = \"s\"\npc = 0xE2DD\nram = 0x19\n";
        for (device, d) in [
            (Device::NesPad, Some(Some(found))),
            (Device::NesPad, Some(None)),
            (Device::Arcade, None),
        ] {
            let m = gp_interp::mapping::Mapping::parse(&mapping_toml(
                "new_game", "new-game", device, d,
            ))
            .unwrap();
            assert_eq!(m.draws.len(), usize::from(d == Some(Some(found))));
            assert_eq!(m.score_draws, d == Some(Some(found)));
            // An arcade skeleton is in the board's units; an NES one in
            // the screen's pixels, which need no marker.
            assert_eq!(m.board_units, device == Device::Arcade);
        }
    }

    /// A game package under namespace `ns` in `games`, as far as
    /// [`namespaces`] reads one.
    fn package_in(games: &Path, game: &str, ns: &str) {
        fs::create_dir_all(games.join(game)).unwrap();
        fs::write(
            games.join(game).join("package.toml"),
            format!("[package]\nname = \"{ns}/{game}\"\nkind = \"game\"\n"),
        )
        .unwrap();
    }

    #[test]
    fn a_first_game_takes_local_and_a_later_one_the_namespace_the_others_share() {
        let d = tempfile::tempdir().unwrap();
        let games = d.path().join("games");
        fs::create_dir_all(&games).unwrap();
        // An empty games folder: the person's first game.
        assert_eq!(default_namespace(&games).unwrap(), FIRST_NAMESPACE);
        // A theme package isn't a game, and names no namespace for one.
        fs::create_dir_all(games.join("moss")).unwrap();
        fs::write(
            games.join("moss/package.toml"),
            "[package]\nname = \"acme/moss\"\nkind = \"theme\"\n",
        )
        .unwrap();
        assert_eq!(default_namespace(&games).unwrap(), "local");
        package_in(&games, "rooftop", "someone");
        package_in(&games, "hilltop", "someone");
        assert_eq!(default_namespace(&games).unwrap(), "someone");
        package_in(&games, "seaside", "acme");
        let e = default_namespace(&games).unwrap_err().to_string();
        assert!(
            e.contains("acme, someone") && e.contains("--namespace"),
            "{e}"
        );
    }

    #[test]
    fn a_first_game_in_an_empty_games_folder_is_made_with_no_namespace_given() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let paths = Paths {
            home: home.clone(),
            store: home.join("store"),
            roms: home.join("roms"),
        };
        fs::create_dir_all(paths.roms.join("nes")).unwrap();
        let rom = paths.roms.join("nes/test.nes");
        fs::write(&rom, image()).unwrap();
        let games = d.path().join("games");
        fs::create_dir_all(&games).unwrap();
        let a = New {
            game: "test",
            rom: &rom,
            genre: "platformer",
            title: None,
            namespace: None,
            games: Some(&games),
            source: None,
            date: "2026-11-21",
            draws: false,
            own_id: false,
        };
        let out = run(&a, &paths).unwrap();
        assert_eq!(out.json["package"], "local/test");
    }

    /// GitHub issue 276: `tools` is the tools log's name, so no game may
    /// take it; nothing is written.
    #[test]
    fn a_game_named_tools_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let paths = Paths {
            home: home.clone(),
            store: home.join("store"),
            roms: home.join("roms"),
        };
        fs::create_dir_all(paths.roms.join("nes")).unwrap();
        let rom = paths.roms.join("nes/test.nes");
        fs::write(&rom, image()).unwrap();
        let games = d.path().join("games");
        fs::create_dir_all(&games).unwrap();
        let a = New {
            game: "tools",
            rom: &rom,
            genre: "platformer",
            title: None,
            namespace: None,
            games: Some(&games),
            source: None,
            date: "2026-12-18",
            draws: false,
            own_id: false,
        };
        let Err(e) = run(&a, &paths) else {
            panic!("a game named tools was made");
        };
        let e = format!("{e:#}");
        assert!(e.contains("tools is the name of gp's tools log"), "{e}");
        assert!(e.contains("pick another name"), "{e}");
        assert!(!games.join("tools").exists());
    }

    /// In every genre, a game gp game new makes has the sealed run as its
    /// quest log's last row, with a session for its clips and gp sealed
    /// score as what measures it (row new-game-gets-a-sealed-run-row).
    #[test]
    fn a_new_games_quest_log_ends_with_the_sealed_run() {
        for genre in GENRES {
            let d = tempfile::tempdir().unwrap();
            let home = d.path().join("home");
            let paths = Paths {
                home: home.clone(),
                store: home.join("store"),
                roms: home.join("roms"),
            };
            fs::create_dir_all(paths.roms.join("nes")).unwrap();
            let rom = paths.roms.join("nes/rooftop.nes");
            fs::write(&rom, image()).unwrap();
            let games = d.path().join("games");
            fs::create_dir_all(&games).unwrap();
            let a = New {
                game: "rooftop",
                rom: &rom,
                genre,
                title: Some("Rooftop"),
                namespace: Some("someone"),
                games: Some(&games),
                source: None,
                date: "2026-11-30",
                draws: false,
                own_id: true,
            };
            let out = run(&a, &paths).unwrap_or_else(|e| panic!("{genre}: {e:#}"));
            let q: Vec<serde_json::Value> = serde_json::from_str(
                &fs::read_to_string(home.join("mechanics/rooftop/queue.json")).unwrap(),
            )
            .unwrap();
            assert_eq!(q.len(), out.json["quest_log"].as_array().unwrap().len());
            let last = q.last().unwrap();
            assert_eq!(last["mechanic"], "sealed-run", "{genre}: {q:?}");
            assert_eq!(last["status"], "next", "{genre}");
            let m = last["measure_needed"].as_str().unwrap_or_default();
            assert!(
                m.contains("gp sealed score") && m.contains("sealed/rooftop/"),
                "{genre}: {m}"
            );
            assert!(
                home.join("mechanics/rooftop/sealed-run/session.toml")
                    .is_file(),
                "{genre}"
            );
            // Only the sealed run says so: the others wait for a clip.
            assert!(
                q.iter()
                    .filter(|r| r["mechanic"] != "sealed-run")
                    .all(|r| !r["measure_needed"]
                        .as_str()
                        .unwrap_or_default()
                        .contains("sealed")),
                "{genre}: {q:?}"
            );
        }
    }

    /// The id is the one `gp roms scan` gives the ROM (here from its file's
    /// name, and with the known list naming it, from that), so two people
    /// porting one ROM get one folder; another is refused, naming the line
    /// scan prints, and writes nothing, unless the person names it with
    /// --own-id (row game-new-keeps-the-roms-id).
    #[test]
    fn a_new_game_keeps_the_id_roms_scan_gives_its_rom() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let paths = Paths {
            home: home.clone(),
            store: home.join("store"),
            roms: home.join("roms"),
        };
        fs::create_dir_all(paths.roms.join("nes")).unwrap();
        let rel = Path::new("nes/Hill Top (USA).nes");
        fs::write(paths.roms.join(rel), image()).unwrap();
        let games = d.path().join("games");
        fs::create_dir_all(&games).unwrap();
        let a = New {
            game: "rooftop",
            rom: rel,
            genre: "platformer",
            title: None,
            namespace: None,
            games: Some(&games),
            source: None,
            date: "2026-11-29",
            draws: false,
            own_id: false,
        };
        let e = run(&a, &paths).err().unwrap().to_string();
        let line = "gp game new hill-top-usa --rom 'nes/Hill Top (USA).nes' --genre GENRE";
        assert!(
            e.contains("names this ROM's game hill-top-usa")
                && e.contains(line)
                && e.contains("--own-id"),
            "{e}"
        );
        assert!(!games.join("rooftop").exists());
        assert!(!home.join("mechanics/rooftop").exists());
        // The scanned id is taken.
        let out = run(
            &New {
                game: "hill-top-usa",
                ..a
            },
            &paths,
        )
        .unwrap();
        assert_eq!(out.json["package"], "local/hill-top-usa");
        // Another ROM the known list names: its id, not its file's.
        let mut other = image();
        other[16] ^= 0xFF;
        let sha = gp_evidence::source::identify_nes(&other).unwrap().sha256;
        let rel2 = Path::new("nes/hilltop2.nes");
        fs::write(paths.roms.join(rel2), &other).unwrap();
        fs::create_dir_all(games.join("known")).unwrap();
        fs::write(
            games.join(KNOWN_FILE),
            format!("[[source]]\nid = \"seaside-usa\"\ntitle = \"Seaside\"\nplatform = \"nes\"\nregion = \"ntsc\"\nsha256 = \"{sha}\"\nstatus = \"unverified\"\n"),
        )
        .unwrap();
        let b = New {
            game: "hilltop2",
            rom: rel2,
            ..a
        };
        let e = run(&b, &paths).err().unwrap().to_string();
        assert!(
            e.contains("game seaside-usa")
                && e.contains("--title Seaside")
                && e.contains("--own-id"),
            "{e}"
        );
        // Named by the person: their id, with the known title.
        let out = run(
            &New {
                game: "rooftop",
                own_id: true,
                ..b
            },
            &paths,
        )
        .unwrap();
        assert_eq!(out.json["package"], "local/rooftop");
        let roms = fs::read_to_string(games.join("rooftop/roms.toml")).unwrap();
        assert!(roms.contains("title = \"Seaside\""), "{roms}");
    }

    #[test]
    fn a_rom_not_in_the_rom_folder_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let home = d.path().join("home");
        let paths = Paths {
            home: home.clone(),
            store: home.join("store"),
            roms: home.join("roms"),
        };
        let rom = d.path().join("elsewhere.nes");
        fs::write(&rom, image()).unwrap();
        fs::create_dir_all(d.path().join("games")).unwrap();
        let games = d.path().join("games");
        let a = New {
            game: "test-hop",
            rom: &rom,
            genre: "platformer",
            title: None,
            namespace: Some("someone"),
            games: Some(&games),
            source: None,
            date: "2026-11-11",
            draws: true,
            own_id: false,
        };
        let e = run(&a, &paths).err().unwrap();
        assert!(e.to_string().contains("gp roms add"), "{e}");
    }
}
