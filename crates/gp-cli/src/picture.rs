//! `gp picture GAME --run RUN`: the picture-gap detector. Every clip of a
//! game's corpus is made again into the run (as `gp corpus score` makes
//! them) and played in lockstep, and on each compared frame the screen
//! measure's boxes (gp_interp::screen) are put down to a cause by what is on
//! screen there: the model's bodies and their looks, the original's sprite
//! table, the level's cells and the HUD. The causes are grouped, and each
//! group says its clips, frames and pixels and an example clip and frame.
//!
//! It also gives the corpus's fidelity as `gp corpus score` counts it (each
//! clip's frames together), with every clip scored again by this build, the
//! screen measure's frames the same, and each clip's behaviour, so a change
//! to the picture can be checked to leave behaviour alone. It never writes
//! the corpus or the model.
//!
//! Everything is whole numbers and the clips are taken in ID order, so the
//! same corpus, model and build give the same table.
//!
//! Ported from game-printer's picture.rs. What gameprinter's layout
//! changed: the clips are a game's corpus made into a `gp corpus score`
//! run folder (`$GP_HOME/capture/RUN`), not an old capture run; the model
//! runs through [`crate::hosted::Source`]; the original through
//! [`OriginalRuntime`]. The old fidelity score's parts (behaviour,
//! coverage, picture) aren't in gameprinter, so the fidelity is the corpus
//! score's. An arcade original has no sprite table the tools read yet, so
//! its boxes are put down to causes without one (milestone 3's sprite
//! mask comes later).

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::sync::Arc;

use anyhow::Result;
use clap::Args;
use serde::Serialize;
use serde_json::{Value, json};

use gp_interp::lockstep::Screens;
use gp_interp::scenario::{Outcome as Ran, Scenario};
use gp_interp::screen::{self, Options, Region};
use gp_present::raster::Frame;
use gp_sim::spec::Tile;

use crate::Outcome;
use crate::hosted::{Model, Source};
use crate::original::OriginalRuntime;
use crate::screen::{Art, Probe};

#[derive(Args)]
pub struct PictureArgs {
    /// The game's package folder (games/mosshop), with its corpus plan.
    pub game: std::path::PathBuf,
    /// The run's name, as `gp corpus score --run` takes it: its starts are
    /// kept under $GP_HOME/capture/RUN.
    #[arg(long)]
    pub run: String,
    /// The game's built module. Needed for a model with hooks.
    #[arg(long)]
    pub module: Option<std::path::PathBuf>,
    /// The model to play; by default the game's own.
    #[arg(long)]
    pub model: Option<std::path::PathBuf>,
    /// The model's lifted assets (default: $GP_HOME/work/assets/SOURCE,
    /// lifted there first if missing).
    #[arg(long)]
    pub assets: Option<std::path::PathBuf>,
    /// The ROM; by default the one in $GP_ROM_DIR the package names.
    #[arg(long)]
    pub rom: Option<std::path::PathBuf>,
    /// Only this clip: a corpus clip's ID, or a mechanic session's clip as
    /// SESSION:N, the form `gp clip score` takes (played from power-on to
    /// its start, its start state checked).
    #[arg(long)]
    pub clip: Option<String>,
    /// Details printed per group.
    #[arg(long, default_value_t = 4)]
    pub top: usize,
    /// With `--clip`: write these compared frames (by the frame numbers
    /// the report gives, comma-separated, `A-B` for a range) as PNGs into
    /// `--shots-dir`, the original, the model and the pixels that differ
    /// side by side, each at 2x.
    #[arg(long, requires = "clip", requires = "shots_dir")]
    pub shots: Option<String>,
    /// The folder `--shots` writes, outside any git work tree.
    #[arg(long)]
    pub shots_dir: Option<std::path::PathBuf>,
    /// With `--clip`: write every compared frame's sprites here, a JSON
    /// line a frame: the original's (board sprite code and box) and the
    /// model's (body kind and box), the original's sprites no model body
    /// or sprite pixel covers (`missing`) and the model's bodies over no
    /// original sprite (`extra`). The report then lists the runs of frames
    /// with either, so a gap shows whatever pictures the model is drawn in.
    #[arg(long, requires = "clip")]
    pub sprites: Option<std::path::PathBuf>,
    /// Add each gap the check finds to the game's quest log as a row of
    /// its own (`gp mechanic propose`): every cause but flicker seen on at
    /// least 2 frames, the `--top` of each group, status next, with the
    /// clip and frame it was seen on. A row the quest log has gets each
    /// clip it doesn't name yet added to its note, and goes back to next
    /// if it was done.
    #[arg(long)]
    pub propose: bool,
    /// With `--propose`: the scoreboard line the clip is measured for, said
    /// in each row's note as where it came from (gp serve's finder,
    /// crate::scoreboard::find_work, passes it).
    #[arg(long, requires = "propose")]
    pub line: Option<String>,
    /// Each compared frame's pixels apart, kept in the JSON as `apart`
    /// (frame, sprites, background): what an approved look is locked to
    /// (crate::approved). Not a flag: `gp clip check` and `gp mechanic approve`
    /// set it.
    #[arg(skip)]
    pub apart: bool,
}

