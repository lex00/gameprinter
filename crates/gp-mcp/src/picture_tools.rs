//! A theme's pictures over MCP (GitHub issue 182): the tools that make,
//! show and propose an actor's poses, named by the model's nouns (actor,
//! picture, candidate), each returning the pictures it is about as image
//! content, so an agent judges the same pictures the person sees.
//!
//! | Tool | What |
//! |---|---|
//! | `picture_show` (`pose_show`) | One picture's record with the three pictures the pose workspace's stage draws: the original, the picked candidate, and the picked candidate as drawn at the game's size |
//! | `candidate_show` | One candidate's line with its picture, its raw output when gp snapped it (issue 181), and the picture's original and outline |
//! | `actor_sheet` | `gp theme pose sheet` as a picture: originals over candidates for an actor or named poses |
//! | `actor_make` | `gp theme pose make`, a paid call: a dry run unless `dry_run` is false, and then it asks the person first (policy `Ask::Spend`). With `clip`, `gp theme pose clip`; with `new`, `gp theme actor new`; with `moves`, `gp theme actor moves make` |
//! | `picture_edit` | `gp theme pose edit`, one region of a picture, a paid call the same way, with the region tinted on the picture |
//! | `candidate_propose` | The agent's proposed candidate, for the person's review: Approve, Request changes (with a note) or Reject |
//! | `candidate_review` | The person's answer to a review, entered through the verdict path (`gp theme pending say`, `RUN/verdicts.jsonl`); a reject as a refuse verdict alone (`gp theme verdict give`, `THEME-src/verdicts.jsonl`) |
//! | `picture_approve` (`pose_approve`) | Approves a pose with a candidate, as before |
//!
//! The paid and writing tools run their command through `gp_run`
//! ([`crate::run::run`]), so the policy that asks first for a paid call
//! holds for them as it does for the command typed out.
//!
//! A proposal is a line of the run's `proposals.jsonl` (`{at_ms, cell,
//! sha256, round, why, by}`), in the home's run folder. Its review is
//! answered by the person's verdict after it ([`review_of`]): the pending
//! page's APPROVE and SEND BACK, or `candidate_review` with their words
//! from chat. A Request changes note is a send-back's words, and the next
//! paid call for the picture adds them to its words
//! ([`crate::pose::with_review_note`]).

use std::fs;
use std::path::{Path, PathBuf};

use gp_theme::pix::Rgba;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use gp_theme_records::verdict;

use crate::pose::{self, Candidate};
use crate::run::RunArgs;
use crate::{Config, Reply};

/// How many picture pixels a game pixel is in the pictures these tools
/// return at the game's size: the original's own (`poses/CELL/original.png`).
pub const GAME_SCALE: u32 = 4;

/// The file proposals are kept in, in the home's run folder.
pub const PROPOSALS: &str = "proposals.jsonl";

/// A theme's run folder in the home, made from its source first when the
/// home has none (as `pose_show` did).
fn run_of(config: &Config, game: &str, theme: &str) -> (PathBuf, Option<String>) {
    let seeded = pose::seed_home_of(&config.home, config.games.as_deref(), game, theme);
    (
        pose::run_dir(&config.home, game, theme),
        seeded.map(|s| s.words()),
    )
}

/// The theme's source folder (`GAMES/GAME/themes/THEME-src`), whose
/// `verdicts.jsonl` keeps a reject (GitHub issue 276): the one the run
/// is linked to, else the one in the games checkout. None when neither
/// is on this machine.
fn src_of(config: &Config, run: &Path, game: &str, theme: &str) -> Option<PathBuf> {
    pose::linked_source(run)
        .and_then(|s| s.parent().map(Path::to_path_buf))
        .or_else(|| {
            Some(
                config
                    .games
                    .as_deref()?
                    .join(game)
                    .join("themes")
                    .join(format!("{theme}-src")),
            )
        })
        .filter(|s| s.is_dir())
}

/// The candidate of `cell` whose sha256 starts with `prefix` (4
/// characters or more), else the pose's picked one, else its newest with
/// a picture. Err says why none is.
pub fn candidate_of(run: &Path, cell: &str, prefix: Option<&str>) -> Result<Candidate, String> {
    let all = pose::candidates(run, cell);
    match prefix.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) if p.len() < 4 => Err(format!(
            "{p}: name a candidate by 4 characters of its sha256 or more"
        )),
        Some(p) => {
            let hits: Vec<&Candidate> = all.iter().filter(|c| c.sha256.starts_with(p)).collect();
            match hits[..] {
                [one] => Ok(one.clone()),
                [] => Err(format!("{cell} has no candidate {p}")),
                _ => Err(format!("{p}: {} candidates of {cell} start so", hits.len())),
            }
        }
        None => {
            let picked = pose::read(run, cell).map(|r| r.picked).unwrap_or_default();
            let shown = |c: &&Candidate| !c.pruned && pose::picture(run, cell, &c.sha256).is_file();
            all.iter()
                .find(|c| !picked.is_empty() && c.sha256 == picked)
                .or_else(|| all.iter().rev().find(shown))
                .cloned()
                .ok_or_else(|| format!("{cell} has no candidate with a picture yet"))
        }
    }
}

/// The pose's frame size in game pixels, from the frame `gp theme
/// generate --enhance` kept.
fn game_size(run: &Path, cell: &str) -> Option<[u32; 2]> {
    pose::original_size(run, cell).map(|[w, h]| [w / GAME_SCALE, h / GAME_SCALE])
}

/// `img` made `w` by `h` by area averaging: each new pixel the mean of the
/// solid pixels its box covers, alpha the share of them that is solid.
/// Whole numbers.
pub fn shrink(img: &Rgba, w: u32, h: u32) -> Rgba {
    let mut out = Rgba::new(w.max(1), h.max(1));
    let (iw, ih) = (u64::from(img.width), u64::from(img.height));
    for y in 0..out.height {
        for x in 0..out.width {
            let x0 = u64::from(x) * iw / u64::from(out.width);
            let x1 = ((u64::from(x) + 1) * iw / u64::from(out.width)).max(x0 + 1);
            let y0 = u64::from(y) * ih / u64::from(out.height);
            let y1 = ((u64::from(y) + 1) * ih / u64::from(out.height)).max(y0 + 1);
            let (mut sum, mut solid, mut all) = ([0u64; 3], 0u64, 0u64);
            for sy in y0..y1.min(ih) {
                for sx in x0..x1.min(iw) {
                    let p = img.get(sx as u32, sy as u32);
                    all += 1;
                    if p[3] >= 128 {
                        solid += 1;
                        for c in 0..3 {
                            sum[c] += u64::from(p[c]);
                        }
                    }
                }
            }
            if solid > 0 {
                let m = |c: usize| ((sum[c] + solid / 2) / solid) as u8;
                out.set(x, y, [m(0), m(1), m(2), (solid * 255 / all) as u8]);
            }
        }
    }
    out
}

/// Each pixel of `img` as a square of `k` pixels.
pub fn enlarge(img: &Rgba, k: u32) -> Rgba {
    let k = k.max(1);
    let mut out = Rgba::new(img.width * k, img.height * k);
    for y in 0..out.height {
        for x in 0..out.width {
            out.set(x, y, img.get(x / k, y / k));
        }
    }
    out
}

