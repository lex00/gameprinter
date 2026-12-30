//! `gp theme actor copy`: an actor of one theme brought into another, of
//! the same game or another (GitHub issue 463).
//!
//! What comes with him: his record, the pictures his record draws (his
//! still among them), his set of moves, every clip of his with its
//! pictures, and each of those pictures' records in the theme's run (its
//! record, its candidates' lines with their recipes, the candidates'
//! pictures) with the approvals and the verdicts given on them.
//!
//! The pictures are fitted to the new theme as a cut fits a clip
//! ([`crate::theme_clip::placing`]): one foot point and one height. The
//! foot and the height are those of the still the new theme has for an
//! actor of that name, else his own from the body's top left, and the
//! pictures are drawn at the new theme's pixels to a game pixel. A
//! picture that needs no change is copied byte for byte.
//!
//! No call is made. The videos his clips were cut from and the run's
//! ledger stay where they are: the ledger says what the first theme paid.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail};
use clap::{ArgGroup, Args};
use gp_evidence::Paths;
use gp_mcp::{layers, pose};
use gp_theme::pix::Rgba;
use gp_theme_records::actor::{self, Actor};
use gp_theme_records::build::Stream;
use gp_theme_records::theme;
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_build::{self, Folders};
use crate::theme_clip::{self as clip, Placing};

#[derive(Args, Debug, Clone)]
#[command(group(ArgGroup::new("how").required(true).args(["dry_run", "write"])))]
pub struct CopyArgs {
    /// The game he is in, by its folder's name in the games checkout.
    pub from_game: String,
    /// The theme he is in: FROM_GAME/themes/FROM_THEME and its source.
    pub from_theme: String,
    /// The actor (his record in FROM_THEME-src/actors).
    pub actor: String,
    /// The game he goes to.
    pub to_game: String,
    /// The theme he goes to: TO_GAME/themes/TO_THEME and its source.
    pub to_theme: String,
    /// His name there. Default: his own. His clips named ACTOR-... take
    /// the new name in its place.
    #[arg(long = "as", value_name = "NAME")]
    pub name: Option<String>,
    /// The body of the new game he is drawn for. Default: the body the
    /// actor of that name there has, else his own body's name, else his
    /// name, where the game's data layer has it.
    #[arg(long, value_name = "BODY")]
    pub body: Option<String>,
    /// How tall his still stands there, in game pixels. Default: as tall
    /// as the still of the actor of that name there, else as he was.
    #[arg(long, value_name = "N")]
    pub height: Option<f64>,
    /// Say what would be written, and write nothing.
    #[arg(long)]
    pub dry_run: bool,
    /// Write it.
    #[arg(long)]
    pub write: bool,
    /// Write over an actor of that name, his set and his clips there.
    #[arg(long)]
    pub replace: bool,
    /// The games checkout (default: $GP_GAMES_DIR, else one found at,
    /// above or beside the working folder).
    #[arg(long, value_name = "DIR")]
    pub games: Option<PathBuf>,
}

/// The theme's folders, of a games checkout or a copy.
fn folders(game: &str, theme: &str, games: Option<&Path>) -> Result<(PathBuf, Folders)> {
    let games = gp_cli_kit::games::games_of(games, game).ok_or_else(|| {
        anyhow!(
            "no games checkout found: give it with --games ({})",
            gp_cli_kit::games::games_looked(games)
        )
    })?;
    let dir = games.join(game).join("themes").join(theme).join("theme");
    if !dir.is_dir() {
        bail!("{} is not there", dir.display());
    }
    let f = theme_build::folders_of(&dir).ok_or_else(|| {
        anyhow!(
            "{} has no source folder {theme}-src beside it, where its actors are",
            dir.display()
        )
    })?;
    Ok((games, f))
}

/// Where the figure stands and how tall, in a theme's pixels from the
/// body's top left.
#[derive(Debug, Clone, Copy)]
struct Stand {
    foot: [f64; 2],
    height: f64,
    pixels: u32,
}

impl Stand {
    /// The stand of a still drawn `size` at `at`, in game pixels.
    fn of(file: &Path, size: [i64; 2], at: [i64; 2], pixels: u32) -> Result<Stand> {
        let img = shown(file, size, pixels)?;
        let b = clip::solid(&img)
            .ok_or_else(|| anyhow!("the still {} has no solid pixel", file.display()))?;
        let f = clip::foot(b);
        let s = f64::from(pixels);
        Ok(Stand {
            foot: [at[0] as f64 * s + f[0], at[1] as f64 * s + f[1]],
            height: f64::from(b[3] - b[1]),
            pixels,
        })
    }

    /// The foot in the pixels of a picture drawn at `at`, in game pixels
    /// from the body's top left.
    fn foot_from(&self, at: [i64; 2]) -> [f64; 2] {
        let s = f64::from(self.pixels);
        [0, 1].map(|k| self.foot[k] - at[k] as f64 * s)
    }

    fn game(&self) -> ([f64; 2], f64) {
        let s = f64::from(self.pixels);
        ([self.foot[0] / s, self.foot[1] / s], self.height / s)
    }
}

/// How long a clip that stays on its last picture shows it, as a cut
/// writes it.
const STAY: u64 = 36_000;