/// The gaps `--propose` makes rows of: each group's details by how many
/// clips and frames show them, flicker and one-frame gaps left out, at most
/// `top` of a group. Each is (row, what, from, the clips it is seen in),
/// from naming the scoreboard line when one is given.
fn proposals(
    run: &str,
    line: Option<&str>,
    details: &BTreeMap<(&'static str, String), Tally>,
    top: usize,
) -> Vec<Gap> {
    let on = line.map_or(String::new(), |l| format!("scoreboard line {l}: "));
    let mut by: BTreeMap<&'static str, Vec<(&String, &Tally)>> = BTreeMap::new();
    for ((g, d), t) in details {
        if *g != "flicker" && t.frames >= 2 {
            by.entry(g).or_default().push((d, t));
        }
    }
    let mut out = Vec::new();
    for (g, mut ds) in by {
        ds.sort_by_key(|(d, t)| {
            (
                std::cmp::Reverse(t.clips.len()),
                std::cmp::Reverse(t.frames),
                (*d).clone(),
            )
        });
        for (d, t) in ds.into_iter().take(top) {
            let row = format!(
                "picture-{}",
                crate::mechanic::propose::slug(&format!("{g} {d}"), 52)
            );
            let what = format!(
                "the picture differs, {g}: {d} ({} clips, {} frames)",
                t.clips.len(),
                t.frames
            );
            let from = match &t.example {
                Some((c, f, l, r)) => format!(
                    "{on}gp picture --run {run}, {c} frame {f}, {l} at {}, {} {}x{}",
                    r[0], r[1], r[2], r[3]
                ),
                None => format!("{on}gp picture --run {run}"),
            };
            out.push(Gap {
                row,
                what,
                from,
                clips: t.clips.iter().cloned().collect(),
                frames: t.frames,
                shows: t
                    .example
                    .as_ref()
                    .map(|(c, f, l, _)| (c.clone(), *f, t.example_to.max(*f), *l)),
            });
        }
    }
    out
}

/// A gap `--propose` makes a row of: its name, what and from, the clips
/// it is seen in, the frames it covers (its tally's), and the example
/// clip's frames with it and the layer (sprites or background, the
/// scoreboard's column for it).
#[derive(Debug, PartialEq)]
struct Gap {
    row: String,
    what: String,
    from: String,
    clips: Vec<String>,
    frames: u64,
    shows: Option<(String, u64, u64, &'static str)>,
}

/// Each compared frame's pixels apart: the frame from the clip's start,
/// the sprites' distance and the background's (gp_interp::screen).
pub(crate) type Apart = Vec<[u64; 3]>;

/// What a clip's lockstep gives: its boxes' causes, with `--sprites` its
/// frames' sprites, and with `apart` each frame's pixels apart.
type ClipWatched = crate::scenario::Watched<(Vec<Found>, Option<Vec<SpriteLine>>, Option<Apart>)>;

/// One frame's line of `--sprites`.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct SpriteLine {
    frame: u64,
    /// The original's shown sprites: code and box.
    original: Vec<(u16, [i64; 4])>,
    /// The model's bodies: kind and box.
    model: Vec<(String, [i64; 4])>,
    missing: Vec<(u16, [i64; 4])>,
    extra: Vec<(String, [i64; 4])>,
}

/// The original's sprites against the model's on one frame. A sprite is
/// shown when it has sprite pixels on its own frame. On a level with board
/// art the model's side is the board's own entries (`board`), matched code
/// for code within 4 pixels: a sprite is missing when the model draws no
/// entry of its code near it, and an entry is extra the other way round,
/// so a wrong picture shows. Otherwise the model's side is its bodies: a
/// sprite is missing when no body overlaps it and the model's frame has no
/// sprite pixel in its box, and a body is extra the other way round.
fn sprite_line(
    frame: u64,
    o: &Frame,
    m: &Frame,
    sprites: &[Oam],
    bodies: &[Drawn],
    board: Option<&[(u16, [i64; 4])]>,
) -> SpriteLine {
    let shown: Vec<&Oam> = sprites
        .iter()
        .filter(|s| sprite_pixels(o, s.rect) > 0)
        .collect();
    let original: Vec<(u16, [i64; 4])> = shown.iter().map(|s| (s.tile, s.rect)).collect();
    // On board art, the board's own entries: matched code for code within
    // a few pixels of the sprite's place (a wrapped sprite's pieces share
    // it), so a wrong picture shows as well as a missing one.
    if let Some(board) = board {
        let near = |a: [i64; 4], b: [i64; 4]| (a[0] - b[0]).abs() <= 4 && (a[1] - b[1]).abs() <= 4;
        let model: Vec<(String, [i64; 4])> = board
            .iter()
            .filter(|(_, r)| sprite_pixels(m, *r) > 0)
            .map(|(c, r)| (format!("{c:03x}"), *r))
            .collect();
        let missing = shown
            .iter()
            .filter(|s| {
                !board
                    .iter()
                    .any(|(mc, mr)| *mc == s.tile && near(*mr, s.place))
            })
            .map(|s| (s.tile, s.rect))
            .collect();
        let extra = model
            .iter()
            .filter(|(c, r)| {
                !shown
                    .iter()
                    .any(|s| &format!("{:03x}", s.tile) == c && near(s.place, *r))
            })
            .cloned()
            .collect();
        return SpriteLine {
            frame,
            original,
            model,
            missing,
            extra,
        };
    }
    let model: Vec<(String, [i64; 4])> = bodies
        .iter()
        .filter(|b| !b.behind && sprite_pixels(m, b.rect) > 0)
        .map(|b| (b.kind.clone(), b.rect))
        .collect();
    let missing = original
        .iter()
        .filter(|(_, r)| {
            model.iter().all(|(_, b)| overlap(*r, *b) == 0) && sprite_pixels(m, *r) == 0
        })
        .cloned()
        .collect();
    let extra = model
        .iter()
        .filter(|(_, b)| {
            original.iter().all(|(_, r)| overlap(*r, *b) == 0) && sprite_pixels(o, *b) == 0
        })
        .cloned()
        .collect();
    SpriteLine {
        frame,
        original,
        model,
        missing,
        extra,
    }
}

/// Whether a run of `--sprites` gaps (lines `i` to `j`) is the model a
/// frame apart from the original, in any game (GitHub issue 289, issue
/// 42): 1 when on each of its frames the model's sprites are where the
/// original's were the frame before, and not where they are now (a
/// frame behind, as a hook that makes up for the board's sprite lag on
/// top of gp's own draws), -1 the other way (a frame ahead). Sprites are
/// matched by place, within 4 pixels, one for one. A frame whose
/// neighbour was not compared is passed over. None when the run isn't,
/// or no frame of it could be held to its neighbour.
fn frame_shift(lines: &[SpriteLine], i: usize, j: usize) -> Option<i64> {
    let same = |m: &[(String, [i64; 4])], o: &[(u16, [i64; 4])]| {
        let near = |a: [i64; 4], b: [i64; 4]| (a[0] - b[0]).abs() <= 4 && (a[1] - b[1]).abs() <= 4;
        if m.len() != o.len() || m.is_empty() {
            return false;
        }
        let mut used = vec![false; o.len()];
        m.iter().all(|(_, mr)| {
            let at = (0..o.len()).find(|&k| !used[k] && near(*mr, o[k].1));
            at.inspect(|&k| used[k] = true).is_some()
        })
    };
    let line = |k: usize, d: i64| {
        let n = k.checked_add_signed(d as isize)?;
        lines
            .get(n)
            .filter(|l| l.frame == lines[k].frame.wrapping_add_signed(d))
    };
    [1i64, -1].into_iter().find(|&d| {
        let held: Vec<bool> = (i..=j)
            .filter_map(|k| {
                let o = line(k, -d)?;
                Some(
                    !same(&lines[k].model, &lines[k].original)
                        && same(&lines[k].model, &o.original),
                )
            })
            .collect();
        !held.is_empty() && held.iter().all(|h| *h)
    })
}

/// The runs of `--sprites` frames with a missing or an extra sprite, as
/// report lines: the frames, how many each side shows and an example of
/// each kind of gap.
fn sprite_runs(lines: &[SpriteLine]) -> Vec<String> {
    let key = |l: &SpriteLine| {
        let mut m: Vec<u16> = l.missing.iter().map(|x| x.0).collect();
        m.sort_unstable();
        m.dedup();
        let mut e: Vec<String> = l.extra.iter().map(|x| x.0.clone()).collect();
        e.sort();
        e.dedup();
        (m, e)
    };
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let l = &lines[i];
        if l.missing.is_empty() && l.extra.is_empty() {
            i += 1;
            continue;
        }
        let k = key(l);
        let mut j = i;
        while j + 1 < lines.len()
            && lines[j + 1].frame == lines[j].frame + 1
            && key(&lines[j + 1]) == k
        {
            j += 1;
        }
        let (a, b) = (&lines[i], &lines[j]);
        let mut s = format!(
            "  frames {} to {}: the original shows {} sprites, the model {} bodies",
            a.frame,
            b.frame,
            a.original.len(),
            a.model.len()
        );
        if let Some((_, r)) = a.missing.first() {
            let codes: Vec<String> = k.0.iter().map(|c| format!("{c:03x}")).collect();
            let _ = write!(
                s,
                "; missing from the model: {} sprites (codes {}), the first at {}, {}",
                a.missing.len(),
                codes.join(" "),
                r[0],
                r[1]
            );
        }
        if let Some((_, r)) = a.extra.first() {
            let _ = write!(
                s,
                "; drawn by the model only: {} ({}), the first at {}, {}",
                a.extra.len(),
                k.1.join(", "),
                r[0],
                r[1]
            );
        }
        match frame_shift(lines, i, j) {
            Some(1) => s.push_str(
                "; the model's sprites are the original's of the frame before: drawn a frame behind (a hook that makes up for the board's sprite lag by hand, which gp already draws?)",
            ),
            Some(_) => s.push_str(
                "; the model's sprites are the original's of the frame after: drawn a frame ahead (a sprite lag the board has and the model does not?)",
            ),
            None => {}
        }
        out.push(s);
        i = j + 1;
    }
    out
}

/// The frame numbers `--shots` names: `12,40-45`.
fn shot_frames(list: &str) -> Result<BTreeSet<u64>> {
    let mut out = BTreeSet::new();
    for part in list.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        match part.split_once('-') {
            Some((a, b)) => out.extend(a.trim().parse::<u64>()?..=b.trim().parse::<u64>()?),
            None => {
                out.insert(part.parse::<u64>()?);
            }
        }
    }
    Ok(out)
}

/// The original, the model and the pixels that differ (white), side by
/// side at 2x, as a PNG at `to`.
fn write_shot(to: &std::path::Path, o: &Frame, m: &Frame) -> Result<()> {
    let (w, h) = (o.w.min(m.w) as usize, o.h.min(m.h) as usize);
    let (sw, sh) = (w * 3 * 2 + 8, h * 2);
    let mut px = vec![48u8; sw * sh * 3];
    let mut put = |x: usize, y: usize, c: [u8; 3]| {
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let i = ((y * 2 + dy) * sw + x * 2 + dx) * 3;
            px[i..i + 3].copy_from_slice(&c);
        }
    };
    for y in 0..h {
        for x in 0..w {
            let a = o.rgb[y * o.w as usize + x];
            let b = m.rgb[y * m.w as usize + x];
            put(x, y, a);
            put(x + w + 2, y, b);
            put(
                x + 2 * w + 4,
                y,
                if a == b { [0, 0, 0] } else { [255, 255, 255] },
            );
        }
    }
    let mut enc = png::Encoder::new(std::fs::File::create(to)?, sw as u32, sh as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()?.write_image_data(&px)?;
    Ok(())
}

/// The causes a box is put down to, in the order they are tried.
pub(crate) const GROUPS: [&str; 11] = [
    "fallback box (no sprite)",
    "animation frame or flip",
    "palette or color step",
    "HUD",
    "background tiles",
    "draw order and priority",
    "scroll offset",
    "drawn in one game only",
    "flicker",
    "placed elsewhere",
    "other",
];

/// One body as the model drew it on a frame.
#[derive(Debug, Clone)]
struct Drawn {
    kind: String,
    /// Left, top, width, height on the screen.
    rect: [i64; 4],
    /// Its look is a plain box: the kind (in its state) has no sprite.
    fallback: bool,
    /// Drawn behind the level's picture.
    behind: bool,
}

/// What the model showed on one frame, beside its picture.
#[derive(Debug, Clone, Default)]
struct Shown {
    /// The model's frame from the clip's start.
    frame: u64,
    bodies: Vec<Drawn>,
    camera: [i64; 2],
    /// The level picture's masks of cycling colors.
    tints: Vec<u32>,
    level: String,
    clear: [u8; 3],
    /// The original's backdrop color on the frame.
    backdrop: [u8; 3],
    /// Cells in view of a kind a game changes (blocks, bricks, coins), or
    /// changed: screen rect, the level's kind, the kind now.
    cells: Vec<([i64; 4], Tile, Tile)>,
    /// On a level with board art, the board's sprite entries the model's
    /// picture draws: picture code and box.
    board: Option<Vec<(u16, [i64; 4])>>,
}

/// One box put down to a cause.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Found {
    pub group: &'static str,
    pub detail: String,
    pub frame: u64,
    pub layer: &'static str,
    pub rect: [i64; 4],
    pub pixels: u64,
}

/// What the detector needs of the model, the same for every clip.
#[derive(Debug, Clone, Default)]
pub(crate) struct Looks {
    /// By the spec's kinds, then the state: whether the look is a box.
    fallback: Vec<Vec<bool>>,
    /// The HUD's bottom edge on the screen, in pixels.
    hud_bottom: i64,
}

impl Looks {
    pub(crate) fn of(model: &gp_model::Model, spec: &gp_sim::Spec) -> Self {
        let fallback = spec
            .kinds
            .iter()
            .map(|k| {
                let Some(e) = model.entities.get(&k.name) else {
                    return vec![true];
                };
                match &k.machine {
                    Some(m) => m
                        .states
                        .iter()
                        .map(|s| {
                            e.in_state(&s.name)
                                .map_or(e.core.sprite.is_none(), |e| e.core.sprite.is_none())
                        })
                        .collect(),
                    None => vec![e.core.sprite.is_none()],
                }
            })
            .collect();
        let hud_bottom = model
            .present
            .as_ref()
            .and_then(|p| p.hud.as_ref())
            .and_then(|h| h.size)
            .map_or(0, |s| i64::from(s[1]) * 8);
        Looks {
            fallback,
            hud_bottom,
        }
    }
}

/// The screen measure's screens for a lockstep, watched: each compared
/// frame's boxes put down to causes.
pub(crate) struct Watch {
    probe: Probe,
    looks: Arc<Looks>,
    lag: usize,
    shown: VecDeque<Shown>,
    steps: u64,
    /// The original's sprite pixels on the frame before.
    before: Option<Vec<bool>>,
    pub(crate) found: Vec<Found>,
    /// `--shots`: the frames to write and the folder.
    shots: Option<(BTreeSet<u64>, std::path::PathBuf)>,
    /// `--sprites`: each compared frame's sprites, kept when asked.
    pub(crate) sprites: Option<Vec<SpriteLine>>,
    /// Each compared frame's pixels apart, kept when asked.
    pub(crate) apart: Option<Apart>,
    color: u8,
}