/// A candidate as the stage draws it at the game's size: fitted whole into
/// the pose's `w` by `h` frame, standing on its bottom and centred across
/// (pose-editor.js, drawResult), then enlarged [`GAME_SCALE`] times so it
/// sits beside the original at the original's size.
pub fn as_drawn(img: &Rgba, [w, h]: [u32; 2]) -> Rgba {
    let (iw, ih) = (u64::from(img.width.max(1)), u64::from(img.height.max(1)));
    // The larger of the two fits: k = min(w/iw, h/ih), as fractions.
    let (dw, dh) = if u64::from(w) * ih <= u64::from(h) * iw {
        (u64::from(w), (ih * u64::from(w) / iw).max(1))
    } else {
        ((iw * u64::from(h) / ih).max(1), u64::from(h))
    };
    let small = shrink(img, dw as u32, dh as u32);
    let mut frame = Rgba::new(w, h);
    let left = (u64::from(w) - dw.min(u64::from(w))) / 2;
    let top = u64::from(h) - dh.min(u64::from(h));
    for y in 0..small.height {
        for x in 0..small.width {
            frame.set(x + left as u32, y + top as u32, small.get(x, y));
        }
    }
    enlarge(&frame, GAME_SCALE)
}

fn read_png(f: &Path) -> Option<Vec<u8>> {
    fs::read(f).ok()
}

/// The pose's outline as the calls send it (`pieces/CELL.outline.png`).
fn outline_path(run: &Path, cell: &str) -> PathBuf {
    run.join("pieces")
        .join(format!("{}.outline.png", pose::safe(cell)))
}

/// The raw output a candidate's call returned before gp snapped it to the
/// theme's palette and grid (GitHub issue 181): `poses/CELL/raw/SHA.png`,
/// named in the line's `settings.raw`. None for a candidate gp did not
/// snap.
pub fn raw_path(run: &Path, cell: &str, c: &Candidate) -> Option<PathBuf> {
    let raw = c.settings.get("raw").filter(|r| !r.is_empty())?;
    Some(
        run.join("poses")
            .join(pose::safe(cell))
            .join("raw")
            .join(format!("{}.png", pose::safe(raw))),
    )
}

/// The three pictures the stage draws of pose `cell` (report 115): the
/// original, candidate `c` (the picked one), and `c` as drawn at the
/// game's size. Each one there is, with its label.
pub fn stage_pictures(run: &Path, cell: &str, c: Option<&Candidate>) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    if let Some(b) = read_png(&pose::original_path(run, cell)) {
        out.push((
            format!("{cell}: the original, {GAME_SCALE} pixels a game pixel"),
            b,
        ));
    }
    let Some(c) = c else { return out };
    let f = pose::picture(run, cell, &c.sha256);
    let Some(b) = read_png(&f) else { return out };
    out.push((
        format!(
            "{cell}: candidate {} (round {}), as the model made it{}",
            pose::sha12(&c.sha256),
            c.round,
            if raw_path(run, cell, c).is_some() {
                " and gp snapped it"
            } else {
                ""
            }
        ),
        b.clone(),
    ));
    if let (Some(size), Ok(img)) = (game_size(run, cell), Rgba::from_png(&b)) {
        out.push((
            format!(
                "{cell}: candidate {} as the game draws it, {} by {} game pixels, {GAME_SCALE} pixels each",
                pose::sha12(&c.sha256),
                size[0],
                size[1]
            ),
            as_drawn(&img, size).png(),
        ));
    }
    out
}

fn with_pictures(mut r: Reply, pics: Vec<(String, Vec<u8>)>) -> Reply {
    for (l, b) in pics {
        r = r.with_image(l, b);
    }
    r
}

/// `picture_show`'s arguments.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ShowArgs {
    /// The game, by its folder's name in the games checkout.
    pub game: String,
    /// The theme, by its name.
    pub theme: String,
    /// The picture: a pose's cell (R01).
    pub cell: String,
    /// The candidate to draw as picked, by the start of its sha256
    /// (default: the picked one, else the newest).
    #[serde(default)]
    pub sha256: Option<String>,
}

/// `picture_show` (and its old name `pose_show`): the pose's record as
/// the pose editor shows it, with its proposals' reviews, and the stage's
/// three pictures.
pub fn show(config: &Config, a: ShowArgs) -> Result<Reply, String> {
    let (run, seeded) = run_of(config, &a.game, &a.theme);
    let mut v = pose::show(&run, &a.cell);
    if let Some(s) = seeded {
        v["seeded"] = json!(s);
    }
    let src = src_of(config, &run, &a.game, &a.theme);
    v["reviews"] = json!(reviews(&run, src.as_deref(), &a.cell));
    if let Some(n) = pose::review_note(&run, &a.cell) {
        v["review_note"] = json!(n);
    }
    let c = candidate_of(&run, &a.cell, a.sha256.as_deref()).ok();
    Ok(with_pictures(
        Reply::ok(v),
        stage_pictures(&run, &a.cell, c.as_ref()),
    ))
}

/// `candidate_show`'s arguments.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CandidateArgs {
    pub game: String,
    pub theme: String,
    /// The picture: a pose's cell (R01).
    pub cell: String,
    /// The candidate, by the start of its sha256 (default: the picked
    /// one, else the newest).
    #[serde(default)]
    pub sha256: Option<String>,
}

/// `candidate_show`: one candidate's line, its picture, the raw output
/// gp snapped it from (when it did), and the picture's original and
/// outline.
pub fn candidate(config: &Config, a: CandidateArgs) -> Result<Reply, String> {
    let (run, _) = run_of(config, &a.game, &a.theme);
    let src = src_of(config, &run, &a.game, &a.theme);
    let c = candidate_of(&run, &a.cell, a.sha256.as_deref())?;
    let raw = raw_path(&run, &a.cell, &c);
    let mut v = json!({
        "cell": a.cell,
        "candidate": c,
        "picked": pose::read(&run, &a.cell).is_some_and(|r| r.picked == c.sha256),
        "snapped": c.settings.get("snap"),
        "review": review_of(&run, src.as_deref(), &a.cell, &c.sha256),
    });
    let mut pics = stage_pictures(&run, &a.cell, Some(&c));
    if let Some(b) = raw.as_deref().and_then(read_png) {
        pics.push((
            format!(
                "{}: candidate {}'s raw output, before gp snapped it ({})",
                a.cell,
                pose::sha12(&c.sha256),
                c.settings.get("snap").map_or("", String::as_str)
            ),
            b,
        ));
    } else if raw.is_some() {
        v["raw_missing"] = json!("its raw output is not in this home's run folder");
    }
    if let Some(b) = read_png(&outline_path(&run, &a.cell)) {
        pics.push((
            format!("{}: the original's outline, as a call sends it", a.cell),
            b,
        ));
    }
    Ok(with_pictures(Reply::ok(v), pics))
}

/// Where the tools write a picture a command makes for them.
fn picture_dir(config: &Config) -> PathBuf {
    config.home.join("work").join("mcp-pictures")
}

/// A file name for what `what` names, the same for the same words.
fn named(what: &str) -> String {
    pose::sha_of(what)[..16].to_owned()
}

fn set(m: &mut Map<String, Value>, k: &str, v: impl Into<Value>) {
    m.insert(k.to_owned(), v.into());
}

