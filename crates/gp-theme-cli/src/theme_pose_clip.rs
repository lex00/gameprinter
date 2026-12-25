//! `gp theme pose clip`: a pose of an actor drawn as a clip, its pictures
//! taken from a video (GitHub issue 379).
//!
//! 1. The video is a file (`--video`), a folder of PNG frames
//!    (`--frames-dir`), or made: `--words` sends one Runway image-to-video
//!    call that starts from the pose's still on a flat key colour with a
//!    locked camera. That call is paid for, so it has a dry run and takes a
//!    yes, as `gp theme pose make` does. `--task` takes up a call already
//!    paid for.
//! 2. Frames are picked and cut as one ([`crate::theme_clip`]): one crop
//!    box, one scale and one foot point, the still's own foot.
//! 3. The pictures go into `theme/art/clips/CLIP`, and the clip's timing on
//!    the theme's records: a version 2 actor's `[[pose.timed]]` entries, or
//!    a behaviour record for a pose sequence the game starts by name or for
//!    a board's sprite. art.txt is built from them.
//! 4. The clip, one animated picture, is a candidate of the cell
//!    `clip-CLIP` in the theme's run and proposed there, so it waits on the
//!    pending page as one thing. Nothing is approved and nothing committed.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use clap::{ArgGroup, Args};
use gp_evidence::Paths;
use gp_mcp::pose;
use gp_theme::pix::Rgba;
use gp_theme_records::actor::{self, Actor, Shown};
use gp_theme_records::behaviour::{self, Behaviour};
use gp_theme_records::build::Stream;
use gp_theme_records::shown;
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_build::{self, Folders, Loaded};
use crate::theme_clip::{self as clip, Frames, Many, Placing};
use crate::theme_generate::{Entry, Ledger, Person, dollars};
use crate::theme_runway::{self as rw, Client, VideoCall};

/// How long a clip that stays on its last picture shows it: ten minutes.
const STAY: u64 = 36_000;
/// The colours a call's background may be, the first unless the figure has
/// colours near it.
const KEYS: [([u8; 3], &str); 3] = [
    ([255, 0, 255], "magenta"),
    ([0, 255, 0], "green"),
    ([0, 0, 255], "blue"),
];

#[derive(Args, Debug, Clone)]
#[command(group(ArgGroup::new("shows").required(true).args(["pose", "play", "sprite"])))]
#[command(group(ArgGroup::new("from_what").required(true).args(["video", "frames_dir", "words", "task"])))]
pub struct ClipArgs {
    /// The game, by its folder's name in the games checkout.
    pub game: String,
    /// The theme: GAME/themes/THEME and its source GAME/themes/THEME-src.
    pub theme: String,
    /// The actor the clip is of (its record in THEME-src/actors).
    #[arg(long)]
    pub actor: String,
    /// The pose the clip is shown for, of a version 2 actor: a pose its
    /// body has in the game's data layer.
    #[arg(long, value_name = "NAME")]
    pub pose: Option<String>,
    /// The pose sequence the clip is shown for, one the game's code starts
    /// by name (the model's plays), as ENTITY.NAME.
    #[arg(long, value_name = "ENTITY.NAME")]
    pub play: Option<String>,
    /// The board's sprite the clip is shown for, of a version 1 actor.
    #[arg(long, value_name = "SPRITE")]
    pub sprite: Option<String>,
    /// The clip's name (default: the actor's and what it is shown for).
    #[arg(long)]
    pub name: Option<String>,
    /// The still the clip's size and foot point come from: a pose of the
    /// actor, or a picture art.txt has a pic line for. Default: the pose or
    /// sprite itself, else the actor's first pose with a picture.
    #[arg(long, value_name = "POSE|PICTURE")]
    pub still: Option<String>,
    /// A video file. ffmpeg reads it.
    #[arg(long, value_name = "FILE")]
    pub video: Option<PathBuf>,
    /// The video's frames as PNGs in a folder, in the order of their names.
    #[arg(long, value_name = "DIR")]
    pub frames_dir: Option<PathBuf>,
    /// With --frames-dir: its frames a second.
    #[arg(long, value_name = "N", default_value_t = 24.0)]
    pub fps: f64,
    /// Make the video with one paid Runway call from the still: what the
    /// actor does, in a sentence or two. gp adds the flat background, the
    /// locked camera and that the character stays as he is drawn.
    #[arg(long, value_name = "TEXT")]
    pub words: Option<String>,
    /// Take up a call already paid for by its task (the run's ledger has
    /// it), with no new one.
    #[arg(long, value_name = "ID")]
    pub task: Option<String>,
    /// With --words: the model. Default gen4_turbo, and with --loop
    /// kling3.0_standard, which takes the still as its last frame too.
    #[arg(long, value_parser = rw::VIDEO_IDS)]
    pub model: Option<String>,
    /// With --words: the video's length (default: the model's shortest).
    #[arg(long, value_name = "N")]
    pub seconds: Option<u32>,
    /// With --words: the video's size, W:H (default: a square).
    #[arg(long, value_name = "W:H")]
    pub ratio: Option<String>,
    /// With --words: the seed, for a model that takes one.
    #[arg(long, value_name = "N")]
    pub seed: Option<u64>,
    /// How many pictures (default 12).
    #[arg(long, value_name = "N", conflicts_with = "rate")]
    pub count: Option<usize>,
    /// How many pictures a second of the video, in place of --count.
    #[arg(long, value_name = "N")]
    pub rate: Option<f64>,
    /// Where in the video the clip starts, in seconds.
    #[arg(long, value_name = "SECONDS")]
    pub start: Option<f64>,
    /// Where it ends.
    #[arg(long, value_name = "SECONDS")]
    pub end: Option<f64>,
    /// The clip goes round and round: its last picture runs on into its
    /// first. With no --end it ends where the video is most like its start,
    /// and the first frame come again is left out.
    #[arg(long = "loop")]
    pub looped: bool,
    /// The clip stays on its last picture (default: the pose's own picture
    /// shows when it is over).
    #[arg(long, conflicts_with = "looped")]
    pub stay: bool,
    /// Game frames each picture is held (default: the video's own speed, at
    /// 60 game frames a second).
    #[arg(long, value_name = "N")]
    pub hold: Option<u64>,
    /// The background's colour (RRGGBB, #RRGGBB; default: the commonest at
    /// the frame's edge, or the frames' own clear pixels).
    #[arg(long, value_name = "COLOUR")]
    pub key: Option<String>,
    /// How near the background's colour a pixel is cleared, the distance in
    /// RGB.
    #[arg(long, value_name = "N", default_value_t = crate::theme_ops::KEY_NEAR)]
    pub near: u32,
    /// The figure's height in game pixels in the clip's first picture
    /// (default: the still's).
    #[arg(long, value_name = "N")]
    pub height: Option<f64>,
    /// Write what the dry run made to this file: the frame a paid call
    /// would start from, or the clip as an animated PNG.
    #[arg(long, value_name = "FILE")]
    pub preview: Option<PathBuf>,
    /// The owner said to make this approved clip again.
    #[arg(long)]
    pub redo: bool,
    /// The games checkout (default: $GP_GAMES_DIR, else one found at,
    /// above or beside the working folder).
    #[arg(long, value_name = "DIR")]
    pub games: Option<PathBuf>,
    /// The service's address.
    #[arg(long, default_value = rw::API, hide = true)]
    pub api: String,
    /// With --words, print the model, the length, the size, the prompt and
    /// the cost and make no call; with a video, say what would be written.
    /// Writes nothing but --preview.
    #[arg(long)]
    pub dry_run: bool,
    /// Yes to the cost.
    #[arg(long)]
    pub yes: bool,
}

