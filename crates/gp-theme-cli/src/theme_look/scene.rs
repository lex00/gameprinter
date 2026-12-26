//! A theme's scenes (docs/formats/theme.md, "Scenes"; gp_present::scene):
//! what `gp theme look check` says of them, and `gp theme look scene`,
//! which paints a scene's frames without the page, for looking at. A scene
//! draws the theme's own pictures only, so neither reads a ROM.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use gp_present::art::{Art, ArtRules};
use gp_present::scene::{Layer, Scene, letter_name};
use gp_theme::pix::Rgba;
use serde_json::json;

use super::{Folder, Group, Level, Report, is_picture};
use crate::Outcome;

/// A scene's file in the theme folder, read: the scene, or why not.
fn read(theme: &Path, file: &str) -> Result<Scene, (Option<usize>, String)> {
    let text = fs::read_to_string(theme.join(file))
        .map_err(|_| (None, "isn't in the theme folder".to_owned()))?;
    Scene::read(&text).map_err(|e| {
        let line = e
            .strip_prefix("scene line ")
            .and_then(|s| s.split(':').next())
            .and_then(|n| n.parse().ok());
        (line, e)
    })
}

/// The art of the plain `pic` line that draws game picture `build`, the
/// last of its name, as the page takes it.
fn pic_of<'a>(rules: &'a ArtRules, build: &str) -> Option<&'a gp_present::art::Sized> {
    rules
        .pics
        .iter()
        .rev()
        .find(|p| p.build == build)
        .map(|p| &p.art)
}

