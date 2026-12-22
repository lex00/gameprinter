//! An arcade game's board pictures for a large-art theme
//! (docs/formats/board-art.md, "Themes"): the names a theme may give them
//! (a screen by its `board-screen` slot, a sprite by its entity and picture
//! code, `sprite-mug-4d`, a counter's digits and tile, `counter-score-7`
//! and `counter-lives`), from the game's model and the person's own lift;
//! and `gp theme look sheet`, which plays the game's recorded inputs on the
//! model and writes, under the person's home or a folder they name outside
//! any repo, which of those names the game showed and a contact sheet of
//! each entity's sprite codes. Nothing of it is committed: the codes an
//! entity shows and the pictures come from the person's own romset.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use gp_evidence::Paths;
use gp_look::board::{BoardArt, CELL_SIZE, SCREEN_SIZE, SPRITE_SIZE, sprite_name};
use gp_model::Model;
use gp_theme::pix::Rgba;
use serde_json::json;

use crate::Outcome;

/// The file of the names a game showed, in the sheet's folder.
pub const SEEN_FILE: &str = "names.toml";

/// An arcade game's board-drawn pictures: the names a theme may give
/// them with their sizes, the board's presentation of them (what the
/// page resolves a theme's rules against), and, once `gp theme look
/// sheet` has run on this machine, how many frames the game was seen to
/// show each.
pub(crate) struct BoardKit {
    pub names: Vec<(String, [u32; 2])>,
    pub present: gp_present::Present,
    pub seen: Option<BTreeMap<String, u64>>,
    /// Where the sheet is (or would be written).
    pub sheet: PathBuf,
    /// Each counter cell's letter slot (kit-letter-slots): the letter
    /// picture that draws it where the theme names none of its own
    /// ([`BoardArt::counter_letters`]).
    pub letters: BTreeMap<String, String>,
}

/// The sheet's usual folder: `$GP_HOME/work/theme-kits/MODEL/board`, the
/// local part of a kit (`gp theme kit` writes the NES one beside it).
pub fn sheet_dir(home: &Path, model: &str) -> PathBuf {
    home.join("work")
        .join("theme-kits")
        .join(model)
        .join("board")
}

/// The board kit of a model drawn by its board, from the lifted folder:
/// None for one that names no board art.
pub(crate) fn kit(
    model: &Model,
    spec: &gp_sim::Spec,
    lifted: &Path,
    home: &Path,
) -> Result<Option<BoardKit>, String> {
    let Some(art) = BoardArt::load(model, spec, lifted)? else {
        return Ok(None);
    };
    let sheet = sheet_dir(home, &model.model.name);
    Ok(Some(BoardKit {
        names: art.names(),
        present: art.present(),
        seen: read_seen(&sheet),
        sheet,
        letters: art.counter_letters(),
    }))
}

/// The names a sheet recorded and their frames, when there is one. A
/// names.toml written before `[seen]` counted a sprite in each colour
/// bank (`NAME@BANK`) has the banks in `[banks]` alone: each of those is
/// read as seen too, with its code's frames, so the kit makes a frame and
/// a figure for each bank from either file.
pub(crate) fn read_seen(dir: &Path) -> Option<BTreeMap<String, u64>> {
    seen_of(&fs::read_to_string(dir.join(SEEN_FILE)).ok()?)
}

/// The figures a sheet recorded the frames showing as one (names.toml's
/// `[together]`, [`crate::theme_board_kit::together_of`]), with the frames
/// each showed in; none from a sheet written before it counted them.
pub(crate) fn read_together(dir: &Path) -> BTreeMap<String, u64> {
    fs::read_to_string(dir.join(SEEN_FILE))
        .ok()
        .map(|t| together_in(&t))
        .unwrap_or_default()
}

/// [`read_together`] of a names.toml's text.
pub(crate) fn together_in(text: &str) -> BTreeMap<String, u64> {
    let Ok(t) = text.parse::<toml::Table>() else {
        return BTreeMap::new();
    };
    t.get("together")
        .and_then(|v| v.as_table())
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k.clone(), u64::try_from(v.as_integer()?).ok()?)))
        .collect()
}

/// [`read_seen`] of a names.toml's text.
pub(crate) fn seen_of(text: &str) -> Option<BTreeMap<String, u64>> {
    let t: toml::Table = text.parse().ok()?;
    let mut seen: BTreeMap<String, u64> = t
        .get("seen")?
        .as_table()?
        .iter()
        .filter_map(|(k, v)| Some((k.clone(), u64::try_from(v.as_integer()?).ok()?)))
        .collect();
    for (name, banks) in t
        .get("banks")
        .and_then(|b| b.as_table())
        .into_iter()
        .flatten()
    {
        if gp_look::board::split_banked(name).is_some() {
            continue;
        }
        let Some(frames) = seen.get(name).copied() else {
            continue;
        };
        for b in banks.as_array().into_iter().flatten() {
            if let Some(b) = b.as_integer().and_then(|b| u8::try_from(b).ok()) {
                seen.entry(format!("{name}@{}", b & 3)).or_insert(frames);
            }
        }
    }
    Some(seen)
}

/// Each sprite's colour bank (`gp_look::board::bank_of`) in the frames it
/// showed in most, from a sheet's names.toml: `[most]`, else `[first]` for
/// a sheet written before it. Empty without one.
pub(crate) fn read_banks(dir: &Path) -> BTreeMap<String, u8> {
    fs::read_to_string(dir.join(SEEN_FILE))
        .ok()
        .map(|t| banks_of(&t))
        .unwrap_or_default()
}

/// [`read_banks`] of a names.toml's text.
pub(crate) fn banks_of(text: &str) -> BTreeMap<String, u8> {
    let Ok(t) = text.parse::<toml::Table>() else {
        return BTreeMap::new();
    };
    let Some(most) = t
        .get("most")
        .or_else(|| t.get("first"))
        .and_then(|f| f.as_table())
    else {
        return BTreeMap::new();
    };
    most.iter()
        .filter(|(n, _)| n.starts_with("sprite-"))
        .filter_map(|(n, v)| {
            let flags = u8::try_from(v.as_array()?.get(1)?.as_integer()?).ok()?;
            Some((n.clone(), gp_look::board::bank_of(flags)))
        })
        .collect()
}

/// The board's names a model gives without a lift, for `gp theme look new`:
/// each screen slot its levels' looks show, each entity the board draws,
/// and each counter drawn as digits or as a tile repeated.
pub(crate) struct ModelNames {
    pub screens: Vec<String>,
    pub entities: Vec<String>,
    pub digits: Vec<String>,
    pub tiles: Vec<String>,
}

pub(crate) fn model_names(model: &Model) -> Option<ModelNames> {
    if !gp_look::board::names_board(model) {
        return None;
    }
    let mut n = ModelNames {
        screens: Vec::new(),
        entities: Vec::new(),
        digits: Vec::new(),
        tiles: Vec::new(),
    };
    let add = |v: &mut Vec<String>, s: &str| {
        if !v.iter().any(|x| x == s) {
            v.push(s.to_owned());
        }
    };
    for l in model.levels.values() {
        let Some(b) = l.core.present.as_ref().and_then(|p| p.board.as_ref()) else {
            continue;
        };
        for s in b
            .screen
            .iter()
            .chain(b.looks.iter().filter_map(|o| o.screen.as_ref()))
        {
            add(&mut n.screens, s);
        }
        for c in &b.counters {
            add(&mut n.digits, &c.counter);
        }
        for r in &b.repeats {
            add(&mut n.tiles, &r.counter);
        }
    }
    for (name, e) in &model.entities {
        if e.core.board_sprite.is_some() {
            add(&mut n.entities, name);
        }
    }
    Some(n)
}

/// The lines `gp theme look new` writes into art.txt for an arcade game:
/// each name to draw, with its size in the board's picture's pixels, and
/// the codes the sheet saw each entity show when there is a sheet.
pub(crate) fn new_lines(
    n: &ModelNames,
    seen: Option<&BTreeMap<String, u64>>,
    game: &str,
) -> (String, usize) {
    let mut out = String::new();
    let mut slots = 0;
    let _ = writeln!(
        out,
        "\n# {game} is drawn by its board: sizes and places are in the board's picture's pixels\n# (512 by 480). `gp theme look sheet --game GAME` lists the sprite codes each entity\n# shows, from your own romset, with a contact sheet of them (never commit it)."
    );
    for s in &n.screens {
        slots += 1;
        let _ = writeln!(
            out,
            "\n# TO DRAW the screen {s}: {} by {}, a room built from your pieces on its cells\n# (`#+ room {s}` after a `stage` line), never one picture",
            SCREEN_SIZE[0], SCREEN_SIZE[1]
        );
    }
    for e in &n.entities {
        slots += 1;
        // Each code, or each code@bank where one shows in two banks.
        let codes: Vec<String> = seen
            .and_then(|s| sprite_cells(s.keys()).remove(e))
            .map(|cells| cells.into_iter().map(|c| c.label).collect())
            .unwrap_or_default();
        let which = if codes.is_empty() {
            "each picture code it shows (run `gp theme look sheet` to list them)".to_owned()
        } else {
            format!("the codes your sheet saw it show: {}", codes.join(", "))
        };
        let _ = writeln!(
            out,
            "\n# TO DRAW {e}: {} by {} a picture, one line per code, sprite-{e}-CODE; {which}",
            SPRITE_SIZE[0], SPRITE_SIZE[1]
        );
    }
    for c in &n.digits {
        slots += 1;
        let _ = writeln!(
            out,
            "\n# TO DRAW the digits of {c}: {} by {} each, counter-{c}-0 to counter-{c}-9, or none: the theme's letter-0 to letter-9 draw them",
            CELL_SIZE[0], CELL_SIZE[1]
        );
    }
    for c in &n.tiles {
        slots += 1;
        let _ = writeln!(
            out,
            "\n# TO DRAW the tile {c} repeats: {} by {}, counter-{c}",
            CELL_SIZE[0], CELL_SIZE[1]
        );
    }
    (out, slots)
}