/// What the clip is shown for.
#[derive(Debug, Clone, PartialEq)]
enum Shows {
    Pose(String),
    Play { entity: String, name: String },
    Sprite(String),
}

/// The still: its picture, where the theme draws it, and what it is.
struct Still {
    name: String,
    img: Rgba,
    /// The picture's top left from the body's, in game pixels.
    at: [i64; 2],
    /// The approved candidate it was fitted from, larger, when the run has
    /// it.
    approved: Option<PathBuf>,
}

/// All a clip is written with, found before anything is paid or written.
struct Plan {
    f: Folders,
    loaded: Loaded,
    raw: Actor,
    shows: Shows,
    /// The clip's name, its folder under theme/art/clips.
    name: String,
    /// Its cell in the run.
    cell: String,
    run: PathBuf,
    still: Still,
    pixels: u32,
    /// What the person should know of how it will play.
    notes: Vec<String>,
}

fn sha_of(bytes: &[u8]) -> String {
    gp_theme::format::sha256_hex(bytes)
}

fn plan(a: &ClipArgs, paths: &Paths) -> Result<Plan> {
    let games = gp_cli_kit::games::games_dir(a.games.as_deref()).ok_or_else(|| {
        anyhow!(
            "no games checkout found: give it with --games ({})",
            gp_cli_kit::games::games_looked(a.games.as_deref())
        )
    })?;
    let game_dir = games.join(&a.game);
    let dir = game_dir.join("themes").join(&a.theme).join("theme");
    if !dir.is_dir() {
        bail!("{} is not there", dir.display());
    }
    let f = theme_build::folders_of(&dir).ok_or_else(|| {
        anyhow!(
            "{} has no source folder {}-src beside it, where its actors are",
            dir.display(),
            a.theme
        )
    })?;
    let loaded = theme_build::load(&f.src)?;
    let (raws, _) = actor::read_all(&f.src);
    let raw = raws
        .iter()
        .find(|x| x.name == a.actor)
        .cloned()
        .ok_or_else(|| {
            anyhow!(
                "the theme has no actor {}: {}",
                a.actor,
                raws.iter()
                    .map(|x| x.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })?;
    let mut notes = Vec::new();
    let shows = match (&a.pose, &a.play, &a.sprite) {
        (Some(p), ..) => {
            pose_there(&loaded, &raw, p, a.looped, &mut notes)?;
            Shows::Pose(p.clone())
        }
        (_, Some(p), _) => {
            let (entity, name) = p
                .split_once('.')
                .ok_or_else(|| anyhow!("--play {p}: ENTITY.NAME, as the model's plays has it"))?;
            play_there(&game_dir, entity, name)?;
            Shows::Play {
                entity: entity.to_owned(),
                name: name.to_owned(),
            }
        }
        (_, _, Some(s)) => {
            if raw.version() > 1 {
                bail!(
                    "actor {} names nothing of the board's: say its pose with --pose, or a sequence of the game's with --play",
                    raw.name
                );
            }
            if !a.looped {
                notes.push(
                    "a clip on a sprite starts over each time the body comes to show that sprite"
                        .to_owned(),
                );
            }
            Shows::Sprite(s.clone())
        }
        _ => bail!("say what the clip is shown for: --pose, --play or --sprite"),
    };
    let of = match &shows {
        Shows::Pose(p) => p.clone(),
        Shows::Play { name, .. } => name.clone(),
        Shows::Sprite(s) => s.replace('@', "-"),
    };
    let name = a
        .name
        .clone()
        .unwrap_or_else(|| format!("{}-{of}", raw.name));
    if !actor::name_ok(&name) {
        bail!("{name:?} can't name a clip: lower-case letters, digits, `-` and `_` (--name)");
    }
    let run = pose::run_dir(&paths.home, &a.game, &a.theme);
    let pixels = crate::theme_generate::theme_scale(Some(&f.root));
    let still = still_of(a, &f, &raw, &shows, &run, pixels)?;
    // A record that is there by the clip's name is a clip's, or it is left.
    if !matches!(shows, Shows::Pose(_))
        && let Some(b) = loaded.behaviours.iter().find(|b| b.name == name)
        && !b.frames.iter().all(|x| in_folder(&x.art, &name))
    {
        bail!(
            "the theme has a behaviour {name} that is no clip of this command's: give another --name"
        );
    }
    Ok(Plan {
        pixels,
        cell: format!("clip-{name}"),
        f,
        loaded,
        raw,
        shows,
        name,
        run,
        still,
        notes,
    })
}

/// Whether the picture file `art` is one of clip `name`'s.
fn in_folder(art: &str, name: &str) -> bool {
    art.strip_prefix("art/clips/")
        .and_then(|r| r.strip_prefix(name))
        .is_some_and(|r| r.starts_with('/'))
}

/// Holds a version 2 actor's pose to the game's data layer.
fn pose_there(
    l: &Loaded,
    raw: &Actor,
    p: &str,
    looped: bool,
    notes: &mut Vec<String>,
) -> Result<()> {
    let (Some(body), Some(data)) = (&raw.body, &l.data) else {
        bail!(
            "actor {} has no body in a data layer (it is a version 1 record), so it has no poses by name: use --play or --sprite",
            raw.name
        );
    };
    let poses = data
        .bodies
        .iter()
        .find(|b| &b.name == body)
        .map(|b| b.poses.as_slice())
        .unwrap_or_default();
    let Some(bp) = poses.iter().find(|x| x.name == p) else {
        bail!(
            "the body {body} has no pose {p} in the game's data layer: {}",
            poses
                .iter()
                .map(|x| x.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    };
    if looped {
        notes.push("a pose's loop runs on the look's clock, so the pose may come up part of the way round; a sequence the game starts by name (--play) starts at its first picture".to_owned());
    }
    if bp.builds.len() > 1 && !looped {
        notes.push(format!(
            "the game shows {p} with {} pictures of its own, and a clip that plays once starts over at each: a clip that goes round (--loop), or a sequence the game starts by name (--play), does not",
            bp.builds.len()
        ));
    }
    Ok(())
}

/// Holds a sequence to the game's model.
fn play_there(game_dir: &Path, entity: &str, name: &str) -> Result<()> {
    let file = gp_model::parts::main_file(game_dir);
    let text = gp_model::parts::read_text(game_dir)
        .with_context(|| format!("reading {}", file.display()))?;
    let m: toml::Value = toml::from_str(&text).with_context(|| file.display().to_string())?;
    let names: Vec<&str> = m
        .get("entities")
        .and_then(|e| e.get(entity)?.get("plays")?.get("names")?.as_array())
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str)
        .collect();
    if !names.contains(&name) {
        bail!(
            "the game's {entity} starts no sequence {name}{}: entities.{entity}.plays in {} lists them",
            if names.is_empty() {
                String::new()
            } else {
                format!(" (it has {})", names.join(", "))
            },
            file.display()
        );
    }
    Ok(())
}

/// The still and where the theme draws it.
fn still_of(
    a: &ClipArgs,
    f: &Folders,
    raw: &Actor,
    shows: &Shows,
    run: &Path,
    pixels: u32,
) -> Result<Still> {
    let art = fs::read_to_string(f.dir.join("art.txt")).unwrap_or_default();
    let pic = |name: &str| -> Option<(String, [i64; 2], [i64; 2])> {
        art.lines().find_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            match w[..] {
                ["pic", n, file, w, h, dx, dy, ..] if n == name => Some((
                    file.to_owned(),
                    [w.parse().ok()?, h.parse().ok()?],
                    [dx.parse().ok()?, dy.parse().ok()?],
                )),
                _ => None,
            }
        })
    };
    let has_art = |p: &&Shown| !p.art.is_empty();
    let by_pose = |n: &str| raw.poses.iter().filter(has_art).find(|p| p.name == n);
    let first = || raw.poses.iter().find(has_art).map(|p| p.name.clone());
    let own = match shows {
        Shows::Pose(p) => by_pose(p).map(|p| p.name.clone()).or_else(first),
        Shows::Sprite(s) => Some(s.clone()),
        Shows::Play { .. } => {
            first().or_else(|| raw.sprites.iter().find(|s| pic(s).is_some()).cloned())
        }
    };
    let name = a.still.clone().or(own).ok_or_else(|| {
        anyhow!(
            "actor {} has no picture yet to take the clip's size and foot point from: name one with --still",
            raw.name
        )
    })?;
    let (file, size, at, cell) = match by_pose(&name) {
        Some(p) => (p.art.clone(), p.size, p.at, p.picture.clone()),
        None => {
            let (file, size, at) = pic(&name).ok_or_else(|| {
                anyhow!(
                    "--still {name}: no pose of {} with a picture, and art.txt has no pic line for it",
                    raw.name
                )
            })?;
            (file, size, at, None)
        }
    };
    let path = f.dir.join(&file);
    let mut img = Rgba::load(&path).map_err(|e| anyhow!("the still {name}: {e}"))?;
    // A picture may be drawn larger or smaller than the theme's pixels: it
    // is read at the size the game shows it.
    let shown = size.map(|n| (n.max(1) as u32) * pixels);
    if shown != [img.width, img.height] {
        img = crate::theme_fit::area_scale(&img, shown[0], shown[1]);
    }
    if clip::solid(&img).is_none() {
        bail!("the still {name} ({}) has no solid pixel", path.display());
    }
    let approved = cell.and_then(|c| {
        let r = pose::read(run, &c).filter(|r| r.approved && !r.picked.is_empty())?;
        Some(pose::picture(run, &c, &r.picked)).filter(|p| p.is_file())
    });
    Ok(Still {
        name,
        img,
        at,
        approved,
    })
}

/// The frame a call starts from: the still on a flat key colour, with room
/// round it to move in, and that colour.
fn first_frame(p: &Plan, c: &VideoCall) -> Result<(Rgba, [u8; 3], &'static str)> {
    let figure = match &p.still.approved {
        Some(f) => {
            let img = Rgba::load(f).map_err(anyhow::Error::msg)?;
            crate::theme_ops::key(&img, None, crate::theme_ops::KEY_NEAR, true, None)
        }
        None => p.still.img.clone(),
    };
    // The key colour the fewest of the figure's pixels are near.
    let near = |k: [u8; 3]| {
        figure
            .pixels
            .iter()
            .filter(|p| p[3] >= 128 && crate::theme_fit::near_color(**p, k, 100))
            .count()
    };
    let (key, word) = KEYS
        .into_iter()
        .min_by_key(|(k, _)| near(*k))
        .unwrap_or(KEYS[0]);
    let (w, h) = c.size();
    // Six tenths of the frame, its foot an eighth from the bottom.
    let (bw, bh) = (w * 3 / 5, h * 3 / 5);
    let fig = crate::theme_ops::fit_box(
        &figure,
        [bw, bh],
        gp_mcp::element::FitBy::Box,
        gp_mcp::element::Stand::Bottom,
    );
    let mut out = Rgba::new(w, h);
    out.pixels.fill([key[0], key[1], key[2], 255]);
    let (x0, y0) = ((w - bw) / 2, h - h / 8 - bh);
    for y in 0..bh {
        for x in 0..bw {
            let c = fig.get(x, y);
            if c[3] >= 128 {
                out.set(x0 + x, y0 + y, c);
            }
        }
    }
    Ok((out, key, word))
}

/// The prompt: the person's words, then what a clip needs of any video.
fn prompt_of(words: &str, key: [u8; 3], word: &str, looped: bool) -> String {
    let mut p = words.trim().trim_end_matches('.').to_owned();
    let _ = write!(
        p,
        ". The character stays exactly as drawn in the first frame: the same face, clothes, colours, outline and size. Locked camera: no pan, zoom, shake or cut. The whole figure stays inside the frame. The background is one flat, even {word} (#{:02X}{:02X}{:02X}) in every frame, with no floor, shadow, gradient, light or other object.",
        key[0], key[1], key[2]
    );
    if looped {
        p.push_str(" The movement ends in the pose it starts in, so it repeats without a jump.");
    }
    p
}

fn data_uri(png: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    )
}