/// The scenes' findings: a scene file that is missing or can't be read, a
/// picture it names that isn't in the folder, a figure's picture or a
/// roll's letter with no plain `pic` line, a line of the roll wider than
/// the roll, a start rule on a counter the model hasn't got (`counters`,
/// when the game is built), a `tune` line on a game whose page plays no
/// sound board or naming a number of the game's lifted rows it hasn't got
/// (`sound`, when the game is built), a scene nothing starts and a scene
/// that is over at once. `screen` is the game's screen in pixels, when it
/// is known. Gives the pictures the scenes use, for the list of unused
/// ones.
pub(super) fn checks(
    folder: &Folder,
    rules: &ArtRules,
    art_rel: &str,
    counters: Option<&[String]>,
    sound: Option<&super::SceneSound>,
    screen: Option<[i64; 2]>,
    r: &mut Report,
) -> Vec<String> {
    let mut used = Vec::new();
    let mut read_ok = 0usize;
    for rule in &rules.scenes {
        let rel = folder.theme_rel(&rule.file);
        let reached =
            rule.settings.is_some() || rules.scene_when.iter().any(|w| w.name == rule.name);
        if !reached {
            r.add(
                Group::Files,
                Level::Problem,
                Some(art_rel),
                Some(rule.line),
                format!(
                    "names the scene `{0}`, which nothing starts: no `#+ scene_when {0} ...` line and no row on the settings screen. Add `settings TITLE` to its line, or a `#+ scene_when {0}` line after it",
                    rule.name
                ),
            );
        }
        let scene = match read(&folder.theme, &rule.file) {
            Ok(s) => s,
            Err((None, why)) => {
                r.add(
                    Group::Files,
                    Level::Problem,
                    Some(art_rel),
                    Some(rule.line),
                    format!("names the scene file {}, which {why}, so the page plays no scene `{}`. Add {rel} or fix the name", rule.file, rule.name),
                );
                continue;
            }
            Err((line, why)) => {
                r.add(
                    Group::Files,
                    Level::Problem,
                    Some(&rel),
                    line,
                    format!("the page can't read this scene ({why}), and plays no scene `{}`. docs/formats/theme.md, \"Scenes\", lists each line", rule.name),
                );
                continue;
            }
        };
        read_ok += 1;
        for (f, line) in scene.files() {
            used.push(f.to_owned());
            let p = folder.theme.join(f);
            if !p.is_file() {
                r.add(
                    Group::Files,
                    Level::Problem,
                    Some(&rel),
                    Some(line),
                    format!("names the picture {f}, which isn't in the theme folder, so the scene is drawn without it. Add {} or fix the name", folder.theme_rel(f)),
                );
            } else if !is_picture(f) {
                r.add(
                    Group::Files,
                    Level::Problem,
                    Some(&rel),
                    Some(line),
                    format!("names {f}, which isn't a picture a browser loads. Save it as PNG"),
                );
            } else if gp_theme::pix::names_picture(&f.to_ascii_lowercase())
                && let Err(e) = Rgba::load(&p)
            {
                r.add(
                    Group::Files,
                    Level::Problem,
                    Some(&folder.theme_rel(f)),
                    None,
                    format!(
                        "can't be read as a PNG ({}). Save it again as PNG",
                        e.rsplit(": ").next().unwrap_or(&e)
                    ),
                );
            }
        }
        // A figure's pictures: each the theme's own picture of a game
        // picture, by its plain `pic` line.
        for l in &scene.layers {
            if let Layer::Figure { steps, line, .. } = l {
                let missing: Vec<&str> = steps
                    .iter()
                    .map(|(p, _)| p.as_str())
                    .filter(|p| *p != gp_present::scene::NOTHING && pic_of(rules, p).is_none())
                    .collect();
                if !missing.is_empty() {
                    r.add(
                        Group::Files,
                        Level::Problem,
                        Some(&rel),
                        Some(*line),
                        format!(
                            "a figure names {}, which no plain `pic` line of {art_rel} draws, so the scene draws nothing for {}. A figure's pictures are the game pictures the theme draws (`pic NAME ...`), by NAME; a picture file of the theme's own goes in a `cycle` line",
                            missing.join(", "),
                            if missing.len() == 1 { "it" } else { "them" }
                        ),
                    );
                }
            }
        }
        // The roll's letters, by the line of text: each a letter picture
        // of the theme.
        let mut unknown: BTreeMap<usize, Vec<char>> = BTreeMap::new();
        for (line, c) in scene.letters() {
            if pic_of(rules, &letter_name(c)).is_none() {
                let v = unknown.entry(line).or_default();
                if !v.contains(&c) {
                    v.push(c);
                }
            }
        }
        let have: Vec<char> = {
            let mut v: Vec<char> = rules
                .pics
                .iter()
                .filter_map(|p| letter_of(&p.build))
                .collect();
            v.sort_unstable();
            v.dedup();
            v
        };
        for (line, letters) in &unknown {
            let said: Vec<String> = letters
                .iter()
                .map(|c| format!("`{c}` ({})", letter_name(*c)))
                .collect();
            r.add(
                Group::Files,
                Level::Problem,
                Some(&rel),
                Some(*line),
                format!(
                    "the roll's text has {} the theme has no picture of: {}, so a gap is drawn in {} place. {}",
                    if said.len() == 1 {
                        "a letter"
                    } else {
                        "letters"
                    },
                    said.join(", "),
                    if said.len() == 1 { "its" } else { "their" },
                    if have.is_empty() {
                        format!(
                            "The theme draws no letter: a roll's letters are the game's letter pictures the theme draws, each by a plain `pic` line of {art_rel} (`pic letter-A FILE ...`)"
                        )
                    } else {
                        format!(
                            "The theme's letters ({}): {}. Word the line with those, or draw the letter and give it a `pic` line",
                            have.len(),
                            have.iter().collect::<String>()
                        )
                    }
                ),
            );
        }
        if let Some(roll) = &scene.roll {
            // A letter's cell: the largest of the letters the text uses.
            let cell = scene
                .letters()
                .filter_map(|(_, c)| pic_of(rules, &letter_name(c)))
                .map(|a| a.size[0])
                .max()
                .unwrap_or(0);
            let own = cell;
            let room = roll.right - roll.left;
            for (line, text) in &roll.lines {
                // A `small` line's letters are at the roll's small size.
                let cell = own * roll.scale_of(*line);
                let n = text.chars().count() as i64;
                if n * cell > room {
                    r.add(
                        Group::Files,
                        Level::Problem,
                        Some(&rel),
                        Some(*line),
                        format!(
                            "this line of the roll is {n} letters of {cell} pixels, {} wide, and the roll is {room} wide (from {} to {}): at most {} letters fit. Split the line or make the roll's letters smaller",
                            n * cell,
                            roll.left,
                            roll.right,
                            if cell > 0 { room / cell } else { 0 }
                        ),
                    );
                }
            }
            // A `small` line with no smaller size is drawn as `text`.
            if let Some(n) = roll.small_lines.first()
                && roll.small == roll.scale
            {
                r.add(
                    Group::Files,
                    Level::Warning,
                    Some(&rel),
                    Some(*n),
                    format!("a `small` line, and the roll has no smaller size for it (`small=N` under its `scale={}`), so it is drawn as large as a `text` line", roll.scale),
                );
            }
            if let Some([w, _]) = screen
                && (roll.left < 0 || roll.right > w)
            {
                r.add(
                    Group::Files,
                    Level::Warning,
                    Some(&rel),
                    Some(roll.line),
                    format!("the roll is from {} to {}, past the screen's {w} pixels, so its longest lines are cut by the screen's edge", roll.left, roll.right),
                );
            }
        }
        if let (Some(tune), Some(sound)) = (&scene.tune, sound) {
            tune_checks(tune, sound, &rel, &rule.name, r);
        }
        if scene.before == 0 && scene.roll.as_ref().is_none_or(|x| x.lines.is_empty()) {
            r.add(
                Group::Files,
                Level::Problem,
                Some(&rel),
                None,
                "the scene has no `before` frames and no text in a roll, so it is over as it starts and nothing is shown. Give it `before FRAMES`, or a `roll` line and `text` lines",
            );
        }
    }
    if let Some(counters) = counters {
        for w in &rules.scene_when {
            let unknown: Vec<&str> = w
                .after
                .iter()
                .chain(&w.then)
                .map(|(c, _, _)| c.as_str())
                .filter(|c| !counters.iter().any(|n| n == c))
                .collect();
            if !unknown.is_empty() {
                r.add(
                    Group::Kit,
                    Level::Problem,
                    Some(art_rel),
                    Some(w.line),
                    format!(
                        "a `#+ scene_when` line tests {}, which the game's model hasn't got, so the rule never fires and the scene `{}` never starts by itself. The model's counters: {}",
                        unknown.iter().map(|c| format!("`{c}`")).collect::<Vec<_>>().join(", "),
                        w.name,
                        if counters.is_empty() { "none".to_owned() } else { counters.join(", ") }
                    ),
                );
            }
        }
    }
    if read_ok > 0 {
        r.add(
            Group::Files,
            Level::Note,
            None,
            None,
            format!(
                "{read_ok} scene{} read; `gp theme look scene THEME NAME --game GAME` paints {} frames for looking at, and this check can't see how {} on the page",
                if read_ok == 1 { "" } else { "s" },
                if read_ok == 1 { "its" } else { "their" },
                if read_ok == 1 { "it plays" } else { "they play" }
            ),
        );
    }
    if !rules.scene_when.is_empty() {
        let n = rules.scene_when.len();
        r.add(
            Group::Files,
            Level::Note,
            Some(art_rel),
            None,
            format!(
                "this check can't tell whether {} fires: `gp theme look starts THEME --game GAME` plays the game's model through its attract and its corpus clips and says, for each, the frame it first fired or that it never did",
                if n == 1 {
                    "the `#+ scene_when` rule".to_owned()
                } else {
                    format!("each of the {n} `#+ scene_when` rules")
                }
            ),
        );
    }
    used
}

