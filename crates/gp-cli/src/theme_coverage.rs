//! `gp theme look coverage`: what of an arcade game's board a large-art
//! theme leaves to the board though it has a picture for it. It plays the
//! game's corpus clips natively on the person's own lift, draws each frame
//! as the page does (`gp_look::board::BoardArt::themed_lagged`, its
//! sprites a frame late), and lists, frame by frame, each sprite the board
//! still draws whose name the theme draws a picture by (plain or in its
//! colour bank, `NAME@BANK`), and each sprite the board still draws of a
//! body the theme draws only in part; and each counter's digit and text's
//! letter the board still draws that the theme has a picture for, or of a
//! counter or text the theme draws only in part (row
//! coverage-rooms-and-text). The frames come together as stretches, a
//! clip's run of frames with the same gap, and any stretch exits 1: a
//! theme change is checked with no person watching, and the loop can file
//! the fix from the list (row theme-coverage-over-clips). With --look A-B
//! it writes those frames of each clip as the board's own picture beside
//! the theme's, each room the theme builds painted from its pieces as the
//! page paints it, the sprites and cells listed boxed in red, outside any
//! repo. With --shows PICTURE it answers which frames draw that picture
//! instead (row coverage-shows-a-picture): the clip, frames and place of
//! each, --look writing only those frames, and --crop each one's
//! surroundings, the board's beside the theme's, enlarged. With --rooms it
//! plays no clip and writes each room the theme builds, from the screen's
//! cells in the person's own lift, beside the board's own screen
//! (`gp_look::paint::room`): a room's pieces are seen before anyone plays
//! it (row room-preview-offline).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use clap::Args;
use gp_evidence::Paths;
use gp_look::board::{
    BoardArt, BoardTheme, CELL_SIZE, CellDrawn, Drawn, Picture, SCREEN_SIZE, Themed,
    banked_sprite_name, sprite_name,
};
use gp_theme::pix::Rgba;
use serde_json::json;

use crate::Outcome;

/// The most frames --look writes of one clip.
const MOST_LOOKED: u64 = 600;
/// The most pictures --crop writes in a run.
const MOST_CROPPED: usize = 600;
/// How far around the picture --crop takes, in the board's picture's
/// pixels.
const CROP_MARGIN: i64 = 24;
/// How many times --crop enlarges.
const CROP_SCALE: u32 = 4;

#[derive(Args)]
pub struct CoverageArgs {
    /// The theme: its folder (holding package.toml and theme/), its
    /// theme/ folder, or its name among the game's themes (GAME/themes/NAME).
    pub theme: PathBuf,
    /// The game: its folder, or its name in the games checkout.
    #[arg(long)]
    pub game: PathBuf,
    /// A corpus clip to play, by ID (inputs/ID.presses, after its
    /// inputs/ID.start.presses). Repeatable; default every clip the game
    /// has.
    #[arg(long = "clip", value_name = "ID")]
    pub clips: Vec<String>,
    /// Your romset of the game (default: one under $GP_ROM_DIR the game
    /// accepts).
    #[arg(long)]
    pub rom: Option<PathBuf>,
    /// Frames A-B of each clip played, counted from the clip's first frame
    /// (A alone for one): write each as the board's own picture beside the
    /// theme's (its rooms painted from their pieces), the sprites and cells
    /// listed boxed in red.
    #[arg(long, value_name = "A-B")]
    pub look: Option<String>,
    /// A picture to find, by its name as names.toml has it
    /// (sprite-ENTITY-CODE, sprite-ENTITY-CODE@BANK, a screen's slot,
    /// counter-NAME-D). Repeatable. Lists only the frames that draw it, each
    /// with the clip, the frames and its place, in place of the theme's
    /// gaps; --look then writes only those frames. Exits 1 when one is
    /// never drawn.
    #[arg(long = "shows", value_name = "PICTURE")]
    pub shows: Vec<String>,
    /// With --shows: write each frame's surroundings of the picture, the
    /// board's own beside the theme's, enlarged 4 times (at most 600).
    #[arg(long, requires = "shows")]
    pub crop: bool,
    /// Play no clip: write each room the theme builds (`#+ room`) on your
    /// lift's set as the page builds it from the screen's cells, the
    /// board's own screen left and the room right at the room's scale,
    /// with no bodies, its changing pieces (`#+ room_react`, `room_scroll`)
    /// as game frame FRAME (default 0) shows them, as room-SCREEN.png.
    #[arg(
        long,
        value_name = "FRAME",
        num_args = 0..=1,
        default_missing_value = "0",
        conflicts_with_all = ["clips", "look", "shows"]
    )]
    pub rooms: Option<u64>,
    /// The folder --look, --crop and --rooms write (default
    /// $GP_HOME/work/theme-coverage/MODEL/THEME). Refused inside a repo.
    #[arg(long, short)]
    pub out: Option<PathBuf>,
}

/// Why a sprite the board still draws is listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Why {
    /// The theme has a picture by its name, and the board draws it.
    Named,
    /// The theme draws another sprite of its body, and none by its name.
    Part,
    /// The theme draws it as a figure's part (a sprite's anchor, or one
    /// its `claim` or `count` input finds), and no figure took it here.
    Unclaimed,
}

impl Why {
    fn word(self) -> &'static str {
        match self {
            Why::Named => "named",
            Why::Part => "part",
            Why::Unclaimed => "unclaimed",
        }
    }
}

/// What of the board's picture a gap is: a sprite (its body, entity,
/// picture code and colour bank, the flags' low two bits), or a cell a
/// counter or a text draws (row times 32 plus column, and whose it is:
/// `counter NAME` or `text SLOT`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum What {
    Sprite {
        body: usize,
        entity: String,
        code: u16,
        bank: u8,
    },
    Cell {
        cell: usize,
        of: String,
    },
}

/// A sprite or a counter's or text's cell of a frame the board still draws
/// that the theme should: what it is, and the name the theme has a picture
/// by (`Named`) or the name it has none by (`Part`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Gap {
    pub what: What,
    pub name: String,
    pub why: Why,
}

/// The frame's gaps, each with its sprite's box in the board's picture:
/// of the sprites `drawn` (by `kept`, whether the board still draws each),
/// each kept one whose banked or plain name `has_pic` gives, and each kept
/// one of a body the theme draws another sprite of, unless the theme
/// recolours it (`recolored`, a `#+ recolor` on its name: the theme's own
/// colours on the board's sprite, a hand on the theme's mug), and each
/// kept one a figure has as a part (`part`, a sprite's anchor or what its
/// `claim` and `count` inputs find) that no figure took there.
pub(crate) fn gaps(
    drawn: &[Drawn],
    kept: &[bool],
    kinds: &[String],
    has_pic: &dyn Fn(&str) -> bool,
    recolored: &dyn Fn(&str) -> bool,
    part: &dyn Fn(&str) -> bool,
) -> Vec<(Gap, [i64; 4])> {
    let is_kept = |k: usize| kept.get(k).copied().unwrap_or(true);
    let themed: BTreeSet<usize> = drawn
        .iter()
        .enumerate()
        .filter(|(k, _)| !is_kept(*k))
        .map(|(_, d)| d.body)
        .collect();
    let mut out = Vec::new();
    for (k, d) in drawn.iter().enumerate() {
        if !is_kept(k) {
            continue;
        }
        let entity = kinds.get(d.kind).cloned().unwrap_or_default();
        let plain = sprite_name(&entity, d.code);
        let bank = gp_look::board::bank_of(d.flags);
        let banked = format!("{plain}@{bank}");
        let (name, why) = if has_pic(&banked) {
            (banked, Why::Named)
        } else if has_pic(&plain) {
            (plain, Why::Named)
        } else if part(&banked) {
            (banked, Why::Unclaimed)
        } else if part(&plain) {
            (plain, Why::Unclaimed)
        } else if themed.contains(&d.body) && !recolored(&banked) && !recolored(&plain) {
            (plain, Why::Part)
        } else {
            continue;
        };
        out.push((
            Gap {
                what: What::Sprite {
                    body: d.body,
                    entity,
                    code: d.code,
                    bank,
                },
                name,
                why,
            },
            d.rect,
        ));
    }
    out
}