/// The call's plan in words and as JSON: what the dry run prints and the
/// person says yes to.
fn call_words(p: &Plan, c: &VideoCall, key: &str, looped: bool) -> (String, Value) {
    let (w, h) = c.size();
    let still = match &p.still.approved {
        Some(_) => format!("{} (its approved picture)", p.still.name),
        None => format!("{} (the theme's picture of it)", p.still.name),
    };
    let ends = looped && c.model.last;
    let text = format!(
        "{}: a video of {}, one Runway image-to-video call\n  model: {}\n  length: {} seconds\n  size: {w} by {h}\n  starts from: {still}, on flat {key}{}\n  cost: {} credits ({})\n  prompt: {}\n",
        p.cell,
        p.raw.name,
        c.model.id,
        c.seconds,
        if ends { "; ends on it too" } else { "" },
        c.credits,
        dollars(c.credits),
        c.prompt,
    );
    let v = json!({
        "cell": p.cell, "clip": p.name, "model": c.model.id, "seconds": c.seconds,
        "size": [w, h], "ratio": c.ratio, "credits": c.credits, "cost": dollars(c.credits),
        "prompt": c.prompt, "still": p.still.name, "still_approved": p.still.approved.is_some(),
        "last_frame": ends, "seed": c.seed,
    });
    (text, v)
}