/// A picture at the size the game shows it, as a cut reads a still.
fn shown(file: &Path, size: [i64; 2], pixels: u32) -> Result<Rgba> {
    let img = Rgba::load(file).map_err(|e| anyhow!("{}: {e}", file.display()))?;
    let want = size.map(|n| (n.max(1) as u32) * pixels);
    Ok(if want == [img.width, img.height] {
        img
    } else {
        crate::theme_fit::area_scale(&img, want[0], want[1])
    })
}

/// One picture to write.
#[derive(Debug, Clone)]
struct Picture {
    from: PathBuf,
    to: PathBuf,
    /// Its size in the first theme, in game pixels.
    size: [i64; 2],
    /// None: its bytes are copied as they are.
    placing: Option<Placing>,
}

/// One clip of his.
struct Clip {
    name: String,
    to: String,
    pictures: usize,
    size: [i64; 2],
    at: [i64; 2],
    /// Its pictures' files in the new theme, in order.
    files: Vec<String>,
    note: Option<String>,
}

/// A text file to write.
struct Text {
    to: PathBuf,
    text: String,
}

struct Plan {
    name: String,
    body: String,
    was: Stand,
    now: Stand,
    record: Actor,
    /// The new theme's behaviours that play a clip of his by its name.
    behaviours: Vec<gp_theme_records::behaviour::Behaviour>,
    settings: Option<theme::Settings>,
    to: Folders,
    to_run: PathBuf,
    link: bool,
    quality: u8,
    format: String,
    pictures: Vec<Picture>,
    clips: Vec<Clip>,
    texts: Vec<Text>,
    /// Files copied as they are: the candidates' pictures.
    files: Vec<(PathBuf, PathBuf)>,
    /// Lines added to a verdicts file.
    verdicts: Vec<(PathBuf, Vec<String>)>,
    cells: usize,
    approved: usize,
    /// What is there already and would be written over.
    there: Vec<String>,
    /// The clips' folders there, cleared first.
    clear: Vec<PathBuf>,
    notes: Vec<String>,
    art: Option<String>,
}

/// Fits one canvas of the first theme, `size` game pixels with the
/// figure's foot at `foot` in its own pixels, to the new stand. None when
/// its pixels need no change; then only its place moves, by whole game
/// pixels.
fn fit(
    size: [i64; 2],
    foot: [f64; 2],
    was: &Stand,
    now: &Stand,
) -> (Option<Placing>, [i64; 2], [i64; 2]) {
    let d = f64::from(now.pixels);
    let at = [0, 1].map(|k| (now.foot[k] - foot[k]) / d);
    let whole = at.iter().all(|m| (m - m.round()).abs() < 1e-9);
    if was.pixels == now.pixels && (was.height - now.height).abs() < 1e-9 && whole {
        return (None, size, at.map(|v| v.round() as i64));
    }
    let px = size.map(|n| (n.max(1) as u32) * was.pixels);
    let p = clip::placing(
        &[[0, 0, px[0], px[1]]],
        foot,
        was.height.round().max(1.0) as u32,
        now.foot,
        now.height,
        now.pixels,
    );
    let (size, at) = (p.size, p.at);
    (Some(p), size, at)
}

/// The numbers of a candidate's setting, `a,b,c`.
fn nums(c: &pose::Candidate, k: &str) -> Option<Vec<f64>> {
    (c.settings.get(k)?.split(','))
        .map(|v| v.trim().parse().ok())
        .collect()
}

/// The foot of a clip no record places, in its pictures' own pixels, by
/// what its newest cut kept: its crop box, foot and scale in its video,
/// put through the cut's own sum ([`clip::placing`]). The cut drew the
/// crop box out to whole game pixels from the body: by how much is found
/// from the still as it is now where that gives the pictures' size (true
/// with it), else from the pictures' size alone, to within a game pixel.
fn foot_by_cut(c: &pose::Candidate, size: [i64; 2], was: &Stand) -> Option<([f64; 2], bool)> {
    let fit = nums(c, "figure_fit").filter(|f| f.len() == 7);
    let crop = match &fit {
        Some(f) => f[3..7].to_vec(),
        None => nums(c, "crop").filter(|f| f.len() == 4)?,
    };
    let foot = match &fit {
        Some(f) => f[1..3].to_vec(),
        None => nums(c, "foot").filter(|f| f.len() == 2)?,
    };
    let scale = match (nums(c, "scale").and_then(|v| v.first().copied()), &fit) {
        (Some(v), _) => v,
        (None, Some(f)) => f[0] / was.height,
        (None, None) => return None,
    };
    if !(scale.is_finite() && scale > 0.0) {
        return None;
    }
    let s = f64::from(was.pixels);
    let mut exact = true;
    let at = [0, 1].map(|k| {
        let long = (crop[k + 2] - crop[k]) / (scale * s);
        let from = (was.foot[k] + (crop[k] - foot[k]) / scale) / s;
        let part = from - (from + 1e-6).floor();
        let part = if ((part + long - 1e-6).ceil() as i64) == size[k] {
            part
        } else {
            exact = false;
            let (low, high) = (
                (size[k] as f64 - 1.0 - long).max(0.0),
                (size[k] as f64 - long).min(1.0),
            );
            if low <= high { (low + high) / 2.0 } else { 0.0 }
        };
        (foot[k] - crop[k]) / scale + part * s
    });
    Some((at, exact))
}

