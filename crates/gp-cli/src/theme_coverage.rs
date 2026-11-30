//! `gp theme look coverage`: what of an arcade game's board a large-art
//! theme leaves to the board though it has a picture for it. It plays the
//! game's corpus clips natively on the person's own lift, draws each frame
//! as the page does (`gp_look::board::BoardArt::themed_lagged`, its
//! sprites a frame late), and lists, frame by frame, each sprite the board
//! still draws whose name the theme draws a picture by (plain or in its
//! colour bank, `NAME@BANK`), and each sprite the board still draws of a
//! body the theme draws only in part. The frames come together as
//! stretches, a clip's run of frames with the same sprite of the same
//! body, and any stretch exits 1: a theme change is checked with no person
//! watching, and the loop can file the fix from the list (row
//! theme-coverage-over-clips). With --look A-B it writes those frames of
//! each clip as the board's own picture beside the theme's, the sprites
//! listed boxed in red, outside any repo. With --shows PICTURE it answers
//! which frames draw that picture instead (row coverage-shows-a-picture):
//! the clip, frames and place of each, --look writing only those frames,
//! and --crop each one's surroundings, the board's beside the theme's,
//! enlarged.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use clap::Args;
use gp_evidence::Paths;
use gp_look::board::{
    BoardArt, BoardTheme, CELL_SIZE, Drawn, Picture, SCREEN_SIZE, Themed, banked_sprite_name,
    sprite_name,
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
    /// theme's, the sprites listed boxed in red.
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
    /// The folder --look and --crop write (default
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
}

impl Why {
    fn word(self) -> &'static str {
        match self {
            Why::Named => "named",
            Why::Part => "part",
        }
    }
}

/// A sprite of a frame the board still draws that the theme should: its
/// body, entity, picture code and colour bank (the flags' low two bits),
/// and the name the theme has a picture by (`Named`) or the plain name it
/// has none by (`Part`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Gap {
    pub body: usize,
    pub entity: String,
    pub code: u16,
    pub bank: u8,
    pub name: String,
    pub why: Why,
}

/// The frame's gaps, each with its sprite's box in the board's picture:
/// of the sprites `drawn` (by `kept`, whether the board still draws each),
/// each kept one whose banked or plain name `has_pic` gives, and each kept
/// one of a body the theme draws another sprite of, unless the theme
/// recolours it (`recolored`, a `#+ recolor` on its name: the theme's own
/// colours on the board's sprite, a hand on the theme's mug).
pub(crate) fn gaps(
    drawn: &[Drawn],
    kept: &[bool],
    kinds: &[String],
    has_pic: &dyn Fn(&str) -> bool,
    recolored: &dyn Fn(&str) -> bool,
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
        let bank = d.flags & 3;
        let banked = format!("{plain}@{bank}");
        let (name, why) = if has_pic(&banked) {
            (banked, Why::Named)
        } else if has_pic(&plain) {
            (plain, Why::Named)
        } else if themed.contains(&d.body) && !recolored(&banked) && !recolored(&plain) {
            (plain, Why::Part)
        } else {
            continue;
        };
        out.push((
            Gap {
                body: d.body,
                entity,
                code: d.code,
                bank,
                name,
                why,
            },
            d.rect,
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
    let what = match g.why {
        Why::Named => format!("the theme has {}, but the board draws it", g.name),
        Why::Part => format!(
            "the theme draws the body in part, and has no picture {} (or {}@{})",
            g.name, g.name, g.bank
        ),
    };
    format!(
        "{} {frames}: body {} ({}), code {:02x}, bank {}: {what}",
        s.clip, g.body, g.entity, g.code, g.bank
    )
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
fn theme_folder(arg: &Path, game_dir: &Path) -> Result<PathBuf> {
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
    if (look.is_some() || a.crop)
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
    let recolors: BTreeSet<String> = probe
        .art
        .rules
        .recolor
        .iter()
        .map(|r| r.build.clone())
        .collect();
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
            let found = gaps(
                &t.picture.drawn,
                &t.kept,
                &kinds,
                &|n: &str| pics.contains(n),
                &|n: &str| recolors.contains(n),
            );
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
                        let img =
                            side_by_side(&original, &t, &theme, &theme_dir, &mut files, &boxes);
                        let name = format!("{}-{at:05}.png", play.name);
                        fs::write(out_dir.join(&name), img.png())?;
                        looked.push(name);
                    }
                    if crop_here {
                        let img = side_by_side(&original, &t, &theme, &theme_dir, &mut files, &[]);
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
            "Every sprite the theme has a picture for is the theme's in every frame played, and no body is drawn half by the theme."
        );
    } else {
        let named = all.iter().filter(|s| s.gap.why == Why::Named).count();
        let _ = writeln!(
            text,
            "{} stretches: {named} where the board draws a sprite the theme has a picture for, {} where the theme draws a body in part.",
            all.len(),
            all.len() - named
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
    let json_stretches: Vec<_> = all
        .iter()
        .map(|s| {
            json!({
                "clip": s.clip,
                "first": s.first,
                "last": s.last,
                "body": s.gap.body,
                "entity": s.gap.entity,
                "code": format!("{:02x}", s.gap.code),
                "bank": s.gap.bank,
                "name": s.gap.name,
                "why": s.gap.why.word(),
            })
        })
        .collect();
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

/// The board's own picture left and the theme's frame right, the boxes
/// (each a sprite listed, in the board's picture's pixels) drawn in red on
/// the theme's side. The theme's pictures are read from its folder once
/// (`files`, by [`gp_present::art::Art::files`] number); a room the theme
/// builds is a flat grey here, since the page puts rooms together.
fn side_by_side(
    original: &Picture,
    t: &Themed,
    theme: &BoardTheme,
    theme_dir: &Path,
    files: &mut BTreeMap<u32, Option<Rgba>>,
    boxes: &[[i64; 4]],
) -> Rgba {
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
        let flat = match d.src {
            gp_present::art::Src::Fill(c) => Some(c),
            gp_present::art::Src::Stage(_) => Some([96, 96, 96]),
            gp_present::art::Src::Backdrop => t.frame.backdrop.map(|b| b.0),
            _ => None,
        };
        if pic.is_none() && flat.is_none() {
            continue;
        }
        for ty in y0.max(0)..(y0 + dh).min(i64::from(h)) {
            for tx in x0.max(0)..(x0 + dw).min(i64::from(w)) {
                if let Some([cx, cy, cw, ch]) = clip
                    && !((cx..cx + cw).contains(&tx) && (cy..cy + ch).contains(&ty))
                {
                    continue;
                }
                let c = match (pic, flat) {
                    (Some(p), _) => {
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
                    (None, Some(f)) => f,
                    (None, None) => continue,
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
            body,
            entity: "guest".into(),
            code,
            bank,
            name: name.into(),
            why,
        }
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
        let found: Vec<Gap> = gaps(&frame, &kept, &kinds, &has, &rec)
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
        assert!(gaps(&frame[..5], &all_themed, &kinds, &has, &rec).is_empty());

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