/// The paid call: submitted, polled to its end and its video kept in the
/// run, with a line in the run's ledger for each step. With `task` a call
/// already submitted is taken up, and nothing is sent.
fn make_video(
    client: &Client,
    p: &Plan,
    send: Option<(&VideoCall, &Value)>,
    task: Option<&str>,
) -> Result<(String, PathBuf)> {
    let mut ledger = Ledger::open(&pose::ledger_file(&p.run))?;
    let est = send.map_or(0, |(c, _)| c.credits);
    let entry = |event: &str| Entry {
        event: event.into(),
        call: format!("clip:{}", p.cell),
        key: send.map_or_else(String::new, |(_, b)| {
            format!(
                "clip:{}@{}",
                p.cell,
                &sha_of(b.to_string().as_bytes())[..16]
            )
        }),
        model: send.map_or_else(String::new, |(c, _)| c.model.id.to_owned()),
        prompt_sha256: send.map_or_else(String::new, |(c, _)| sha_of(c.prompt.as_bytes())),
        credits_est: est,
        ..Default::default()
    };
    let task = match (task, send) {
        (Some(t), _) => t.to_owned(),
        (None, Some((_, body))) => {
            let file = p
                .run
                .join(format!(".clip-body-{}.json", std::process::id()));
            fs::write(&file, body.to_string())?;
            ledger.record(entry("submitting"))?;
            let r = client.request("POST", "/v1/image_to_video", Some(&file));
            let _ = fs::remove_file(&file);
            let r = r?;
            if r.status != 200 {
                let why = rw::refusal(r.status, &r.body);
                let mut x = entry("rejected");
                x.note = Some(why.clone());
                ledger.record(x)?;
                bail!("the call was refused: {why}");
            }
            let t = r.json()["id"]
                .as_str()
                .ok_or_else(|| anyhow!("the service gave no task: {}", r.body))?
                .to_owned();
            let mut x = entry("submitted");
            x.task = Some(t.clone());
            ledger.record(x)?;
            t
        }
        (None, None) => bail!("no call to make and no task to take up"),
    };
    let end = Instant::now() + Duration::from_secs(1200);
    let v = loop {
        let v = client
            .request("GET", &format!("/v1/tasks/{task}"), None)?
            .json();
        match v["status"].as_str() {
            Some("SUCCEEDED" | "FAILED" | "CANCELLED") => break v,
            _ if Instant::now() > end => {
                bail!(
                    "task {task} had not ended after 20 minutes: take it up later with --task {task}"
                )
            }
            _ => std::thread::sleep(Duration::from_secs(5)),
        }
    };
    let status = v["status"].as_str().unwrap_or("").to_owned();
    let code = v["failureCode"].as_str().map(str::to_owned);
    if send.is_some() {
        let mut x = entry("ended");
        x.task = Some(task.clone());
        x.credits = Some(match v["cost"]["credits"].as_u64() {
            Some(c) => c as u32,
            None if status == "SUCCEEDED" || rw::failure_charged(code.as_deref()) => est,
            None => 0,
        });
        x.status = Some(status.clone());
        x.failure_code.clone_from(&code);
        ledger.record(x)?;
    }
    if status != "SUCCEEDED" {
        bail!(
            "task {task} {}: {}",
            status.to_lowercase(),
            v["failure"]
                .as_str()
                .or(code.as_deref())
                .unwrap_or("no reason given")
        );
    }
    let url = v["output"][0]
        .as_str()
        .ok_or_else(|| anyhow!("task {task} succeeded with no output"))?;
    let dir = p.run.join("clips");
    fs::create_dir_all(&dir)?;
    let to = dir.join(format!("{}-{}.mp4", p.cell, pose::safe(&task)));
    rw::download(url, &to)
        .with_context(|| format!("take the video up again with --task {task}"))?;
    let mut x = entry("downloaded");
    x.task = Some(task.clone());
    x.result = Some(format!(
        "clips/{}",
        to.file_name().unwrap_or_default().display()
    ));
    ledger.record(x)?;
    Ok((task, to))
}