/// Adds to a sheet's tallies each sprite code and colour bank the model's
/// pose tables give (`theme_board_kit::table_banks`) that no play showed,
/// with no frames: its plain name and its banked one, drawn at the level
/// a play first showed a code of the same row (the same body in other
/// poses or banks), else level 0. Returns the banked names it added.
pub(crate) fn add_table_banks(
    table: &[crate::theme_board_kit::TableRow],
    seen: &mut BTreeMap<String, u64>,
    first: &mut BTreeMap<String, (usize, u8)>,
    often: &mut BTreeMap<String, BTreeMap<(usize, u8), u64>>,
) -> Vec<String> {
    let mut added = Vec::new();
    for (entity, pairs) in table {
        let level = pairs
            .iter()
            .find_map(|(c, b)| first.get(&gp_look::board::banked_name(entity, *c, *b)))
            .or_else(|| {
                pairs
                    .iter()
                    .find_map(|(c, _)| first.get(&gp_look::board::sprite_name(entity, *c)))
            })
            .map_or(0, |(level, _)| *level);
        for (code, bank) in pairs {
            let plain = gp_look::board::sprite_name(entity, *code);
            let banked = gp_look::board::banked_name(entity, *code, *bank);
            let at = (level, *bank);
            if !seen.contains_key(&banked) {
                seen.insert(banked.clone(), 0);
                first.insert(banked.clone(), at);
                often
                    .entry(banked.clone())
                    .or_default()
                    .entry(at)
                    .or_insert(0);
                added.push(banked);
            }
            seen.entry(plain.clone()).or_insert(0);
            first.entry(plain.clone()).or_insert(at);
            often.entry(plain).or_default().entry(at).or_insert(0);
        }
    }
    added.sort();
    added.dedup();
    added
}

/// The colour banks names.toml's `[seen]` (`names`, its keys) saw the
/// sprite `name` (`sprite-ENTITY-CODE`) drawn in, by its banked names
/// (`sprite-ENTITY-CODE@BANK`), in bank order: empty for a names.toml
/// written before it counted banks.
pub(crate) fn banks_seen<'a>(names: impl IntoIterator<Item = &'a String>, name: &str) -> Vec<u8> {
    let mut out: Vec<u8> = names
        .into_iter()
        .filter_map(|n| gp_look::board::split_banked(n))
        .filter(|(base, _)| *base == name)
        .map(|(_, b)| b)
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Whether a folder is inside a git repository (a `.git` in it or above).
pub(crate) fn in_repo(dir: &Path) -> Option<PathBuf> {
    let mut d = dir.canonicalize().ok().or_else(|| Some(dir.to_owned()))?;
    loop {
        if d.join(".git").exists() {
            return Some(d);
        }
        if !d.pop() {
            return None;
        }
    }
}

/// The nearest existing folder at or above `p`, so a folder still to be
/// made is judged by where it would go.
pub(crate) fn existing(p: &Path) -> PathBuf {
    let mut d = p.to_owned();
    while !d.exists() {
        if !d.pop() {
            return PathBuf::from(".");
        }
    }
    d
}

/// The recorded plays of a game: each `inputs/ID.start.presses` from
/// power-on with its clip's `inputs/ID.presses` after it, as frames.
/// A recorded play from power-on: its name, the set its log names (an
/// arcade log's `arcade SET` line), the log's frames as the original takes
/// them and as the model takes them, and how many of them come before the
/// clip (its start; 0 for a start with no clip after it).
pub(crate) struct Play {
    pub(crate) name: String,
    pub(crate) set: Option<String>,
    pub(crate) log: Vec<gp_evidence::input_log::InputFrame>,
    pub(crate) frames: Vec<gp_runtime::InputFrame>,
    pub(crate) start: usize,
}

/// The original's random draws over a recorded play, recorded on the
/// person's own romset of the play's set: a game whose play turns on them
/// follows the play only with these.
pub(crate) fn draws_of(
    mapping: &gp_interp::mapping::Mapping,
    play: &Play,
    game: &Path,
    rom: Option<&Path>,
    paths: &Paths,
) -> Result<gp_sim::DrawScript> {
    let r = crate::cli::cli().rom_of_set(paths, game, rom, play.set.as_deref())?;
    let sets = gp_cli_kit::clipsets::package_sets(game);
    let other = play.set.as_deref().and_then(|id| {
        sets.iter()
            .find(|s| (s.id == id || s.system == id) && !s.scored)
    });
    let m = match other {
        Some(s) => mapping.clone().for_set(&s.id),
        None => mapping.clone(),
    };
    crate::cli::cli().record_draws(&r, &m, &play.log, 0)
}

pub(crate) fn plays(game: &Path) -> Result<Vec<Play>> {
    let dir = game.join("inputs");
    let mut starts: Vec<PathBuf> = fs::read_dir(&dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().ends_with(".start.presses"))
        })
        .collect();
    starts.sort();
    let log_of = |p: &Path| -> Result<gp_evidence::InputLog> {
        let text = fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?;
        let presses = gp_cli_kit::clipsets::parse_presses(&text)?;
        gp_evidence::InputLog::parse(&gp_cli_kit::clipsets::log_of_presses(&presses)?)
            .map_err(|e| anyhow!("{}: {e}", p.display()))
    };
    let mut out = Vec::new();
    for s in starts {
        let name = s
            .file_name()
            .map(|n| {
                n.to_string_lossy()
                    .trim_end_matches(".start.presses")
                    .to_owned()
            })
            .unwrap_or_default();
        let mut log = log_of(&s)?;
        let clip = dir.join(format!("{name}.presses"));
        let mut start = 0;
        if clip.is_file() {
            start = log.frames.len();
            log.frames.extend(log_of(&clip)?.frames);
        }
        out.push(Play {
            set: log.arcade.as_ref().map(|a| a.system.clone()),
            frames: gp_cli_kit::frames::frames(&log),
            log: log.frames,
            name,
            start,
        });
    }
    Ok(out)
}