/// A scene's `tune` line against the game: a game whose page plays its
/// sound on no arcade board hears nothing of it, and a number of a
/// `byte-rows` asset the game hasn't got, or past its end, is a tune the
/// game hasn't got (the page plays the scene silent).
fn tune_checks(
    tune: &gp_present::scene::Tune,
    sound: &super::SceneSound,
    rel: &str,
    name: &str,
    r: &mut Report,
) {
    if !sound.board {
        r.add(
            Group::Files,
            Level::Problem,
            Some(rel),
            Some(tune.line),
            format!(
                "a `tune` line, and the game's page plays no sound board: a scene's tune is bytes written to an arcade board's sound latches, so the scene `{name}` plays silent. Take the line out"
            ),
        );
        return;
    }
    let have = || {
        if sound.rows.is_empty() {
            "none".to_owned()
        } else {
            sound
                .rows
                .iter()
                .map(|(n, c)| format!("{n} ({c})"))
                .collect::<Vec<_>>()
                .join(", ")
        }
    };
    for (rows, index) in tune.rows() {
        match sound.rows.get(rows) {
            None => r.add(
                Group::Kit,
                Level::Problem,
                Some(rel),
                Some(tune.line),
                format!(
                    "the `tune` line reads `{rows}`, a `byte-rows` asset the game hasn't got, so the scene `{name}` plays silent. The game's `byte-rows` assets, with how many numbers each holds: {}",
                    have()
                ),
            ),
            Some(&count) if index >= count => r.add(
                Group::Kit,
                Level::Problem,
                Some(rel),
                Some(tune.line),
                format!(
                    "the `tune` line reads number {index} of `{rows}`, which holds {count} (0 to {}), so the scene `{name}` plays silent",
                    count.saturating_sub(1)
                ),
            ),
            Some(_) => {}
        }
    }
}