/// A picture file's name in the new theme: the actor's folder and his
/// clips' take their new names, and any other picture goes in his folder.
fn file_to(art: &str, a: &str, name: &str, clips: &BTreeMap<String, String>, ext: &str) -> String {
    let stem = |f: &str| f.rsplit_once('.').map_or(f, |(s, _)| s).to_owned();
    let parts: Vec<&str> = art.split('/').collect();
    match parts.as_slice() {
        ["art", "clips", c, f] if clips.contains_key(*c) => {
            format!("art/clips/{}/{}.{ext}", clips[*c], stem(f))
        }
        ["art", "actors", who, rest @ ..] if who == &a && !rest.is_empty() => {
            format!("art/actors/{name}/{}.{ext}", stem(&rest.join("/")))
        }
        _ => format!(
            "art/actors/{name}/{}.{ext}",
            stem(parts.last().copied().unwrap_or(art))
        ),
    }
}

/// A record's text with one `KEY = "WAS"` line's value changed.
fn renamed(text: &str, pairs: &[(&str, &str, &str)]) -> String {
    let mut out: Vec<String> = Vec::new();
    for l in text.lines() {
        let hit = pairs
            .iter()
            .find(|(key, was, _)| l.trim() == format!("{key} = \"{was}\""));
        out.push(match hit {
            Some((key, _, now)) => {
                let lead = &l[..l.len() - l.trim_start().len()];
                format!("{lead}{key} = \"{now}\"")
            }
            None => l.to_owned(),
        });
    }
    out.join("\n") + "\n"
}

/// The file `rel` of a run, in the home's run or the source's.
fn in_runs(runs: &[PathBuf], rel: &str) -> Option<PathBuf> {
    runs.iter()
        .map(|r| pose::real(&r.join(rel)))
        .find(|p| p.is_file())
}