impl Watch {
    pub(crate) fn new(art: Arc<Art>, looks: Arc<Looks>) -> Self {
        // The platform's own measure, as the corpus score's: an arcade
        // board's picture isn't behind its RAM (lag 0), a NES's is.
        let opts = if art.on_board() {
            crate::screen::options_for(crate::original::Platform::Arcade)
        } else {
            crate::screen::nes_options()
        };
        Watch {
            probe: Probe::new(art, opts),
            looks,
            lag: usize::from(opts.lag),
            shown: VecDeque::new(),
            steps: 0,
            before: None,
            found: Vec::new(),
            shots: None,
            sprites: None,
            apart: None,
            color: opts.color,
        }
    }

    fn shown_now(&mut self, model: &Model) -> Shown {
        // The world the model's picture draws (its sprites a frame late on
        // a board), so the boxes are those of the picture.
        let lagged = self.probe.shown_world(model);
        let w = lagged.as_ref().unwrap_or(model.world());
        let art = self.probe.art();
        let scene = self.probe.scene_of(model, w);
        let spec = model.spec();
        let [cx, cy] = scene.camera;
        let mut bodies = Vec::new();
        for (i, d) in scene.bodies.iter().enumerate() {
            let (Some(d), Some(b)) = (d, w.bodies.get(i)) else {
                continue;
            };
            let Some(p) = art.present.pictures.get(d.pic as usize) else {
                continue;
            };
            let fallback = self
                .looks
                .fallback
                .get(b.kind)
                .and_then(|s| s.get(b.state).or_else(|| s.first()))
                .copied()
                .unwrap_or(true);
            bodies.push(Drawn {
                kind: spec
                    .kinds
                    .get(b.kind)
                    .map_or_else(String::new, |k| k.name.clone()),
                rect: [
                    d.x - cx,
                    d.y - cy,
                    i64::from(p.size[0]),
                    i64::from(p.size[1]),
                ],
                fallback,
                behind: scene.behind.get(i).copied().unwrap_or(false),
            });
        }
        // A body's other board sprites (`board_sprite.extra`) are its own
        // too, so a box over one is put down to that body.
        for (i, rect) in art.extra_sprites(w, &scene) {
            let Some(b) = w.bodies.get(i) else {
                continue;
            };
            bodies.push(Drawn {
                kind: spec
                    .kinds
                    .get(b.kind)
                    .map_or_else(String::new, |k| k.name.clone()),
                rect: [rect[0] - cx, rect[1] - cy, rect[2], rect[3]],
                fallback: false,
                behind: scene.behind.get(i).copied().unwrap_or(false),
            });
        }
        let mut cells = Vec::new();
        if let Some(level) = spec.levels.get(w.level) {
            let ts = level.tile_size.max(1);
            let tiles = w.tiles(spec);
            let [sw, sh] = art.present.screen.size.map(i64::from);
            let (c0, r0) = (cx.div_euclid(ts), cy.div_euclid(ts));
            for r in r0..=(cy + sh).div_euclid(ts) {
                for c in c0..=(cx + sw).div_euclid(ts) {
                    let (px, py) = (c * ts, r * ts);
                    let Some(k) = level.cell(px, py) else {
                        continue;
                    };
                    let was = level.tiles[k];
                    let now = tiles.at(px, py);
                    let block = |t: Tile| {
                        matches!(
                            t,
                            Tile::Coin | Tile::CoinBlock | Tile::ItemBlock | Tile::Brick
                        )
                    };
                    if was != now || block(was) {
                        cells.push(([px - cx, py - cy, ts, ts], was, now));
                    }
                }
            }
        }
        let board = art.board_sprites(w, &scene);
        Shown {
            frame: self.steps,
            board,
            bodies,
            camera: [cx, cy],
            tints: scene.tints.iter().map(|(m, _)| *m).collect(),
            level: spec
                .levels
                .get(w.level)
                .map_or_else(String::new, |l| l.name.clone()),
            clear: scene.clear,
            backdrop: [0; 3],
            cells,
        }
    }
}

impl Screens<OriginalRuntime, Model> for Watch {
    fn model_changed(&mut self, model: &Model, loaded: bool) {
        if !loaded {
            self.steps += 1;
        }
        Screens::<OriginalRuntime, Model>::model_changed(&mut self.probe, model, loaded);
    }

    fn model_events(&mut self, model: &Model, events: &[gp_runtime::Event]) {
        Screens::<OriginalRuntime, Model>::model_events(&mut self.probe, model, events);
    }

    fn shots(
        &mut self,
        original: &OriginalRuntime,
        model: &Model,
    ) -> Result<Option<(Frame, Frame)>, String> {
        let now = self.shown_now(model);
        self.shown.push_back(now);
        let shots = self.probe.shots(original, model)?;
        if self.shown.len() <= self.lag {
            return Ok(shots);
        }
        while self.shown.len() > self.lag + 1 {
            self.shown.pop_front();
        }
        let mut shown = self.shown.pop_front().expect("a frame was just kept");
        let Some((o, m)) = shots else {
            return Ok(None);
        };
        // The original's sprites: the NES's sprite table, eight a line at
        // most; an arcade board's sprite list (gp_arcade::video), with no
        // line limit, and its picture's first pixel as the backdrop.
        let (sprites, line_limit) = match original {
            OriginalRuntime::Nes(n) => {
                let nes = n.nes();
                shown.backdrop = crate::screen::nes_palette()[usize::from(nes.backdrop() & 0x3f)];
                (sprites_of(&nes.oam(), nes.tall_sprites()), Some(8))
            }
            OriginalRuntime::Arcade(a) => {
                shown.backdrop = o.rgb.first().copied().unwrap_or_default();
                let t = a.mcr();
                let ram: Vec<u8> = (0..0x200u16).map(|i| t.peek(0xe800 + i)).collect();
                // A board whose sprites aren't the MCR's lists none.
                (
                    t.gfx().map(|g| arcade_sprites(&ram, g)).unwrap_or_default(),
                    None,
                )
            }
        };
        if let Some(apart) = &mut self.apart {
            let (b, s) = screen::measure(&o, &m, self.color);
            apart.push([
                shown.frame,
                s.distance(screen::SPRITES),
                b.distance(screen::BACKGROUND),
            ]);
        }
        if let Some(lines) = &mut self.sprites {
            // The model's entries of a blank picture are left out as the
            // original's sprites of one are ([`arcade_sprites`]).
            let board = match (original, &shown.board) {
                (OriginalRuntime::Arcade(a), Some(b)) => a.mcr().gfx().map(|g| drawn_entries(b, g)),
                _ => shown.board.clone(),
            };
            lines.push(sprite_line(
                shown.frame,
                &o,
                &m,
                &sprites,
                &shown.bodies,
                board.as_deref(),
            ));
        }
        let found = classify(
            &o,
            &m,
            &shown,
            &sprites,
            line_limit,
            &self.looks,
            self.before.as_deref(),
            self.probe.art(),
        );
        self.found.extend(found);
        self.before = Some(o.sprite.clone());
        if let Some((frames, dir)) = &self.shots
            && frames.contains(&shown.frame)
        {
            write_shot(&dir.join(format!("frame-{:05}.png", shown.frame)), &o, &m)
                .map_err(|e| format!("--shots: {e}"))?;
        }
        Ok(Some((o, m)))
    }

    fn options(&self) -> Options {
        Screens::<OriginalRuntime, Model>::options(&self.probe)
    }

    fn original_stepping(&mut self, original: &mut OriginalRuntime) {
        self.probe.original_stepping(original);
    }

    fn wants_frame_before_start(&self) -> bool {
        Screens::<OriginalRuntime, Model>::wants_frame_before_start(&self.probe)
    }

    fn before_start(&mut self, before: &gp_sim::World) {
        Screens::<OriginalRuntime, Model>::before_start(&mut self.probe, before);
    }

    fn animation(&mut self, model: &Model, values: &[(String, i64)]) {
        Screens::<OriginalRuntime, Model>::animation(&mut self.probe, model, values);
    }
}

fn overlap(a: [i64; 4], b: [i64; 4]) -> i64 {
    let w = (a[0] + a[2]).min(b[0] + b[2]) - a[0].max(b[0]);
    let h = (a[1] + a[3]).min(b[1] + b[3]) - a[1].max(b[1]);
    if w > 0 && h > 0 { w * h } else { 0 }
}

fn rect_of(r: &Region) -> [i64; 4] {
    [r.x, r.y, r.w, r.h]
}

/// An original's sprite: the box on the screen it draws (`rect`), its
/// tile and attributes, and `place`, the whole sprite's box where its
/// position puts it. The two differ for an arcade sprite the board wraps
/// round the screen's edge: each piece is a sprite of its own here, with
/// the one place, which a model's entry at that place is matched against.
struct Oam {
    rect: [i64; 4],
    tile: u16,
    attr: u8,
    place: [i64; 4],
}

/// The board's sprite bitmap is 512 pixels each way, and a sprite's
/// pixels wrap round it (gp_arcade::video::draw's `& 0x1ff`).
const BOARD_WRAP: i64 = 512;

/// A run of `len` pixels from `start` on a line that wraps every `span`:
/// its start and length on the line, split in two where it crosses the
/// end.
fn wrapped(start: i64, len: i64, span: i64) -> Vec<(i64, i64)> {
    let s = start.rem_euclid(span);
    if s + len <= span {
        vec![(s, len)]
    } else {
        vec![(s, span - s), (0, s + len - span)]
    }
}