/// The character a letter picture's name draws (`letter-C`, `letter-xHHH`).
fn letter_of(name: &str) -> Option<char> {
    let rest = name.strip_prefix("letter-")?;
    let mut chars = rest.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphanumeric() => Some(c),
        (Some('x'), Some(_)) => u32::from_str_radix(&rest[1..], 16)
            .ok()
            .and_then(char::from_u32)
            .filter(|c| !c.is_control() && *c != ' ' && letter_name(*c) == name),
        _ => None,
    }
}

#[derive(clap::Args, Debug)]
pub struct SceneArgs {
    /// The theme folder (holding theme/art.txt), or a theme's name under
    /// the game's themes folder.
    pub theme: PathBuf,
    /// The scene's name, as its `#+ scene` line gives it.
    pub name: String,
    /// The game the theme is for: a name or a folder.
    #[arg(long, value_name = "GAME")]
    pub game: PathBuf,
    /// The folder the frames are written into (default:
    /// $GP_HOME/work/theme-scenes/GAME/THEME/NAME).
    #[arg(short, long, value_name = "DIR")]
    pub out: Option<PathBuf>,
    /// One frame only, by its number from 0.
    #[arg(long, value_name = "N", conflicts_with = "every")]
    pub frame: Option<u64>,
    /// Every Nth frame, from 0, and the last (default 30).
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u64).range(1..))]
    pub every: Option<u64>,
    /// The screen in game pixels, WIDTHxHEIGHT (default: the board's
    /// screen for a game its board draws).
    #[arg(long, value_name = "WxH", value_parser = super::parse_wxh)]
    pub size: Option<[u32; 2]>,
    /// Picture pixels to a game pixel, 1 to 8.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u8).range(1..=8))]
    pub scale: u8,
    /// Also write those frames as one animated PNG, in order.
    #[arg(long, value_name = "FILE")]
    pub video: Option<PathBuf>,
}