/// `gp theme look sheet`: plays the game's recorded inputs on the model
/// with the person's own lift, and writes into `out` (default the sheet's
/// usual folder) `names.toml` (each board name the game showed and in how
/// many frames), a contact sheet per board-drawn entity
/// (`sprites-ENTITY.png`, each code it showed, labelled) and each screen it
/// showed (`SLOT.png`). Refuses a folder inside a repo.
pub(crate) fn sheet(
    game_arg: &Path,
    rom: Option<&Path>,
    out: Option<&Path>,
    paths: &Paths,
) -> Result<Outcome> {
    let game_dir = crate::theme_kit::template_dir(game_arg)?;
    let game_dir = game_dir.canonicalize().unwrap_or(game_dir);
    let (model, _) = crate::theme::read_model(&game_dir)?;
    if !gp_look::board::names_board(&model) {
        bail!(
            "{} isn't drawn by an arcade board's art (its model names no board_sprite or present.board), so a theme names its pictures as `gp theme look check` lists them",
            model.model.title
        );
    }
    let out = match out {
        Some(o) => o.to_owned(),
        None => sheet_dir(&paths.home, &model.model.name),
    };
    if let Some(repo) = in_repo(&existing(&out)) {
        bail!(
            "{} is inside the repository {}: the sheet holds pictures of your ROM's game, which never go in a repo. Name a folder outside it, or leave out --out for {}",
            out.display(),
            repo.display(),
            sheet_dir(&paths.home, &model.model.name).display()
        );
    }
    let t = gp_cli_kit::templates::Template::load(&game_dir)?;
    let lifted = crate::cli::cli().lifted_dir(&t, rom, paths)?.map_err(|e| {
        anyhow!("{e}: the sheet is drawn from your own romset; add it with `gp roms add`, or give it with --rom")
    })?;
    let bundle = gp_look::bundle(&model, lifted.path()).map_err(anyhow::Error::msg)?;
    let spec = gp_interp::compile::compile(&model, &bundle.assets).map_err(anyhow::Error::msg)?;
    let units = gp_interp::mapping::board_units_in(&game_dir).map_err(anyhow::Error::msg)?;
    let art = BoardArt::load(&model, &spec, lifted.path())
        .map_err(anyhow::Error::msg)?
        .ok_or_else(|| anyhow!("the model names no board art"))?
        .in_board_units(units);
    let present = gp_look::present::art(&model, &spec, lifted.path())
        .map_err(anyhow::Error::msg)?
        .present;
    let kind_names: Vec<String> = spec.kinds.iter().map(|k| k.name.clone()).collect();

    // Every board name each frame shows, and a frame's flags and level for
    // each sprite name (the colour bank it was seen in), and each screen's
    // first picture.
    let mut seen: BTreeMap<String, u64> = BTreeMap::new();
    let mut first: BTreeMap<String, (usize, u8)> = BTreeMap::new();
    // Each sprite's colour banks by the frames it showed in each: a code
    // first seen on a screen of another palette (the attract, the
    // how-to-play) is drawn in the one it shows in most.
    let mut often: BTreeMap<String, BTreeMap<(usize, u8), u64>> = BTreeMap::new();
    let mut screens: BTreeMap<String, Rgba> = BTreeMap::new();
    // Each figure a frame showed as one (GitHub issue 261), by its parts
    // and their places, with the frames it showed in.
    let leads = crate::theme_board_kit::figure_entities(&model);
    let mut together: BTreeMap<String, u64> = BTreeMap::new();
    let runs = plays(&game_dir)?;
    if runs.is_empty() {
        bail!(
            "{} has no recorded plays (inputs/*.start.presses) to play for the sheet",
            model.model.title
        );
    }
    // A game whose play turns on random draws (the mapping's `[[draws]]`)
    // follows a recorded play only with the original's draws: without them
    // the model's own draws send different customers or barrels, the play
    // ends early, and the later stages never show. They are recorded on
    // the person's own romset, as clip scoring records them.
    let mfile = game_dir.join(gp_interp::mapping::MAPPING_FILE);
    let mapping = match fs::read_to_string(&mfile) {
        Ok(t) => Some(
            gp_interp::mapping::Mapping::parse(&t)
                .map_err(|e| anyhow!("{}: {e}", mfile.display()))?,
        ),
        Err(_) => None,
    }
    .filter(|m| !m.draws.is_empty());
    let mut no_draws: Vec<String> = Vec::new();
    let mut frames = 0u64;
    let mut not_run = Vec::new();
    for play in &runs {
        let inputs = &play.frames;
        let mut rt = crate::theme_run::Run::open(&bundle, &game_dir, paths)?;
        not_run = rt.not_run.clone();
        if let Some(m) = &mapping {
            match draws_of(m, play, &game_dir, rom, paths) {
                Ok(d) => rt = rt.with_draws(d)?,
                Err(e) => no_draws.push(format!("{} ({e:#})", play.name)),
            }
        }
        let mut anim = gp_present::Animator::new();
        for f in inputs {
            rt.advance(f).map_err(anyhow::Error::msg)?;
            let (spec, w) = (rt.spec(), rt.world());
            anim.step(&present, spec, w);
            let scene = anim.scene(&present, spec, w);
            let shown: Vec<bool> = scene.bodies.iter().map(Option::is_some).collect();
            let Some(pic) = art.layout(w, &shown, &scene.rank) else {
                continue;
            };
            frames += 1;
            for k in crate::theme_board_kit::together_of(&pic.drawn, &kind_names, &leads) {
                *together.entry(k).or_default() += 1;
            }
            let mut names: Vec<String> = Vec::new();
            for d in &pic.drawn {
                // The code's name, and its name in the colour bank this
                // frame draws it in (`NAME@BANK`), each counted.
                let e = &kind_names[d.kind];
                let bank = gp_look::board::banked_sprite_name(e, d.code, d.flags);
                for n in [sprite_name(e, d.code), bank] {
                    first.entry(n.clone()).or_insert((w.level, d.flags));
                    *often
                        .entry(n.clone())
                        .or_default()
                        .entry((w.level, d.flags))
                        .or_insert(0) += 1;
                    names.push(n);
                }
            }
            if let Some(s) = &pic.screen {
                if !screens.contains_key(s) {
                    let none = gp_look::board::Omit {
                        bodies: vec![true; w.bodies.len()],
                        ..Default::default()
                    };
                    if let Some(p) = art.draw_omitting(w, &shown, &scene.rank, &none) {
                        screens.insert(s.clone(), rgba_of(&p));
                    }
                }
                names.push(s.clone());
            }
            names.extend(pic.cells.iter().map(|c| c.name.clone()));
            names.sort();
            names.dedup();
            for n in names {
                *seen.entry(n).or_default() += 1;
            }
        }
    }

    // The codes and colour banks the model's pose tables give that no
    // play showed (`bank_column`): the game draws them, so a theme has a
    // name, a cell and an original for each.
    let from_table = match crate::theme_board_kit::table_banks(&model, lifted.path()) {
        Ok(t) => add_table_banks(&t, &mut seen, &mut first, &mut often),
        Err(_) => Vec::new(),
    };

    fs::create_dir_all(&out).with_context(|| format!("creating {}", out.display()))?;
    let mut toml_text = format!(
        "# The board's pictures {} showed in its recorded plays ({} plays, {frames} frames),\n# played on your own lift by `gp theme look sheet`: names a theme may draw, each\n# with the frames it showed in. `gp theme look check` reads this file. Pictures of\n# your ROM's game are beside it: never commit this folder.\n[seen]\n",
        model.model.title,
        runs.len()
    );
    for (n, c) in &seen {
        let _ = writeln!(toml_text, "\"{n}\" = {c}");
    }
    // Each sprite's first level (its colour bank) and flags, so `gp theme
    // look piece` draws it in the colours the game showed it in.
    toml_text.push_str("\n[first]\n");
    for (n, (level, flags)) in &first {
        let _ = writeln!(toml_text, "\"{n}\" = [{level}, {flags}]");
    }
    toml_text.push_str("\n[most]\n");
    for (n, counts) in &often {
        if let Some(((level, flags), _)) = counts.iter().max_by_key(|(_, c)| **c) {
            let _ = writeln!(toml_text, "\"{n}\" = [{level}, {flags}]");
        }
    }
    // Every colour bank each sprite showed in (`bank_of`): a code drawn in
    // one is one figure's, fitted plain; a code several figures share in
    // their own banks is fitted under NAME@BANK (row
    // approve-bank-from-the-board).
    toml_text.push_str("\n[banks]\n");
    for (n, counts) in &often {
        let banks: std::collections::BTreeSet<u8> = counts
            .keys()
            .map(|(_, f)| gp_look::board::bank_of(*f))
            .collect();
        let list: Vec<String> = banks.iter().map(u8::to_string).collect();
        let _ = writeln!(toml_text, "\"{n}\" = [{}]", list.join(", "));
    }
    // The names no play showed, which the model's pose tables give: in
    // `[seen]` with no frames, here by name so a reader can tell them.
    if !from_table.is_empty() {
        toml_text.push_str("\n[table]\n");
        for n in &from_table {
            let _ = writeln!(toml_text, "\"{n}\" = true");
        }
    }
    // Each figure the frames showed as one: a body's sprite and the parts
    // of its figures beside it, `PICTURE@X,Y` each (`gp theme kit` gives
    // one no pose of the model draws a cell of its own).
    if !together.is_empty() {
        toml_text.push_str("\n[together]\n");
        for (k, c) in &together {
            let _ = writeln!(toml_text, "\"{k}\" = {c}");
        }
    }
    fs::write(out.join(SEEN_FILE), toml_text)?;
    let mut written = vec![SEEN_FILE.to_owned()];
    for (s, img) in &screens {
        let f = format!("{s}.png");
        fs::write(out.join(&f), img.png())?;
        written.push(f);
    }
    let per_entity = sprite_cells(seen.keys());
    // Each cell's pose, where the model's poses name it (feature
    // `sprite.board.poses`); a pose the lift can't resolve leaves the
    // cells with their codes alone, and says why.
    let (poses, poses_said) = match crate::theme_board_kit::poses_of(&model, lifted.path()) {
        Ok(p) => (p, None),
        Err(e) => (BTreeMap::new(), Some(format!("{e:#}"))),
    };
    let mut entity_lines = Vec::new();
    for (e, cells) in &per_entity {
        let img = contact_sheet(&art, cells, &first, poses.get(e.as_str()));
        let f = format!("sprites-{e}.png");
        fs::write(out.join(&f), img.png())?;
        written.push(f);
        let list: Vec<&str> = cells.iter().map(|c| c.label.as_str()).collect();
        let codes: BTreeSet<u16> = cells.iter().map(|c| c.code).collect();
        let banked = cells.len() - codes.len();
        let more = if banked > 0 {
            format!(", {} more in other colour banks as CODE@BANK", banked)
        } else {
            String::new()
        };
        entity_lines.push(format!(
            "{e}: {} codes{more} ({})",
            codes.len(),
            list.join(" ")
        ));
    }
    let mut text = format!(
        "Played {} recorded plays of {} ({frames} frames with the board drawn) on your own lift, and wrote {} files to {}:\n",
        runs.len(),
        model.model.title,
        written.len(),
        out.display()
    );
    for l in &entity_lines {
        let _ = writeln!(text, "  {l}");
    }
    let _ = writeln!(
        text,
        "  screens: {}",
        screens.keys().cloned().collect::<Vec<_>>().join(", ")
    );
    if let Some(why) = &poses_said {
        let _ = writeln!(text, "The cells aren't labelled with their poses: {why}");
    }
    if !no_draws.is_empty() {
        let _ = writeln!(
            text,
            "These plays ran without the original's random draws, so they may end sooner than the recording and show less: {}",
            no_draws.join("; ")
        );
    }
    if !not_run.is_empty() {
        let _ = writeln!(
            text,
            "These hooks didn't run (no module for the game), so the plays may show less than the game does: {}",
            not_run.join(", ")
        );
    }
    let _ = write!(
        text,
        "A theme names them as sprite-ENTITY-CODE with the code in lowercase hex as listed (pictures {} by {}; sprite-ENTITY-CODE@BANK for a code's picture in one colour bank, drawn only where the game draws it in that bank), a screen by its slot ({} by {}) and a counter's digits as counter-NAME-D ({} by {}). These are pictures of your ROM's game: never commit them.",
        SPRITE_SIZE[0], SPRITE_SIZE[1], SCREEN_SIZE[0], SCREEN_SIZE[1], CELL_SIZE[0], CELL_SIZE[1]
    );
    Ok(Outcome::ok(
        json!({
            "dir": out.display().to_string(),
            "plays": runs.len(),
            "frames": frames,
            "files": written,
            "seen": seen,
            "together": together,
        }),
        text,
    ))
}

