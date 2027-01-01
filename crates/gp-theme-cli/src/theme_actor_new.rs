//! `gp theme actor new` (GitHub issue 409): a new character of a theme
//! started from words, with one paid call.
//!
//! A character of a game made here has no original sprite, so `gp theme
//! pose make`, which sends an original and its outline, has nothing to
//! send. This command makes his first still from his description alone
//! and keeps what made it, so it can be made again:
//!
//! 1. It finds the game (a copy by its name too) and plans, writing
//!    nothing: the theme and its source folder where there is none, the
//!    game's data layer where there is none (`gp theme data`'s), the
//!    version 2 actor with the pose's box and where it stands on its
//!    body, the theme's prompt layers (gp's own words where the theme
//!    keeps none, by its kind of picture: `--picture sprite` or `photo`,
//!    kept as `picture` in `prompts/theme.toml`) and the character's, and
//!    the ground. The model is `--model`, else the theme's `still_model`,
//!    else gp's default; a first character's `--model` is kept as the
//!    theme's. The owner's words on the cell's last round, where they
//!    sent it back, are printed for whoever writes the next.
//! 2. It composes the prompt as a clip's is ([`layers::compose_clip`]):
//!    the theme's `global` and lighting, the character's description,
//!    the standing pose, then the still's own sentences. No reference is
//!    sent, unless `--like FILE` gives pictures of who he is made like:
//!    those are sent, and a sentence says what is taken from them (his
//!    face, colours and markings, nothing else). A dry run stops here.
//! 3. One call through an item's paid path
//!    ([`crate::theme_generate::item_run`]): the same checks, ledger,
//!    cap and yes.
//! 4. The result is kept as a candidate of the cell `ACTOR-POSE` with its
//!    recipe and proposed, so the pending page shows it. Then its ground
//!    is cut, the figure is fitted into the pose's box times the theme's
//!    scale, and the layers, the records, the picture and art.txt are
//!    written. Nothing is approved and nothing committed.
//!
//! `--redo` alone sends the kept recipe of the pose's picked candidate
//! (else its newest) again unchanged.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail};
use clap::Args;
use gp_evidence::Paths;
use gp_mcp::element::{FitBy, Stand};
use gp_mcp::{layers, pose};
use gp_theme::pix::Rgba;
use gp_theme_records::actor::{self, Actor, Shown};
use gp_theme_records::build::{Chunk, Stream};
use gp_theme_records::{data, theme};
use serde_json::json;

use crate::Outcome;
use crate::theme_build::{self, Loaded};
use crate::theme_generate::{Call, ItemRun, dollars, item_run, seed_for, seeded};
use crate::theme_runway as rw;

/// The theme's shared words where it keeps none: what every picture of
/// the theme is. `--global` says the theme's own.
pub const GLOBAL: &str = "A character of a 2D game, drawn as crisp pixel art: a dark outline round the whole figure, flat readable colours and a little shading.";

/// The pose of a character's first still.
const STANDS: &str = "The whole figure from head to feet, standing upright and facing the viewer, arms at the sides.";

/// The still's own sentences, sent last.
const FIXED: &str = "One figure alone, whole inside the picture, with a clear margin of background on every side. The background is one flat, even {ground} with no floor, shadow, gradient, text or border.";

/// The same for a theme whose stills are photographs (`picture =
/// "photo"`): the first run for a photo-real animal showed the sprite
/// sentences speak of arms and of a flat colour the model does not draw.
const PHOTO_GLOBAL: &str = "A photograph of a real animal or figure in a studio: sharp focus, natural colours and texture.";

const PHOTO_LIGHTING: &str = "Soft, even studio light from the front, the same in every picture and on every frame of a video. No light, reflection, tint, glow or rim of the {ground} background falls on the figure.";

const PHOTO_STANDS: &str = "The whole figure from the top of its head to its feet inside the picture with a margin, standing upright and facing the camera, limbs relaxed at its sides.";

/// A still that is lifted by its shape stands in a grey studio: no ground
/// is keyed, so none is named.
const LIFT_FIXED: &str = "One figure alone. It stands in a plain photo studio: one seamless mid-grey backdrop and a plain grey floor of the same grey, lit evenly. Nothing in the picture carries text, letters, numbers, a logo or a brand mark.";
const PHOTO_FIXED: &str = "One figure alone. It stands on a plain seamless studio backdrop of {ground}, lit evenly: the floor is the same colour as the wall, with no visible horizon line and no cast shadow. Nothing in the picture carries text, letters, numbers, a logo or a brand mark.";

/// gp's words for a theme's kind of picture: its `global` and lighting
/// where the theme keeps none, the pose of a first still and the still's
/// own sentences.
fn sentences(picture: &str) -> [&'static str; 4] {
    if picture == "photo" {
        [PHOTO_GLOBAL, PHOTO_LIGHTING, PHOTO_STANDS, PHOTO_FIXED]
    } else {
        [GLOBAL, layers::LIGHTING, STANDS, FIXED]
    }
}

/// How many pixels of a new theme's pictures a game pixel is, as `gp
/// theme look new` has it.
const SCALE: u32 = 6;

/// The longer side, in pixels, below which a photograph is a thumbnail.
pub(crate) const THUMBNAIL: i64 = 256;

/// The model a round's line names when the picture was made elsewhere
/// (`--from`).
const OUTSIDE: &str = "outside";

const MODELS: [&str; 6] = [
    "gen4_image",
    "gen4_image_turbo",
    "gpt_image_2",
    "seedream5.5",
    "nano_banana_2.1",
    "gemini_image3.1_flash",
];