/// A look's rules resolved with no game built: every picture the rules
/// name stands for itself, which is all a scene reads of them (the `pic`
/// lines by name and the art files' numbers).
fn art_alone(rules: ArtRules) -> Result<Art, String> {
    let present = gp_present::Present {
        pictures: rules
            .game_names()
            .into_iter()
            .map(|n| gp_present::Picture {
                file: n.to_owned(),
                size: [0, 0],
            })
            .collect(),
        ..gp_present::Present::default()
    };
    Art::new(rules, &present)
}

/// Frame `n` of a scene painted, `scale` pixels to a game pixel.
fn paint(
    art: &Art,
    name: &str,
    n: u64,
    size: [u32; 2],
    scale: u32,
    pics: &mut gp_look::paint::Pictures,
) -> Option<Rgba> {
    let f = art.scene_frame(name, n, size)?;
    let mut img = Rgba::new(size[0] * scale, size[1] * scale);
    let [r, g, b] = f.clear;
    for y in 0..img.height {
        for x in 0..img.width {
            img.set(x, y, [r, g, b, 255]);
        }
    }
    gp_look::paint::draws(
        &mut img,
        [0, 0],
        i64::from(scale),
        &f.draws,
        art,
        None,
        pics,
    );
    Some(img)
}

pub(crate) fn run(a: &SceneArgs, paths: &gp_evidence::Paths) -> Result<Outcome> {
    let game_dir = crate::theme_kit::template_dir(&a.game)?;
    let game_dir = game_dir.canonicalize().unwrap_or(game_dir);
    let (model, _) = crate::theme::read_model(&game_dir)?;
    let theme_dir = crate::theme_coverage::theme_folder(&a.theme, &game_dir)?;
    let theme_name = theme_dir
        .parent()
        .filter(|_| theme_dir.file_name().is_some_and(|n| n == "theme"))
        .unwrap_or(&theme_dir)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "theme".into());
    let size = match a.size {
        Some(s) => s,
        None if gp_look::board::names_board(&model) => gp_look::board::SCREEN_SIZE,
        None => bail!(
            "{} isn't drawn by an arcade board's art, so give the screen's size in game pixels with --size WxH",
            model.model.title
        ),
    };
    let out_dir = match &a.out {
        Some(o) => o.clone(),
        None => paths
            .home
            .join("work")
            .join("theme-scenes")
            .join(&model.model.name)
            .join(&theme_name)
            .join(&a.name),
    };
    let rate = &model.model.frame_rate;
    render(
        &theme_dir,
        a,
        size,
        (rate.num.max(1), rate.den.max(1)),
        &out_dir,
    )
}