/// A space, which a theme draws no picture for: the board's blank cell.
const SPACE: &str = "letter-x020";

/// The frame's gaps among the counters' digits and texts' letters, each
/// with its cell's box in the board's picture: of the cells drawn (by
/// `kept`, whether the board still draws each), each kept one whose name
/// `has_pic` gives (the theme has its picture, and the board draws it),
/// and each kept one of a counter or text the theme draws another cell of
/// and has no picture for (a digit or letter in the board's font among the
/// theme's), a space left out. `of` names whose a cell is.
pub(crate) fn cell_gaps(
    cells: &[CellDrawn],
    kept: &[bool],
    has_pic: &dyn Fn(&str) -> bool,
    of: &dyn Fn(&CellDrawn) -> String,
) -> Vec<(Gap, [i64; 4])> {
    let is_kept = |k: usize| kept.get(k).copied().unwrap_or(true);
    // A counter by its index, a text by its place in the level's.
    let group = |c: &CellDrawn| (c.counter, c.text.map(|(t, _)| t));
    let themed: BTreeSet<(Option<usize>, Option<usize>)> = cells
        .iter()
        .enumerate()
        .filter(|(k, _)| !is_kept(*k))
        .map(|(_, c)| group(c))
        .collect();
    let mut out = Vec::new();
    for (k, c) in cells.iter().enumerate() {
        if !is_kept(k) || c.name == SPACE {
            continue;
        }
        let why = if has_pic(&c.name) {
            Why::Named
        } else if themed.contains(&group(c)) {
            Why::Part
        } else {
            continue;
        };
        let [cw, ch] = CELL_SIZE;
        let (cw, ch) = (i64::from(cw), i64::from(ch));
        out.push((
            Gap {
                what: What::Cell {
                    cell: c.cell,
                    of: of(c),
                },
                name: c.name.clone(),
                why,
            },
            [(c.cell % 32) as i64 * cw, (c.cell / 32) as i64 * ch, cw, ch],
        ));
    }
    out
}

/// A clip's run of frames (first to last, both in) with the same gap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stretch {
    pub clip: String,
    pub first: u64,
    pub last: u64,
    pub gap: Gap,
}

/// The stretches of a clip's frames' gaps, by first frame: a gap seen on
/// frame f and f+1 is one stretch, one missing a frame starts another.
pub(crate) fn stretches(clip: &str, frames: &[(u64, Vec<Gap>)]) -> Vec<Stretch> {
    let mut runs: BTreeMap<&Gap, Vec<(u64, u64)>> = BTreeMap::new();
    for (f, gs) in frames {
        for g in gs {
            let v = runs.entry(g).or_default();
            match v.last_mut() {
                Some((_, last)) if *last + 1 == *f => *last = *f,
                Some((_, last)) if *last == *f => {}
                _ => v.push((*f, *f)),
            }
        }
    }
    let mut out: Vec<Stretch> = runs
        .into_iter()
        .flat_map(|(g, v)| {
            v.into_iter().map(move |(first, last)| Stretch {
                clip: clip.to_owned(),
                first,
                last,
                gap: g.clone(),
            })
        })
        .collect();
    out.sort_by(|a, b| (a.first, &a.gap).cmp(&(b.first, &b.gap)));
    out
}

/// A stretch as one line.
fn line(s: &Stretch) -> String {
    let g = &s.gap;
    let frames = if s.first == s.last {
        format!("frame {}", s.first)
    } else {
        format!("frames {}-{}", s.first, s.last)
    };
    match (&g.what, g.why) {
        (_, Why::Named) => format!(
            "{} {frames}: {}: the theme has {}, but the board draws it",
            s.clip,
            what_words(&g.what),
            g.name
        ),
        (What::Sprite { bank, .. }, Why::Part) => format!(
            "{} {frames}: {}: the theme draws the body in part, and has no picture {} (or {}@{bank})",
            s.clip,
            what_words(&g.what),
            g.name,
            g.name
        ),
        (_, Why::Unclaimed) => format!(
            "{} {frames}: {}: the theme draws {} as a figure's part, and no figure took it here, so the board draws it",
            s.clip,
            what_words(&g.what),
            g.name
        ),
        (What::Cell { .. }, Why::Part) => format!(
            "{} {frames}: {}: the theme draws its other cells, and has no picture {}",
            s.clip,
            what_words(&g.what),
            g.name
        ),
    }
}

/// A gap's sprite or cell in words.
fn what_words(w: &What) -> String {
    match w {
        What::Sprite {
            body,
            entity,
            code,
            bank,
        } => format!("body {body} ({entity}), code {code:02x}, bank {bank}"),
        What::Cell { cell, of } => {
            format!("cell at column {}, row {} ({of})", cell % 32, cell / 32)
        }
    }
}

/// A stretch for --json: a sprite's body, entity, code and bank, or a
/// cell's place and whose it is, with `kind` saying which.
fn stretch_json(s: &Stretch) -> serde_json::Value {
    let mut v = json!({
        "clip": s.clip,
        "first": s.first,
        "last": s.last,
        "name": s.gap.name,
        "why": s.gap.why.word(),
    });
    match &s.gap.what {
        What::Sprite {
            body,
            entity,
            code,
            bank,
        } => {
            v["kind"] = json!("sprite");
            v["body"] = json!(body);
            v["entity"] = json!(entity);
            v["code"] = json!(format!("{code:02x}"));
            v["bank"] = json!(bank);
        }
        What::Cell { cell, of } => {
            v["kind"] = json!("cell");
            v["cell"] = json!(cell);
            v["column"] = json!(cell % 32);
            v["row"] = json!(cell / 32);
            v["of"] = json!(of);
        }
    }
    v
}

/// The pictures of `wanted` a frame draws, each by the name asked for and
/// its place (left, top, width, height) in the board's picture's pixels:
/// a sprite by its plain or banked name (one asked by both is listed
/// under each), the screen by its slot or its look's own name over the
/// whole picture, a counter's or a text's cell by its name.
pub(crate) fn pictures_shown(
    p: &Picture,
    kinds: &[String],
    wanted: &[String],
) -> Vec<(String, [i64; 4])> {
    let asked = |n: &str| wanted.iter().any(|w| w == n);
    let mut out = Vec::new();
    for name in [&p.screen, &p.stage].into_iter().flatten() {
        if asked(name) {
            let [w, h] = SCREEN_SIZE;
            out.push((name.clone(), [0, 0, i64::from(w), i64::from(h)]));
        }
    }
    for d in &p.drawn {
        let entity = kinds.get(d.kind).map_or("", String::as_str);
        for name in [
            sprite_name(entity, d.code),
            banked_sprite_name(entity, d.code, d.flags),
        ] {
            if asked(&name) {
                out.push((name, d.rect));
            }
        }
    }
    let [cw, ch] = CELL_SIZE.map(i64::from);
    for c in &p.cells {
        if asked(&c.name) {
            let (col, row) = ((c.cell % 32) as i64, (c.cell / 32) as i64);
            out.push((c.name.clone(), [col * cw, row * ch, cw, ch]));
        }
    }
    out
}