/// An arcade board's sprites from its sprite RAM (Midway MCR's, E800 to
/// E9FF), as its picture shows them: each 32 by 32 screen pixels at
/// twice its place in the game's units (gp_arcade::video::sprite_list),
/// with no priority bit (attr 0). The board draws a sprite at its place
/// modulo the bitmap's 512 pixels, so one placed past an edge (x -6) shows
/// at the other one as well (506 to 511, and 0 to 25): such a sprite is a
/// box for each piece. A sprite of a blank picture (`gfx`) is left out.
fn arcade_sprites(sprite_ram: &[u8], gfx: &gp_arcade::video::Gfx) -> Vec<Oam> {
    let unit = i64::from(gp_arcade::video::UNIT);
    let size = 16 * unit;
    let mut out = Vec::new();
    for s in gp_arcade::video::sprite_list(sprite_ram) {
        // A blank picture draws nothing (issue 251): a sprite of it isn't
        // shown, though another's pixels fall in its box.
        if gfx.sprite_blank(s.code) {
            continue;
        }
        let (x, y) = (i64::from(s.x) * unit, i64::from(s.y) * unit);
        for (py, h) in wrapped(y, size, BOARD_WRAP) {
            for &(px, w) in &wrapped(x, size, BOARD_WRAP) {
                out.push(Oam {
                    rect: [px, py, w, h],
                    tile: s.code,
                    attr: 0,
                    place: [x, y, size, size],
                });
            }
        }
    }
    out
}

/// The board entries `board` (picture code and box) whose picture draws
/// something on an arcade board with graphics `gfx`: a blank one changes
/// nothing on the screen ([`arcade_sprites`]).
fn drawn_entries(board: &[(u16, [i64; 4])], gfx: &gp_arcade::video::Gfx) -> Vec<(u16, [i64; 4])> {
    board
        .iter()
        .filter(|(c, _)| !gfx.sprite_blank(*c))
        .copied()
        .collect()
}

fn sprites_of(oam: &[u8; 256], tall: bool) -> Vec<Oam> {
    let h = if tall { 16 } else { 8 };
    oam.chunks(4)
        .filter(|s| s[0] < 0xEF)
        .map(|s| {
            let rect = [i64::from(s[3]), i64::from(s[0]) + 1, 8, h];
            Oam {
                rect,
                tile: u16::from(s[1]),
                attr: s[2],
                place: rect,
            }
        })
        .collect()
}

/// Shapes compared over `rect` (original's space): the original's sprite
/// pixels against the model's at an offset `d`, mirrored or not. The share
/// of pixels that disagree, in thousandths, of those either covers.
fn shape_apart(o: &Frame, m: &Frame, rect: [i64; 4], d: [i64; 2], mirror: bool) -> u64 {
    let (mut n, mut apart) = (0u64, 0u64);
    for y in rect[1]..rect[1] + rect[3] {
        for x in rect[0]..rect[0] + rect[2] {
            if x < 0 || y < 0 || x >= i64::from(o.w) || y >= i64::from(o.h) {
                continue;
            }
            let mx = if mirror {
                rect[0] + rect[2] - 1 - (x - rect[0])
            } else {
                x
            } + d[0];
            let my = y + d[1];
            let ours = mx >= 0
                && my >= 0
                && mx < i64::from(m.w)
                && my < i64::from(m.h)
                && m.sprite[(my * i64::from(m.w) + mx) as usize];
            let theirs = o.sprite[(y * i64::from(o.w) + x) as usize];
            if ours || theirs {
                n += 1;
                apart += u64::from(ours != theirs);
            }
        }
    }
    (apart * 1000).checked_div(n).unwrap_or(0)
}

fn sprite_pixels(f: &Frame, rect: [i64; 4]) -> u64 {
    let mut n = 0;
    for y in rect[1].max(0)..(rect[1] + rect[3]).min(i64::from(f.h)) {
        for x in rect[0].max(0)..(rect[0] + rect[2]).min(i64::from(f.w)) {
            n += u64::from(f.sprite[(y * i64::from(f.w) + x) as usize]);
        }
    }
    n
}

fn mask_at(art: &Art, pic: u32, x: i64, y: i64) -> bool {
    let Some(Some(img)) = art.pics.get(pic as usize) else {
        return false;
    };
    if x < 0 || y < 0 || x >= i64::from(img.w) || y >= i64::from(img.h) {
        return false;
    }
    img.px[(y as u32 * img.w + x as u32) as usize][3] >= 128
}

fn tile_words(t: Tile) -> &'static str {
    match t {
        Tile::Coin => "coin",
        Tile::CoinBlock | Tile::ItemBlock => "? block",
        Tile::Brick => "brick",
        Tile::Empty => "empty",
        Tile::Solid => "solid block",
        _ => "tile",
    }
}

/// A shape this far apart, in thousandths, or less, is the same shape.
const SAME_SHAPE: u64 = 50;

#[allow(clippy::too_many_arguments)]
fn classify(
    o: &Frame,
    m: &Frame,
    shown: &Shown,
    sprites: &[Oam],
    line_limit: Option<u32>,
    looks: &Looks,
    before: Option<&[bool]>,
    art: &Art,
) -> Vec<Found> {
    let (bg, sp) = screen::measure(o, m, 0);
    let mut out = Vec::new();
    let mut push = |group: &'static str, detail: String, layer: &'static str, r: &Region| {
        out.push(Found {
            group,
            detail,
            frame: shown.frame,
            layer,
            rect: rect_of(r),
            pixels: r.pixels,
        });
    };
    // The sprites' boxes are in the model's frame moved by the
    // background's shift when that was the nearer.
    let d = match (bg.shift, sp.shifted) {
        (Some(s), Some(n)) if n < sp.pixels => s,
        _ => [0, 0],
    };
    let hud = looks.hud_bottom;
    for r in &sp.regions {
        let rr = rect_of(r);
        if hud > 0 && rr[1] + rr[3] <= hud {
            push("HUD", "a sprite in the HUD".into(), "sprites", r);
            continue;
        }
        // The model's bodies over the box, in the original's space, the
        // most overlap first.
        let mut over: Vec<(&Drawn, [i64; 4], i64)> = shown
            .bodies
            .iter()
            .map(|b| {
                let br = [b.rect[0] - d[0], b.rect[1] - d[1], b.rect[2], b.rect[3]];
                (b, br, overlap(br, rr))
            })
            .filter(|x| x.2 > 0)
            .collect();
        over.sort_by_key(|x| std::cmp::Reverse(x.2));
        let theirs: Vec<&Oam> = sprites.iter().filter(|s| overlap(s.rect, rr) > 0).collect();
        if let Some((b, _, _)) = over.iter().find(|x| x.0.fallback) {
            push("fallback box (no sprite)", b.kind.clone(), "sprites", r);
            continue;
        }
        let Some(&(b, br, _)) = over.first() else {
            if theirs.is_empty() {
                push(
                    "other",
                    "the model draws a sprite no body owns".into(),
                    "sprites",
                    r,
                );
                continue;
            }
            // A sprite over a block cell is the block bumped.
            let block = shown.cells.iter().find(|c| {
                overlap([c.0[0] - d[0], c.0[1] - d[1], c.0[2], c.0[3]], rr) > 0
                    && matches!(c.1, Tile::CoinBlock | Tile::ItemBlock | Tile::Brick)
            });
            if let Some(c) = block {
                push(
                    "background tiles",
                    format!("a {} bumped (a sprite in the original)", tile_words(c.1)),
                    "sprites",
                    r,
                );
                continue;
            }
            let tiles: BTreeSet<u16> = theirs.iter().map(|s| s.tile).collect();
            let t: Vec<String> = tiles.iter().take(4).map(|t| format!("{t:02x}")).collect();
            push(
                "drawn in one game only",
                format!("original only: tiles {}", t.join(" ")),
                "sprites",
                r,
            );
            continue;
        };
        if sprite_pixels(o, br) == 0 {
            // Past the eight sprites a line, or shown on the frame before.
            let mut lines = BTreeMap::new();
            for s in sprites {
                for y in s.rect[1]..s.rect[1] + s.rect[3] {
                    *lines.entry(y).or_insert(0u32) += 1;
                }
            }
            let full = line_limit.is_some_and(|limit| {
                (br[1]..br[1] + br[3]).any(|y| lines.get(&y).is_some_and(|n| *n > limit))
            });
            let was = before.is_some_and(|bf| {
                let f = Frame {
                    w: o.w,
                    h: o.h,
                    rgb: Vec::new(),
                    sprite: bf.to_vec(),
                    visible: o.visible,
                    things: Vec::new(),
                };
                sprite_pixels(&f, br) > 0
            });
            if full || was {
                push("flicker", b.kind.clone(), "sprites", r);
            } else {
                push(
                    "drawn in one game only",
                    format!("rebuilt only: {}", b.kind),
                    "sprites",
                    r,
                );
            }
            continue;
        }
        let theirs_behind = theirs.iter().any(|s| s.attr & 0x20 != 0);
        if theirs_behind != b.behind {
            let way = if theirs_behind {
                "behind the background in the original only"
            } else {
                "behind the background in the rebuilt game only"
            };
            push(
                "draw order and priority",
                format!("{}: {way}", b.kind),
                "sprites",
                r,
            );
            continue;
        }
        if over.len() > 1 && overlap(over[0].1, over[1].1) > 0 {
            let mut k = vec![over[0].0.kind.clone(), over[1].0.kind.clone()];
            k.sort();
            k.dedup();
            push(
                "draw order and priority",
                format!("{} overlap", k.join(" and ")),
                "sprites",
                r,
            );
            continue;
        }
        let rect = [br[0], br[1], br[2], br[3]];
        if shape_apart(o, m, rect, d, false) <= SAME_SHAPE {
            push("palette or color step", b.kind.clone(), "sprites", r);
            continue;
        }
        if shape_apart(o, m, rect, d, true) <= SAME_SHAPE {
            push(
                "animation frame or flip",
                format!("{}: flip", b.kind),
                "sprites",
                r,
            );
            continue;
        }
        // The nearest offset that lines the shapes up, the smallest first.
        let mut offs: Vec<(i64, i64)> = (-4..=4i64)
            .flat_map(|dy| (-4..=4i64).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| (dx, dy) != (0, 0))
            .collect();
        offs.sort_by_key(|&(dx, dy)| (dx.abs() + dy.abs(), dy, dx));
        let near = offs
            .into_iter()
            .find(|&(dx, dy)| shape_apart(o, m, rect, [d[0] + dx, d[1] + dy], false) <= SAME_SHAPE);
        match near {
            // The model's picture at (x + dx, y + dy) lines up with the
            // original's at (x, y): it is drawn dx right and dy down of it.
            Some((dx, dy)) => push(
                "placed elsewhere",
                format!(
                    "{}: {}",
                    b.kind,
                    screen::shift_words([dx, dy]).replace(" in the rebuilt game", "")
                ),
                "sprites",
                r,
            ),
            None => push(
                "animation frame or flip",
                format!("{}: frame", b.kind),
                "sprites",
                r,
            ),
        }
    }
    if let Some(s) = bg.shift {
        let all = Region {
            x: i64::from(o.visible[0]),
            y: hud,
            w: i64::from(o.visible[2]),
            h: i64::from(o.visible[3]) - hud,
            pixels: bg.pixels,
            what: Vec::new(),
        };
        push("scroll offset", screen::shift_words(s), "background", &all);
        return out;
    }
    let [cx, cy] = shown.camera;
    for r in &bg.regions {
        let rr = rect_of(r);
        // Most differing pixels on the model's backdrop: the sky's color.
        // and the original's backdrop there: the two backdrops differ.
        let (mut sky, mut n) = (0u64, 0u64);
        for y in rr[1]..rr[1] + rr[3] {
            for x in rr[0]..rr[0] + rr[2] {
                let i = (y * i64::from(o.w) + x) as usize;
                if o.sprite[i] || m.sprite[i] || o.rgb[i] == m.rgb[i] {
                    continue;
                }
                n += 1;
                sky += u64::from(m.rgb[i] == shown.clear && o.rgb[i] == shown.backdrop);
            }
        }
        if n > 0 && sky * 2 > n {
            push(
                "palette or color step",
                format!("the backdrop ({})", shown.level),
                "background",
                r,
            );
            continue;
        }
        if hud > 0 && rr[1] < hud {
            let what = if r.what.is_empty() {
                "the HUD's fixed tiles".to_owned()
            } else {
                r.what.join(", ")
            };
            push("HUD", what, "background", r);
            continue;
        }
        // Differing pixels on a cycling color's mask.
        let (mut on, mut n) = (0u64, 0u64);
        for y in rr[1]..rr[1] + rr[3] {
            for x in rr[0]..rr[0] + rr[2] {
                let i = (y * i64::from(o.w) + x) as usize;
                if o.sprite[i] || m.sprite[i] || o.rgb[i] == m.rgb[i] {
                    continue;
                }
                n += 1;
                on += u64::from(shown.tints.iter().any(|t| mask_at(art, *t, x + cx, y + cy)));
            }
        }
        if n > 0 && on * 2 > n {
            push(
                "palette or color step",
                "a level color step".into(),
                "background",
                r,
            );
            continue;
        }
        let cells: Vec<&([i64; 4], Tile, Tile)> = shown
            .cells
            .iter()
            .filter(|c| overlap(c.0, rr) > 0)
            .collect();
        if let Some(c) = cells.iter().find(|c| c.1 != c.2) {
            let words = match (c.1, c.2) {
                (Tile::Coin, _) => "a coin taken in the rebuilt game".to_owned(),
                (Tile::Brick, Tile::Empty) => "a brick broken in the rebuilt game".to_owned(),
                (a, b) => format!(
                    "a {} that became a {} in the rebuilt game",
                    tile_words(a),
                    tile_words(b)
                ),
            };
            push("background tiles", words, "background", r);
            continue;
        }
        if let Some(c) = cells.first() {
            push(
                "background tiles",
                format!("a {} the original changed", tile_words(c.1)),
                "background",
                r,
            );
            continue;
        }
        push(
            "other",
            format!("the level picture ({})", shown.level),
            "background",
            r,
        );
    }
    out
}