/// [`run`] with the game's part answered: the theme's folder (holding
/// art.txt), the screen in game pixels, the game's frames a second as a
/// fraction, and the folder the frames go into.
pub(super) fn render(
    theme_dir: &Path,
    a: &SceneArgs,
    size: [u32; 2],
    rate: (u64, u64),
    out_dir: &Path,
) -> Result<Outcome> {
    let art_file = theme_dir.join("art.txt");
    let text =
        fs::read_to_string(&art_file).with_context(|| format!("reading {}", art_file.display()))?;
    let rules = ArtRules::read(&text).map_err(|e| anyhow!("{}: {e}", art_file.display()))?;
    let Some(rule) = rules.scenes.iter().find(|s| s.name == a.name).cloned() else {
        let named: Vec<&str> = rules.scenes.iter().map(|s| s.name.as_str()).collect();
        bail!(
            "{} names no scene `{}`; {}",
            art_file.display(),
            a.name,
            if named.is_empty() {
                "it has no `#+ scene NAME FILE` line".to_owned()
            } else {
                format!("its scenes: {}", named.join(", "))
            }
        );
    };
    let scene_file = theme_dir.join(&rule.file);
    let scene_text = fs::read_to_string(&scene_file)
        .with_context(|| format!("reading {}", scene_file.display()))?;
    let mut art = art_alone(rules).map_err(|e| anyhow!("{}: {e}", art_file.display()))?;
    art.add_scene(&rule.name, &scene_text)
        .map_err(|e| anyhow!("{}: {e}", scene_file.display()))?;
    let px = [i64::from(size[0]), i64::from(size[1])];
    let length = art.scene(&rule.name).map_or(0, |s| s.length(px));
    if length == 0 {
        bail!(
            "{}: the scene is over as it starts (no `before` frames and no text in a roll), so there is no frame to paint",
            scene_file.display()
        );
    }
    let every = a.every.unwrap_or(30);
    let frames: Vec<u64> = match a.frame {
        Some(n) if n >= length => bail!(
            "the scene `{}` has {length} frames, 0 to {}; there is no frame {n}",
            rule.name,
            length - 1
        ),
        Some(n) => vec![n],
        None => {
            let mut v: Vec<u64> = (0..length).step_by(every as usize).collect();
            if v.last() != Some(&(length - 1)) {
                v.push(length - 1);
            }
            v
        }
    };
    fs::create_dir_all(out_dir).with_context(|| format!("creating {}", out_dir.display()))?;
    let scale = u32::from(a.scale);
    let mut pics = gp_look::paint::Pictures::new(theme_dir);
    let (w, h) = ((size[0] * scale) as usize, (size[1] * scale) as usize);
    let mut video = match &a.video {
        Some(v) => {
            if let Some(dir) = v.parent().filter(|d| !d.as_os_str().is_empty()) {
                fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
            }
            let file = fs::File::create(v).with_context(|| format!("creating {}", v.display()))?;
            // Each kept frame shown for as long as the frames it stands
            // for, at the game's own frame rate, in hundredths of a second.
            let hundredths =
                (100 * rate.1 * every.min(length) / rate.0).clamp(1, u64::from(u16::MAX));
            Some(crate::theme_apng::Apng::new(
                std::io::BufWriter::new(file),
                w,
                h,
                frames.len() as u32,
                (hundredths as u16, 100),
            )?)
        }
        None => None,
    };
    let mut written = Vec::new();
    for n in &frames {
        let Some(img) = paint(&art, &rule.name, *n, size, scale, &mut pics) else {
            continue;
        };
        let name = format!("{}-{n:06}.png", rule.name);
        fs::write(out_dir.join(&name), img.png())
            .with_context(|| format!("writing {}", out_dir.join(&name).display()))?;
        if let Some(v) = &mut video {
            let rgb: Vec<u8> = (0..img.height)
                .flat_map(|y| (0..img.width).map(move |x| (x, y)))
                .flat_map(|(x, y)| {
                    let c = img.get(x, y);
                    [c[0], c[1], c[2]]
                })
                .collect();
            v.frame(&rgb)?;
        }
        written.push(name);
    }
    if let Some(v) = video {
        v.finish()?;
    }
    let missing = art
        .files
        .iter()
        .filter(|f| !theme_dir.join(f).is_file())
        .count();
    let text = format!(
        "Wrote {} frame{} of the scene `{}` ({length} frames, {} by {} game pixels, {scale} picture pixel{} each) to {}{}.\n{}\n",
        written.len(),
        if written.len() == 1 { "" } else { "s" },
        rule.name,
        size[0],
        size[1],
        if scale == 1 { "" } else { "s" },
        out_dir.display(),
        a.video.as_ref().map_or_else(String::new, |v| format!(
            ", and those frames as {}",
            v.display()
        )),
        if missing == 0 {
            "The pictures are sampled to the nearest pixel, where the page smooths them.".to_owned()
        } else {
            format!(
                "{missing} of the theme's pictures aren't in its folder and are drawn as nothing: gp theme look check names them."
            )
        }
    );
    Ok(Outcome {
        json: json!({
            "theme": theme_dir.display().to_string(),
            "scene": rule.name,
            "frames": length,
            "size": size,
            "scale": scale,
            "out": out_dir.display().to_string(),
            "written": written,
            "video": a.video.as_ref().map(|v| v.display().to_string()),
        }),
        text,
        exit: 0,
    })
}