fn set_some<T: Into<Value> + Clone>(m: &mut Map<String, Value>, k: &str, v: Option<&T>) {
    if let Some(v) = v {
        m.insert(k.to_owned(), v.clone().into());
    }
}

fn run_args(command: &str, args: Map<String, Value>) -> RunArgs {
    RunArgs {
        command: command.to_owned(),
        args,
        confirmed_by_person: false,
        ask_id: None,
        step: None,
        timeout_s: None,
    }
}

/// `actor_sheet`'s arguments.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SheetArgs {
    pub game: String,
    pub theme: String,
    /// The actor (its character's name): its poses, when no cell is
    /// named, and the sheet's first line.
    #[serde(default)]
    pub actor: Option<String>,
    /// The poses, by cell.
    #[serde(default)]
    pub cells: Vec<String>,
    /// A column for every candidate of each pose, oldest first.
    #[serde(default)]
    pub all: bool,
    /// The originals alone, once for each colour bank the board shows
    /// them in.
    #[serde(default)]
    pub banks: bool,
}

/// The command `actor_sheet` runs, with the file it writes.
pub fn sheet_command(a: &SheetArgs, out: &Path) -> RunArgs {
    let mut m = Map::new();
    set(&mut m, "game", a.game.clone());
    set(&mut m, "theme", a.theme.clone());
    if !a.cells.is_empty() {
        set(&mut m, "cells", json!(a.cells));
    }
    set_some(&mut m, "character", a.actor.as_ref());
    if a.all {
        set(&mut m, "all", true);
    }
    if a.banks {
        set(&mut m, "banks", true);
    }
    set(&mut m, "out", out.display().to_string());
    run_args("theme pose sheet", m)
}

/// `actor_sheet`: `gp theme pose sheet` written to a file of the home's
/// and returned as a picture.
pub fn sheet(config: &Config, a: SheetArgs) -> Result<Reply, String> {
    if a.actor.is_none() && a.cells.is_empty() {
        return Err("name the actor, or the poses by cell".to_owned());
    }
    let out = picture_dir(config).join(format!(
        "sheet-{}.png",
        named(&format!(
            "{} {} {:?} {:?} {} {}",
            a.game, a.theme, a.actor, a.cells, a.all, a.banks
        ))
    ));
    fs::create_dir_all(picture_dir(config)).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&out);
    let r = crate::run::run(config, sheet_command(&a, &out))?;
    let label = format!(
        "the sheet of {}: each pose's original on top, its candidate under it",
        a.actor.as_deref().unwrap_or("the poses named")
    );
    Ok(match read_png(&out) {
        Some(b) => r.with_image(label, b),
        None => r,
    })
}

/// `actor_make`'s arguments: `gp theme pose make`'s, with the spec given
/// here.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MakeArgs {
    pub game: String,
    pub theme: String,
    /// The actor the poses are made for (its record in THEME-src/actors).
    #[serde(default)]
    pub actor: Option<String>,
    /// The character's name, in place of an actor.
    #[serde(default)]
    pub character: Option<String>,
    /// The cells and their pose sentences, as the spec file of gp theme
    /// pose make holds them: {"Y01": {"pose": "..."}, ...}. Left out with
    /// `clip`.
    #[serde(default)]
    pub spec: Value,
    /// In place of spec: draw one pose of the actor as a clip, its pictures
    /// cut as one from a video (gp theme pose clip). It needs `actor`.
    #[serde(default)]
    pub clip: Option<ClipSpec>,
    /// In place of spec: start a new character from words, his first
    /// still made from `describe` alone, for a character with no original
    /// sprite (gp theme actor new). It needs `actor`.
    #[serde(default)]
    pub new: Option<NewSpec>,
    /// In place of spec: make the missing and stale clips of the actor's
    /// set of moves, each one paid call, after one yes to the lot (gp
    /// theme actor moves make). It needs `actor`.
    #[serde(default)]
    pub moves: Option<MovesSpec>,
    /// What the character is, features and colours, in a sentence.
    #[serde(default)]
    pub describe: Option<String>,
    /// The colour bank the game draws the character in, 0 to 3.
    #[serde(default)]
    pub bank: Option<u8>,
    /// Make CELL first and keep it as the character's look.
    #[serde(default)]
    pub look_first: Option<String>,
    /// With look_first: make CELL alone and stop.
    #[serde(default)]
    pub first_only: bool,
    /// With look_first: leave CELL as kept and make the rest.
    #[serde(default)]
    pub rest_only: bool,
    /// A pose not in the spec whose picture every pose sends as @look.
    #[serde(default)]
    pub look: Option<String>,
    /// The scene of the poses.
    #[serde(default)]
    pub scene: Option<String>,
    /// Make approved poses again: only on the owner's word.
    #[serde(default)]
    pub redo: bool,
    /// Print the plan and its cost and pay for nothing (the default).
    /// False makes the calls, after the person's yes to the cost.
    #[serde(default = "yes")]
    pub dry_run: bool,
    /// As gp_run's: only after the person said yes to this cost in this
    /// conversation.
    #[serde(default)]
    pub confirmed_by_person: bool,
    /// The ask a refusal gave, when calling again after the person
    /// answered it on the page.
    #[serde(default)]
    pub ask_id: Option<String>,
}

fn yes() -> bool {
    true
}

/// `actor_make`'s `clip`: `gp theme pose clip`'s flags. What it is shown
/// for is one of pose, play and sprite, and what it is made from one of
/// video, frames_dir, words and task, or of `move`. Only words and move
/// pay for a call, and `redo` with none of them, which sends the clip's
/// kept recipe again unchanged.
#[derive(Debug, Deserialize, serde::Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all(serialize = "kebab-case"))]
pub struct ClipSpec {
    /// The pose of a version 2 actor it is shown for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose: Option<String>,
    /// The pose sequence the game's code starts by name: ENTITY.NAME.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play: Option<String>,
    /// The board's sprite, for a version 1 actor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite: Option<String>,
    /// The clip's name (default: the actor's and what it is shown for).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The pose or picture its size and foot point come from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still: Option<String>,
    /// A video file on this machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<String>,
    /// A folder of PNG frames, and its frames a second.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    /// Make the video with one paid Runway call: what the actor does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    /// Make the video with one paid Runway call a move of the library
    /// drives (gp move): the character does what its performer does.
    /// `words` are then more words for the prompt, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#move: Option<String>,
    /// With move: the part of the move's video its performer is in,
    /// "X,Y,W,H" in the video's pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub move_crop: Option<String>,
    /// With move: what is behind the character, in words, in place of the
    /// flat ground. Nothing is then cut away from behind the figure, and
    /// the clip is sized by its figure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<String>,
    /// Take up a call already paid for, by its task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// With words or move: the model, the video's seconds, its W:H and,
    /// with words, its seed. With move the model is kling_4 or
    /// kling_4_flash, and with `redo` alone it sends the kept recipe on
    /// that model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    /// With words: the ground, the flat colour behind the figure: magenta,
    /// green, blue, cyan or yellow (default: the character's kept one,
    /// else the one farthest from the figure's hues). Kept for the
    /// character when the clip is made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<String>,
    /// How many pictures (default 12), or how many a second of the video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate: Option<f64>,
    /// Where in the video it starts and ends, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<f64>,
    /// It goes round and round: its last picture runs on into its first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub r#loop: bool,
    /// It stays on its last picture.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stay: bool,
    /// Game frames a picture (default: the video's own speed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold: Option<u32>,
    /// The background's colour, RRGGBB (default: read from the frame).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub near: Option<u32>,
    /// The figure's height in game pixels (default: the still's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    /// Write the clip, or the frame a call starts from, to this file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview: Option<String>,
}