/// One group's or detail's tally.
#[derive(Debug, Clone, Default, Serialize)]
struct Tally {
    clips: BTreeSet<String>,
    frames: u64,
    /// Frames of a layer where this is the only cause: the frames fixing
    /// it alone would make the same.
    alone: u64,
    pixels: u64,
    /// The first clip by ID, its first frame and box.
    example: Option<(String, u64, &'static str, [i64; 4])>,
    /// The example clip's last frame with it.
    #[serde(skip)]
    example_to: u64,
}

impl Tally {
    fn add(&mut self, clip: &str, f: &Found, new_frame: bool) {
        self.clips.insert(clip.to_owned());
        self.frames += u64::from(new_frame);
        self.pixels += f.pixels;
        match &self.example {
            None => {
                self.example = Some((clip.to_owned(), f.frame, f.layer, f.rect));
                self.example_to = f.frame;
            }
            Some(e) if e.0 == clip => self.example_to = self.example_to.max(f.frame),
            Some(_) => {}
        }
    }

    fn json(&self) -> Value {
        json!({
            "clips": self.clips.len(),
            "frames": self.frames,
            "alone": self.alone,
            "pixels": self.pixels,
            "example": self.example.as_ref().map(|(c, f, l, r)| json!({"clip": c, "frame": f, "layer": l, "box": r})),
        })
    }
}

/// The body kinds a clip's lockstep paired across the two games.
fn paired_kinds(r: &Ran) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for b in r.bodies.iter().filter(|b| b.paired) {
        if !out.contains(&b.kind) {
            out.push(b.kind.clone());
        }
    }
    out
}

/// A clip's behaviour, as the corpus score reads it: what must stay the
/// same when only the picture changes.
fn behaviour(r: &Result<Ran>) -> Value {
    match r {
        Ok(r) => json!({
            "exact": r.exact,
            "permille": r.headline.together_permille,
            "score": r.score,
            "drift": r.drift.as_ref().map(|d| d.frame),
            "drift_path": r.drift.as_ref().map(|d| d.path.clone()),
            "tracks": r.tracks.iter().map(|t| &t.path).collect::<Vec<_>>(),
            "paired": paired_kinds(r),
            "error": false,
        }),
        Err(_) => json!({
            "exact": false,
            "permille": 0,
            "score": u64::MAX,
            "drift": null,
            "drift_path": null,
            "tracks": [],
            "paired": [],
            "error": true,
        }),
    }
}

/// Shares as a corpus score gives them: thousandths, `same` of `total`.
fn ppm(same: u64, total: u64) -> u64 {
    (same * 1_000_000).checked_div(total).unwrap_or(0)
}

/// A mechanic session's clip as the scenario the detector plays: its full
/// log's frames before the start written to the run's
/// `generated/logs/session.SESSION-NNN.log`, played from power-on to reach
/// it, and its own frames after.
fn session_scenario(
    home: &std::path::Path,
    run_dir: &std::path::Path,
    c: &crate::clip_session::SessionClip,
) -> Result<Scenario> {
    use gp_interp::scenario::{Source as From, StartAt};
    let (log, start) = c.log(home)?;
    if start >= log.frames.len() {
        anyhow::bail!("clip {} has no frames after its start", c.name());
    }
    let logs = run_dir.join("generated").join("logs");
    std::fs::create_dir_all(&logs)?;
    let file = logs.join(format!("session.{}.log", c.key()));
    let mut before = log.clone();
    before.frames.truncate(start);
    std::fs::write(&file, before.to_text())?;
    let mut own = log;
    own.frames.drain(..start);
    Ok(Scenario {
        id: c.name(),
        name: format!("clip {} of session {}", c.n, c.session),
        tier: 0,
        mechanic: String::new(),
        params: Vec::new(),
        frames: own.frames.len() as u64,
        presses: Vec::new(),
        log: Some(own.to_text()),
        requires: Vec::new(),
        start: (start > 0).then(|| StartAt {
            input: format!("session clip {}", c.name()),
            frame: start as u64,
            snapshot: None,
            log: Some(file.to_string_lossy().into_owned()),
            model_frame: None,
        }),
        source: From::Played {
            when: String::new(),
            by: "a mechanic session".into(),
        },
    })
}