/// A frame (counted from the clip's first) and the pictures asked for it
/// draws, as [`pictures_shown`] gives them.
pub(crate) type FrameShown = (u64, Vec<(String, [i64; 4])>);

/// A clip's run of frames (first to last, both in) drawing a picture asked
/// for at the same place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Showing {
    pub clip: String,
    pub first: u64,
    pub last: u64,
    pub name: String,
    pub rect: [i64; 4],
}

/// The runs of a clip's frames' pictures found ([`pictures_shown`]), by
/// first frame: the same picture at the same place on frame f and f+1 is
/// one run.
pub(crate) fn showings(clip: &str, frames: &[FrameShown]) -> Vec<Showing> {
    // A picture's name and place, and its runs of frames.
    type Place<'a> = (&'a str, [i64; 4]);
    let mut runs: BTreeMap<Place<'_>, Vec<(u64, u64)>> = BTreeMap::new();
    for (f, found) in frames {
        for (name, rect) in found {
            let v = runs.entry((name.as_str(), *rect)).or_default();
            match v.last_mut() {
                Some((_, last)) if *last + 1 == *f => *last = *f,
                Some((_, last)) if *last == *f => {}
                _ => v.push((*f, *f)),
            }
        }
    }
    let mut out: Vec<Showing> = runs
        .into_iter()
        .flat_map(|((name, rect), v)| {
            v.into_iter().map(move |(first, last)| Showing {
                clip: clip.to_owned(),
                first,
                last,
                name: name.to_owned(),
                rect,
            })
        })
        .collect();
    out.sort_by(|a, b| (a.first, &a.name, a.rect).cmp(&(b.first, &b.name, b.rect)));
    out
}

/// A run of frames drawing a picture as one line.
fn showing_line(s: &Showing) -> String {
    let frames = if s.first == s.last {
        format!("frame {}", s.first)
    } else {
        format!("frames {}-{}", s.first, s.last)
    };
    let [x, y, w, h] = s.rect;
    format!("{} {frames}: {} at {x},{y} ({w}x{h})", s.clip, s.name)
}

/// The surroundings of `rect` (CROP_MARGIN around it, within the screen)
/// from a [`side_by_side`] picture: the board's own left and the theme's
/// right, a dark gap between, enlarged CROP_SCALE times. None for a place
/// wholly off the screen.
fn crop(full: &Rgba, rect: [i64; 4]) -> Option<Rgba> {
    let [w, h] = SCREEN_SIZE.map(i64::from);
    let x0 = (rect[0] - CROP_MARGIN).clamp(0, w);
    let y0 = (rect[1] - CROP_MARGIN).clamp(0, h);
    let x1 = (rect[0] + rect[2] + CROP_MARGIN).clamp(0, w);
    let y1 = (rect[1] + rect[3] + CROP_MARGIN).clamp(0, h);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (cw, ch) = ((x1 - x0) as u32, (y1 - y0) as u32);
    let gap = 2;
    let s = CROP_SCALE;
    let mut out = Rgba::new((cw * 2 + gap) * s, ch * s);
    for y in 0..ch * s {
        for x in 0..gap * s {
            out.set(cw * s + x, y, [32, 32, 32, 255]);
        }
    }
    for (side, dx) in [(0, 0), (w as u32, (cw + gap) * s)] {
        for y in 0..ch * s {
            for x in 0..cw * s {
                let c = full.get(side + x0 as u32 + x / s, y0 as u32 + y / s);
                out.set(dx + x, y, c);
            }
        }
    }
    Some(out)
}

/// `A-B` or `A`.
fn frame_range(s: &str) -> Result<(u64, u64)> {
    let bad = || anyhow!("--look `{s}`: frames are A-B (or A), counted from the clip's first");
    let (a, b) = s.split_once('-').unwrap_or((s, s));
    let (a, b): (u64, u64) = (
        a.trim().parse().map_err(|_| bad())?,
        b.trim().parse().map_err(|_| bad())?,
    );
    if b < a {
        return Err(bad());
    }
    if b - a >= MOST_LOOKED {
        bail!("--look {s}: at most {MOST_LOOKED} frames a clip");
    }
    Ok((a, b))
}

/// The theme's folder of art.txt: the folder named, its theme/, or the
/// game's themes/NAME (and its theme/).
pub(crate) fn theme_folder(arg: &Path, game_dir: &Path) -> Result<PathBuf> {
    let named = if arg.exists() {
        arg.to_owned()
    } else {
        game_dir.join("themes").join(arg)
    };
    let dir = if named.join("theme").is_dir() {
        named.join("theme")
    } else {
        named
    };
    if !dir.join("art.txt").is_file() {
        bail!(
            "{} has no art.txt: name a large-art theme's folder (holding theme/art.txt) or a theme in {}",
            dir.display(),
            game_dir.join("themes").display()
        );
    }
    Ok(dir)
}