/// The clip, cut and timed.
struct Made {
    pictures: Vec<Rgba>,
    times: Vec<(u64, u64)>,
    placing: Placing,
    frames: Vec<usize>,
    said: Vec<String>,
}

/// Picks and cuts the clip. `made` is a video whose first frame is the
/// still, and its key colour.
fn cut(a: &ClipArgs, p: &Plan, v: &Frames, made: bool) -> Result<Made> {
    let many = match (a.count, a.rate) {
        (_, Some(r)) if r > 0.0 => Many::Rate(r),
        (_, Some(r)) => bail!("--rate {r}: above 0"),
        (Some(0), _) => bail!("--count 0: one picture at least"),
        (c, None) => Many::Count(c.unwrap_or(12)),
    };
    let picked = clip::pick(v, a.start, a.end, many, a.looped)?;
    let mut said = vec![picked.said.clone()];
    let first = v.load(if made { 0 } else { picked.frames[0] })?;
    let key = match &a.key {
        Some(k) => {
            let c = crate::theme_ops::color(k.trim_start_matches('#')).map_err(|e| anyhow!(e))?;
            Some([c[0], c[1], c[2]])
        }
        None => crate::theme_ops::backdrop_of(&first),
    };
    said.push(match key {
        Some(k) => format!(
            "background #{:02X}{:02X}{:02X}, cleared within {}",
            k[0], k[1], k[2], a.near
        ),
        None => "background: the frames' own clear pixels".to_owned(),
    });
    let mut cleared = Vec::new();
    let mut boxes = Vec::new();
    let mut touches = Vec::new();
    for i in &picked.frames {
        let c = clip::clear(&v.load(*i)?, key, a.near);
        let b = clip::solid(&c)
            .ok_or_else(|| anyhow!("frame {i} holds nothing once its background is clear"))?;
        if b[0] == 0 || b[1] == 0 || b[2] == c.width || b[3] == c.height {
            touches.push(i.to_string());
        }
        cleared.push(c);
        boxes.push(b);
    }
    if !touches.is_empty() {
        said.push(format!(
            "the figure touches the video's edge, so it may be cut off or the background is not clear: frame {}",
            touches.join(", ")
        ));
    }
    // The figure that is the still: the video's first frame when gp asked
    // for it to start there, else the clip's first picture.
    let of = clip::solid(&clip::clear(&first, key, a.near)).unwrap_or(boxes[0]);
    let s = f64::from(p.pixels);
    let sb = clip::solid(&p.still.img).ok_or_else(|| anyhow!("the still has no solid pixel"))?;
    let sf = clip::foot(sb);
    let foot_at = [
        p.still.at[0] as f64 * s + sf[0],
        p.still.at[1] as f64 * s + sf[1],
    ];
    let height = match a.height {
        Some(h) if h > 0.0 => h * s,
        Some(h) => bail!("--height {h}: above 0"),
        None => f64::from(sb[3] - sb[1]),
    };
    let placing = clip::placing(
        &boxes,
        clip::foot(of),
        of[3] - of[1],
        foot_at,
        height,
        p.pixels,
    );
    let pictures: Vec<Rgba> = cleared.iter().map(|c| clip::draw(c, &placing)).collect();
    for (img, i) in pictures.iter().zip(&picked.frames) {
        if clip::solid(img).is_none() {
            bail!("frame {i} is too small to draw at the still's size");
        }
    }
    let n = pictures.len() as u64;
    let total = match a.hold {
        Some(0) => bail!("--hold 0: one game frame at least"),
        Some(h) => h * n,
        None => (picked.seconds * 60.0).round() as u64,
    }
    .max(n);
    let times = clip::timing(pictures.len(), total);
    said.push(format!(
        "every picture: crop box {},{} to {},{} of the video, {:.3} of its pixels to one of the theme's, foot at {:.1},{:.1}",
        placing.crop[0], placing.crop[1], placing.crop[2], placing.crop[3],
        placing.scale, placing.foot[0], placing.foot[1]
    ));
    said.push(format!(
        "{} by {} game pixels at {},{} from the body, {total} game frames in all{}",
        placing.size[0],
        placing.size[1],
        placing.at[0],
        placing.at[1],
        if a.looped {
            ", round and round"
        } else if a.stay {
            ", then its last picture stays"
        } else {
            ", once"
        }
    ));
    let (h, colour) = clip::drift(&pictures, p.pixels);
    said.push(format!(
        "drift: the figure is {:.1} to {:.1} game pixels tall, and its mean colour moves {colour:.1} of 441 at most",
        h[0], h[1]
    ));
    Ok(Made {
        pictures,
        times,
        placing,
        frames: picked.frames,
        said,
    })
}