#[derive(Args, Debug, Clone)]
pub struct NewArgs {
    /// The game, by its folder's name in the games checkout, or a copy by
    /// its name.
    pub game: String,
    /// The theme: GAME/themes/THEME and its source GAME/themes/THEME-src.
    /// Made when it is not there.
    pub theme: String,
    /// The character's name: his record in THEME-src/actors and his words
    /// in the theme's prompt layers.
    #[arg(long)]
    pub actor: String,
    /// What he is, features and colours, in a sentence or two. Kept as
    /// his description. Left out for a character the theme keeps.
    #[arg(long, value_name = "WORDS")]
    pub describe: Option<String>,
    /// What stays his in every later picture ("round glasses, a red
    /// scarf"). Kept as his look features.
    #[arg(long, value_name = "WORDS")]
    pub look_features: Option<String>,
    /// A picture of who he is made like, once or more: his face, colours
    /// and markings are taken from it and nothing else. Sent with the
    /// call and kept in the run, so --redo sends it again.
    #[arg(long, value_name = "FILE", conflicts_with = "from")]
    pub like: Vec<PathBuf>,
    /// The body of the game's data layer he is drawn for (default: the
    /// body of his name, else the layer's only body).
    #[arg(long, value_name = "NAME")]
    pub body: Option<String>,
    /// The pose of that body the still is (default: its first).
    #[arg(long, value_name = "NAME")]
    pub pose: Option<String>,
    /// The pose's box in game pixels (default: the size of the game's own
    /// picture of the pose). He stands on the bottom edge of the game's
    /// picture, centred on it.
    #[arg(long, value_name = "W,H")]
    pub size: Option<String>,
    /// The flat colour behind him: magenta, green, blue, cyan or yellow
    /// (default: the one he keeps, else the theme's, else magenta). Kept
    /// for him.
    #[arg(long, value_name = "NAME")]
    pub ground: Option<String>,
    /// The model (default: the theme's `still_model`, else gen4_image).
    /// Kept as the theme's for its first character.
    #[arg(long, value_parser = MODELS)]
    pub model: Option<String>,
    /// The kind of picture the theme's stills are, for a theme with no
    /// prompt layers yet: sprite (the default) or photo. It chooses gp's
    /// fixed sentences and is kept in the theme's prompts/theme.toml.
    #[arg(long, value_parser = layers::PICTURES)]
    pub picture: Option<String>,
    /// The picture's width to height (default: the box's, as near as the
    /// model has).
    #[arg(long, value_name = "W:H")]
    pub ratio: Option<String>,
    /// gpt_image_2's quality.
    #[arg(long, default_value = "high", value_parser = ["low", "medium", "high"])]
    pub quality: String,
    /// The theme's shared words, what every picture of it is, for a theme
    /// that keeps none (default: gp's own).
    #[arg(long, value_name = "WORDS")]
    pub global: Option<String>,
    /// For a theme made here: its pictures' pixels a game pixel.
    #[arg(long, value_name = "N", default_value_t = SCALE)]
    pub scale: u32,
    /// A picture made elsewhere, taken as the round in place of a paid
    /// call: a PNG or WebP, or a file ffmpeg reads, of the figure on the
    /// pose's flat ground. It costs nothing. Its words are --describe's,
    /// and --made-by says what made it.
    #[arg(long, value_name = "FILE", requires = "made_by")]
    pub from: Option<PathBuf>,
    /// With --from: what made the picture, the tool or model and its
    /// prompt. Kept as the round's recipe, to make it again later.
    #[arg(long, value_name = "WORDS", requires = "from")]
    pub made_by: Option<String>,
    /// Lift the figure from its ground by its shape, as a clip's frames
    /// are (`gp theme pose clip --lift`): `auto` (a Mac's own subject
    /// lifting), `vision`, `birefnet` or `none`. The still is then made
    /// in a plain grey studio and no colour is keyed, so no coloured
    /// light falls on him. Kept in the round's recipe.
    #[arg(long, value_name = "BY")]
    pub lift: Option<String>,
    /// Cut the pose's latest round again, from the picture as the model
    /// returned it, for nothing: with --lift, a still made before is
    /// lifted with no new call.
    #[arg(long, conflicts_with_all = ["describe", "redo", "from"])]
    pub recut: bool,
    /// Alone: send the pose's kept recipe again unchanged. With
    /// --describe: make an approved pose again from new words. The
    /// owner's word only.
    #[arg(long)]
    pub redo: bool,
    /// Print what would be written, the prompt and the cost; make no call
    /// and write nothing.
    #[arg(long)]
    pub dry_run: bool,
    /// The person's yes to the cost.
    #[arg(long)]
    pub yes: bool,
    /// The games checkout (default: $GP_GAMES_DIR, else one found at,
    /// above or beside the working folder, else the person's copies).
    #[arg(long, value_name = "DIR")]
    pub games: Option<PathBuf>,
    /// The service's address.
    #[arg(long, default_value = rw::API, hide = true)]
    pub api: String,
    #[arg(long, default_value_t = 2000, hide = true)]
    pub poll_ms: u64,
}