/// `actor_make`'s `new`: `gp theme actor new`'s flags. All may be left
/// out: `{}` makes the still with gp's defaults.
#[derive(Debug, Default, Deserialize, serde::Serialize, JsonSchema)]
#[serde(deny_unknown_fields, rename_all(serialize = "kebab-case"))]
pub struct NewSpec {
    /// What stays his in every later picture ("round glasses, a red
    /// scarf").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look_features: Option<String>,
    /// The body of the game's data layer he is drawn for, and its pose
    /// (default: the body of his name or the only one, and its first
    /// pose).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pose: Option<String>,
    /// The pose's box in game pixels, "W,H" (default: the size of the
    /// game's own picture of the pose).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    /// The flat colour behind him: magenta, green, blue, cyan or yellow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<String>,
    /// The model (default gen4_image) and the picture's W:H.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ratio: Option<String>,
    /// The theme's shared words, for a theme that keeps none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub global: Option<String>,
    /// For a theme made here: its pictures' pixels a game pixel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
}

/// `actor_make`'s `moves`: `gp theme actor moves make`'s flags. `{}`
/// makes a draft of each missing or stale clip of the set.
#[derive(Debug, Default, Deserialize, serde::Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MovesSpec {
    /// Only these clips of the set, by name with commas between.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only: Option<String>,
    /// Make each on its final model, and each draft final (default: a
    /// draft of each, on the set's draft model).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub r#final: bool,
    /// Stop before a call would take the run past this many credits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget: Option<u32>,
}

/// The command `actor_make` runs for a character's set of moves.
pub fn moves_command(a: &MakeArgs, s: &MovesSpec) -> Result<RunArgs, String> {
    let Some(actor) = &a.actor else {
        return Err("a set of moves is an actor's: say `actor`".to_owned());
    };
    let Value::Object(mut m) = serde_json::to_value(s).map_err(|e| e.to_string())? else {
        return Err("moves is an object".to_owned());
    };
    set(&mut m, "game", a.game.clone());
    set(&mut m, "theme", a.theme.clone());
    set(&mut m, "actor", actor.clone());
    set(&mut m, if a.dry_run { "dry-run" } else { "yes" }, true);
    Ok(RunArgs {
        confirmed_by_person: a.confirmed_by_person,
        ask_id: a.ask_id.clone(),
        ..run_args("theme actor moves make", m)
    })
}

/// The command `actor_make` runs for a new character. `redo` with no
/// `describe` sends the pose's kept recipe again.
pub fn new_command(a: &MakeArgs, n: &NewSpec) -> Result<RunArgs, String> {
    let Some(actor) = &a.actor else {
        return Err("a new character is an actor: say `actor`".to_owned());
    };
    let Value::Object(mut m) = serde_json::to_value(n).map_err(|e| e.to_string())? else {
        return Err("new is an object".to_owned());
    };
    set(&mut m, "game", a.game.clone());
    set(&mut m, "theme", a.theme.clone());
    set(&mut m, "actor", actor.clone());
    set_some(&mut m, "describe", a.describe.as_ref());
    if a.redo {
        set(&mut m, "redo", true);
    }
    set(&mut m, if a.dry_run { "dry-run" } else { "yes" }, true);
    Ok(RunArgs {
        confirmed_by_person: a.confirmed_by_person,
        ask_id: a.ask_id.clone(),
        ..run_args("theme actor new", m)
    })
}

/// The command `actor_make` runs for a clip.
pub fn clip_command(a: &MakeArgs, c: &ClipSpec) -> Result<RunArgs, String> {
    let Some(actor) = &a.actor else {
        return Err("a clip is of an actor: say `actor`".to_owned());
    };
    let Value::Object(mut m) = serde_json::to_value(c).map_err(|e| e.to_string())? else {
        return Err("clip is an object".to_owned());
    };
    set(&mut m, "game", a.game.clone());
    set(&mut m, "theme", a.theme.clone());
    set(&mut m, "actor", actor.clone());
    if a.redo {
        set(&mut m, "redo", true);
    }
    if a.dry_run {
        set(&mut m, "dry-run", true);
    } else if c.words.is_some()
        || c.r#move.is_some()
        || (a.redo && c.video.is_none() && c.frames_dir.is_none() && c.task.is_none())
    {
        set(&mut m, "yes", true);
    }
    Ok(RunArgs {
        confirmed_by_person: a.confirmed_by_person,
        ask_id: a.ask_id.clone(),
        ..run_args("theme pose clip", m)
    })
}

/// The command `actor_make` runs, with the spec in `spec_file`.
pub fn make_command(a: &MakeArgs, spec_file: &Path) -> RunArgs {
    let mut m = Map::new();
    set(&mut m, "game", a.game.clone());
    set(&mut m, "theme", a.theme.clone());
    set_some(&mut m, "actor", a.actor.as_ref());
    set_some(&mut m, "character", a.character.as_ref());
    set(&mut m, "spec", spec_file.display().to_string());
    set_some(&mut m, "describe", a.describe.as_ref());
    if let Some(b) = a.bank {
        set(&mut m, "bank", u64::from(b));
    }
    set_some(&mut m, "look-first", a.look_first.as_ref());
    set_some(&mut m, "look", a.look.as_ref());
    set_some(&mut m, "scene", a.scene.as_ref());
    for (k, on) in [
        ("first-only", a.first_only),
        ("rest-only", a.rest_only),
        ("redo", a.redo),
    ] {
        if on {
            set(&mut m, k, true);
        }
    }
    if a.dry_run {
        set(&mut m, "dry-run", true);
    } else {
        set(&mut m, "yes", true);
    }
    RunArgs {
        confirmed_by_person: a.confirmed_by_person,
        ask_id: a.ask_id.clone(),
        ..run_args("theme pose make", m)
    }
}

/// `actor_make`: the spec kept as a file named by its words (so the same
/// call asks the same question), then `gp theme pose make` through gp_run.
/// With `clip`, `gp theme pose clip`; with `new`, `gp theme actor new`;
/// with `moves`, `gp theme actor moves make`.
pub fn make(config: &Config, a: MakeArgs) -> Result<Reply, String> {
    if let Some(c) = &a.clip {
        return crate::run::run(config, clip_command(&a, c)?);
    }
    if let Some(n) = &a.new {
        return crate::run::run(config, new_command(&a, n)?);
    }
    if let Some(s) = &a.moves {
        return crate::run::run(config, moves_command(&a, s)?);
    }
    if !a.spec.is_object() {
        return Err("spec is an object of cells: {\"Y01\": {\"pose\": \"...\"}}".to_owned());
    }
    let text = serde_json::to_string_pretty(&a.spec).map_err(|e| e.to_string())?;
    let dir = config.home.join("work").join("mcp-specs");
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let f = dir.join(format!("{}.json", named(&text)));
    fs::write(&f, &text).map_err(|e| format!("writing {}: {e}", f.display()))?;
    crate::run::run(config, make_command(&a, &f))
}