/// The clip's picture files, as art.txt names them.
fn files(p: &Plan, n: usize) -> Vec<String> {
    (1..=n)
        .map(|k| format!("art/clips/{}/{k:02}.png", p.name))
        .collect()
}

/// Puts the clip on a version 2 actor's pose, in place of the one it had
/// from this command.
fn put_pose(x: &mut Actor, name: &str, p: &Plan, m: &Made, every: Option<u64>, stay: bool) {
    let files = files(p, m.pictures.len());
    if !x.poses.iter().any(|s| s.name == name) {
        x.poses.push(Shown {
            name: name.to_owned(),
            art: files[0].clone(),
            size: m.placing.size,
            at: m.placing.at,
            placed: true,
            ..Shown::default()
        });
    }
    let Some(s) = x.poses.iter_mut().find(|s| s.name == name) else {
        return;
    };
    // A pose that is its clip's first picture takes the new one's.
    if s.art.is_empty() || in_folder(&s.art, &p.name) {
        s.art.clone_from(&files[0]);
        (s.size, s.at) = (m.placing.size, m.placing.at);
    }
    s.timed.retain(|d| !in_folder(&d.art, &p.name));
    let last = files.len() - 1;
    for (k, (art, (from, to))) in files.into_iter().zip(&m.times).enumerate() {
        s.timed.push(shown::Draw {
            art,
            size: m.placing.size,
            at: m.placing.at,
            from: Some(*from),
            to: Some(if stay && k == last { to + STAY } else { *to }),
            every,
            ..shown::Draw::default()
        });
    }
}

/// The clip as a behaviour of its actor.
fn as_behaviour(p: &Plan, m: &Made, every: u64, stay: bool) -> Behaviour {
    let (sprite, entity, play) = match &p.shows {
        Shows::Play { entity, name } => (String::new(), entity.clone(), name.clone()),
        Shows::Sprite(s) => (s.clone(), String::new(), String::new()),
        Shows::Pose(_) => Default::default(),
    };
    let last = m.pictures.len() - 1;
    Behaviour {
        name: p.name.clone(),
        actor: p.raw.name.clone(),
        what: format!("a clip of {} pictures from a video", m.pictures.len()),
        sprite,
        entity,
        play,
        every,
        frames: files(p, m.pictures.len())
            .into_iter()
            .zip(&m.times)
            .enumerate()
            .map(|(k, (art, (from, to)))| behaviour::Frame {
                art,
                size: m.placing.size,
                at: m.placing.at,
                from: Some(*from),
                to: Some(if stay && k == last { to + STAY } else { *to }),
                transform: None,
            })
            .collect(),
        ..Behaviour::default()
    }
}

/// The theme's art.txt with the clip on its records, and the record to
/// write.
enum Record {
    Actor(Box<Actor>),
    Behaviour(Box<Behaviour>),
}

/// The record the clip goes on and art.txt built with it. A theme with no
/// build plan has the lines of the clip put in place in its art.txt.
fn records(a: &ClipArgs, p: &mut Plan, m: &Made) -> Result<(Record, String)> {
    let every = a.looped.then(|| m.times.last().map_or(0, |t| t.1));
    let have = fs::read_to_string(p.f.dir.join("art.txt")).unwrap_or_default();
    let before = p.loaded.built(Stream::Art)?;
    if before.as_ref().is_some_and(|b| *b != have) {
        bail!(
            "{} is not what the theme's records make, and building it would lose what differs: gp theme build {} {} --check says what",
            p.f.dir.join("art.txt").display(),
            a.game,
            a.theme
        );
    }
    let record = match p.shows.clone() {
        Shows::Pose(name) => {
            let mut raw = p.raw.clone();
            put_pose(&mut raw, &name, p, m, every, a.stay);
            let mut actors = std::mem::take(&mut p.loaded.actors);
            if let Some(x) = actors.iter_mut().find(|x| x.name == raw.name) {
                put_pose(x, &name, p, m, every, a.stay);
            }
            p.loaded.actors = actors;
            Record::Actor(Box::new(raw))
        }
        _ => {
            let b = as_behaviour(p, m, every.unwrap_or(0), a.stay);
            p.loaded.behaviours.retain(|x| x.name != b.name);
            p.loaded.behaviours.push(b.clone());
            p.loaded.behaviours.sort_by(|x, y| x.name.cmp(&y.name));
            let bad = behaviour::problems(std::slice::from_ref(&b), &p.loaded.resolved);
            if !bad.is_empty() {
                bail!("{}", bad.join("; "));
            }
            Record::Behaviour(Box::new(b))
        }
    };
    let art = match (p.loaded.built(Stream::Art)?, &record) {
        (Some(art), _) => art,
        (None, Record::Behaviour(b)) => {
            let mut lines: Vec<String> = have
                .lines()
                .filter(|l| !l.split_whitespace().any(|w| in_folder(w, &p.name)))
                .map(str::to_owned)
                .collect();
            lines.extend(behaviour::lines(b));
            lines.join("\n") + "\n"
        }
        (None, Record::Actor(_)) => bail!(
            "the theme has no build plan, so its actors' poses make no lines (gp theme build {} {} --take)",
            a.game,
            a.theme
        ),
    };
    let rules = gp_present::art::ArtRules::read(&art).map_err(|e| anyhow!("art.txt: {e}"))?;
    if let Some(l) = rules.skipped.first() {
        p.notes
            .push(format!("art.txt has a line gp passes over: {l:?}"));
    }
    Ok((record, art))
}