pub(crate) fn run(a: &CoverageArgs, paths: &Paths) -> Result<Outcome> {
    let game_dir = crate::theme_kit::template_dir(&a.game)?;
    let game_dir = game_dir.canonicalize().unwrap_or(game_dir);
    let (model, _) = crate::theme::read_model(&game_dir)?;
    if !gp_look::board::names_board(&model) {
        bail!(
            "{} isn't drawn by an arcade board's art (its model names no board_sprite or present.board); coverage is of a board's pictures",
            model.model.title
        );
    }
    let theme_dir = theme_folder(&a.theme, &game_dir)?;
    let theme_name = theme_dir
        .parent()
        .filter(|_| theme_dir.file_name().is_some_and(|n| n == "theme"))
        .unwrap_or(&theme_dir)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "theme".into());
    let art_file = theme_dir.join("art.txt");
    let text =
        fs::read_to_string(&art_file).with_context(|| format!("reading {}", art_file.display()))?;
    let look = a.look.as_deref().map(frame_range).transpose()?;
    let out_dir = match &a.out {
        Some(o) => o.clone(),
        None => paths
            .home
            .join("work")
            .join("theme-coverage")
            .join(&model.model.name)
            .join(&theme_name),
    };
    if (look.is_some() || a.crop || a.rooms.is_some())
        && let Some(repo) = crate::theme_board::in_repo(&crate::theme_board::existing(&out_dir))
    {
        bail!(
            "{} is inside the repository {}: the frames are pictures of your ROM's game, which never go in a repo. Name a folder outside it, or leave out --out",
            out_dir.display(),
            repo.display()
        );
    }

    let t = crate::template_extract::Template::load(&game_dir)?;
    let lifted = crate::template_font::lifted_dir(&t, a.rom.as_deref(), paths)?.map_err(|e| {
        anyhow!("{e}: the clips are played on your own romset; add it with `gp roms add`, or give it with --rom")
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
    let kinds: Vec<String> = spec.kinds.iter().map(|k| k.name.clone()).collect();
    let open_theme = || -> Result<BoardTheme> {
        art.theme(&text)
            .map_err(|e| anyhow!("{}: {e}", art_file.display()))
    };
    let probe = open_theme()?;
    let pics: BTreeSet<String> = probe
        .art
        .rules
        .pics
        .iter()
        .map(|p| p.build.clone())
        .collect();
    // A figure's parts (`#+ sprite`): its anchors and what its `claim`
    // and `count` inputs find are the theme's (GitHub issue 169).
    let parts: BTreeSet<String> = probe
        .art
        .rules
        .sprites
        .iter()
        .flat_map(|s| {
            s.anchors
                .iter()
                .cloned()
                .chain(s.inputs.iter().filter_map(|i| match &i.kind {
                    gp_present::art::sprite::InputKind::Claim(f)
                    | gp_present::art::sprite::InputKind::Count(f) => Some(f.build.clone()),
                    _ => None,
                }))
        })
        .collect();
    let recolors: BTreeSet<String> = probe
        .art
        .rules
        .recolor
        .iter()
        .map(|r| r.build.clone())
        .collect();
    if let Some(frame) = a.rooms {
        return rooms(&art, &probe, &theme_dir, &out_dir, frame);
    }
    drop(probe);

    let mut runs = crate::theme_board::plays(&game_dir)?;
    if !a.clips.is_empty() {
        let unknown: Vec<&String> = a
            .clips
            .iter()
            .filter(|c| !runs.iter().any(|p| &p.name == *c))
            .collect();
        if !unknown.is_empty() {
            bail!(
                "{} has no clip {} in {}; it has: {}",
                model.model.title,
                unknown
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", "),
                game_dir.join("inputs").display(),
                runs.iter()
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        runs.retain(|p| a.clips.contains(&p.name));
    }
    if runs.is_empty() {
        bail!(
            "{} has no corpus clips (inputs/*.start.presses) to play",
            model.model.title
        );
    }
    // A game whose play turns on random draws follows a recorded play only
    // with the original's draws, recorded on the person's own romset, as
    // `gp theme look sheet` plays them.
    let mfile = game_dir.join(gp_interp::mapping::MAPPING_FILE);
    let mapping = match fs::read_to_string(&mfile) {
        Ok(t) => Some(
            gp_interp::mapping::Mapping::parse(&t)
                .map_err(|e| anyhow!("{}: {e}", mfile.display()))?,
        ),
        Err(_) => None,
    }
    .filter(|m| !m.draws.is_empty());

    let mut all: Vec<Stretch> = Vec::new();
    let mut frames = 0u64;
    let mut no_draws: Vec<String> = Vec::new();
    let mut not_run: Vec<String> = Vec::new();
    let mut looked: Vec<String> = Vec::new();
    let mut files: BTreeMap<u32, Option<Rgba>> = BTreeMap::new();
    // With --shows: the runs of frames drawing each picture asked for, the
    // crops written, and those past MOST_CROPPED left out.
    let asking = !a.shows.is_empty();
    let mut found_shown: Vec<Showing> = Vec::new();
    let mut cropped: Vec<String> = Vec::new();
    let mut not_cropped = 0usize;
    // Each room the theme builds, painted once: every clip's theme builds
    // it the same from the lift's screen.
    let mut rooms: BTreeMap<u32, Option<Rgba>> = BTreeMap::new();
    // Whose a counter's or text's cell is, in words.
    let counter_names: Vec<String> = spec.counters.names().map(str::to_owned).collect();
    let cell_of = |c: &CellDrawn, level: usize| match (c.counter, c.text) {
        (Some(i), _) => format!(
            "counter {}",
            counter_names.get(i).map_or("?", String::as_str)
        ),
        (None, Some((t, _))) => format!("text {}", art.text_name(level, t).unwrap_or("?")),
        (None, None) => "a cell".into(),
    };
    for play in &runs {
        let mut rt = crate::theme_run::Run::open(&bundle, &game_dir, paths)?;
        not_run.clone_from(&rt.not_run);
        if let Some(m) = &mapping {
            let draws = crate::clip_score::rom_of_set(
                paths,
                &game_dir,
                a.rom.as_deref(),
                play.set.as_deref(),
            )
            .and_then(|r| {
                let sets = crate::clipset::package_sets(&game_dir);
                let other = play.set.as_deref().and_then(|id| {
                    sets.iter()
                        .find(|s| (s.id == id || s.system == id) && !s.scored)
                });
                let m = match other {
                    Some(s) => m.clone().for_set(&s.id),
                    None => m.clone(),
                };
                crate::lockstep::record_draws(&r, &m, &play.log, 0)
            });
            match draws {
                Ok(d) => rt = rt.with_draws(d)?,
                Err(e) => no_draws.push(format!("{} ({e:#})", play.name)),
            }
        }
        // A theme of its own each clip, as the page loads one: its painter
        // starts with the clip's first frame.
        let mut theme = open_theme()?;
        let mut anim = gp_present::Animator::new();
        let mut lag = gp_look::board::SpriteLag::default();
        // The board's own picture, a frame late as well, for --look.
        let mut own_lag = gp_look::board::SpriteLag::default();
        let mut per_frame: Vec<(u64, Vec<Gap>)> = Vec::new();
        let mut shown_frames: Vec<FrameShown> = Vec::new();
        for (i, f) in play.frames.iter().enumerate() {
            rt.advance(f).map_err(anyhow::Error::msg)?;
            let (spec, w) = (rt.spec(), rt.world());
            anim.step(&present, spec, w);
            let scene = anim.scene(&present, spec, w);
            let shown: Vec<bool> = scene.bodies.iter().map(Option::is_some).collect();
            let own = own_lag.lagged(&art, w, &shown);
            if i < play.start {
                let _ = lag.lagged(&art, w, &shown);
                continue;
            }
            let at = (i - play.start) as u64;
            let Some(t) = art.themed_lagged(&mut theme, &mut lag, &present, spec, w, &shown) else {
                continue;
            };
            frames += 1;
            let mut found = gaps(
                &t.picture.drawn,
                &t.kept,
                &kinds,
                &|n: &str| pics.contains(n),
                &|n: &str| recolors.contains(n),
                &|n: &str| parts.contains(n),
            );
            let level = w.level;
            found.extend(cell_gaps(
                &t.picture.cells,
                &t.kept_cells,
                &|n: &str| pics.contains(n),
                &|c: &CellDrawn| cell_of(c, level),
            ));
            let asked = if asking {
                pictures_shown(&t.picture, &kinds, &a.shows)
            } else {
                Vec::new()
            };
            // With --shows, --look writes only the frames that draw one,
            // boxing it; --crop writes its surroundings.
            let look_here = look.is_some_and(|(a0, a1)| (a0..=a1).contains(&at))
                && (!asking || !asked.is_empty());
            let crop_here = a.crop && !asked.is_empty() && cropped.len() < MOST_CROPPED;
            if a.crop && !crop_here {
                not_cropped += asked.len();
            }
            if look_here || crop_here {
                let (ow, os) = own.unwrap_or_else(|| (w.clone(), shown.clone()));
                let rank = gp_present::Animator::new().scene(&present, spec, &ow).rank;
                if let Some(original) = art.draw(&ow, &os, &rank) {
                    fs::create_dir_all(&out_dir)
                        .with_context(|| format!("creating {}", out_dir.display()))?;
                    if look_here {
                        let boxes: Vec<[i64; 4]> = if asking {
                            asked.iter().map(|(_, r)| *r).collect()
                        } else {
                            found.iter().map(|(_, r)| *r).collect()
                        };
                        let img = side_by_side(
                            &original, &t, &theme, &theme_dir, &mut files, &mut rooms, &boxes,
                        );
                        let name = format!("{}-{at:05}.png", play.name);
                        fs::write(out_dir.join(&name), img.png())?;
                        looked.push(name);
                    }
                    if crop_here {
                        let img = side_by_side(
                            &original,
                            &t,
                            &theme,
                            &theme_dir,
                            &mut files,
                            &mut rooms,
                            &[],
                        );
                        for (k, (pic, rect)) in asked.iter().enumerate() {
                            if cropped.len() >= MOST_CROPPED {
                                not_cropped += 1;
                                continue;
                            }
                            let Some(c) = crop(&img, *rect) else { continue };
                            let name = format!("{}-{at:05}-{pic}-{k}.png", play.name);
                            fs::write(out_dir.join(&name), c.png())?;
                            cropped.push(name);
                        }
                    }
                }
            }
            if !asked.is_empty() {
                shown_frames.push((at, asked));
            }
            per_frame.push((at, found.into_iter().map(|(g, _)| g).collect()));
        }
        all.extend(stretches(&play.name, &per_frame));
        found_shown.extend(showings(&play.name, &shown_frames));
    }
    let mut notes = String::new();
    if !no_draws.is_empty() {
        let _ = writeln!(
            notes,
            "These clips ran without the original's random draws, so they may end sooner than the recording: {}",
            no_draws.join("; ")
        );
    }
    if !not_run.is_empty() {
        let _ = writeln!(
            notes,
            "These hooks didn't run (no module for the game), so the clips may show less than the game does: {}",
            not_run.join(", ")
        );
    }
    if asking {
        let mut text = format!(
            "Played {} clips of {} ({frames} frames with the board drawn) in the theme {} on your own lift; the frames that draw {}, counted from each clip's first, with the place in the board's picture's pixels:\n",
            runs.len(),
            model.model.title,
            theme_dir.display(),
            a.shows.join(", ")
        );
        for s in &found_shown {
            let _ = writeln!(text, "  {}", showing_line(s));
        }
        let never: Vec<&String> = a
            .shows
            .iter()
            .filter(|n| !found_shown.iter().any(|s| &s.name == *n))
            .collect();
        if !never.is_empty() {
            let _ = writeln!(
                text,
                "Never drawn in these clips: {} (a name as names.toml has it: sprite-ENTITY-CODE, sprite-ENTITY-CODE@BANK, a screen's slot, counter-NAME-D)",
                never
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        if !looked.is_empty() {
            let _ = writeln!(
                text,
                "Wrote {} frames to {} (the board's own picture left, the theme's right, the picture boxed in red): pictures of your ROM's game, never to commit.",
                looked.len(),
                out_dir.display()
            );
        }
        if !cropped.is_empty() {
            let _ = writeln!(
                text,
                "Wrote {} crops to {} (the board's own left, the theme's right, {CROP_SCALE} times as large): pictures of your ROM's game, never to commit.",
                cropped.len(),
                out_dir.display()
            );
        }
        if not_cropped > 0 {
            let _ = writeln!(
                text,
                "Left {not_cropped} crops unwritten past the first {MOST_CROPPED}: name fewer clips with --clip."
            );
        }
        text.push_str(&notes);
        let json_shown: Vec<_> = found_shown
            .iter()
            .map(|s| {
                json!({
                    "clip": s.clip,
                    "first": s.first,
                    "last": s.last,
                    "name": s.name,
                    "rect": s.rect,
                })
            })
            .collect();
        return Ok(Outcome {
            json: json!({
                "theme": theme_dir.display().to_string(),
                "game": model.model.name,
                "clips": runs.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
                "frames": frames,
                "shows": a.shows,
                "shown": json_shown,
                "never_drawn": never,
                "looked": looked,
                "cropped": cropped,
                "not_cropped": not_cropped,
                "look_dir": (!looked.is_empty() || !cropped.is_empty())
                    .then(|| out_dir.display().to_string()),
            }),
            text,
            exit: u8::from(!never.is_empty()),
        });
    }

    let mut text = format!(
        "Played {} clips of {} ({frames} frames with the board drawn) in the theme {} on your own lift:\n",
        runs.len(),
        model.model.title,
        theme_dir.display()
    );
    for s in &all {
        let _ = writeln!(text, "  {}", line(s));
    }
    if all.is_empty() {
        let _ = writeln!(
            text,
            "Every sprite, digit and letter the theme has a picture for is the theme's in every frame played, and no body, counter or text is drawn half by the theme."
        );
    } else {
        let count = |sprite: bool, why: Why| {
            all.iter()
                .filter(|s| matches!(s.gap.what, What::Sprite { .. }) == sprite && s.gap.why == why)
                .count()
        };
        let _ = writeln!(
            text,
            "{} stretches: {} where the board draws a sprite the theme has a picture for, {} where the theme draws a body in part, {} where the board draws a figure's part no figure took, {} where the board draws a digit or letter the theme has a picture for, {} where the theme draws a counter or text in part.",
            all.len(),
            count(true, Why::Named),
            count(true, Why::Part),
            count(true, Why::Unclaimed),
            count(false, Why::Named),
            count(false, Why::Part),
        );
    }
    if !looked.is_empty() {
        let _ = writeln!(
            text,
            "Wrote {} frames to {} (the board's own picture left, the theme's right): pictures of your ROM's game, never to commit.",
            looked.len(),
            out_dir.display()
        );
    }
    text.push_str(&notes);
    let json_stretches: Vec<_> = all.iter().map(stretch_json).collect();
    Ok(Outcome {
        json: json!({
            "theme": theme_dir.display().to_string(),
            "game": model.model.name,
            "clips": runs.iter().map(|p| p.name.clone()).collect::<Vec<_>>(),
            "frames": frames,
            "stretches": json_stretches,
            "looked": looked,
            "look_dir": (!looked.is_empty()).then(|| out_dir.display().to_string()),
        }),
        text,
        exit: u8::from(!all.is_empty()),
    })
}

/// A room's picture over a box `dw` by `dh` pixels: the colour of pixel
/// (`x`, `y`) of the box, the mean of the room's own pixels under it.
fn room_pixel(room: &Rgba, x: i64, y: i64, dw: i64, dh: i64) -> [u8; 3] {
    let (rw, rh) = (i64::from(room.width), i64::from(room.height));
    let span = |v: i64, d: i64, r: i64| {
        let a = (v * r / d).clamp(0, r - 1);
        (a, ((v + 1) * r / d).clamp(a + 1, r))
    };
    let ((x0, x1), (y0, y1)) = (span(x, dw, rw), span(y, dh, rh));
    let mut sum = [0u64; 3];
    for sy in y0..y1 {
        for sx in x0..x1 {
            let c = room.get(sx as u32, sy as u32);
            for (s, v) in sum.iter_mut().zip(c) {
                *s += u64::from(v);
            }
        }
    }
    let n = ((x1 - x0) * (y1 - y0)).max(1) as u64;
    sum.map(|s| (s / n) as u8)
}

/// `--rooms`: each room the theme builds on the lift's set, painted
/// (`gp_look::paint::room`) as game frame `frame` shows it, written to
/// `out_dir` as room-SCREEN.png, with the lines of each room's rules that
/// found no cell there, which draw nothing on it.
fn rooms(
    art: &BoardArt,
    theme: &BoardTheme,
    theme_dir: &Path,
    out_dir: &Path,
    frame: u64,
) -> Result<Outcome> {
    let mut pics = gp_look::paint::Pictures::new(theme_dir);
    let mut text = String::new();
    let mut written = Vec::new();
    let mut listed = Vec::new();
    for built in &theme.rooms {
        let Some(img) = gp_look::paint::room(art, theme, built, frame, &mut pics) else {
            continue;
        };
        fs::create_dir_all(out_dir).with_context(|| format!("creating {}", out_dir.display()))?;
        let name = format!("room-{}.png", built.screen);
        fs::write(out_dir.join(&name), img.png())?;
        let room = &theme.art.rules.rooms[built.room];
        let empty: Vec<usize> = room
            .places
            .iter()
            .zip(&built.cells)
            .filter(|(_, n)| **n == 0)
            .map(|(p, _)| p.line)
            .collect();
        let _ = write!(
            text,
            "  {name}: {} rules lay pieces on {} cells",
            room.places.len(),
            built.cells.iter().sum::<usize>()
        );
        if empty.is_empty() {
            text.push('\n');
        } else {
            let lines: Vec<String> = empty.iter().map(usize::to_string).collect();
            let _ = writeln!(
                text,
                "; the rules on lines {} of art.txt find no cell of {} and draw nothing there",
                lines.join(", "),
                built.screen
            );
        }
        listed.push(json!({ "screen": built.screen, "file": name, "empty_lines": empty }));
        written.push(name);
    }
    let head = if written.is_empty() {
        format!(
            "{} builds no room on this lift's screens (no `#+ room` line names a screen the board shows, or none holds for its set)\n",
            theme_dir.display()
        )
    } else {
        format!(
            "Wrote {} rooms of {} to {} (the board's own screen left, the room right, as game frame {frame} shows it, with no bodies): pictures of your ROM's game, never to commit.\n",
            written.len(),
            theme_dir.display(),
            out_dir.display()
        )
    };
    Ok(Outcome {
        json: json!({
            "theme": theme_dir.display().to_string(),
            "frame": frame,
            "rooms": listed,
            "look_dir": (!written.is_empty()).then(|| out_dir.display().to_string()),
        }),
        text: head + &text,
        exit: 0,
    })
}

/// The board's own picture left and the theme's frame right, the boxes
/// (each a sprite or cell listed, in the board's picture's pixels) drawn
/// in red on the theme's side. The theme's pictures are read from its
/// folder once (`files`, by [`gp_present::art::Art::files`] number), and
/// each room the theme builds is painted once from its pieces as the page
/// paints it (`rooms`, by its screen's picture number;
/// [`gp_look::paint::stage`]), a flat grey only where the theme built none.
#[allow(clippy::too_many_arguments)]
fn side_by_side(
    original: &Picture,
    t: &Themed,
    theme: &BoardTheme,
    theme_dir: &Path,
    files: &mut BTreeMap<u32, Option<Rgba>>,
    rooms: &mut BTreeMap<u32, Option<Rgba>>,
    boxes: &[[i64; 4]],
) -> Rgba {
    // A piece of a room, read once into `files` as the frame's pictures are.
    let load = |files: &mut BTreeMap<u32, Option<Rgba>>, n: u32| {
        files
            .entry(n)
            .or_insert_with(|| {
                theme
                    .art
                    .files
                    .get(n as usize)
                    .and_then(|f| Rgba::load(&theme_dir.join(f)).ok())
            })
            .clone()
    };
    for d in &t.frame.draws {
        let gp_present::art::Src::Stage(l) = d.src else {
            continue;
        };
        if rooms.contains_key(&l) {
            continue;
        }
        let painted = theme.art.stage(l).map(|st| {
            let pieces: BTreeMap<u32, Rgba> = gp_look::paint::stage_pieces(st)
                .into_iter()
                .filter_map(|p| Some((p, load(files, p)?)))
                .collect();
            gp_look::paint::stage(st, &pieces)
        });
        rooms.insert(l, painted);
    }
    let [w, h] = SCREEN_SIZE;
    let mut img = Rgba::new(w * 2, h);
    let board = |p: &Picture, recolor: bool| -> Vec<Option<[u8; 4]>> {
        let mut px: Vec<Option<[u8; 4]>> = p
            .pens
            .iter()
            .map(|pen| {
                (*pen != gp_look::board::TRANSPARENT).then(|| {
                    let c = p.palette[usize::from(pen & 0x3f)];
                    [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]
                })
            })
            .collect();
        if recolor {
            for (at, c) in &p.recolor {
                if let Some(slot) = px.get_mut(*at as usize) {
                    *slot = c.map(|[r, g, b]| [r, g, b, 255]);
                }
            }
        }
        px
    };
    let paint_board = |img: &mut Rgba, px: &[Option<[u8; 4]>], dx: u32| {
        for (i, c) in px.iter().enumerate() {
            if let Some(c) = c {
                img.set(dx + i as u32 % w, i as u32 / w, *c);
            }
        }
    };
    paint_board(&mut img, &board(original, false), 0);
    let clear = t.frame.clear;
    for y in 0..h {
        for x in 0..w {
            img.set(w + x, y, [clear[0], clear[1], clear[2], 255]);
        }
    }
    let themed_board = board(&t.picture, true);
    let sub = gp_present::art::ART_SUB;
    for (k, d) in t.frame.draws.iter().enumerate() {
        if k == t.board_at {
            paint_board(&mut img, &themed_board, w);
        }
        let (x0, y0, dw, dh) = (d.x / sub, d.y / sub, d.w / sub, d.h / sub);
        if dw <= 0 || dh <= 0 {
            continue;
        }
        let clip = d
            .clip
            .map(|[cx, cy, cw, ch]| [cx / sub, cy / sub, cw / sub, ch / sub]);
        let pic = match d.src {
            gp_present::art::Src::Art(n) => files
                .entry(n)
                .or_insert_with(|| {
                    theme
                        .art
                        .files
                        .get(n as usize)
                        .and_then(|f| Rgba::load(&theme_dir.join(f)).ok())
                })
                .as_ref(),
            _ => None,
        };
        let room = match d.src {
            gp_present::art::Src::Stage(l) => rooms.get(&l).and_then(Option::as_ref),
            _ => None,
        };
        let flat = match d.src {
            gp_present::art::Src::Fill(c) => Some(c),
            gp_present::art::Src::Stage(_) if room.is_none() => Some([96, 96, 96]),
            gp_present::art::Src::Backdrop => t.frame.backdrop.map(|b| b.0),
            _ => None,
        };
        if pic.is_none() && flat.is_none() && room.is_none() {
            continue;
        }
        for ty in y0.max(0)..(y0 + dh).min(i64::from(h)) {
            for tx in x0.max(0)..(x0 + dw).min(i64::from(w)) {
                if let Some([cx, cy, cw, ch]) = clip
                    && !((cx..cx + cw).contains(&tx) && (cy..cy + ch).contains(&ty))
                {
                    continue;
                }
                let c = match (room, pic, flat) {
                    (Some(r), ..) => room_pixel(r, tx - x0, ty - y0, dw, dh),
                    (None, Some(p), _) => {
                        let mut sx = (tx - x0) * i64::from(p.width) / dw;
                        let mut sy = (ty - y0) * i64::from(p.height) / dh;
                        if d.flip_x {
                            sx = i64::from(p.width) - 1 - sx;
                        }
                        if d.flip_y {
                            sy = i64::from(p.height) - 1 - sy;
                        }
                        let c = p.get(sx as u32, sy as u32);
                        if c[3] < 128 {
                            continue;
                        }
                        [c[0], c[1], c[2]]
                    }
                    (None, None, Some(f)) => f,
                    (None, None, None) => continue,
                };
                let at = (w + tx as u32, ty as u32);
                let a = u32::from(d.alpha);
                let under = img.get(at.0, at.1);
                let mix =
                    |n: u8, o: u8| ((u32::from(n) * a + u32::from(o) * (255 - a)) / 255) as u8;
                img.set(
                    at.0,
                    at.1,
                    [
                        mix(c[0], under[0]),
                        mix(c[1], under[1]),
                        mix(c[2], under[2]),
                        255,
                    ],
                );
            }
        }
    }
    if t.board_at >= t.frame.draws.len() {
        paint_board(&mut img, &themed_board, w);
    }
    for [bx, by, bw, bh] in boxes {
        for y in *by..by + bh {
            for x in *bx..bx + bw {
                let edge = y == *by || y == by + bh - 1 || x == *bx || x == bx + bw - 1;
                if edge && (0..i64::from(w)).contains(&x) && (0..i64::from(h)).contains(&y) {
                    img.set(w + x as u32, y as u32, [255, 0, 0, 255]);
                }
            }
        }
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(body: usize, extra: Option<usize>, code: u16, flags: u8) -> Drawn {
        Drawn {
            body,
            extra,
            kind: 0,
            entry: body,
            rect: [0, 0, 32, 32],
            code,
            flags,
        }
    }

    fn gap(body: usize, code: u16, bank: u8, name: &str, why: Why) -> Gap {
        Gap {
            what: What::Sprite {
                body,
                entity: "guest".into(),
                code,
                bank,
            },
            name: name.into(),
            why,
        }
    }

    fn cell(name: &str, cell: usize, counter: Option<usize>, text: Option<usize>) -> CellDrawn {
        CellDrawn {
            name: name.into(),
            cell,
            text: text.map(|t| (t, 0)),
            counter,
            letter: None,
        }
    }

    /// A frame's gaps among its counters' digits and texts' letters: a
    /// digit the board still draws though the theme has its picture, and a
    /// digit or letter the board still draws of a counter or text the
    /// theme draws other cells of; not one the theme draws, one of a
    /// counter or text all the board's, nor a space. Each is boxed at its
    /// cell, and a room the theme builds is drawn from its painted pixels
    /// where it was a flat grey (row coverage-rooms-and-text).
    #[test]
    fn coverage_lists_the_counters_and_letters_the_board_still_draws() {
        let pics: BTreeSet<&str> = ["counter-score-1", "counter-score-2", "letter-H"].into();
        let has = |n: &str| pics.contains(n);
        let cells = [
            // The score: 1 and 2 the theme's, 0 (no picture) the board's.
            cell("counter-score-1", 34, Some(0), None),
            cell("counter-score-2", 35, Some(0), None),
            cell("counter-score-0", 36, Some(0), None),
            // Lives, all the board's: no picture, no other cell themed.
            cell("counter-lives-3", 40, Some(1), None),
            // A text: H the theme's, I and the space the board's.
            cell("letter-H", 5 * 32 + 4, None, Some(0)),
            cell("letter-x020", 5 * 32 + 5, None, Some(0)),
            cell("letter-I", 5 * 32 + 6, None, Some(0)),
            // Another text whose H the theme has, left to the board.
            cell("letter-H", 7 * 32 + 2, None, Some(1)),
        ];
        let kept = [false, true, true, true, false, true, true, true];
        let of = |c: &CellDrawn| match (c.counter, c.text) {
            (Some(0), _) => "counter score".to_owned(),
            (Some(_), _) => "counter lives".to_owned(),
            (_, t) => format!("text {}", t.unwrap().0),
        };
        let found = cell_gaps(&cells, &kept, &has, &of);
        let want = |cell: usize, of: &str, name: &str, why: Why| Gap {
            what: What::Cell {
                cell,
                of: of.into(),
            },
            name: name.into(),
            why,
        };
        let got: Vec<&Gap> = found.iter().map(|(g, _)| g).collect();
        assert_eq!(
            got,
            [
                &want(35, "counter score", "counter-score-2", Why::Named),
                &want(36, "counter score", "counter-score-0", Why::Part),
                &want(5 * 32 + 6, "text 0", "letter-I", Why::Part),
                &want(7 * 32 + 2, "text 1", "letter-H", Why::Named),
            ]
        );
        assert_eq!(found[1].1, [4 * 16, 16, 16, 16]);
        let s = stretches(
            "rooftop.l1.001",
            &[(3, vec![found[2].0.clone()]), (4, vec![found[2].0.clone()])],
        );
        assert_eq!(
            line(&s[0]),
            "rooftop.l1.001 frames 3-4: cell at column 6, row 5 (text 0): the theme draws its other cells, and has no picture letter-I"
        );
        assert_eq!(stretch_json(&s[0])["kind"], "cell");
        assert_eq!(stretch_json(&s[0])["row"], 5);
        // Nothing themed, nothing listed.
        assert!(cell_gaps(&cells, &[true; 8], &|_: &str| false, &of).is_empty());

        // A room painted at 4 of its pixels to one of the frame's: each
        // frame pixel the mean of the four under it.
        let mut room = Rgba::new(4, 2);
        for x in 0..4 {
            room.set(x, 0, [200, 0, 0, 255]);
            room.set(x, 1, [0, 0, 100, 255]);
        }
        room.set(3, 1, [0, 0, 200, 255]);
        assert_eq!(room_pixel(&room, 0, 0, 2, 1), [100, 0, 50]);
        assert_eq!(room_pixel(&room, 1, 0, 2, 1), [100, 0, 75]);
    }

    /// A frame's gaps: a sprite the board still draws though the theme has
    /// its plain or its banked name, and a sprite the board still draws of
    /// a body the theme draws another sprite of; not one the theme draws,
    /// one it has no picture for on a body all the board's, nor one it
    /// recolours. Frames with the same gap make one stretch, a frame
    /// without it ends it (row theme-coverage-over-clips).
    #[test]
    fn coverage_lists_what_the_board_still_draws_as_stretches() {
        let kinds = ["guest".to_owned()];
        let pics: BTreeSet<&str> =
            ["sprite-guest-10", "sprite-guest-20@2", "sprite-guest-30"].into();
        let recolors: BTreeSet<&str> = ["sprite-guest-41"].into();
        let has = |n: &str| pics.contains(n);
        let rec = |n: &str| recolors.contains(n);
        let frame = [
            // Body 0: its own sprite the theme draws, its other sprite (no
            // picture) the board's: drawn in part.
            drawn(0, None, 0x30, 0),
            drawn(0, Some(0), 0x31, 0),
            // Body 1: the theme has its plain name, the board draws it.
            drawn(1, None, 0x10, 1),
            // Body 2: the theme has its name in bank 2 only.
            drawn(2, None, 0x20, 2),
            // Body 3: in bank 1, which the theme has no picture of; all the
            // board's.
            drawn(3, None, 0x20, 1),
            // Body 4: the theme draws one, recolours the other.
            drawn(4, None, 0x30, 0),
            drawn(4, Some(0), 0x41, 0),
        ];
        let kept = [false, true, true, true, true, false, true];
        let found: Vec<Gap> = gaps(&frame, &kept, &kinds, &has, &rec, &|_: &str| false)
            .into_iter()
            .map(|(g, _)| g)
            .collect();
        assert_eq!(
            found,
            [
                gap(0, 0x31, 0, "sprite-guest-31", Why::Part),
                gap(1, 0x10, 1, "sprite-guest-10", Why::Named),
                gap(2, 0x20, 2, "sprite-guest-20@2", Why::Named),
            ]
        );
        // With every sprite the theme has a picture for the theme's, and
        // body 0 all the theme's, nothing.
        let all_themed = [false, false, false, false, true];
        assert!(
            gaps(&frame[..5], &all_themed, &kinds, &has, &rec, &|_: &str| {
                false
            })
            .is_empty()
        );
        // A figure's part (what a claim finds) the board still draws is
        // listed as unclaimed; one a figure took is not kept, so not listed.
        let part = |n: &str| n == "sprite-guest-41";
        let found: Vec<Gap> = gaps(&frame, &kept, &kinds, &has, &|_: &str| false, &part)
            .into_iter()
            .map(|(g, _)| g)
            .collect();
        assert!(
            found.contains(&gap(4, 0x41, 0, "sprite-guest-41", Why::Unclaimed)),
            "{found:?}"
        );
        let mut taken = kept;
        taken[6] = false;
        let found: Vec<Gap> = gaps(&frame, &taken, &kinds, &has, &|_: &str| false, &part)
            .into_iter()
            .map(|(g, _)| g)
            .collect();
        assert!(!found.iter().any(|g| g.why == Why::Unclaimed), "{found:?}");

        let a = gap(1, 0x10, 1, "sprite-guest-10", Why::Named);
        let b = gap(0, 0x31, 0, "sprite-guest-31", Why::Part);
        let frames = [
            (0, vec![a.clone()]),
            (1, vec![a.clone(), b.clone()]),
            (2, vec![a.clone(), b.clone()]),
            (3, vec![]),
            (4, vec![a.clone()]),
        ];
        let s = stretches("rooftop.l1.001", &frames);
        let got: Vec<(u64, u64, &Gap)> = s.iter().map(|s| (s.first, s.last, &s.gap)).collect();
        assert_eq!(got, [(0, 2, &a), (1, 2, &b), (4, 4, &a)]);
        assert_eq!(
            line(&s[0]),
            "rooftop.l1.001 frames 0-2: body 1 (guest), code 10, bank 1: the theme has sprite-guest-10, but the board draws it"
        );
        assert!(line(&s[2]).starts_with("rooftop.l1.001 frame 4: "));
        assert_eq!(frame_range("5-9").unwrap(), (5, 9));
        assert_eq!(frame_range("7").unwrap(), (7, 7));
        assert!(frame_range("9-5").is_err());
    }

    fn picture(drawn: Vec<Drawn>, screen: Option<&str>, cells: &[(&str, usize)]) -> Picture {
        Picture {
            pens: Vec::new(),
            palette: [0; 64],
            drawn,
            screen: screen.map(str::to_owned),
            stage: None,
            cells: cells
                .iter()
                .map(|(n, c)| gp_look::board::CellDrawn {
                    name: (*n).to_owned(),
                    cell: *c,
                    text: None,
                    counter: Some(0),
                    letter: None,
                })
                .collect(),
            recolor: Vec::new(),
        }
    }

    fn at(body: usize, code: u16, flags: u8, x: i64, y: i64) -> Drawn {
        Drawn {
            rect: [x, y, 32, 32],
            ..drawn(body, None, code, flags)
        }
    }

    /// --shows NAME: of a clip's frames, those that draw the picture and
    /// no others, each with its place; a banked name only in its bank, a
    /// screen over the whole picture, a counter's cell at its cell; frames
    /// with it at one place make one run (row coverage-shows-a-picture).
    #[test]
    fn shows_lists_the_frames_a_picture_is_in() {
        let kinds = ["guest".to_owned()];
        let frames = [
            picture(vec![at(0, 0x10, 0, 40, 96)], Some("screen_saloon"), &[]),
            picture(vec![at(0, 0x10, 0, 40, 96)], Some("screen_saloon"), &[]),
            picture(
                vec![at(0, 0x11, 0, 40, 96), at(1, 0x10, 1, 200, 96)],
                Some("screen_saloon"),
                &[("counter-score-7", 33)],
            ),
            picture(vec![at(0, 0x11, 0, 48, 96)], None, &[]),
            picture(vec![at(0, 0x10, 2, 56, 96)], Some("screen_title"), &[]),
        ];
        let find = |wanted: &[&str]| -> Vec<FrameShown> {
            let wanted: Vec<String> = wanted.iter().map(|s| (*s).to_owned()).collect();
            frames
                .iter()
                .enumerate()
                .map(|(f, p)| (f as u64, pictures_shown(p, &kinds, &wanted)))
                .filter(|(_, s)| !s.is_empty())
                .collect()
        };
        let frames_of =
            |found: &[FrameShown]| -> Vec<u64> { found.iter().map(|(f, _)| *f).collect() };

        // The plain name: every frame with code 10 in any bank, at its place.
        let plain = find(&["sprite-guest-10"]);
        assert_eq!(frames_of(&plain), [0, 1, 2, 4]);
        assert_eq!(
            plain[2].1,
            [("sprite-guest-10".to_owned(), [200, 96, 32, 32])]
        );
        // A banked name: only where it is drawn in that bank.
        assert_eq!(frames_of(&find(&["sprite-guest-10@2"])), [4]);
        // A code no frame draws, and a name of nothing: no frames.
        assert!(find(&["sprite-guest-12", "sprite-other-10"]).is_empty());
        // A screen by its slot, over the whole picture; a counter's cell.
        let screen = find(&["screen_saloon"]);
        assert_eq!(frames_of(&screen), [0, 1, 2]);
        let [w, h] = SCREEN_SIZE.map(i64::from);
        assert_eq!(screen[0].1[0].1, [0, 0, w, h]);
        let cell = find(&["counter-score-7"]);
        assert_eq!(frames_of(&cell), [2]);
        assert_eq!(cell[0].1[0].1, [16, 16, 16, 16]);
        // Two names asked: a frame with either.
        assert_eq!(
            frames_of(&find(&["sprite-guest-11", "screen_title"])),
            [2, 3, 4]
        );

        // As runs: the same place on following frames is one, a move or a
        // frame without it starts another.
        let runs = showings(
            "rooftop.l1.001",
            &find(&["sprite-guest-10", "sprite-guest-11"]),
        );
        let got: Vec<(u64, u64, &str, i64)> = runs
            .iter()
            .map(|s| (s.first, s.last, s.name.as_str(), s.rect[0]))
            .collect();
        assert_eq!(
            got,
            [
                (0, 1, "sprite-guest-10", 40),
                (2, 2, "sprite-guest-10", 200),
                (2, 2, "sprite-guest-11", 40),
                (3, 3, "sprite-guest-11", 48),
                (4, 4, "sprite-guest-10", 56),
            ]
        );
        assert_eq!(
            showing_line(&runs[0]),
            "rooftop.l1.001 frames 0-1: sprite-guest-10 at 40,96 (32x32)"
        );

        // --crop: the surroundings of the place, the board's beside the
        // theme's, enlarged; a place off the screen has none.
        let mut full = Rgba::new(w as u32 * 2, h as u32);
        full.set(50, 100, [9, 9, 9, 255]);
        full.set(w as u32 + 50, 100, [7, 7, 7, 255]);
        let c = crop(&full, [40, 96, 32, 32]).expect("on the screen");
        let side = (32 + 2 * CROP_MARGIN) as u32;
        assert_eq!(
            (c.width, c.height),
            ((side * 2 + 2) * CROP_SCALE, side * CROP_SCALE)
        );
        let (ox, oy) = (
            (50 - 40 + CROP_MARGIN) as u32,
            (100 - 96 + CROP_MARGIN) as u32,
        );
        assert_eq!(c.get(ox * CROP_SCALE, oy * CROP_SCALE), [9, 9, 9, 255]);
        assert_eq!(
            c.get((side + 2 + ox) * CROP_SCALE + 3, oy * CROP_SCALE + 3),
            [7, 7, 7, 255]
        );
        assert!(crop(&full, [-100, -100, 32, 32]).is_none());
    }
}