/// `picture_edit`'s arguments: `gp theme pose edit`'s.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EditArgs {
    pub game: String,
    pub theme: String,
    /// The picture: a pose's cell, or an element's id with `element`.
    pub cell: String,
    /// The picture is an element of the theme's source, not a pose.
    #[serde(default)]
    pub element: bool,
    /// The candidate to edit, by the start of its sha256.
    #[serde(default)]
    pub from: Option<String>,
    /// Boxes of the region, each [x, y, w, h] in the candidate's pixels
    /// (the pose workspace's dragged boxes).
    #[serde(default)]
    pub boxes: Vec<[u32; 4]>,
    /// Parts of the figure the region is, by the sprite's name or its
    /// number from 1 (a pose's sheet cell lists them).
    #[serde(default)]
    pub parts: Vec<String>,
    /// Colours of the original the region is, each RRGGBB or RRGGBB:NEAR.
    #[serde(default)]
    pub colours: Vec<String>,
    /// What the region should show, in a sentence or two.
    pub words: String,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub quality: Option<String>,
    #[serde(default)]
    pub count: Option<u32>,
    /// Keep the result as the model made it: no snap to the theme's
    /// palette and grid for this call (recorded on the candidate).
    #[serde(default)]
    pub no_snap: bool,
    /// The owner said to make this approved pose again.
    #[serde(default)]
    pub redo: bool,
    /// Show the region and the cost and pay for nothing (the default).
    #[serde(default = "yes")]
    pub dry_run: bool,
    #[serde(default)]
    pub confirmed_by_person: bool,
    #[serde(default)]
    pub ask_id: Option<String>,
}

/// The command `picture_edit` runs, with the region tinted into `preview`.
pub fn edit_command(a: &EditArgs, preview: &Path) -> RunArgs {
    let mut m = Map::new();
    set(&mut m, "game", a.game.clone());
    set(&mut m, "theme", a.theme.clone());
    set(&mut m, "cell", a.cell.clone());
    set_some(&mut m, "from", a.from.as_ref());
    if !a.boxes.is_empty() {
        let b: Vec<String> = a
            .boxes
            .iter()
            .map(|[x, y, w, h]| format!("{x},{y},{w},{h}"))
            .collect();
        set(&mut m, "box", json!(b));
    }
    if !a.parts.is_empty() {
        set(&mut m, "part", json!(a.parts));
    }
    if !a.colours.is_empty() {
        set(&mut m, "colour", json!(a.colours));
    }
    set(&mut m, "words", a.words.clone());
    set_some(&mut m, "model", a.model.as_ref());
    set_some(&mut m, "quality", a.quality.as_ref());
    if let Some(n) = a.count {
        set(&mut m, "count", u64::from(n));
    }
    for (k, on) in [
        ("element", a.element),
        ("no-snap", a.no_snap),
        ("redo", a.redo),
    ] {
        if on {
            set(&mut m, k, true);
        }
    }
    set(&mut m, "preview", preview.display().to_string());
    if a.dry_run {
        set(&mut m, "dry-run", true);
    } else {
        set(&mut m, "yes", true);
    }
    RunArgs {
        confirmed_by_person: a.confirmed_by_person,
        ask_id: a.ask_id.clone(),
        ..run_args("theme pose edit", m)
    }
}

/// `picture_edit`: `gp theme pose edit` through gp_run, with the picture
/// the region is tinted on.
pub fn edit(config: &Config, a: EditArgs) -> Result<Reply, String> {
    fs::create_dir_all(picture_dir(config)).map_err(|e| e.to_string())?;
    let preview = picture_dir(config).join(format!(
        "region-{}.png",
        named(&format!("{} {} {}", a.game, a.theme, a.cell))
    ));
    let _ = fs::remove_file(&preview);
    let r = crate::run::run(config, edit_command(&a, &preview))?;
    Ok(match read_png(&preview) {
        Some(b) => r.with_image(
            format!(
                "{}: the region, tinted yellow on the picture edited",
                a.cell
            ),
            b,
        ),
        None => r,
    })
}

/// The review a proposal gets: what the person answered after it, in the
/// run's `verdicts.jsonl` or, for a reject, as a refuse verdict in the
/// theme's source (`src`; gp_theme_records::verdict::rejections).
pub fn review_of(run: &Path, src: Option<&Path>, cell: &str, sha: &str) -> Value {
    let proposed = fs::read_to_string(run.join(PROPOSALS))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .rfind(|p| p["cell"].as_str() == Some(cell) && p["sha256"].as_str() == Some(sha));
    let Some(p) = proposed else {
        return Value::Null;
    };
    let after = p["at_ms"].as_u64().unwrap_or(0);
    let lines: Vec<Value> = fs::read_to_string(run.join("verdicts.jsonl"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .collect();
    let answer = lines
        .iter()
        .filter(|v| v["cell"].as_str() == Some(cell) && v["at_ms"].as_u64().unwrap_or(0) >= after)
        .rfind(|v| {
            v["pictures"]
                .as_array()
                .is_some_and(|ps| ps.iter().any(|x| x["sha256"].as_str() == Some(sha)))
        });
    // A reject: a refuse verdict on this candidate, newer than the answer.
    let run_at = lines.iter().filter_map(|v| v["at_ms"].as_u64()).collect();
    let vs = src.and_then(|s| verdict::read(s).ok()).unwrap_or_default();
    let asset = verdict::pose(cell);
    let rejected = verdict::rejections(&vs, &run_at)
        .into_iter()
        .filter(|v| v.what.asset == asset && v.what.sha256 == sha && v.at_ms >= after)
        .max_by_key(|v| v.at_ms)
        .filter(|r| answer.is_none_or(|a| r.at_ms >= a["at_ms"].as_u64().unwrap_or(0)));
    let (state, note) = match (&answer, rejected) {
        (_, Some(r)) => ("rejected", Some(r.reason.as_str())),
        (None, None) => ("waiting", None),
        (Some(v), None) if v["kind"] == "approved" => ("approved", v["words"].as_str()),
        (Some(v), None) if v["kind"] == "sent_back" => {
            let w = v["words"].as_str().unwrap_or("");
            if w.trim().to_lowercase().starts_with(pose::REJECTED) {
                ("rejected", Some(w))
            } else {
                ("changes requested", Some(w))
            }
        }
        (Some(v), None) => (
            v["kind"].as_str().unwrap_or("answered"),
            v["words"].as_str(),
        ),
    };
    json!({
        "proposed": p,
        "state": state,
        "note": note,
    })
}

/// Every proposal of pose `cell` with its review, oldest first.
pub fn reviews(run: &Path, src: Option<&Path>, cell: &str) -> Vec<Value> {
    let mut seen: Vec<String> = Vec::new();
    for p in fs::read_to_string(run.join(PROPOSALS))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|p| p["cell"].as_str() == Some(cell))
    {
        if let Some(s) = p["sha256"].as_str()
            && !seen.iter().any(|x| x == s)
        {
            seen.push(s.to_owned());
        }
    }
    seen.iter().map(|s| review_of(run, src, cell, s)).collect()
}

/// `candidate_propose`'s arguments.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProposeArgs {
    pub game: String,
    pub theme: String,
    /// The picture: a pose's cell (R01).
    pub cell: String,
    /// The candidate proposed, by the start of its sha256.
    pub sha256: String,
    /// Why, in a sentence for the person: what it gets right against the
    /// original, and anything still wrong.
    pub why: String,
}