/// Writes the pictures, the record and art.txt. Gives the files written.
fn write(p: &Plan, m: &Made, record: &Record, art: &str) -> Result<Vec<PathBuf>> {
    let dir = p.f.dir.join("art/clips").join(&p.name);
    // The clip's folder is the command's own: an older clip's go.
    if dir.is_dir() {
        fs::remove_dir_all(&dir).with_context(|| format!("clearing {}", dir.display()))?;
    }
    fs::create_dir_all(&dir)?;
    let mut out = Vec::new();
    for (img, file) in m.pictures.iter().zip(files(p, m.pictures.len())) {
        let to = p.f.dir.join(file);
        fs::write(&to, img.png()).with_context(|| format!("writing {}", to.display()))?;
        out.push(to);
    }
    out.push(
        match record {
            Record::Actor(a) => actor::write(&p.f.src, a),
            Record::Behaviour(b) => behaviour::write(&p.f.src, b),
        }
        .map_err(anyhow::Error::msg)?,
    );
    let to = p.f.dir.join("art.txt");
    fs::write(&to, art).with_context(|| format!("writing {}", to.display()))?;
    out.push(to);
    Ok(out)
}

/// The still at 4 pixels a game pixel, on the clip's own canvas where the
/// game draws it: what the pending page shows beside the clip.
fn beside(p: &Plan, m: &Made) -> Rgba {
    let (w, h) = (m.placing.size[0] as u32 * 4, m.placing.size[1] as u32 * 4);
    let mut out = Rgba::new(w, h);
    let s = i64::from(p.pixels);
    for y in 0..h {
        for x in 0..w {
            let to = |v: u32, k: usize| {
                (i64::from(v) * s + s / 2).div_euclid(4) + (m.placing.at[k] - p.still.at[k]) * s
            };
            let (sx, sy) = (to(x, 0), to(y, 1));
            let inside = sx >= 0
                && sy >= 0
                && sx < i64::from(p.still.img.width)
                && sy < i64::from(p.still.img.height);
            let c = if inside {
                p.still.img.get(sx as u32, sy as u32)
            } else {
                [0; 4]
            };
            out.set(x, y, if c[3] >= 128 { c } else { [255, 0, 255, 255] });
        }
    }
    out
}