/// A layer to save: its key, its words and who said them.
type Save = (String, String, &'static str);

/// What the call sends, and what a candidate keeps of it.
struct Send {
    prompt: String,
    model: String,
    ratio: String,
    quality: Option<String>,
    seed: Option<u64>,
    /// The pictures he is made like (`--like`), sent as `@like1`, ….
    likes: Vec<PathBuf>,
    ground: &'static str,
    layers: Vec<layers::LayerVersion>,
    own: Option<layers::PoseLayers>,
    /// Where the model came from: `--model`, `the theme's`, `gp's
    /// default` or `the kept recipe`.
    model_from: &'static str,
    /// The theme's kind of picture and its still model to keep, each when
    /// it changes.
    keep: (Option<String>, Option<String>),
}

/// All the command writes, found before anything is paid or written.
struct Plan {
    /// `--lift`, kept in the round's recipe.
    lift: Option<String>,
    game_dir: PathBuf,
    root: PathBuf,
    src: PathBuf,
    run: PathBuf,
    cell: String,
    /// The theme's settings as they will be, when they change.
    settings: Option<theme::Settings>,
    /// The game's data layer to write, when it has none.
    data: Option<(PathBuf, String)>,
    actor: Actor,
    pose: String,
    size: [i64; 2],
    at: [i64; 2],
    scale: u32,
    /// The picture's file below the theme's `theme/` folder.
    file: String,
    /// The layers to save, each with its words and who said them.
    saves: Vec<Save>,
    /// The ground to keep for the character.
    keep_ground: bool,
    send: Send,
    /// What the dry run says is made.
    makes: Vec<String>,
    notes: Vec<String>,
}

fn title_of(theme: &str) -> String {
    let mut c = theme.chars();
    match c.next() {
        Some(f) => f
            .to_uppercase()
            .chain(c)
            .collect::<String>()
            .replace('-', " "),
        None => String::new(),
    }
}

/// The ratio of `model` for `--ratio`, else nearest the box.
fn ratio_of(model: &str, said: Option<&str>, size: [i64; 2]) -> Result<String> {
    let Some(want) = said else {
        return Ok(rw::nearest_ratio(
            model,
            size[0].max(1) as u32,
            size[1].max(1) as u32,
        ));
    };
    if rw::ratios(model).contains(&want) {
        return Ok(want.to_owned());
    }
    let wh: Vec<u32> = want
        .split(':')
        .filter_map(|n| n.trim().parse().ok())
        .collect();
    match wh[..] {
        [w, h] if w > 0 && h > 0 => Ok(rw::nearest_ratio(model, w, h)),
        _ => bail!("--ratio {want}: give the picture's width to height, W:H"),
    }
}

/// The recipe `--redo` sends again: the pose's picked candidate's, else
/// its newest's.
fn kept_recipe(run: &Path, cell: &str) -> Result<Send> {
    let cands = pose::candidates(run, cell);
    let picked = pose::read(run, cell).map(|r| r.picked).unwrap_or_default();
    let c = cands
        .iter()
        .find(|c| c.sha256 == picked)
        .or_else(|| cands.iter().rev().find(|c| c.is_made()))
        .filter(|c| c.origin == ORIGIN && !c.prompt.is_empty())
        .ok_or_else(|| {
            anyhow!("{cell} keeps no recipe of a call of this command: make it with --describe")
        })?;
    let ground = c.settings.get("ground").map_or("", String::as_str);
    let ground = layers::GROUNDS
        .iter()
        .find(|g| g.0 == ground)
        .map(|g| g.0)
        .ok_or_else(|| anyhow!("{cell}: its kept recipe names no ground"))?;
    Ok(Send {
        prompt: c.prompt.clone(),
        model: c.model.clone(),
        ratio: c
            .settings
            .get("ratio")
            .cloned()
            .ok_or_else(|| anyhow!("{cell}: its kept recipe names no ratio"))?,
        quality: c.settings.get("quality").cloned(),
        seed: c.settings.get("seed").and_then(|s| s.parse().ok()),
        likes: c
            .settings
            .get(LIKES)
            .map(|l| l.lines().map(|f| run.join(f)).collect())
            .unwrap_or_default(),
        ground,
        layers: c.layers.clone(),
        own: c.own.clone(),
        model_from: "the kept recipe",
        keep: (None, None),
    })
}

/// What a candidate's line says made it.
const ORIGIN: &str = "actor";

/// The setting of a candidate's line that keeps its `--like` pictures:
/// their files in the run, a line each.
const LIKES: &str = "likes";

/// The tag of the `k`th picture he is made like.
fn like_tag(k: usize) -> String {
    format!("like{}", k + 1)
}

/// The sentence that says what is taken from the pictures he is made
/// like, by their tags.
fn like_words(n: usize) -> String {
    let tags: Vec<String> = (0..n).map(|k| format!("@{}", like_tag(k))).collect();
    format!(
        "The character is the one in {}: its face, its colours and its markings are taken from there, and nothing else is: not the pose, the setting, the light or the kind of picture.",
        tags.join(" and ")
    )
}

fn plan(a: &NewArgs, paths: &Paths) -> Result<Plan> {
    if !actor::name_ok(&a.actor) {
        bail!(
            "{:?} can't name an actor: lower-case letters, digits, `-` and `_`",
            a.actor
        );
    }
    if a.theme.is_empty() || pose::safe(&a.theme) != a.theme {
        bail!("{:?} can't name a theme", a.theme);
    }
    let games = gp_cli_kit::games::games_of(a.games.as_deref(), &a.game).ok_or_else(|| {
        anyhow!(
            "no games checkout found: give it with --games ({})",
            gp_cli_kit::games::games_looked(a.games.as_deref())
        )
    })?;
    let game_dir = games.join(&a.game);
    if !game_dir.is_dir() {
        bail!("{} is not there", game_dir.display());
    }
    let root = game_dir.join("themes").join(&a.theme);
    let dir = root.join("theme");
    let src = game_dir.join("themes").join(format!("{}-src", a.theme));
    let run = pose::run_dir(&paths.home, &a.game, &a.theme);
    let (mut makes, mut notes) = (Vec::new(), Vec::new());
    if !dir.is_dir() {
        makes.push(format!(
            "the theme {} (package.toml, theme/look.txt), its pictures at {} pixels a game pixel",
            root.display(),
            a.scale.max(1)
        ));
    }
    if !src.is_dir() {
        makes.push(format!("its source folder {}", src.display()));
    }
    let mut loaded = if src.is_dir() {
        theme_build::load(&src)?
    } else {
        Loaded {
            settings: theme::Settings::default(),
            actors: Vec::new(),
            resolved: Vec::new(),
            rooms: Vec::new(),
            behaviours: Vec::new(),
            data: None,
            view: None,
            layers: Vec::new(),
        }
    };
    let have = fs::read_to_string(dir.join("art.txt")).unwrap_or_default();
    let built = loaded.settings.build.has(Stream::Art);
    if !built && !have.trim().is_empty() {
        bail!(
            "{} is not built from records, so an actor's poses make no lines of it: gp theme build {} {} --take --write puts it on them{}",
            dir.join("art.txt").display(),
            a.game,
            a.theme,
            if src.is_dir() {
                String::new()
            } else {
                format!(" (make the folder {} first)", src.display())
            }
        );
    }
    if built && loaded.built(Stream::Art)?.is_some_and(|b| b != have) {
        bail!(
            "{} is not what the theme's records make, and building it would lose what differs: gp theme build {} {} --check says what",
            dir.join("art.txt").display(),
            a.game,
            a.theme
        );
    }
    let scale = if built {
        crate::theme_generate::theme_scale(Some(&root))
    } else {
        a.scale.max(1)
    };

    // The game's data layer: the plan's, else the game's own by its name,
    // made as gp theme data makes it when the game has none.
    let mut settings = loaded.settings.clone();
    let set = match settings.build.data.as_str() {
        "" => a.game.clone(),
        s => s.to_owned(),
    };
    let pictures = crate::theme_data::pictures_of_game(&game_dir);
    let file = data::path(&game_dir, &set);
    let (layer, new_data) = match (&loaded.data, file.is_file()) {
        (Some(d), _) => (d.clone(), None),
        (None, true) => {
            let mut d = data::read(&game_dir, &set).map_err(anyhow::Error::msg)?;
            crate::theme_data::fill_for_game(&mut d, &game_dir)?;
            (d, None)
        }
        (None, false) => {
            let (names, _) = pictures.as_ref().map_err(|e| {
                anyhow!(
                    "the game has no data layer {} and one can't be made from its model: {e:#}",
                    file.display()
                )
            })?;
            let text = crate::theme_data::new_text(&set, names);
            let mut d = data::from_text(&text).map_err(anyhow::Error::msg)?;
            crate::theme_data::fill(&mut d, names).map_err(anyhow::Error::msg)?;
            makes.push(format!(
                "the game's data layer {} (gp theme data's)",
                file.display()
            ));
            (d, Some((file.clone(), text)))
        }
    };

    // The body and its pose.
    let was = loaded.actors.iter().find(|x| x.name == a.actor).cloned();
    let names: Vec<&str> = layer.bodies.iter().map(|b| b.name.as_str()).collect();
    let body = match (&a.body, was.as_ref().and_then(|x| x.body.as_ref())) {
        (Some(b), Some(k)) if b != k => bail!(
            "actor {} is drawn for the body {k}, not {b}: give him another name",
            a.actor
        ),
        (Some(b), _) | (None, Some(b)) => b.clone(),
        (None, None) if names.contains(&a.actor.as_str()) => a.actor.clone(),
        (None, None) if names.len() == 1 => names[0].to_owned(),
        (None, None) => bail!(
            "say the body he is drawn for with --body: the data layer {set} has {}",
            names.join(", ")
        ),
    };
    let Some(b) = layer.bodies.iter().find(|x| x.name == body) else {
        bail!(
            "the data layer {set} has no body {body}: it has {}. A new body is an entity of the game's model first",
            names.join(", ")
        );
    };
    let pose_name = match &a.pose {
        Some(p) => p.clone(),
        None => b
            .poses
            .first()
            .map(|p| p.name.clone())
            .ok_or_else(|| anyhow!("the body {body} has no pose in the data layer {set}"))?,
    };
    let Some(bp) = b.poses.iter().find(|p| p.name == pose_name) else {
        bail!(
            "the body {body} has no pose {pose_name} in the data layer {set}: {}",
            b.poses
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    };

    // The box, and where it stands on the game's own picture of the pose.
    let own = pictures
        .as_ref()
        .ok()
        .and_then(|(_, sizes)| sizes.get(bp.builds.first()?))
        .map(|s| [i64::from(s[0]), i64::from(s[1])]);
    let said = match &a.size {
        Some(s) => {
            let n: Vec<i64> = s.split(',').filter_map(|n| n.trim().parse().ok()).collect();
            match n[..] {
                [w, h] if (1..=4096).contains(&w) && (1..=4096).contains(&h) => Some([w, h]),
                _ => bail!("--size {s}: the box's width and height in game pixels, W,H"),
            }
        }
        // A pose made again keeps its box unless one is said.
        None => was
            .iter()
            .flat_map(|w| &w.poses)
            .find(|p| a.redo && p.name == pose_name && p.size[0] > 0 && p.size[1] > 0)
            .map(|p| p.size),
    };
    let (size, at) = match (said, own) {
        (Some(s), Some(o)) => (s, [(o[0] - s[0]).div_euclid(2), o[1] - s[1]]),
        (None, Some(o)) => (o, [0, 0]),
        (Some(s), None) => {
            notes.push(format!(
                "the game's own picture of {body}'s {pose_name} could not be measured{}, so the box is at its top left",
                pictures.as_ref().err().map(|e| format!(" ({e:#})")).unwrap_or_default()
            ));
            (s, [0, 0])
        }
        (None, None) => bail!(
            "the game's own picture of {body}'s {pose_name} could not be measured{}: say the pose's box with --size W,H",
            pictures
                .as_ref()
                .err()
                .map(|e| format!(" ({e:#})"))
                .unwrap_or_default()
        ),
    };

    // The actor's record.
    let cell = format!("{}-{pose_name}", a.actor);
    if !pose::cell_ok(&cell) {
        bail!("{cell:?} can't name the pose's record");
    }
    // The picture's file, in the theme's format (a theme of photos keeps
    // WebP unless it says PNG); a pose made again keeps the file it has.
    let theirs = layers::theme_of(&run);
    let photo = a.picture.as_deref().unwrap_or(theirs.picture()) == "photo";
    let ext = match theirs.picture_format.trim() {
        "" if photo => "webp",
        _ => theirs.picture_format(),
    };
    let long = size[0].max(size[1]) * i64::from(scale);
    if photo && long < THUMBNAIL {
        bail!(
            "a photograph {} by {} pixels ({} by {} game pixels at {scale} each) is a thumbnail, and each clip made from it copies that: say the pose's box with --size W,H, {THUMBNAIL} pixels or more on its longer side",
            size[0] * i64::from(scale),
            size[1] * i64::from(scale),
            size[0],
            size[1]
        );
    }
    let stem = format!("art/actors/{}/{pose_name}", a.actor);
    let file = was
        .iter()
        .flat_map(|w| &w.poses)
        .find(|p| p.name == pose_name)
        .map(|p| p.art.clone())
        .filter(|f| {
            layers::PICTURE_FORMATS
                .iter()
                .any(|e| *f == format!("{stem}.{e}"))
        })
        .unwrap_or_else(|| format!("{stem}.{ext}"));
    let mut record = was.clone().unwrap_or_else(|| Actor {
        name: a.actor.clone(),
        body: Some(body.clone()),
        v2: true,
        ..Actor::default()
    });
    if record.body.is_none() {
        bail!(
            "actor {} is a version 1 record, with no body in a data layer: give the new character another name",
            a.actor
        );
    }
    if was.is_none() {
        makes.push(format!(
            "the actor {} (version 2, body {body})",
            actor::path(&src, &a.actor).display()
        ));
    }
    if !record.poses.iter().any(|p| p.name == pose_name) {
        record.poses.push(Shown {
            name: pose_name.clone(),
            ..Shown::default()
        });
    }
    // The pose's record is in the theme's source when the run is linked to
    // it: the pose names it then, so a clip starts from its approved
    // picture.
    let linked = match pose::linked_source(&run) {
        Some(s) => s == pose::source_run(&src),
        // The command links a run that has no poses of its own yet.
        None => !run.join("poses").is_dir(),
    };
    for p in record.poses.iter_mut().filter(|p| p.name == pose_name) {
        if !(p.art.is_empty() || p.art == file) {
            bail!(
                "{}'s pose {pose_name} has a picture of its own ({}): this command starts a character's first still",
                a.actor,
                p.art
            );
        }
        p.art.clone_from(&file);
        (p.size, p.at) = (size, at);
        p.picture = linked.then(|| cell.clone());
        p.placed = !linked;
    }

    // The build plan.
    let b = &mut settings.build;
    let entry = format!("poses {}", a.actor);
    if !built {
        b.art_order = format!("theme\n{entry}");
        b.made_from_order = format!("theme\n{entry}");
        b.art = vec![Chunk {
            lines: format!("gp-art 1\nscale {scale}\nlimit off"),
        }];
        b.made_from = vec![Chunk {
            lines: "gp-made-from 1".to_owned(),
        }];
    } else {
        for o in [&mut b.art_order, &mut b.made_from_order] {
            if !o.trim().is_empty() && !o.lines().any(|l| l.trim() == entry) {
                *o = format!("{}\n{entry}", o.trim_end());
            }
        }
    }
    if b.data.is_empty() {
        b.data.clone_from(&set);
    }
    let settings = (settings != loaded.settings).then_some(settings);
    if settings.is_some() {
        makes.push(format!(
            "the theme's build plan {} (`{entry}`, data layer {set})",
            theme::path(&src).display()
        ));
    }
    // The records make art.txt: found now, before anything is paid.
    if let Some(s) = &settings {
        loaded.settings = s.clone();
    }
    loaded.data = Some(layer);
    // The pose's picture record is not written yet: the build is told
    // what it will be, a record with no sheet.
    let mut joined = record.clone();
    for p in joined.poses.iter_mut().filter(|p| p.picture.is_some()) {
        p.from.get_or_insert(actor::PictureFrom::Whole);
    }
    for list in [&mut loaded.actors, &mut loaded.resolved] {
        list.retain(|x| x.name != a.actor);
        list.push(joined.clone());
        list.sort_by(|x, y| x.name.cmp(&y.name));
    }
    loaded.built(Stream::Art)?;

    // The prompt layers and the call.
    let cands = pose::candidates(&run, &cell);
    if a.redo && cands.is_empty() {
        bail!("{cell} has no picture to make again: leave --redo out");
    }
    let again = a.redo && a.describe.is_none();
    let (send, saves, keep_ground) = if again {
        for (flag, on) in [
            ("--look-features", a.look_features.is_some()),
            ("--like", !a.like.is_empty()),
            ("--ground", a.ground.is_some()),
            ("--model", a.model.is_some()),
            ("--ratio", a.ratio.is_some()),
            ("--global", a.global.is_some()),
            ("--picture", a.picture.is_some()),
        ] {
            if on {
                bail!(
                    "--redo alone sends the kept recipe unchanged, so {flag} has no say: give --describe for a new picture"
                );
            }
        }
        let kept = kept_recipe(&run, &cell)?;
        if kept.model == OUTSIDE {
            bail!(
                "{cell}'s last round is a picture made elsewhere (--from), so gp has no call to send again: make it again there and give it with --from, or give --describe for one gp makes"
            );
        }
        (kept, Vec::new(), false)
    } else {
        // A pose made again from new words keeps the last round's model.
        let prior = a
            .redo
            .then(|| kept_recipe(&run, &cell).ok())
            .flatten()
            .map(|k| k.model)
            .filter(|m| MODELS.contains(&m.as_str()));
        words(a, &run, &src, size, prior, &mut notes)?
    };
    for (key, _, who) in &saves {
        makes.push(format!(
            "the prompt layer {key}{}",
            if *who == "gp" {
                " (gp's own words)"
            } else {
                ""
            }
        ));
    }
    if let Some(p) = &send.keep.0 {
        makes.push(format!("the theme's kind of picture, {p}"));
    }
    if let Some(m) = &send.keep.1 {
        makes.push(format!("the theme's model for stills, {m}"));
    }
    Ok(Plan {
        lift: a.lift.clone(),
        game_dir,
        root,
        src,
        run,
        cell,
        settings,
        data: new_data,
        actor: record,
        pose: pose_name,
        size,
        at,
        scale,
        file,
        saves,
        keep_ground,
        send,
        makes,
        notes,
    })
}

/// The layers a new picture's prompt is composed from, the ones to save,
/// and the call's words.
fn words(
    a: &NewArgs,
    run: &Path,
    src: &Path,
    size: [i64; 2],
    prior: Option<String>,
    notes: &mut Vec<String>,
) -> Result<(Send, Vec<Save>, bool)> {
    let had = layers::read(run)
        .or_else(|| layers::read(&pose::source_run(src)))
        .unwrap_or_default();
    let mut l = had.clone();
    // The kind of picture: the theme's, said only for a theme with no
    // layers yet.
    let new_theme = had.theme.global.trim().is_empty();
    let picture = match &a.picture {
        Some(p) if !new_theme && p != had.theme.picture() => bail!(
            "the theme's stills are {} and its shared words are written for that: --picture is for a theme with no prompt layers yet. To change it, set `picture = \"{p}\"` in {} and its `global` and `lighting` words with it",
            had.theme.picture(),
            pose::source_run(src).join("prompts/theme.toml").display()
        ),
        Some(p) => p.clone(),
        None => had.theme.picture().to_owned(),
    };
    let [global, lighting, stands, fixed] = sentences(&picture);
    let mut saves: Vec<Save> = Vec::new();
    let mut save = |l: &mut layers::Layers, key: String, text: &str, who| -> Result<()> {
        if layers::text_of(l, &key).is_some_and(|t| t.trim() == text.trim()) {
            return Ok(());
        }
        *l = layers::with_text(l, &key, text).map_err(anyhow::Error::msg)?;
        saves.push((key, text.trim().to_owned(), who));
        Ok(())
    };
    match (&a.global, had.theme.global.trim().is_empty()) {
        (Some(g), true) if !g.trim().is_empty() => save(&mut l, "global".into(), g, "person")?,
        (Some(_), false) => bail!(
            "the theme keeps its shared words already (gp theme prompts show): --global is for a theme with none"
        ),
        (_, true) => save(&mut l, "global".into(), global, "gp")?,
        (None, false) => {}
    }
    if had.theme.lighting.trim().is_empty() {
        save(&mut l, "lighting".into(), lighting, "gp")?;
    }
    let who = format!("character:{}", a.actor);
    match (&a.describe, had.characters.get(&a.actor)) {
        (Some(d), _) if !d.trim().is_empty() => save(&mut l, who.clone(), d, "person")?,
        (None, Some(c)) if !c.description.trim().is_empty() => {}
        _ => bail!(
            "the theme keeps no words of {}: say what he is with --describe \"WORDS\"",
            a.actor
        ),
    }
    if let Some(f) = &a.look_features {
        save(&mut l, format!("{who}:look_features"), f, "person")?;
    }
    // The ground: he has no picture to choose it by, so it is the one
    // said, else his, else the theme's, else the first.
    let kept = l
        .characters
        .get(&a.actor)
        .map(|c| c.ground.trim().to_owned())
        .filter(|g| !g.is_empty());
    let prefer = Some(l.theme.ground.trim().to_owned()).filter(|g| !g.is_empty());
    let name = a
        .ground
        .clone()
        .or_else(|| kept.clone())
        .or(prefer)
        .unwrap_or_else(|| layers::GROUNDS[0].0.to_owned());
    let Some(ground) = layers::GROUNDS.iter().find(|g| g.0 == name).map(|g| g.0) else {
        bail!(
            "{name} is no ground: one is {}",
            layers::GROUNDS.map(|g| g.0).join(", ")
        );
    };
    let rgb = layers::ground_rgb(ground).unwrap_or_default();
    let fixed = fixed.replace(
        layers::GROUND,
        &format!(
            "{} (#{:02X}{:02X}{:02X})",
            layers::GROUND,
            rgb[0],
            rgb[1],
            rgb[2]
        ),
    );
    let lifted = lifts(a);
    let (composed, versions, own) = if lifted {
        layers::compose_clip_on(&l, &a.actor, ground, stands, LIFT_FIXED, true)
    } else {
        layers::compose_clip(&l, &a.actor, ground, stands, &fixed)
    };
    if lifted {
        notes.push(
            "the figure is lifted by its shape from a grey studio: no ground is keyed".to_owned(),
        );
    } else {
        if let Some(p) = layers::ground_light_problem(&composed.text, ground) {
            bail!("{p}");
        }
        notes.push(format!(
            "the ground is checked against the picture once it is made: keep {ground} out of his colours, outline and shading"
        ));
    }
    let theirs = Some(had.theme.still_model.trim()).filter(|m| !m.is_empty());
    let (model, model_from) = match (&a.model, theirs) {
        (Some(m), _) => (m.clone(), "--model"),
        (None, _) if prior.is_some() => (prior.unwrap_or_default(), "the last round's"),
        (None, Some(m)) if MODELS.contains(&m) => (m.to_owned(), "the theme's"),
        (None, Some(m)) => bail!(
            "the theme's model for stills, {m}, is none gp sends a still to: one is {}",
            MODELS.join(", ")
        ),
        (None, None) => (MODELS[0].to_owned(), "gp's default"),
    };
    // A first character's --model is the theme's from then on.
    let keep_model = a
        .model
        .clone()
        .filter(|_| theirs.is_none() && had.characters.is_empty());
    let keep_picture = Some(picture).filter(|p| p != had.theme.picture());
    let ratio = ratio_of(&model, a.ratio.as_deref(), size)?;
    // The pictures he is made like: sent with the call, and said.
    let mut prompt = composed.text;
    if !a.like.is_empty() {
        if let Some(f) = a.like.iter().find(|f| !f.is_file()) {
            bail!("--like {}: no such picture", f.display());
        }
        let most = rw::reference_limits(&model).1;
        if a.like.len() > most {
            bail!(
                "{model} takes {most} reference pictures and --like gives {}",
                a.like.len()
            );
        }
        prompt = format!("{prompt}\n{}", like_words(a.like.len()));
        notes.push(format!(
            "made like {}: sent with the call, for the face, colours and markings only",
            a.like
                .iter()
                .map(|f| f.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    Ok((
        Send {
            prompt,
            likes: a.like.clone(),
            quality: (model == "gpt_image_2").then(|| a.quality.clone()),
            seed: seed_for(&model, None),
            ratio,
            model,
            ground,
            layers: versions,
            own: Some(own),
            model_from,
            keep: (keep_picture, keep_model),
        },
        saves,
        !lifted && kept.as_deref() != Some(ground),
    ))
}

/// Whether the still is lifted by its shape (`--lift`, and not `none`).
fn lifts(a: &NewArgs) -> bool {
    a.lift.as_deref().is_some_and(|l| l != "none")
}

/// The call, by the round its candidate will be.
fn call_of(p: &Plan) -> Result<Call> {
    let s = &p.send;
    let round = pose::candidates(&p.run, &p.cell)
        .iter()
        .map(|c| c.round)
        .max()
        .unwrap_or(0)
        + 1;
    Ok(Call {
        id: format!("actor:{}:r{round}", p.cell),
        kind: ORIGIN.to_owned(),
        model: s.model.clone(),
        ratio: s.ratio.clone(),
        quality: s.quality.clone(),
        background: (s.model == "gpt_image_2").then(|| "opaque".into()),
        prompt: s.prompt.clone(),
        seed: s.seed,
        refs: s
            .likes
            .iter()
            .enumerate()
            .map(|(k, f)| (like_tag(k), crate::theme_generate::Source::File(f.clone())))
            .collect(),
        out: p
            .run
            .join("actors")
            .join(format!("{}-r{round}.png", p.cell)),
        paste: None,
        credits: rw::credits(&s.model, &s.ratio, s.quality.as_deref(), 1)?
            + rw::reference_credits(&s.model, s.likes.len()),
        slots: Vec::new(),
        cells: Vec::new(),
    })
}

/// The home's run folder is the theme's: linked to its source's pose run,
/// so the layers, the pose's record, its candidates' lines and the ledger
/// are written there for a commit to land.
fn link(p: &Plan, a: &NewArgs, paths: &Paths) -> Result<()> {
    fs::create_dir_all(&p.src).with_context(|| p.src.display().to_string())?;
    crate::theme_pose::seeded(paths, &a.game, &a.theme, Some(&p.src));
    if pose::linked_source(&p.run).is_none() && !p.run.join("poses").is_dir() {
        pose::link_source(&p.run, &pose::source_run(&p.src)).map_err(anyhow::Error::msg)?;
    }
    Ok(())
}

/// Writes a file, its folder made first.
fn put(f: &Path, bytes: &[u8]) -> Result<PathBuf> {
    if let Some(d) = f.parent() {
        fs::create_dir_all(d).with_context(|| d.display().to_string())?;
    }
    fs::write(f, bytes).with_context(|| format!("writing {}", f.display()))?;
    Ok(f.to_owned())
}

/// Keeps the result as a candidate of the pose's cell with its recipe and
/// proposes it. `shown` is the picture as the theme draws it.
fn review(p: &Plan, c: &Call, key: &str, task: &str, shown: &Rgba) -> Result<pose::Candidate> {
    if pose::read(&p.run, &p.cell).is_none() {
        pose::write(
            &p.run,
            &pose::Record {
                cell: p.cell.clone(),
                character: p.actor.name.clone(),
                ..pose::Record::default()
            },
        )
        .map_err(anyhow::Error::msg)?;
    }
    // He has no original: beside the candidate goes the picture as the
    // game draws it, on the key colour.
    let mut beside = shown.clone();
    for px in &mut beside.pixels {
        if px[3] < 128 {
            *px = [255, 0, 255, 255];
        }
    }
    put(&pose::original_path(&p.run, &p.cell), &beside.png())?;
    // A linked run keeps the frame in the theme's source.
    put(
        &pose::frame_path(&p.run, &p.cell),
        json!({"size": p.size}).to_string().as_bytes(),
    )?;
    let s = &p.send;
    let mut settings: BTreeMap<String, String> = [
        ("ratio", s.ratio.clone()),
        ("ground", s.ground.to_owned()),
        (
            "model_version",
            if s.model == OUTSIDE {
                OUTSIDE.to_owned()
            } else {
                crate::theme_element_item::model_version(&s.model)
            },
        ),
        ("box", format!("{},{}", p.size[0], p.size[1])),
        ("at", format!("{},{}", p.at[0], p.at[1])),
        ("scale", p.scale.to_string()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v))
    .collect();
    if let Some(l) = p.lift.as_deref().filter(|l| *l != "none") {
        settings.insert("lift".to_owned(), l.to_owned());
    }
    if let Some(q) = &s.quality {
        settings.insert("quality".to_owned(), q.clone());
    }
    if let Some(seed) = s.seed.filter(|_| seeded(&s.model)) {
        settings.insert("seed".to_owned(), seed.to_string());
    }
    if let Ok((w, h)) = Rgba::size_of(&c.out) {
        settings.insert("size".to_owned(), format!("{w}x{h}"));
    }
    // The pictures he is made like are kept in the run by their bytes, so
    // the recipe can be sent again wherever they came from.
    let mut references = Vec::new();
    let mut likes = Vec::new();
    for (k, f) in s.likes.iter().enumerate() {
        use sha2::Digest as _;
        let bytes = fs::read(f).with_context(|| f.display().to_string())?;
        let sha = hex::encode(sha2::Sha256::digest(&bytes));
        let ext = f.extension().and_then(|e| e.to_str()).unwrap_or("png");
        let rel = format!("kept/{sha}.{ext}");
        let to = p.run.join(&rel);
        if !to.is_file() {
            put(&to, &bytes)?;
        }
        references.push(pose::sent_ref(
            &p.run,
            &p.cell,
            &like_tag(k),
            &to,
            &sha,
            None,
        ));
        likes.push(rel);
    }
    if !likes.is_empty() {
        settings.insert(LIKES.to_owned(), likes.join("\n"));
    }
    let made = pose::Made {
        model: &s.model,
        credits: c.credits,
        outline: None,
        prompt: &s.prompt,
        refs: Vec::new(),
    };
    let kept = pose::add_candidate_sent(
        &p.run,
        &p.cell,
        &c.out,
        &made,
        Some(&pose::Sent {
            settings,
            references,
            layers: s.layers.clone(),
            own: s.own.clone(),
            call: key.to_owned(),
            task: task.to_owned(),
            origin: ORIGIN.to_owned(),
            ..pose::Sent::default()
        }),
    )
    .map_err(anyhow::Error::msg)?;
    gp_mcp::picture_tools::propose_in(
        &p.run,
        &p.cell,
        &kept.sha256,
        &format!(
            "The first still of {}, {}: {} by {} game pixels, standing. Judge the character.",
            p.actor.name,
            if s.model == OUTSIDE {
                "a picture made elsewhere"
            } else {
                "made from his description alone"
            },
            p.size[0],
            p.size[1]
        ),
    )
    .map_err(anyhow::Error::msg)?;
    Ok(kept)
}

/// Writes the layers, the records, the picture and art.txt. Gives the
/// files written.
fn write(a: &NewArgs, p: &Plan, shown: &Rgba) -> Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for (key, text, who) in &p.saves {
        layers::save(&p.run, key, text, who).map_err(anyhow::Error::msg)?;
    }
    if p.keep_ground {
        layers::set_ground(&p.run, &p.actor.name, p.send.ground).map_err(anyhow::Error::msg)?;
    }
    let (picture, model) = &p.send.keep;
    if picture.is_some() || model.is_some() {
        layers::set_still(&p.run, picture.as_deref(), model.as_deref())
            .map_err(anyhow::Error::msg)?;
    }
    let dir = p.root.join("theme");
    if !dir.is_dir() {
        let name = crate::theme_look::fixed_theme_name(&a.theme);
        let title = title_of(&a.theme);
        out.push(put(
            &p.root.join("package.toml"),
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nkind = \"content\"\ntitle = \"{title}\"\nlicense = \"CC-BY-4.0\"\n"
            )
            .as_bytes(),
        )?);
        let look = gp_present::looks::Look {
            id: a.theme.clone(),
            title,
            art: Some("art.txt".into()),
            ..Default::default()
        }
        .write();
        out.push(put(&dir.join("look.txt"), look.as_bytes())?);
    }
    if let Some((f, text)) = &p.data {
        out.push(put(f, text.as_bytes())?);
    }
    if let Some(s) = &p.settings {
        theme::write(&p.src, s).map_err(anyhow::Error::msg)?;
        out.push(theme::path(&p.src));
    }
    out.push(actor::write(&p.src, &p.actor).map_err(anyhow::Error::msg)?);
    let format = if p.file.ends_with(".webp") {
        "webp"
    } else {
        "png"
    };
    let quality = layers::theme_of(&p.run).picture_quality();
    let bytes = layers::encoded(shown, format, quality).map_err(anyhow::Error::msg)?;
    out.push(put(&dir.join(&p.file), &bytes)?);
    let art = theme_build::load(&p.src)?
        .built(Stream::Art)?
        .ok_or_else(|| anyhow!("the theme's build plan makes no art.txt"))?;
    out.push(put(&dir.join("art.txt"), art.as_bytes())?);
    Ok(out)
}

pub fn run(a: &NewArgs, paths: &Paths) -> Result<Outcome> {
    let mut p = plan(a, paths)?;
    if a.recut {
        return recut(a, &p, &paths.home);
    }
    let again = a.redo && a.describe.is_none();
    let mut call = call_of(&p)?;
    if let Some(by) = &a.made_by {
        if again {
            bail!("--from is a new picture: give its words with --describe");
        }
        // The round's line says what made it, not a call gp never sent.
        let s = &mut p.send;
        (s.model, s.model_from) = (OUTSIDE.to_owned(), "--from");
        (s.prompt, s.seed, s.quality) = (by.trim().to_owned(), None, None);
        (call.model, call.prompt, call.credits) = (s.model.clone(), s.prompt.clone(), 0);
    }
    let s = &p.send;
    let rgb = layers::ground_rgb(s.ground).unwrap_or([255, 0, 255]);
    let mut text = format!(
        "{} of {}/{}: the pose {} of {}, {} by {} game pixels, its top left {},{} from the body's (standing on the bottom edge of the game's own picture, centred), {} by {} pixels in {}\n",
        p.actor.name,
        a.game,
        a.theme,
        p.pose,
        p.actor.body.as_deref().unwrap_or(""),
        p.size[0],
        p.size[1],
        p.at[0],
        p.at[1],
        p.size[0] * i64::from(p.scale),
        p.size[1] * i64::from(p.scale),
        p.file
    );
    for m in &p.makes {
        let _ = writeln!(text, "  makes: {m}");
    }
    let _ = writeln!(
        text,
        "  ground: {} (#{:02X}{:02X}{:02X}){}",
        s.ground,
        rgb[0],
        rgb[1],
        rgb[2],
        if p.keep_ground { ", kept for him" } else { "" }
    );
    for n in &p.notes {
        let _ = writeln!(text, "  note: {n}");
    }
    let _ = writeln!(text, "  model: {} ({})", s.model, s.model_from);
    // What the owner said of the round this one answers, for whoever
    // writes its words.
    let back = crate::theme_verdicts::last_sent_back(&p.run, Some(&p.src), &p.cell);
    if !back.is_empty() {
        let _ = writeln!(text, "  last round was sent back for: {}", back.join("; "));
    }
    let _ = writeln!(
        text,
        "  prompt ({} characters{}):\n    {}",
        s.prompt.chars().count(),
        if again {
            ", the kept recipe sent again unchanged"
        } else {
            ""
        },
        s.prompt.replace('\n', "\n    ")
    );
    if let Some(seed) = s.seed.filter(|_| seeded(&s.model)) {
        let _ = writeln!(text, "  seed: {seed}");
    }
    let approved = pose::approved(&p.run, &p.cell);
    let mut problems = Vec::new();
    if approved && !a.redo {
        problems.push(format!(
            "{} is approved: it is made again only on the owner's word, with --redo",
            p.cell
        ));
    }
    if let Some(from) = &a.from {
        return outside(a, &p, &call, from, problems, text, paths);
    }
    if !a.dry_run && problems.is_empty() {
        // Refused before a folder is made when nobody can say yes.
        let _ = crate::theme_generate::spend_gate(a.yes, crate::theme_generate::Person::here())?;
        link(&p, a, paths)?;
    }
    let rom_game = p.game_dir.join("roms.toml").is_file();
    let deny = if rom_game {
        Vec::new()
    } else {
        crate::theme_words::load(&p.game_dir)
            .ok()
            .flatten()
            .map(|w| w.deny)
            .unwrap_or_default()
    };
    // The pictures he is made like are the person's own say: each may be
    // sent from where it is (a ROM's art is still refused).
    let mut allowed: Vec<&Path> = vec![&p.src, &p.root];
    allowed.extend(p.send.likes.iter().map(PathBuf::as_path));
    let ran = item_run(
        ItemRun {
            run: &p.run,
            calls: vec![call.clone()],
            allowed,
            rom_game,
            deny: &deny,
            problems,
            budget: None,
            yes: a.yes,
            dry_run: a.dry_run,
            api: &a.api,
            poll_ms: a.poll_ms,
        },
        paths,
        None,
    )?;
    text.push_str(&ran.text);
    text.push('\n');
    let out = json!({
        "actor": p.actor.name, "cell": p.cell, "pose": p.pose, "body": p.actor.body,
        "size": p.size, "at": p.at, "scale": p.scale, "file": p.file,
        "makes": p.makes, "notes": p.notes,
        "call": {
            "model": s.model, "model_from": s.model_from, "ratio": s.ratio, "quality": s.quality, "seed": s.seed,
            "ground": s.ground, "prompt": s.prompt, "layers": s.layers, "again": again,
            "credits": call.credits, "cost": dollars(call.credits),
        },
        "dollars": f64::from(call.credits) * rw::DOLLARS_PER_CREDIT,
        "problems": ran.problems,
        "sent_back_for": back,
        "dry_run": a.dry_run,
    });
    let Some(pass) = &ran.pass else {
        if a.dry_run {
            text.push_str("dry run: no call was made and nothing was written\n");
            return Ok(Outcome {
                json: out,
                text,
                exit: u8::from(!ran.problems.is_empty()),
            });
        }
        bail!(
            "nothing was sent and nothing written:\n  {}",
            ran.problems.join("\n  ")
        );
    };
    for l in &ran.log {
        let _ = writeln!(text, "{l}");
    }
    if !pass.done.contains(&call.id) {
        bail!(
            "{text}the call made no picture{}; nothing was written to the theme",
            pass.failed
                .iter()
                .map(|(id, why)| format!(": {id}: {why}"))
                .chain(pass.stopped.iter().map(|s| format!("; stopped: {s}")))
                .collect::<String>()
        );
    }
    let (key, task, _) = pass.made.get(&call.id).cloned().unwrap_or_default();
    land(a, &p, &call, (&key, &task), text, out, &paths.home)
}

/// The pose's latest round cut again from the picture the model returned
/// (`--recut`): no call, no new round. The theme's picture is written.
fn recut(a: &NewArgs, p: &Plan, home: &Path) -> Result<Outcome> {
    let Some(round) = pose::candidates(&p.run, &p.cell)
        .iter()
        .map(|c| c.round)
        .max()
    else {
        bail!("{} has no round to cut again: make its still first", p.cell);
    };
    let file = p
        .run
        .join("actors")
        .join(format!("{}-r{round}.png", p.cell));
    if !file.is_file() {
        bail!(
            "round {round} of {} keeps no picture at {}: it can't be cut again",
            p.cell,
            file.display()
        );
    }
    let (figure, by) = cut(a, p.send.ground, &file, home)?;
    let to = [
        (p.size[0] * i64::from(p.scale)) as u32,
        (p.size[1] * i64::from(p.scale)) as u32,
    ];
    let shown = crate::theme_ops::fit_box(&figure, to, FitBy::Box, Stand::Bottom);
    let said = by.map_or_else(
        || format!("keyed by its ground, {}", p.send.ground),
        |by| format!("lifted by its shape, by {by}"),
    );
    if a.dry_run {
        return Ok(Outcome::ok(
            json!({"cell": p.cell, "round": round, "dry_run": true}),
            format!(
                "Would cut round {round} of {} again, {said}, and write {}.\nNothing was written.\n",
                p.cell, p.file
            ),
        ));
    }
    let wrote = write(a, p, &shown)?;
    Ok(Outcome::ok(
        json!({"cell": p.cell, "round": round, "wrote": wrote}),
        format!(
            "round {round} of {} cut again, {said}: no call was made\nwrote {} files; nothing is committed\n",
            p.cell,
            wrote.len()
        ),
    ))
}

/// A picture made elsewhere as the round (`--from`): read, kept as the
/// round's file, and landed as a call's result is. Nothing is paid.
fn outside(
    a: &NewArgs,
    p: &Plan,
    call: &Call,
    from: &Path,
    problems: Vec<String>,
    mut text: String,
    paths: &Paths,
) -> Result<Outcome> {
    let bytes = fs::read(from).with_context(|| from.display().to_string())?;
    let img = match Rgba::read(&bytes) {
        Ok(i) => i,
        // Anything else ffmpeg reads, a JPEG for one.
        Err(_) => {
            let png = crate::moves::ffmpeg(
                &[
                    "-i".as_ref(),
                    from.as_os_str(),
                    "-frames:v".as_ref(),
                    "1".as_ref(),
                    "-f".as_ref(),
                    "image2pipe".as_ref(),
                    "-c:v".as_ref(),
                    "png".as_ref(),
                    "-".as_ref(),
                ],
                "read the picture",
            )?;
            Rgba::read(&png).map_err(anyhow::Error::msg)?
        }
    };
    let _ = writeln!(
        text,
        "  from: {} ({} by {} pixels), taken as the round: no call is made and it costs nothing",
        from.display(),
        img.width,
        img.height,
    );
    let s = &p.send;
    let out = json!({
        "actor": p.actor.name, "cell": p.cell, "pose": p.pose, "body": p.actor.body,
        "size": p.size, "at": p.at, "scale": p.scale, "file": p.file,
        "makes": p.makes, "notes": p.notes,
        "call": {"model": s.model, "model_from": s.model_from, "ground": s.ground, "prompt": s.prompt, "layers": s.layers, "credits": 0},
        "from": from, "dollars": 0.0, "problems": problems, "dry_run": a.dry_run,
    });
    if a.dry_run {
        for p in &problems {
            let _ = writeln!(text, "  problem: {p}");
        }
        text.push_str("dry run: nothing was written\n");
        return Ok(Outcome {
            json: out,
            text,
            exit: u8::from(!problems.is_empty()),
        });
    }
    if !problems.is_empty() {
        bail!("nothing written:\n  {}", problems.join("\n  "));
    }
    link(p, a, paths)?;
    put(&call.out, &img.png())?;
    land(a, p, call, ("", ""), text, out, &paths.home)
}

/// A round's picture with its ground gone: lifted by its shape with
/// `--lift` (and by what), else keyed by the ground's colour.
fn cut(a: &NewArgs, ground: &str, file: &Path, home: &Path) -> Result<(Rgba, Option<String>)> {
    let raw = Rgba::load(file).map_err(anyhow::Error::msg)?;
    if let Some((img, by)) =
        crate::theme_pose_clip::lift::still(a.lift.as_deref(), home, file, &raw)?
    {
        return Ok((img, Some(by)));
    }
    let s_ground = ground;
    // A ground with a hue is keyed by it, as a clip's frames are: a model
    // asked for one flat colour still draws a floor and a shadow in darker
    // shades of it, which a cut by nearness to one colour leaves standing.
    let sent = layers::ground_rgb(s_ground);
    // A figure of its ground's own hue goes with the ground: then the cut
    // by nearness stands, and the check below says the clash.
    let by_colour = crate::theme_ops::key(&raw, None, crate::theme_ops::KEY_NEAR, true, None);
    let solid = |i: &Rgba| i.pixels.iter().filter(|c| c[3] >= 128).count();
    let figure = match crate::clip_key::key(&raw, sent, crate::clip_key::Options::default()) {
        Ok(k) if solid(&k.img) * 2 >= solid(&by_colour) => k.img,
        _ => by_colour,
    };
    if !figure.pixels.iter().any(|c| c[3] >= 128) {
        bail!(
            "the picture has no figure on its ground; it is kept at {} and nothing was written to the theme",
            file.display()
        );
    }
    Ok((figure, None))
}

/// Lands a round's picture, at the call's `out`: its ground cut, the
/// figure in the pose's box, the candidate and the theme's files.
fn land(
    a: &NewArgs,
    p: &Plan,
    call: &Call,
    (key, task): (&str, &str),
    mut text: String,
    mut out: serde_json::Value,
    home: &Path,
) -> Result<Outcome> {
    let s = &p.send;
    let (figure, by) = cut(a, s.ground, &call.out, home)?;
    let to = [
        (p.size[0] * i64::from(p.scale)) as u32,
        (p.size[1] * i64::from(p.scale)) as u32,
    ];
    let shown = crate::theme_ops::fit_box(&figure, to, FitBy::Box, Stand::Bottom);
    let c = review(p, call, key, task, &shown)?;
    let wrote = write(a, p, &shown)?;
    // The ground against the figure that came back.
    let (clash, check) = match &by {
        Some(by) => {
            let _ = writeln!(
                text,
                "  ground: the figure is lifted from it by its shape, by {by}"
            );
            (false, format!("lifted by {by}"))
        }
        None => {
            let fits = layers::ground_fits_of(&figure.pixels);
            let check = layers::ground_check(&fits, s.ground);
            let clash = fits.iter().any(|f| f.name == s.ground && !f.safe);
            let _ = writeln!(
                text,
                "  {}{check}",
                if clash { "warning: " } else { "ground: " }
            );
            if clash {
                let _ = writeln!(
                    text,
                    "  the cut may have taken part of him for ground: look at the picture, and make him again on a safe ground with --ground"
                );
            }
            (clash, check)
        }
    };
    let _ = writeln!(
        text,
        "wrote {} files; nothing is committed\n{} round {} ({}) waits on the pending page (gp theme pending {} {}). Nothing is approved: the owner says.\nnext: gp theme build {} {} --check and gp theme actor check {} {}",
        wrote.len(),
        p.cell,
        c.round,
        pose::sha12(&c.sha256),
        a.game,
        a.theme,
        a.game,
        a.theme,
        a.game,
        a.theme,
    );
    out["wrote"] = json!(wrote);
    out["round"] = json!(c.round);
    out["sha256"] = json!(c.sha256);
    out["task"] = json!(task);
    out["ground"] = json!({"name": s.ground, "clashes": clash, "check": check});
    Ok(Outcome::ok(out, text))
}