pub(crate) fn run(args: &PictureArgs, paths: &gp_evidence::Paths) -> Result<Outcome> {
    let game = &args.game;
    let rom = crate::clip_score::rom_of(paths, game, args.rom.as_deref())?;
    let mdir = args.model.clone().unwrap_or_else(|| game.clone());
    let assets = crate::corpus_score::assets_of(paths, game, &mdir, args.assets.as_deref(), &rom)?;
    let (source, _) = Source::open_dir(&mdir, Some(&assets), paths, args.module.as_deref())?;
    let dir = crate::corpus_score::run_dir(&paths.home, &args.run)?;
    std::fs::create_dir_all(&dir)?;
    let work = crate::clipset::Work {
        paths,
        run_dir: &dir,
        run: &args.run,
        mdir: &mdir,
        assets: &assets,
        rom: rom.clone(),
        source: Arc::new(source),
    };
    let set = crate::clipset::read_game(game)?;
    let mut recipes: Vec<crate::clipset::Recipe> = set
        .clips
        .iter()
        .filter(|r| args.clip.as_ref().is_none_or(|id| &r.id == id))
        .cloned()
        .collect();
    // A mechanic session's clip, SESSION:N, plays on the game's own set.
    let session = match args.clip.as_deref() {
        Some(spec) => crate::clip_session::one(paths, game, spec, !recipes.is_empty())?
            .map(|c| {
                c.check_start(&paths.home, &rom)?;
                session_scenario(&paths.home, &dir, &c)
            })
            .transpose()?,
        None => None,
    };
    if recipes.is_empty() && session.is_none() {
        anyhow::bail!(
            "the corpus has no clip {}",
            args.clip.as_deref().unwrap_or("at all")
        );
    }
    recipes.sort_by(|a, b| a.id.cmp(&b.id));
    let shots = match (&args.shots, &args.shots_dir) {
        (Some(list), Some(dir)) => {
            std::fs::create_dir_all(dir)?;
            Some((shot_frames(list)?, dir.clone()))
        }
        _ => None,
    };
    // A clip on another of the game's sets plays on that set's ROM, with
    // its assets: the clips are run a set at a time, then put back in order.
    let sets = crate::clipset::package_sets(game);
    let mut by_set: BTreeMap<String, Vec<crate::clipset::Recipe>> = BTreeMap::new();
    for r in &recipes {
        let key = crate::clipset::other_set(&sets, r)?
            .map(|s| s.id.clone())
            .unwrap_or_default();
        by_set.entry(key).or_default().push(r.clone());
    }
    if session.is_some() {
        by_set.entry(String::new()).or_default();
    }
    let mut unmade: BTreeMap<String, String> = BTreeMap::new();
    let mut ran_by: BTreeMap<String, (Scenario, ClipWatched)> = BTreeMap::new();
    let mut mh = String::new();
    for (key, group) in &by_set {
        let other = if key.is_empty() {
            None
        } else {
            let s = sets
                .iter()
                .find(|s| &s.id == key)
                .expect("a set the package names");
            Some(crate::clipset::set_work(
                paths,
                game,
                &mdir,
                &work.source,
                s,
            )?)
        };
        let gw = other.as_ref().map(|o| crate::clipset::Work {
            paths,
            run_dir: &dir,
            run: &args.run,
            mdir: &mdir,
            assets: &o.assets,
            rom: o.rom.clone(),
            source: o.source.clone(),
        });
        let w = gw.as_ref().unwrap_or(&work);
        let b = crate::clipset::bench_for(w)?;
        let made = crate::clipset::make(&paths.home, &dir, game, &w.rom, &b.mapping, group)?;
        // Clips that couldn't be made count as errors, as in the corpus score.
        let mut list: Vec<Scenario> = Vec::new();
        for (r, m) in group.iter().zip(made) {
            match m {
                Ok(m) => list.push(m.scenario),
                Err(e) => {
                    unmade.insert(r.id.clone(), e);
                }
            }
        }
        if key.is_empty() {
            list.extend(session.clone());
        }
        crate::scenario::resolve_logs(&mut list, &paths.home);
        let (model, text) = b.model()?;
        if key.is_empty() || mh.is_empty() {
            mh = crate::scenario::model_hash(&text);
        }
        let spec = b.hosted.spec.clone();
        let looks = Arc::new(Looks::of(&model, &spec));
        let ran = crate::scenario::watch_each(
            &b,
            &model,
            &text,
            &list,
            |a, _| {
                let mut w = Watch::new(a, looks.clone());
                w.shots = shots.clone();
                if args.sprites.is_some() {
                    w.sprites = Some(Vec::new());
                }
                if args.apart {
                    w.apart = Some(Vec::new());
                }
                Some(w)
            },
            |w| (w.found, w.sprites, w.apart),
        )?;
        for (sc, r) in list.into_iter().zip(ran) {
            ran_by.insert(sc.id.clone(), (sc, r));
        }
    }
    let (list, ran): (Vec<Scenario>, Vec<_>) = ran_by.into_values().unzip();

    let mut groups: BTreeMap<&'static str, Tally> = BTreeMap::new();
    let mut details: BTreeMap<(&'static str, String), Tally> = BTreeMap::new();
    let mut clips_json = BTreeMap::new();
    let (mut permille_sum, mut sprites, mut background) = (0u64, (0u64, 0u64), (0u64, 0u64));
    // The clips with no screen measure, and why: the command fails on any.
    let mut unmeasured: BTreeMap<String, String> = BTreeMap::new();
    for (id, e) in &unmade {
        unmeasured.insert(id.clone(), format!("it couldn't be made: {e}"));
        clips_json.insert(
            id.clone(),
            json!({"behaviour": behaviour(&Err(anyhow::anyhow!("unmade"))), "error": e, "screen": null, "groups": {}}),
        );
    }
    let mut sprite_report: Vec<String> = Vec::new();
    for (s, r) in list.iter().zip(ran) {
        let (outcome, watch) = match r {
            Ok((o, w)) => (Ok(o), w),
            Err(e) => (Err(e), None),
        };
        let (watch, lines, apart) = match watch {
            Some((f, l, a)) => (Some(f), l, a),
            None => (None, None, None),
        };
        if let (Some(path), Some(lines)) = (&args.sprites, lines) {
            let mut text = String::new();
            for l in &lines {
                text.push_str(&serde_json::to_string(l)?);
                text.push('\n');
            }
            std::fs::write(path, text)?;
            sprite_report = sprite_runs(&lines);
        }
        if let Ok(o) = &outcome {
            permille_sum += o.headline.together_permille;
            if let Some(x) = &o.screen {
                sprites.0 += x.sprites.same;
                sprites.1 += x.sprites.total;
                background.0 += x.background.same;
                background.1 += x.background.total;
            }
        }
        let mut seen: BTreeSet<(&'static str, u64)> = BTreeSet::new();
        let mut seen_d: BTreeSet<(&'static str, String, u64)> = BTreeSet::new();
        let mut mine: BTreeMap<&'static str, u64> = BTreeMap::new();
        for f in watch.iter().flatten() {
            let g = seen.insert((f.group, f.frame));
            groups.entry(f.group).or_default().add(&s.id, f, g);
            let dn = seen_d.insert((f.group, f.detail.clone(), f.frame));
            details
                .entry((f.group, f.detail.clone()))
                .or_default()
                .add(&s.id, f, dn);
            *mine.entry(f.group).or_default() += f.pixels;
        }
        // The causes of each layer's frame, for the frames one holds alone.
        let mut causes: BTreeMap<(&'static str, u64), BTreeSet<(&'static str, String)>> =
            BTreeMap::new();
        for f in watch.iter().flatten() {
            causes
                .entry((f.layer, f.frame))
                .or_default()
                .insert((f.group, f.detail.clone()));
        }
        for set in causes.values() {
            let gs: BTreeSet<&'static str> = set.iter().map(|x| x.0).collect();
            if gs.len() == 1 {
                let g = *gs.iter().next().expect("one group");
                groups.entry(g).or_default().alone += 1;
            }
            if set.len() == 1 {
                let k = set.iter().next().expect("one cause").clone();
                details.entry(k).or_default().alone += 1;
            }
        }
        let error = match &outcome {
            Err(e) => Some(format!("{e:#}")),
            Ok(o) if o.screen.is_none() => Some(NO_SCREEN.to_owned()),
            Ok(_) => None,
        };
        if let Some(e) = &error {
            unmeasured.insert(s.id.clone(), e.clone());
        }
        clips_json.insert(
            s.id.clone(),
            json!({
                "behaviour": behaviour(&outcome),
                "error": error,
                "screen": outcome.as_ref().ok().and_then(|o| o.screen.as_ref()).map(|x| json!({
                    "sprites": [x.sprites.same, x.sprites.total],
                    "background": [x.background.same, x.background.total],
                })),
                "groups": mine,
                "apart": apart,
            }),
        );
    }
    let n = (recipes.len() + usize::from(session.is_some())) as u64;
    // Every clip counts: one that can't be scored counts as 0.
    let fidelity = permille_sum.checked_div(n).unwrap_or(0);
    let (sprites_ppm, background_ppm) =
        (ppm(sprites.0, sprites.1), ppm(background.0, background.1));

    let mut text_out = String::new();
    if let Some(path) = &args.sprites {
        let _ = writeln!(
            text_out,
            "Sprites, every frame, in {}: {} runs of frames where the original and the model differ on sprites",
            path.display(),
            sprite_report.len()
        );
        for l in &sprite_report {
            let _ = writeln!(text_out, "{l}");
        }
        let _ = writeln!(text_out);
    }
    let _ = writeln!(
        text_out,
        "{}: {} clips scored again with this build. Fidelity {}.{}% (frames together), picture: characters {}%, background {}% of frames the same.",
        args.run,
        n,
        fidelity / 10,
        fidelity % 10,
        sprites_ppm / 10_000,
        background_ppm / 10_000,
    );
    let _ = writeln!(
        text_out,
        "\n| Group | Clips | Frames | Frames it alone holds | Pixels | Example |"
    );
    let _ = writeln!(text_out, "|---|---|---|---|---|---|");
    let mut order: Vec<&&'static str> = groups.keys().collect();
    order.sort_by_key(|g| {
        (
            std::cmp::Reverse(groups[**g].clips.len()),
            GROUPS.iter().position(|x| *x == **g),
        )
    });
    for g in &order {
        let t = &groups[**g];
        let ex = t.example.as_ref().map_or(String::new(), |(c, f, l, r)| {
            format!(
                "{c} frame {f} ({l} at {}, {} {}x{})",
                r[0], r[1], r[2], r[3]
            )
        });
        let _ = writeln!(
            text_out,
            "| {g} | {} | {} | {} | {} | {ex} |",
            t.clips.len(),
            t.frames,
            t.alone,
            t.pixels
        );
    }
    for g in &order {
        let mut ds: Vec<(&String, &Tally)> = details
            .iter()
            .filter(|((gg, _), _)| gg == *g)
            .map(|((_, d), t)| (d, t))
            .collect();
        ds.sort_by_key(|(d, t)| {
            (
                std::cmp::Reverse(t.clips.len()),
                std::cmp::Reverse(t.frames),
                (*d).clone(),
            )
        });
        let _ = writeln!(text_out, "\n{g}:");
        for (d, t) in ds.iter().take(args.top) {
            let ex = t
                .example
                .as_ref()
                .map_or(String::new(), |(c, f, _, _)| format!("{c} frame {f}"));
            let _ = writeln!(
                text_out,
                "  {d}: {} clips, {} frames, {} alone (e.g. {ex})",
                t.clips.len(),
                t.frames,
                t.alone
            );
        }
    }
    let mut proposed: Vec<Value> = Vec::new();
    if args.propose {
        let name = game
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_owned();
        let list = proposals(&args.run, args.line.as_deref(), &details, args.top);
        let _ = writeln!(text_out, "\nProposed to {name}'s quest log:");
        if list.is_empty() {
            let _ = writeln!(text_out, "  nothing: no gap but flicker or one-frame gaps");
        }
        // The board the line is on, for each gap's target: where the line
        // reads now on the gap's layer plus the frames the gap covers.
        let board = args
            .line
            .as_ref()
            .and_then(|_| game.parent())
            .and_then(|games| crate::scoreboard::board(&paths.home, games, &name));
        for g in &list {
            let target = match (&board, args.line.as_deref(), &g.shows) {
                (Some(b), Some(line), Some((_, _, _, layer))) => {
                    crate::scoreboard::past_gap(b, line, layer, g.frames)
                }
                _ => None,
            };
            let p = crate::mechanic::propose::Proposal {
                game: &name,
                row: &g.row,
                from: &g.from,
                what: &g.what,
                clips: &g.clips,
                line: args.line.as_deref(),
                shows: g.shows.as_ref().map(|(c, a, b, _)| (c.as_str(), *a, *b)),
                target: target.as_ref().map(|(t, _)| t.as_str()),
                target_frames: target.as_ref().map(|(_, n)| (*n, g.frames)),
                ..Default::default()
            };
            let v = crate::mechanic::propose::propose(paths, None, &p)?;
            let _ = writeln!(text_out, "  {}", crate::mechanic::propose::words(&v));
            proposed.push(v);
        }
    }
    let v = json!({
        "run": args.run,
        "proposed": proposed,
        "model": mh,
        "clips_scored": n,
        "fidelity": {
            "permille": fidelity,
            "sprites_ppm": sprites_ppm,
            "background_ppm": background_ppm,
        },
        "groups": order.iter().map(|g| {
            let mut j = groups[**g].json();
            j["group"] = json!(g);
            j["details"] = json!(details.iter().filter(|((gg, _), _)| gg == *g).map(|((_, d), t)| {
                let mut x = t.json();
                x["detail"] = json!(d);
                x
            }).collect::<Vec<_>>());
            j
        }).collect::<Vec<_>>(),
        "clips": clips_json,
        "unmeasured": unmeasured,
    });
    Ok(with_unmeasured(v, text_out, &unmeasured))
}

/// Why a clip that ran has no screen measure.
const NO_SCREEN: &str =
    "its run took no screen measure (no frame of the two pictures was compared)";

/// The outcome: exit 1, the reasons first, when any clip has no screen
/// measure, so a run that measured nothing never reads as a measure of 0.
fn with_unmeasured(v: Value, text: String, unmeasured: &BTreeMap<String, String>) -> Outcome {
    let mut o = Outcome::ok(v, text.trim_end().to_owned());
    if !unmeasured.is_empty() {
        let mut head = format!("No screen measure for {} of the clips:\n", unmeasured.len());
        for (id, why) in unmeasured {
            let _ = writeln!(head, "  {id}: {why}");
        }
        o.text = format!("{head}\n{}", o.text);
        o.exit = 1;
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `--clip SESSION:N` names the session's clip N, played from power-on
    /// to its start and its own frames after; a corpus clip's ID (dotted,
    /// or a plain name the corpus has) is no session's.
    #[test]
    fn a_session_clip_is_played_from_power_on_and_a_corpus_id_is_not_one() {
        let d = tempfile::tempdir().unwrap();
        let game = d.path().join("rooftop");
        std::fs::create_dir_all(&game).unwrap();
        let paths = gp_evidence::Paths {
            home: d.path().join("home"),
            store: d.path().join("store"),
            roms: d.path().join("roms"),
        };
        let clips = paths.home.join("mechanics/rooftop/jump/clips");
        std::fs::create_dir_all(&clips).unwrap();
        std::fs::write(clips.join("002.toml"), "start = 2\n").unwrap();
        std::fs::write(
            clips.join("002.log"),
            format!(
                "gp-input-log 0\ncontrollers 1\n{}",
                "P ........\n".repeat(5)
            ),
        )
        .unwrap();
        let c = crate::clip_session::one(&paths, &game, "jump:2", false)
            .unwrap()
            .expect("a session clip");
        assert_eq!((c.session.as_str(), c.n), ("jump", 2));
        let run = d.path().join("run");
        let s = session_scenario(&paths.home, &run, &c).unwrap();
        assert_eq!((s.id.as_str(), s.frames), ("jump:2", 3));
        let own = gp_evidence::InputLog::parse(s.log.as_deref().unwrap()).unwrap();
        assert_eq!(own.frames.len(), 3);
        let st = s.start.expect("a start");
        assert_eq!(st.frame, 2);
        let before = std::fs::read_to_string(st.log.unwrap()).unwrap();
        assert_eq!(
            gp_evidence::InputLog::parse(&before).unwrap().frames.len(),
            2
        );
        // A clip the session hasn't, or a whole session, is refused.
        assert!(crate::clip_session::one(&paths, &game, "jump:7", false).is_err());
        assert!(crate::clip_session::one(&paths, &game, "jump", false).is_err());
        // Corpus clips resolve as before: to no session.
        for (id, in_corpus) in [
            ("rooftop.l1.001", true),
            ("rooftop.l1.001", false),
            ("jump", true),
        ] {
            assert!(
                crate::clip_session::one(&paths, &game, id, in_corpus)
                    .unwrap()
                    .is_none(),
                "{id}"
            );
        }
    }

    const W: u32 = 48;
    const H: u32 = 32;

    /// A made-up 48 by 32 frame: a flat backdrop with a stripe every 5
    /// columns below row 8 (so a shift shows), and each sprite's pixels as
    /// an L shape 8 by 8 at its corner, mirrored when asked.
    fn frame(sprites: &[(i64, i64, bool)], scroll: i64) -> Frame {
        let mut f = Frame {
            w: W,
            h: H,
            rgb: vec![[0, 0, 80]; (W * H) as usize],
            sprite: vec![false; (W * H) as usize],
            visible: [0, 0, W, H],
            things: Vec::new(),
        };
        for y in 8..i64::from(H) {
            for x in 0..i64::from(W) {
                if (x + scroll).rem_euclid(5) == 0 {
                    f.rgb[(y * i64::from(W) + x) as usize] = [0, 160, 0];
                }
            }
        }
        for &(sx, sy, mirror) in sprites {
            for y in 0..8 {
                for x in 0..8 {
                    // An L: the left column and the bottom row.
                    let px = if mirror { 7 - x } else { x };
                    if px == 0 || y == 7 {
                        let i = ((sy + y) * i64::from(W) + sx + x) as usize;
                        f.rgb[i] = [250, 200, 0];
                        f.sprite[i] = true;
                    }
                }
            }
        }
        f
    }

    fn body(kind: &str, x: i64, y: i64, fallback: bool) -> Drawn {
        Drawn {
            kind: kind.into(),
            rect: [x, y, 8, 8],
            fallback,
            behind: false,
        }
    }

    /// The original's sprite table with one 8 by 8 sprite at each place.
    fn oam(at: &[(i64, i64)]) -> [u8; 256] {
        let mut o = [0xf8u8; 256];
        for (k, &(x, y)) in at.iter().enumerate() {
            o[k * 4] = (y - 1) as u8;
            o[k * 4 + 1] = 0x10 + k as u8;
            o[k * 4 + 2] = 0;
            o[k * 4 + 3] = x as u8;
        }
        o
    }

    fn causes(
        o: &Frame,
        m: &Frame,
        bodies: Vec<Drawn>,
        at: &[(i64, i64)],
    ) -> Vec<(String, String)> {
        let shown = Shown {
            bodies,
            ..Shown::default()
        };
        classify(
            o,
            m,
            &shown,
            &sprites_of(&oam(at), false),
            Some(8),
            &Looks::default(),
            None,
            &Art::empty(),
        )
        .into_iter()
        .map(|f| (f.group.to_owned(), f.detail))
        .collect()
    }

    #[test]
    fn a_clip_with_no_screen_measure_fails_saying_why() {
        let mut why = BTreeMap::new();
        let o = with_unmeasured(json!({}), "Fidelity 0.0%\n".into(), &why);
        assert_eq!((o.exit, o.text.as_str()), (0, "Fidelity 0.0%"));
        why.insert("c.001".to_owned(), "why".to_owned());
        let o = with_unmeasured(json!({}), "F".into(), &why);
        assert_eq!(o.exit, 1);
        assert_eq!(
            o.text,
            "No screen measure for 1 of the clips:\n  c.001: why\n\nF"
        );
    }

    #[test]
    fn the_same_picture_has_no_cause() {
        let f = frame(&[(10, 12, false)], 0);
        assert!(causes(&f, &f, vec![body("hero", 10, 12, false)], &[(10, 12)]).is_empty());
    }

    #[test]
    fn a_body_with_no_sprite_is_a_fallback_box() {
        let o = frame(&[(10, 12, false)], 0);
        let mut m = frame(&[], 0);
        for y in 12..20 {
            for x in 10..18 {
                let i = (y * W + x) as usize;
                m.rgb[i] = [136, 112, 0];
                m.sprite[i] = true;
            }
        }
        let got = causes(&o, &m, vec![body("flame", 10, 12, true)], &[(10, 12)]);
        assert_eq!(
            got,
            vec![("fallback box (no sprite)".into(), "flame".into())]
        );
    }

    #[test]
    fn a_mirrored_picture_is_a_flip_and_a_moved_one_is_placed_elsewhere() {
        let o = frame(&[(10, 12, false)], 0);
        let flipped = frame(&[(10, 12, true)], 0);
        let got = causes(&o, &flipped, vec![body("hero", 10, 12, false)], &[(10, 12)]);
        assert_eq!(
            got,
            vec![("animation frame or flip".into(), "hero: flip".into())]
        );
        let moved = frame(&[(11, 12, false)], 0);
        let got = causes(&o, &moved, vec![body("hero", 11, 12, false)], &[(10, 12)]);
        assert_eq!(
            got,
            vec![("placed elsewhere".into(), "hero: 1 px further right".into())]
        );
    }

    /// GitHub issue 289 (issue 42): in any game, a run of sprite gaps in
    /// which the model draws each sprite where the original had it the
    /// frame before is named a frame behind (a hook that makes up for the
    /// board's lag by hand, which gp already draws), and the other way a
    /// frame ahead.
    #[test]
    fn a_sprite_moving_a_frame_apart_is_named_behind_or_ahead() {
        // A made-up sprite that moves 8 pixels a frame; the model draws
        // it where the original had it `late` frames before.
        let lines = |late: i64| -> Vec<SpriteLine> {
            (10..20u64)
                .map(|f| {
                    let at = |n: i64| [n * 8, 40, 16, 16];
                    let o = vec![(0x51u16, at(f as i64))];
                    let m = vec![("051".to_owned(), at(f as i64 - late))];
                    let gap = late != 0;
                    SpriteLine {
                        frame: f,
                        missing: if gap { o.clone() } else { Vec::new() },
                        extra: if gap { m.clone() } else { Vec::new() },
                        original: o,
                        model: m,
                    }
                })
                .collect()
        };
        let behind = sprite_runs(&lines(1));
        assert_eq!(behind.len(), 1, "{behind:?}");
        assert!(behind[0].contains("drawn a frame behind"), "{behind:?}");
        assert_eq!(frame_shift(&lines(1), 0, 9), Some(1));
        let ahead = sprite_runs(&lines(-1));
        assert!(ahead[0].contains("drawn a frame ahead"), "{ahead:?}");
        // Two frames apart is no frame's shift, and the same is no run.
        let two = sprite_runs(&lines(2));
        assert!(
            !two[0].contains("a frame behind") && !two[0].contains("a frame ahead"),
            "{two:?}"
        );
        assert_eq!(frame_shift(&lines(2), 0, 9), None);
        assert!(sprite_runs(&lines(0)).is_empty());
        // A run of one frame with neither neighbour compared: no claim.
        assert_eq!(frame_shift(&lines(1)[4..5], 0, 0), None);
    }

    #[test]
    fn a_sprite_one_game_draws_is_drawn_in_one_game_only() {
        let o = frame(&[(10, 12, false)], 0);
        let m = frame(&[], 0);
        let got = causes(&o, &m, Vec::new(), &[(10, 12)]);
        assert_eq!(
            got,
            vec![(
                "drawn in one game only".into(),
                "original only: tiles 10".into()
            )]
        );
        let got = causes(&m, &o, vec![body("hero", 10, 12, false)], &[]);
        assert_eq!(
            got,
            vec![("drawn in one game only".into(), "rebuilt only: hero".into())]
        );
    }

    /// Graphics whose every sprite picture draws: one pixel of each set.
    fn drawn_gfx() -> gp_arcade::video::Gfx {
        let mut sprite = [0u8; 1024];
        sprite[0] = 1;
        gp_arcade::video::Gfx {
            tiles: Vec::new(),
            sprites: vec![sprite; 256],
        }
    }

    /// A sprite of a blank picture draws nothing, so it isn't one of the
    /// original's sprites, though another's pixels fall in its box: it
    /// isn't missing from the model's (issue 251, where the board parked
    /// picture 0 at the screen's left edge under a mug).
    #[test]
    fn a_blank_arcade_sprite_is_not_shown() {
        let mut gfx = drawn_gfx();
        gfx.sprites[0] = [0; 1024];
        let mut ram = [0u8; 0x200];
        // Picture 0 and picture 0x2A at the same place, (8, 12).
        ram[..4].copy_from_slice(&[235, 0, 0, 7]);
        ram[4..8].copy_from_slice(&[235, 0, 0x2a, 7]);
        let sprites = arcade_sprites(&ram, &gfx);
        let tiles: Vec<u16> = sprites.iter().map(|s| s.tile).collect();
        assert_eq!(tiles, vec![0x2a]);
        let o = frame(&[(10, 12, false)], 0);
        let board = [(0x2au16, [8i64, 12, 32, 32])];
        let line = sprite_line(0, &o, &o, &sprites, &[], Some(&board));
        assert!(line.missing.is_empty(), "{:?}", line.missing);
        // Nor is the model's board entry of it one of the model's.
        let board = drawn_entries(&[(0, [8, 12, 32, 32]), board[0]], &gfx);
        let line = sprite_line(0, &o, &o, &sprites, &[], Some(&board));
        assert!(line.extra.is_empty(), "{:?}", line.extra);
    }

    /// A made-up arcade sprite RAM with one sprite (picture 0x2A) placed
    /// over the original's sprite pixels: the box is the board's sprite,
    /// named by its picture, where an arcade original had no sprite table
    /// and every box fell to "the model draws a sprite no body owns".
    #[test]
    fn an_arcade_board_s_sprite_list_names_the_original_s_sprites() {
        let mut ram = [0u8; 0x200];
        // y, flags, picture, x: placed at (7 - 3, 241 - 235) = (4, 6) in
        // the game's units, (8, 12) on the screen.
        ram[..4].copy_from_slice(&[235, 0, 0x2a, 7]);
        let sprites = arcade_sprites(&ram, &drawn_gfx());
        assert_eq!(sprites.len(), 1);
        assert_eq!((sprites[0].rect, sprites[0].tile), ([8, 12, 32, 32], 0x2a));
        let o = frame(&[(10, 12, false)], 0);
        let m = frame(&[], 0);
        let got: Vec<(String, String)> = classify(
            &o,
            &m,
            &Shown::default(),
            &sprites,
            None,
            &Looks::default(),
            None,
            &Art::empty(),
        )
        .into_iter()
        .map(|f| (f.group.to_owned(), f.detail))
        .collect();
        assert_eq!(
            got,
            vec![(
                "drawn in one game only".into(),
                "original only: tiles 2a".into()
            )]
        );
    }

    /// A sprite the board places past the screen's left edge (x byte 0:
    /// -3 in the game's units, -6 on the screen) is drawn at 506 to 511 as
    /// well as 0 to 25: it is a box for each piece, so the original's
    /// pixels at 506 are put down to it (as original only) where they fell
    /// to "the model draws a sprite no body owns"; and one at 500 (x byte
    /// 253) is boxed at 0 to 19 too. The `--sprites` log lists both pieces,
    /// matched to a model entry at the sprite's place.
    #[test]
    fn an_arcade_sprite_past_the_edge_is_boxed_where_the_board_draws_it() {
        let mut ram = [0u8; 0x200];
        // y, flags, picture, x: (0 - 3, 241 - 47) = (-3, 194), so
        // (-6, 388) on the screen.
        ram[..4].copy_from_slice(&[47, 0, 0x51, 0]);
        ram[4..8].copy_from_slice(&[47, 0, 0x52, 253]);
        let sprites = arcade_sprites(&ram, &drawn_gfx());
        let boxes: Vec<(u16, [i64; 4])> = sprites.iter().map(|s| (s.tile, s.rect)).collect();
        assert_eq!(
            boxes,
            vec![
                (0x51, [506, 388, 6, 32]),
                (0x51, [0, 388, 26, 32]),
                (0x52, [500, 388, 12, 32]),
                (0x52, [0, 388, 20, 32]),
            ]
        );
        assert!(sprites[..2].iter().all(|s| s.place == [-6, 388, 32, 32]));
        let blank = || Frame {
            w: 512,
            h: 480,
            rgb: vec![[0; 3]; 512 * 480],
            sprite: vec![false; 512 * 480],
            visible: [0, 0, 512, 480],
            things: Vec::new(),
        };
        let (mut o, m) = (blank(), blank());
        for y in 388..407 {
            for x in 506..512 {
                o.sprite[y * 512 + x] = true;
                o.rgb[y * 512 + x] = [255, 255, 255];
            }
        }
        let only_51 = &sprites[..2];
        let got: Vec<(String, String)> = classify(
            &o,
            &m,
            &Shown::default(),
            only_51,
            None,
            &Looks::default(),
            None,
            &Art::empty(),
        )
        .into_iter()
        .map(|f| (f.group.to_owned(), f.detail))
        .collect();
        assert_eq!(
            got,
            vec![(
                "drawn in one game only".into(),
                "original only: tiles 51".into()
            )]
        );
        // The model's board entry for it, at its place: not missing.
        let board = [(0x51u16, [-6i64, 388, 32, 32])];
        let line = sprite_line(83, &o, &m, only_51, &[], Some(&board));
        assert_eq!(line.original, vec![(0x51, [506, 388, 6, 32])]);
        assert!(line.missing.is_empty());
        let line = sprite_line(83, &o, &m, only_51, &[], Some(&[]));
        assert_eq!(line.missing, vec![(0x51, [506, 388, 6, 32])]);
    }

    /// `--propose` makes a row of each gap seen on 2 frames or more, the
    /// clip and frame it was seen on as where it came from; flicker and a
    /// one-frame gap make none.
    #[test]
    fn the_gaps_proposed_are_the_lasting_ones() {
        let f = |frame, detail: &str| Found {
            group: "placed elsewhere",
            detail: detail.into(),
            frame,
            layer: "sprites",
            rect: [8, 16, 16, 16],
            pixels: 10,
        };
        let mut details: BTreeMap<(&'static str, String), Tally> = BTreeMap::new();
        for (g, d, frames) in [
            ("placed elsewhere", "hero: 1 px further right", 3u64),
            ("placed elsewhere", "crate: 2 px lower", 1),
            ("flicker", "bird", 9),
        ] {
            let t = details.entry((g, d.into())).or_default();
            for n in 0..frames {
                t.add("game.l1.001", &f(40 + n, d), true);
            }
        }
        let got = proposals("r1", None, &details, 4);
        assert_eq!(
            got,
            vec![Gap {
                row: "picture-placed-elsewhere-hero-1-px-further-right".to_owned(),
                what: "the picture differs, placed elsewhere: hero: 1 px further right (1 clips, 3 frames)"
                    .to_owned(),
                from: "gp picture --run r1, game.l1.001 frame 40, sprites at 8, 16 16x16"
                    .to_owned(),
                clips: vec!["game.l1.001".to_owned()],
                // The frames it covers, for the row's target.
                frames: 3,
                // The clip and frames that show it, for the row's clip.
                shows: Some(("game.l1.001".to_owned(), 40, 42, "sprites")),
            }]
        );
        // Found for a scoreboard line, the row says which.
        let got = proposals("r1", Some("level 1"), &details, 4);
        assert_eq!(
            got[0].from,
            "scoreboard line level 1: gp picture --run r1, game.l1.001 frame 40, sprites at 8, 16 16x16"
        );
    }

    #[test]
    fn a_shifted_background_is_the_scroll() {
        let o = frame(&[], 0);
        let m = frame(&[], -2);
        let got = causes(&o, &m, Vec::new(), &[]);
        assert_eq!(
            got,
            vec![(
                "scroll offset".into(),
                "2 px further right in the rebuilt game".into()
            )]
        );
    }
}