/// Keeps a proposal: a line of the run's [`PROPOSALS`].
pub fn propose_in(run: &Path, cell: &str, prefix: &str, why: &str) -> Result<Value, String> {
    if why.trim().is_empty() {
        return Err("say why, in a sentence for the person".to_owned());
    }
    let c = candidate_of(run, cell, Some(prefix))?;
    if c.pruned {
        return Err(format!(
            "{cell}: candidate {} was pruned, so its picture is gone",
            pose::sha12(&c.sha256)
        ));
    }
    let line = json!({
        "at_ms": crate::asks::now_ms(),
        "cell": cell,
        "sha256": c.sha256,
        "round": c.round,
        "why": why.trim(),
        "by": "agent",
    });
    gp_evidence::jsonl::append_value(&run.join(PROPOSALS), &line)
        .map_err(|e| format!("writing {}: {e}", run.join(PROPOSALS).display()))?;
    Ok(line)
}

/// `candidate_propose`: the agent's proposed candidate for the person's
/// review. It approves nothing.
pub fn propose(config: &Config, a: ProposeArgs) -> Result<Reply, String> {
    let (run, _) = run_of(config, &a.game, &a.theme);
    let line = propose_in(&run, &a.cell, &a.sha256, &a.why)?;
    let sha = line["sha256"].as_str().unwrap_or_default().to_owned();
    let c = candidate_of(&run, &a.cell, Some(&sha))?;
    let v = json!({
        "proposed": line,
        "review": {
            "answers": ["approve", "request_changes", "reject"],
            "where": format!("screen.html?page=pending&look={} under gp serve's page for {}: APPROVE, or SEND BACK with their words (a note that starts \"{}\" rejects)", a.theme, a.game, pose::REJECTED),
            "in_chat": "candidate_review with their answer and their words",
            "then": "a Request changes note goes into the next paid call's words for this picture",
        },
        "said": format!(
            "Proposed {} round {} ({}) for the person's review; nothing is approved.",
            a.cell,
            c.round,
            pose::sha12(&c.sha256)
        ),
    });
    Ok(with_pictures(
        Reply::ok(v),
        stage_pictures(&run, &a.cell, Some(&c)),
    ))
}

/// The person's answer to a review.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, serde::Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Approve,
    RequestChanges,
    Reject,
}

/// `candidate_review`'s arguments.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewArgs {
    pub game: String,
    pub theme: String,
    /// The picture: a pose's cell (R01).
    pub cell: String,
    /// The candidate the person answered about, by the start of its
    /// sha256.
    pub sha256: String,
    /// What the person answered: approve, request_changes or reject.
    pub answer: Answer,
    /// The person's own words. Needed for request_changes: they go into
    /// the next paid call for the picture.
    #[serde(default)]
    pub note: Option<String>,
}

/// The commands that enter a review's answer, in order: the person's
/// word kept as a verdict (`gp theme pending say`), and for an approval
/// the approval itself (`gp theme pose approve`, which fits the picture
/// and makes the patch for the games checkout). A reject is one refuse
/// verdict (`gp theme verdict give`).
pub fn review_commands(a: &ReviewArgs, sha: &str) -> Result<Vec<RunArgs>, String> {
    let note = a.note.as_deref().map(str::trim).unwrap_or("");
    let base = |m: &mut Map<String, Value>| {
        set(m, "game", a.game.clone());
        set(m, "theme", a.theme.clone());
    };
    let mut say = Map::new();
    base(&mut say);
    Ok(match a.answer {
        Answer::Approve => {
            let named = format!("{}={sha}", a.cell);
            set(&mut say, "approved", json!([named]));
            if !note.is_empty() {
                set(&mut say, "words", note.to_owned());
            }
            let mut approve = Map::new();
            base(&mut approve);
            set(&mut approve, "cells", json!([named]));
            vec![
                run_args("theme pending say", say),
                run_args("theme pose approve", approve),
            ]
        }
        Answer::RequestChanges => {
            if note.is_empty() {
                return Err(
                    "request_changes needs the person's note: it goes into the next call's words"
                        .to_owned(),
                );
            }
            if note.to_lowercase().starts_with(pose::REJECTED) {
                return Err(format!(
                    "a note that starts \"{}\" is a rejection: give answer reject",
                    pose::REJECTED
                ));
            }
            set(&mut say, "sent-back", json!([a.cell, note]));
            vec![run_args("theme pending say", say)]
        }
        Answer::Reject => {
            let words = if note.is_empty() {
                format!("{}.", pose::REJECTED)
            } else {
                format!("{}: {note}", pose::REJECTED)
            };
            // A reject is the verdict type's own kind for it (GitHub issue
            // 276): a refusal of this version, with the person's words,
            // and no send-back. The pending list and candidate_show read
            // it as a rejection (gp_theme_records::verdict::rejections).
            let mut refuse = Map::new();
            base(&mut refuse);
            set(&mut refuse, "kind", verdict::Kind::Refuse.name());
            set(&mut refuse, "asset", verdict::pose(&a.cell));
            set(&mut refuse, "sha", sha.to_owned());
            set(&mut refuse, "reason", words);
            set(&mut refuse, "given", "chat");
            vec![run_args("theme verdict give", refuse)]
        }
    })
}