/// Keeps the clip as a candidate of its cell and proposes it, so the
/// pending page shows it as one thing.
fn review(
    p: &Plan,
    m: &Made,
    film: &[u8],
    source: &str,
    paid: Option<&(VideoCall, String)>,
) -> Result<pose::Candidate> {
    let dir = p.run.join("poses").join(&p.cell);
    fs::create_dir_all(&dir)?;
    if pose::read(&p.run, &p.cell).is_none() {
        pose::write(
            &p.run,
            &pose::Record {
                cell: p.cell.clone(),
                character: p.raw.identity.clone().unwrap_or_else(|| p.raw.name.clone()),
                ..pose::Record::default()
            },
        )
        .map_err(anyhow::Error::msg)?;
    }
    fs::write(pose::original_path(&p.run, &p.cell), beside(p, m).png())?;
    fs::write(
        pose::frame_path(&p.run, &p.cell),
        json!({"size": m.placing.size}).to_string(),
    )?;
    let mut tmp = tempfile::NamedTempFile::new()?;
    std::io::Write::write_all(&mut tmp, film)?;
    let total = m.times.last().map_or(0, |t| t.1);
    let list = |n: &[usize]| {
        n.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ")
    };
    let settings: BTreeMap<String, String> = [
        (
            "clip",
            format!("{} pictures, {total} game frames", m.pictures.len()),
        ),
        ("source", source.to_owned()),
        ("frames", list(&m.frames)),
        ("crop", m.placing.crop.map(|n| n.to_string()).join(",")),
        ("scale", format!("{:.4}", m.placing.scale)),
        (
            "foot",
            format!("{:.1},{:.1}", m.placing.foot[0], m.placing.foot[1]),
        ),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    let made = pose::Made {
        model: paid.map_or("video", |(c, _)| c.model.id),
        credits: paid.map_or(0, |(c, _)| c.credits),
        outline: None,
        prompt: paid.map_or("", |(c, _)| c.prompt.as_str()),
        refs: Vec::new(),
    };
    let c = pose::add_candidate_sent(
        &p.run,
        &p.cell,
        tmp.path(),
        &made,
        Some(&pose::Sent {
            settings,
            call: format!("clip:{}", p.cell),
            task: paid.map(|(_, t)| t.clone()).unwrap_or_default(),
            origin: "clip".to_owned(),
            ..pose::Sent::default()
        }),
    )
    .map_err(anyhow::Error::msg)?;
    gp_mcp::picture_tools::propose_in(
        &p.run,
        &p.cell,
        &c.sha256,
        &format!(
            "The clip of {} for {}: {} pictures over {total} game frames, at the game's speed. Judge the whole clip.",
            p.raw.name,
            p.name,
            m.pictures.len()
        ),
    )
    .map_err(anyhow::Error::msg)?;
    Ok(c)
}

pub fn run(a: &ClipArgs, paths: &Paths) -> Result<Outcome> {
    run_as(a, paths, Person::here())
}

/// [`run`], asking `person` for the yes to a paid call without `--yes`.
pub(crate) fn run_as(a: &ClipArgs, paths: &Paths, person: Person) -> Result<Outcome> {
    let mut p = plan(a, paths)?;
    let mut text = String::new();
    let mut out = json!({"clip": p.name, "cell": p.cell, "actor": p.raw.name});
    let call = match &a.words {
        Some(words) => {
            if words.trim().is_empty() {
                bail!("--words: say what the actor does");
            }
            let model = a.model.as_deref().unwrap_or(if a.looped {
                "kling3.0_standard"
            } else {
                "gen4_turbo"
            });
            // The background's colour goes in the prompt, and it depends on
            // the figure alone, not on the prompt.
            let c = VideoCall::new(model, a.ratio.as_deref(), a.seconds, String::new(), a.seed)?;
            let (frame, key, word) = first_frame(&p, &c)?;
            let c = VideoCall::new(
                model,
                a.ratio.as_deref(),
                a.seconds,
                prompt_of(words, key, word, a.looped),
                a.seed,
            )?;
            let png = frame.png();
            let uri = data_uri(&png);
            if uri.len() > 5_000_000 {
                bail!(
                    "the first frame is {} bytes and a call takes 5 MB: a smaller --ratio",
                    uri.len()
                );
            }
            let body = c.body(&uri, a.looped);
            let (t, v) = call_words(&p, &c, word, a.looped);
            text.push_str(&t);
            out["call"] = v;
            // What the person's card says it costs (gp_mcp::asks::cost_of).
            out["dollars"] = json!(f64::from(c.credits) * rw::DOLLARS_PER_CREDIT);
            Some((c, body, png))
        }
        None => None,
    };
    if a.dry_run && (call.is_some() || a.task.is_some()) {
        if let (Some(f), Some((_, _, png))) = (&a.preview, &call) {
            fs::write(f, png).with_context(|| format!("writing {}", f.display()))?;
            let _ = writeln!(text, "  the frame it starts from: {}", f.display());
        }
        for n in &p.notes {
            let _ = writeln!(text, "  note: {n}");
        }
        text.push_str("dry run: no call was made and nothing was written\n");
        out["dry_run"] = json!(true);
        return Ok(Outcome::ok(out, text));
    }
    if !a.dry_run {
        // The home's run is the theme's: made from its source's when the
        // home has none.
        crate::theme_pose::seeded(paths, &a.game, &a.theme, Some(&p.f.src));
        if pose::approved(&p.run, &p.cell) && !a.redo {
            bail!(
                "the clip {} is approved: it is made again only on the owner's word, with --redo",
                p.name
            );
        }
    }
    let mut paid = None;
    let video = match (&a.video, &a.frames_dir) {
        (Some(v), _) => Some(v.clone()),
        (_, Some(_)) => None,
        _ => {
            if let Some((c, ..)) = &call {
                crate::theme_generate::spend_gate(a.yes, person)?.confirm(
                    &text,
                    &format!(
                        "Spend about {} credits ({})?",
                        c.credits,
                        dollars(c.credits)
                    ),
                )?;
            }
            let client = Client::new(&a.api, rw::load_key(&paths.home)?);
            fs::create_dir_all(&p.run)?;
            crate::theme_generate::lock(&p.run)?;
            let made = make_video(
                &client,
                &p,
                call.as_ref().map(|(c, b, _)| (c, b)),
                a.task.as_deref(),
            );
            crate::theme_generate::unlock(&p.run);
            let (task, file) = made.map_err(|x| anyhow!("{}", client.redact(&format!("{x:#}"))))?;
            let _ = writeln!(
                text,
                "task {task}: its video is {} (cut it again for nothing with --video)",
                file.display()
            );
            out["task"] = json!(task);
            if let Some((c, ..)) = &call {
                paid = Some((c.clone(), task));
            }
            Some(file)
        }
    };
    let (v, source) = match (&video, &a.frames_dir) {
        (Some(f), _) => (Frames::of_video(f)?, sha_of(&fs::read(f)?)),
        (None, Some(d)) => {
            if !(a.fps.is_finite() && a.fps > 0.0) {
                bail!("--fps {}: above 0", a.fps);
            }
            let v = Frames::of_dir(d, a.fps)?;
            let source = format!("{} PNGs", v.files.len());
            (v, source)
        }
        (None, None) => bail!("no video"),
    };
    let after = |e: anyhow::Error| match &video {
        Some(f) if paid.is_some() => e.context(format!(
            "the video is made and kept: cut it again for nothing with --video {}",
            f.display()
        )),
        _ => e,
    };
    let m = cut(a, &p, &v, a.words.is_some() || a.task.is_some()).map_err(after)?;
    let (record, art) = records(a, &mut p, &m).map_err(after)?;
    let film = clip::film(&m.pictures, &m.times, [255, 0, 255])?;
    let _ = writeln!(text, "{}:", p.name);
    for s in m.said.iter().chain(p.notes.iter().map(|n| n as _)) {
        let _ = writeln!(text, "  {s}");
    }
    out["pictures"] = json!(m.pictures.len());
    out["frames"] = json!(m.frames);
    out["placing"] = json!(m.placing);
    out["times"] = json!(m.times);
    out["files"] = json!(files(&p, m.pictures.len()));
    out["notes"] = json!(p.notes);
    out["dry_run"] = json!(a.dry_run);
    if let Some(f) = &a.preview {
        fs::write(f, &film).with_context(|| format!("writing {}", f.display()))?;
        let _ = writeln!(text, "  the clip as it plays: {}", f.display());
    }
    if a.dry_run {
        text.push_str("dry run: nothing was written\n");
        return Ok(Outcome::ok(out, text));
    }
    let wrote = write(&p, &m, &record, &art)?;
    let c = review(&p, &m, &film, &source, paid.as_ref())?;
    let _ = writeln!(
        text,
        "wrote {} pictures to {}, {} and art.txt; nothing is committed\n{} round {} ({}) waits on the pending page as one clip (gp theme pending {} {}). Nothing is approved: the owner says.\nnext: gp theme actor check {} {} and gp theme look check",
        m.pictures.len(),
        p.f.dir.join("art/clips").join(&p.name).display(),
        wrote[m.pictures.len()].display(),
        p.cell,
        c.round,
        pose::sha12(&c.sha256),
        a.game,
        a.theme,
        a.game,
        a.theme,
    );
    out["wrote"] = json!(wrote);
    out["round"] = json!(c.round);
    out["sha256"] = json!(c.sha256);
    Ok(Outcome::ok(out, text))
}