/// A board picture as RGBA, a pen left to a theme clear.
/// One sprite, or a figure's parts at their places, from the person's own
/// romset, as a small picture on a flat magenta backdrop (`gp theme look
/// piece`): each `PICTURE[@X,Y]` (`sprite-guest-1f@0,0`) in the colour bank
/// the game first showed it in (names.toml's `[first]`, from `gp theme look
/// sheet`), enlarged `scale` times, at most SMALL_PIECE pixels a side. It is
/// a picture of the ROM's game: written outside any repo, and only a game
/// played from its ROM may send it to an image model (`gp theme generate
/// --shape`).
/// The board's art from the player's romset, for a game folder: what
/// `gp theme look piece` draws from, and `gp theme fit --bank` reads a
/// sprite's pens from.
pub(crate) fn board_art(game_dir: &Path, rom: Option<&Path>, paths: &Paths) -> Result<BoardArt> {
    let (model, _) = crate::theme::read_model(game_dir)?;
    let t = gp_cli_kit::templates::Template::load(game_dir)?;
    let lifted = crate::cli::cli().lifted_dir(&t, rom, paths)?.map_err(|e| {
        anyhow!("{e}: the board is drawn from your own romset; add it with `gp roms add`, or give it with --rom")
    })?;
    let bundle = gp_look::bundle(&model, lifted.path()).map_err(anyhow::Error::msg)?;
    let spec = gp_interp::compile::compile(&model, &bundle.assets).map_err(anyhow::Error::msg)?;
    let units = gp_interp::mapping::board_units_in(game_dir).map_err(anyhow::Error::msg)?;
    Ok(BoardArt::load(&model, &spec, lifted.path())
        .map_err(anyhow::Error::msg)?
        .ok_or_else(|| anyhow!("the model names no board art"))?
        .in_board_units(units))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn piece(
    game_arg: &Path,
    rom: Option<&Path>,
    parts: &[String],
    scale: Option<u32>,
    sheet: Option<&Path>,
    least: Option<[u32; 2]>,
    theme: Option<&Path>,
    out: &Path,
    paths: &Paths,
) -> Result<Outcome> {
    // With a theme, each picture is drawn as the theme draws it in play: a
    // `pic` line's picture in its place and `#+ recolor` on its pens, its
    // `also` props left out (themed_part).
    let theme_dir = theme.map(|t| {
        if t.join("theme").is_dir() {
            t.join("theme")
        } else {
            t.to_owned()
        }
    });
    let rules = match &theme_dir {
        Some(d) => Some(
            gp_present::art::ArtRules::read(
                &fs::read_to_string(d.join("art.txt"))
                    .with_context(|| format!("reading {}", d.join("art.txt").display()))?,
            )
            .map_err(|e| anyhow!("{}: {e}", d.display()))?,
        ),
        None => None,
    };
    let small = crate::theme_generate::SMALL_PIECE;
    let game_dir = crate::theme_kit::template_dir(game_arg)?;
    let game_dir = game_dir.canonicalize().unwrap_or(game_dir);
    let (model, _) = crate::theme::read_model(&game_dir)?;
    if let Some(repo) = in_repo(&existing(out)) {
        bail!(
            "{} is inside the repository {}: a piece is a picture of your ROM's game, which never goes in a repo",
            out.display(),
            repo.display()
        );
    }
    let mut placed: Vec<(u16, u32, u32, String, bool)> = Vec::new();
    for p in parts {
        placed.push(piece_part(p)?);
    }
    if placed.is_empty() {
        bail!("name at least one picture");
    }
    let side = SPRITE_SIZE[0];
    // A figure some of whose parts are left out (a theme draws them)
    // keeps the whole figure's size, so the rest stay at their places.
    let w = placed
        .iter()
        .map(|(_, x, _, _, _)| x + side)
        .max()
        .unwrap_or(side)
        .max(least.map_or(0, |l| l[0]));
    let h = placed
        .iter()
        .map(|(_, _, y, _, _)| y + side)
        .max()
        .unwrap_or(side)
        .max(least.map_or(0, |l| l[1]));
    // Four times the original by default (each pixel a 4 by 4 block, as the
    // characters were made, owner 2026-11-29), less where that passes the
    // largest piece.
    let k = scale.unwrap_or_else(|| (small / w.max(h)).clamp(1, 4));
    if w * k > small || h * k > small {
        bail!(
            "the piece would be {} by {} pixels; a piece is at most {small} a side (a sprite or a figure, never a screen)",
            w * k,
            h * k
        );
    }
    let sheet = sheet.map_or_else(
        || sheet_dir(&paths.home, &model.model.name),
        Path::to_path_buf,
    );
    let first: BTreeMap<String, (usize, u8)> = fs::read_to_string(sheet.join(SEEN_FILE))
        .ok()
        .and_then(|t| t.parse::<toml::Table>().ok())
        .and_then(|t| {
            t.get("most")
                .or_else(|| t.get("first"))
                .and_then(|f| f.as_table())
                .cloned()
        })
        .map(|f| {
            f.iter()
                .filter_map(|(n, v)| {
                    let a = v.as_array()?;
                    Some((
                        n.clone(),
                        (
                            usize::try_from(a.first()?.as_integer()?).ok()?,
                            u8::try_from(a.get(1)?.as_integer()?).ok()?,
                        ),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    let t = gp_cli_kit::templates::Template::load(&game_dir)?;
    let lifted = crate::cli::cli().lifted_dir(&t, rom, paths)?.map_err(|e| {
        anyhow!("{e}: a piece is drawn from your own romset; add it with `gp roms add`, or give it with --rom")
    })?;
    let bundle = gp_look::bundle(&model, lifted.path()).map_err(anyhow::Error::msg)?;
    let spec = gp_interp::compile::compile(&model, &bundle.assets).map_err(anyhow::Error::msg)?;
    let units = gp_interp::mapping::board_units_in(&game_dir).map_err(anyhow::Error::msg)?;
    let art = BoardArt::load(&model, &spec, lifted.path())
        .map_err(anyhow::Error::msg)?
        .ok_or_else(|| anyhow!("the model names no board art"))?
        .in_board_units(units);
    let mut img = Rgba::new(w * k, h * k);
    for y in 0..img.height {
        for x in 0..img.width {
            img.set(x, y, [255, 0, 255, 255]);
        }
    }
    let mut unseen = Vec::new();
    for (code, px0, py0, name, flip) in &placed {
        // A picture in one colour bank (`NAME@BANK`) is drawn in its bank.
        let bank = gp_look::board::split_banked(name);
        let (level, flags) = match piece_colours(&first, name) {
            Some(f) => f,
            None => {
                unseen.push(name.clone());
                (0, bank.map_or(0, |(_, b)| b))
            }
        };
        let Some(mut px) = art.sprite_rgba(level, *code, flags) else {
            bail!("the romset has no sprite {code:02x}");
        };
        let load = |art_file: &str| -> Option<Rgba> {
            theme_dir
                .as_ref()
                .and_then(|d| Rgba::load(&d.join(art_file)).ok())
        };
        let over = match &rules {
            Some(r) => themed_part(&mut px, art.sprite_pens(*code).as_deref(), r, name, &load),
            None => Vec::new(),
        };
        paint_part(&mut img, &px, &over, [*px0, *py0], k, *flip);
    }
    if let Some(d) = out.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(out, img.png())?;
    let mut text = format!(
        "wrote {} ({} by {} pixels, {k} times the game's) from your romset; a picture of your ROM's game, never to commit\n",
        out.display(),
        w * k,
        h * k
    );
    if !unseen.is_empty() {
        let _ = writeln!(
            text,
            "drawn in the first colour bank, since `gp theme look sheet` hasn't seen them: {}",
            unseen.join(", ")
        );
    }
    Ok(Outcome::ok(
        json!({"out": out, "size": [w * k, h * k], "scale": k, "unseen": unseen}),
        text,
    ))
}

/// A theme's picture laid over a part of a piece: the picture, its size
/// and its offset in the game's pixels.
type Over = (Rgba, [i64; 2], [i64; 2]);

/// One picture of a piece (`px`, a sprite's pixels, with `pens` its colour
/// numbers) as the theme draws it in play, with its cut rules: a `pic`
/// line's picture in its place, and `#+ recolor` on its pens (`N=-` cuts
/// them, in its box when it gives one). Gives the theme's pictures to lay
/// over the part.
///
/// An `also` line's picture is left out (enhance-crop-without-props): it
/// is a prop the theme lays over the pose in play (a glass, a tap), not
/// part of the frame the image model redraws. In the piece, it reached the
/// model in the crop and the outline, and the model drew it back into
/// the pose although the words said not to.
fn themed_part(
    px: &mut [[u8; 4]],
    pens: Option<&[u8]>,
    rules: &gp_present::art::ArtRules,
    name: &str,
    load: &dyn Fn(&str) -> Option<Rgba>,
) -> Vec<Over> {
    let side = SPRITE_SIZE[0];
    let mut over = Vec::new();
    // A picture in one colour bank (`NAME@BANK`) is drawn by its own lines
    // where the theme gives them, else by its code's, as in play.
    let base = gp_look::board::split_banked(name).map_or(name, |(b, _)| b);
    let pic_as = if rules.pics.iter().any(|p| p.build == name) {
        name
    } else {
        base
    };
    let recolor_as = if rules.recolor.iter().any(|rc| rc.build == name) {
        name
    } else {
        base
    };
    if let Some(p) = rules.pics.iter().find(|p| p.build == pic_as)
        && let Some(pic) = load(&p.art.art)
    {
        px.fill([0; 4]);
        over.push((pic, p.art.size, p.art.offset));
    }
    if let Some(pens) = pens {
        for rc in rules.recolor.iter().filter(|rc| rc.build == recolor_as) {
            for (i, pen) in pens.iter().enumerate().take(px.len()) {
                let (x, y) = (i as u32 % side, i as u32 / side);
                if let Some([x0, y0, x1, y1]) = rc.area
                    && (x < u32::from(x0)
                        || x > u32::from(x1)
                        || y < u32::from(y0)
                        || y > u32::from(y1))
                {
                    continue;
                }
                if let Some((_, to)) = rc.colors.iter().find(|(n, _)| *n == *pen) {
                    px[i] = match to {
                        Some([r, g, b]) => [*r, *g, *b, 255],
                        None => [0; 4],
                    };
                }
            }
        }
    }
    over
}

/// A part's pixels into the piece at `at` (the game's pixels), each a `k`
/// by `k` block, and the theme's pictures over it at their size and
/// offset, shrunk or grown to the piece's scale; with `flip`, all of it
/// flipped left to right in the sprite's box, as the board draws it.
fn paint_part(img: &mut Rgba, px: &[[u8; 4]], over: &[Over], at: [u32; 2], k: u32, flip: bool) {
    let side = SPRITE_SIZE[0];
    let [px0, py0] = at;
    for (i, c) in px.iter().enumerate() {
        if c[3] == 0 {
            continue;
        }
        let (x, y) = (i as u32 % side, i as u32 / side);
        let x = if flip { side - 1 - x } else { x };
        for dy in 0..k {
            for dx in 0..k {
                img.set((px0 + x) * k + dx, (py0 + y) * k + dy, *c);
            }
        }
    }
    for (pic, size, off) in over {
        let (w2, h2) = ((size[0].max(1) as u32) * k, (size[1].max(1) as u32) * k);
        let fitted = crate::theme_paper::scale_to(pic, w2, h2);
        let left = if flip {
            i64::from(side) - off[0] - size[0].max(1)
        } else {
            off[0]
        };
        let (ox, oy) = (
            i64::from(px0 * k) + left * i64::from(k),
            i64::from(py0 * k) + off[1] * i64::from(k),
        );
        for y in 0..h2 {
            for x in 0..w2 {
                let c = fitted.get(if flip { w2 - 1 - x } else { x }, y);
                let (tx, ty) = (ox + i64::from(x), oy + i64::from(y));
                if c[3] >= 128
                    && tx >= 0
                    && ty >= 0
                    && (tx as u32) < img.width
                    && (ty as u32) < img.height
                {
                    img.set(tx as u32, ty as u32, [c[0], c[1], c[2], 255]);
                }
            }
        }
    }
}

/// A box of one screen (`[x, y, w, h]` in the board's picture's pixels)
/// enlarged `scale` times, or the most that fits SMALL_PIECE, each pixel a
/// square, on flat magenta; with `clear_black`, the screen's black turned
/// magenta too. The box's scale with it.
pub(crate) fn cut_box(
    screen: &Rgba,
    b: [u32; 4],
    clear_black: bool,
    scale: Option<u32>,
) -> Result<(Rgba, u32)> {
    let small = crate::theme_generate::SMALL_PIECE;
    let [x0, y0, w, h] = b;
    if w == 0 || h == 0 {
        bail!("the box is empty");
    }
    if x0.saturating_add(w) > screen.width || y0.saturating_add(h) > screen.height {
        bail!(
            "the box {x0},{y0},{w}x{h} isn't inside the screen ({} by {})",
            screen.width,
            screen.height
        );
    }
    let k = scale.unwrap_or_else(|| (small / w.max(h)).max(1));
    if k == 0 || w * k > small || h * k > small {
        bail!(
            "the piece would be {} by {} pixels; a piece is at most {small} a side, never a whole screen (cut a smaller box)",
            w * k,
            h * k
        );
    }
    let magenta = [255, 0, 255, 255];
    let mut img = Rgba::new(w * k, h * k);
    for y in 0..h {
        for x in 0..w {
            let c = screen.get(x0 + x, y0 + y);
            let c = if c[3] < 128 || (clear_black && c[..3] == [0, 0, 0]) {
                magenta
            } else {
                [c[0], c[1], c[2], 255]
            };
            for dy in 0..k {
                for dx in 0..k {
                    img.set(x * k + dx, y * k + dy, c);
                }
            }
        }
    }
    Ok((img, k))
}

/// The name a screen box's piece is written as: `piece-SCREEN-X-Y-WxH.png`,
/// never named like a screen, which `gp theme generate` keeps from a
/// service.
pub(crate) fn screen_piece_name(screen: &str, b: [u32; 4]) -> String {
    let [x, y, w, h] = b;
    format!("piece-{screen}-{x}-{y}-{w}x{h}.png")
}

/// `gp theme look piece --screen SLOT --box X,Y,WxH`: a box of a screen
/// `gp theme look sheet` wrote, as a small piece on flat magenta for `gp
/// theme generate`, a theme's background or thing redrawn from it. A
/// picture of the ROM's game: written outside any repo.
#[allow(clippy::too_many_arguments)]
pub(crate) fn screen_piece(
    game_arg: &Path,
    screen: &str,
    b: [u32; 4],
    clear_black: bool,
    scale: Option<u32>,
    sheet: Option<&Path>,
    out: Option<&Path>,
    paths: &Paths,
) -> Result<Outcome> {
    if screen.is_empty() || screen.contains(['/', '\\']) || screen.starts_with('.') {
        bail!(
            "`{screen}` isn't a screen's slot (the name of a file the sheet wrote, without .png)"
        );
    }
    let sheet = match sheet {
        Some(s) => s.to_path_buf(),
        None => {
            let game_dir = crate::theme_kit::template_dir(game_arg)?;
            let (model, _) = crate::theme::read_model(&game_dir)?;
            sheet_dir(&paths.home, &model.model.name)
        }
    };
    let file = sheet.join(format!("{screen}.png"));
    let pic = Rgba::load(&file).map_err(|e| {
        anyhow!("{e}; `gp theme look sheet --game GAME` writes each screen the game shows there")
    })?;
    let out = out.map_or_else(
        || sheet.join(screen_piece_name(screen, b)),
        Path::to_path_buf,
    );
    let name = out
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if name.starts_with("screen") {
        bail!(
            "{} is named like a screen, which `gp theme generate` never sends; name it as a piece ({})",
            out.display(),
            screen_piece_name(screen, b)
        );
    }
    if let Some(repo) = in_repo(&existing(&out)) {
        bail!(
            "{} is inside the repository {}: a piece is a picture of your ROM's game, which never goes in a repo",
            out.display(),
            repo.display()
        );
    }
    let (img, k) = cut_box(&pic, b, clear_black, scale)?;
    if let Some(d) = out.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(&out, img.png())?;
    let [x, y, w, h] = b;
    Ok(Outcome::ok(
        json!({"out": out, "screen": screen, "box": b, "size": [img.width, img.height], "scale": k}),
        format!(
            "wrote {} ({} by {} pixels, {k} times the game's) from {screen} at {x},{y}, {w} by {h}; a picture of your ROM's game, never to commit\n",
            out.display(),
            img.width,
            img.height
        ),
    ))
}

/// A piece's part, `PICTURE[@X,Y]`: its code, its place and its picture's
/// name. A picture in one colour bank (`sprite-ENTITY-CODE@BANK`, row
/// board-picture-by-colour-bank) keeps its bank, so `sprite-walker-1e@0`
/// is that picture at 0,0 and `sprite-walker-1e@0@32,0` at 32,0. The place
/// may end `,flipped` for a part the board draws flipped left to right (row
/// figure-part-drawn-mirrored).
fn piece_part(p: &str) -> Result<(u16, u32, u32, String, bool)> {
    let (name, at) = match p.rsplit_once('@') {
        Some((n, at)) if at.contains(',') => (n, at),
        _ => (p, "0,0"),
    };
    let base = gp_look::board::split_banked(name).map_or(name, |(b, _)| b);
    let code = base
        .rsplit_once('-')
        .and_then(|(_, c)| crate::theme_board_kit::code_of(c))
        .filter(|_| base.starts_with("sprite-") && !base.contains('@'))
        .ok_or_else(|| {
            anyhow!("`{name}` isn't a board sprite's name (sprite-ENTITY-CODE or sprite-ENTITY-CODE@BANK)")
        })?;
    let (at, flip) = match at.strip_suffix(",flipped") {
        Some(a) => (a, true),
        None => (at, false),
    };
    let (x, y) = at
        .split_once(',')
        .and_then(|(x, y)| Some((x.trim().parse().ok()?, y.trim().parse().ok()?)))
        .ok_or_else(|| anyhow!("`{p}`: the place after @ is X,Y (or X,Y,flipped)"))?;
    Ok((code, x, y, name.to_owned(), flip))
}

/// The level and flags a piece draws the picture `name` in, from
/// names.toml's `[most]` (or `[first]`): its own entry, and for a picture
/// in one colour bank (`NAME@BANK`) with none, its code's level with the
/// flags of that bank (its low two bits, as
/// `gp_look::board::banked_sprite_name` reads them). None for a picture the
/// sheet hasn't seen.
fn piece_colours(first: &BTreeMap<String, (usize, u8)>, name: &str) -> Option<(usize, u8)> {
    if let Some(f) = first.get(name) {
        return Some(*f);
    }
    let (base, bank) = gp_look::board::split_banked(name)?;
    first
        .get(base)
        .map(|(level, flags)| (*level, (flags & !3) | bank))
}

fn rgba_of(p: &gp_look::board::Picture) -> Rgba {
    let mut img = Rgba::new(SCREEN_SIZE[0], SCREEN_SIZE[1]);
    for (i, pen) in p.pens.iter().enumerate() {
        if *pen == gp_look::board::TRANSPARENT {
            continue;
        }
        let c = p.palette[(pen & 0x3f) as usize];
        img.set(
            i as u32 % SCREEN_SIZE[0],
            i as u32 / SCREEN_SIZE[0],
            [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255],
        );
    }
    img
}

/// A cell's pose label: its poses' names, each once, and the first's
/// group, `-` where the model's poses name it not at all.
fn pose_label(of: Option<&Vec<crate::theme_board_kit::PoseOf>>) -> (String, String) {
    let Some(of) = of.filter(|v| !v.is_empty()) else {
        return ("-".into(), String::new());
    };
    let mut names: Vec<&str> = Vec::new();
    for p in of {
        if !names.contains(&p.pose.as_str()) {
            names.push(&p.pose);
        }
    }
    let mut group = of[0].group.clone();
    if of.len() > 1 && !group.is_empty() {
        group.push_str(" +");
    }
    (names.join("/"), group)
}

/// One cell of an entity's contact sheet: a code, in one colour bank where
/// it was seen in more than one (`bank`), the name names.toml's `[first]`
/// gives its colours by, and its label (`1e`, `1e@0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SheetCell {
    pub code: u16,
    pub bank: Option<u8>,
    pub name: String,
    pub label: String,
}

/// The sprite cells names.toml's `[seen]` names (`names`, its keys), by
/// entity in code order: each code once, or once per colour bank where it
/// was seen in more than one (row board-picture-by-colour-bank), so two
/// bodies drawn with the same codes in other colours get a cell each.
pub(crate) fn sprite_cells<'a>(
    names: impl IntoIterator<Item = &'a String>,
) -> BTreeMap<String, Vec<SheetCell>> {
    let names: Vec<&String> = names.into_iter().collect();
    let mut out: BTreeMap<String, Vec<SheetCell>> = BTreeMap::new();
    for n in &names {
        let Some(rest) = n.strip_prefix("sprite-") else {
            continue;
        };
        let Some((e, code)) = rest.rsplit_once('-') else {
            continue;
        };
        // A banked name (`1e@0`) isn't a code: it is a bank of one.
        let Ok(c) = u16::from_str_radix(code, 16) else {
            continue;
        };
        let banks = banks_seen(names.iter().copied(), n);
        let cells = out.entry(e.to_owned()).or_default();
        if banks.len() > 1 {
            for b in banks {
                cells.push(SheetCell {
                    code: c,
                    bank: Some(b),
                    name: gp_look::board::banked_sprite_name(e, c, b),
                    label: crate::theme_board_kit::banked_frame(c, Some(b)),
                });
            }
        } else {
            cells.push(SheetCell {
                code: c,
                bank: None,
                name: (*n).clone(),
                label: crate::theme_board_kit::banked_frame(c, None),
            });
        }
    }
    for cells in out.values_mut() {
        cells.sort_by_key(|c| (c.code, c.bank));
    }
    out
}

/// An entity's codes as a contact sheet: each sprite at twice its size on
/// grey, its code under it (`CODE@BANK` for a code shown in more than one
/// colour bank, a cell a bank, each in its own), eight to a row; with the
/// model's poses (`poses`), each code's pose and group under that.
fn contact_sheet(
    art: &BoardArt,
    codes: &[SheetCell],
    first: &BTreeMap<String, (usize, u8)>,
    poses: Option<&BTreeMap<u16, Vec<crate::theme_board_kit::PoseOf>>>,
) -> Rgba {
    const PER_ROW: u32 = 8;
    let cell: [u32; 2] = [80, if poses.is_some() { 112 } else { 92 }];
    let rows = (codes.len() as u32).div_ceil(PER_ROW).max(1);
    let mut img = Rgba::new(cell[0] * PER_ROW, cell[1] * rows);
    for y in 0..img.height {
        for x in 0..img.width {
            img.set(x, y, [96, 96, 104, 255]);
        }
    }
    for (k, c) in codes.iter().enumerate() {
        let (code, name) = (&c.code, &c.name);
        let (cx, cy) = (
            (k as u32 % PER_ROW) * cell[0],
            (k as u32 / PER_ROW) * cell[1],
        );
        let (level, flags) = first.get(name).copied().unwrap_or((0, 0));
        if let Some(px) = art.sprite_rgba(level, *code, flags) {
            for (i, c) in px.iter().enumerate() {
                if c[3] == 0 {
                    continue;
                }
                let (x, y) = (i as u32 % 32, i as u32 / 32);
                for dy in 0..2 {
                    for dx in 0..2 {
                        img.set(cx + 8 + x * 2 + dx, cy + 4 + y * 2 + dy, *c);
                    }
                }
            }
        }
        crate::theme_sheet::text(
            &mut img,
            cx + 8,
            cy + 72,
            &c.label,
            2,
            [255, 255, 255, 255],
            64,
        );
        if let Some(p) = poses {
            let (pose, group) = pose_label(p.get(code));
            let ink = [255, 230, 140, 255];
            crate::theme_sheet::text(&mut img, cx + 4, cy + 90, &pose, 1, ink, 72);
            crate::theme_sheet::text(&mut img, cx + 4, cy + 100, &group, 1, ink, 72);
        }
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A part the board draws flipped (row figure-part-drawn-mirrored) is
    /// painted into the piece flipped in its sprite's box: a sprite's
    /// pixel at its left edge lands at the box's right edge.
    #[test]
    fn a_flipped_part_is_painted_flipped_in_its_box() {
        let side = SPRITE_SIZE[0];
        let mut px = vec![[0u8; 4]; (side * side) as usize];
        px[(3 * side) as usize] = [0, 200, 0, 255];
        for (flip, want) in [(false, 32), (true, 63)] {
            let mut img = Rgba::new(64, 32);
            paint_part(&mut img, &px, &[], [32, 0], 1, flip);
            let at: Vec<u32> = (0..64).filter(|&x| img.get(x, 3)[3] > 0).collect();
            assert_eq!(at, [want], "flip {flip}");
        }
    }

    /// A made-up arcade model: one board-drawn entity, two screens (the
    /// level's and a look's), a score drawn as digits and lives as a tile.
    const MODEL: &str = r#"
[model]
schema = "0.4"
name = "cab"
title = "Cab"
view = "side"
frame_rate = "30"
systems = ["rules"]

[entities.player]
role = "player"
size = [16, 16]
hitbox = { x = 0, y = 0, w = 16, h = 16 }

[entities.player.board_sprite]
slot = "sprites"
picture = { word = 1, byte = 1 }

[entities.wall]
role = "enemy"
size = [16, 16]
hitbox = { x = 0, y = 0, w = 16, h = 16 }

[levels.main]
size = [32, 30]
tile_size = 16

[levels.main.present.board]
palette = "colors"
tiles = "tiles"
screen = "stage"

[[levels.main.present.board.looks]]
when = [{ counter = "bar", cmp = "==", value = 1 }]
screen = "stage2"

[[levels.main.present.board.counters]]
counter = "score"
at = [2, 1]
digits = 4
tile = { slot = "codes" }
high = { slot = "codes", column = 1 }

[[levels.main.present.board.repeats]]
counter = "lives"
at = [8, 2]
most = 3
tile = { slot = "codes", column = 3 }
high = { slot = "codes", column = 1 }
"#;

    #[test]
    fn a_board_drawn_game_names_its_screens_entities_and_counters() {
        let m = Model::parse(MODEL).unwrap();
        let n = model_names(&m).unwrap();
        assert_eq!(n.screens, ["stage", "stage2"]);
        assert_eq!(n.entities, ["player"]);
        assert_eq!(
            (n.digits.as_slice(), n.tiles.as_slice()),
            (&["score".to_owned()][..], &["lives".to_owned()][..])
        );
        // Without a sheet: each to draw, the codes not listed.
        let (text, slots) = new_lines(&n, None, "Cab");
        assert_eq!(slots, 5);
        assert!(
            text.contains(
                "# TO DRAW the screen stage: 512 by 480, a room built from your pieces on its cells\n# (`#+ room stage` after a `stage` line), never one picture"
            ),
            "{text}"
        );
        assert!(text.contains("# TO DRAW player: 32 by 32 a picture, one line per code, sprite-player-CODE; each picture code it shows (run `gp theme look sheet` to list them)"), "{text}");
        assert!(
            text.contains("counter-score-0 to counter-score-9") && text.contains("counter-lives"),
            "{text}"
        );
        // With one: the codes it saw.
        let seen: BTreeMap<String, u64> = [
            ("sprite-player-4d".to_owned(), 3),
            ("sprite-player-12".to_owned(), 1),
            ("stage".to_owned(), 4),
        ]
        .into();
        let (text, _) = new_lines(&n, Some(&seen), "Cab");
        assert!(
            text.contains("the codes your sheet saw it show: 12, 4d"),
            "{text}"
        );
        // Every line is a note to a reader of the rules: a page reads none.
        let rules = gp_present::art::ArtRules::read(&format!("gp-art 1\n{text}")).unwrap();
        assert!(rules.pics.is_empty());
        // A game its board doesn't draw has none.
        let plain = Model::parse(&MODEL.replace("[entities.player.board_sprite]\nslot = \"sprites\"\npicture = { word = 1, byte = 1 }\n", "").replace("[levels.main.present.board]", "[levels.main.present.unused]")).ok();
        assert!(plain.is_none_or(|m| model_names(&m).is_none()));
    }

    /// A code names.toml saw in two colour banks is a cell a bank on the
    /// contact sheet, labelled CODE@BANK and drawn in that bank's colours
    /// (its banked name's `[first]`); one seen in one bank is one cell, as
    /// before (row board-picture-by-colour-bank).
    #[test]
    fn a_code_and_bank_the_table_gives_and_no_play_showed_is_added_with_no_frames() {
        let mut seen: BTreeMap<String, u64> = BTreeMap::new();
        let mut first: BTreeMap<String, (usize, u8)> = BTreeMap::new();
        let mut often: BTreeMap<String, BTreeMap<(usize, u8), u64>> = BTreeMap::new();
        // A play showed the guest walking (1a) in bank 3 on level 4.
        for n in ["sprite-guest-1a", "sprite-guest-1a@3"] {
            seen.insert(n.to_owned(), 40);
            first.insert(n.to_owned(), (4, 3));
            often.entry(n.to_owned()).or_default().insert((4, 3), 40);
        }
        // The table: one row in bank 3 and one in bank 1, each walking
        // (1a) and turned away (6e).
        let table = vec![
            ("guest".to_owned(), vec![(0x1a, 3), (0x6e, 3)]),
            ("guest".to_owned(), vec![(0x1a, 1), (0x6e, 1)]),
        ];
        let added = add_table_banks(&table, &mut seen, &mut first, &mut often);
        assert_eq!(
            added,
            [
                "sprite-guest-1a@1",
                "sprite-guest-6e@1",
                "sprite-guest-6e@3"
            ]
        );
        // What a play showed keeps its frames; the new names have none and
        // the level of their row's seen code.
        assert_eq!(seen["sprite-guest-1a@3"], 40);
        assert_eq!(seen["sprite-guest-6e@3"], 0);
        assert_eq!(first["sprite-guest-6e@3"], (4, 3));
        assert_eq!(first["sprite-guest-6e@1"], (4, 1));
        let names: Vec<String> = seen.keys().cloned().collect();
        assert_eq!(banks_seen(&names, "sprite-guest-6e"), [1, 3]);
        assert_eq!(banks_seen(&names, "sprite-guest-1a"), [1, 3]);
        // The plain name's most-shown bank is still the one a play showed.
        let most = often["sprite-guest-1a"]
            .iter()
            .max_by_key(|(_, c)| **c)
            .unwrap();
        assert_eq!(*most.0, (4, 3));
        // A second pass adds nothing.
        assert!(add_table_banks(&table, &mut seen, &mut first, &mut often).is_empty());
    }

    #[test]
    fn a_code_seen_in_two_colour_banks_has_a_cell_a_bank() {
        let names: Vec<String> = [
            "sprite-player-1e",
            "sprite-player-1e@0",
            "sprite-player-1e@2",
            "sprite-player-4d",
            "sprite-player-4d@1",
            "stage",
        ]
        .map(str::to_owned)
        .into();
        assert_eq!(banks_seen(&names, "sprite-player-1e"), [0, 2]);
        assert_eq!(banks_seen(&names, "sprite-player-4d"), [1]);
        assert!(banks_seen(&names, "sprite-player-12").is_empty());
        let cells = sprite_cells(&names);
        let p = &cells["player"];
        let labels: Vec<&str> = p.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["1e@0", "1e@2", "4d"]);
        assert_eq!(p[1].name, "sprite-player-1e@2");
        assert_eq!((p[1].code, p[1].bank), (0x1e, Some(2)));
        assert_eq!((p[2].name.as_str(), p[2].bank), ("sprite-player-4d", None));
        // The kit's comment lists the same.
        let m = Model::parse(MODEL).unwrap();
        let n = model_names(&m).unwrap();
        let seen: BTreeMap<String, u64> = names.iter().map(|n| (n.clone(), 1)).collect();
        let (text, _) = new_lines(&n, Some(&seen), "Cab");
        assert!(
            text.contains("the codes your sheet saw it show: 1e@0, 1e@2, 4d"),
            "{text}"
        );
    }

    #[test]
    fn a_sheet_is_read_back_and_never_written_into_a_repo() {
        let d = tempfile::tempdir().unwrap();
        fs::write(
            d.path().join(SEEN_FILE),
            "# made up\n[seen]\n\"sprite-player-4d\" = 3\n\"stage\" = 10\n",
        )
        .unwrap();
        let s = read_seen(d.path()).unwrap();
        assert_eq!(s["sprite-player-4d"], 3);
        assert_eq!(s.len(), 2);
        assert!(read_seen(&d.path().join("none")).is_none());
        // A names.toml written before `[seen]` counted banks: `[banks]`
        // gives the banked names, and one that counts them keeps its own.
        let old = seen_of(
            "[seen]\n\"sprite-guest-1a\" = 40\n\"sprite-guest-1b\" = 7\n\"sprite-guest-1b@2\" = 3\n\"stage\" = 9\n[banks]\n\"sprite-guest-1a\" = [0, 3]\n\"sprite-guest-1b\" = [2]\n\"sprite-guest-1b@2\" = [2]\n\"sprite-gone-01\" = [1]\n",
        )
        .unwrap();
        assert_eq!(
            old.iter()
                .map(|(k, v)| (k.as_str(), *v))
                .collect::<Vec<_>>(),
            [
                ("sprite-guest-1a", 40),
                ("sprite-guest-1a@0", 40),
                ("sprite-guest-1a@3", 40),
                ("sprite-guest-1b", 7),
                ("sprite-guest-1b@2", 3),
                ("stage", 9),
            ]
        );
        let names: Vec<String> = old.keys().cloned().collect();
        assert_eq!(banks_seen(&names, "sprite-guest-1a"), [0, 3]);
        fs::create_dir_all(d.path().join("repo/.git")).unwrap();
        let inside = d.path().join("repo/sheets/new");
        assert_eq!(
            in_repo(&existing(&inside)),
            Some(d.path().join("repo").canonicalize().unwrap())
        );
        assert_eq!(
            in_repo(&existing(&d.path().join("elsewhere")))
                .filter(|r| r.starts_with(d.path().canonicalize().unwrap())),
            None
        );
    }

    #[test]
    fn a_piece_and_its_outline_hold_none_of_a_themes_also_prop() {
        // enhance-crop-without-props: a made-up hiker whose pose holds a
        // lantern (pen 9) beside its body (pen 1). The theme cuts the
        // lantern in a box over the right of the picture and lays its own
        // lantern there in play (`also`).
        let rules = gp_present::art::ArtRules::read(
            "gp-art 1\n\
             #+ recolor sprite-hiker-07 box=18,10,31,22 9=-\n\
             also sprite-hiker-07 art/obj/lantern.png 8 8 20 12\n",
        )
        .unwrap();
        let side = SPRITE_SIZE[0];
        let (body, lamp, theirs) = ([200, 0, 0, 255], [250, 250, 0, 255], [0, 255, 0, 255]);
        let mut pens = vec![0u8; (side * side) as usize];
        let mut px = vec![[0u8; 4]; pens.len()];
        let mut bodies = 0;
        for y in 0..side {
            for x in 0..side {
                let i = (y * side + x) as usize;
                if (6..20).contains(&x) && (2..32).contains(&y) {
                    (pens[i], px[i]) = (1, body);
                    bodies += 1;
                } else if (20..28).contains(&x) && (12..20).contains(&y) {
                    (pens[i], px[i]) = (9, lamp);
                }
            }
        }
        let mut lantern = Rgba::new(8, 8);
        lantern.pixels.fill(theirs);
        let load = |f: &str| (f == "art/obj/lantern.png").then(|| lantern.clone());
        let over = themed_part(&mut px, Some(&pens), &rules, "sprite-hiker-07", &load);
        let k = 2;
        let mut img = Rgba::new(side * k, side * k);
        img.pixels.fill([255, 0, 255, 255]);
        paint_part(&mut img, &px, &over, [0, 0], k, false);
        // The whole piece, and the part of it a --box over the cut sends.
        let part = crate::theme_sheet::crop(&img, [18 * k, 10 * k, 14 * k, 13 * k]);
        for (what, piece, solid) in [
            ("piece", &img, bodies * k * k),
            ("box", &part, 2 * 13 * k * k),
        ] {
            assert!(
                piece.pixels.iter().all(|p| *p != theirs && *p != lamp),
                "the {what} holds the prop's pixels"
            );
            let outline = crate::theme_generate::outline_of(piece, false);
            let black = outline
                .pixels
                .iter()
                .filter(|p| **p == [0, 0, 0, 255])
                .count();
            assert_eq!(
                black as u32, solid,
                "the {what}'s outline is the body alone"
            );
        }
    }

    /// A made-up screen 512 by 480: grey everywhere, a black void right of
    /// x 300, and a two-colour slab at 160,110 (red on top, blue under it)
    /// 128 by 36.
    fn made_up_screen() -> Rgba {
        let mut s = Rgba::new(512, 480);
        for y in 0..s.height {
            for x in 0..s.width {
                let c = if (160..288).contains(&x) && (110..128).contains(&y) {
                    [200, 30, 30, 255]
                } else if (160..288).contains(&x) && (128..146).contains(&y) {
                    [30, 30, 200, 255]
                } else if x >= 300 {
                    [0, 0, 0, 255]
                } else {
                    [90, 90, 90, 255]
                };
                s.set(x, y, c);
            }
        }
        s
    }

    #[test]
    fn a_box_of_a_screen_is_cut_into_a_small_piece() {
        let small = crate::theme_generate::SMALL_PIECE;
        let screen = made_up_screen();
        // The slab once its size: every pixel as it was.
        let (p, k) = cut_box(&screen, [160, 110, 128, 36], false, Some(1)).unwrap();
        assert_eq!((p.width, p.height, k), (128, 36, 1));
        assert_eq!(p.get(0, 0), [200, 30, 30, 255]);
        assert_eq!(p.get(127, 35), [30, 30, 200, 255]);
        // Left to fit, a box is enlarged to the most that fits a small
        // piece, each pixel a square.
        let (p, k) = cut_box(&screen, [280, 120, 40, 30], false, None).unwrap();
        assert_eq!(k, small / 40);
        assert_eq!((p.width, p.height), (40 * k, 30 * k));
        assert!(p.width <= small && p.width + 40 > small);
        let (p, k) = cut_box(&screen, [280, 120, 40, 30], false, Some(3)).unwrap();
        assert_eq!((p.width, p.height, k), (120, 90, 3));
        assert_eq!(p.get(0, 0), [200, 30, 30, 255]);
        assert_eq!(p.get(23, 0), [200, 30, 30, 255]);
        assert_eq!(p.get(24, 0), [90, 90, 90, 255]);
        // The void's black stays, or turns magenta when asked.
        assert_eq!(p.get(119, 89), [0, 0, 0, 255]);
        let (p, _) = cut_box(&screen, [280, 120, 40, 30], true, Some(3)).unwrap();
        assert_eq!(p.get(119, 89), [255, 0, 255, 255]);
        assert_eq!(p.get(0, 0), [200, 30, 30, 255]);
        // Never more than a small piece, never outside the screen.
        assert!(cut_box(&screen, [0, 0, small + 1, 64], false, None).is_err());
        assert!(cut_box(&screen, [160, 110, 64, 36], false, Some(small / 64 + 1)).is_err());
        assert!(cut_box(&screen, [500, 470, 20, 20], false, None).is_err());
        assert!(cut_box(&screen, [0, 0, 0, 8], false, None).is_err());

        // From a sheet's folder: written beside it as a piece, which `gp
        // theme generate` may send for a game played from its ROM, where
        // the screen itself is refused.
        let home = tempfile::tempdir().unwrap();
        let paths = Paths {
            home: home.path().to_owned(),
            store: home.path().join("store"),
            roms: home.path().join("roms"),
        };
        let sheet = sheet_dir(&paths.home, "rooftop");
        fs::create_dir_all(&sheet).unwrap();
        fs::write(sheet.join("screen_0100.png"), screen.png()).unwrap();
        let game = home.path().join("no-game");
        let b = [296, 140, 64, 56];
        let cut = |slot: &str, black: bool, out: Option<&Path>| {
            screen_piece(&game, slot, b, black, None, Some(&sheet), out, &paths)
        };
        let got = cut("screen_0100", true, None).unwrap();
        let out = sheet.join("piece-screen_0100-296-140-64x56.png");
        assert!(out.is_file(), "{}", got.text);
        let p = Rgba::load(&out).unwrap();
        let k = small / 64;
        assert_eq!((p.width, p.height), (64 * k, 56 * k));
        assert_eq!(p.get(p.width - 1, p.height - 1), [255, 0, 255, 255]);
        let run = home.path().join("run");
        let allowed: [&Path; 1] = [&run];
        let refused = |f: &Path| crate::theme_generate::forbidden(f, &paths, &allowed, true);
        assert_eq!(refused(&out), None);
        assert!(refused(&sheet.join("screen_0100.png")).is_some());
        // An out named like a screen, or inside a repo, is refused.
        let named = home.path().join("screen-bar.png");
        assert!(cut("screen_0100", false, Some(&named)).is_err());
        fs::create_dir_all(home.path().join("repo/.git")).unwrap();
        let inside = home.path().join("repo/bar.png");
        assert!(cut("screen_0100", false, Some(&inside)).is_err());
        assert!(!inside.exists() && !named.exists());
        // A slot that isn't a file's name, or one the sheet never wrote.
        assert!(cut("../x", false, None).is_err());
        assert!(cut("screen_0200", false, None).is_err());

        // The command takes a screen and its box, or pictures and -o.
        crate::steps::root().clone().debug_assert();
        let parse = |a: &[&str]| {
            let mut v = vec!["gp", "theme", "look", "piece", "--game", "rooftop"];
            v.extend_from_slice(a);
            crate::steps::parse(v).is_ok()
        };
        let screen_box = ["--screen", "screen_0100", "--box", "160,110,128x36"];
        assert!(parse(&screen_box));
        assert!(parse(&[&screen_box[..], &["--clear-black"]].concat()));
        assert!(parse(&["sprite-walker-4d@0,0", "-o", "/made/up/p.png"]));
        assert!(!parse(&screen_box[..2]));
        assert!(!parse(&screen_box[2..]));
        assert!(!parse(&["--screen", "screen_0100", "--box", "160,110"]));
        assert!(!parse(&["sprite-walker-4d@0,0"]));
        let both = [&["sprite-walker-4d@0,0"], &screen_box[..]].concat();
        assert!(!parse(&both));
    }

    /// A piece's part may be a picture in one colour bank
    /// (`sprite-ENTITY-CODE@BANK`, row board-picture-by-colour-bank), with
    /// or without a place after it, and is drawn in that bank: its own
    /// names.toml entry, else its code's level with that bank's flags.
    #[test]
    fn a_pieces_banked_part_is_drawn_in_its_own_bank() {
        let part = |p: &str| piece_part(p).unwrap();
        assert_eq!(
            part("sprite-player-1e"),
            (0x1e, 0, 0, "sprite-player-1e".to_owned(), false)
        );
        assert_eq!(
            part("sprite-player-1e@32,0"),
            (0x1e, 32, 0, "sprite-player-1e".to_owned(), false)
        );
        assert_eq!(
            part("sprite-player-1e@0"),
            (0x1e, 0, 0, "sprite-player-1e@0".to_owned(), false)
        );
        assert_eq!(
            part("sprite-player-1e@2@0,32"),
            (0x1e, 0, 32, "sprite-player-1e@2".to_owned(), false)
        );
        assert_eq!(
            part("sprite-player-1e@2@32,0,flipped"),
            (0x1e, 32, 0, "sprite-player-1e@2".to_owned(), true)
        );
        assert!(piece_part("sprite-player-1e@9").is_err());
        assert!(piece_part("stage").is_err());
        let first: BTreeMap<String, (usize, u8)> = [
            ("sprite-player-1e".to_owned(), (1, 0x13)),
            ("sprite-player-1e@2".to_owned(), (0, 0x02)),
        ]
        .into_iter()
        .collect();
        // Seen in bank 2: its own entry.
        assert_eq!(piece_colours(&first, "sprite-player-1e@2"), Some((0, 0x02)));
        // Bank 1, never seen: the code's level and flip, bank 1's flags.
        let (level, flags) = piece_colours(&first, "sprite-player-1e@1").unwrap();
        assert_eq!((level, flags & 3, flags & 0x10), (1, 1, 0x10));
        assert_eq!(
            gp_look::board::banked_sprite_name("player", 0x1e, flags),
            "sprite-player-1e@1"
        );
        assert_eq!(piece_colours(&first, "sprite-player-1e"), Some((1, 0x13)));
        assert_eq!(piece_colours(&first, "sprite-player-1f@0"), None);
    }
}