/// `candidate_review`: enters the person's answer to a review through the
/// verdict path. Enter only what the person said.
pub fn review(config: &Config, a: ReviewArgs) -> Result<Reply, String> {
    let (run, _) = run_of(config, &a.game, &a.theme);
    let c = candidate_of(&run, &a.cell, Some(&a.sha256))?;
    let mut ran = Vec::new();
    for cmd in review_commands(&a, &c.sha256)? {
        let what = cmd.command.clone();
        let r = crate::run::run(config, cmd)?;
        let failed = r.is_error || r.json["exit"].as_i64().is_some_and(|e| e != 0);
        ran.push(json!({"command": what, "reply": r.json}));
        if failed {
            return Ok(Reply::refused(json!({
                "error": format!("gp {what} did not enter the answer; nothing after it ran"),
                "ran": ran,
            })));
        }
    }
    Ok(Reply::ok(json!({
        "cell": a.cell,
        "candidate": c.sha256,
        "answer": a.answer,
        "ran": ran,
        "review": review_of(&run, src_of(config, &run, &a.game, &a.theme).as_deref(), &a.cell, &c.sha256),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, c: [u8; 4]) -> Rgba {
        let mut p = Rgba::new(w, h);
        p.pixels.fill(c);
        p
    }

    #[test]
    fn a_picture_shrinks_by_its_boxes_mean_and_enlarges_by_squares() {
        let mut img = Rgba::new(4, 2);
        img.set(0, 0, [100, 0, 0, 255]);
        img.set(1, 0, [200, 0, 0, 255]);
        img.set(0, 1, [100, 0, 0, 255]);
        let s = shrink(&img, 2, 1);
        // Three solid of four: their mean, alpha three quarters.
        assert_eq!(s.get(0, 0), [133, 0, 0, 191]);
        assert_eq!(s.get(1, 0), [0, 0, 0, 0]);
        let e = enlarge(&s, 3);
        assert_eq!((e.width, e.height), (6, 3));
        assert_eq!(e.get(2, 2), s.get(0, 0));
        assert_eq!(e.get(3, 0), s.get(1, 0));
    }

    #[test]
    fn as_drawn_stands_the_picture_on_the_frames_bottom_at_the_games_size() {
        // A wide picture in a square frame: as wide as the frame, on its
        // bottom.
        let img = solid(40, 20, [9, 9, 9, 255]);
        let d = as_drawn(&img, [8, 8]);
        assert_eq!((d.width, d.height), (8 * GAME_SCALE, 8 * GAME_SCALE));
        assert_eq!(d.get(0, 0)[3], 0);
        assert_eq!(d.get(0, 8 * GAME_SCALE - 1), [9, 9, 9, 255]);
        // The top half is clear: the picture is 4 game pixels tall.
        assert_eq!(d.get(4, 3 * GAME_SCALE)[3], 0);
        assert_eq!(d.get(4, 4 * GAME_SCALE)[3], 255);
    }

    fn run_with(cell: &str, n: usize) -> (tempfile::TempDir, PathBuf, Vec<Candidate>) {
        let d = tempfile::tempdir().unwrap();
        let run = d.path().join("run");
        fs::create_dir_all(run.join("poses")).unwrap();
        let mut out = Vec::new();
        for k in 0..n {
            let f = run.join(format!("r{k}.png"));
            fs::write(&f, solid(4, 4, [k as u8, 1, 2, 255]).png()).unwrap();
            let made = pose::Made {
                model: "seedream5.5",
                credits: 4,
                outline: None,
                prompt: "Draw him.",
                refs: vec![],
            };
            out.push(pose::add_candidate(&run, cell, &f, &made).unwrap());
        }
        (d, run, out)
    }

    #[test]
    fn a_candidate_is_found_by_its_prefix_else_the_picked_else_the_newest() {
        let (_d, run, c) = run_with("R01", 2);
        assert_eq!(candidate_of(&run, "R01", None).unwrap(), c[1]);
        assert_eq!(
            candidate_of(&run, "R01", Some(&c[0].sha256[..6])).unwrap(),
            c[0]
        );
        assert!(candidate_of(&run, "R01", Some("ab")).is_err());
        assert!(candidate_of(&run, "R01", Some("zzzz")).is_err());
        pose::approve(&run, "R01", Some(&c[0].sha256)).unwrap();
        assert_eq!(candidate_of(&run, "R01", None).unwrap(), c[0]);
        assert!(candidate_of(&run, "R02", None).is_err());
    }

    #[test]
    fn the_stage_pictures_are_the_original_the_candidate_and_as_drawn() {
        let (_d, run, c) = run_with("R01", 1);
        // No original kept: the candidate alone, with no game size.
        let p = stage_pictures(&run, "R01", Some(&c[0]));
        assert_eq!(
            p.len(),
            1,
            "{:?}",
            p.iter().map(|x| &x.0).collect::<Vec<_>>()
        );
        // With the frame and the original kept, all three.
        fs::create_dir_all(run.join("poses/R01")).unwrap();
        fs::write(run.join("poses/R01/frame.json"), r#"{"size": [2, 2]}"#).unwrap();
        fs::write(
            pose::original_path(&run, "R01"),
            solid(8, 8, [1, 1, 1, 255]).png(),
        )
        .unwrap();
        let p = stage_pictures(&run, "R01", Some(&c[0]));
        assert_eq!(p.len(), 3);
        assert!(p[0].0.contains("original"));
        assert!(p[2].0.contains("as the game draws it"));
        let drawn = Rgba::from_png(&p[2].1).unwrap();
        assert_eq!((drawn.width, drawn.height), (8, 8));
    }

    #[test]
    fn a_proposal_waits_until_the_persons_answer_and_a_note_goes_into_the_next_call() {
        let (_d, run, c) = run_with("R01", 2);
        assert!(propose_in(&run, "R01", &c[1].sha256[..8], " ").is_err());
        propose_in(&run, "R01", &c[1].sha256[..8], "The face is right.").unwrap();
        assert_eq!(
            review_of(&run, None, "R01", &c[1].sha256)["state"],
            "waiting"
        );
        assert_eq!(review_of(&run, None, "R01", &c[0].sha256), Value::Null);
        // The person sends it back with a note: changes requested, and
        // the next call's words carry it.
        let back = json!({"at_ms": crate::asks::now_ms() + 5, "kind": "sent_back", "cell": "R01",
            "pictures": [{"sha256": c[1].sha256, "round": 2}], "words": "a smaller hat", "by": "chat"});
        gp_evidence::jsonl::append_value(&run.join("verdicts.jsonl"), &back).unwrap();
        let r = review_of(&run, None, "R01", &c[1].sha256);
        assert_eq!(r["state"], "changes requested");
        assert_eq!(r["note"], "a smaller hat");
        assert_eq!(
            pose::review_note(&run, "R01").as_deref(),
            Some("a smaller hat")
        );
        assert!(
            pose::with_review_note(&run, "R01", "Draw him.")
                .ends_with("Change this from the picture before: a smaller hat.")
        );
        assert_eq!(reviews(&run, None, "R01").len(), 1);
        // A rejection is no note for a call.
        let no = json!({"at_ms": crate::asks::now_ms() + 10, "kind": "sent_back", "cell": "R01",
            "pictures": [{"sha256": c[1].sha256, "round": 2}], "words": "rejected: not him", "by": "chat"});
        gp_evidence::jsonl::append_value(&run.join("verdicts.jsonl"), &no).unwrap();
        assert_eq!(
            review_of(&run, None, "R01", &c[1].sha256)["state"],
            "rejected"
        );
        assert_eq!(pose::review_note(&run, "R01"), None);
    }

    #[test]
    fn a_note_is_taken_by_the_first_call_made_after_it() {
        let (_d, run, _) = run_with("R01", 1);
        let back = json!({"at_ms": 1, "kind": "sent_back", "cell": "R01",
            "pictures": [], "words": "a smaller hat", "by": "page"});
        gp_evidence::jsonl::append_value(&run.join("verdicts.jsonl"), &back).unwrap();
        // The candidate was made after the send-back: the note is taken.
        assert_eq!(pose::review_note(&run, "R01"), None);
        assert_eq!(
            pose::with_review_note(&run, "R01", "Draw him."),
            "Draw him."
        );
    }

    fn review_args(answer: Answer, note: Option<&str>) -> ReviewArgs {
        ReviewArgs {
            game: "agame".into(),
            theme: "alook".into(),
            cell: "R01".into(),
            sha256: "abcd".into(),
            answer,
            note: note.map(str::to_owned),
        }
    }

    #[test]
    fn a_review_is_entered_by_the_verdict_commands() {
        let a = review_commands(&review_args(Answer::Approve, Some("yes")), "abcd").unwrap();
        assert_eq!(
            a.iter().map(|c| c.command.as_str()).collect::<Vec<_>>(),
            ["theme pending say", "theme pose approve"]
        );
        assert_eq!(a[0].args["approved"], json!(["R01=abcd"]));
        assert_eq!(a[1].args["cells"], json!(["R01=abcd"]));
        let r =
            review_commands(&review_args(Answer::RequestChanges, Some("no hat")), "abcd").unwrap();
        assert_eq!(r[0].args["sent-back"], json!(["R01", "no hat"]));
        assert!(review_commands(&review_args(Answer::RequestChanges, None), "abcd").is_err());
        let x = review_commands(&review_args(Answer::Reject, None), "abcd").unwrap();
        assert_eq!(x[0].args["reason"], json!("rejected."));
    }

    /// GitHub issue 276: a reject is a refusal verdict of the candidate's
    /// version, with the person's words, given in chat: the verdict
    /// type's own kind, and no send-back.
    #[test]
    fn a_reject_gives_a_refuse_verdict_on_the_candidate() {
        let sha = "ab".repeat(32);
        let x = review_commands(&review_args(Answer::Reject, Some("not him")), &sha).unwrap();
        assert_eq!(
            x.iter().map(|c| c.command.as_str()).collect::<Vec<_>>(),
            ["theme verdict give"]
        );
        assert!(x.iter().all(|c| c.args.get("sent-back").is_none()));
        let g = &x[0].args;
        assert_eq!(
            (&g["game"], &g["theme"], &g["kind"], &g["asset"]),
            (
                &json!("agame"),
                &json!("alook"),
                &json!("refuse"),
                &json!("pose/R01")
            )
        );
        assert_eq!(g["sha"], json!(sha));
        assert_eq!(g["reason"], json!("rejected: not him"));
        assert_eq!(g["given"], json!("chat"));
        assert_eq!(verdict::Kind::named("refuse"), Some(verdict::Kind::Refuse));
    }

    /// GitHub issue 276: a reject kept as a refuse verdict in the theme's
    /// source shows as rejected, with the person's words, and its copy of
    /// an old run line's turned-down round does not.
    #[test]
    fn a_refuse_verdict_in_the_source_shows_the_candidate_rejected() {
        let (d, run, c) = run_with("R01", 2);
        let src = d.path().join("alook-src");
        fs::create_dir_all(&src).unwrap();
        propose_in(&run, "R01", &c[1].sha256[..8], "The face is right.").unwrap();
        let r = verdict::Verdict::new(
            &verdict::pose("R01"),
            &c[1].sha256,
            verdict::Kind::Refuse,
            "rejected: not him",
            verdict::OWNER,
            crate::asks::now_ms() + 5,
        )
        .given("chat");
        verdict::append(&src, std::slice::from_ref(&r)).unwrap();
        let got = review_of(&run, Some(&src), "R01", &c[1].sha256);
        assert_eq!(got["state"], "rejected");
        assert_eq!(got["note"], "rejected: not him");
        assert_eq!(reviews(&run, Some(&src), "R01")[0]["state"], "rejected");
        // The same refusal as the copy of a run line (its time) is not one.
        let line = json!({"at_ms": r.at_ms, "kind": "kept_approved", "cell": "R01",
            "pictures": [{"sha256": c[1].sha256, "round": 2}], "by": "chat"});
        gp_evidence::jsonl::append_value(&run.join("verdicts.jsonl"), &line).unwrap();
        assert_ne!(
            review_of(&run, Some(&src), "R01", &c[1].sha256)["state"],
            "rejected"
        );
    }

    #[test]
    fn a_paid_tool_is_a_dry_run_unless_told_and_then_says_yes_to_the_cost() {
        let a: MakeArgs = serde_json::from_value(json!({
            "game": "agame", "theme": "alook", "character": "aguest",
            "spec": {"Y01": {"pose": "He stands."}}, "look_first": "Y01", "bank": 2
        }))
        .unwrap();
        let c = make_command(&a, Path::new("/s.json"));
        assert_eq!(c.command, "theme pose make");
        assert_eq!(c.args["dry-run"], true);
        assert!(c.args.get("yes").is_none());
        assert_eq!(c.args["look-first"], "Y01");
        assert_eq!(c.args["bank"], 2);
        let paid = MakeArgs {
            dry_run: false,
            ..a
        };
        let c = make_command(&paid, Path::new("/s.json"));
        assert_eq!(c.args["yes"], true);
        assert!(c.args.get("dry-run").is_none());
        // A clip is the same tool's (GitHub issue 379): a dry run unless
        // said, and a yes only for the call that is paid for.
        let clip = |dry: bool, from: Value| {
            let mut v = json!({"game": "agame", "theme": "alook", "actor": "cook",
                "dry_run": dry, "clip": {"pose": "wave", "loop": true}});
            v["clip"]
                .as_object_mut()
                .unwrap()
                .extend(from.as_object().unwrap().clone());
            let a: MakeArgs = serde_json::from_value(v).unwrap();
            clip_command(&a, a.clip.as_ref().unwrap()).unwrap()
        };
        let c = clip(true, json!({"frames_dir": "/f", "fps": 12.0}));
        assert_eq!(c.command, "theme pose clip");
        assert_eq!(
            Value::Object(c.args),
            json!({"game": "agame", "theme": "alook", "actor": "cook", "pose": "wave",
                "loop": true, "frames-dir": "/f", "fps": 12.0, "dry-run": true})
        );
        let c = clip(false, json!({"video": "/v.mp4"}));
        assert!(c.args.get("yes").is_none() && c.args.get("dry-run").is_none());
        assert_eq!(clip(false, json!({"words": "he waves"})).args["yes"], true);
        // And a new character from words (GitHub issue 409).
        let new = |dry: bool| {
            let a: MakeArgs = serde_json::from_value(json!({"game": "agame", "theme": "alook",
                "actor": "fox", "describe": "He is a fox.", "dry_run": dry,
                "new": {"size": "16,24", "look_features": "a red scarf"}}))
            .unwrap();
            new_command(&a, a.new.as_ref().unwrap()).unwrap()
        };
        let c = new(true);
        assert_eq!(c.command, "theme actor new");
        assert_eq!(
            Value::Object(c.args),
            json!({"game": "agame", "theme": "alook", "actor": "fox", "size": "16,24",
                "describe": "He is a fox.", "look-features": "a red scarf", "dry-run": true})
        );
        assert_eq!(new(false).args["yes"], true);
        // And a character's set of moves (GitHub issue 379).
        let a: MakeArgs = serde_json::from_value(json!({"game": "agame", "theme": "alook",
            "actor": "fox", "moves": {"only": "fox-wave", "final": true}}))
        .unwrap();
        let c = moves_command(&a, a.moves.as_ref().unwrap()).unwrap();
        assert_eq!(c.command, "theme actor moves make");
        assert_eq!(
            Value::Object(c.args),
            json!({"game": "agame", "theme": "alook", "actor": "fox", "only": "fox-wave",
                "final": true, "dry-run": true})
        );
        let c = clip(false, json!({"move": "sway", "move_crop": "1,2,3,4"}));
        assert_eq!(
            (&c.args["yes"], &c.args["move-crop"]),
            (&json!(true), &json!("1,2,3,4"))
        );
        let e: EditArgs = serde_json::from_value(json!({
            "game": "agame", "theme": "alook", "cell": "R01",
            "boxes": [[1, 2, 3, 4]], "parts": ["2"], "words": "a closed hand"
        }))
        .unwrap();
        let c = edit_command(&e, Path::new("/p.png"));
        assert_eq!(c.args["box"], json!(["1,2,3,4"]));
        assert_eq!(c.args["part"], json!(["2"]));
        assert_eq!(c.args["dry-run"], true);
        assert_eq!(c.args["preview"], "/p.png");
    }
}