fn plan(a: &CopyArgs, paths: &Paths) -> Result<Plan> {
    let (_, from) = folders(&a.from_game, &a.from_theme, a.games.as_deref())?;
    let (_, to) = folders(&a.to_game, &a.to_theme, a.games.as_deref())?;
    let name = a.name.clone().unwrap_or_else(|| a.actor.clone());
    if !actor::name_ok(&name) {
        bail!("{name:?} can't name an actor: lower-case letters, digits, `-` and `_` (--as)");
    }
    if from.src == to.src && name == a.actor {
        bail!("that is the same actor of the same theme: give him another name there with --as");
    }
    let (raws, _) = actor::read_all(&from.src);
    let raw = raws.iter().find(|x| x.name == a.actor).ok_or_else(|| {
        anyhow!(
            "{}/{} has no actor {}: {}",
            a.from_game,
            a.from_theme,
            a.actor,
            raws.iter()
                .map(|x| x.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })?;
    if raw.version() < 2 || raw.body.is_none() {
        bail!(
            "actor {} is a version 1 record, drawn in place of its own game's sprites: only an actor of a body (gp-actor 2) is copied",
            raw.name
        );
    }
    let mut notes = Vec::new();

    // Where he stands in his own theme: his still.
    let (ps, pd) = (
        crate::theme_generate::theme_scale(Some(&from.root)),
        crate::theme_generate::theme_scale(Some(&to.root)),
    );
    let still = raw
        .poses
        .iter()
        .find(|p| !p.art.is_empty())
        .ok_or_else(|| anyhow!("actor {} has no picture: nothing to copy", raw.name))?;
    let was = Stand::of(&from.dir.join(&still.art), still.size, still.at, ps)?;

    // The new theme: its records, the actor of that name and the body.
    let mut loaded = theme_build::load(&to.src)?;
    let have = fs::read_to_string(to.dir.join("art.txt")).unwrap_or_default();
    if !loaded.settings.build.has(Stream::Art) {
        bail!(
            "{} is not built from records, so an actor's poses make no lines of it: gp theme build {} {} --take --write puts it on them",
            to.dir.join("art.txt").display(),
            a.to_game,
            a.to_theme
        );
    }
    if loaded.built(Stream::Art)?.is_some_and(|b| b != have) {
        bail!(
            "{} is not what the theme's records make, and building it would lose what differs: gp theme build {} {} --check says what",
            to.dir.join("art.txt").display(),
            a.to_game,
            a.to_theme
        );
    }
    let there_was = loaded.actors.iter().find(|x| x.name == name).cloned();
    let mut there = Vec::new();
    if there_was.is_some() {
        there.push(format!(
            "the actor {}",
            actor::path(&to.src, &name).display()
        ));
    }
    let bodies: Vec<String> = (loaded.data.iter())
        .flat_map(|d| d.bodies.iter().map(|b| b.name.clone()))
        .collect();
    let own_body = raw.body.clone().unwrap_or_default();
    let body = (a.body.clone())
        .or_else(|| there_was.as_ref().and_then(|x| x.body.clone()))
        .or_else(|| bodies.contains(&own_body).then(|| own_body.clone()))
        .or_else(|| bodies.contains(&name).then(|| name.clone()))
        .ok_or_else(|| {
            anyhow!(
                "say the body of {} he is drawn for with --body: its data layer has {}",
                a.to_game,
                bodies.join(", ")
            )
        })?;
    let poses: Vec<String> = (loaded.data.iter())
        .flat_map(|d| d.bodies.iter().filter(|b| b.name == body))
        .flat_map(|b| b.poses.iter().map(|p| p.name.clone()))
        .collect();
    if !bodies.contains(&body) {
        bail!(
            "the data layer of {} has no body {body}: it has {}",
            a.to_game,
            bodies.join(", ")
        );
    }
    if let Some(p) = raw.poses.iter().find(|p| !poses.contains(&p.name)) {
        bail!(
            "the body {body} of {} has no pose {}, which he has: it has {}",
            a.to_game,
            p.name,
            poses.join(", ")
        );
    }
    let theirs = there_was
        .iter()
        .flat_map(|x| &x.poses)
        .filter(|p| !p.art.is_empty())
        .find_map(|p| Stand::of(&to.dir.join(&p.art), p.size, p.at, pd).ok());
    let d = f64::from(pd);
    let mut now = theirs.unwrap_or(Stand {
        foot: was.game().0.map(|v| v * d),
        height: was.game().1 * d,
        pixels: pd,
    });
    match a.height {
        Some(h) if h.is_finite() && h > 0.0 => now.height = h * d,
        Some(h) => bail!("--height {h}: above 0"),
        None => {}
    }

    // His clips: the set's, the record's, and the theme's others that are
    // his by their records.
    let from_runs = [
        pose::run_dir(&paths.home, &a.from_game, &a.from_theme),
        pose::source_run(&from.src),
    ];
    let who = raw.identity.clone().unwrap_or_else(|| raw.name.clone());
    let who_to = match &raw.identity {
        Some(i) => i.clone(),
        None => name.clone(),
    };
    let set_file = from.src.join("moves").join(format!("{}.toml", raw.name));
    let set = fs::read_to_string(&set_file).ok();
    let mut clip_names: BTreeSet<String> = BTreeSet::new();
    if let Some(t) = set.as_ref().and_then(|t| t.parse::<toml::Table>().ok()) {
        for c in t
            .get("clip")
            .and_then(|c| c.as_array())
            .into_iter()
            .flatten()
        {
            if let Some(n) = c.get("name").and_then(|n| n.as_str()) {
                clip_names.insert(n.to_owned());
            }
        }
    }
    let clips_dir = from.dir.join("art/clips");
    let folder_of = |art: &str| -> Option<String> {
        let rest = art.strip_prefix("art/clips/")?;
        rest.split_once('/').map(|(c, _)| c.to_owned())
    };
    let mut placed: BTreeMap<String, ([i64; 2], [i64; 2])> = BTreeMap::new();
    for p in &raw.poses {
        let draws = (p.timed.iter().chain(&p.also)).map(|d| (&d.art, d.size, d.at));
        for (art, size, at) in std::iter::once((&p.art, p.size, p.at)).chain(draws) {
            if let Some(c) = folder_of(art) {
                placed.entry(c).or_insert((size, at));
            }
        }
    }
    let (behaviours, _) = gp_theme_records::behaviour::read_all(&from.src);
    for b in behaviours.iter().filter(|b| b.actor == raw.name) {
        for f in &b.frames {
            if let Some(c) = folder_of(&f.art) {
                placed.entry(c).or_insert((f.size, f.at));
            }
        }
        notes.push(format!(
            "the behaviour {} is of the first game's own ({}): its pictures come, its record does not. gp theme pose clip --play or --sprite puts them on one of the new game's",
            b.name,
            if b.sprite.is_empty() { format!("{}.{}", b.entity, b.play) } else { b.sprite.clone() }
        ));
    }
    clip_names.extend(placed.keys().cloned());
    for e in fs::read_dir(&clips_dir).into_iter().flatten().flatten() {
        let Ok(n) = e.file_name().into_string() else {
            continue;
        };
        if !e.path().is_dir() || clip_names.contains(&n) {
            continue;
        }
        let his = match (from_runs.iter()).find_map(|r| pose::read(r, &format!("clip-{n}"))) {
            Some(r) => r.character == who,
            None => n.starts_with(&format!("{}-", raw.name)),
        };
        if his {
            clip_names.insert(n);
        }
    }
    let renamed_clip = |c: &str| match c.strip_prefix(&format!("{}-", raw.name)) {
        Some(rest) => format!("{name}-{rest}"),
        None => c.to_owned(),
    };
    let clip_to: BTreeMap<String, String> = (clip_names.iter())
        .map(|c| (c.clone(), renamed_clip(c)))
        .collect();

    // The pictures, each fitted.
    let to_run = pose::run_dir(&paths.home, &a.to_game, &a.to_theme);
    let theirs = layers::read(&to_run)
        .or_else(|| layers::read(&pose::source_run(&to.src)))
        .map(|l| l.theme)
        .unwrap_or_default();
    let (format, quality) = (theirs.picture_format().to_owned(), theirs.picture_quality());
    let mut pictures: BTreeMap<String, Picture> = BTreeMap::new();
    let mut put = |art: &str, size: [i64; 2], foot: [f64; 2]| -> (String, [i64; 2], [i64; 2]) {
        let (placing, size_to, at_to) = fit(size, foot, &was, &now);
        let ext = art.rsplit_once('.').map_or("png", |(_, e)| e);
        // A picture copied as it is keeps its format.
        let ext = if placing.is_none() {
            ext
        } else {
            format.as_str()
        };
        let file = file_to(art, &raw.name, &name, &clip_to, ext);
        pictures.entry(file.clone()).or_insert(Picture {
            from: from.dir.join(art),
            to: to.dir.join(&file),
            size,
            placing,
        });
        (file, size_to, at_to)
    };
    let mut record = raw.clone();
    record.name.clone_from(&name);
    record.body = Some(body.clone());
    for p in &mut record.poses {
        if !p.art.is_empty() {
            (p.art, p.size, p.at) = put(&p.art, p.size, was.foot_from(p.at));
        }
        for d in p.timed.iter_mut().chain(&mut p.also) {
            (d.art, d.size, d.at) = put(&d.art, d.size, was.foot_from(d.at));
        }
        for g in &mut p.angles {
            (g.art, g.size, g.at) = put(&g.art, g.size, was.foot_from(g.at));
        }
    }
    let mut clips = Vec::new();
    let mut clear = Vec::new();
    for (c, c_to) in &clip_to {
        let mut files: Vec<String> = fs::read_dir(clips_dir.join(c))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|f| {
                let ext = f.rsplit_once('.').map_or("", |(_, e)| e);
                layers::PICTURE_FORMATS.contains(&ext)
            })
            .collect();
        files.sort();
        let Some(first) = files.first() else {
            notes.push(format!("the clip {c} has no picture in the theme: left"));
            continue;
        };
        let img = Rgba::load(&clips_dir.join(c).join(first)).map_err(|e| anyhow!("{c}: {e}"))?;
        let mut note = None;
        let (size, foot) = match placed.get(c) {
            Some((size, at)) => (*size, was.foot_from(*at)),
            None => {
                let size = [
                    i64::from(img.width.div_ceil(ps)),
                    i64::from(img.height.div_ceil(ps)),
                ];
                // The cut whose sum gives the pictures' size is the one
                // the theme has: the newest such, else the newest.
                let cuts: Vec<([f64; 2], bool)> = (from_runs.iter())
                    .map(|r| pose::candidates(r, &format!("clip-{c}")))
                    .find(|k| !k.is_empty())
                    .unwrap_or_default()
                    .iter()
                    .rev()
                    .filter_map(|k| foot_by_cut(k, size, &was))
                    .collect();
                let kept = (cuts.iter().find(|k| k.1).or(cuts.first())).copied();
                match kept {
                    Some((foot, true)) => (size, foot),
                    Some((foot, false)) => {
                        note = Some("its still stood elsewhere when it was cut, so its foot is its cut's own, to within a game pixel".to_owned());
                        (size, foot)
                    }
                    None => {
                        // No cut is kept: the first picture's own foot.
                        let b = clip::solid(&img)
                            .ok_or_else(|| anyhow!("{c}: its first picture has no solid pixel"))?;
                        note = Some(
                            "no cut of it is kept, so its foot is its first picture's".to_owned(),
                        );
                        (size, clip::foot(b))
                    }
                }
            }
        };
        let mut placed_to = (size, [0, 0]);
        let mut files_to = Vec::new();
        for f in &files {
            let (file, s, t) = put(&format!("art/clips/{c}/{f}"), size, foot);
            placed_to = (s, t);
            files_to.push(file);
        }
        let dir = to.dir.join("art/clips").join(c_to);
        if dir.is_dir() {
            there.push(format!("the clip {}", dir.display()));
            clear.push(dir);
        }
        clips.push(Clip {
            name: c.clone(),
            to: c_to.clone(),
            pictures: files.len(),
            size: placed_to.0,
            at: placed_to.1,
            files: files_to,
            note,
        });
    }
    // A clip there of the same name: another actor's is left, and a
    // behaviour of the new theme that plays it keeps its length and plays
    // the pictures that come.
    let folder_to = |art: &str| {
        clips
            .iter()
            .find(|c| folder_of(art).as_deref() == Some(&c.to))
    };
    for x in loaded.actors.iter().filter(|x| x.name != name) {
        let arts = x.poses.iter().flat_map(|p| {
            std::iter::once(&p.art).chain(p.timed.iter().chain(&p.also).map(|d| &d.art))
        });
        if let Some(c) = arts.filter_map(|art| folder_to(art)).next() {
            bail!(
                "the clip {} of {}/{} is drawn by its actor {}: bring this one in under another name with --as",
                c.to,
                a.to_game,
                a.to_theme,
                x.name
            );
        }
    }
    let mut replayed = Vec::new();
    for b in &mut loaded.behaviours {
        let Some(c) = b.frames.first().and_then(|f| folder_to(&f.art)) else {
            continue;
        };
        if !b
            .frames
            .iter()
            .all(|f| folder_of(&f.art).as_deref() == Some(&c.to))
        {
            bail!(
                "the behaviour {} of {}/{} draws the clip {} and other pictures too: bring this one in under another name with --as",
                b.name,
                a.to_game,
                a.to_theme,
                c.to
            );
        }
        let end = b.frames.iter().filter_map(|f| f.to).max().unwrap_or(0);
        let (total, stay) = if end > STAY {
            (end - STAY, STAY)
        } else {
            (end, 0)
        };
        let times = clip::timing(c.files.len(), total);
        let last = c.files.len() - 1;
        b.frames = (c.files.iter().zip(&times).enumerate())
            .map(
                |(k, (art, (from, to)))| gp_theme_records::behaviour::Frame {
                    art: art.clone(),
                    size: c.size,
                    at: c.at,
                    from: Some(*from),
                    to: Some(if k == last { to + stay } else { *to }),
                    transform: None,
                },
            )
            .collect();
        b.what = format!(
            "a clip of {} pictures, copied from another theme",
            c.files.len()
        );
        there.push(format!(
            "the pictures of the behaviour {}, which keeps its {} game frames",
            b.name,
            times.last().map_or(0, |t| t.1)
        ));
        replayed.push(b.clone());
    }

    // The run: where its text goes, and each picture's record.
    let to_source = pose::source_run(&to.src);
    let linked = pose::linked_source(&to_run);
    let link = linked.is_none() && !to_run.join("poses").is_dir();
    let in_source = link || linked.as_ref() == Some(&to_source);
    let text_run = if in_source { to_source } else { to_run.clone() };
    if !in_source {
        notes.push(format!(
            "the run of {}/{} is in the home only, not linked to the theme's source, so the pictures' records go there: gp theme pose move {} {} --write copies the run into the source",
            a.to_game, a.to_theme, a.to_game, a.to_theme
        ));
    }
    let mut cells: Vec<(String, String)> = Vec::new();
    for p in &mut record.poses {
        let own = format!("{}-{}", raw.name, p.name);
        let cell = (p.picture.clone())
            .or_else(|| (from_runs.iter().any(|r| pose::read(r, &own).is_some())).then_some(own));
        let Some(cell) = cell else { continue };
        let cell_to = match cell.strip_prefix(&format!("{}-", raw.name)) {
            Some(rest) => format!("{name}-{rest}"),
            None => cell.clone(),
        };
        if p.picture.is_some() {
            // A pose names its record only where the theme's source has it.
            p.picture = in_source.then(|| cell_to.clone());
            p.placed = !in_source;
        }
        cells.push((cell, cell_to));
    }
    for c in &clips {
        cells.push((format!("clip-{}", c.name), format!("clip-{}", c.to)));
    }
    let mut texts = Vec::new();
    let mut files = Vec::new();
    let mut approved = 0;
    let mut cells_there = 0;
    let poses_dirs: Vec<PathBuf> = {
        let mut d: Vec<PathBuf> = (from_runs.iter())
            .map(|r| pose::real_dir(&r.join("poses")))
            .collect();
        d.dedup();
        d
    };
    for (cell, cell_to) in &cells {
        let mut any = false;
        for dir in &poses_dirs {
            for e in fs::read_dir(dir).into_iter().flatten().flatten() {
                let Ok(f) = e.file_name().into_string() else {
                    continue;
                };
                let Some(end) = f.strip_prefix(&format!("{cell}.")) else {
                    continue;
                };
                let to_file = text_run.join("poses").join(format!("{cell_to}.{end}"));
                if !pose::committed(&format!("poses/{f}"))
                    || texts.iter().any(|t: &Text| t.to == to_file)
                {
                    continue;
                }
                let Ok(mut text) = fs::read_to_string(e.path()) else {
                    continue;
                };
                if end == "toml" {
                    text = renamed(
                        &text,
                        &[
                            ("id", cell.as_str(), cell_to.as_str()),
                            ("cell", cell.as_str(), cell_to.as_str()),
                            ("character", who.as_str(), who_to.as_str()),
                        ],
                    );
                    approved += usize::from(text.lines().any(|l| l.trim() == "approved = true"));
                    if to_file.is_file() {
                        there.push(format!("the record {}", to_file.display()));
                    }
                }
                any = true;
                texts.push(Text { to: to_file, text });
            }
        }
        // The cell's folder: its frame, kept with the text, and its
        // candidates' pictures, kept in the home.
        if let Some(f) = in_runs(&from_runs, &format!("poses/{cell}/frame.json")) {
            texts.push(Text {
                to: text_run.join("poses").join(cell_to).join("frame.json"),
                text: fs::read_to_string(&f).unwrap_or_default(),
            });
        }
        for e in fs::read_dir(from_runs[0].join("poses").join(cell))
            .into_iter()
            .flatten()
            .flatten()
        {
            let Ok(f) = e.file_name().into_string() else {
                continue;
            };
            if e.path().is_file() && f != "frame.json" && !f.starts_with('.') {
                files.push((e.path(), to_run.join("poses").join(cell_to).join(f)));
            }
        }
        cells_there += usize::from(any);
    }
    // The character's words.
    if let Some(f) = in_runs(
        &from_runs,
        &format!("prompts/characters/{}.toml", pose::safe(&who)),
    ) {
        let to_file = text_run
            .join("prompts/characters")
            .join(format!("{}.toml", pose::safe(&who_to)));
        if to_file.is_file() && !a.replace {
            notes.push(format!(
                "{} is there, so the character's words are left as the new theme has them",
                to_file.display()
            ));
        } else {
            let text = fs::read_to_string(&f).unwrap_or_default();
            texts.push(Text {
                to: to_file,
                text: renamed(&text, &[("name", who.as_str(), who_to.as_str())]),
            });
        }
    }
    // The verdicts given on his pictures: the run's lines and the source's.
    let names: BTreeMap<&str, &str> = (cells.iter())
        .map(|(c, t)| (c.as_str(), t.as_str()))
        .collect();
    let mut verdicts = Vec::new();
    let lines_of = |file: &Path, to: &Path, turn: &dyn Fn(&mut Value) -> bool| {
        let had = fs::read_to_string(to).unwrap_or_default();
        let lines: Vec<String> = fs::read_to_string(file)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter_map(|mut v| turn(&mut v).then(|| v.to_string()))
            .filter(|l| !had.lines().any(|h| h == l))
            .collect();
        (to.to_path_buf(), lines)
    };
    let run_lines = lines_of(
        &from_runs[0].join(crate::theme_verdicts::FILE),
        &to_run.join(crate::theme_verdicts::FILE),
        &|v| {
            let Some(to) = v["cell"].as_str().and_then(|c| names.get(c)) else {
                return false;
            };
            v["cell"] = json!(to);
            // A patch is a path in the home, of the first theme's.
            if let Some(o) = v.as_object_mut() {
                o.remove("patch");
            }
            true
        },
    );
    let src_lines = lines_of(
        &from.src.join(crate::theme_verdicts::FILE),
        &to.src.join(crate::theme_verdicts::FILE),
        &|v| {
            let to = (v["what"]["asset"].as_str())
                .and_then(|s| s.strip_prefix("pose/"))
                .and_then(|c| names.get(c));
            let Some(to) = to else { return false };
            v["what"]["asset"] = json!(format!("pose/{to}"));
            true
        },
    );
    for l in [run_lines, src_lines] {
        if !l.1.is_empty() {
            verdicts.push(l);
        }
    }

    // His set of moves.
    if let Some(t) = &set {
        let to_file = to.src.join("moves").join(format!("{name}.toml"));
        if to_file.is_file() {
            there.push(format!("the set {}", to_file.display()));
        }
        let mut pairs: Vec<(&str, &str, &str)> = vec![("actor", raw.name.as_str(), name.as_str())];
        pairs.extend(
            clip_to
                .iter()
                .map(|(c, t)| ("name", c.as_str(), t.as_str())),
        );
        texts.push(Text {
            to: to_file,
            text: renamed(t, &pairs),
        });
    }

    // The build plan and what the records make.
    let mut settings = loaded.settings.clone();
    let entry = format!("poses {name}");
    for o in [
        &mut settings.build.art_order,
        &mut settings.build.made_from_order,
    ] {
        if !o.trim().is_empty() && !o.lines().any(|l| l.trim() == entry) {
            *o = format!("{}\n{entry}", o.trim_end());
        }
    }
    let settings = (settings != loaded.settings).then_some(settings);
    if let Some(s) = &settings {
        loaded.settings = s.clone();
    }
    let mut joined = record.clone();
    for p in joined.poses.iter_mut().filter(|p| p.picture.is_some()) {
        p.from.get_or_insert(actor::PictureFrom::Whole);
    }
    for list in [&mut loaded.actors, &mut loaded.resolved] {
        list.retain(|x| x.name != name);
        list.push(joined.clone());
        list.sort_by(|x, y| x.name.cmp(&y.name));
    }
    let art = loaded.built(Stream::Art)?;

    Ok(Plan {
        name,
        body,
        was,
        now,
        record,
        behaviours: replayed,
        settings,
        to,
        to_run,
        link,
        quality,
        format,
        pictures: pictures.into_values().collect(),
        clips,
        texts,
        files,
        verdicts,
        cells: cells_there,
        approved,
        there,
        clear,
        notes,
        art,
    })
}

/// One picture's bytes in the new theme.
fn drawn(p: &Picture, pixels: u32, format: &str, quality: u8) -> Result<Vec<u8>> {
    let Some(placing) = &p.placing else {
        return fs::read(&p.from).with_context(|| p.from.display().to_string());
    };
    let img = clip::draw(&shown(&p.from, p.size, pixels)?, placing);
    layers::encoded(&img, format, quality).map_err(anyhow::Error::msg)
}

fn put(f: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(d) = f.parent() {
        fs::create_dir_all(d).with_context(|| d.display().to_string())?;
    }
    fs::write(f, bytes).with_context(|| format!("writing {}", f.display()))
}

fn write(p: &Plan) -> Result<()> {
    if p.link {
        pose::link_source(&p.to_run, &pose::source_run(&p.to.src)).map_err(anyhow::Error::msg)?;
    }
    for d in &p.clear {
        fs::remove_dir_all(d).with_context(|| format!("clearing {}", d.display()))?;
    }
    // The pictures, drawn on every core.
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let share = p.pictures.len().div_ceil(cores).max(1);
    std::thread::scope(|s| {
        let jobs: Vec<_> = (p.pictures.chunks(share))
            .map(|part| {
                s.spawn(move || -> Result<()> {
                    for x in part {
                        put(&x.to, &drawn(x, p.was.pixels, &p.format, p.quality)?)?;
                    }
                    Ok(())
                })
            })
            .collect();
        jobs.into_iter().try_for_each(|j| {
            j.join()
                .map_err(|_| anyhow!("a picture's drawing stopped"))?
        })
    })?;
    for (from, to) in &p.files {
        put(
            to,
            &fs::read(from).with_context(|| from.display().to_string())?,
        )?;
    }
    for t in &p.texts {
        put(&t.to, t.text.as_bytes())?;
    }
    for (file, lines) in &p.verdicts {
        let mut text = fs::read_to_string(file).unwrap_or_default();
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        for l in lines {
            text.push_str(l);
            text.push('\n');
        }
        put(file, text.as_bytes())?;
    }
    if let Some(s) = &p.settings {
        theme::write(&p.to.src, s).map_err(anyhow::Error::msg)?;
    }
    actor::write(&p.to.src, &p.record).map_err(anyhow::Error::msg)?;
    for b in &p.behaviours {
        gp_theme_records::behaviour::write(&p.to.src, b).map_err(anyhow::Error::msg)?;
    }
    let art = theme_build::load(&p.to.src)?
        .built(Stream::Art)?
        .ok_or_else(|| anyhow!("the theme's build plan makes no art.txt"))?;
    put(&p.to.dir.join("art.txt"), art.as_bytes())
}

pub fn run(a: &CopyArgs, paths: &Paths) -> Result<Outcome> {
    let p = plan(a, paths)?;
    if !a.replace && !p.there.is_empty() {
        let more = p.there.len().saturating_sub(3);
        bail!(
            "{}/{} has {}{} already: --replace writes over, or --as NAME brings him in under another name",
            a.to_game,
            a.to_theme,
            p.there[..p.there.len().min(3)].join(", "),
            if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            }
        );
    }
    if p.art.is_none() {
        bail!("the theme's build plan makes no art.txt");
    }
    let (foot, tall) = p.now.game();
    let (foot_was, tall_was) = p.was.game();
    let fitted = p.pictures.iter().filter(|x| x.placing.is_some()).count();
    let actor_file = actor::path(&p.to.src, &p.name);
    let mut text = format!(
        "{} of {}/{} {} {}/{} as {}, drawn for the body {}. No call is made.\n",
        a.actor,
        a.from_game,
        a.from_theme,
        if a.write {
            "is copied to"
        } else {
            "would be copied to"
        },
        a.to_game,
        a.to_theme,
        p.name,
        p.body
    );
    let _ = writeln!(
        text,
        "fit: his still's feet at {:.1},{:.1} from the body's top left and {:.1} game pixels tall, at {} pixels to a game pixel (he was at {:.1},{:.1}, {:.1} tall, at {}); every picture of his by that one foot and height, as a cut fits a clip",
        foot[0], foot[1], tall, p.now.pixels, foot_was[0], foot_was[1], tall_was, p.was.pixels
    );
    let _ = writeln!(text, "his record: {}", actor_file.display());
    for s in p.record.poses.iter().filter(|s| !s.art.is_empty()) {
        let _ = writeln!(
            text,
            "  pose {}: {}, {} by {} game pixels at {},{}{}",
            s.name,
            s.art,
            s.size[0],
            s.size[1],
            s.at[0],
            s.at[1],
            match s.timed.len() {
                0 => String::new(),
                n => format!(", and {n} timed pictures"),
            }
        );
    }
    let set = p
        .texts
        .iter()
        .find(|t| t.to.starts_with(p.to.src.join("moves")));
    let _ = writeln!(
        text,
        "his set of moves: {}",
        set.map_or("he has none".to_owned(), |t| t.to.display().to_string())
    );
    let _ = writeln!(
        text,
        "pictures: {} in {}, {fitted} drawn again in {} and {} copied as they are",
        p.pictures.len(),
        p.to.dir.join("art").display(),
        p.format,
        p.pictures.len() - fitted
    );
    let _ = writeln!(text, "clips: {}", p.clips.len());
    for c in &p.clips {
        let _ = writeln!(
            text,
            "  {}{}: {} pictures, {} by {} game pixels at {},{}{}",
            c.to,
            if c.to == c.name {
                String::new()
            } else {
                format!(" (was {})", c.name)
            },
            c.pictures,
            c.size[0],
            c.size[1],
            c.at[0],
            c.at[1],
            c.note
                .as_ref()
                .map(|n| format!("; {n}"))
                .unwrap_or_default()
        );
    }
    let lines: usize = p.verdicts.iter().map(|v| v.1.len()).sum();
    let _ = writeln!(
        text,
        "the pictures' records: {} of them ({} approved) in {} text files, {} candidates' pictures, and {lines} verdicts' lines",
        p.cells,
        p.approved,
        p.texts.len() - usize::from(set.is_some()),
        p.files.len()
    );
    if let Some(s) = &p.settings {
        let _ = writeln!(
            text,
            "the build plan {} takes `poses {}`, and art.txt is built again",
            theme::path(&p.to.src).display(),
            p.name
        );
        let _ = s;
    } else {
        let _ = writeln!(text, "art.txt is built again from the records");
    }
    for t in &p.there {
        let _ = writeln!(text, "written over (--replace): {t}");
    }
    let _ = writeln!(
        text,
        "left where they are: the videos his clips were cut from and the run's ledger, which says what the first theme paid"
    );
    for n in &p.notes {
        let _ = writeln!(text, "note: {n}");
    }
    if a.write {
        write(&p)?;
        let _ = writeln!(
            text,
            "written. gp theme actor check {} {} and gp theme look check say how he sits there",
            a.to_game, a.to_theme
        );
    } else {
        let _ = writeln!(text, "nothing is written: --write does it");
    }
    Ok(Outcome::ok(
        json!({
            "dry_run": !a.write,
            "actor": p.name,
            "body": p.body,
            "record": actor_file,
            "fit": {
                "foot": foot, "height": tall, "pixels": p.now.pixels,
                "was": {"foot": foot_was, "height": tall_was, "pixels": p.was.pixels},
            },
            "poses": p.record.poses.iter().map(|s| json!({
                "name": s.name, "art": s.art, "size": s.size, "at": s.at,
            })).collect::<Vec<_>>(),
            "set": set.map(|t| t.to.clone()),
            "pictures": p.pictures.len(),
            "fitted": fitted,
            "clips": p.clips.iter().map(|c| json!({
                "name": c.to, "was": c.name, "pictures": c.pictures,
                "size": c.size, "at": c.at, "note": c.note,
            })).collect::<Vec<_>>(),
            "records": p.cells,
            "approved": p.approved,
            "texts": p.texts.iter().map(|t| t.to.clone()).collect::<Vec<_>>(),
            "candidate_pictures": p.files.len(),
            "verdict_lines": lines,
            "replaced": p.there,
            "notes": p.notes,
        }),
        text,
    ))
}
