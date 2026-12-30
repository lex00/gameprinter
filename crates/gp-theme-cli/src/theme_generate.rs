//! `gp theme generate`: a theme's art from Runway's API, start to end
//! (docs/theme-kit.md, "Generating with Runway"). It reads the sheets
//! `gp theme sheet` writes (sheets.json), makes the style board and the
//! turnarounds on `gen4_image`, then every sheet on `gpt_image_2` and every
//! picture on `gen4_image` with those as references, downloads the results
//! into a run folder, fits them (`gp theme fit`), checks them (`gp theme
//! check --original`), makes the cells of a refused slot again on
//! `gen4_image_turbo` up to `--retries` rounds, and writes a contact sheet.
//!
//! Every call is in the run folder's ledger.jsonl before it is made and
//! again when it ends, keyed by its id and its request's hash, so a run
//! that stops (a kill, the budget, an error) continues where it stopped and
//! never pays for the same request twice. `--dry-run` prints every call
//! with its credits and makes none; a paid run asks on the terminal, or
//! needs `--yes`, and stops before it would pass `--budget`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use gp_evidence::Paths;
use gp_theme::pix::Rgba;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_runway::{self as rw, Client};

/// The options of `gp theme generate`. An enhance run keeps them in its
/// run folder (`RUN/poses/enhance.json`), so the pose editor's GENERATE
/// makes one pose again the way the run made it.
#[derive(clap::Args, Debug, Clone, Serialize, Deserialize)]
pub struct GenerateArgs {
    /// A template directory, or a template id under ./templates.
    pub game: PathBuf,
    /// The style card (themes/styles/NAME.toml or
    /// $GP_HOME/themes/styles/NAME.toml), passed to `gp theme sheet`.
    /// --picture sends no card and needs none: its run folder is then
    /// $GP_HOME/work/theme-runs/GAME/pictures.
    #[arg(
        long,
        required = false,
        required_unless_present = "picture",
        default_value_if("picture", clap::builder::ArgPredicate::IsPresent, "")
    )]
    pub style: String,
    /// Only these calls: a reference's id (style, hero), a sheet's file,
    /// a slot id, or a cell (a single-cell call on gen4_image_turbo).
    /// Comma-separated or repeated. References they need and haven't got
    /// are added.
    #[arg(long, value_delimiter = ',')]
    pub only: Vec<String>,
    /// One picture of the theme's own in place of the kit's cells: an
    /// effect bigger than the board's sprite, or with more frames than the
    /// board has codes (a strip of a glass breaking), made as one call with
    /// --prompt's words, at --ratio, on --model, sent with only the
    /// pictures --ref, --shape, --character, --face and --swap name (no
    /// style board, turnaround or sheet, and no sheets.json read). Its
    /// result is RUN/free/NAME.png, not fitted or checked: the theme cuts
    /// it into its pictures (generate-free-picture).
    #[arg(long, value_name = "NAME", requires = "prompt", conflicts_with_all = ["only", "enhance"])]
    #[serde(default)]
    pub picture: Option<String>,
    /// With --picture: the file holding the words sent.
    #[arg(long, value_name = "FILE", requires = "picture")]
    #[serde(default)]
    pub prompt: Option<PathBuf>,
    /// With --picture: the picture's width to height (`128:32` for a strip
    /// of four 32-pixel frames, default 1:1); the model's own ratio nearest
    /// it is asked for.
    #[arg(long, value_name = "W:H", requires = "picture")]
    #[serde(default)]
    pub ratio: Option<String>,
    /// With --picture: the model it is made on (default gen4_image;
    /// gpt_image_2 at --quality).
    #[arg(long, requires = "picture", value_parser = ["gen4_image", "gen4_image_turbo", "gpt_image_2", "seedream5.5", "nano_banana_2.1", "gemini_image3.1_flash"])]
    #[serde(default)]
    pub model: Option<String>,
    /// A theme's pieces to make in place of the sheets (a room's
    /// backgrounds and things, one call each), from a pieces file
    /// (`gp-pieces 1`, docs/theme-kit.md, "Pieces"): each result is
    /// RUN/samples/ID.png, nothing is fitted, and --only takes a piece's
    /// id or `PREFIX*`.
    #[arg(long, value_name = "FILE", conflicts_with = "picture")]
    #[serde(default)]
    pub pieces: Option<PathBuf>,
    /// A picture of your own sent with each selected call as `@TAG`
    /// (`TAG=FILE`, repeated): a line in its prompt asks the model to
    /// match its drawing style, outlines, shading and colors. A theme's
    /// finished pieces, say; with --pieces, `TAG=piece:ID` sends a piece
    /// the pieces file marks approved. With --only it goes with the calls
    /// --only names, not the references they pull in (so with --shape,
    /// --character, --face and --swap).
    #[arg(long = "ref", value_name = "TAG=FILE")]
    pub with: Vec<String>,
    /// A picture sent with each selected call as `@TAG` (`TAG=FILE`,
    /// repeated) for a figure's shape: a line in its prompt asks the model
    /// to take the figure's shape, proportions and pose from it and draw it
    /// new in the style. For a game played from the player's own ROM it
    /// may be a small piece of the original (`gp theme look piece`: one
    /// sprite or figure, at most SMALL_PIECE pixels a side), never a whole
    /// screen or level; with --pieces, `TAG=SCREEN@X,Y,W,H` cuts that box
    /// of a board screen (the game's pixels, at most SMALL_PIECE a side)
    /// from the kit's board folder (--sheet) and sends it enlarged.
    #[arg(long = "shape", value_name = "TAG=FILE")]
    pub shape: Vec<String>,
    /// A picture of the character itself, sent with each selected call as
    /// `@TAG` (`TAG=FILE`): an approved frame, so every other frame of the
    /// character keeps its face, hair, headwear and clothes. Each
    /// frame made alone drifts into another figure. A TAG that is a
    /// character's name in words.toml's `[[art.cast]]` (`_` for a space,
    /// case aside) also picks that character's own frame words (`gp theme
    /// words frame --character`) for a cell whose pose names nobody.
    /// Without it, --enhance sends each cast member's frames with the
    /// member's approved picture (approved/NAME.png); with it, only these
    /// go.
    #[arg(long = "character", value_name = "TAG=FILE")]
    pub character: Vec<String>,
    /// A picture of a character's face (its head alone), sent with each
    /// call as the face to give it, and nothing else of it: for a character
    /// who moves so much that a whole-figure reference pulls every pose
    /// toward its own build and stance (owner 2026-11-29, the bartender).
    #[arg(long = "face", value_name = "TAG=FILE")]
    pub face: Vec<String>,
    /// A picture of the theme's own that takes the place of something the
    /// original shows (`glass@mug=FILE`: where @orig shows a glass, the
    /// one in @mug is drawn in its place, its look kept carefully).
    #[arg(long = "swap", value_name = "WHAT@TAG=FILE")]
    pub swap: Vec<String>,
    /// For a game played from the player's own ROM: each selected cell (by
    /// --only: a cell, a slot or a sheet) is made by enhancing the
    /// original's own frame; with --pieces, each selected piece by
    /// enhancing the box of the screen it names (`screen`), sent as @orig
    /// before its own words. `gp theme look piece` draws the cell's
    /// pictures (a figure's parts at their places) from the romset, and a
    /// single-cell call on --enhance-model (seedream5.5 by default, 2
    /// credits) sends only that piece, asking for the same figure, pose,
    /// silhouette, proportions and colors, sharper; the result goes into
    /// the cell for `gp theme fit`. An original game (no roms.toml) is
    /// refused --enhance: its theme never sends the original.
    #[arg(long)]
    pub enhance: bool,
    /// Set by the pose editor's GENERATE, never by a flag: the call is the
    /// person's, who may send any words, so a worker's rule (a new pose of
    /// a character sends its approved prompt with only the pose sentence
    /// changed) isn't held against it.
    #[arg(skip)]
    #[serde(skip)]
    pub person: bool,
    /// With --enhance and --only naming one cell: make that pose again
    /// though it is a look anchor, the pose other poses send as `@look`.
    /// An anchor sends no `@look` itself, so only its words steer its
    /// style, and every pose that follows it copies its next picture. Any
    /// run of more than one cell leaves an anchor out and says so, and an
    /// agent's call is refused one.
    #[arg(long, requires = "enhance")]
    #[serde(skip)]
    pub anchor: bool,
    /// Set by the pose editor's GENERATE, never by a flag: a prompt layer
    /// (its key, `character:NAME`) whose draft this call composes with in
    /// place of its saved words, so a change to shared words is tried on
    /// one pose before it is saved for all (GitHub issue 95).
    #[arg(skip)]
    #[serde(skip)]
    pub try_layer: Option<String>,
    /// Set by the pose editor, never by a flag: what made the call, kept in
    /// its candidate's line as `origin` (`generate`, `make`, `remake`;
    /// GitHub issue 177). Unset: `generate`.
    #[arg(skip)]
    #[serde(skip)]
    pub origin: Option<String>,
    /// Set by the pose editor's GENERATE, never by a flag: the options the
    /// run keeps as its own (`poses/enhance.json`) are left as they are,
    /// since this call's are one pose's (its look, its face, its cell),
    /// and another pose's GENERATE started meanwhile reads the run's
    /// (GitHub issue 104).
    #[arg(skip)]
    #[serde(skip)]
    pub leave_args: bool,
    /// Set by the page's remake (`POST api/poses/remake`; GitHub issue
    /// 115), never by a flag: a pose approved in the pose editor gets its
    /// call all the same, and the result is one more candidate beside the
    /// approved one. The pose's record, its approval among it, is not
    /// written.
    #[arg(skip)]
    #[serde(skip)]
    pub beside_approved: bool,
    /// Set by the pose editor's GENERATE for a regenerate, never by a
    /// flag: the seed the pose's approved candidate recorded, sent again
    /// on its enhance call where the model takes one (GitHub issue 287).
    #[arg(skip)]
    #[serde(skip)]
    pub seed: Option<u64>,
    /// With --enhance: the model to redraw each frame on: seedream5.5 (the
    /// default, 2 credits, 4 at 2K), gpt_image_2 (at --quality: 1, 5 or 20
    /// credits), gen4_image (8), gen4_image_turbo (2), nano_banana_2.1 (4)
    /// or gemini_image3.1_flash (7).
    #[arg(long, default_value = "seedream5.5", value_parser = ["seedream5.5", "gpt_image_2", "gen4_image", "gen4_image_turbo", "nano_banana_2.1", "gemini_image3.1_flash"])]
    pub enhance_model: String,
    /// With --enhance: the folder `gp theme look sheet` wrote, passed to
    /// `gp theme look piece` (default: its own).
    #[arg(long, value_name = "DIR")]
    pub sheet: Option<PathBuf>,
    /// With --enhance: the theme folder the pictures go into. The piece
    /// sent draws each part as the theme does in play, with its cuts
    /// (`#+ recolor N=-`), and without the props its `also` lines lay over
    /// the pose (the theme's own glass or tap), so the model draws the
    /// figure without them, where the theme's pictures go.
    #[arg(long, value_name = "DIR")]
    pub theme: Option<PathBuf>,
    /// With --enhance: pictures of a figure left out of the piece sent
    /// (`sprite-customer-23`, repeated or comma-separated), as --theme
    /// leaves out what the theme draws: the game's own glass, say, which
    /// the theme replaces another way.
    #[arg(long, value_delimiter = ',', value_name = "PICTURE")]
    pub leave_out: Vec<String>,
    /// With --enhance: the least share of the original's outline (its
    /// solid pixels and the new figure's, at the game's size, the overlap
    /// over the union) a frame must keep; one under it is named to make
    /// again.
    #[arg(long, default_value_t = 0.85)]
    pub outline: f64,
    /// With --enhance: cut each frame's piece into an N by N grid of
    /// sections (each with an eighth of its side of overlap), send each
    /// section alone, and stitch the results back in their places; a
    /// model given a section fills it and keeps its structure where a
    /// whole figure drifts. 1 sends the frame whole.
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=4))]
    pub slices: u32,
    /// With --enhance: turn each piece this many degrees clockwise (0, 90,
    /// 180 or 270) before it is sent, and the result back after. Turned,
    /// a figure is read for its shapes and drawn without a third-party
    /// refusal. 0 by default: Seedream draws the figure unturned (the
    /// owner, 2026-11-29).
    #[arg(long, default_value_t = 0, value_parser = |v: &str| match v { "0" | "90" | "180" | "270" => Ok(v.parse::<u32>().unwrap_or(0)), _ => Err("0, 90, 180 or 270".to_owned()) })]
    pub rotate: u32,
    /// With --enhance: send each piece in shades of gray (its backdrop
    /// stays white), so the model reads its structure and not its colors.
    #[arg(long)]
    pub gray: bool,
    /// With --enhance: the words sent with each piece, in place of the
    /// default ("@orig is 8-bit art. Enhance it into 64-bit art. Preserve
    /// the original anatomical structure and outlines.").
    #[arg(long, value_name = "WORDS")]
    pub enhance_words: Option<String>,
    /// With --enhance: a line added after the game's template and the
    /// frame's words for this run, the template kept (its lighting and
    /// edges hold). The game's words file ([enhance] template) is the base;
    /// --enhance-words, which replaces it, is refused when there is one.
    #[arg(long, value_name = "WORDS", requires = "enhance")]
    pub enhance_add: Option<String>,
    /// With --enhance, for a pose that composes its prompt from the
    /// theme's layers: the thing in the pose the game draws itself (its
    /// glass), by its name. The pose then sends the theme's own words about
    /// such a thing (prompts/theme.toml's game_draws) with the name in
    /// them, and its record keeps the name. The words themselves are the
    /// theme's, changed only by the person in the pose editor.
    #[arg(long, value_name = "THING", requires = "enhance")]
    #[serde(skip)]
    pub enhance_game_draws: Option<String>,
    /// With --enhance: send the original's silhouette too (`@outline`, the
    /// figure in black on white), asking the figure to fill it exactly.
    #[arg(long, requires = "enhance")]
    pub silhouette: bool,
    /// With --enhance: make each --only cell again exactly as its record
    /// (CELL.enhanced.json) says: the recorded prompt word for word, model,
    /// ratio and quality, and the same reference pictures, held to their
    /// sha256 (from the run's kept copies, else the recorded file). Refused
    /// for a cell with no record or a reference whose bytes are gone, so a
    /// changed default, words file or piece code never changes it.
    #[arg(long, requires = "enhance")]
    pub replay: bool,
    /// With --enhance: send only this part of each cell's figure,
    /// `X,Y,W,H` in the game's pixels from the figure's top left (a head
    /// apart from its body), and paste its result back into that part of
    /// the cell, leaving the rest as it is. Its result and record are the
    /// cell's own for that box (CELL#bX-Y-W-H).
    #[arg(long = "box", value_name = "X,Y,W,H", requires = "enhance")]
    pub part_box: Option<String>,
    /// Stop before a call would take this run's spending past this many
    /// credits, on top of what the run folder's ledger already holds
    /// (default: the estimate and a quarter more, for retries).
    #[arg(long, value_name = "CREDITS")]
    pub budget: Option<u32>,
    /// Print every call with its model and credits, and the total in
    /// dollars; make none.
    #[arg(long)]
    pub dry_run: bool,
    /// Make the paid calls without asking. Without it a paid run asks on
    /// the terminal, and refuses when there is none.
    #[arg(long)]
    pub yes: bool,
    /// The sheets folder `gp theme sheet` wrote (default: RUN/sheets,
    /// written by `gp theme sheet GAME --style NAME` when missing).
    #[arg(long, value_name = "DIR")]
    pub sheets: Option<PathBuf>,
    /// The theme's own title for its title screen, passed to `gp theme
    /// sheet`.
    #[arg(long)]
    pub logo: Option<String>,
    /// The run folder (default:
    /// $GP_HOME/work/theme-runs/GAME/STYLE). Running again with the same
    /// folder continues the run.
    #[arg(long, value_name = "DIR")]
    pub run: Option<PathBuf>,
    /// Tasks in flight at once. Runway's first tier runs 1 or 2 a model
    /// group; more wait as THROTTLED.
    #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u32).range(1..=8))]
    pub concurrency: u32,
    /// Rounds of single-cell calls for the cells of a slot the checks
    /// refuse, and tries of a call whose task fails for a reason that
    /// can pass.
    #[arg(long, default_value_t = 2)]
    pub retries: u32,
    /// gpt_image_2's quality: low, medium, high (1K or 2K: 1, 5 or 20
    /// credits).
    #[arg(long, default_value = "high", value_parser = ["low", "medium", "high"])]
    pub quality: String,
    /// Make the selected calls again even when the ledger has their
    /// results. They are paid again. With --enhance and no --only: the
    /// cells on the sheets folder's make-again list (make-again.json, which
    /// `gp theme fit --large` writes and clears as each picture matches its
    /// outline).
    #[arg(long)]
    pub again: bool,
    /// Generate and download only: no fit, check, retries or contact
    /// sheet.
    #[arg(long)]
    pub no_fit: bool,
    /// The ROM for the originality check's byte runs.
    #[arg(long)]
    pub rom: Option<PathBuf>,
    /// Send stage guides made from your ROM (sheets.json's rom_derived)
    /// with the picture calls, and ask gp theme sheet for them. Off by
    /// default: a guide from a ROM is the original's layout.
    #[arg(long)]
    pub rom_guides: bool,
    /// The API's address.
    #[arg(long, default_value = rw::API)]
    pub api: String,
    /// The first wait between polls of a task, in milliseconds; it grows
    /// by half each poll to 15 seconds.
    #[arg(long, default_value_t = 2000, hide = true)]
    pub poll_ms: u64,
}

/// The whole prompt the pose editor set for a whole frame's call (`CELL`,
/// not a section or a box of it), when its record has one: a character's
/// pose's made of its character's words now and its own pose line.
fn pose_prompt(run: &Path, cell: &str) -> Option<String> {
    if cell.contains('#') {
        return None;
    }
    gp_mcp::pose::next_prompt(run, cell)
}

/// The cell an enhance call makes: `enhance:CELL`, or a section or a box
/// of it (`enhance:CELL#...`).
fn enhance_cell(id: &str) -> Option<&str> {
    let rest = id.strip_prefix("enhance:")?;
    Some(rest.split_once('#').map_or(rest, |(c, _)| c))
}

/// An enhance run's calls with the look-anchor rule applied (GitHub issue
/// 106: every pose of a theme was made again in one run, its look anchor
/// came out in another style, and every later call of the character would
/// have taken the new picture as `@look`). A look anchor is a pose other
/// poses take their look from ([`gp_mcp::pose::followers`]). A run of more
/// than one cell leaves each anchor's calls out and gives a line saying
/// why, in a dry run as in a paid one. A run of the anchor alone makes it
/// only with `anchor` (--anchor, or the pose editor's asked GENERATE), and
/// never for a `worker` (an agent's call that isn't the person's).
pub(crate) fn hold_anchors(
    calls: Vec<Call>,
    run: &Path,
    anchor: bool,
    worker: bool,
) -> Result<(Vec<Call>, Vec<String>)> {
    let cells: BTreeSet<&str> = calls.iter().filter_map(|c| enhance_cell(&c.id)).collect();
    let all = gp_mcp::pose::followers_all(run);
    let anchors: BTreeMap<String, Vec<String>> = cells
        .iter()
        .filter_map(|c| Some(((*c).to_owned(), all.get(*c)?.clone())))
        .collect();
    if anchors.is_empty() {
        return Ok((calls, Vec::new()));
    }
    let follow = |f: &[String]| {
        format!(
            "{} pose{} their look from it ({})",
            f.len(),
            if f.len() == 1 { " takes" } else { "s take" },
            f.join(", ")
        )
    };
    const WHY: &str = "it sends no @look itself, so only its words steer its style, and each of those poses would copy its new picture";
    if cells.len() == 1 {
        let (cell, f) = anchors.iter().next().expect("one anchor");
        if worker {
            bail!(
                "{cell} is a look anchor: {}; {WHY}. A worker's call never makes it again: the person does, in the pose editor or with `--only {cell} --anchor`",
                follow(f)
            );
        }
        if !anchor {
            bail!(
                "{cell} is a look anchor: {}; {WHY}. To make it again all the same, on its own, pass --anchor",
                follow(f)
            );
        }
        return Ok((calls, Vec::new()));
    }
    let said = anchors
        .iter()
        .map(|(cell, f)| {
            format!(
                "{cell}: left out, a look anchor: {}; {WHY}. A run of several poses never makes it again; the person makes it on its own (`--only {cell} --anchor`, or the pose editor)",
                follow(f)
            )
        })
        .collect();
    let calls = calls
        .into_iter()
        .filter(|c| enhance_cell(&c.id).is_none_or(|cell| !anchors.contains_key(cell)))
        .collect();
    Ok((calls, said))
}

/// Where an enhance run keeps its options for the pose editor.
pub fn enhance_args_path(run: &Path) -> PathBuf {
    gp_mcp::pose::real(&run.join("poses").join("enhance.json"))
}

/// For a run linked to its theme's source (GitHub issue 141), the game's
/// folder and the theme's folder in the games checkout the source is in:
/// GAME and GAME/themes/THEME of GAME/themes/THEME-src/pose-run. The run's
/// kept options name the folders of the machine that made them; a linked
/// run fits and cuts in the checkout it is linked to, so the page's copy of
/// the theme is no store of its own. None for a run not linked, or a
/// source not laid out so.
pub(crate) fn linked_folders(run: &Path) -> Option<(PathBuf, PathBuf)> {
    let src = gp_mcp::pose::linked_source(run)?;
    let src_dir = src.parent()?;
    let theme = src_dir.file_name()?.to_str()?.strip_suffix("-src")?;
    let themes = src_dir.parent()?;
    let game = themes.parent()?;
    let theme_dir = themes.join(theme);
    (themes.file_name()? == "themes" && theme_dir.join("theme").is_dir())
        .then(|| (game.to_path_buf(), theme_dir))
}

/// The run's kept options with a linked run's folders in place of those
/// they name ([`linked_folders`]).
pub(crate) fn in_linked_folders(run: &Path, mut a: GenerateArgs) -> GenerateArgs {
    if let Some((game, theme)) = linked_folders(run) {
        a.game = game;
        a.theme = Some(theme);
    }
    a
}

/// The options the run folder's last enhance run was made with, its
/// paths made whole, so gp serve can make one pose again from anywhere.
fn keep_enhance_args(
    a: &GenerateArgs,
    tdir: &Path,
    run: &Path,
    sheets: &Path,
    home: &Path,
) -> Result<()> {
    let whole = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_owned());
    let mut k = a.clone();
    k.game = whole(tdir);
    k.run = Some(whole(run));
    k.sheets = Some(whole(sheets));
    k.theme = a.theme.as_deref().map(whole);
    k.sheet = a.sheet.as_deref().map(whole);
    k.dry_run = false;
    k.replay = false;
    k.part_box = None;
    let f = enhance_args_path(run);
    if let Some(d) = f.parent() {
        fs::create_dir_all(d)?;
    }
    // In a theme's source the paths are written from the source, so the
    // file holds no one machine's folders (GitHub issue 276); a path in
    // the home is written `$GP_HOME/REST`.
    if let Some(src) = args_source(&f) {
        k = source_args_written(k, &whole(&src), &whole(home));
    }
    fs::write(&f, serde_json::to_string_pretty(&k)?)?;
    Ok(())
}

/// The token a source's kept options write for the home, read back as
/// this machine's `$GP_HOME`.
pub(crate) const HOME_TOKEN: &str = "$GP_HOME";

/// Options with whole paths as a theme source `src` keeps them: a path in
/// `home` as `$GP_HOME/REST`, any other from the source.
pub(crate) fn source_args_written(a: GenerateArgs, src: &Path, home: &Path) -> GenerateArgs {
    let whole = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_owned());
    args_paths(a, &|p| {
        let p = whole(p);
        match p.strip_prefix(home) {
            Ok(rest) => Path::new(HOME_TOKEN).join(rest),
            Err(_) => relative_to(src, &p),
        }
    })
}

/// A theme source's kept options with their paths made whole: a
/// `$GP_HOME/REST` in `home`, a relative one from `src` (its `../` too),
/// a whole one as it is. With no home a `$GP_HOME` path stays as written.
pub(crate) fn source_args_read(a: GenerateArgs, src: &Path, home: Option<&Path>) -> GenerateArgs {
    args_paths(a, &|p| match p.strip_prefix(HOME_TOKEN) {
        Ok(rest) => home.map_or_else(|| p.to_owned(), |h| h.join(rest)),
        Err(_) => from_base(src, p),
    })
}

/// The theme's source folder an enhance run's kept options are in
/// (THEME-src of THEME-src/pose-run/poses/enhance.json), or None for a
/// run folder in the home, whose options stay whole paths.
pub(crate) fn args_source(f: &Path) -> Option<PathBuf> {
    let run = f.parent()?.parent()?;
    let src = run.parent()?;
    (run.file_name()? == "pose-run" && src.file_name()?.to_str()?.ends_with("-src"))
        .then(|| src.to_path_buf())
}

/// `a` with each path it names (and each FILE of a TAG=FILE) put through
/// `to`.
pub(crate) fn args_paths(mut a: GenerateArgs, to: &dyn Fn(&Path) -> PathBuf) -> GenerateArgs {
    let one = |p: &mut PathBuf| *p = to(p);
    let opt = |p: &mut Option<PathBuf>| {
        if let Some(p) = p.as_mut() {
            *p = to(p);
        }
    };
    one(&mut a.game);
    for p in [
        &mut a.prompt,
        &mut a.pieces,
        &mut a.sheet,
        &mut a.theme,
        &mut a.sheets,
        &mut a.run,
        &mut a.rom,
    ] {
        opt(p);
    }
    // Only a FILE that is a path: `piece:ID` and `SCREEN@X,Y,W,H` stay.
    for list in [
        &mut a.with,
        &mut a.shape,
        &mut a.character,
        &mut a.face,
        &mut a.swap,
    ] {
        for kv in list.iter_mut() {
            if let Some((tag, file)) = kv.split_once('=')
                && (file.contains('/') || file.contains('\\'))
                && !file.starts_with("piece:")
            {
                *kv = format!("{tag}={}", to(Path::new(file)).display());
            }
        }
    }
    a
}

/// `p` from `base`, with `..` where it lies outside it; `p` itself when
/// it is relative already or shares no root with `base`.
pub(crate) fn relative_to(base: &Path, p: &Path) -> PathBuf {
    use std::path::Component;
    if !p.is_absolute() {
        return p.to_owned();
    }
    let b: Vec<Component> = base.components().collect();
    let q: Vec<Component> = p.components().collect();
    let same = b.iter().zip(&q).take_while(|(x, y)| x == y).count();
    // Only the root in common: another drive, nothing to walk from.
    if same <= 1 {
        return p.to_owned();
    }
    // `./` before a path inside `base`, so a TAG=FILE reads as a path.
    let mut out = PathBuf::from(if same == b.len() { "." } else { "" });
    for _ in same..b.len() {
        out.push("..");
    }
    for c in &q[same..] {
        out.push(c);
    }
    out
}

/// `p` read from `base`: a relative path joined to it and its `..` and `.`
/// taken out by their words, an absolute one (a file written before the
/// paths were relative) as it is.
pub(crate) fn from_base(base: &Path, p: &Path) -> PathBuf {
    use std::path::Component;
    if p.is_absolute() {
        return p.to_owned();
    }
    let mut out = PathBuf::new();
    for c in base.join(p).components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

/// What the pose editor shows of a frame enhance_calls made: its piece at
/// 4 pixels a game pixel (`poses/CELL/original.png`, in the run folder,
/// outside any repo, like the piece itself) and `poses/CELL/frame.json`,
/// its size in game pixels and where its result is pasted in the sheet.
pub fn keep_frame(
    run: &Path,
    cell: &str,
    piece: &Path,
    k: u32,
    paste: Option<&Paste>,
) -> Result<()> {
    let img = Rgba::load(piece).map_err(|e| anyhow!("{}: {e}", piece.display()))?;
    let k = k.max(1);
    let (gw, gh) = ((img.width / k).max(1), (img.height / k).max(1));
    let mut big = Rgba::new(gw * 4, gh * 4);
    for y in 0..gh * 4 {
        for x in 0..gw * 4 {
            let (sx, sy) = (
                (x * k / 4).min(img.width - 1),
                (y * k / 4).min(img.height - 1),
            );
            big.set(x, y, img.get(sx, sy));
        }
    }
    let d = run.join("poses").join(gp_mcp::pose::safe(cell));
    fs::create_dir_all(&d)?;
    fs::write(d.join("original.png"), big.png())?;
    let frame = gp_mcp::pose::frame_path(run, cell);
    if let Some(fd) = frame.parent() {
        fs::create_dir_all(fd)?;
    }
    fs::write(
        frame,
        serde_json::to_string_pretty(&json!({"size": [gw, gh], "paste": paste}))?,
    )?;
    Ok(())
}

/// What the run's last enhance run kept, the game's folder and the run's
/// sheets, for cutting `cell`'s original with no call. The error says in
/// words why none can be cut.
fn original_setup(run: &Path, cell: &str) -> Result<(GenerateArgs, PathBuf, Manifest), String> {
    let home = gp_evidence::Paths::from_env().ok().map(|p| p.home);
    original_setup_in(run, cell, home.as_deref())
}

/// [`original_setup`] with `home` the folder a source's `$GP_HOME` names.
/// The options are read as every reader reads them
/// (crate::theme_pose_editor::enhance_args_in): a source's `$GP_HOME` and
/// relative paths made whole, a linked run's folders put in.
fn original_setup_in(
    run: &Path,
    cell: &str,
    home: Option<&Path>,
) -> Result<(GenerateArgs, PathBuf, Manifest), String> {
    let f = enhance_args_path(run);
    let a: GenerateArgs = crate::theme_pose_editor::enhance_args_in(run, home)
        .ok()
        .ok_or_else(|| {
            format!(
                "{cell}: its original can't be cut yet. The run keeps no options of an enhance run ({}), which say the game and the theme the piece is cut through: make a first round of this theme with gp theme generate --enhance",
                f.display()
            )
        })?;
    let tdir = crate::theme_kit::template_dir(&a.game)
        .map_err(|e| format!("{cell}: its original can't be cut: {e:#}"))?;
    if !tdir.join("roms.toml").is_file() {
        return Err(format!(
            "{cell}: its original can't be cut. {} is no game played from the player's ROM (it has no roms.toml), so there is no original sprite to show",
            tdir.display()
        ));
    }
    let sheets = a.sheets.clone().unwrap_or_else(|| run.join("sheets"));
    let manifest = Manifest::read(&sheets, &a.quality).map_err(|e| {
        format!(
            "{cell}: its original can't be cut. The run's sheets ({}) can't be read: {e:#}",
            sheets.display()
        )
    })?;
    if !manifest.cells.contains_key(cell) {
        return Err(format!(
            "{cell}: its original can't be cut. The run's sheets ({}) have no cell of that name",
            gp_mcp::pose::real(&sheets.join("sheets.json")).display()
        ));
    }
    Ok((a, tdir, manifest))
}

/// The pose editor's original of a cell, made with no call (GitHub issue
/// 140: a pose never generated showed an empty frame). It is cut from
/// the cell of the run's sheets by the code a GENERATE plans its call
/// with ([`enhance_calls`], under the options the run's last enhance run
/// kept), in the colour bank `bank` when the pose has one (GitHub issue
/// 137), and kept by [`keep_frame`] where GENERATE keeps it. Nothing is
/// sent, and no line goes to the ledger or the plan. Like a GENERATE's
/// plan it also writes the cell's piece and outline in `RUN/pieces` and
/// the line of what made them (`poses/CELL.origs.jsonl`). The sheets are
/// read as they are: the kit's parts are not taken again, as a GENERATE
/// takes them first. The error says in words why no original can be made.
pub(crate) fn keep_original(run: &Path, cell: &str, bank: Option<u8>) -> Result<(), String> {
    let kept = gp_mcp::pose::original_path(run, cell);
    let before = fs::metadata(&kept).and_then(|m| m.modified()).ok();
    let (a, tdir, manifest) = original_setup(run, cell)?;
    let made = enhance_calls(
        &manifest,
        &[cell.to_owned()],
        &tdir,
        run,
        a.sheet.as_deref(),
        &a.enhance_model,
        &a.quality,
        a.theme.as_deref(),
        &a.leave_out,
        a.slices,
        a.rotate,
        a.gray,
        None,
        &BTreeMap::new(),
        None,
        None,
        a.silhouette,
        &a.character,
        true,
        &|_| Ok(bank),
    );
    let after = fs::metadata(&kept).and_then(|m| m.modified()).ok();
    if after.is_some() && (before.is_none() || after != before) {
        return Ok(());
    }
    // Why the piece was not cut, as the cutting said it: no ROM of the
    // game in this home, or no board sprite in the cell.
    let why = match made {
        Ok((_, said)) => said.join("; "),
        Err(e) => format!("{e:#}"),
    };
    Err(format!(
        "{cell}: its original could not be cut from the game{}{}",
        if why.is_empty() { "" } else { ": " },
        why.trim_start_matches(&format!("{cell}: "))
    ))
}

/// A cell's piece of the original in one colour bank (none: the colours
/// the game showed it in most), written to `out` and kept nowhere else:
/// what `gp theme pose sheet --banks` shows a person before any call, so
/// the characters the game draws with one set of sprite codes can be told
/// apart (GitHub issue 137). It is cut as a GENERATE cuts its piece.
pub(crate) fn cut_in_bank(
    run: &Path,
    cell: &str,
    bank: Option<u8>,
    out: &Path,
) -> Result<(), String> {
    let (a, tdir, manifest) = original_setup(run, cell)?;
    let (c, _, _) = &manifest.cells[cell];
    let leave: BTreeSet<String> = a.leave_out.iter().cloned().collect();
    let mut parts = piece_parts(c, &leave);
    if parts.iter().all(|p| !p.starts_with("sprite-")) {
        return Err(format!("{cell}: it has no board sprite to show"));
    }
    if let Some(k) = bank {
        parts = banked_parts(plain_parts(parts), k);
    }
    let view = match (a.theme.as_deref(), part_of(c)) {
        (Some(t), part) => Some(cut_rules_for(t, run, part).map_err(|e| format!("{cell}: {e:#}"))?),
        (None, Some(_)) => return Err(format!("{cell}: {NO_THEME_FOR_A_PART}")),
        (None, None) => None,
    };
    let o = look_piece(
        &tdir,
        &parts,
        a.sheet.as_deref(),
        view.as_ref().map(|v| v.0.as_path()),
        (!c.parts.is_empty()).then_some(c.size),
        out,
    )
    .map_err(|e| format!("{cell}: {e:#}"))?;
    if !o.status.success() {
        return Err(format!(
            "{cell}: its original could not be cut from the game: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        ));
    }
    Ok(())
}

/// A piece's parts in the colour bank `bank`: each board sprite's name
/// that names no bank yet takes it (`sprite-NAME@X,Y` is
/// `sprite-NAME@BANK@X,Y`), as `gp theme fit --bank` names the pictures
/// it writes. A part of another kind, and one already in a bank, stays.
pub fn banked_parts(parts: Vec<String>, bank: u8) -> Vec<String> {
    parts
        .into_iter()
        .map(|p| {
            let (name, at) = match p.rsplit_once('@') {
                Some((n, at)) if at.contains(',') => (n.to_owned(), Some(at.to_owned())),
                _ => (p.clone(), None),
            };
            if !name.starts_with("sprite-") || gp_look::board::split_banked(&name).is_some() {
                return p;
            }
            match at {
                Some(at) => format!("{name}@{bank}@{at}"),
                None => format!("{name}@{bank}"),
            }
        })
        .collect()
}

/// A piece's parts with no colour bank: each board sprite's name in a
/// bank loses it (`sprite-NAME@BANK@X,Y` is `sprite-NAME@X,Y`), so a cell
/// of one bank can be shown in another.
pub(crate) fn plain_parts(parts: Vec<String>) -> Vec<String> {
    parts
        .into_iter()
        .map(|p| {
            let (name, at) = match p.rsplit_once('@') {
                Some((n, at)) if at.contains(',') => (n.to_owned(), Some(at.to_owned())),
                _ => (p.clone(), None),
            };
            match (gp_look::board::split_banked(&name), at) {
                (Some((base, _)), Some(at)) => format!("{base}@{at}"),
                (Some((base, _)), None) => base.to_owned(),
                (None, _) => p,
            }
        })
        .collect()
}

/// `gp theme look piece` of `parts` into `out`, as a child of this gp.
fn look_piece(
    game: &Path,
    parts: &[String],
    sheet: Option<&Path>,
    theme: Option<&Path>,
    least: Option<[u32; 2]>,
    out: &Path,
) -> Result<std::process::Output> {
    Ok(gp()?
        .args(["theme", "look", "piece", "--game"])
        .arg(game)
        .args(parts)
        .args(
            sheet
                .iter()
                .flat_map(|d| [std::ffi::OsStr::new("--sheet"), d.as_os_str()]),
        )
        .args(
            theme
                .iter()
                .flat_map(|d| [std::ffi::OsStr::new("--theme"), d.as_os_str()]),
        )
        .args(
            least
                .map(|s| ["--least".to_owned(), format!("{}x{}", s[0], s[1])])
                .into_iter()
                .flatten(),
        )
        .arg("-o")
        .arg(out)
        .output()?)
}

/// Where a reference image comes from.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// Another call's result.
    Call(String),
    /// A file of the sheets folder (a grid, a guide).
    File(PathBuf),
}

/// A reference picture's bytes kept in the run by their sha256
/// (`RUN/kept/SHA.png`), once; the path, or None when it can't be read.
fn keep_ref(run: &Path, f: &Path, sha: &str) -> Option<PathBuf> {
    if sha.is_empty() {
        return None;
    }
    let dir = run.join("kept");
    let to = dir.join(format!("{sha}.png"));
    if !to.is_file() {
        fs::create_dir_all(&dir).ok()?;
        fs::copy(f, &to).ok()?;
    }
    Some(to)
}

/// The rest of what a pose's call sent, for its candidate's line (GitHub
/// issue 114): the model's settings (its ratio, quality and background as
/// the request had them, and the result's size), each reference by its
/// bytes' sha256 with what it was, the versions of the layers the prompt
/// was composed from (`try_layer`: the layer whose draft it was composed
/// with), the pose's figure box, and the call's key and task in the ledger.
pub(crate) fn sent_with(
    run: &Path,
    cell: &str,
    c: &Call,
    try_layer: Option<&str>,
    key: &str,
    task: &str,
) -> gp_mcp::pose::Sent {
    let mut settings = BTreeMap::new();
    settings.insert("ratio".to_owned(), c.ratio.clone());
    if let Some(q) = &c.quality {
        settings.insert("quality".to_owned(), q.clone());
    }
    if let Some(b) = &c.background {
        settings.insert("background".to_owned(), b.clone());
    }
    if let Some((w, h)) = png_size(&c.out) {
        settings.insert("size".to_owned(), format!("{w}x{h}"));
    }
    if let Some(seed) = c.seed.filter(|_| seeded(&c.model)) {
        settings.insert("seed".to_owned(), seed.to_string());
    }
    let figure_box = gp_mcp::pose::read(run, cell).and_then(|r| r.figure_box);
    let references = c
        .refs
        .iter()
        .filter_map(|(tag, s)| match s {
            Source::File(f) => {
                let sha = fs::read(f)
                    .map(|b| {
                        use sha2::Digest as _;
                        hex::encode(sha2::Sha256::digest(&b))
                    })
                    .unwrap_or_default();
                Some(gp_mcp::pose::sent_ref(run, cell, tag, f, &sha, figure_box))
            }
            Source::Call(_) => None,
        })
        .collect();
    let tags: Vec<String> = c.refs.iter().map(|(t, _)| t.clone()).collect();
    let (layers, own) = match gp_mcp::layers::made_from(run, cell, &tags, try_layer, &c.prompt) {
        Some((l, p)) => (l, Some(p)),
        None => (Vec::new(), None),
    };
    gp_mcp::pose::Sent {
        settings,
        references,
        layers,
        own,
        call: key.to_owned(),
        task: task.to_owned(),
        figure_box,
        attempt: 0,
        origin: String::new(),
    }
}

/// A cell's call made again from its record (`CELL.enhanced.json` beside
/// its result): the recorded prompt, model, ratio and quality, and each
/// recorded reference by its bytes, from the run's kept copy, else the
/// recorded file when its sha256 still matches (kept then). Refused when
/// the record is missing or a reference's bytes are gone.
fn replay_call(c: &mut Call, run: &Path) -> Result<()> {
    let rec_path = c.out.with_extension("json");
    let rec: Value = serde_json::from_str(
        &fs::read_to_string(&rec_path)
            .with_context(|| format!("{}: no record to replay ({})", c.id, rec_path.display()))?,
    )?;
    let s = |k: &str| rec.get(k).and_then(Value::as_str).map(str::to_owned);
    c.prompt = s("prompt").ok_or_else(|| anyhow!("{}: its record has no prompt", c.id))?;
    c.model = s("model").ok_or_else(|| anyhow!("{}: its record has no model", c.id))?;
    c.ratio = s("ratio").ok_or_else(|| anyhow!("{}: its record has no ratio", c.id))?;
    c.quality = s("quality");
    c.background = (c.model == "gpt_image_2").then(|| "opaque".into());
    let mut refs = Vec::new();
    for r in rec
        .get("references")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let tag = r
            .get("tag")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let sha = r
            .get("sha256")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let hash = |f: &Path| {
            fs::read(f).ok().map(|b| {
                use sha2::Digest as _;
                hex::encode(sha2::Sha256::digest(&b))
            })
        };
        let kept = run.join("kept").join(format!("{sha}.png"));
        let file = if kept.is_file() && hash(&kept).as_deref() == Some(sha.as_str()) {
            kept
        } else {
            let f = PathBuf::from(r.get("file").and_then(Value::as_str).unwrap_or_default());
            // The original's piece drawn again by its recorded command, at
            // each scale in turn and turned as recorded, until its bytes are
            // the recorded ones (a default changed since: the piece size).
            if hash(&f).as_deref() != Some(sha.as_str())
                && tag == "orig"
                && let Some(cmd) = rec.get("piece").and_then(Value::as_str)
            {
                let rotate = rec.get("rotate").and_then(Value::as_u64).unwrap_or(0) as u32;
                let args: Vec<&str> = cmd.split_whitespace().skip(1).collect();
                let tmp = run.join("kept").join(format!("{sha}.try.png"));
                fs::create_dir_all(run.join("kept"))?;
                for k in 1..=8u32 {
                    let o = gp()?
                        .args(&args)
                        .args(["--scale", &k.to_string(), "-o"])
                        .arg(&tmp)
                        .output()?;
                    if !o.status.success() {
                        continue;
                    }
                    if rotate != 0
                        && let Ok(img) = Rgba::load(&tmp)
                    {
                        fs::write(&tmp, turn(&img, rotate).png())?;
                    }
                    if hash(&tmp).as_deref() == Some(sha.as_str()) {
                        fs::rename(&tmp, &kept)?;
                        break;
                    }
                }
                let _ = fs::remove_file(&tmp);
            }
            if kept.is_file() && hash(&kept).as_deref() == Some(sha.as_str()) {
                kept.clone()
            } else if hash(&f).as_deref() != Some(sha.as_str()) {
                bail!(
                    "{}: its reference @{tag} ({}) isn't the picture it was made with (sha256 {sha}) and no kept copy is in {}; it can't be made again exactly",
                    c.id,
                    f.display(),
                    run.join("kept").display()
                );
            } else {
                keep_ref(run, &f, &sha).unwrap_or(f)
            }
        };
        refs.push((tag, Source::File(file)));
    }
    c.refs = refs;
    c.credits = rw::credits(&c.model, &c.ratio, c.quality.as_deref(), 1).unwrap_or(c.credits);
    Ok(())
}

/// Whether a model takes a seed in its call: Runway's gen4_image models
/// do. Any other answers 400 "Unrecognized key" to a field it has not
/// got, as gpt_image's own settings showed on 2026-12-03.
pub(crate) fn seeded(model: &str) -> bool {
    model.starts_with("gen4_image")
}

/// A new seed for a call on a model that takes one, from the clock, the
/// process and a count, in the service's range (0 to 2^32 - 1). gp picks
/// it rather than the service so the candidate can keep it, and a
/// regenerate sends it again (GitHub issue 287).
pub(crate) fn pick_seed() -> u64 {
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let h = blake3::hash(format!("{now}/{}/{n}", std::process::id()).as_bytes());
    u64::from(u32::from_le_bytes(
        h.as_bytes()[..4].try_into().unwrap_or_default(),
    ))
}

/// `seed`, or a new one on a model that takes a seed; None on one that
/// takes none.
pub(crate) fn seed_for(model: &str, seed: Option<u64>) -> Option<u64> {
    if !seeded(model) {
        return seed;
    }
    Some(seed.unwrap_or_else(pick_seed))
}

/// One call to make.
#[derive(Debug, Clone, Serialize)]
pub struct Call {
    pub id: String,
    /// style-board, turnaround, sheet, picture or cell.
    pub kind: String,
    pub model: String,
    pub ratio: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quality: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    pub prompt: String,
    /// The seed to send, on a model that takes one ([`seeded`]): a
    /// regenerate's, from the record (GitHub issue 179), else one gp
    /// picked ([`seed_for`]; GitHub issue 287). None sends none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    pub refs: Vec<(String, Source)>,
    /// Where the result goes (the entry's `out` in the sheets folder).
    pub out: PathBuf,
    /// A cell's result is pasted into its sheet's filled grid.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paste: Option<Paste>,
    pub credits: u32,
    pub slots: Vec<String>,
    pub cells: Vec<String>,
}

/// Where a single cell's picture goes: its sheet's `out`, at the cell's
/// `rect` in a grid of `grid` pixels.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Paste {
    pub sheet: PathBuf,
    pub rect: [u32; 4],
    pub grid: [u32; 2],
    /// The whole cell, cleared before the paste when the picture goes into
    /// a part of it (its body box), so no earlier result is left beside it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clear: Option<[u32; 4]>,
    /// Where the result's figure goes in the grid, `[x, y, w, h]`: its
    /// solid pixels' box is stretched to this (the original's figure in
    /// the piece), whatever margin the model left around it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fit_to: Option<[u32; 4]>,
    /// `fit_to` is the pose's own figure box (gp_mcp::pose's `figure_box`,
    /// set by the person), so the result's figure is fitted onto it even
    /// when the result has the piece's own shape.
    #[serde(default, skip_serializing_if = "is_false")]
    pub figure: bool,
    /// The colour of the ground the pose was sent on, when its character
    /// keeps one that is not magenta (`gp_mcp::layers::ground_of`): the
    /// paste clears that ground, wherever the picture has it
    /// (`theme_fit::clear_ground`). [`paste_of`] reads it from the
    /// character each time, whatever the pose's frame kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ground: Option<[u8; 3]>,
    /// The character's own colours, those of the originals of his poses
    /// (`theme_fit::own_colours`): a pocket of the ground the model lit or
    /// shaded is cleared by the ground's hue only when they are all far
    /// from it (GitHub issue 237). [`paste_of`] reads them each time.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own: Vec<[u8; 3]>,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_false(b: &bool) -> bool {
    !*b
}

/// A pose's figure box, `[x, y, w, h]` in its original's pixels (`orig`,
/// the original's size), as a box of the sheet's grid: the piece covers
/// the paste's `rect`, so each edge is the same share of it.
fn box_in_rect(rect: [u32; 4], orig: [u32; 2], b: [u32; 4]) -> [u32; 4] {
    let at = |v: u32, of: u32, side: u32| {
        (f64::from(v) / f64::from(of.max(1)) * f64::from(side)).round() as u32
    };
    let (x0, x1) = (
        at(b[0], orig[0], rect[2]),
        at(b[0] + b[2], orig[0], rect[2]),
    );
    let (y0, y1) = (
        at(b[1], orig[1], rect[3]),
        at(b[1] + b[3], orig[1], rect[3]),
    );
    [
        rect[0] + x0,
        rect[1] + y0,
        (x1 - x0).max(1),
        (y1 - y0).max(1),
    ]
}

/// Where a pose's result is pasted: what `gp theme generate --enhance` kept
/// for it (`poses/CELL/frame.json`'s `paste`), and, when the pose's record
/// has a figure box, the result's figure fitted onto that box. The record
/// is read each time, so APPROVE of a candidate made before the box was
/// set uses it with no new call, and a box cleared is the kept paste
/// again. None when no frame is kept.
pub fn paste_of(run: &Path, cell: &str) -> Option<Paste> {
    let frame: Value =
        serde_json::from_str(&fs::read_to_string(gp_mcp::pose::frame_path(run, cell)).ok()?)
            .ok()?;
    let mut p: Paste = serde_json::from_value(frame["paste"].clone()).ok()?;
    if let (Some(b), Some(orig)) = (
        gp_mcp::pose::read(run, cell).and_then(|r| r.figure_box),
        gp_mcp::pose::original_size(run, cell),
    ) {
        p.fit_to = Some(box_in_rect(p.rect, orig, b));
        p.figure = true;
    }
    p.ground = gp_mcp::layers::ground_of(run, cell);
    p.own = crate::theme_fit::own_colours(run, cell);
    Some(p)
}

impl Call {
    /// The calls this one needs first.
    fn after(&self) -> Vec<String> {
        self.refs
            .iter()
            .filter_map(|(_, s)| match s {
                Source::Call(c) => Some(c.clone()),
                Source::File(_) => None,
            })
            .collect()
    }

    /// The request's identity: what is sent, with a call's reference as
    /// that call's key.
    fn hash(&self, keys: &BTreeMap<String, String>) -> String {
        let mut h = blake3::Hasher::new();
        for p in [&self.model, &self.ratio, &self.prompt] {
            h.update(p.as_bytes());
            h.update(&[0]);
        }
        h.update(self.quality.as_deref().unwrap_or("").as_bytes());
        h.update(self.background.as_deref().unwrap_or("").as_bytes());
        for (tag, s) in &self.refs {
            h.update(tag.as_bytes());
            match s {
                Source::Call(c) => h.update(keys.get(c).map_or("", String::as_str).as_bytes()),
                Source::File(f) => h.update(fs::read(f).unwrap_or_default().as_slice()),
            };
        }
        h.finalize().to_hex()[..16].to_owned()
    }
}

/// A cell of a sheet, as sheets.json (`gp-sheets 1`) gives it.
#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Cell {
    pub cell: String,
    pub slot: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub frame_names: Vec<String>,
    /// The cell's inside in the grid, `[x, y, w, h]`.
    #[serde(default)]
    pub rect: [u32; 4],
    #[serde(default)]
    pub pose: String,
    /// The game pictures each of its frames draws (board sprites by name).
    #[serde(default)]
    pub pictures: Vec<Vec<String>>,
    /// A whole figure's parts at their places (feature
    /// `sprite.board.figures`).
    #[serde(default)]
    pub parts: Vec<crate::theme_board_kit::FigurePart>,
    /// The cell's picture size in the game's pixels (a figure's whole).
    #[serde(default)]
    pub size: [u32; 2],
    /// Where the original's body sits in the cell, `[x, y, w, h]` in the
    /// grid: what `gp theme fit` cuts the picture from.
    #[serde(default)]
    pub body: Option<[u32; 4]>,
    /// The slot's cast member it shows (the words file's `[[art.cast]]`
    /// name), whose approved picture `--enhance` sends with it.
    #[serde(default)]
    pub member: Option<String>,
    /// Set when the kit had no pose words for it as the sheets were
    /// written: `pose` is only its frame's name or code.
    #[serde(default)]
    pub unworded: bool,
    /// For a cell that is a part of its picture (`gp theme pose part`):
    /// the boxes of the picture that are the cell's, each `[x0, y0, x1,
    /// y1]` in the game's pixels with both corners inside, as a cut
    /// rule's `box=`. Its piece is the picture with all else cleared.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub only: Vec<[u32; 4]>,
}

/// The manifest format this reads (docs/theme-kit.md, "sheets.json").
pub const SHEETS_FORMAT: &str = "gp-sheets 1";

/// What `gp theme sheet` wrote, read as calls: the refs in order (a ref
/// with `image` is the card's own picture, made by no call), the sheets
/// (each with its grid as `@grid` and its refs), then the pictures (with
/// `@guide`). A ref is tagged by its id with `-` as `_`.
#[derive(Debug, Clone, Default)]
pub struct Manifest {
    pub calls: Vec<Call>,
    /// Each cell, its sheet's call id and its grid's size.
    pub cells: BTreeMap<String, (Cell, String, [u32; 2])>,
    /// Slots drawn in code, with why.
    pub code: Vec<(String, String)>,
    /// Refs the style card already has: id -> picture.
    pub given: BTreeMap<String, PathBuf>,
    /// The calls whose prompt file could not be read, each with why. Such
    /// a call's prompt is empty here, and [`Manifest::need`] refuses a run
    /// that would make it. A run folder made from a theme's source holds
    /// sheets.json and none of the prompt files `gp theme sheet` wrote
    /// beside it, and an enhance call of a cell sends none of them
    /// (GitHub issue 129).
    pub unread: BTreeMap<String, String>,
}

fn s(v: &Value, k: &str) -> Option<String> {
    v.get(k).and_then(Value::as_str).map(str::to_owned)
}

fn list(v: &Value, k: &str) -> Vec<String> {
    v.get(k)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn safe(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// A ref's tag in prompts: its id with `-` as `_`.
pub fn tag(id: &str) -> String {
    id.replace('-', "_")
}

fn read_prompt(dir: &Path, file: &str) -> Result<String> {
    let p = dir.join(file);
    Ok(fs::read_to_string(&p)
        .with_context(|| format!("reading {}", p.display()))?
        .trim()
        .to_owned())
}

/// PNG width and height from its header.
pub(crate) fn png_size(f: &Path) -> Option<(u32, u32)> {
    let b = fs::read(f).ok()?;
    if b.len() < 24 || &b[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let w = u32::from_be_bytes(b[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(b[20..24].try_into().ok()?);
    Some((w, h))
}

impl Manifest {
    pub fn read(dir: &Path, quality: &str) -> Result<Self> {
        let file = gp_mcp::pose::real(&dir.join("sheets.json"));
        let v: Value = serde_json::from_str(
            &gp_theme_records::sheets::read_text(&file).map_err(|e| anyhow!("reading {e}"))?,
        )
        .with_context(|| format!("{}", file.display()))?;
        let format = v["format"].as_str().unwrap_or("");
        if format != SHEETS_FORMAT {
            bail!(
                "{}: format `{format}`, and this gp reads `{SHEETS_FORMAT}`",
                file.display()
            );
        }
        let arr = |k: &str| {
            v.get(k)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        let mut m = Manifest::default();
        // A call's prompt, or none with why kept under the call's id.
        let prompt_of = |m: &mut Manifest, call: &str, file: &str| match read_prompt(dir, file) {
            Ok(p) => p,
            Err(e) => {
                m.unread.insert(call.to_owned(), format!("{e:#}"));
                String::new()
            }
        };
        let q = |model: &str| (model == "gpt_image_2").then(|| quality.to_owned());
        // A ref named in `refs` -> where its picture comes from.
        let source = |m: &Manifest, id: &str| match m.given.get(id) {
            Some(p) => Source::File(p.clone()),
            None => Source::Call(format!("ref:{id}")),
        };
        for r in arr("refs") {
            let id = s(&r, "id").ok_or_else(|| anyhow!("a ref in sheets.json has no id"))?;
            if let Some(img) = s(&r, "image") {
                m.given.insert(id, PathBuf::from(img));
                continue;
            }
            let model = s(&r, "model").unwrap_or_else(|| "gen4_image".into());
            let refs = list(&r, "refs")
                .iter()
                .map(|t| (tag(t), source(&m, t)))
                .collect();
            let call = format!("ref:{id}");
            let prompt = prompt_of(&mut m, &call, &s(&r, "prompt_file").unwrap_or_default());
            m.calls.push(Call {
                id: call,
                kind: s(&r, "kind").unwrap_or_else(|| "turnaround".into()),
                quality: q(&model),
                background: None,
                prompt,
                seed: None,
                refs,
                out: dir.join(s(&r, "out").unwrap_or_else(|| format!("refs/{id}.png"))),
                paste: None,
                credits: 0,
                slots: list(&r, "slots"),
                cells: Vec::new(),
                ratio: s(&r, "ratio").unwrap_or_else(|| "1920:1080".into()),
                model,
            });
        }
        for sh in arr("sheets") {
            let id = s(&sh, "id").ok_or_else(|| anyhow!("a sheet in sheets.json has no id"))?;
            let image = dir.join(s(&sh, "image").unwrap_or_else(|| format!("{id}.png")));
            let model = s(&sh, "model").unwrap_or_else(|| "gpt_image_2".into());
            let size: [u32; 2] = serde_json::from_value(sh["size"].clone())
                .ok()
                .or_else(|| png_size(&image).map(|(w, h)| [w, h]))
                .unwrap_or([1024, 1024]);
            let ratio =
                s(&sh, "ratio").unwrap_or_else(|| rw::nearest_ratio(&model, size[0], size[1]));
            let pfile = sh["prompts"][model.as_str()]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| anyhow!("{id}: no prompt for {model} in sheets.json"))?;
            let cells: Vec<Cell> = serde_json::from_value(sh["cells"].clone())
                .with_context(|| format!("the cells of {id} in sheets.json"))?;
            let call = format!("sheet:{id}");
            let mut slots: Vec<String> = cells.iter().map(|c| c.slot.clone()).collect();
            slots.dedup();
            let mut refs: Vec<(String, Source)> = vec![("grid".into(), Source::File(image))];
            refs.extend(list(&sh, "refs").iter().map(|t| (tag(t), source(&m, t))));
            for c in &cells {
                m.cells
                    .insert(c.cell.clone(), (c.clone(), call.clone(), size));
            }
            let prompt = prompt_of(&mut m, &call, &pfile);
            m.calls.push(Call {
                id: call,
                kind: "sheet".into(),
                quality: q(&model),
                background: (model == "gpt_image_2").then(|| "opaque".into()),
                prompt,
                seed: None,
                refs,
                out: dir.join(s(&sh, "out").unwrap_or_else(|| format!("{id}.out.png"))),
                paste: None,
                credits: 0,
                cells: cells.iter().map(|c| c.cell.clone()).collect(),
                slots,
                model,
                ratio,
            });
        }
        for p in arr("pictures") {
            let slot =
                s(&p, "slot").ok_or_else(|| anyhow!("a picture in sheets.json names no slot"))?;
            let id = s(&p, "id").unwrap_or_else(|| slot.clone());
            let model = s(&p, "model").unwrap_or_else(|| "gen4_image".into());
            let guide = s(&p, "guide").map(|g| dir.join(g));
            let mut refs = Vec::new();
            for t in list(&p, "refs") {
                if t == "guide" {
                    match &guide {
                        Some(g) => refs.push(("guide".to_owned(), Source::File(g.clone()))),
                        None => bail!("{id}: refers to a guide sheets.json doesn't give"),
                    }
                } else {
                    refs.push((tag(&t), source(&m, &t)));
                }
            }
            let call = format!("picture:{id}");
            let prompt = prompt_of(&mut m, &call, &s(&p, "prompt_file").unwrap_or_default());
            m.calls.push(Call {
                id: call,
                kind: "picture".into(),
                quality: q(&model),
                background: None,
                prompt,
                seed: None,
                refs,
                out: dir.join(s(&p, "out").unwrap_or_else(|| format!("pictures/{id}.out.png"))),
                paste: None,
                credits: 0,
                slots: vec![slot],
                cells: Vec::new(),
                ratio: s(&p, "ratio").unwrap_or_else(|| "1440:1080".into()),
                model,
            });
        }
        for c in arr("code") {
            m.code.push((
                s(&c, "slot").unwrap_or_default(),
                s(&c, "why").unwrap_or_default(),
            ));
        }
        for c in &mut m.calls {
            c.credits = rw::credits(&c.model, &c.ratio, c.quality.as_deref(), 1)?;
        }
        Ok(m)
    }

    /// Refuses a run that would make a call whose prompt file could not be
    /// read, with the reading's own error: the first such call of `calls`.
    /// A retry round's call (`ID#rN`) is its call's.
    pub fn need<'a>(&self, calls: impl IntoIterator<Item = &'a Call>) -> Result<()> {
        for c in calls {
            let id = c.id.split("#r").next().unwrap_or(&c.id);
            if let Some(why) = self.unread.get(id) {
                bail!("{}: {why}", c.id);
            }
        }
        Ok(())
    }

    /// A single-cell call for a cell, in round `round`, on
    /// gen4_image_turbo with its sheet's refs (at most 3, the grid left
    /// out), its result pasted into the sheet's filled grid.
    pub fn cell_call(&self, cell: &str, round: u32) -> Option<Call> {
        let (c, sheet, grid) = self.cells.get(cell)?;
        let sheet = self.calls.iter().find(|x| &x.id == sheet)?;
        let refs: Vec<(String, Source)> = sheet
            .refs
            .iter()
            .filter(|(t, _)| t != "grid")
            .take(3)
            .cloned()
            .collect();
        let tags: Vec<String> = refs.iter().map(|(t, _)| format!("@{t}")).collect();
        let prompt = format!(
            "One original game sprite: {}, {}, drawn like {}. The whole figure, centered, standing on the bottom edge, flat colors, a dark outline and at most three tones, on a flat magenta (#FF00FF) background. No text, no border.",
            if c.label.is_empty() {
                "a figure"
            } else {
                &c.label
            },
            if c.pose.is_empty() {
                "standing"
            } else {
                &c.pose
            },
            if tags.is_empty() {
                "the references".to_owned()
            } else {
                tags.join(" and ")
            }
        );
        let dir = sheet
            .out
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        Some(Call {
            id: if round == 0 {
                format!("cell:{cell}")
            } else {
                format!("cell:{cell}#r{round}")
            },
            kind: "cell".into(),
            model: "gen4_image_turbo".into(),
            ratio: "1024:1024".into(),
            quality: None,
            background: None,
            prompt,
            seed: None,
            refs,
            out: dir
                .join("cells")
                .join(format!("{}.r{round}.png", safe(cell))),
            paste: Some(Paste {
                sheet: sheet.out.clone(),
                rect: c.rect,
                grid: *grid,
                clear: None,
                fit_to: None,
                figure: false,
                ground: None,
                own: Vec::new(),
            }),
            credits: 2,
            slots: vec![c.slot.clone()],
            cells: vec![c.cell.clone()],
        })
    }
}

/// Pastes a cell's picture into its sheet's filled grid: scaled to fit
/// the cell's rect (the grid scaled to the filled grid's size), standing
/// on the rect's bottom, centered, on the key color.
/// The empty grid a filled sheet starts from (`sheet-01.png` beside
/// `sheet-01.out.png`).
fn grid_of(p: &Paste) -> String {
    p.sheet.to_string_lossy().replace(".out.png", ".png")
}

/// Whether the run folder has neither the filled sheet a paste goes into
/// nor the grid that sheet starts from. A run folder made from a theme's
/// source holds sheets.json and no sheet (GitHub issue 129).
pub fn no_sheet(p: &Paste) -> bool {
    !p.sheet.is_file() && !Path::new(&grid_of(p)).is_file()
}

/// Why an enhance call's result goes into no sheet, when the run folder
/// has none for it ([`no_sheet`]). The result is the pose's candidate all
/// the same. A paste that failed there failed the call after it was paid,
/// and the pose got no candidate. None for any other call, and where
/// either file is there: those paste as ever.
fn unpasted(c: &Call, p: &Paste) -> Option<String> {
    (c.id.starts_with("enhance:") && no_sheet(p)).then(|| {
        format!(
            "{}: pasted into no sheet: this run folder has neither {} nor its grid {}. gp theme sheet writes the grids, and gp theme fit reads the sheets",
            c.id,
            p.sheet.display(),
            grid_of(p)
        )
    })
}

pub fn paste(cell: &Path, p: &Paste) -> Result<()> {
    // Calls made side by side (gp theme pose make runs four at a time)
    // paste into the same sheet: each loads it, sets its cell and saves it,
    // so without a lock one's save drops another's cell, and fit later
    // takes the empty grid for that pose (2026-12-04: ES03 fitted as the
    // grid's grey disc). One lock file a sheet, beside it, held to the save.
    let lock_path = p.sheet.with_extension("png.lock");
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)
        .with_context(|| format!("opening {}", lock_path.display()))?;
    lock.lock()
        .with_context(|| format!("locking {}", lock_path.display()))?;
    paste_locked(cell, p)
}

fn paste_locked(cell: &Path, p: &Paste) -> Result<()> {
    // A sheet no grid call filled yet starts from its empty grid
    // (`sheet-01.png` beside `sheet-01.out.png`).
    if !p.sheet.is_file() {
        let grid = grid_of(p);
        fs::copy(&grid, &p.sheet)
            .with_context(|| format!("starting {} from {grid}", p.sheet.display()))?;
    }
    let mut sheet = Rgba::load(&p.sheet).map_err(|e| anyhow!("{}: {e}", p.sheet.display()))?;
    // The result's own ground cut away first, so only the figure goes into
    // the cell: the ground the pose was sent on (magenta when the paste
    // names none), in the shade the model painted it, by a flood from the
    // edges and in the pockets the figure shuts in (under a hat brim,
    // between an arm and the body). Until 2026-12-08 the pockets were
    // cleared by hue, every pixel of strong red and blue over a weak green
    // wherever it was, whatever the ground: that took the lighter skin of a
    // pink-purple figure sent on green (GitHub issue 237: 33,360 pixels of
    // one pick) and the pinks of figures on magenta, and left the green
    // pockets where they were.
    let raw = Rgba::load(cell).map_err(|e| anyhow!("{}: {e}", cell.display()))?;
    let sent = p.ground.unwrap_or(gp_mcp::layers::GROUNDS[0].1);
    let cleared = crate::theme_fit::clear_ground(&raw, Some(sent), &p.own);
    let mut img = cleared.img;
    // The soft edge the model paints between the figure and its ground, a
    // mix of the two (owner 2026-11-30: white and pink specks along the
    // sprites' outlines): cleared at the result's own size, before the
    // shrink picks one of those pixels for a sprite's edge.
    if let Some(bg) = cleared
        .ground
        .or_else(|| crate::theme_fit::edge_color(&raw))
    {
        crate::theme_ops::strip_rim(&mut img, bg);
    }
    let sx = f64::from(sheet.width) / f64::from(p.grid[0].max(1));
    let sy = f64::from(sheet.height) / f64::from(p.grid[1].max(1));
    let [x, y, w, h] = p.rect;
    let (rx, ry) = ((f64::from(x) * sx) as u32, (f64::from(y) * sy) as u32);
    let (rw_, rh) = (
        ((f64::from(w) * sx) as u32).max(1),
        ((f64::from(h) * sy) as u32).max(1),
    );
    let k = (f64::from(rw_) / f64::from(img.width.max(1)))
        .min(f64::from(rh) / f64::from(img.height.max(1)));
    let (iw, ih) = (
        ((f64::from(img.width) * k) as u32).max(1),
        ((f64::from(img.height) * k) as u32).max(1),
    );
    // Shrunk by area averaging, as fit shrinks (owner 2026-11-30, of the
    // two beside each other: the averaged ones "do look cleaned up"). The
    // nearest pixel took one of every few of the model's pixels, which
    // left dotted outlines and specks along a sprite's edges.
    let small = crate::theme_fit::area_scale(&img, iw, ih);
    let [cx, cy, cw, ch] = p.clear.unwrap_or(p.rect);
    let (cx, cy) = ((f64::from(cx) * sx) as u32, (f64::from(cy) * sy) as u32);
    let (cw, ch) = (
        ((f64::from(cw) * sx) as u32).max(1),
        ((f64::from(ch) * sy) as u32).max(1),
    );
    for yy in 0..ch {
        for xx in 0..cw {
            if cx + xx < sheet.width && cy + yy < sheet.height {
                sheet.set(cx + xx, cy + yy, [255, 0, 255, 255]);
            }
        }
    }
    for yy in 0..rh {
        for xx in 0..rw_ {
            sheet.set(rx + xx, ry + yy, [255, 0, 255, 255]);
        }
    }
    // A result in the piece's own shape (sent unpadded, at the model's auto
    // size) lines up with the piece point for point, the figure where the
    // model stood it on @orig and @outline: the whole frame onto the
    // piece's place, keeping that placement (owner 2026-11-29: centring the
    // figure's box moved the bartender's back and head out of his sprites on
    // the get-ready screen).
    let (cw0, ch0) = (Rgba::load(cell).ok().map(|i| (i.width, i.height))).unwrap_or((0, 0));
    let same_shape = ch0 > 0
        && h > 0
        && ((f64::from(cw0) / f64::from(ch0)) / (f64::from(w) / f64::from(h)) - 1.0).abs() < 0.03;
    // The result's figure (its solid pixels' box) onto the original's
    // figure's place, when the piece said where that is. A pose with a
    // figure box of its own is fitted so whatever the result's shape: its
    // original holds something the game draws itself, so the model's
    // placement of the figure is not held by the piece (GitHub issue 109:
    // over nine tries its bottom edge drifted by up to 5% of the frame).
    if let Some([fx, fy, fw, fh]) = p.fit_to.filter(|_| !same_shape || p.figure) {
        // One scale both ways, so the figure keeps its proportions
        // (owner 2026-11-29: stretched to the box, he looked squashed
        // or pulled), standing on the box's bottom, centred across it.
        let (bx, by) = ((f64::from(fx) * sx) as u32, (f64::from(fy) * sy) as u32);
        let (bw, bh) = (
            ((f64::from(fw) * sx) as u32).max(1),
            ((f64::from(fh) * sy) as u32).max(1),
        );
        // The original's height: his head reaches where the original's
        // does (a fit inside the box left gaps conform filled with
        // stripes); a wider figure is trimmed at the cell's sides. The
        // fit itself is theme_ops's, an element's `fit_box` step too.
        use gp_mcp::element::{FitBy, Stand};
        if let Some((small, dx, dy)) =
            crate::theme_ops::fit_figure(&img, bw, bh, FitBy::Height, Stand::Bottom)
        {
            let (tw, th) = (small.width, small.height);
            let (tx, ty) = ((i64::from(bx) + dx).max(0) as u32, by + dy);
            for yy in 0..th {
                for xx in 0..tw {
                    let c = small.get(xx, yy);
                    if c[3] >= 128 && tx + xx < sheet.width && ty + yy < sheet.height {
                        sheet.set(tx + xx, ty + yy, [c[0], c[1], c[2], 255]);
                    }
                }
            }
            fs::write(&p.sheet, sheet.png())?;
            return Ok(());
        }
    }
    let (ox, oy) = (i64::from(rx + (rw_ - iw) / 2), i64::from(ry + (rh - ih)));
    for yy in 0..small.height {
        for xx in 0..small.width {
            let c = small.get(xx, yy);
            let (tx, ty) = (ox + i64::from(xx), oy + i64::from(yy));
            if c[3] >= 128
                && tx >= 0
                && ty >= 0
                && (tx as u32) < sheet.width
                && (ty as u32) < sheet.height
            {
                sheet.set(tx as u32, ty as u32, [c[0], c[1], c[2], 255]);
            }
        }
    }
    fs::write(&p.sheet, sheet.png())?;
    Ok(())
}

/// The largest side, in pixels, of a piece of the original that may go to
/// a service for a game played from its ROM: one sprite or a small crop,
/// never a whole screen or level (the owner, 2026-11-28; 256 for a full
/// figure at four times, 2026-11-29).
pub const SMALL_PIECE: u32 = 256;

/// A file that may never go to a service: the ROMs; anything under the
/// lifted assets or a theme kit's local part, but for a game played from
/// the player's own ROM (`rom_game`) a small piece (at most SMALL_PIECE
/// pixels a side, not a screen); or a file named like the reference
/// sheet. Otherwise only files of the sheets folder and the run's own
/// results go. A theme of a game played from its ROM can't be played or
/// passed off without that ROM, so a crop of the original helps the model
/// and takes nothing from anyone (the owner, 2026-11-28).
pub(crate) fn forbidden(
    f: &Path,
    paths: &Paths,
    allowed: &[&Path],
    rom_game: bool,
) -> Option<String> {
    let real = fs::canonicalize(f).unwrap_or_else(|_| f.to_owned());
    let name = real
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let under = |d: &Path| {
        let d = fs::canonicalize(d).unwrap_or_else(|_| d.to_owned());
        real.starts_with(d)
    };
    if name.starts_with("reference") {
        return Some("it is named like the original's reference sheet".into());
    }
    if under(&paths.roms) {
        return Some(format!("it is under the ROMs ({})", paths.roms.display()));
    }
    for (d, what) in [
        (paths.home.join("work").join("assets"), "the lifted assets"),
        (
            paths.home.join("work").join("theme-kits"),
            "a theme kit's local part",
        ),
    ] {
        if under(&d) {
            let small = png_size(&real).is_some_and(|(w, h)| w <= SMALL_PIECE && h <= SMALL_PIECE);
            if rom_game && small && !name.starts_with("screen") {
                return None;
            }
            return Some(if rom_game {
                format!(
                    "it is under {what} ({}) and isn't a small piece (one sprite or a crop at most {SMALL_PIECE} pixels a side, not a screen)",
                    d.display()
                )
            } else {
                format!("it is under {what} ({})", d.display())
            });
        }
    }
    if !allowed.iter().any(|a| under(a)) {
        return Some("it is outside the sheets folder and the run folder".into());
    }
    None
}

/// Every problem the plan has that the API would refuse, or that the
/// rules refuse, before anything is paid.
fn validate(calls: &[Call], paths: &Paths, allowed: &[&Path], rom_game: bool) -> Vec<String> {
    let mut errs = Vec::new();
    let ids: BTreeSet<&str> = calls.iter().map(|c| c.id.as_str()).collect();
    for c in calls {
        if !rw::ratios(&c.model).contains(&c.ratio.as_str()) {
            errs.push(format!("{}: {} has no ratio {}", c.id, c.model, c.ratio));
        }
        let len = if c.model == "gpt_image_2" {
            c.prompt.chars().count()
        } else {
            c.prompt.encode_utf16().count()
        };
        if c.prompt.trim().is_empty() {
            errs.push(format!("{}: an empty prompt", c.id));
        }
        if len > rw::prompt_limit(&c.model) {
            errs.push(format!(
                "{}: a prompt of {len} characters, {} takes {}",
                c.id,
                c.model,
                rw::prompt_limit(&c.model)
            ));
        }
        let (lo, hi) = rw::reference_limits(&c.model);
        if c.refs.len() < lo || c.refs.len() > hi {
            errs.push(format!(
                "{}: {} references, {} takes {lo} to {hi}",
                c.id,
                c.refs.len(),
                c.model
            ));
        }
        let mut tags = BTreeSet::new();
        for (t, s) in &c.refs {
            if !rw::valid_tag(t) {
                errs.push(format!("{}: the tag `{t}` isn't one the API takes (a letter, then letters, digits or _, 3 to 16)", c.id));
            }
            if !tags.insert(t) {
                errs.push(format!("{}: the tag `{t}` twice", c.id));
            }
            match s {
                Source::Call(r) if !ids.contains(r.as_str()) => {
                    errs.push(format!("{}: refers to {r}, which sheets.json hasn't", c.id));
                }
                Source::File(f) => {
                    if !f.is_file() {
                        errs.push(format!("{}: no file {}", c.id, f.display()));
                    } else if let Some(why) = forbidden(f, paths, allowed, rom_game) {
                        errs.push(format!("{}: won't send {}: {why}", c.id, f.display()));
                    } else if png_size(f).is_none() {
                        errs.push(format!("{}: {} isn't a PNG", c.id, f.display()));
                    } else if data_uri_len(f) > DATA_URI_MAX {
                        errs.push(format!(
                            "{}: {} is over the API's 5 MB data URI",
                            c.id,
                            f.display()
                        ));
                    }
                }
                _ => {}
            }
        }
    }
    errs
}

/// Each prompt the run could send that holds a word the game's words file
/// denies: the selected calls', and every cell's single-cell call (a
/// retry round may make any cell again). gp theme sheet refuses them in
/// the prompts it writes; a sheets folder edited by hand or written by
/// another gp is checked here too, before anything is paid.
fn denied_prompts(m: &Manifest, calls: &[Call], deny: &[String]) -> Vec<String> {
    if deny.is_empty() {
        return Vec::new();
    }
    let cells = m.cells.keys().filter_map(|c| m.cell_call(c, 1));
    calls
        .iter()
        .cloned()
        .chain(cells)
        .filter_map(|c| {
            let d = crate::theme_words::denied(&c.prompt, deny);
            (!d.is_empty()).then(|| {
                format!(
                    "{}: its prompt holds {}, which the game's words file denies",
                    c.id,
                    d.join(", ")
                )
            })
        })
        .collect()
}

/// The calls that would draw a cell the sheets recorded as having no pose
/// words (`unworded`), each with those cells: an image model given only
/// `code 4d` or `frame clip3.0` draws anything, and the picture is paid
/// for all the same. `worded` says a cell has words by now that its call
/// sends; `then` is what to do once the words are given.
fn unworded_calls(
    m: &Manifest,
    calls: &[Call],
    worded: &dyn Fn(&Cell) -> bool,
    then: &str,
) -> Vec<String> {
    calls
        .iter()
        .filter_map(|c| {
            let bare: Vec<String> = c
                .cells
                .iter()
                .filter_map(|id| m.cells.get(id))
                .filter(|(cell, _, _)| cell.unworded && !worded(cell))
                .map(|(cell, _, _)| format!("{} ({})", cell.cell, cell.pose))
                .collect();
            (!bare.is_empty()).then(|| {
                format!(
                    "{}: it would draw {} with no pose words: {}{}. {then}",
                    c.id,
                    if bare.len() == 1 { "a cell" } else { "cells" },
                    bare.iter().take(8).cloned().collect::<Vec<_>>().join(", "),
                    if bare.len() > 8 { ", ..." } else { "" }
                )
            })
        })
        .collect()
}

const DATA_URI_MAX: usize = 5_000_000;

fn data_uri_len(f: &Path) -> usize {
    let n = fs::metadata(f).map(|m| m.len() as usize).unwrap_or(0);
    22 + n.div_ceil(3) * 4
}

fn data_uri(f: &Path) -> Result<String> {
    let b = fs::read(f)?;
    let kind = match b.get(..4) {
        Some([0x89, b'P', b'N', b'G']) => "image/png",
        Some([0xFF, 0xD8, 0xFF, _]) => "image/jpeg",
        Some(b"RIFF") => "image/webp",
        _ => bail!("{} isn't a PNG, JPEG or WebP", f.display()),
    };
    Ok(format!(
        "data:{kind};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(b)
    ))
}

/// One line of the ledger.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Entry {
    /// submitting, submitted, rejected, ended, downloaded, stopped.
    pub event: String,
    #[serde(default)]
    pub call: String,
    /// The call's id and its request's hash.
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub attempt: u32,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub prompt_sha256: String,
    #[serde(default)]
    pub credits_est: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// What the task cost (0 for a refund).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credits: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    /// The run's credits spent or held so far, with this line.
    #[serde(default)]
    pub spent: u32,
    /// The service the call went to, and the unit its cost is counted in
    /// (GitHub issue 177). A line from before has neither: Runway's, in
    /// credits.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub provider: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
    /// The seed the call sent, on its `submitted` line (GitHub issue
    /// 287): a run that takes up the task later gives its candidate this
    /// seed, not one it picked itself. A line from before has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    /// All that made a clip's video, on its `submitted` line
    /// (crate::theme_pose_clip::Recipe; GitHub issue 379): the prompt as
    /// sent, the layers by version, the still by its hash, the ground and
    /// the rest. Only a clip's call has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipe: Option<serde_json::Value>,
}

/// The service a ledger line's call went to when the line says none.
pub const PROVIDER: &str = "runway";
/// The unit of a ledger line's cost when the line says none.
pub const UNIT: &str = "credits";

/// Keeps a pose's paid call that ended with no picture as a line of its
/// candidates file (gp_mcp::pose::add_unmade), when `call` is a pose's
/// (`enhance:CELL`, `edit:CELL`). A line that can't be written is said and
/// stops nothing: the ledger has the call.
pub(crate) fn unmade_line(run: &Path, call: &str, u: &gp_mcp::pose::Unmade) {
    let Some(cell) = crate::theme_pose_calls::pose_of_call(call) else {
        return;
    };
    if let Err(e) = gp_mcp::pose::add_unmade(run, cell, u) {
        eprintln!("{call}: its line in the pose's candidates was not written: {e}");
    }
}

/// An attempt as the ledger leaves it.
#[derive(Debug, Clone, Default)]
struct Attempt {
    task: Option<String>,
    /// The seed its `submitted` line says it sent.
    seed: Option<u64>,
    est: u32,
    status: Option<String>,
    credits: Option<u32>,
    failure_code: Option<String>,
    result: Option<String>,
    rejected: bool,
}

impl Attempt {
    /// Credits this attempt took or may have taken: its cost once it
    /// ended, else its estimate (in flight, or lost between the
    /// submitting line and the reply). A refused request took none.
    fn held(&self) -> u32 {
        if self.rejected {
            0
        } else if let Some(c) = self.credits {
            c
        } else {
            self.est
        }
    }
}

/// The ledger: every line, and the attempts by key.
pub struct Ledger {
    file: PathBuf,
    attempts: BTreeMap<String, BTreeMap<u32, Attempt>>,
    spent: u32,
    /// The file ended in a line with no newline when it was read.
    unfinished: bool,
    /// Whether this run has looked at turning the file out
    /// ([`Ledger::turn`]): once, before its first line.
    turned: bool,
    /// What makes this run's calls, for the line of a call that made no
    /// picture ([`gp_mcp::pose::Candidate::origin`]); empty: from the call.
    pub(crate) origin: String,
}

/// The size past which the file a ledger appends to is turned out into a
/// part of its own before the next run's first line: half of what a games
/// repo's commit hook takes in one file, so a run's own lines fit after
/// it.
const LEDGER_PART_BYTES: u64 = 512 * 1024;

/// The UTC month of a time, `YYYY-MM`.
fn month_of(t: std::time::SystemTime) -> String {
    let secs = t
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut day = gp_cli_kit::dates::date_of_days((secs / 86_400) as i64);
    day.truncate(7);
    day
}

/// The part a ledger's file is turned out to for `month`: the first of
/// `STEM-MONTH.jsonl`, `STEM-MONTH-b.jsonl` and on to `-z` that is not
/// there, which is after every part of that month in the order
/// [`gp_mcp::pose::ledger_parts`] reads. None when all are taken.
fn ledger_part(file: &Path, month: &str) -> Option<PathBuf> {
    let stem = file.file_stem()?.to_string_lossy().into_owned();
    let dir = file.parent()?;
    std::iter::once(String::new())
        .chain(('b'..='z').map(|c| format!("-{c}")))
        .map(|tail| dir.join(format!("{stem}-{month}{tail}.jsonl")))
        .find(|f| !f.exists())
}

/// What a ledger's text holds: the lines that read, the numbers (from 1)
/// of the lines that don't, and whether the text ends in a line with no
/// newline. Such a tail is unfinished: a run was killed while it wrote
/// it, or another run is writing it now. It is left out and is not among
/// the unreadable lines, whatever it holds.
fn ledger_lines(text: &str) -> (Vec<Entry>, Vec<usize>, bool) {
    let unfinished = !text.is_empty() && !text.ends_with('\n');
    let whole = text.lines().count() - usize::from(unfinished);
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for (n, line) in text.lines().take(whole).enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match gp_theme::record_format::read_json::<Entry>(
            gp_theme::record_format::Kind::Ledger,
            line,
        ) {
            Ok(e) => good.push(e),
            Err(_) => bad.push(n + 1),
        }
    }
    (good, bad, unfinished)
}

impl Ledger {
    pub fn open(file: &Path) -> Result<Self> {
        let mut l = Ledger {
            file: file.to_owned(),
            attempts: BTreeMap::new(),
            spent: 0,
            unfinished: false,
            turned: false,
            origin: String::new(),
        };
        // Every file of the ledger, the parts turned out of it first.
        let text = gp_mcp::pose::ledger_text_of(file);
        if !text.is_empty() {
            let (good, bad, unfinished) = ledger_lines(&text);
            for n in bad {
                eprintln!("ledger line {n} unreadable, left out");
            }
            for e in &good {
                l.apply(e);
            }
            l.unfinished = unfinished;
        }
        Ok(l)
    }

    fn apply(&mut self, e: &Entry) {
        if e.key.is_empty() {
            return;
        }
        let a = self
            .attempts
            .entry(e.key.clone())
            .or_default()
            .entry(e.attempt)
            .or_default();
        let before = a.held();
        match e.event.as_str() {
            "submitting" => a.est = e.credits_est,
            "submitted" => {
                a.task.clone_from(&e.task);
                a.seed = e.seed;
            }
            "rejected" => a.rejected = true,
            "ended" => {
                a.status.clone_from(&e.status);
                a.credits = e.credits;
                a.failure_code.clone_from(&e.failure_code);
            }
            "downloaded" => a.result.clone_from(&e.result),
            _ => {}
        }
        let after = a.held();
        self.spent = self.spent.saturating_sub(before) + after;
    }

    /// Turns the file out into a part of its own when it is from an
    /// earlier month than now (by when it was last written: a line has no
    /// time) or is past [`LEDGER_PART_BYTES`], so the next line starts a
    /// new file. It is renamed and never rewritten, and
    /// [`gp_mcp::pose::ledger_parts`] reads the parts in the order they
    /// were written. A file with an unfinished last line stays: another
    /// run may be writing it.
    fn turn(&self, now: std::time::SystemTime) -> Result<()> {
        let Ok(m) = fs::metadata(&self.file) else {
            return Ok(());
        };
        if self.unfinished || m.len() == 0 {
            return Ok(());
        }
        let this = month_of(now);
        let was = m.modified().map_or_else(|_| this.clone(), month_of);
        let month = if was < this {
            was
        } else if m.len() > LEDGER_PART_BYTES {
            this
        } else {
            return Ok(());
        };
        if let Some(part) = ledger_part(&self.file, &month) {
            fs::rename(&self.file, part)?;
        }
        Ok(())
    }

    /// Appends a line, synced to disk before the call it records is made.
    /// The line and its newline go in one write on a file opened for
    /// append, so a line of another run at the same time is before it or
    /// after it and never inside it. That holds on the local file systems
    /// gp runs on, for writes of a line's size (a few kB); a network file
    /// system may not keep it. After a tail with no newline the first
    /// line starts with one, so it is not joined to the tail.
    fn write(&mut self, mut e: Entry) -> Result<()> {
        self.apply(&e);
        e.spent = self.spent;
        if e.provider.is_empty() {
            PROVIDER.clone_into(&mut e.provider);
        }
        if e.unit.is_empty() {
            UNIT.clone_into(&mut e.unit);
        }
        if !self.turned {
            self.turned = true;
            self.turn(std::time::SystemTime::now())?;
        }
        // The shared append (gp_evidence::jsonl): the line and its newline
        // in one write, after a newline of its own when the file ends in
        // an unfinished line (as it is on disk now, whoever left it), and
        // synced before the call is made.
        let line = gp_theme::record_format::json_line(gp_theme::record_format::Kind::Ledger, &e)
            .map_err(|e| anyhow!(e))?;
        gp_evidence::jsonl::append_synced(&self.file, &line)?;
        self.unfinished = false;
        // A pose's paid call that ended with no picture leaves its line in
        // the pose's candidates (GitHub issue 177); one that made a
        // picture leaves it when the picture is kept.
        if e.event == "ended"
            && e.status.as_deref() != Some("SUCCEEDED")
            && let Some(run) = self.file.parent()
        {
            let code = e.failure_code.clone().unwrap_or_default();
            unmade_line(
                run,
                &e.call,
                &gp_mcp::pose::Unmade {
                    call: e.key.clone(),
                    attempt: e.attempt,
                    task: e.task.clone().unwrap_or_default(),
                    model: e.model.clone(),
                    credits: e.credits.unwrap_or(0),
                    outcome: gp_mcp::pose::unmade_outcome(&code).to_owned(),
                    code: if code.is_empty() {
                        e.status.clone().unwrap_or_default()
                    } else {
                        code
                    },
                    reason: e.note.clone().unwrap_or_default(),
                    origin: self.origin.clone(),
                },
            );
        }
        Ok(())
    }

    pub fn spent(&self) -> u32 {
        self.spent
    }

    /// Appends a line for a call made outside a [`Runner`] (`gp theme pose
    /// edit`), as [`Ledger::write`] does.
    pub(crate) fn record(&mut self, e: Entry) -> Result<()> {
        self.write(e)
    }

    fn attempts(&self, key: &str) -> Option<&BTreeMap<u32, Attempt>> {
        self.attempts.get(key)
    }
}

/// A call's state from the ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    /// Never made, or only refused.
    New,
    /// Its result is downloaded.
    Done,
    /// A task to poll (in flight, or succeeded and not downloaded).
    Live(String, u32),
    /// Failed this many times in a way that may pass.
    Failed(u32),
    /// Failed in a way that won't pass (a safety refusal, a bad input).
    Final(String),
}

fn state_of(l: &Ledger, key: &str, out: &Path) -> (State, u32) {
    let Some(at) = l.attempts(key) else {
        return (State::New, 0);
    };
    let next = at.keys().max().map_or(0, |m| m + 1);
    let mut fails = 0;
    let mut last = State::New;
    for (n, a) in at {
        if a.rejected {
            continue;
        }
        if a.result.is_some() && out.is_file() {
            return (State::Done, next);
        }
        match (a.status.as_deref(), &a.task) {
            (Some("SUCCEEDED"), Some(t)) | (None, Some(t)) => last = State::Live(t.clone(), *n),
            (Some(_), _) => {
                if rw::failure_retryable(a.failure_code.as_deref()) {
                    fails += 1;
                    last = State::Failed(fails);
                } else {
                    last = State::Final(a.failure_code.clone().unwrap_or_default());
                }
            }
            // Lost between the submitting line and the reply: maybe paid,
            // never known. Counted as held; it may be made again.
            (None, None) => {
                fails += 1;
                last = State::Failed(fails);
            }
        }
    }
    (last, next)
}

/// Whether --again makes a call in state `st` again: every state but a
/// live task, which is picked up as it is (it was submitted and paid for,
/// and never ended or downloaded: the run was cut off under it).
fn made_again(again: bool, st: &State) -> bool {
    again && !matches!(st, State::Live(..))
}

/// Whether a call's live task is one whose result the ledger says was
/// downloaded: the call was made whole, and only its result's file is
/// gone. A run folder made from a theme's source is so for every call of
/// its ledger: the source keeps a pose's picture by its hash and no
/// `sheets/cells/CELL.enhanced.png` (GitHub issue 129). --again makes
/// such a call again, as it does where the file is there. Without --again
/// its task is picked up, as before.
fn fetched_before(l: &Ledger, key: &str, st: &State) -> bool {
    matches!(st, State::Live(_, n) if l
        .attempts(key)
        .and_then(|at| at.get(n))
        .is_some_and(|a| a.result.is_some()))
}

/// How a scheduling pass ended.
#[derive(Debug, Default, Serialize)]
pub struct Pass {
    pub done: Vec<String>,
    pub failed: Vec<(String, String)>,
    pub blocked: Vec<String>,
    pub stopped: Option<String>,
    /// Each call made, by its id: its key in the ledger, the service's
    /// task and the attempt, for the candidate's line (GitHub issues 114
    /// and 177).
    #[serde(skip)]
    pub made: BTreeMap<String, (String, String, u32)>,
    /// The seed each call the ledger had submitted already (taken up, not
    /// sent again) was sent with, by its id: None for a line that kept
    /// none (GitHub issue 287).
    #[serde(skip)]
    pub sent_seeds: BTreeMap<String, Option<u64>>,
}

struct Live {
    call: usize,
    attempt: u32,
    task: String,
    next: Instant,
    delay: Duration,
    polls: u32,
}

/// Up to 50% more, from a hash: jitter with no clock or RNG.
fn jitter(d: Duration, seed: &str, n: u32) -> Duration {
    let h = blake3::hash(format!("{seed}/{n}").as_bytes());
    let f = f64::from(h.as_bytes()[0]) / 255.0 * 0.5;
    d.mul_f64(1.0 + f)
}

struct Runner<'a> {
    client: &'a Client,
    run: PathBuf,
    ledger: Ledger,
    cap: u32,
    concurrency: usize,
    retries: u32,
    poll: Duration,
    /// Result files of calls done, for references.
    results: BTreeMap<String, PathBuf>,
    /// Tasks of calls done, for a fresh URL when a file is too big.
    tasks: BTreeMap<String, String>,
    /// What the snap step (GitHub issues 181 and 288) recorded of each
    /// pose call's result this run downloaded, by the call's id: its `raw`
    /// and `snap` settings.
    snapped: BTreeMap<String, BTreeMap<String, String>>,
    log: Vec<String>,
}

impl Runner<'_> {
    fn say(&mut self, line: String) {
        eprintln!("{line}");
        self.log.push(line);
    }

    fn entry(&self, c: &Call, key: &str, attempt: u32, event: &str) -> Entry {
        Entry {
            event: event.into(),
            call: c.id.clone(),
            key: key.into(),
            attempt,
            model: c.model.clone(),
            prompt_sha256: gp_theme::format::sha256_hex(c.prompt.as_bytes()),
            credits_est: c.credits,
            ..Default::default()
        }
    }

    /// A reference's URI: the result as a data URI when it fits, else a
    /// fresh URL of its task's output.
    fn reference(&self, s: &Source) -> Result<String> {
        match s {
            Source::File(f) => data_uri(f),
            Source::Call(id) => {
                let f = self
                    .results
                    .get(id)
                    .ok_or_else(|| anyhow!("{id} has no result yet"))?;
                if data_uri_len(f) <= DATA_URI_MAX {
                    return data_uri(f);
                }
                let task = self
                    .tasks
                    .get(id)
                    .ok_or_else(|| anyhow!("{id} has no task"))?;
                let r = self
                    .client
                    .request("GET", &format!("/v1/tasks/{task}"), None)?;
                r.json()["output"][0]
                    .as_str()
                    .map(str::to_owned)
                    .ok_or_else(|| anyhow!("{id}'s task has no output to refer to"))
            }
        }
    }

    fn body(&self, c: &Call) -> Result<Value> {
        let mut refs = Vec::new();
        for (tag, s) in &c.refs {
            // Seedream's references carry no tag: its prompt names them by
            // their order.
            refs.push(if c.model.starts_with("seedream") {
                json!({"uri": self.reference(s)?})
            } else {
                json!({"uri": self.reference(s)?, "tag": tag})
            });
        }
        // Seedream names its references by their order, not by tag.
        let mut prompt = c.prompt.clone();
        if c.model.starts_with("seedream") {
            for (k, (tag, _)) in c.refs.iter().enumerate() {
                prompt = prompt.replace(&format!("@{tag}"), &format!("reference image {}", k + 1));
            }
        }
        let mut b = json!({
            "model": c.model,
            "promptText": prompt,
            "ratio": c.ratio,
        });
        if !refs.is_empty() {
            b["referenceImages"] = Value::Array(refs);
        }
        if let Some(seed) = c.seed.filter(|_| seeded(&c.model)) {
            b["seed"] = json!(seed);
        }
        // Quality and background are gpt_image's own settings: any other
        // model answers 400 "Unrecognized key" to them, which a record
        // written for gpt_image and sent to another model from the page
        // did on 2026-12-03.
        if c.model.starts_with("gpt_image") {
            if let Some(q) = &c.quality {
                b["quality"] = json!(q);
            }
            if let Some(bg) = &c.background {
                b["background"] = json!(bg);
            }
        }
        Ok(b)
    }

    /// Downloads a succeeded task's output to the call's file, and pastes
    /// a cell's into its sheet.
    fn fetch(&mut self, c: &Call, key: &str, attempt: u32, task: &Value) -> Result<()> {
        let url = task["output"][0]
            .as_str()
            .ok_or_else(|| anyhow!("{}: the task succeeded with no output", c.id))?;
        let to = c.out.clone();
        if let Some(p) = to.parent() {
            fs::create_dir_all(p)?;
        }
        rw::download(url, &to)?;
        let bytes = fs::read(&to)?;
        if bytes.get(..4) != Some(&[0x89, b'P', b'N', b'G']) {
            self.say(format!(
                "{}: the result isn't a PNG; gp theme fit reads PNG only",
                c.id
            ));
        }
        // A pose's result, a whole frame or a section or box of one, is
        // snapped to the theme's palette and grid before it is pasted,
        // stitched or kept, its raw output kept (GitHub issues 181, 288).
        if let Some(cell) = c.id.strip_prefix("enhance:") {
            let mut settings = BTreeMap::new();
            if let Some(l) = crate::theme_snap::after_call(&self.run, cell, &to, &mut settings) {
                self.say(l);
            }
            self.snapped.insert(c.id.clone(), settings);
        } else {
            // A sheet, a game picture or a free one is snapped too, its raw
            // output kept (GitHub issue 288); a ref is not (theme_snap).
            let mut settings = BTreeMap::new();
            if let Some(l) = crate::theme_snap::after_run_call(&self.run, &c.id, &to, &mut settings)
            {
                self.say(l);
            }
            if !settings.is_empty() {
                self.snapped.insert(c.id.clone(), settings);
            }
        }
        if let Some(p) = &c.paste {
            match unpasted(c, p) {
                Some(why) => self.say(why),
                None => paste(&to, p)?,
            }
        }
        let mut e = self.entry(c, key, attempt, "downloaded");
        e.result = Some(c.out.display().to_string());
        e.note = Some(gp_theme::format::sha256_hex(&bytes));
        self.ledger.write(e)?;
        self.results.insert(c.id.clone(), to);
        Ok(())
    }

    /// Makes the calls, `concurrency` at a time, in order as their
    /// references are ready.
    fn pass(&mut self, calls: &[Call], again: &BTreeSet<String>) -> Result<Pass> {
        let mut out = Pass::default();
        let mut keys: BTreeMap<String, String> = BTreeMap::new();
        for c in calls {
            let k = format!("{}@{}", c.id, c.hash(&keys));
            keys.insert(c.id.clone(), k);
        }
        let mut queue: VecDeque<usize> = VecDeque::new();
        let mut live: Vec<Live> = Vec::new();
        let mut next_attempt: BTreeMap<usize, u32> = BTreeMap::new();
        let mut fails: BTreeMap<usize, u32> = BTreeMap::new();
        let mut finished: BTreeSet<String> = BTreeSet::new();
        let mut lost: BTreeSet<String> = BTreeSet::new();
        for (i, c) in calls.iter().enumerate() {
            let key = &keys[&c.id];
            let (st, next) = state_of(&self.ledger, key, &c.out);
            next_attempt.insert(i, next);
            match st {
                State::Done if !again.contains(&c.id) => {
                    let seed = self
                        .ledger
                        .attempts(key)
                        .and_then(|a| a.values().rev().find(|x| x.task.is_some()))
                        .and_then(|x| x.seed);
                    out.sent_seeds.insert(c.id.clone(), seed);
                    self.results.insert(c.id.clone(), c.out.clone());
                    if let Some(t) = self
                        .ledger
                        .attempts(key)
                        .and_then(|a| a.values().rev().find_map(|x| x.task.clone()))
                    {
                        self.tasks.insert(c.id.clone(), t);
                    }
                    finished.insert(c.id.clone());
                }
                State::Live(t, attempt) if !again.contains(&c.id) => {
                    let seed = self
                        .ledger
                        .attempts(key)
                        .and_then(|a| a.get(&attempt))
                        .and_then(|x| x.seed);
                    out.sent_seeds.insert(c.id.clone(), seed);
                    self.say(format!("{}: continuing task {t}", c.id));
                    live.push(Live {
                        call: i,
                        attempt,
                        task: t,
                        next: Instant::now(),
                        delay: self.poll,
                        polls: 0,
                    });
                }
                State::Final(code) if !again.contains(&c.id) => {
                    out.failed.push((c.id.clone(), code));
                    lost.insert(c.id.clone());
                }
                State::Failed(n) => {
                    fails.insert(i, n);
                    if n > self.retries && !again.contains(&c.id) {
                        out.failed.push((c.id.clone(), format!("failed {n} times")));
                        lost.insert(c.id.clone());
                    } else {
                        queue.push_back(i);
                    }
                }
                _ => queue.push_back(i),
            }
        }
        let mut hold = Instant::now();
        let mut refusals = 0u32;
        loop {
            // Start what can start.
            while out.stopped.is_none() && live.len() < self.concurrency && Instant::now() >= hold {
                let Some(pos) = queue.iter().position(|&i| {
                    calls[i]
                        .after()
                        .iter()
                        .all(|d| finished.contains(d) || lost.contains(d))
                }) else {
                    break;
                };
                let i = queue.remove(pos).expect("in the queue");
                let c = &calls[i];
                if let Some(d) = c.after().iter().find(|d| lost.contains(*d)) {
                    out.blocked.push(format!("{} (needs {d})", c.id));
                    lost.insert(c.id.clone());
                    continue;
                }
                if self.ledger.spent() + c.credits > self.cap {
                    let msg = format!(
                        "budget: {} would take the run to {} credits, past the cap of {}",
                        c.id,
                        self.ledger.spent() + c.credits,
                        self.cap
                    );
                    let mut e = self.entry(c, "", 0, "stopped");
                    e.note = Some(msg.clone());
                    self.ledger.write(e)?;
                    self.say(msg.clone());
                    out.stopped = Some(msg);
                    queue.push_front(i);
                    break;
                }
                let key = keys[&c.id].clone();
                let attempt = next_attempt[&i];
                next_attempt.insert(i, attempt + 1);
                let body = self.body(c)?;
                let req = self
                    .run
                    .join("requests")
                    .join(format!("{}-a{attempt}.json", safe(&c.id)));
                fs::create_dir_all(req.parent().expect("a folder"))?;
                fs::write(&req, serde_json::to_vec(&body)?)?;
                self.ledger
                    .write(self.entry(c, &key, attempt, "submitting"))?;
                let r = self
                    .client
                    .request("POST", "/v1/text_to_image", Some(&req))?;
                let id = r.json()["id"].as_str().map(str::to_owned);
                match (r.status, id) {
                    (200..=299, Some(task)) => {
                        refusals = 0;
                        let mut e = self.entry(c, &key, attempt, "submitted");
                        e.task = Some(task.clone());
                        e.seed = c.seed.filter(|_| seeded(&c.model));
                        self.ledger.write(e)?;
                        self.say(format!(
                            "{}: task {task} on {} ({} credits; {} of {} spent or held)",
                            c.id,
                            c.model,
                            c.credits,
                            self.ledger.spent(),
                            self.cap
                        ));
                        live.push(Live {
                            call: i,
                            attempt,
                            task,
                            next: Instant::now() + self.poll,
                            delay: self.poll,
                            polls: 0,
                        });
                    }
                    (st, _) => {
                        let mut e = self.entry(c, &key, attempt, "rejected");
                        e.status = Some(format!("HTTP {st}"));
                        e.note = Some(r.body.chars().take(300).collect());
                        self.ledger.write(e)?;
                        if st == 401 {
                            bail!(
                                "Runway refused the key (HTTP 401): {}",
                                r.body.chars().take(300).collect::<String>()
                            );
                        }
                        if r.retryable() {
                            refusals += 1;
                            if refusals > 8 {
                                let msg = format!(
                                    "the API refused {refusals} requests in a row (last HTTP {st}); run again later to continue"
                                );
                                self.say(msg.clone());
                                out.stopped = Some(msg);
                                queue.push_front(i);
                                break;
                            }
                            let wait =
                                jitter(self.poll * 2u32.pow(refusals.min(6)), &c.id, refusals);
                            self.say(format!(
                                "{}: HTTP {st}, trying again in {:.1} s",
                                c.id,
                                wait.as_secs_f64()
                            ));
                            hold = Instant::now() + wait;
                            queue.push_front(i);
                        } else {
                            // The service's own reason, said in the run's
                            // text and kept as why the call failed.
                            let why = self.client.redact(&rw::refusal(st, &r.body));
                            self.say(format!("{}: the service rejected the call: {why}", c.id));
                            out.failed.push((c.id.clone(), why));
                            lost.insert(c.id.clone());
                        }
                    }
                }
            }
            if live.is_empty() && (out.stopped.is_some() || queue.is_empty()) {
                break;
            }
            if live.is_empty()
                && !queue.iter().any(|&i| {
                    calls[i]
                        .after()
                        .iter()
                        .all(|d| finished.contains(d) || lost.contains(d))
                })
            {
                for i in queue.drain(..) {
                    out.blocked.push(calls[i].id.clone());
                }
                break;
            }
            // Poll what is due.
            let now = Instant::now();
            let mut k = 0;
            while k < live.len() {
                if live[k].next > now {
                    k += 1;
                    continue;
                }
                let (i, attempt, task) = (live[k].call, live[k].attempt, live[k].task.clone());
                let c = &calls[i];
                let key = keys[&c.id].clone();
                let r = self
                    .client
                    .request("GET", &format!("/v1/tasks/{task}"), None)?;
                let v = r.json();
                let status = v["status"].as_str().unwrap_or("").to_owned();
                let l = &mut live[k];
                l.polls += 1;
                if r.status == 401 {
                    bail!("Runway refused the key (HTTP 401): {}", r.body);
                }
                if !(200..=299).contains(&r.status)
                    || matches!(status.as_str(), "PENDING" | "THROTTLED" | "RUNNING" | "")
                {
                    if r.status == 404 {
                        // The task is gone: its cost is taken as its
                        // estimate, and the call may be made again.
                        let mut e = self.entry(c, &key, attempt, "ended");
                        e.task = Some(task.clone());
                        e.status = Some("LOST".into());
                        e.credits = Some(c.credits);
                        e.failure_code = Some("INTERNAL".into());
                        self.ledger.write(e)?;
                        live.remove(k);
                        let n = fails.entry(i).or_default();
                        *n += 1;
                        if *n <= self.retries {
                            queue.push_front(i);
                        } else {
                            out.failed.push((c.id.clone(), "its task was lost".into()));
                            lost.insert(c.id.clone());
                        }
                        continue;
                    }
                    let l = &mut live[k];
                    l.delay = (l.delay.mul_f64(1.5)).min(Duration::from_secs(15));
                    l.next = Instant::now() + jitter(l.delay, &l.task, l.polls);
                    k += 1;
                    continue;
                }
                live.remove(k);
                let cost = v["cost"]["credits"].as_u64().map(|x| x as u32);
                let code = v["failureCode"].as_str().map(str::to_owned);
                let mut e = self.entry(c, &key, attempt, "ended");
                e.task = Some(task.clone());
                e.status = Some(status.clone());
                e.failure_code.clone_from(&code);
                e.credits = Some(match (status.as_str(), cost) {
                    (_, Some(x)) => x,
                    ("SUCCEEDED", None) => c.credits,
                    (_, None) if rw::failure_charged(code.as_deref()) => c.credits,
                    _ => 0,
                });
                if status != "SUCCEEDED" {
                    e.note = v["failure"].as_str().map(|f| self.client.redact(f));
                }
                self.ledger.write(e)?;
                if status == "SUCCEEDED" {
                    match self.fetch(c, &key, attempt, &v) {
                        Ok(()) => {
                            self.tasks.insert(c.id.clone(), task.clone());
                            self.say(format!("{}: done, {}", c.id, c.out.display()));
                            out.made
                                .insert(c.id.clone(), (key.clone(), task.clone(), attempt));
                            out.done.push(c.id.clone());
                            finished.insert(c.id.clone());
                        }
                        Err(err) => {
                            let why = self.client.redact(&format!("{err:#}"));
                            // A paid call with no picture leaves its line
                            // all the same (GitHub issue 177).
                            unmade_line(
                                &self.run,
                                &c.id,
                                &gp_mcp::pose::Unmade {
                                    call: key.clone(),
                                    attempt,
                                    task: task.clone(),
                                    model: c.model.clone(),
                                    credits: cost.unwrap_or(c.credits),
                                    outcome: gp_mcp::pose::OUTCOME_FAILED.to_owned(),
                                    code: "NOT_DOWNLOADED".to_owned(),
                                    reason: why.clone(),
                                    origin: String::new(),
                                },
                            );
                            out.failed.push((c.id.clone(), why));
                            lost.insert(c.id.clone());
                        }
                    }
                    continue;
                }
                let why = format!(
                    "{} {}: {}",
                    status,
                    code.clone().unwrap_or_default(),
                    v["failure"].as_str().unwrap_or("")
                );
                let n = fails.entry(i).or_default();
                *n += 1;
                if rw::failure_retryable(code.as_deref()) && *n <= self.retries {
                    self.say(format!(
                        "{}: {why}; trying again ({} of {})",
                        c.id, n, self.retries
                    ));
                    queue.push_front(i);
                } else {
                    self.say(format!("{}: {why}", c.id));
                    out.failed.push((c.id.clone(), why));
                    lost.insert(c.id.clone());
                }
            }
            // Wait for the next poll or the end of a hold.
            let mut until = live.iter().map(|l| l.next).min();
            if !queue.is_empty() && live.len() < self.concurrency && out.stopped.is_none() {
                until = Some(until.map_or(hold, |u| u.min(hold)));
            }
            if let Some(u) = until {
                let now = Instant::now();
                if u > now {
                    std::thread::sleep(u - now);
                }
            }
        }
        Ok(out)
    }
}

/// The calls `--only` selects, with the references they need and
/// haven't got.
/// A piece's `@outline`: its figure in flat black on white, the same size
/// (the backdrop is magenta, or white when the piece was sent in gray).
pub(crate) fn outline_of(img: &Rgba, gray: bool) -> Rgba {
    let mut sil = img.clone();
    for p in &mut sil.pixels {
        *p = if p[3] >= 128 && p[..3] != [255, 0, 255] && !(gray && p[..3] == [255, 255, 255]) {
            [0, 0, 0, 255]
        } else {
            [255, 255, 255, 255]
        };
    }
    sil
}

/// The grey of a guide's shape ([`guide_of`]).
pub(crate) const GUIDE_GREY: u8 = 200;

/// A piece's `@outline` as a guide (GitHub issue 221): `sil` is the flat
/// black shape of `img` ([`outline_in`]); the shape becomes light grey and
/// the pixels of the figure's darkest pen, the lines the original's artist
/// drew, stay black. A model shown the flat black shape copied its black
/// into a limb it could not make out (a raised arm came back solid black
/// in 8 of 14 calls; with the guide in none of 25, issue 220). A figure
/// whose darkest pen is not dark (its channels sum to 150 or more) has no
/// such lines, and its guide is the grey shape alone.
pub(crate) fn guide_of(img: &Rgba, sil: &Rgba) -> Rgba {
    let sum = |p: [u8; 4]| u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]);
    let inside = |i: usize| sil.pixels[i][..3] == [0, 0, 0];
    let dark = (0..img.pixels.len())
        .filter(|&i| inside(i))
        .map(|i| img.pixels[i])
        .min_by_key(|&p| sum(p))
        .filter(|&p| sum(p) < 150);
    let mut out = sil.clone();
    for i in 0..out.pixels.len() {
        if inside(i) && dark.is_none_or(|d| img.pixels[i][..3] != d[..3]) {
            out.pixels[i] = [GUIDE_GREY, GUIDE_GREY, GUIDE_GREY, 255];
        }
    }
    out
}

/// A piece's `@outline` cut from the pose's figure box alone (`within`,
/// `[x, y, w, h]` in the piece's pixels): everything outside the box is
/// backdrop, so what the game draws itself is not in the silhouette. With
/// no box, the whole piece's outline.
pub(crate) fn outline_in(img: &Rgba, gray: bool, within: Option<[u32; 4]>) -> Rgba {
    let mut sil = outline_of(img, gray);
    if let Some([bx, by, bw, bh]) = within {
        for y in 0..sil.height {
            for x in 0..sil.width {
                if x < bx || y < by || x >= bx + bw || y >= by + bh {
                    sil.set(x, y, [255, 255, 255, 255]);
                }
            }
        }
    }
    sil
}

/// Where a box of a picture `w` by `h` is once the picture is turned `deg`
/// degrees clockwise, as [`turn`] turns it.
fn turn_box(b: [u32; 4], (w, h): (u32, u32), deg: u32) -> [u32; 4] {
    let [x, y, bw, bh] = b;
    match deg % 360 {
        90 => [h.saturating_sub(y + bh), x, bh, bw],
        180 => [w.saturating_sub(x + bw), h.saturating_sub(y + bh), bw, bh],
        270 => turn_box(turn_box(b, (w, h), 180), (w, h), 90),
        _ => b,
    }
}

/// A pose's figure box (`b`, in its original's pixels, the original `orig`
/// pixels) as shares of its piece as sent, `[x0, y0, x1, y1]` from 0 to 1:
/// the piece is the original's shape, or that shape padded with backdrop,
/// centred, to the `sent` size's shape.
fn figure_region(orig: [u32; 2], b: [u32; 4], sent: (u32, u32)) -> [f64; 4] {
    let (ow, oh) = (f64::from(orig[0].max(1)), f64::from(orig[1].max(1)));
    let own = ow / oh;
    let padded = f64::from(sent.0.max(1)) / f64::from(sent.1.max(1));
    // The original's share of the padded picture, across and down.
    let (kx, ky) = if padded > own {
        (own / padded, 1.0)
    } else {
        (1.0, padded / own)
    };
    let (ox, oy) = ((1.0 - kx) / 2.0, (1.0 - ky) / 2.0);
    [
        ox + f64::from(b[0]) / ow * kx,
        oy + f64::from(b[1]) / oh * ky,
        ox + f64::from(b[0] + b[2]) / ow * kx,
        oy + f64::from(b[1] + b[3]) / oh * ky,
    ]
}

/// The cells on the make-again list `gp theme fit --large` wrote into the
/// sheets folder, each once, in the list's order. An error when there is
/// no list or nothing on it: nothing to make again.
fn again_cells(sheets: &Path) -> Result<Vec<String>> {
    let list = crate::theme_fit_large::read_make_again(sheets)?;
    let mut cells: Vec<String> = Vec::new();
    for a in list {
        if !cells.contains(&a.cell) {
            cells.push(a.cell);
        }
    }
    if cells.is_empty() {
        bail!(
            "--enhance --again with no --only makes the cells `gp theme fit --large` listed in {}, and there is nothing on it: every picture fitted matched its outline, or no fit ran on these sheets. Name the cells with --only",
            gp_mcp::pose::real(&sheets.join(crate::theme_fit_large::MAKE_AGAIN)).display()
        );
    }
    Ok(cells)
}

/// The calls of `--enhance`: for each cell `only` names (a cell, or every
/// cell of a slot or sheet), its piece of the original drawn by `gp theme
/// look piece` into RUN/pieces, and a gen4_image_turbo call sending only
/// that piece, its result pasted into the cell. A cell with no board
/// picture is left out, and said. `bank_of` says the colour bank a pose
/// is cut in (GitHub issue 137): none for the colours the game showed it
/// in most, as before, and an error for a pose of several banks with
/// none said, which is left out with the error's words.
#[allow(clippy::too_many_arguments)]
fn enhance_calls(
    m: &Manifest,
    only: &[String],
    game: &Path,
    run: &Path,
    sheet: Option<&Path>,
    model: &str,
    quality: &str,
    theme: Option<&Path>,
    leave_out: &[String],
    slices: u32,
    rotate: u32,
    gray: bool,
    words: Option<&str>,
    poses: &BTreeMap<String, String>,
    part_box: Option<[u32; 4]>,
    add: Option<&str>,
    silhouette: bool,
    characters: &[String],
    beside_approved: bool,
    bank_of: &dyn Fn(&str) -> Result<Option<u8>, String>,
) -> Result<(Vec<Call>, Vec<String>)> {
    // The game's own template and its slots' lines, from its words file.
    let kit_words = crate::theme_words::load(game).ok().flatten();
    // The --character tags, which may name the character a cell is of,
    // for its own frame words.
    let tags: Vec<String> = characters
        .iter()
        .map(|c| {
            c.split_once('=')
                .map_or(c.as_str(), |x| x.0)
                .replace('_', " ")
        })
        .collect();
    let template = kit_words
        .as_ref()
        .and_then(|w| w.enhance.as_ref())
        .map(|e| e.template.clone());
    if words.is_some() && template.is_some() {
        bail!(
            "--enhance-words would replace the game's template ([enhance] template in its words file), and with it the lighting and edges every frame shares: add a line with --enhance-add, or change the template"
        );
    }
    let slot_line = |slot: &str| {
        kit_words
            .as_ref()
            .and_then(|w| w.art.iter().find(|a| a.id == slot))
            .and_then(|a| a.enhance.clone())
    };
    let words = words.or(template.as_deref());
    let theme_px = theme_scale(theme);
    // The pictures the theme already draws, by name (`pic NAME ...`).
    let theirs: BTreeSet<String> = theme
        .and_then(|t| {
            fs::read_to_string(t.join("theme").join("art.txt"))
                .or_else(|_| fs::read_to_string(t.join("art.txt")))
                .ok()
        })
        .map(|t| {
            t.lines()
                .filter_map(|l| l.trim().strip_prefix("pic "))
                .filter_map(|r| r.split_whitespace().next().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    if only.is_empty() {
        bail!(
            "--enhance takes --only: the cells, slots or sheets to make from the original's frames (or --again alone: the cells `gp theme fit --large` listed to make again)"
        );
    }
    let mut cells: Vec<String> = Vec::new();
    // `CELL#sK` asks for one section of a frame cut with --slices.
    let wanted: BTreeSet<String> = only.iter().filter(|o| o.contains("#s")).cloned().collect();
    let only: Vec<String> = only
        .iter()
        .map(|o| o.split("#s").next().unwrap_or(o).to_owned())
        .collect();
    for o in &only {
        let before = cells.len();
        for (id, (c, sheet, _)) in &m.cells {
            let bare = sheet.split_once(':').map_or(sheet.as_str(), |x| x.1);
            if (id == o || c.slot == *o || bare == o || sheet == o) && !cells.contains(id) {
                cells.push(id.clone());
            }
        }
        if cells.len() == before {
            bail!("--only {o}: no cell, slot or sheet of that name in sheets.json");
        }
    }
    // With --theme the piece shows each picture as the theme draws it in
    // play, its cut rules kept and its `also` props left out (`gp theme
    // look piece --theme`); only --leave-out leaves a whole picture out.
    drop(theirs);
    let theirs: BTreeSet<String> = leave_out.iter().cloned().collect();
    // The piece is cut through the theme's cut rules alone: never its own
    // new pictures (owner 2026-11-29: R02 was sent the enhanced bartender as
    // its original) nor its props (R07/R08 were sent the theme's glass and
    // tap, and the model drew the mug back however it was told not to).
    let piece_theme = match theme {
        Some(t) => Some(cut_rules_only(t, run)?),
        None => None,
    };
    let theme_folder = theme;
    let theme = piece_theme.as_ref().map(|t| t.0.as_path());
    let mut calls = Vec::new();
    let mut said = Vec::new();
    let pieces = run.join("pieces");
    for id in cells {
        // A pose approved in the pose editor is locked (gp_mcp::pose),
        // but for the page's remake, which keeps the approval as it is.
        if !beside_approved && gp_mcp::pose::approved(run, &id) {
            said.push(format!(
                "{id}: approved in the pose editor, so locked: no call for it"
            ));
            continue;
        }
        let Some(mut call) = m.cell_call(&id, 0) else {
            continue;
        };
        let (c, _, _) = &m.cells[&id];
        // The piece is the original's body exactly, so its result goes where
        // fit cuts the body from, not over the whole cell (owner 2026-11-29:
        // a full figure in a cell taller than its body lost its head in fit).
        if let (Some(b), Some(p)) = (c.body, call.paste.as_mut()) {
            p.clear = Some(p.rect);
            p.rect = b;
            // A part of the figure goes into its part of the body box, and
            // only there is cleared: the cell's other parts stay.
            if let Some([x, y, w, h]) = part_box {
                let size = if c.size == [0, 0] { [32, 32] } else { c.size };
                let sub = [
                    b[0] + x * b[2] / size[0].max(1),
                    b[1] + y * b[3] / size[1].max(1),
                    w * b[2] / size[0].max(1),
                    h * b[3] / size[1].max(1),
                ];
                p.rect = sub;
                p.clear = Some(sub);
            }
        }
        let tag = match part_box {
            Some([x, y, w, h]) => format!("{id}#b{x}-{y}-{w}-{h}"),
            None => id.clone(),
        };
        let parts = piece_parts(c, &theirs);

        if parts.iter().all(|p| !p.starts_with("sprite-")) {
            said.push(format!("{id}: no board sprite to enhance, left out"));
            continue;
        }
        // The pose's colour bank: its piece, and so its original, its
        // outline and its call, are of the one character the bank draws.
        let bank = match bank_of(&id) {
            Ok(b) => b,
            Err(e) => {
                said.push(format!("{id}: {e}. No call for it"));
                continue;
            }
        };
        let parts = match bank {
            Some(k) => banked_parts(parts, k),
            None => parts,
        };
        // An original kept from another cut (other colours) that
        // candidates were made from stays as it is: they are compared
        // with it. One no candidate was made from is cut again.
        let leave_original = bank.is_some()
            && gp_mcp::pose::original_path(run, &id).is_file()
            && !gp_mcp::pose::candidates(run, &id).is_empty()
            && crate::theme_pose_refs::read_made(run, &id)
                .last()
                .is_none_or(|m| m.parts != parts);
        // A cell that is a part of its picture is cut through a view of
        // its own: the theme's rules for that picture left out, and the
        // rest of the picture hidden.
        let part_view = match (part_of(c), theme_folder) {
            (None, _) => None,
            (Some(part), Some(t)) => Some(cut_rules_for(t, run, Some(part))?),
            (Some(_), None) => {
                said.push(format!("{id}: {NO_THEME_FOR_A_PART}. No call for it"));
                continue;
            }
        };
        let theme = part_view.as_ref().map(|t| t.0.as_path()).or(theme);
        let piece = pieces.join(format!("{}.png", safe(&tag)));
        let o = look_piece(
            game,
            &parts,
            sheet,
            theme,
            (!c.parts.is_empty()).then_some(c.size),
            &piece,
        )?;
        if !o.status.success() {
            said.push(format!(
                "{id}: no piece ({}), left out",
                String::from_utf8_lossy(&o.stderr).trim()
            ));
            continue;
        }
        // The piece's pixels to a game pixel, for the grid ({grid}).
        let piece_k = png_size(&piece).map_or(1, |(w, _)| piece_scale(c.size, w));
        // The scale the piece was drawn at, as the command said it: not
        // `piece_k` when a part reaches past the cell's size.
        let drawn = drawn_scale(&String::from_utf8_lossy(&o.stdout));
        // Only the box of the figure, when one is asked for.
        if let Some([x, y, w, h]) = part_box {
            let img = Rgba::load(&piece).map_err(|e| anyhow!("{}: {e}", piece.display()))?;
            let size = if c.size == [0, 0] { [32, 32] } else { c.size };
            let k = (img.width / size[0].max(1)).max(1);
            let cut = crate::theme_sheet::crop(
                &img,
                [
                    x * k,
                    y * k,
                    (w * k).min(img.width.saturating_sub(x * k)),
                    (h * k).min(img.height.saturating_sub(y * k)),
                ],
            );
            fs::write(&piece, cut.png())?;
        }
        // Where the piece's own figure sits in it, so its result's figure is
        // fitted there in the cell, not its whole picture (a model's margins).
        if let (Some(p), Ok(img)) = (call.paste.as_mut(), Rgba::load(&piece)) {
            let solid = |q: [u8; 4]| q[3] >= 128 && q[..3] != [255, 0, 255];
            let (mut x0, mut y0, mut x1, mut y1) = (u32::MAX, u32::MAX, 0, 0);
            for yy in 0..img.height {
                for xx in 0..img.width {
                    if solid(img.get(xx, yy)) {
                        x0 = x0.min(xx);
                        y0 = y0.min(yy);
                        x1 = x1.max(xx + 1);
                        y1 = y1.max(yy + 1);
                    }
                }
            }
            if x1 > x0 && y1 > y0 {
                let [rx, ry, rw, rh] = p.rect;
                let (iw, ih) = (f64::from(img.width), f64::from(img.height));
                p.fit_to = Some([
                    rx + (f64::from(x0) / iw * f64::from(rw)) as u32,
                    ry + (f64::from(y0) / ih * f64::from(rh)) as u32,
                    (f64::from(x1 - x0) / iw * f64::from(rw)).round().max(1.0) as u32,
                    (f64::from(y1 - y0) / ih * f64::from(rh)).round().max(1.0) as u32,
                ]);
            }
        }
        // The ground the piece is sent on, for the paste to clear.
        if let Some(p) = call.paste.as_mut() {
            p.ground = gp_mcp::layers::ground_of(run, &id);
        }
        // The whole frame as the pose editor shows it, before it is
        // turned or padded for the model.
        if leave_original {
            said.push(format!(
                "{id}: the original the pose editor shows was cut in other colours than colour bank {}, and candidates were made from it, so it stays as it is. This call sends the piece in bank {}",
                bank.unwrap_or(0),
                bank.unwrap_or(0)
            ));
        } else if part_box.is_none()
            && let Err(e) = keep_frame(run, &id, &piece, piece_k, call.paste.as_ref())
        {
            said.push(format!("{id}: the pose editor's original not kept: {e}"));
        }
        // The pose's own figure box, when its record has one (GitHub issue
        // 109): the result's figure goes onto it, and `@outline` is cut
        // from it. The frame kept above holds the paste without it, so a
        // box cleared later is the old placement again. `fig` is the box
        // in the piece's pixels, followed through the turn and the padding.
        let mut figure_box: Option<[u32; 4]> = None;
        if part_box.is_none()
            && let Some(b) = gp_mcp::pose::read(run, &id).and_then(|r| r.figure_box)
            && let Some((pw, ph)) = png_size(&piece)
        {
            let orig = [(pw / piece_k).max(1) * 4, (ph / piece_k).max(1) * 4];
            if let Some(p) = call.paste.as_mut() {
                p.fit_to = Some(box_in_rect(p.rect, orig, b));
                p.figure = true;
            }
            figure_box = Some(b);
        }
        // The piece and its outline as they are sent ([`sent_pictures`]):
        // turned or grayed, padded to the output's shape and enlarged in
        // whole pixels. `gp theme pose refs` makes them again by the same
        // steps (GitHub issue 129).
        let raw = Rgba::load(&piece).map_err(|e| anyhow!("{}: {e}", piece.display()))?;
        let sending = Sending {
            piece_k,
            figure_box,
            rotate,
            gray,
            model,
            ratio: None,
            enlarge: slices <= 1,
            // The theme's own choice (prompts/theme.toml's outline_lines),
            // with its sentence about @outline.
            lines: gp_mcp::layers::read(run).is_some_and(|l| l.theme.outline_lines),
            // The character's own ground, when it is not magenta.
            ground: gp_mcp::layers::ground_of(run, &id),
        };
        let sent = sent_pictures(&raw, &sending);
        // What made the pair, beside the pose's record, so it is made
        // again from a ROM with no search (`poses/CELL.origs.jsonl`).
        if part_box.is_none() {
            let rules = theme
                .and_then(|t| fs::read_to_string(t.join("theme").join("art.txt")).ok())
                .map(|t| t.lines().map(str::to_owned).collect());
            let least = (!c.parts.is_empty()).then_some(c.size);
            let made =
                crate::theme_pose_refs::made_of(&sent, &sending, &parts, least, rules, drawn);
            if let Err(e) = crate::theme_pose_refs::note_made(run, &id, &made) {
                said.push(format!("{id}: what made its original not kept: {e}"));
            }
        }
        // The piece's own file stays on magenta, as every reader of it
        // takes it (the outline score, the pose editor's original); a
        // piece sent on another ground goes from a file of its own.
        let mut orig_sent = piece.clone();
        if sending.ground.is_some() && !gray {
            let plain = sent_pictures(
                &raw,
                &Sending {
                    ground: None,
                    ..sending
                },
            );
            if plain.piece != raw {
                fs::write(&piece, plain.piece.png())?;
            }
            orig_sent = pieces.join(format!("{}.ground.png", safe(&tag)));
            fs::write(&orig_sent, sent.piece.png())?;
        } else if sent.piece != raw {
            fs::write(&piece, sent.piece.png())?;
        }
        let outline = pieces.join(format!("{}.outline.png", safe(&tag)));
        fs::write(&outline, sent.outline.png())?;
        let ratio = sent.ratio.as_str();
        call.id = format!("enhance:{tag}");
        call.ratio = ratio.to_owned();
        call.model = model.to_owned();
        if model != "gpt_image_2" {
            call.credits = rw::credits(model, &call.ratio, None, 1).unwrap_or(call.credits);
            call.quality = None;
            call.background = None;
        }
        if model == "gpt_image_2" {
            call.quality = Some(quality.to_owned());
            call.background = Some("opaque".into());
            call.credits = match quality {
                "low" => 1,
                "medium" => 5,
                _ => 20,
            };
        }
        call.refs = vec![
            ("orig".to_owned(), Source::File(orig_sent)),
            ("outline".to_owned(), Source::File(outline)),
        ];
        // The owner, 2026-11-28: the reference and a short ask, nothing
        // else. Longer prompts (style, silhouette, framing) made each model
        // redraw the figure its own way.
        // The owner's words, 2026-11-28, tried on a ported game theme's first guest:
        // with Seedream 5.5, the piece turned 90 degrees and the approved
        // frame as --character, the character, pose and outline hold.
        call.prompt = words.unwrap_or("@orig is 8-bit art. Enhance it into 64-bit art, in the style of popular artwork on the SNES with smoother lines and shading. Preserve the original anatomical structure and outlines. Keep the figure the same size, filling the picture exactly as @orig does. Take the face's expression from @orig, not from the character reference. Light every frame the same way: a soft warm key light from the upper left, highlights inside the shapes, soft shadows falling to the lower right. Keep @orig's flat magenta background exactly as it is: the figure's edge against it is a hard, dark outline, with no anti-aliasing, no background color blended into the figure, and no glow, halo or light rim along the outline.").to_owned();

        // The silhouette goes too when asked for: a pose far from standing
        // (running, lying flat, hopping) drifted without it (owner
        // 2026-11-29: "THE POSE MATTERS").
        if silhouette {
            call.prompt.push_str(" @outline is @orig's exact silhouette in black: the figure fills that shape exactly, every limb, hand and the head where @outline has them.");
        } else {
            call.refs.truncate(1);
        }
        // The frame's own words (the kit's [art.frames]): its pose and
        // expression, so a character's reference doesn't set its face.
        if words.is_none() || words.is_some_and(|w| w.contains("{pose}")) {
            // The kit's words as they are now, else the sheet's copy; whole
            // (frame words have colons of their own).
            let pose = poses.get(&c.cell).map_or(c.pose.as_str(), String::as_str);
            // The character's own words for the frame first (`gp theme
            // words frame --character`), else the cell's.
            let own = crate::theme_frame_words::enhance_pose(
                kit_words.as_ref(),
                &c.slot,
                c.frame_names.first().map_or("", String::as_str),
                pose,
                &tags,
            );
            let pose = own.as_deref().unwrap_or(pose);
            let pose = pose.trim_end_matches(", the whole figure in one picture");
            if !pose.is_empty() {
                if call.prompt.contains("{pose}") {
                    call.prompt = call.prompt.replace("{pose}", pose);
                } else {
                    call.prompt
                        .push_str(&format!(" Pose and expression, as in @orig: {pose}."));
                }
            }
        }
        if let Some(l) = slot_line(&c.slot) {
            call.prompt.push_str(&format!(" {}", l.trim()));
        }
        if let Some(l) = add {
            call.prompt.push_str(&format!(" {}", l.trim()));
        }
        // The fixed pixel grid, where the words ask for it (owner
        // 2026-11-29): the piece as sent, the output's size and the
        // theme's scale say how many art pixels the picture is and how
        // many output pixels each is.
        if call.prompt.contains("{grid}") {
            let grid = pixel_grid(
                png_size(&piece).unwrap_or((1, 1)),
                piece_k,
                ratio_size(ratio),
                theme_px,
            );
            call.prompt = call.prompt.replace("{grid}", &grid.words());
        }
        if let Some(d) = call.out.parent() {
            call.out = d.join(format!("{}.enhanced.png", safe(&tag)));
        }
        if slices > 1 {
            let all = sections(&call, &piece, slices, model)?;
            let mine: Vec<Call> = all
                .into_iter()
                .filter(|s| {
                    let short = s.id.trim_start_matches("enhance:");
                    !wanted.iter().any(|w| w.starts_with(&format!("{id}#s")))
                        || wanted.contains(short)
                })
                .collect();
            calls.extend(mine);
        } else {
            calls.push(call);
        }
    }
    // Each reference picture a call sends is charged too (seedream5.5).
    for c in &mut calls {
        c.credits += rw::reference_credits(&c.model, c.refs.len());
    }
    Ok((calls, said))
}

/// The fixed pixel grid an enhanced frame is drawn on (enhance-pixel-grid):
/// the picture sent, `piece` pixels at `k` a game pixel, made into `out`
/// pixels, for a theme drawing `scale` of its pixels a game pixel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct PixelGrid {
    /// The picture in the theme's pixels, across and down.
    pub cells: [u32; 2],
    /// Output pixels to a theme pixel.
    pub px: f64,
    /// Theme pixels to a game pixel.
    pub scale: u32,
}

/// The grid of a piece `piece` pixels big at `k` pixels a game pixel, made
/// into a picture `out` pixels big, for a theme of `scale`.
pub(crate) fn pixel_grid(piece: (u32, u32), k: u32, out: (u32, u32), scale: u32) -> PixelGrid {
    let (k, scale) = (k.max(1), scale.max(1));
    let cells = [
        ((piece.0 * scale + k / 2) / k).max(1),
        ((piece.1 * scale + k / 2) / k).max(1),
    ];
    PixelGrid {
        cells,
        px: f64::from(out.0) / f64::from(cells[0]),
        scale,
    }
}

impl PixelGrid {
    /// The words `{grid}` stands for in the enhance template.
    pub(crate) fn words(&self) -> String {
        let px = format!("{:.2}", self.px);
        let px = px.trim_end_matches('0').trim_end_matches('.');
        let s = self.scale;
        format!(
            "Draw on a fixed pixel grid aligned with @orig's pixels: the picture is {} by {} art pixels, each a square of {px} by {px} output pixels, and each pixel of @orig's art is {s} by {s} art pixels. Every art pixel is one flat colour, with no detail, edge or shading finer than one art pixel.",
            self.cells[0], self.cells[1]
        )
    }
}

/// The theme's scale: its art.txt's `scale N` line (theme/art.txt, or
/// art.txt in the folder given), 1 when it has none.
pub(crate) fn theme_scale(theme: Option<&Path>) -> u32 {
    theme
        .and_then(|t| {
            fs::read_to_string(t.join("theme").join("art.txt"))
                .or_else(|_| fs::read_to_string(t.join("art.txt")))
                .ok()
        })
        .and_then(|t| {
            t.lines()
                .find_map(|l| l.trim().strip_prefix("scale ")?.trim().parse::<u32>().ok())
        })
        .unwrap_or(1)
        .max(1)
}

/// The output's size in pixels from a ratio (`1024:1536`).
fn ratio_size(ratio: &str) -> (u32, u32) {
    ratio
        .split_once(':')
        .and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)))
        .unwrap_or((1024, 1024))
}

/// A view of a large-art theme (`DIR/theme/art.txt`) holding only its cut
/// rules (`#+ recolor`, and those fit switched off as `# fit-cut recolor`),
/// with its scale and limit, in a folder of this call's own under
/// `RUN/piece-themes`: what `gp theme look piece --theme` cuts an enhance
/// piece through, so the piece is the game's own sprites with the theme's
/// cuts made and nothing of the theme drawn in. The theme's other files are
/// linked, not copied. The folder goes when the view is dropped.
///
/// Every call used to build the one folder `RUN/piece-theme`, removing it
/// first: two calls for different poses of a run started together (the pose
/// editor's GENERATE, each in its own thread) took turns removing and
/// filling it, and the one that linked a file the other had just linked
/// ended with only "File exists (os error 17)" (GitHub issue 104).
pub(crate) struct PieceTheme(pub(crate) PathBuf);

impl Drop for PieceTheme {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn cut_rules_only(theme: &Path, run: &Path) -> Result<PieceTheme> {
    cut_rules_for(theme, run, None)
}

/// A part of a picture: the picture's name, the boxes of it that are the
/// part (`[x0, y0, x1, y1]`, both corners inside) and the picture's size.
pub(crate) type PartOf<'a> = (&'a str, &'a [[u32; 4]], [u32; 2]);

/// The cut rules that leave only `boxes` of the picture `name`, `size`
/// game pixels: a `#+ recolor NAME box=... 1=- ... 15=-` line for each
/// rectangle of the rest, rows of equal gaps joined. They hide every pen
/// outside the boxes, as a theme's own cut rule hides a prop.
pub(crate) fn part_rules(name: &str, boxes: &[[u32; 4]], size: [u32; 2]) -> Vec<String> {
    let size = if size == [0, 0] { [32, 32] } else { size };
    let inside = |x: u32, y: u32| {
        boxes
            .iter()
            .any(|b| x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3])
    };
    // Each row's runs of pixels outside every box.
    let runs = |y: u32| -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        let mut from: Option<u32> = None;
        for x in 0..size[0] {
            match (inside(x, y), from) {
                (false, None) => from = Some(x),
                (true, Some(a)) => {
                    out.push((a, x - 1));
                    from = None;
                }
                _ => {}
            }
        }
        if let Some(a) = from {
            out.push((a, size[0] - 1));
        }
        out
    };
    let pens: String = (1..16).map(|p| format!(" {p}=-")).collect();
    let mut lines = Vec::new();
    let mut y = 0;
    while y < size[1] {
        let here = runs(y);
        let mut end = y;
        while end + 1 < size[1] && runs(end + 1) == here {
            end += 1;
        }
        for (a, b) in here {
            lines.push(format!("#+ recolor {name} box={a},{y},{b},{end}{pens}"));
        }
        y = end + 1;
    }
    lines
}

/// [`cut_rules_only`], and with `part` the view a part of a picture is
/// cut through: the theme's own cut rules for that picture are left out
/// (they hide the part, which the theme draws apart), and
/// [`part_rules`] hide the rest of it.
pub(crate) fn cut_rules_for(theme: &Path, run: &Path, part: Option<PartOf>) -> Result<PieceTheme> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let src = theme.join("theme");
    let art = fs::read_to_string(src.join("art.txt"))
        .with_context(|| format!("reading {}", src.join("art.txt").display()))?;
    let of_part =
        |rule: &str| part.is_some_and(|(name, ..)| rule.split_whitespace().next() == Some(name));
    let mut kept: Vec<String> = art
        .lines()
        .filter_map(|l| {
            let t = l.trim_start();
            if let Some(r) = t.strip_prefix("# fit-cut recolor ") {
                (!of_part(r)).then(|| format!("#+ recolor {r}"))
            } else if let Some(r) = t.strip_prefix("#+ recolor ") {
                (!of_part(r)).then(|| t.to_owned())
            } else if t.starts_with("gp-art ") || t.starts_with("scale ") || t.starts_with("limit ")
            {
                Some(t.to_owned())
            } else {
                None
            }
        })
        .collect();
    if let Some((name, boxes, size)) = part {
        kept.extend(part_rules(name, boxes, size));
    }
    // A folder no other call has: this process's id and a count of its
    // own, so two threads of gp serve and two gp processes never share one.
    let out = run.join("piece-themes").join(format!(
        "{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let dst = out.join("theme");
    // One a process that ended left under the same name.
    if out.exists() {
        fs::remove_dir_all(&out).with_context(|| format!("removing {}", out.display()))?;
    }
    fs::create_dir_all(&dst).with_context(|| format!("making {}", dst.display()))?;
    let view = PieceTheme(out.clone());
    #[cfg(unix)]
    let link = |from: PathBuf, to: PathBuf| {
        std::os::unix::fs::symlink(&from, &to)
            .with_context(|| format!("linking {} to {}", to.display(), from.display()))
    };
    for e in fs::read_dir(&src)?.flatten() {
        let name = e.file_name();
        if name != "art.txt" {
            #[cfg(unix)]
            link(e.path(), dst.join(&name))?;
        }
    }
    for e in fs::read_dir(theme)?.flatten() {
        let name = e.file_name();
        if name != "theme" {
            #[cfg(unix)]
            link(e.path(), out.join(&name))?;
        }
    }
    let art = dst.join("art.txt");
    fs::write(&art, kept.join("\n") + "\n")
        .with_context(|| format!("writing {}", art.display()))?;
    Ok(view)
}

/// Said of a cell that is a part of its picture when the run cuts its
/// pieces through no theme.
pub(crate) const NO_THEME_FOR_A_PART: &str = "it is a part of its picture, which is cut out by cut rules, and the run cuts its pieces through no theme (its enhance options name none), so there is no art.txt to give the rules a format and a scale";

/// What a cell is a part of, when it is one ([`Cell::only`]): its one
/// picture, its boxes and its size.
pub(crate) fn part_of(c: &Cell) -> Option<PartOf<'_>> {
    if c.only.is_empty() {
        return None;
    }
    let name = c.pictures.first()?.first()?;
    let name = gp_look::board::split_banked(name).map_or(name.as_str(), |(base, _)| base);
    Some((name, &c.only, c.size))
}

/// A cell's pictures as `gp theme look piece` takes them: each part of its
/// figure at its place, less the pictures in `leave_out`, or its first
/// picture alone for a cell with no parts.
pub(crate) fn piece_parts(c: &Cell, leave_out: &BTreeSet<String>) -> Vec<String> {
    if c.parts.is_empty() {
        c.pictures
            .first()
            .and_then(|p| p.first())
            .map(|p| vec![format!("{p}@0,0")])
            .unwrap_or_default()
    } else {
        c.parts
            .iter()
            .filter(|p| !leave_out.contains(&p.picture))
            .map(crate::theme_board_kit::FigurePart::piece_arg)
            .collect()
    }
}

/// The scale `gp theme look piece` says it drew at ("N times the
/// game's"), from its output.
pub(crate) fn drawn_scale(said: &str) -> Option<u32> {
    let (before, _) = said.split_once(" times the game's")?;
    before.rsplit([' ', ',']).next()?.parse().ok()
}

/// A piece's pixels to a game pixel, for a piece `w` pixels wide of a cell
/// of `size` game pixels.
pub(crate) fn piece_scale(size: [u32; 2], w: u32) -> u32 {
    let size = if size == [0, 0] { [32, 32] } else { size };
    (w / size[0].max(1)).max(1)
}

/// The largest whole factor at which a piece `w` by `h` fits the output
/// `ratio` names (`W:H` pixels; `auto_1k`, `auto_1.5k`, `auto_2k`: about
/// that many pixels a side squared, in the piece's own shape); 1 when none
/// fits.
pub(crate) fn upscale_factor(w: u32, h: u32, ratio: &str) -> u32 {
    let (w, h) = (w.max(1), h.max(1));
    if let Some(side) = ratio.strip_prefix("auto_") {
        let side = match side {
            "1.5k" => 1536.0,
            "2k" => 2048.0,
            _ => 1024.0,
        };
        ((side * side) / f64::from(w * h)).sqrt().floor() as u32
    } else {
        let (ow, oh) = ratio
            .split_once(':')
            .and_then(|(x, y)| Some((x.parse::<u32>().ok()?, y.parse::<u32>().ok()?)))
            .unwrap_or((w, h));
        (ow / w).min(oh / h)
    }
    .max(1)
}

/// The ratio an enhance call of `model` asks for, for a piece `w` by `h`:
/// `auto_1k` for a model that sizes its picture to the reference's own
/// shape, else the model's ratio nearest the piece's shape.
pub(crate) fn enhance_ratio(model: &str, w: u32, h: u32) -> &'static str {
    let want = f64::from(w) / f64::from(h.max(1));
    if rw::ratios(model).contains(&"auto_1k") {
        return "auto_1k";
    }
    rw::ratios(model)
        .iter()
        .min_by(|a, b| {
            let r = |s: &str| {
                let (x, y) = s.split_once(':').unwrap_or(("1", "1"));
                x.parse::<f64>().unwrap_or(1.0) / y.parse::<f64>().unwrap_or(1.0)
            };
            (r(a) - want).abs().total_cmp(&(r(b) - want).abs())
        })
        .copied()
        .unwrap_or("1024:1024")
}

/// How a piece of the original becomes the pictures an enhance call sends.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sending<'a> {
    /// The piece's pixels to a game pixel.
    pub piece_k: u32,
    /// The pose's figure box, in its original's pixels at 4 a game pixel.
    pub figure_box: Option<[u32; 4]>,
    /// Degrees the piece is turned clockwise.
    pub rotate: u32,
    /// The piece in gray on white.
    pub gray: bool,
    /// The model the call goes to: it names the ratio when `ratio` is None.
    pub model: &'a str,
    /// The ratio asked for, when it is known (a record's own).
    pub ratio: Option<&'a str>,
    /// Whether the two are enlarged to the output's size (no slices).
    pub enlarge: bool,
    /// The outline as a guide ([`guide_of`]): the figure's shape in grey
    /// with the original's own dark lines inside it, in place of the flat
    /// black shape (GitHub issue 221).
    pub lines: bool,
    /// The ground the piece is sent on in magenta's place, a character's
    /// own (`gp_mcp::layers::Words::ground`, GitHub issue 223). The
    /// outline is the same either way. Not for a piece sent in gray,
    /// whose ground is white.
    pub ground: Option<[u8; 3]>,
}

/// What an enhance call sends for a pose: `@orig`, `@outline` and the ratio.
#[derive(Debug, Clone)]
pub(crate) struct SentPictures {
    pub piece: Rgba,
    pub outline: Rgba,
    pub ratio: String,
}

/// The pictures an enhance call sends, from the piece `gp theme look
/// piece` drew (`raw`). The one place these steps are: `gp theme generate
/// --enhance` sends what this gives, and `gp theme pose refs` makes a
/// record's `orig` and `outline` again with it (GitHub issue 129).
///
/// The steps, in order. The piece is turned and grayed when asked. A model
/// that sizes its picture to the reference's own shape (Seedream's
/// auto_1k) gets the piece as it is, unpadded, as Runway's own page asks
/// for it (owner 2026-11-29: R02 from the editor came back a cartoon where
/// the same model on Runway's page gave pixel art; the editor padded the
/// 1:2 crop to 800:1424). For any other ratio the piece is padded with its
/// backdrop to the output's own shape, centred, so the picture sent and
/// the picture made line up point for point (owner 2026-11-29: a 1:2 crop
/// made into 2:3 came back a smaller figure). The outline is the figure as
/// a flat black shape on white, the same size, cut from the figure box
/// alone when the pose has one; with `lines` it is a guide, the shape in
/// grey with the original's dark lines inside ([`guide_of`]). Both are then enlarged to the output's
/// size, each pixel a block of whole pixels, so Runway never enlarges a
/// small sprite with smoothing (owner 2026-11-29: R01 from the scratch
/// build, which did this, came back pixel art; R02 from the editor, which
/// sent the 128 by 256 crop, came back a smooth cartoon).
pub(crate) fn sent_pictures(raw: &Rgba, how: &Sending) -> SentPictures {
    let (rotate, gray) = (how.rotate, how.gray);
    // The figure box in the piece's pixels, followed through the turn and
    // the padding.
    let mut fig = how.figure_box.map(|b| b.map(|v| v * how.piece_k / 4));
    let mut piece = raw.clone();
    if rotate != 0 || gray {
        fig = fig.map(|b| turn_box(b, (piece.width, piece.height), rotate));
        piece = turn(&piece, rotate);
        if gray {
            for p in &mut piece.pixels {
                *p = if p[..3] == [255, 0, 255] {
                    [255, 255, 255, 255]
                } else {
                    let l = ((u32::from(p[0]) * 30 + u32::from(p[1]) * 59 + u32::from(p[2]) * 11)
                        / 100) as u8;
                    [l, l, l, 255]
                };
            }
        }
    }
    let ratio = how.ratio.map_or_else(
        || enhance_ratio(how.model, piece.width, piece.height.max(1)).to_owned(),
        str::to_owned,
    );
    if !ratio.starts_with("auto") {
        let (rw_, rh_) = ratio
            .split_once(':')
            .and_then(|(x, y)| Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?)))
            .unwrap_or((1.0, 1.0));
        let a = rw_ / rh_.max(1.0);
        let (w0, h0) = (f64::from(piece.width), f64::from(piece.height));
        let (nw, nh) = if w0 / h0 < a {
            ((h0 * a).round() as u32, piece.height)
        } else {
            (piece.width, (w0 / a).round() as u32)
        };
        if (nw, nh) != (piece.width, piece.height) {
            let ground = if gray {
                [255, 255, 255, 255]
            } else {
                [255, 0, 255, 255]
            };
            let mut out = Rgba::new(nw, nh);
            out.pixels.fill(ground);
            let (ox, oy) = ((nw - piece.width) / 2, (nh - piece.height) / 2);
            for y in 0..piece.height {
                for x in 0..piece.width {
                    out.set(ox + x, oy + y, piece.get(x, y));
                }
            }
            fig = fig.map(|[x, y, w, h]| [x + ox, y + oy, w, h]);
            piece = out;
        }
    }
    let mut outline = outline_in(&piece, gray, fig);
    if how.lines {
        outline = guide_of(&piece, &outline);
    }
    if let (Some(g), false) = (how.ground, gray) {
        for p in &mut piece.pixels {
            if p[..3] == [255, 0, 255] {
                *p = [g[0], g[1], g[2], 255];
            }
        }
    }
    if how.enlarge {
        let k = upscale_factor(piece.width, piece.height, &ratio);
        if k > 1 {
            piece = enlarge(&piece, k);
            outline = enlarge(&outline, k);
        }
    }
    SentPictures {
        piece,
        outline,
        ratio,
    }
}

/// A picture `k` times as large, each pixel a block of `k` by `k` whole
/// pixels: how a piece and its `@outline` are brought to a size a model
/// reads, with no smoothing.
pub(crate) fn enlarge(img: &Rgba, k: u32) -> Rgba {
    let mut out = Rgba::new(img.width * k, img.height * k);
    for y in 0..out.height {
        for x in 0..out.width {
            out.set(x, y, img.get(x / k, y / k));
        }
    }
    out
}

/// A section of a piece: its box in the piece, with its overlap, and the
/// box it stands for without it.
fn section_boxes(w: u32, h: u32, n: u32) -> Vec<([u32; 4], [u32; 4])> {
    let mut out = Vec::new();
    for r in 0..n {
        for c in 0..n {
            let (x0, x1) = (c * w / n, (c + 1) * w / n);
            let (y0, y1) = (r * h / n, (r + 1) * h / n);
            let (mx, my) = ((x1 - x0) / 8, (y1 - y0) / 8);
            let (ox0, oy0) = (x0.saturating_sub(mx), y0.saturating_sub(my));
            let (ox1, oy1) = ((x1 + mx).min(w), (y1 + my).min(h));
            out.push(([ox0, oy0, ox1 - ox0, oy1 - oy0], [x0, y0, x1 - x0, y1 - y0]));
        }
    }
    out
}

/// The calls for a frame cut into sections: each section of the piece
/// written beside it, sent alone with the frame's prompt, its result kept
/// (no paste); `stitch` lays them back together.
fn sections(call: &Call, piece: &Path, n: u32, model: &str) -> Result<Vec<Call>> {
    let img = Rgba::load(piece).map_err(|e| anyhow!("{}: {e}", piece.display()))?;
    let mut out = Vec::new();
    for (k, (b, _)) in section_boxes(img.width, img.height, n)
        .into_iter()
        .enumerate()
    {
        let crop = crate::theme_sheet::crop(&img, b);
        let f = piece.with_extension(format!("s{k}.png"));
        fs::write(&f, crop.png())?;
        let want = f64::from(b[2]) / f64::from(b[3].max(1));
        let ratio = rw::ratios(model)
            .iter()
            .min_by(|a, c| {
                let r = |s: &str| {
                    let (x, y) = s.split_once(':').unwrap_or(("1", "1"));
                    x.parse::<f64>().unwrap_or(1.0) / y.parse::<f64>().unwrap_or(1.0)
                };
                (r(a) - want).abs().total_cmp(&(r(c) - want).abs())
            })
            .copied()
            .unwrap_or("1024:1024");
        let mut s = call.clone();
        s.id = format!("{}#s{k}", call.id);
        s.ratio = ratio.to_owned();
        s.refs = vec![("orig".to_owned(), Source::File(f))];
        s.out = call.out.with_extension(format!("s{k}.png"));
        s.paste = None;
        out.push(s);
    }
    Ok(out)
}

/// A frame's sections stitched back: each result shrunk or grown to its
/// box at `up` times the piece, its overlap dropped, laid in its place;
/// written to `out` and pasted into its cell when the frame has one.
fn stitch(
    piece: &Path,
    parts: &[PathBuf],
    n: u32,
    up: u32,
    out: &Path,
    into: Option<&Paste>,
) -> Result<bool> {
    let img = Rgba::load(piece).map_err(|e| anyhow!("{}: {e}", piece.display()))?;
    if parts.iter().any(|p| !p.is_file()) {
        return Ok(false);
    }
    let mut whole = Rgba::new(img.width * up, img.height * up);
    whole.pixels.fill([255, 0, 255, 255]);
    for ((b, inner), f) in section_boxes(img.width, img.height, n)
        .into_iter()
        .zip(parts)
    {
        let got = Rgba::load(f).map_err(|e| anyhow!("{}: {e}", f.display()))?;
        let fitted = crate::theme_paper::scale_to(&got, b[2] * up, b[3] * up);
        let (dx, dy) = ((inner[0] - b[0]) * up, (inner[1] - b[1]) * up);
        for y in 0..inner[3] * up {
            for x in 0..inner[2] * up {
                whole.set(
                    inner[0] * up + x,
                    inner[1] * up + y,
                    fitted.get(dx + x, dy + y),
                );
            }
        }
    }
    fs::write(out, whole.png())?;
    if let Some(p) = into {
        paste(out, p)?;
    }
    Ok(true)
}

/// A picture turned `deg` degrees clockwise (0, 90, 180 or 270).
fn turn(img: &Rgba, deg: u32) -> Rgba {
    let (w, h) = (img.width, img.height);
    match deg % 360 {
        90 => {
            let mut o = Rgba::new(h, w);
            for y in 0..h {
                for x in 0..w {
                    o.set(h - 1 - y, x, img.get(x, y));
                }
            }
            o
        }
        180 => {
            let mut o = Rgba::new(w, h);
            for y in 0..h {
                for x in 0..w {
                    o.set(w - 1 - x, h - 1 - y, img.get(x, y));
                }
            }
            o
        }
        270 => turn(&turn(img, 180), 90),
        _ => img.clone(),
    }
}

/// How much of a piece's outline an enhanced frame keeps: both made solid
/// where they aren't their flat backdrop (the piece's exact magenta, or the
/// ground it was sent on, [`piece_ground`]; the frame's keyed as `gp theme
/// fit` keys it on magenta, and on another ground as the paste cuts it,
/// `theme_fit::clear_ground`), shrunk to the piece's game
/// size (a cell solid when half its area is), and their overlap over their
/// union. With whether that is at least `least`. With `within` (a pose's
/// figure box as shares of the piece, [`figure_region`]) only the cells
/// whose middle is inside it count, in the piece and in the frame.
pub(crate) fn outline_match(
    piece: &Path,
    frame: &Path,
    least: f64,
    within: Option<[f64; 4]>,
) -> Option<(f64, bool)> {
    let p = Rgba::load(piece).ok()?;
    let ground = piece_ground(&p);
    let f = Rgba::load(frame).ok()?;
    let f = if ground == [255, 0, 255] {
        crate::theme_fit::clear_background(&f)
    } else {
        crate::theme_fit::clear_ground(&f, Some(ground), &[]).img
    };
    // The piece is the game's sprite enlarged k times; find k by its
    // runs of equal pixels is fragile, so shrink both to a fixed grid.
    let (gw, gh) = (p.width.min(64), p.height.min(64));
    let grid = |img: &Rgba, solid: &dyn Fn([u8; 4]) -> bool| -> Vec<bool> {
        let mut out = vec![false; (gw * gh) as usize];
        for gy in 0..gh {
            for gx in 0..gw {
                let (x0, x1) = (
                    gx * img.width / gw,
                    ((gx + 1) * img.width / gw).max(gx * img.width / gw + 1),
                );
                let (y0, y1) = (
                    gy * img.height / gh,
                    ((gy + 1) * img.height / gh).max(gy * img.height / gh + 1),
                );
                let (mut n, mut on) = (0u32, 0u32);
                for y in y0..y1.min(img.height) {
                    for x in x0..x1.min(img.width) {
                        n += 1;
                        if solid(img.get(x, y)) {
                            on += 1;
                        }
                    }
                }
                let (mx, my) = (
                    (f64::from(gx) + 0.5) / f64::from(gw.max(1)),
                    (f64::from(gy) + 0.5) / f64::from(gh.max(1)),
                );
                let inside = within
                    .is_none_or(|[x0, y0, x1, y1]| mx >= x0 && mx < x1 && my >= y0 && my < y1);
                out[(gy * gw + gx) as usize] = inside && on * 2 >= n.max(1);
            }
        }
        out
    };
    let a = grid(&p, &|c| {
        c[3] >= 128 && c[..3] != [255, 0, 255] && c[..3] != ground
    });
    let b = grid(&f, &|c| c[3] >= 128);
    let both = a.iter().zip(&b).filter(|(x, y)| **x && **y).count();
    let either = a.iter().zip(&b).filter(|(x, y)| **x || **y).count();
    if either == 0 {
        return None;
    }
    let share = both as f64 / either as f64;
    Some((share, share >= least))
}

/// The flat ground a piece was sent on: the commonest colour of its edge
/// when that is one of the grounds a character may be sent on
/// (`gp_mcp::layers::GROUNDS`), else magenta. A piece sent on green
/// (`NAME.ground.png`) has an opaque green ground, which scored as figure
/// put every candidate of such a character at 0.51 to 0.64.
fn piece_ground(p: &Rgba) -> [u8; 3] {
    let (w, h) = (p.width, p.height);
    let mut count: BTreeMap<[u8; 3], usize> = BTreeMap::new();
    for (x, y) in (0..w)
        .flat_map(|x| [(x, 0), (x, h.saturating_sub(1))])
        .chain((0..h).flat_map(|y| [(0, y), (w.saturating_sub(1), y)]))
    {
        let c = p.get(x, y);
        if c[3] >= 128 {
            *count.entry([c[0], c[1], c[2]]).or_default() += 1;
        }
    }
    count
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .map(|(c, _)| c)
        .filter(|c| gp_mcp::layers::GROUNDS.iter().any(|(_, g)| g == c))
        .unwrap_or([255, 0, 255])
}

/// Now, as seconds since 1970, for a record.
fn chrono_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// `--picture NAME`: one call of the theme's own, its words from --prompt,
/// on --model at the model's ratio nearest --ratio, with no reference of
/// the kit's (the pictures the person names are added after, as to any
/// call). Its result goes to `RUN/free/NAME.png`.
fn free_call(a: &GenerateArgs, name: &str, run: &Path) -> Result<Call> {
    let file = a
        .prompt
        .as_deref()
        .ok_or_else(|| anyhow!("--picture {name} takes --prompt FILE: the words sent"))?;
    let prompt = fs::read_to_string(file)
        .with_context(|| format!("reading --prompt {}", file.display()))?
        .trim()
        .to_owned();
    let model = a.model.clone().unwrap_or_else(|| "gen4_image".into());
    let want = a.ratio.as_deref().unwrap_or("1:1");
    let ratio = if rw::ratios(&model).contains(&want) {
        want.to_owned()
    } else {
        let wh: Vec<u32> = want
            .split(':')
            .filter_map(|n| n.trim().parse().ok())
            .collect();
        match wh[..] {
            [w, h] if w > 0 && h > 0 => rw::nearest_ratio(&model, w, h),
            _ => bail!("--ratio {want}: give the picture's width to height, W:H"),
        }
    };
    let quality = (model == "gpt_image_2").then(|| a.quality.clone());
    let credits = rw::credits(&model, &ratio, quality.as_deref(), 1)?;
    Ok(Call {
        id: format!("free:{name}"),
        kind: "free".into(),
        quality,
        background: None,
        prompt,
        seed: None,
        refs: Vec::new(),
        out: run.join("free").join(format!("{}.png", safe(name))),
        paste: None,
        credits,
        slots: Vec::new(),
        cells: Vec::new(),
        model,
        ratio,
    })
}

/// Whether `--only` names this call itself (its id, its id without the
/// kind, or one of its slots), not only a call it needs.
fn named(c: &Call, only: &[String]) -> bool {
    let bare = c.id.split_once(':').map_or(c.id.as_str(), |x| x.1);
    only.iter()
        .any(|o| c.id == *o || bare == o || c.slots.contains(o))
}

fn select(m: &Manifest, only: &[String]) -> Result<Vec<Call>> {
    if only.is_empty() {
        return Ok(m.calls.clone());
    }
    let mut picked: BTreeSet<String> = BTreeSet::new();
    let mut cells = Vec::new();
    for o in only {
        let mut hit = false;
        for c in &m.calls {
            if named(c, std::slice::from_ref(o)) {
                picked.insert(c.id.clone());
                hit = true;
            }
        }
        if !hit && m.cells.contains_key(o) {
            cells.push(o.clone());
            hit = true;
        }
        if !hit {
            bail!("--only {o}: no reference, sheet, slot or cell of that name in sheets.json");
        }
    }
    // The references the picked calls and cells need.
    let mut need: Vec<String> = picked.iter().cloned().collect();
    let mut extra: Vec<Call> = cells.iter().filter_map(|c| m.cell_call(c, 0)).collect();
    need.extend(extra.iter().flat_map(Call::after));
    let mut seen = BTreeSet::new();
    while let Some(id) = need.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        if let Some(c) = m.calls.iter().find(|c| c.id == id) {
            picked.insert(id);
            need.extend(c.after());
        }
    }
    let mut out: Vec<Call> = m
        .calls
        .iter()
        .filter(|c| picked.contains(&c.id))
        .cloned()
        .collect();
    out.append(&mut extra);
    Ok(out)
}

pub(crate) fn dollars(credits: u32) -> String {
    format!("${:.2}", f64::from(credits) * rw::DOLLARS_PER_CREDIT)
}

/// The estimate as text: a line a call, then the totals.
fn estimate(calls: &[(Call, bool)], paid: u32, cap: u32, retries: u32) -> (String, u32) {
    let mut t = String::new();
    t.push_str(&format!(
        "{:<44} {:<17} {:<10} {:<7} {:<40} {:>7}\n",
        "call", "model", "ratio", "quality", "references", "credits"
    ));
    let mut total = 0;
    let mut n = 0;
    for (c, done) in calls {
        let refs: Vec<&str> = c.refs.iter().map(|(t, _)| t.as_str()).collect();
        t.push_str(&format!(
            "{:<44} {:<17} {:<10} {:<7} {:<40} {:>7}{}\n",
            c.id,
            c.model,
            c.ratio,
            c.quality.as_deref().unwrap_or("-"),
            if refs.is_empty() {
                "-".to_owned()
            } else {
                refs.join(",")
            },
            c.credits,
            if *done {
                "  (in the ledger: not paid again)"
            } else {
                ""
            }
        ));
        if !done {
            total += c.credits;
            n += 1;
        }
    }
    t.push_str(&format!(
        "\n{n} calls to make, {total} credits ({}). In this run's ledger already: {paid} credits ({}).\nCap: {cap} credits ({}) with what the ledger holds. Retries: up to {retries} rounds of single-cell calls on gen4_image_turbo at 2 credits a refused cell, and up to {retries} more tries of a failed task (refunded unless refused for safety), all within the cap.",
        dollars(total),
        dollars(paid),
        dollars(cap),
    ));
    (t, total)
}

/// The run folder's lock: the process id of the run using it. A second
/// run on the same folder would pay for the same calls, so it is refused
/// while the first is alive.
///
/// gp serve makes every GENERATE and remake inside its one process, so
/// the lock counts the holders in this process (GitHub issue 280): each
/// [`lock`] is one more, each [`unlock`] one less, and the file says
/// `free` only when the last one ends. An unlock with no holder here
/// writes nothing, so it never frees another process's lock.
pub(crate) fn lock(run: &Path) -> Result<()> {
    let mut held = holders();
    let key = lock_key(run);
    let f = run.join("run.lock");
    let me = std::process::id().to_string();
    if let Some(n) = held.get_mut(&key) {
        *n += 1;
        return Ok(());
    }
    if let Ok(text) = fs::read_to_string(&f) {
        let pid = text.trim();
        if !pid.is_empty()
            && pid != "free"
            && pid != me
            && pid.parse::<u64>().is_ok_and(gp_mcp::proc::alive)
        {
            bail!(
                "another gp theme generate (process {pid}) is using {}; wait for it",
                run.display()
            );
        }
    }
    fs::write(&f, &me)?;
    held.insert(key, 1);
    Ok(())
}

pub(crate) fn unlock(run: &Path) {
    let mut held = holders();
    let key = lock_key(run);
    match held.get_mut(&key) {
        Some(n) if *n > 1 => *n -= 1,
        Some(_) => {
            held.remove(&key);
            let f = run.join("run.lock");
            let me = std::process::id().to_string();
            if fs::read_to_string(&f).is_ok_and(|t| t.trim() == me) {
                let _ = fs::write(f, "free");
            }
        }
        None => {}
    }
}

/// The holders of each run folder's lock in this process.
fn holders() -> std::sync::MutexGuard<'static, BTreeMap<PathBuf, usize>> {
    static HELD: std::sync::Mutex<BTreeMap<PathBuf, usize>> =
        std::sync::Mutex::new(BTreeMap::new());
    HELD.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A run folder as the lock's table names it: the same folder by any path.
fn lock_key(run: &Path) -> PathBuf {
    fs::canonicalize(run).unwrap_or_else(|_| run.to_owned())
}

/// gp itself, for the steps that are other gp commands.
/// A gp of this build, for a step of the run. It is given the games
/// checkout this process found (`--games`, $GP_GAMES_DIR, gp serve's), as
/// $GP_GAMES_DIR: gp serve keeps its `--games` in memory only, and a
/// `gp theme look piece` started from a server running in another folder
/// found no games checkout, so took no romset for the game's and cut no
/// original ("no lifted files", 2026-12-04).
fn gp() -> Result<Command> {
    let mut c = Command::new(std::env::current_exe()?);
    if let Some(games) = gp_cli_kit::games::games_dir(None) {
        c.env("GP_GAMES_DIR", games);
    }
    Ok(c)
}

/// The refused slots and the readability verdict of `gp theme check
/// --original --json`'s output.
pub fn refused_slots(check: &Value) -> (Vec<String>, String) {
    let slots = check["originality"]["scores"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|s| s["refused"].as_bool() == Some(true))
                .filter_map(|s| s["what"].as_str())
                .filter(|w| !w.starts_with("sound"))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let verdict = check["readability"]["verdict"]
        .as_str()
        .unwrap_or("unknown")
        .to_lowercase();
    (slots, verdict)
}

/// `gp theme generate`.
pub fn run(a: &GenerateArgs, paths: &Paths) -> Result<Outcome> {
    let tdir = crate::theme_kit::template_dir(&a.game)?;
    let (game, _, _) = crate::theme_kit::manifest(&tdir);
    let run = a.run.clone().unwrap_or_else(|| {
        paths
            .home
            .join("work")
            .join("theme-runs")
            .join(&game)
            // A picture made with no card has no style to name its folder.
            .join(if a.style.is_empty() {
                "pictures".to_owned()
            } else {
                safe(&a.style)
            })
    });
    fs::create_dir_all(&run)?;
    let free = a
        .picture
        .as_deref()
        .map(|n| free_call(a, n, &run))
        .transpose()?;
    let pieces = a
        .pieces
        .as_deref()
        .map(crate::theme_pieces::Pieces::read)
        .transpose()?;
    let sheets = match (&pieces, &a.sheets) {
        (Some(p), _) => p.dir.clone(),
        (None, Some(d)) => d.clone(),
        // A free picture reads no sheets.
        (None, None) if free.is_some() => run.clone(),
        (None, None) => {
            let d = run.join("sheets");
            if !gp_mcp::pose::real(&d.join("sheets.json")).is_file() {
                let o = gp()?
                    .args(["theme", "sheet"])
                    .arg(&tdir)
                    .args(["--style", &a.style, "-o"])
                    .arg(&d)
                    .args(a.logo.iter().flat_map(|l| ["--logo", l.as_str()]))
                    .args(a.rom_guides.then_some("--rom-guides"))
                    .output()?;
                if !o.status.success() {
                    bail!(
                        "gp theme sheet failed, so there are no sheets to make; pass --sheets DIR for sheets written already:\n{}",
                        String::from_utf8_lossy(&o.stderr).trim()
                    );
                }
            }
            d
        }
    };
    // A guide made from the ROM goes to a service only when asked for.
    if !a.rom_guides && free.is_none() && pieces.is_none() {
        let v: Value = serde_json::from_str(&fs::read_to_string(gp_mcp::pose::real(
            &sheets.join("sheets.json"),
        ))?)?;
        let rom: Vec<String> = v["pictures"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["rom_derived"].as_bool() == Some(true) && p["guide"].is_string())
            .filter_map(|p| p["id"].as_str().map(str::to_owned))
            .collect();
        if !rom.is_empty() {
            bail!(
                "these pictures' guides are made from your ROM (rom_derived in sheets.json): {}. They go to a service only with --rom-guides; else write the sheets again without it",
                rom.join(", ")
            );
        }
    }
    // An enhance run's figure cells take the kit's parts as they are now,
    // keeping their names (row pose-run-cells-take-the-kits-parts): the
    // original each call is sent is cut from them.
    if a.enhance && free.is_none() && pieces.is_none() {
        let cells = crate::theme_sheet::refresh_run_parts(&tdir, paths, &sheets, &run, !a.dry_run)?;
        if !cells.is_empty() {
            eprintln!(
                "{} {} cells' parts from the kit as it is now: {}",
                if a.dry_run { "would take" } else { "took" },
                cells.len(),
                cells.join(", ")
            );
        }
    }
    let manifest = if free.is_some() || pieces.is_some() {
        Manifest::default()
    } else {
        Manifest::read(&sheets, &a.quality)?
    };
    let rom_game = tdir.join("roms.toml").is_file();
    // The kit's board folder, where a piece's screen box is cut from.
    let board = a.sheet.clone().or_else(|| {
        crate::theme::read_model(&tdir)
            .ok()
            .map(|(m, _)| crate::theme_board::sheet_dir(&paths.home, &m.model.name))
    });
    let plan = crate::theme_pieces::Plan {
        run: &run,
        board: board.as_deref(),
        rom_game,
    };
    // An enhance call's pose words are the kit's as they are now.
    let fresh = if a.enhance && free.is_none() && pieces.is_none() {
        crate::theme_sheet::Manifest::load(&sheets)
            .map(|sm| crate::theme_sheet::fresh_poses(&tdir, paths, &sm))
            .unwrap_or_default()
    } else {
        BTreeMap::new()
    };
    // The look anchors a run of several cells left out, each with why.
    let mut anchors_out: Vec<String> = Vec::new();
    let mut calls = if let Some(c) = free {
        vec![c]
    } else if let Some(p) = &pieces {
        if a.enhance && !rom_game {
            bail!(
                "--enhance on a piece sends the original's own screen, so it is for a game played from the player's ROM (one with a roms.toml)"
            );
        }
        let words = a.enhance.then(|| {
            a.enhance_words
                .as_deref()
                .unwrap_or(crate::theme_pieces::ENHANCE_WORDS)
        });
        p.calls(&a.only, &plan, &a.quality, words)?
    } else if a.enhance {
        if !rom_game {
            bail!(
                "--enhance redraws the original's own frames, so it is for a game played from the player's ROM (one with a roms.toml)"
            );
        }
        // --again with no --only: the cells fit listed to make again (row
        // enhance-reruns-from-fit).
        let only = if a.again && a.only.is_empty() {
            let cells = again_cells(&sheets)?;
            eprintln!(
                "making again the {} cells {} lists: {}",
                cells.len(),
                gp_mcp::pose::real(&sheets.join(crate::theme_fit_large::MAKE_AGAIN)).display(),
                cells.join(", ")
            );
            cells
        } else {
            a.only.clone()
        };
        // Each pose's colour bank, decided as APPROVE decides the bank
        // of its fit (GitHub issue 137).
        let bank_ctx = crate::theme_pose_editor::bank_ctx(paths, &game, &a.style, &run);
        let (calls, said) = enhance_calls(
            &manifest,
            &only,
            &tdir,
            &run,
            a.sheet.as_deref(),
            &a.enhance_model,
            &a.quality,
            a.theme.as_deref(),
            &a.leave_out,
            a.slices,
            a.rotate,
            a.gray,
            a.enhance_words.as_deref(),
            &fresh,
            a.part_box
                .as_deref()
                .map(|b| {
                    let v: Vec<u32> = b.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                    match v[..] {
                        [x, y, w, h] if w > 0 && h > 0 => Ok([x, y, w, h]),
                        _ => Err(anyhow!("--box {b}: give X,Y,W,H in the game's pixels")),
                    }
                })
                .transpose()?,
            a.enhance_add.as_deref(),
            a.silhouette,
            &a.character,
            a.beside_approved,
            &|cell| crate::theme_pose_editor::piece_bank(&run, &bank_ctx, cell),
        )?;
        for l in said {
            eprintln!("{l}");
        }
        // A look anchor is made again only on its own, and never by a
        // worker (GitHub issue 106).
        let worker = !a.person && agent_caller(&|k| std::env::var_os(k)).is_some();
        let (calls, held) = hold_anchors(calls, &run, a.anchor, worker)?;
        for l in &held {
            eprintln!("{l}");
        }
        anchors_out = held;
        let mut calls = calls;
        if a.replay {
            for c in calls.iter_mut().filter(|c| c.id.starts_with("enhance:")) {
                replay_call(c, &run)?;
            }
        }
        calls
    } else {
        select(&manifest, &a.only)?
    };
    // A call of the sheets is made only with its prompt file read: here,
    // before the plan, for the calls this run would make and no others.
    manifest.need(&calls)?;
    // Pictures the person names go with every call --only names, and not
    // with the references it pulls in (a style board's prompt would run
    // past its model's limit); with no --only, with every call. A piece
    // pulls none in, so every piece --only chose gets them.
    let gets: Vec<bool> = calls
        .iter()
        .map(|c| a.only.is_empty() || a.enhance || pieces.is_some() || named(c, &a.only))
        .collect();
    let mut named: Vec<PathBuf> = Vec::new();
    let asks = a
        .with
        .iter()
        .map(|w| {
            (
                w,
                "--ref",
                "Match the drawing style, outlines, shading and colors of @",
            )
        })
        .chain(a.shape.iter().map(|w| {
            (
                w,
                "--shape",
                "Take the figure's shape, proportions and pose from @",
            )
        }))
        .chain(
            a.face
                .iter()
                .map(|w| (w, "--face", "Give him the face in @")),
        )
        .chain(
            a.character
                .iter()
                .map(|w| (w, "--character", "It is the same character as in @")),
        );
    let swaps: Vec<(String, String, String)> = a
        .swap
        .iter()
        .map(|w| {
            let (what, rest) = w
                .split_once('@')
                .ok_or_else(|| anyhow!("--swap takes WHAT@TAG=FILE, not `{w}`"))?;
            let (tag, file) = rest
                .split_once('=')
                .ok_or_else(|| anyhow!("--swap takes WHAT@TAG=FILE, not `{w}`"))?;
            Ok((what.to_owned(), tag.to_owned(), file.to_owned()))
        })
        .collect::<Result<_>>()?;
    for (what, tag, file) in &swaps {
        // A picture with see-through parts (a glass) goes flattened onto
        // white, so the model sees the object and not holes in it.
        let mut file = PathBuf::from(file);
        if let Ok(img) = Rgba::load(&file)
            && img.pixels.iter().any(|p| p[3] < 255)
        {
            let mut flat = img.clone();
            for p in &mut flat.pixels {
                let a = u32::from(p[3]);
                for c in p.iter_mut().take(3) {
                    *c = ((u32::from(*c) * a + 255 * (255 - a)) / 255) as u8;
                }
                p[3] = 255;
            }
            let out = run.join("pieces").join(format!("swap-{tag}.png"));
            fs::create_dir_all(run.join("pieces"))?;
            fs::write(&out, flat.png())?;
            file = out;
        }
        for (c, _) in calls.iter_mut().zip(&gets).filter(|x| *x.1) {
            c.refs.push((tag.clone(), Source::File(file.clone())));
            c.prompt.push_str(&format!(
                "\nWhere @orig shows a {what}, draw the {what} in @{tag} in its place instead, preserving its look and feel carefully.\n"
            ));
        }
        if let Some(d) = file.parent() {
            named.push(d.to_owned());
        }
    }
    let making: BTreeSet<String> = calls
        .iter()
        .filter_map(|c| c.id.strip_prefix("piece:").map(str::to_owned))
        .collect();
    for (w, flag, says) in asks {
        let (tag, src) = match &pieces {
            Some(p) => p.source(w, None, &plan, &making)?,
            None => {
                let Some((tag, file)) = w.split_once('=') else {
                    bail!("{flag} takes TAG=FILE, not `{w}`");
                };
                (tag.to_owned(), Source::File(PathBuf::from(file)))
            }
        };
        // A piece's shape is a stretch of a room, not a figure.
        let says = if pieces.is_some() && flag == "--shape" {
            "Take the shapes, layout and proportions from @"
        } else {
            says
        };
        for (c, _) in calls.iter_mut().zip(&gets).filter(|x| *x.1) {
            c.refs.push((tag.clone(), src.clone()));
            let tail = match flag {
                "--shape" => ", and draw it new in the style above, not copied",
                "--character" => {
                    ": the same face, hair, headwear, clothes and colors, drawn the same way; only the pose changes"
                }
                "--face" => {
                    ": the same face, eyes, nose, moustache and hair, drawn the same way; only the face, nothing else from it: his body, pose and proportions come from @orig and @outline alone"
                }
                _ => "",
            };
            c.prompt.push_str(&format!("\n{says}{tag}{tail}.\n"));
        }
        if let Source::File(file) = &src
            && let Some(d) = file.parent()
        {
            named.push(d.to_owned());
        }
    }
    // Each cast member's frame goes with the member's approved picture,
    // unless --character names the character pictures itself.
    if a.enhance && a.character.is_empty() {
        named.extend(crate::theme_approve::with_approved(
            &mut calls, &manifest, &sheets,
        ));
    }
    // A pose whose whole prompt the pose editor set (RUN/poses/CELL.toml)
    // sends that prompt word for word, in place of the one made here.
    if a.enhance && !a.replay && a.part_box.is_none() {
        // A worker's call (an agent runs gp, and it isn't the person's
        // GENERATE in the pose editor) for a pose of a character that has
        // an approved pose sends that approved prompt with only the pose
        // sentence changed, and is refused words of its own outside it
        // (GitHub issue 91: prompts written afresh for a character's later
        // poses dropped the line that keeps the background and added
        // lines that contradicted each other).
        let worker = !a.person && agent_caller(&|k| std::env::var_os(k)).is_some();
        for c in &mut calls {
            let Some(cell) = c.id.strip_prefix("enhance:") else {
                continue;
            };
            // A pose that composes its prompt from the theme's layers
            // (GitHub issue 95) sends the composed prompt, its reference
            // parts by the references this call sends. A worker's call may
            // change only the pose's own slots; the person's may try one
            // layer's draft on this pose.
            if !cell.contains('#') && gp_mcp::layers::of(&run, cell).is_some() {
                let sent: Vec<String> = c.refs.iter().map(|(t, _)| t.clone()).collect();
                let composed = if worker {
                    gp_mcp::layers::worker_call(
                        &run,
                        cell,
                        &sent,
                        &c.prompt,
                        a.enhance_words.is_some(),
                        a.enhance_add.as_deref(),
                        a.enhance_game_draws.as_deref(),
                        !a.dry_run,
                    )
                    .map_err(|e| anyhow!("{e}"))?
                } else if let Some(key) = &a.try_layer {
                    Some(
                        gp_mcp::layers::prompt_trying(&run, cell, &sent, key)
                            .map_err(|e| anyhow!("{e}"))?
                            .text,
                    )
                } else {
                    gp_mcp::layers::prompt(&run, cell, &sent).map(|p| p.text)
                };
                if let Some(p) = composed.filter(|p| !p.trim().is_empty()) {
                    eprintln!("{cell}: composed from the theme's prompt layers");
                    c.prompt = p;
                    continue;
                }
            }
            if worker && !cell.contains('#') {
                let same = gp_mcp::pose::same_character(&sheets, cell);
                if let Some(p) = gp_mcp::pose::worker_prompt(
                    &run,
                    cell,
                    &same,
                    &c.prompt,
                    a.enhance_words.is_some(),
                    a.enhance_add.as_deref(),
                    !a.dry_run,
                )
                .map_err(|e| anyhow!("{e}"))?
                {
                    eprintln!("{cell}: its character's approved prompt, the pose sentence its own");
                    c.prompt = p;
                }
            }
            if let Some(r) = pose_prompt(&run, cell) {
                eprintln!(
                    "{cell}: the pose editor's own prompt ({})",
                    gp_mcp::pose::record_path(&run, cell).display()
                );
                c.prompt = r;
            }
        }
        // The marks a person left on the pose's last candidate (gp theme
        // picture mark; GitHub issue 142) go after its words.
        for c in &mut calls {
            if let Some(cell) = c.id.strip_prefix("enhance:").filter(|c| !c.contains('#'))
                && let Some(w) = gp_mcp::pose_hand::open_words(&run, cell)
            {
                eprintln!("{cell}: with the marks of its open request for changes");
                c.prompt.push_str(&w);
            }
        }
    }
    // A pieces file's own refs are named by the person who wrote it.
    if pieces.is_some() {
        for c in &calls {
            for (_, s) in &c.refs {
                if let Source::File(f) = s
                    && let Some(d) = f.parent()
                {
                    named.push(d.to_owned());
                }
            }
        }
    }
    // The card's own pictures may go too: they are the maker's.
    let given: Vec<&Path> = manifest.given.values().map(PathBuf::as_path).collect();
    let mut allowed: Vec<&Path> = vec![&sheets, &run];
    allowed.extend(given);
    allowed.extend(named.iter().map(PathBuf::as_path));
    let mut errs = validate(&calls, paths, &allowed, rom_game);
    // The words file's deny list holds an original game's theme only: a
    // ported game's theme plays only from the player's ROM (owner
    // 2026-11-28), so its prompts aren't held to one.
    if !rom_game {
        let deny = crate::theme_words::load(&tdir)?
            .map(|w| w.deny)
            .unwrap_or_default();
        errs.extend(denied_prompts(&manifest, &calls, &deny));
    }
    // The words are the step before the art: no call draws a cell the
    // sheets wrote with none. A sheet's prompt holds the pose as the sheets
    // were written, so its words need the sheets written again; an enhance
    // call reads the words as they are now, a character's own or the pose
    // editor's among them.
    let words_file = tdir
        .join("themes")
        .join("kit")
        .join(crate::theme_words::WORDS_FILE);
    if a.enhance {
        let kit_words = crate::theme_words::load(&tdir).ok().flatten();
        let tags: Vec<String> = a
            .character
            .iter()
            .map(|c| {
                c.split_once('=')
                    .map_or(c.as_str(), |x| x.0)
                    .replace('_', " ")
            })
            .collect();
        let worded = |c: &Cell| {
            fresh.contains_key(&c.cell)
                || (!a.replay && a.part_box.is_none() && pose_prompt(&run, &c.cell).is_some())
                || crate::theme_frame_words::enhance_pose(
                    kit_words.as_ref(),
                    &c.slot,
                    c.frame_names.first().map_or("", String::as_str),
                    &c.pose,
                    &tags,
                )
                .is_some()
        };
        errs.extend(unworded_calls(
            &manifest,
            &calls,
            &worded,
            &format!(
                "Give each its words with `gp theme words frame {} CODE --set WORDS` (or in {}); the next run reads them",
                tdir.display(),
                words_file.display()
            ),
        ));
    } else {
        errs.extend(unworded_calls(
            &manifest,
            &calls,
            &|_| false,
            &format!(
                "Give each its words in {} (`[art.frames]` or `poses`, or `gp theme words frame`), then write the sheets again with `gp theme sheet {} --style {} -o {} --force`",
                words_file.display(),
                tdir.display(),
                a.style,
                sheets.display()
            ),
        ));
    }
    let mut ledger = Ledger::open(&gp_mcp::pose::ledger_file(&run))?;
    ledger.origin = a.origin.clone().unwrap_or_default();
    // --again makes a finished or failed call again. One whose task was
    // submitted and never ended or downloaded (the run was cut off under
    // it: gp serve moved onto a new build mid-call) is not made again: its
    // task is picked up and nothing more is paid (GitHub issue 85: a pose
    // cut off this way was paid for twice on 2026-12-01).
    let mut again: BTreeSet<String> = BTreeSet::new();
    let mut keys: BTreeMap<String, String> = BTreeMap::new();
    let mut marked = Vec::new();
    for c in &calls {
        let k = format!("{}@{}", c.id, c.hash(&keys));
        let (st, _) = state_of(&ledger, &k, &c.out);
        let fetched = fetched_before(&ledger, &k, &st);
        keys.insert(c.id.clone(), k);
        if made_again(a.again, &st) || (a.again && fetched) {
            again.insert(c.id.clone());
        }
        let done =
            !again.contains(&c.id) && matches!(st, State::Done | State::Live(..) | State::Final(_));
        marked.push((c.clone(), done));
    }
    let paid = ledger.spent();
    let todo: u32 = marked.iter().filter(|x| !x.1).map(|x| x.0.credits).sum();
    let cap = run_cap(paid, todo, a.budget);
    let (mut text, total) = estimate(&marked, paid, cap, a.retries);
    if !manifest.code.is_empty() {
        text.push_str(&format!(
            "\nDrawn in code, no call: {}.",
            manifest
                .code
                .iter()
                .map(|(s, _)| s.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if !anchors_out.is_empty() {
        text.push_str(&format!(
            "\nLeft out, no call:\n  {}",
            anchors_out.join("\n  ")
        ));
    }
    if !errs.is_empty() {
        text.push_str(&format!(
            "\n\nProblems the API or the rules would refuse ({}); no paid run starts until they are fixed:\n  {}",
            errs.len(),
            errs.join("\n  ")
        ));
    }
    let plan = json!({
        "game": game,
        "style": a.style,
        "sheets": sheets,
        "run": run,
        "calls": marked.iter().map(|(c, done)| json!({
            "id": c.id, "kind": c.kind, "model": c.model, "ratio": c.ratio,
            "quality": c.quality, "background": c.background,
            "references": c.refs.iter().map(|(t, s)| json!({"tag": t, "from": s})).collect::<Vec<_>>(),
            "prompt_sha256": gp_theme::format::sha256_hex(c.prompt.as_bytes()),
            "prompt_chars": c.prompt.chars().count(),
            "credits": c.credits, "in_ledger": done, "out": c.out,
        })).collect::<Vec<_>>(),
        "to_make": marked.iter().filter(|x| !x.1).count(),
        "credits": total,
        "dollars": f64::from(total) * rw::DOLLARS_PER_CREDIT,
        "ledger_credits": paid,
        "cap": cap,
        "retries": a.retries,
        "code": manifest.code.iter().map(|(s, w)| json!({"slot": s, "why": w})).collect::<Vec<_>>(),
        "problems": errs,
        "anchors_left_out": anchors_out,
    });
    fs::write(
        gp_mcp::pose::real(&run.join("plan.json")),
        serde_json::to_string_pretty(&plan)?,
    )?;
    fs::write(
        gp_mcp::pose::real(&run.join("estimate.txt")),
        format!("{text}\n"),
    )?;
    if a.dry_run {
        return Ok(Outcome {
            json: plan,
            text: format!(
                "{text}\ndry run: no call made. The plan is in {}",
                gp_mcp::pose::real(&run.join("plan.json")).display()
            ),
            exit: u8::from(!errs.is_empty()),
        });
    }
    if !errs.is_empty() {
        bail!(
            "the plan has problems ({}), and nothing was sent:\n  {}",
            errs.len(),
            errs.join("\n  ")
        );
    }
    // A paid run from here on. Without --yes it asks on the terminal, so
    // never when an agent runs it: an agent's shell may have a terminal,
    // and nobody would answer.
    // The refusal before the key is read; paid_run asks the person.
    drop(spend_gate(a.yes, Person::here())?);
    let key = rw::load_key(&paths.home)?;
    if a.enhance && !a.leave_args {
        keep_enhance_args(a, &tdir, &run, &sheets, &paths.home)?;
    }
    let client = Client::new(&a.api, key);
    let res = paid_run(
        a, &tdir, &run, &sheets, &manifest, calls, ledger, cap, &text, total, &again, &client,
    );
    res.map_err(|e| anyhow!("{}", client.redact(&format!("{e:#}"))))
}

/// The calls of an item, a picture of a theme that is no pose's (`gp theme
/// element generate`), to plan and make the way [`run`] makes a pose's.
pub(crate) struct ItemRun<'a> {
    /// The theme's run folder: its ledger, and where the results go.
    pub run: &'a Path,
    pub calls: Vec<Call>,
    /// The folders a reference may be sent from, besides the run folder.
    pub allowed: Vec<&'a Path>,
    /// The game is played from the player's own ROM.
    pub rom_game: bool,
    /// The game's denied words, held for an original game's theme only.
    pub deny: &'a [String],
    /// What the caller found wrong before any check here.
    pub problems: Vec<String>,
    pub budget: Option<u32>,
    pub yes: bool,
    pub dry_run: bool,
    pub api: &'a str,
    pub poll_ms: u64,
}

/// What [`item_run`] planned and, unless it was a dry run or the plan had
/// problems, made.
pub(crate) struct ItemRan {
    /// The calls as a table with their credits, the totals and the cap,
    /// then what is wrong with the plan.
    pub text: String,
    /// Each call: `id`, `model`, `ratio`, `quality`, `references`,
    /// `credits`, `in_ledger`.
    pub calls: Value,
    pub problems: Vec<String>,
    pub credits: u32,
    pub cap: u32,
    /// The pass, when calls were made; `made` has each call's key and task.
    pub pass: Option<Pass>,
    /// The run's lines as it went.
    pub log: Vec<String>,
}

/// Before a paid pass: the account's balance (a free call) held against
/// the plan's `total`, then the person's yes on the terminal unless
/// `--yes` gave it.
fn confirm_spend(client: &Client, spend: Spend, text: &str, cap: u32, total: u32) -> Result<()> {
    let org = client.request("GET", "/v1/organization", None)?;
    if org.status == 401 {
        bail!("Runway refused the key (HTTP 401): {}", org.body);
    }
    let balance = org.json()["creditBalance"].as_u64();
    if let Some(b) = balance
        && b < u64::from(total)
    {
        bail!("the account has {b} credits and the plan needs {total}; nothing was spent");
    }
    let plan = match balance {
        Some(b) => format!("{text}\nThe account has {b} credits."),
        None => text.to_owned(),
    };
    spend.confirm(
        &plan,
        &format!("Spend up to {cap} credits ({})?", dollars(cap)),
    )
}

/// An item's calls through a pose call's own path: the same checks before
/// anything is paid ([`validate`], with [`forbidden`] for each reference,
/// and the denied words of an original game), the run folder's ledger (a
/// call it already has is not paid again), the cap, the refusal without
/// `--yes` when no person is at a terminal ([`spend_gate`]), the key, the
/// run's lock, and the pass that submits, polls and downloads. A dry run
/// and a plan with problems make no call and read no key. `service` is a
/// client to use in place of one made from the home's key (a test's
/// stand-in on this machine).
pub(crate) fn item_run(r: ItemRun, paths: &Paths, service: Option<&Client>) -> Result<ItemRan> {
    let mut allowed: Vec<&Path> = vec![r.run];
    allowed.extend(r.allowed.iter().copied());
    let mut errs = r.problems.clone();
    errs.extend(validate(&r.calls, paths, &allowed, r.rom_game));
    if !r.rom_game {
        for c in &r.calls {
            let d = crate::theme_words::denied(&c.prompt, r.deny);
            if !d.is_empty() {
                errs.push(format!(
                    "{}: its prompt holds {}, which the game's words file denies",
                    c.id,
                    d.join(", ")
                ));
            }
        }
    }
    fs::create_dir_all(r.run)?;
    let ledger = Ledger::open(&gp_mcp::pose::ledger_file(r.run))?;
    let none = BTreeMap::new();
    let mut marked = Vec::new();
    for c in &r.calls {
        let k = format!("{}@{}", c.id, c.hash(&none));
        let (st, _) = state_of(&ledger, &k, &c.out);
        marked.push((
            c,
            matches!(st, State::Done | State::Live(..) | State::Final(_)),
        ));
    }
    let paid = ledger.spent();
    let total: u32 = marked.iter().filter(|x| !x.1).map(|x| x.0.credits).sum();
    let cap = run_cap(paid, total, r.budget);
    let mut text = format!(
        "{:<28} {:<22} {:<10} {:<7} {:<24} {:>7}\n",
        "call", "model", "ratio", "quality", "references", "credits"
    );
    for (c, done) in &marked {
        let refs: Vec<&str> = c.refs.iter().map(|(t, _)| t.as_str()).collect();
        text.push_str(&format!(
            "{:<28} {:<22} {:<10} {:<7} {:<24} {:>7}{}\n",
            c.id,
            c.model,
            c.ratio,
            c.quality.as_deref().unwrap_or("-"),
            if refs.is_empty() {
                "-".to_owned()
            } else {
                refs.join(",")
            },
            c.credits,
            if *done {
                "  (in the ledger: not paid again)"
            } else {
                ""
            }
        ));
    }
    let n = marked.iter().filter(|x| !x.1).count();
    text.push_str(&format!(
        "\n{n} {} to make, {total} credits ({}). In this run's ledger already: {paid} credits ({}).\nCap: {cap} credits ({}) with what the ledger holds.",
        if n == 1 { "call" } else { "calls" },
        dollars(total),
        dollars(paid),
        dollars(cap),
    ));
    if !errs.is_empty() {
        text.push_str(&format!(
            "\n\nProblems the API or the rules would refuse ({}); no paid run starts until they are fixed:\n  {}",
            errs.len(),
            errs.join("\n  ")
        ));
    }
    let calls = Value::Array(
        marked
            .iter()
            .map(|(c, done)| {
                json!({
                    "id": c.id, "model": c.model, "ratio": c.ratio, "quality": c.quality,
                    "references": c.refs.iter().map(|(t, s)| json!({"tag": t, "from": s})).collect::<Vec<_>>(),
                    "prompt_sha256": gp_theme::format::sha256_hex(c.prompt.as_bytes()),
                    "credits": c.credits, "in_ledger": done, "out": c.out,
                })
            })
            .collect(),
    );
    let mut ran = ItemRan {
        text,
        calls,
        problems: errs,
        credits: total,
        cap,
        pass: None,
        log: Vec::new(),
    };
    if r.dry_run || !ran.problems.is_empty() {
        return Ok(ran);
    }
    let spend = spend_gate(r.yes, Person::here())?;
    let made;
    let client = match service {
        Some(c) => c,
        None => {
            made = Client::new(r.api, rw::load_key(&paths.home)?);
            &made
        }
    };
    lock(r.run)?;
    let res = (|| -> Result<(Pass, Vec<String>)> {
        confirm_spend(client, spend, &ran.text, cap, total)?;
        let mut runner = Runner {
            client,
            run: r.run.to_owned(),
            ledger,
            cap,
            concurrency: 2,
            retries: 1,
            poll: Duration::from_millis(r.poll_ms.max(1)),
            results: BTreeMap::new(),
            tasks: BTreeMap::new(),
            snapped: BTreeMap::new(),
            log: Vec::new(),
        };
        let pass = runner.pass(&r.calls, &BTreeSet::new())?;
        Ok((pass, runner.log))
    })();
    unlock(r.run);
    let (pass, log) = res.map_err(|e| anyhow!("{}", client.redact(&format!("{e:#}"))))?;
    ran.pass = Some(pass);
    ran.log = log;
    Ok(ran)
}

/// Why a run that ended with a failure failed, for the pose editor's
/// `poses/CELL.making.json`: each failed call with its reason (the
/// service's own words for a call it rejected or failed) and why the run
/// stopped, else the run's whole text.
pub fn failure(o: &Outcome) -> String {
    let mut why: Vec<String> = o.json["pass"]["failed"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| Some(format!("{}: {}", f[0].as_str()?, f[1].as_str()?)))
        .collect();
    if let Some(s) = o.json["pass"]["stopped"].as_str() {
        why.push(format!("stopped: {s}"));
    }
    if why.is_empty() {
        o.text.clone()
    } else {
        why.join("; ")
    }
}

/// The most the run folder's ledger may hold when this run ends: what it
/// holds already (`paid`) and what this run may spend, `--budget` or the
/// estimate of the calls still to make (`todo`) and a quarter more. A cap
/// on the ledger's whole total would stop every later run in the folder at
/// its first call once earlier runs had spent it (ledger-skips-capped-calls).
fn run_cap(paid: u32, todo: u32, budget: Option<u32>) -> u32 {
    paid + budget.unwrap_or(todo + todo.div_ceil(4))
}

/// Why a paid run without --yes is refused rather than asked on stdin.
const NEEDS_YES: &str = "a paid run asks for its yes on a terminal, never from an agent or with no terminal, so it needs --yes, and the person paying must agree to the cost first: run with --dry-run, show them the estimate, and pass --yes only after they say yes";

/// The environment variable that says an agent is running gp, and its
/// value when there is one: `GP_CALLER`, which gp mcp sets on every gp it
/// runs, or `AI_AGENT` or `CLAUDECODE`, which agents' shells set.
pub(crate) fn agent_caller(
    var: &dyn Fn(&str) -> Option<std::ffi::OsString>,
) -> Option<&'static str> {
    ["GP_CALLER", "AI_AGENT", "CLAUDECODE"]
        .into_iter()
        .find(|k| var(k).is_some_and(|v| !v.is_empty() && v != "0"))
}

/// Who a paid call asks: whether a person is at a terminal, the
/// environment that says an agent runs gp, and where the person's answer
/// is read. [`Person::here`] is this process's; a test makes its own.
#[derive(Clone, Copy)]
pub(crate) struct Person {
    pub terminal: bool,
    pub var: fn(&str) -> Option<std::ffi::OsString>,
    /// One line the person typed.
    pub answer: fn() -> std::io::Result<String>,
}

impl Person {
    /// This process: its stdin, its environment.
    pub(crate) fn here() -> Self {
        Self {
            terminal: std::io::stdin().is_terminal(),
            var: |k| std::env::var_os(k),
            answer: || {
                let mut line = String::new();
                std::io::stdin().lock().read_line(&mut line)?;
                Ok(line)
            },
        }
    }
}

/// How a paid call gets its yes, as [`spend_gate`] found it. It is not the
/// yes: only [`Spend::confirm`] says the call may be made.
#[must_use = "a paid call is made only after Spend::confirm"]
pub(crate) enum Spend {
    /// `--yes`: the person agreed before gp ran.
    Given,
    /// A person at a terminal, to be asked.
    Ask(Person),
}

impl Spend {
    /// `--yes`, or the person's typed yes after `plan` and `question` on
    /// the terminal. Anything but `yes` refuses, and nothing is spent.
    pub(crate) fn confirm(self, plan: &str, question: &str) -> Result<()> {
        let Spend::Ask(p) = self else {
            return Ok(());
        };
        if !plan.is_empty() {
            eprintln!("{}", plan.trim_end());
        }
        eprint!("{question} Type yes: ");
        let _ = std::io::stderr().flush();
        let line = (p.answer)().context("reading the yes")?;
        if line.trim() != "yes" {
            bail!("not confirmed; nothing was sent and nothing was spent");
        }
        Ok(())
    }
}

/// Before anything of a paid run: `--yes`, or a person at a terminal to
/// ask later ([`Spend::confirm`]); else the refusal that names `--yes`.
pub(crate) fn spend_gate(yes: bool, person: Person) -> Result<Spend> {
    if yes {
        return Ok(Spend::Given);
    }
    if !person.terminal || agent_caller(&person.var).is_some() {
        bail!("{NEEDS_YES}");
    }
    Ok(Spend::Ask(person))
}

/// The paid pass of a run, under the run folder's lock, which it takes
/// and gives back.
#[allow(clippy::too_many_arguments)]
pub fn paid_run(
    a: &GenerateArgs,
    tdir: &Path,
    run: &Path,
    sheets: &Path,
    manifest: &Manifest,
    calls: Vec<Call>,
    ledger: Ledger,
    cap: u32,
    text: &str,
    total: u32,
    again: &BTreeSet<String>,
    client: &Client,
) -> Result<Outcome> {
    lock(run)?;
    let res = paid_run_locked(
        a, tdir, run, sheets, manifest, calls, ledger, cap, text, total, again, client,
    );
    unlock(run);
    res
}

#[allow(clippy::too_many_arguments)]
fn paid_run_locked(
    a: &GenerateArgs,
    tdir: &Path,
    run: &Path,
    sheets: &Path,
    manifest: &Manifest,
    calls: Vec<Call>,
    ledger: Ledger,
    cap: u32,
    text: &str,
    total: u32,
    again: &BTreeSet<String>,
    client: &Client,
) -> Result<Outcome> {
    // A call on a model that takes a seed sends one gp picked, and its
    // candidate keeps it (GitHub issue 287).
    // A pose's regenerate sends its recorded seed on its enhance call.
    let mut calls = calls;
    for c in &mut calls {
        let kept = a.seed.filter(|_| c.id.starts_with("enhance:"));
        c.seed = seed_for(&c.model, c.seed.or(kept));
    }
    // The balance, a free call, before asking.
    confirm_spend(client, spend_gate(a.yes, Person::here())?, text, cap, total)?;
    let mut runner = Runner {
        client,
        run: run.to_owned(),
        ledger,
        cap,
        concurrency: a.concurrency as usize,
        retries: a.retries,
        poll: Duration::from_millis(a.poll_ms.max(1)),
        results: BTreeMap::new(),
        tasks: BTreeMap::new(),
        snapped: BTreeMap::new(),
        log: Vec::new(),
    };
    let first = runner.pass(&calls, again)?;
    // A call taken up from the ledger was sent before, with the seed its
    // submitted line kept: the seed picked above was never sent.
    for c in &mut calls {
        if let Some(seed) = first.sent_seeds.get(&c.id) {
            c.seed = *seed;
        }
    }
    // Each enhanced frame against its piece: the new figure has to keep
    // the original's outline, since the game lays other pictures (a
    // glass, a hand, the counter) against it.
    if a.enhance && a.rotate != 0 {
        for c in calls.iter().filter(|c| c.id.starts_with("enhance:")) {
            // Only a result this run made: a failed call leaves the
            // earlier one, already turned back.
            if !first.done.iter().any(|d| d == &c.id) || !c.out.is_file() {
                continue;
            }
            if let Ok(img) = Rgba::load(&c.out) {
                fs::write(&c.out, turn(&img, 360 - a.rotate).png())?;
                if let Some((_, Source::File(p))) = c.refs.iter().find(|(t, _)| t == "orig")
                    && let Ok(pi) = Rgba::load(p)
                {
                    fs::write(p, turn(&pi, 360 - a.rotate).png())?;
                }
                if let Some(p) = &c.paste
                    && unpasted(c, p).is_none()
                {
                    paste(&c.out, p)?;
                }
            }
        }
    }
    // Every selected frame's result goes into its cell, made in this run
    // or an earlier one: a sheet written again (new words) loses what was
    // pasted into it, and the ledger skips a frame it already has.
    if a.enhance && a.slices == 1 {
        for c in calls
            .iter()
            .filter(|c| c.id.starts_with("enhance:") && !c.id.contains("#s"))
        {
            if let Some(p) = &c.paste
                && c.out.is_file()
                && !first.done.iter().any(|d| d == &c.id)
                && unpasted(c, p).is_none()
            {
                paste(&c.out, p)?;
            }
        }
    }
    if a.enhance && a.slices > 1 {
        let mut frames: BTreeMap<String, Vec<&Call>> = BTreeMap::new();
        for c in calls.iter().filter(|c| c.id.contains("#s")) {
            let frame = c.id.split("#s").next().unwrap_or(&c.id).to_owned();
            frames.entry(frame).or_default().push(c);
        }
        for (frame, secs) in &frames {
            // Every section of the frame, made in this run or an earlier
            // one (`--only CELL#sK` remakes one).
            let Some((_, Source::File(sec))) = secs[0].refs.iter().find(|(t, _)| t == "orig")
            else {
                continue;
            };
            let k0 = secs[0].id.rsplit("#s").next().unwrap_or("0");
            let piece = PathBuf::from(
                sec.to_string_lossy()
                    .replace(&format!(".s{k0}.png"), ".png"),
            );
            let out = PathBuf::from(
                secs[0]
                    .out
                    .to_string_lossy()
                    .replace(&format!(".s{k0}.png"), ".png"),
            );
            let parts: Vec<PathBuf> = (0..a.slices * a.slices)
                .map(|k| out.with_extension(format!("s{k}.png")))
                .collect();
            let cell = frame.trim_start_matches("enhance:");
            let paste = manifest
                .cell_call(cell, 0)
                .and_then(|c| c.paste)
                .filter(|p| unpasted(secs[0], p).is_none());
            if stitch(&piece, &parts, a.slices, 8, &out, paste.as_ref())? {
                runner.say(format!(
                    "{frame}: stitched from {} sections, {}",
                    parts.len(),
                    out.display()
                ));
            }
        }
    }
    if a.enhance {
        let mut stitched: Vec<Call> = Vec::new();
        for c in calls.iter().filter(|c| c.id.contains("#s")) {
            let (frame, k) = c.id.rsplit_once("#s").unwrap_or((&c.id, "0"));
            if stitched.iter().any(|w| w.id == frame) {
                continue;
            }
            let mut w = c.clone();
            w.id = frame.to_owned();
            w.out = PathBuf::from(
                c.out
                    .to_string_lossy()
                    .replace(&format!(".s{k}.png"), ".png"),
            );
            if let Some((_, Source::File(f))) = w.refs.first_mut() {
                *f = PathBuf::from(f.to_string_lossy().replace(&format!(".s{k}.png"), ".png"));
            }
            stitched.push(w);
        }
        for c in calls
            .iter()
            .filter(|c| c.id.starts_with("enhance:") && !c.id.contains("#s"))
            .chain(stitched.iter())
        {
            let Some((_, Source::File(piece))) = c.refs.iter().find(|(t, _)| t == "orig") else {
                continue;
            };
            if !c.out.is_file() {
                continue;
            }
            // A call that failed in this run made no picture: the file
            // there is an earlier candidate's, and its score read as why
            // the call failed (GitHub issue 108).
            if first.failed.iter().any(|(id, _)| id == &c.id) {
                continue;
            }
            let cell = c.id.trim_start_matches("enhance:");
            // A pose with a figure box is scored inside it.
            let within = (!cell.contains('#'))
                .then(|| {
                    Some(figure_region(
                        gp_mcp::pose::original_size(run, cell)?,
                        gp_mcp::pose::read(run, cell)?.figure_box?,
                        png_size(piece)?,
                    ))
                })
                .flatten();
            let matched = outline_match(piece, &c.out, a.outline, within);
            // A whole frame this run made is one more candidate of its pose
            // (gp_mcp::pose), kept apart, so a later round overwrites none.
            if !cell.contains('#') && first.done.iter().any(|d| d == &c.id) {
                let made = gp_mcp::pose::Made {
                    model: &c.model,
                    credits: c.credits,
                    outline: matched.map(|m| m.0),
                    prompt: &c.prompt,
                    refs: c.refs.iter().map(|(t, _)| t.clone()).collect(),
                };
                let (key, task, attempt) = first.made.get(&c.id).cloned().unwrap_or_default();
                let mut sent = sent_with(run, cell, c, a.try_layer.as_deref(), &key, &task);
                sent.attempt = attempt;
                sent.origin = a.origin.clone().unwrap_or_default();
                // The snap step ran when the result came down.
                if let Some(s) = runner.snapped.get(&c.id) {
                    sent.settings.extend(s.clone());
                }
                if let Err(e) =
                    gp_mcp::pose::add_candidate_sent(run, cell, &c.out, &made, Some(&sent))
                {
                    runner.say(format!("{}: not kept as a candidate: {e}", c.id));
                }
            }
            if let Some((share, ok)) = matched {
                runner.say(format!(
                    "{}: outline {:.0}% of the original's{}",
                    c.id,
                    share * 100.0,
                    if ok {
                        String::new()
                    } else {
                        format!(
                            ", under {:.0}%: make it again (--again --only {})",
                            a.outline * 100.0,
                            c.cells.join(",")
                        )
                    }
                ));
            }
        }
    }
    // A record beside each frame made: what was sent and how, so it can be
    // made again. The piece is from the player's ROM and is never kept, so
    // the record names the command that draws it.
    if a.enhance {
        for c in calls
            .iter()
            .filter(|c| c.id.starts_with("enhance:") && first.done.iter().any(|d| d == &c.id))
        {
            let cell = c.id.trim_start_matches("enhance:");
            let cell = cell.split('#').next().unwrap_or(cell);
            let mut refs = Vec::new();
            for (tag, s) in &c.refs {
                if let Source::File(f) = s {
                    let sha = fs::read(f)
                        .map(|b| {
                            use sha2::Digest as _;
                            hex::encode(sha2::Sha256::digest(&b))
                        })
                        .unwrap_or_default();
                    // The exact bytes sent, kept by their hash in the run
                    // (outside any repo), so --replay can send them again.
                    let kept = keep_ref(run, f, &sha);
                    refs.push(json!({"tag": tag, "file": f, "sha256": sha, "kept": kept}));
                }
            }
            let parts: Vec<String> = manifest
                .cells
                .get(cell)
                .map(|(m, _, _)| {
                    if m.parts.is_empty() {
                        m.pictures
                            .first()
                            .and_then(|p| p.first())
                            .map(|p| vec![format!("{p}@0,0")])
                            .unwrap_or_default()
                    } else {
                        m.parts
                            .iter()
                            .map(crate::theme_board_kit::FigurePart::piece_arg)
                            .collect()
                    }
                })
                .unwrap_or_default();
            let rec = json!({
                "format": "gp-enhance 1",
                "cell": cell,
                "call": c.id,
                "model": c.model,
                "ratio": c.ratio,
                "quality": c.quality,
                "credits": c.credits,
                "prompt": c.prompt,
                "references": refs,
                "piece": format!("gp theme look piece --game {} {}{}{}", tdir.display(), parts.join(" "), a.sheet.as_ref().map(|s| format!(" --sheet {}", s.display())).unwrap_or_default(), a.theme.as_ref().map(|s| format!(" --theme {}", s.display())).unwrap_or_default()),
                "rotate": a.rotate,
                "gray": a.gray,
                "slices": a.slices,
                // The character's reference: `gp theme fit --large` checks
                // the frame's colours against it.
                "character": a.character.iter().filter_map(|w| w.split_once('=')).map(|(_, f)| fs::canonicalize(f).unwrap_or_else(|_| PathBuf::from(f))).collect::<Vec<_>>(),
                "out": c.out,
                "made": chrono_now(),
            });
            let f = c.out.with_extension("json");
            fs::write(&f, serde_json::to_string_pretty(&rec)?)?;
        }
    }
    let mut rounds = Vec::new();
    let mut post = json!(null);
    // A free picture is the theme's to cut, and a piece is taken into the
    // theme by hand: no kit to fit them into.
    if !a.no_fit && a.picture.is_none() && a.pieces.is_none() && first.stopped.is_none() {
        let theme = run.join("theme");
        for round in 0..=a.retries {
            let mut fit = gp()?;
            fit.args(["theme", "fit"]).arg(tdir);
            fit.arg("--sheets").arg(sheets).arg("-o").arg(&theme);
            fit.arg("--contact").arg(run.join("contact.png"));
            let fo = fit.output()?;
            if !fo.status.success() {
                let msg = format!(
                    "gp theme fit failed; the results are in {}: {}",
                    sheets.display(),
                    String::from_utf8_lossy(&fo.stderr).trim()
                );
                runner.say(msg.clone());
                post = json!({"fit": msg});
                break;
            }
            let mut ck = gp()?;
            ck.args(["--json", "theme", "check"])
                .arg(tdir)
                .arg("--theme")
                .arg(&theme)
                .arg("--original");
            if let Some(r) = &a.rom {
                ck.arg("--rom").arg(r);
            }
            let co = ck.output()?;
            let v: Value = serde_json::from_slice(&co.stdout).unwrap_or(Value::Null);
            let (slots, verdict) = refused_slots(&v);
            let cells: Vec<String> = manifest
                .cells
                .iter()
                // Never a cell with no pose words, here as in the plan.
                .filter(|(_, (c, _, _))| slots.contains(&c.slot) && !c.unworded)
                .map(|(k, _)| k.clone())
                .collect();
            let pictures: Vec<&Call> = manifest
                .calls
                .iter()
                .filter(|c| c.kind == "picture" && c.slots.iter().any(|s| slots.contains(s)))
                .collect();
            rounds.push(json!({"round": round, "readability": verdict, "refused_slots": slots, "cells": cells}));
            runner.say(format!(
                "check round {round}: readability {verdict}, {} slots refused, {} cells to make again",
                slots.len(),
                cells.len()
            ));
            if cells.is_empty() && pictures.is_empty() {
                break;
            }
            if round == a.retries {
                runner.say(format!(
                    "after {} rounds these slots are still refused; a person picks: {}",
                    a.retries,
                    slots.join(", ")
                ));
                break;
            }
            let mut again_calls: Vec<Call> = cells
                .iter()
                .filter_map(|c| manifest.cell_call(c, round + 1))
                .collect();
            for p in pictures {
                let mut p = p.clone();
                p.id = format!("{}#r{}", p.id, round + 1);
                again_calls.push(p);
            }
            // Their references are done; the pass needs them as calls.
            let mut with_refs: Vec<Call> = manifest
                .calls
                .iter()
                .filter(|c| c.kind != "sheet" && c.kind != "picture")
                .cloned()
                .collect();
            with_refs.extend(again_calls.iter().cloned());
            // A round is made only with every prompt file of its calls
            // read (GitHub issue 129): none goes out with an empty prompt.
            if let Err(e) = manifest.need(&with_refs) {
                runner.say(format!("round {} not made: {e:#}", round + 1));
                break;
            }
            let p = runner.pass(&with_refs, &BTreeSet::new())?;
            if p.stopped.is_some() {
                rounds.push(json!({"stopped": p.stopped}));
                break;
            }
        }
        if post.is_null() {
            runner.say(format!(
                "contact sheet: {}",
                run.join("contact.png").display()
            ));
        }
    }
    let spent = runner.ledger.spent();
    let text = format!(
        "{}\n{} done, {} failed, {} blocked; {spent} credits spent or held ({}) of a cap of {cap}{}\nledger: {}",
        runner.log.join("\n"),
        first.done.len(),
        first.failed.len(),
        first.blocked.len(),
        dollars(spent),
        first
            .stopped
            .as_ref()
            .map(|s| format!("\nstopped: {s}; run the same command again to continue"))
            .unwrap_or_default(),
        gp_mcp::pose::real(&run.join("ledger.jsonl")).display()
    );
    let exit = u8::from(first.stopped.is_some() || !first.failed.is_empty());
    Ok(Outcome {
        json: json!({
            "run": run,
            "pass": first,
            "rounds": rounds,
            "post": post,
            "credits": spent,
            "dollars": f64::from(spent) * rw::DOLLARS_PER_CREDIT,
            "cap": cap,
        }),
        text,
        exit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A step's gp is told the games checkout this process found, as gp
    /// serve's own is told nothing else: the one gp serve was started with.
    #[test]
    fn a_steps_gp_is_given_the_games_checkout_found_here() {
        let games = tempfile::tempdir().unwrap();
        gp_cli_kit::games::serve_games(games.path());
        let found = gp_cli_kit::games::games_dir(None).expect("a games checkout");
        let c = gp().unwrap();
        let given = c
            .get_envs()
            .find(|(k, _)| *k == "GP_GAMES_DIR")
            .and_then(|(_, v)| v)
            .map(PathBuf::from);
        assert_eq!(given, Some(found));
    }

    /// A cell of one colour bank is shown in another (`gp theme pose sheet
    /// --banks`) by its parts with no bank, then in that one.
    #[test]
    fn a_piece_shown_in_another_bank_loses_its_own_first() {
        let parts = vec![
            "sprite-guest-1a@3@0,0".to_owned(),
            "sprite-guest-2b@32,0,flipped".to_owned(),
            "frame-82-0.png@0,0".to_owned(),
            "sprite-guest-1c@1".to_owned(),
        ];
        let plain = plain_parts(parts);
        assert_eq!(
            plain,
            [
                "sprite-guest-1a@0,0",
                "sprite-guest-2b@32,0,flipped",
                "frame-82-0.png@0,0",
                "sprite-guest-1c",
            ]
        );
        assert_eq!(
            banked_parts(plain, 0),
            [
                "sprite-guest-1a@0@0,0",
                "sprite-guest-2b@0@32,0,flipped",
                "frame-82-0.png@0,0",
                "sprite-guest-1c@0",
            ]
        );
    }

    /// GitHub issue 137: a pose's piece in a colour bank names each board
    /// sprite in that bank, as `gp theme look piece` takes it. A part
    /// already in a bank, and one that is no board sprite, stay.
    #[test]
    fn a_piece_in_a_colour_bank_names_each_sprite_in_it() {
        let parts = vec![
            "sprite-guest-1a@0,0".to_owned(),
            "sprite-guest-1b@0,16,flipped".to_owned(),
            "sprite-mug-07@2@8,8".to_owned(),
            "sprite-guest-1c".to_owned(),
            "screen-room@0,0".to_owned(),
        ];
        assert_eq!(
            banked_parts(parts, 3),
            [
                "sprite-guest-1a@3@0,0",
                "sprite-guest-1b@3@0,16,flipped",
                "sprite-mug-07@2@8,8",
                "sprite-guest-1c@3",
                "screen-room@0,0",
            ]
        );
    }

    #[test]
    fn an_enhance_piece_is_cut_through_the_themes_cut_rules_only() {
        let d = tempfile::tempdir().unwrap();
        let theme = d.path().join("look");
        fs::create_dir_all(theme.join("theme/art")).unwrap();
        fs::write(theme.join("theme/look.txt"), "gp-look 1\nart art.txt\n").unwrap();
        fs::write(
            theme.join("theme/art.txt"),
            "gp-art 1\nscale 2\npic sprite-a-01 art/a.png 32 32 0 0\nalso sprite-a-02 art/glass.png 32 32 0 0\n\
             #+ recolor sprite-a-02 box=1,1,4,4 9=-\n# fit-cut recolor sprite-a-03 box=0,0,2,2 1=-\n",
        )
        .unwrap();
        let run = d.path().join("run");
        fs::create_dir_all(&run).unwrap();
        let view = cut_rules_only(&theme, &run).unwrap();
        let out = view.0.clone();
        let art = fs::read_to_string(out.join("theme/art.txt")).unwrap();
        assert!(art.contains("scale 2"));
        assert!(art.contains("#+ recolor sprite-a-02 box=1,1,4,4 9=-"));
        assert!(
            art.contains("#+ recolor sprite-a-03 box=0,0,2,2 1=-"),
            "a cut fit switched off still cuts the piece"
        );
        assert!(
            !art.contains("pic "),
            "no new picture of the theme's in the piece"
        );
        assert!(
            !art.contains("also "),
            "no prop of the theme's in the piece"
        );
        assert!(out.join("theme/look.txt").exists());
    }

    /// GitHub issue 104: each call cuts its pieces through a view of the
    /// theme of its own, so calls for different poses of one run started
    /// together neither remove each other's view nor fail linking a file
    /// the other linked ("File exists (os error 17)"), and a view goes with
    /// its call.
    #[test]
    fn calls_started_together_on_one_run_each_get_their_own_view_of_the_theme() {
        let d = tempfile::tempdir().unwrap();
        let theme = d.path().join("look");
        fs::create_dir_all(theme.join("theme/art")).unwrap();
        fs::write(theme.join("theme/look.txt"), "gp-look 1\nart art.txt\n").unwrap();
        fs::write(theme.join("theme/art/a.png"), b"a").unwrap();
        fs::write(theme.join("look.toml"), "name = \"look\"\n").unwrap();
        fs::write(
            theme.join("theme/art.txt"),
            "gp-art 1\nscale 2\n#+ recolor sprite-a-02 box=1,1,4,4 9=-\n",
        )
        .unwrap();
        let run = d.path().join("run");
        fs::create_dir_all(&run).unwrap();
        // One call's view is still there, whole, when the next is made.
        let first = cut_rules_only(&theme, &run).unwrap();
        let second = cut_rules_only(&theme, &run).unwrap();
        assert_ne!(first.0, second.0);
        for v in [&first, &second] {
            assert!(v.0.join("theme/art.txt").is_file(), "{}", v.0.display());
            assert!(v.0.join("theme/look.txt").exists());
            assert!(v.0.join("look.toml").exists());
        }
        let gone = first.0.clone();
        drop(first);
        assert!(!gone.exists(), "a view goes with its call");
        assert!(second.0.join("theme/art.txt").is_file());
        drop(second);
        // Many at the same moment, as the pose editor's GENERATE of several
        // poses starts them: every one is made and read whole.
        let made: Vec<Result<String>> = std::thread::scope(|s| {
            let calls: Vec<_> = (0..8)
                .map(|_| {
                    s.spawn(|| {
                        let mut art = String::new();
                        for _ in 0..25 {
                            let v = cut_rules_only(&theme, &run)?;
                            art = fs::read_to_string(v.0.join("theme/art.txt"))?;
                            fs::metadata(v.0.join("theme/look.txt"))?;
                        }
                        Ok(art)
                    })
                })
                .collect();
            calls.into_iter().map(|c| c.join().unwrap()).collect()
        });
        for m in made {
            let art = m.unwrap_or_else(|e| panic!("a call failed: {e:#}"));
            assert!(art.contains("#+ recolor sprite-a-02"));
        }
        // Nothing is left behind, and the theme is as it was.
        assert_eq!(fs::read_dir(run.join("piece-themes")).unwrap().count(), 0);
        assert!(theme.join("theme/art/a.png").is_file());
    }

    /// A sheets folder in `gp-sheets 1`, as gp theme sheet writes one.
    pub(crate) fn write_sheets(d: &Path, hero: &str, picture: &str) {
        for sub in ["refs", "pictures"] {
            fs::create_dir_all(d.join(sub)).unwrap();
        }
        fs::write(d.join("sheet-01.png"), Rgba::new(1024, 1024).png()).unwrap();
        fs::write(
            d.join("pictures/picture-stage.guide.png"),
            Rgba::new(256, 240).png(),
        )
        .unwrap();
        for (f, t) in [
            (
                "refs/style-board.gen4_image.txt",
                "A style board of folded paper.",
            ),
            ("refs/turn-hero.gen4_image.txt", hero),
            (
                "sheet-01.gpt_image_2.txt",
                "Fill each bordered cell of @grid with @turn_hero in @style_board.",
            ),
            ("sheet-01.gen4_image.txt", "Fill @grid with @turn_hero."),
            ("pictures/picture-stage.gen4_image.txt", picture),
        ] {
            fs::write(d.join(f), t).unwrap();
        }
        fs::write(
            d.join("sheets.json"),
            serde_json::to_string(&json!({
                "format": "gp-sheets 1", "game": "test", "style": null, "key": "#FF00FF",
                "refs": [
                    {"id": "style-board", "kind": "style-board", "slots": [], "model": "gen4_image", "ratio": "1920:1080",
                     "prompt_file": "refs/style-board.gen4_image.txt", "out": "refs/style-board.png", "refs": []},
                    {"id": "turn-hero", "kind": "turnaround", "subject": "hero", "slots": ["entity.player"], "model": "gen4_image",
                     "ratio": "1440:1080", "prompt_file": "refs/turn-hero.gen4_image.txt", "out": "refs/turn-hero.png", "refs": ["style-board"]}
                ],
                "sheets": [{"id": "sheet-01", "image": "sheet-01.png", "size": [1024, 1024], "scale": 16, "model": "gpt_image_2",
                    "prompts": {"gpt_image_2": "sheet-01.gpt_image_2.txt", "gen4_image": "sheet-01.gen4_image.txt"},
                    "out": "sheet-01.out.png", "refs": ["style-board", "turn-hero"],
                    "cells": [{"cell": "A01", "slot": "entity.player", "label": "hero", "frames": [0, 3], "frame_names": ["base", "clip1.0"],
                               "rect": [16, 48, 256, 256], "body": [32, 64, 224, 224], "size": [16, 16], "anchor": "bottom",
                               "baseline": 300, "pose": "standing"}]}],
                "pictures": [{"id": "picture-stage", "slot": "picture.stage.main", "size": [256, 240], "model": "gen4_image",
                    "ratio": "1440:1080", "prompt_file": "pictures/picture-stage.gen4_image.txt", "out": "pictures/picture-stage.out.png",
                    "guide": "pictures/picture-stage.guide.png", "refs": ["style-board", "guide"]}],
                "code": [{"slot": "font", "why": "8 by 8"}]
            }))
            .unwrap(),
        )
        .unwrap();
    }

    fn manifest_dir() -> tempfile::TempDir {
        let t = tempfile::tempdir().unwrap();
        write_sheets(
            t.path(),
            "A hero turnaround in @style_board.",
            "A stage in @style_board on @guide.",
        );
        t
    }

    #[test]
    fn the_manifest_reads_as_calls_with_credits() {
        let t = manifest_dir();
        let m = Manifest::read(t.path(), "high").unwrap();
        let ids: Vec<&str> = m.calls.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "ref:style-board",
                "ref:turn-hero",
                "sheet:sheet-01",
                "picture:picture-stage"
            ]
        );
        let credits: Vec<u32> = m.calls.iter().map(|c| c.credits).collect();
        assert_eq!(credits, [8, 8, 20, 8]);
        assert_eq!(m.calls[2].ratio, "1920:1920");
        let tags: Vec<&str> = m.calls[2].refs.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(tags, ["grid", "style_board", "turn_hero"]);
        assert_eq!(m.calls[2].after(), ["ref:style-board", "ref:turn-hero"]);
        assert_eq!(m.calls[2].out, t.path().join("sheet-01.out.png"));
        let tags: Vec<&str> = m.calls[3].refs.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(tags, ["style_board", "guide"]);
        assert_eq!(m.code, [("font".to_owned(), "8 by 8".to_owned())]);
        let cell = m.cell_call("A01", 1).unwrap();
        assert_eq!(cell.id, "cell:A01#r1");
        assert_eq!(cell.out, t.path().join("cells/A01.r1.png"));
        assert!(
            cell.prompt.contains("@style_board and @turn_hero"),
            "{}",
            cell.prompt
        );
        let p = cell.paste.unwrap();
        assert_eq!((p.rect, p.grid), ([16, 48, 256, 256], [1024, 1024]));
    }

    #[test]
    fn a_card_image_is_used_and_not_made() {
        let t = manifest_dir();
        let f = t.path().join("sheets.json");
        let mut v: Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
        v["refs"][1]["image"] = json!("/cards/hero.png");
        fs::write(&f, v.to_string()).unwrap();
        let m = Manifest::read(t.path(), "high").unwrap();
        assert!(m.calls.iter().all(|c| c.id != "ref:turn-hero"));
        assert!(
            m.calls[1]
                .refs
                .contains(&("turn_hero".into(), Source::File("/cards/hero.png".into())))
        );
    }

    #[test]
    fn a_cell_pastes_into_its_filled_grid() {
        let t = tempfile::tempdir().unwrap();
        let sheet = t.path().join("s.png");
        fs::write(&sheet, Rgba::new(512, 512).png()).unwrap();
        // A figure on the model's own pale ground, which the paste cuts.
        let mut cell = Rgba::new(10, 10);
        cell.pixels.fill([240, 240, 240, 255]);
        for y in 1..9 {
            for x in 1..9 {
                cell.set(x, y, [1, 2, 3, 255]);
            }
        }
        fs::write(t.path().join("c.png"), cell.png()).unwrap();
        paste(
            &t.path().join("c.png"),
            &Paste {
                sheet: sheet.clone(),
                rect: [100, 100, 200, 100],
                grid: [1024, 1024],
                clear: None,
                fit_to: None,
                figure: false,
                ground: None,
                own: Vec::new(),
            },
        )
        .unwrap();
        let s = Rgba::load(&sheet).unwrap();
        // The rect at half size is 50,50 100x50: the cell 50x50, centered,
        // its figure 40x40 inside its cut ground.
        assert_eq!(s.get(50, 50), [255, 0, 255, 255]);
        assert_eq!(s.get(76, 51), [255, 0, 255, 255]);
        assert_eq!(s.get(81, 56), [1, 2, 3, 255]);
        assert_eq!(s.get(118, 93), [1, 2, 3, 255]);
        assert_eq!(s.get(126, 99), [255, 0, 255, 255]);
        assert_eq!(s.get(10, 10), [0, 0, 0, 0]);
    }

    /// GitHub issue 237: the paste clears the ground the pose was sent on.
    /// A pink-purple figure on green keeps its skin and loses the green it
    /// shuts in; on magenta it keeps its skin too, and the pocket goes.
    #[test]
    fn the_paste_clears_the_poses_own_ground_and_keeps_a_pink_figure() {
        const PINK: [u8; 4] = [200, 90, 210, 255];
        const KEY: [u8; 4] = [255, 0, 255, 255];
        let t = tempfile::tempdir().unwrap();
        for (name, ground, pocket, sent) in [
            (
                "green",
                [56, 232, 40, 255],
                [70, 225, 50, 255],
                Some([0, 255, 0]),
            ),
            ("magenta", [249, 47, 239, 255], [247, 66, 208, 255], None),
        ] {
            let sheet = t.path().join(format!("{name}.sheet.png"));
            fs::write(&sheet, Rgba::new(64, 64).png()).unwrap();
            let mut cell = Rgba::new(64, 64);
            cell.pixels.fill(ground);
            for y in 8..56 {
                for x in 8..56 {
                    let edge = !(12..52).contains(&x) || !(12..52).contains(&y);
                    let hole = (24..32).contains(&x) && (24..32).contains(&y);
                    cell.set(
                        x,
                        y,
                        if edge {
                            [20, 10, 30, 255]
                        } else if hole {
                            pocket
                        } else {
                            PINK
                        },
                    );
                }
            }
            let f = t.path().join(format!("{name}.png"));
            fs::write(&f, cell.png()).unwrap();
            paste(
                &f,
                &Paste {
                    sheet: sheet.clone(),
                    rect: [0, 0, 64, 64],
                    grid: [64, 64],
                    clear: None,
                    fit_to: None,
                    figure: false,
                    ground: sent,
                    own: Vec::new(),
                },
            )
            .unwrap();
            let s = Rgba::load(&sheet).unwrap();
            assert_eq!(s.get(2, 2), KEY, "{name}");
            assert_eq!(s.get(27, 27), KEY, "{name}: the pocket");
            let pink = s.pixels.iter().filter(|p| **p == PINK).count();
            assert_eq!(pink, 40 * 40 - 64, "{name}: the figure's own pink");
            assert!(
                s.pixels.iter().all(|p| *p == KEY || p[..3] != KEY[..3]),
                "{name}"
            );
            assert!(
                !s.pixels.iter().any(|p| *p != KEY
                    && crate::theme_fit::near_color(*p, [ground[0], ground[1], ground[2]], 60)),
                "{name}: no ground left"
            );
        }
        // A paste read for a pose takes its character's ground, when it
        // has one, and writes none into the pose's frame.
        let p = Paste {
            sheet: PathBuf::from("s.png"),
            rect: [0, 0, 1, 1],
            grid: [1, 1],
            clear: None,
            fit_to: None,
            figure: false,
            ground: None,
            own: Vec::new(),
        };
        assert!(!serde_json::to_string(&p).unwrap().contains("ground"));
    }

    /// Calls side by side paste into one sheet; each cell is kept (ES03's
    /// paste was lost to another's save, 2026-12-04).
    #[test]
    fn cells_pasted_at_once_all_stay() {
        let t = tempfile::tempdir().unwrap();
        let sheet = t.path().join("s.png");
        fs::write(&sheet, Rgba::new(512, 512).png()).unwrap();
        let mut cell = Rgba::new(10, 10);
        cell.pixels.fill([240, 240, 240, 255]);
        for y in 1..9 {
            for x in 1..9 {
                cell.set(x, y, [1, 2, 3, 255]);
            }
        }
        fs::write(t.path().join("c.png"), cell.png()).unwrap();
        std::thread::scope(|sc| {
            for k in 0..8u32 {
                let (sheet, c) = (sheet.clone(), t.path().join("c.png"));
                sc.spawn(move || {
                    paste(
                        &c,
                        &Paste {
                            sheet,
                            rect: [k * 128, 0, 100, 100],
                            grid: [1024, 1024],
                            clear: None,
                            fit_to: None,
                            figure: false,
                            ground: None,
                            own: Vec::new(),
                        },
                    )
                    .unwrap();
                });
            }
        });
        let s = Rgba::load(&sheet).unwrap();
        for k in 0..8u32 {
            assert_eq!(s.get(k * 64 + 25, 25), [1, 2, 3, 255], "cell {k}");
        }
    }

    /// A made-up pose three tiles tall, 16 by 48 game pixels: the top tile
    /// holds an object the game draws itself, the figure is the middle
    /// tile. Its run folder with the frame an enhance run kept (the piece
    /// pasted at 8,8 of a 64 by 64 grid, a sheet of 512 pixels a side, the
    /// fit box the box of all its solid pixels, object included), and the
    /// sheet's file.
    fn tall_pose(d: &Path) -> (PathBuf, PathBuf) {
        let run = d.join("run");
        fs::create_dir_all(run.join("poses").join("R01")).unwrap();
        let sheet = d.join("sheet-01.out.png");
        fs::write(&sheet, Rgba::new(512, 512).png()).unwrap();
        fs::write(
            gp_mcp::pose::frame_path(&run, "R01"),
            json!({"size": [16, 48], "paste": {
                "sheet": sheet, "rect": [8, 8, 16, 48], "grid": [64, 64], "fit_to": [8, 8, 16, 32],
            }})
            .to_string(),
        )
        .unwrap();
        (run, sheet)
    }

    /// A result in the piece's own shape, 200 by 600, its figure the rows
    /// `rows` on flat magenta, with nothing drawn where the object is.
    fn tall_result(f: &Path, rows: std::ops::Range<u32>) {
        let mut img = Rgba::new(200, 600);
        img.pixels.fill([255, 0, 255, 255]);
        for y in rows {
            for x in 40..160 {
                img.set(x, y, [20, 60, 200, 255]);
            }
        }
        fs::write(f, img.png()).unwrap();
    }

    /// The first and last rows of a sheet that hold the figure's colour.
    fn figure_rows(sheet: &Path) -> (u32, u32) {
        let s = Rgba::load(sheet).unwrap();
        let has = |y: u32| (0..s.width).any(|x| s.get(x, y) == [20, 60, 200, 255]);
        (
            (0..s.height).find(|&y| has(y)).unwrap(),
            (0..s.height).rev().find(|&y| has(y)).unwrap(),
        )
    }

    /// GitHub issue 109: a pose whose original holds something the game
    /// draws itself says where its figure is, and a result in the piece's
    /// own shape is fitted onto that box, standing on its bottom row,
    /// wherever the model drew the figure. Without a box the paste is the
    /// point for point one it was.
    #[test]
    fn a_pose_with_a_figure_box_stands_its_figure_on_the_boxs_bottom_row() {
        let d = tempfile::tempdir().unwrap();
        let (run, sheet) = tall_pose(d.path());
        // The original's figure ends at row 400 of 600 (two thirds). One
        // result draws it 3% of the frame high, one 3% short.
        let (high, short) = (d.path().join("high.png"), d.path().join("short.png"));
        tall_result(&high, 182..382);
        tall_result(&short, 200..382);
        // No box in the record: the paste kept in the frame, as it was, and
        // a same-shape result goes point for point, its fit box unused.
        let kept = paste_of(&run, "R01").unwrap();
        assert!(!kept.figure);
        assert_eq!(kept.fit_to, Some([8, 8, 16, 32]));
        assert!(!serde_json::to_string(&kept).unwrap().contains("figure"));
        paste(&high, &kept).unwrap();
        let before = fs::read(&sheet).unwrap();
        fs::write(&sheet, Rgba::new(512, 512).png()).unwrap();
        paste(
            &high,
            &Paste {
                fit_to: None,
                ..kept.clone()
            },
        )
        .unwrap();
        assert_eq!(
            fs::read(&sheet).unwrap(),
            before,
            "with no figure box a same-shape result is pasted as it was, byte for byte"
        );
        // The cell is rows 64 to 448 of the sheet; the figure's box, the
        // middle tile, rows 192 to 320. Point for point the high figure
        // ends above the box's bottom row, 319: the gap the issue reports.
        let (_, bottom) = figure_rows(&sheet);
        assert!(bottom < 312, "{bottom}");
        // The box, in the original's pixels (64 by 192): the middle tile.
        gp_mcp::pose::set_figure_box(&run, "R01", Some([0, 64, 64, 64])).unwrap();
        let boxed = paste_of(&run, "R01").unwrap();
        assert_eq!(boxed.fit_to, Some([8, 24, 16, 16]));
        assert!(boxed.figure);
        for f in [&high, &short] {
            paste(f, &boxed).unwrap();
            assert_eq!(figure_rows(&sheet), (192, 319), "{}", f.display());
            // The rest of the cell is the backdrop: the object's tile, the
            // tile under the figure, and nothing of an earlier paste.
            let s = Rgba::load(&sheet).unwrap();
            for (x, y) in [(128, 100), (128, 191), (128, 320), (128, 440), (70, 250)] {
                assert_eq!(s.get(x, y), [255, 0, 255, 255], "{x},{y}");
            }
        }
        // Cleared, the kept paste again.
        gp_mcp::pose::set_figure_box(&run, "R01", None).unwrap();
        assert_eq!(
            serde_json::to_value(paste_of(&run, "R01").unwrap()).unwrap(),
            serde_json::to_value(&kept).unwrap()
        );
    }

    /// GitHub issue 221: the outline as a guide is the figure's shape in
    /// grey with the pixels of its darkest pen in black, the backdrop
    /// white; a figure with no dark pen is the grey shape alone; and with
    /// `lines` off the outline is the flat black shape, as it was.
    #[test]
    fn an_outline_with_lines_is_the_grey_shape_with_the_figures_dark_pen_in_black() {
        const M: [u8; 4] = [255, 0, 255, 255];
        const K: [u8; 4] = [0, 0, 0, 255];
        const S: [u8; 4] = [240, 160, 96, 255];
        let mut piece = Rgba::new(4, 2);
        piece.pixels = vec![M, K, S, K, M, K, K, M];
        let how = |lines| Sending {
            piece_k: 1,
            figure_box: None,
            rotate: 0,
            gray: false,
            model: "",
            ratio: Some("auto_1k"),
            enlarge: false,
            lines,
            ground: None,
        };
        let flat = sent_pictures(&piece, &how(false));
        assert_eq!(flat.outline.png(), outline_of(&piece, false).png());
        let guide = sent_pictures(&piece, &how(true));
        let w = [255, 255, 255, 255];
        let g = [GUIDE_GREY, GUIDE_GREY, GUIDE_GREY, 255];
        assert_eq!(guide.outline.pixels, vec![w, K, g, K, w, K, K, w]);
        assert_eq!(guide.piece, flat.piece, "the original is sent as it was");
        // GitHub issue 223: on another ground the piece's magenta is that
        // colour and nothing else of the piece or the outline differs.
        let green = sent_pictures(
            &piece,
            &Sending {
                ground: Some([0, 255, 0]),
                ..how(true)
            },
        );
        let gr = [0, 255, 0, 255];
        assert_eq!(green.piece.pixels, vec![gr, K, S, K, gr, K, K, gr]);
        assert_eq!(green.outline, guide.outline);
        // No dark pen: the lightest thing a line can be is under 150.
        let mut pale = Rgba::new(2, 1);
        pale.pixels = vec![S, [200, 40, 40, 255]];
        assert_eq!(sent_pictures(&pale, &how(true)).outline.pixels, vec![g, g]);
    }

    /// GitHub issue 109: `@outline` for a pose with a figure box is cut
    /// from the box alone, turned and padded as the piece is, and the
    /// outline score is measured inside the box.
    #[test]
    fn a_pose_with_a_figure_box_has_its_outline_cut_and_scored_inside_the_box() {
        let d = tempfile::tempdir().unwrap();
        // The piece at 4 pixels a game pixel, 64 by 192: an object in the
        // top tile, the figure in the middle one.
        let mut piece = Rgba::new(64, 192);
        piece.pixels.fill([255, 0, 255, 255]);
        for y in 8..40 {
            for x in 16..48 {
                piece.set(x, y, [200, 180, 40, 255]);
            }
        }
        for y in 64..128 {
            for x in 8..56 {
                piece.set(x, y, [90, 50, 30, 255]);
            }
        }
        let fig = [0, 64, 64, 64];
        let (black, white) = ([0, 0, 0, 255], [255, 255, 255, 255]);
        let whole = outline_in(&piece, false, None);
        assert_eq!(whole.png(), outline_of(&piece, false).png());
        assert_eq!(
            whole.get(20, 20),
            black,
            "the object is in the whole outline"
        );
        let cut = outline_in(&piece, false, Some(fig));
        assert_eq!(cut.get(20, 20), white, "the object is outside the box");
        assert_eq!(cut.get(20, 80), black);
        assert_eq!(cut.get(2, 80), white);
        assert_eq!(
            cut.pixels.iter().filter(|p| **p == black).count(),
            48 * 64,
            "the figure and nothing else"
        );
        // The box follows the piece through a turn.
        for deg in [90, 180, 270] {
            let turned = turn(&piece, deg);
            let b = turn_box(fig, (64, 192), deg);
            assert_eq!(
                outline_in(&turned, false, Some(b)).png(),
                turn(&cut, deg).png(),
                "turned {deg}"
            );
        }
        // The box as shares of the piece as sent: its own shape, and
        // padded to a square, centred.
        let third = 1.0 / 3.0;
        let near = |a: [f64; 4], b: [f64; 4]| a.iter().zip(&b).all(|(x, y)| (x - y).abs() < 1e-9);
        let own = figure_region([64, 192], fig, (64, 192));
        assert!(near(own, [0.0, third, 1.0, 2.0 * third]), "{own:?}");
        let padded = figure_region([64, 192], fig, (192, 192));
        assert!(
            near(padded, [third, third, 2.0 * third, 2.0 * third]),
            "{padded:?}"
        );
        // A result with the figure where the original's is and no object,
        // as the prompt asks: over the whole piece the missing object
        // counts against it; inside the box it matches.
        let mut frame = Rgba::new(64, 192);
        frame.pixels.fill([255, 0, 255, 255]);
        for y in 64..128 {
            for x in 8..56 {
                frame.set(x, y, [20, 60, 200, 255]);
            }
        }
        let (pf, ff) = (d.path().join("piece.png"), d.path().join("frame.png"));
        fs::write(&pf, piece.png()).unwrap();
        fs::write(&ff, frame.png()).unwrap();
        let (all, ok) = outline_match(&pf, &ff, 0.85, None).unwrap();
        assert!(all < 0.8 && !ok, "{all}");
        let (inside, ok) = outline_match(&pf, &ff, 0.85, Some(own)).unwrap();
        assert!(inside > 0.99 && ok, "{inside}");
    }

    /// A piece sent on green (`NAME.ground.png`) has an opaque green
    /// ground: the score is the figure's against the candidate's, the
    /// candidate cut on the green it was painted in, as on magenta.
    #[test]
    fn a_candidate_on_green_is_scored_against_the_figure_not_the_ground() {
        let d = tempfile::tempdir().unwrap();
        let on = |ground: [u8; 4], fig: [u8; 4], at: (u32, u32)| {
            let mut img = Rgba::new(64, 128);
            img.pixels.fill(ground);
            for y in at.1..at.1 + 80 {
                for x in at.0..at.0 + 32 {
                    img.set(x, y, fig);
                }
            }
            img
        };
        let (pf, ff, gf) = (
            d.path().join("piece.ground.png"),
            d.path().join("frame.png"),
            d.path().join("piece.png"),
        );
        let brown = [109, 36, 0, 255];
        fs::write(&pf, on([0, 255, 0, 255], brown, (16, 40)).png()).unwrap();
        fs::write(&gf, on([255, 0, 255, 255], brown, (16, 40)).png()).unwrap();
        // The model's own shade of green, the figure where the original's
        // is: the whole match.
        fs::write(
            &ff,
            on([63, 220, 33, 255], [140, 70, 30, 255], (16, 40)).png(),
        )
        .unwrap();
        let (share, ok) = outline_match(&pf, &ff, 0.85, None).unwrap();
        assert!(share > 0.99 && ok, "{share}");
        assert_eq!(outline_match(&gf, &ff, 0.85, None).unwrap().0, share);
        // Half the figure is half the match, not the ground's share.
        let mut half = on([63, 220, 33, 255], [140, 70, 30, 255], (16, 40));
        for y in 80..120 {
            for x in 16..48 {
                half.set(x, y, [63, 220, 33, 255]);
            }
        }
        fs::write(&ff, half.png()).unwrap();
        let (share, ok) = outline_match(&pf, &ff, 0.85, None).unwrap();
        assert!((0.45..0.55).contains(&share) && !ok, "{share}");
        assert_eq!(piece_ground(&Rgba::load(&pf).unwrap()), [0, 255, 0]);
        assert_eq!(piece_ground(&Rgba::load(&gf).unwrap()), [255, 0, 255]);
    }

    #[test]
    fn only_adds_what_its_calls_need() {
        let t = manifest_dir();
        let m = Manifest::read(t.path(), "high").unwrap();
        let ids = |o: &[&str]| -> Vec<String> {
            select(&m, &o.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
                .unwrap()
                .into_iter()
                .map(|c| c.id)
                .collect()
        };
        assert_eq!(ids(&["style-board"]), ["ref:style-board"]);
        assert_eq!(
            ids(&["entity.player"]),
            ["ref:style-board", "ref:turn-hero", "sheet:sheet-01"]
        );
        assert_eq!(
            ids(&["A01"]),
            ["ref:style-board", "ref:turn-hero", "cell:A01"]
        );
        assert!(select(&m, &["nothing".into()]).is_err());
    }

    /// Row stale-theme-prose: the help of --enhance, --enhance-model and
    /// --rotate says what the options do now: the model an enhance call is
    /// made on is --enhance-model's default, with its credits, and --rotate
    /// turns nothing unless asked.
    #[test]
    fn the_enhance_help_names_the_default_model_and_no_turn() {
        let cmd = <GenerateArgs as clap::Args>::augment_args(clap::Command::new("generate"));
        let arg = |id: &str| {
            cmd.get_arguments()
                .find(|a| a.get_id() == id)
                .unwrap_or_else(|| panic!("no --{id}"))
        };
        let help = |id: &str| {
            arg(id)
                .get_long_help()
                .or(arg(id).get_help())
                .map(|h| h.to_string())
                .unwrap_or_default()
        };
        let default = |id: &str| -> Vec<String> {
            arg(id)
                .get_default_values()
                .iter()
                .map(|v| v.to_string_lossy().into_owned())
                .collect()
        };
        let model = default("enhance_model");
        assert_eq!(model.len(), 1);
        let model = &model[0];
        let credits = rw::credits(model, "auto_1k", None, 1).unwrap();
        let enhance = help("enhance");
        assert!(
            enhance.contains(&format!("{model} by default, {credits} credits")),
            "--enhance's help doesn't name the model its calls go to: {enhance}"
        );
        assert!(
            !enhance.contains("gen4_image_turbo"),
            "--enhance's help names a model it isn't made on: {enhance}"
        );
        let models = help("enhance_model");
        assert!(
            models.contains(&format!("{model} (the default, {credits} credits")),
            "--enhance-model's help doesn't give its default: {models}"
        );
        for m in arg("enhance_model").get_possible_values() {
            assert!(
                models.contains(m.get_name()),
                "--enhance-model's help leaves out {}",
                m.get_name()
            );
        }
        assert_eq!(default("rotate"), ["0"]);
        let rotate = help("rotate");
        assert!(
            rotate.contains("0 by default") && !rotate.contains("90 by default"),
            "--rotate's help gives another default: {rotate}"
        );
    }

    #[test]
    fn enhance_again_takes_the_cells_fit_listed() {
        // Row enhance-reruns-from-fit: the make-again list fit --large
        // wrote gives --enhance --again its cells, each once; with no list,
        // or an empty one, there is nothing to make again.
        let t = tempfile::tempdir().unwrap();
        let err = again_cells(t.path()).unwrap_err().to_string();
        assert!(err.contains("--only"), "{err}");
        let list = json!({
            "format": crate::theme_fit_large::MAKE_AGAIN_FORMAT,
            "least": 0.8,
            "pictures": [
                {"picture": "sprite-rooftop-22", "sheet": "sheet-01", "cell": "A01", "outline": 0.68},
                {"picture": "sprite-rooftop-23", "sheet": "sheet-01", "cell": "A01", "outline": 0.7},
                {"picture": "sprite-rooftop-24", "sheet": "sheet-01", "cell": "A03", "outline": 0.34},
            ],
        });
        fs::write(
            t.path().join(crate::theme_fit_large::MAKE_AGAIN),
            list.to_string(),
        )
        .unwrap();
        assert_eq!(again_cells(t.path()).unwrap(), ["A01", "A03"]);
    }

    /// GitHub issue 106: a batch that names a look anchor and two poses
    /// that follow it plans two calls, with a line saying why the anchor
    /// was left out; the anchor alone is made only with --anchor, and
    /// never for a worker.
    #[test]
    fn a_batch_leaves_the_look_anchor_out_and_makes_its_followers() {
        use gp_mcp::pose;
        let d = tempfile::tempdir().unwrap();
        let run = d.path().join("rooftop");
        // The baker's look pose is R01, in the theme's prompt layers.
        let baker = gp_mcp::layers::Words {
            name: "baker".into(),
            description: "He is a baker.".into(),
            look: "R01".into(),
            ..gp_mcp::layers::Words::default()
        };
        let layers = gp_mcp::layers::Layers {
            characters: [("baker".to_owned(), baker)].into(),
            ..gp_mcp::layers::Layers::default()
        };
        gp_mcp::layers::write(&run, &layers).unwrap();
        for cell in ["R01", "R02", "R03"] {
            pose::write(
                &run,
                &pose::Record {
                    cell: cell.into(),
                    layers: Some(gp_mcp::layers::PoseLayers {
                        character: "baker".into(),
                        ..gp_mcp::layers::PoseLayers::default()
                    }),
                    ..pose::Record::default()
                },
            )
            .unwrap();
        }
        let call = |cell: &str| Call {
            id: format!("enhance:{cell}"),
            kind: "cell".into(),
            model: "seedream5.5".into(),
            ratio: "1:1".into(),
            quality: None,
            background: None,
            prompt: "Redraw @orig.".into(),
            seed: None,
            refs: Vec::new(),
            out: run.join(format!("{cell}.png")),
            paste: None,
            credits: 2,
            slots: Vec::new(),
            cells: vec![cell.to_owned()],
        };
        let batch = || vec![call("R01"), call("R02"), call("R03")];
        let ids = |c: &[Call]| c.iter().map(|c| c.id.clone()).collect::<Vec<_>>();

        // The batch, the person's or a worker's, with --anchor or without.
        for (anchor, worker) in [(false, false), (true, false), (false, true)] {
            let (calls, said) = hold_anchors(batch(), &run, anchor, worker).unwrap();
            assert_eq!(ids(&calls), ["enhance:R02", "enhance:R03"]);
            assert_eq!(said.len(), 1, "{said:?}");
            assert!(
                said[0].starts_with(
                    "R01: left out, a look anchor: 2 poses take their look from it (R02, R03)"
                ),
                "{}",
                said[0]
            );
        }
        // The anchor alone: refused without --anchor, made with it, and
        // refused a worker either way, each with the reason.
        let alone = || vec![call("R01")];
        let e = hold_anchors(alone(), &run, false, false)
            .unwrap_err()
            .to_string();
        assert!(e.contains("look anchor") && e.contains("--anchor"), "{e}");
        let (calls, said) = hold_anchors(alone(), &run, true, false).unwrap();
        assert_eq!(ids(&calls), ["enhance:R01"]);
        assert!(said.is_empty());
        for anchor in [false, true] {
            let e = hold_anchors(alone(), &run, anchor, true)
                .unwrap_err()
                .to_string();
            assert!(e.contains("A worker's call never makes it again"), "{e}");
        }
        // A pose that is no anchor is made as ever, alone or in a batch.
        let (calls, said) = hold_anchors(vec![call("R02")], &run, false, true).unwrap();
        assert_eq!(
            (ids(&calls), said.len()),
            (vec!["enhance:R02".to_owned()], 0)
        );
        let (calls, _) = hold_anchors(vec![call("R02"), call("R03")], &run, false, false).unwrap();
        assert_eq!(calls.len(), 2);
    }

    /// GitHub issue 280: the run lock counts its holders in this process.
    /// The first of two to end leaves the lock held, so another process is
    /// still refused; the last frees it. An unlock with no holder here
    /// never frees another process's lock.
    #[test]
    fn the_run_lock_counts_its_holders_in_one_process() {
        let d = tempfile::tempdir().unwrap();
        let run = d.path();
        let file = run.join("run.lock");
        let me = std::process::id().to_string();
        lock(run).unwrap();
        // A second holder in this process, by another path to the folder.
        lock(&run.join(".")).unwrap();
        unlock(run);
        assert_eq!(fs::read_to_string(&file).unwrap(), me, "one holder left");
        unlock(run);
        assert_eq!(fs::read_to_string(&file).unwrap(), "free");
        // Another process's lock: refused, and an unlock here leaves it.
        let mut other = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        fs::write(&file, other.id().to_string()).unwrap();
        let e = lock(run).unwrap_err().to_string();
        assert!(e.contains("another gp theme generate"), "{e}");
        unlock(run);
        assert_eq!(fs::read_to_string(&file).unwrap(), other.id().to_string());
        other.kill().unwrap();
        other.wait().unwrap();
    }

    /// GitHub issue 287: a model that takes a seed gets one, a kept seed
    /// stays, and a model that takes none gets none picked.
    #[test]
    fn a_seed_is_picked_for_a_model_that_takes_one() {
        let a = seed_for("gen4_image", None).unwrap();
        assert!(a <= u64::from(u32::MAX));
        assert_ne!(Some(a), seed_for("gen4_image", None), "each call its own");
        assert_eq!(seed_for("gen4_image", Some(7)), Some(7));
        assert_eq!(seed_for("seedream5.5", None), None);
    }

    #[test]
    fn a_paid_run_never_waits_for_a_yes_an_agent_would_have_to_type() {
        fn none(_: &str) -> Option<std::ffi::OsString> {
            None
        }
        let person = |terminal, var: fn(&str) -> Option<std::ffi::OsString>| Person {
            terminal,
            var,
            answer: || Ok("no\n".to_owned()),
        };
        let asked = spend_gate(false, person(true, none)).unwrap();
        assert!(
            matches!(asked, Spend::Ask(_)),
            "a person at a terminal is asked"
        );
        // The gate's Ok is not the yes: the person's no refuses.
        let e = asked.confirm("plan", "Spend?").unwrap_err().to_string();
        assert!(e.contains("not confirmed"), "{e}");
        assert!(matches!(
            spend_gate(true, person(false, none)).unwrap(),
            Spend::Given
        ));
        let e = spend_gate(false, person(false, none))
            .err()
            .unwrap()
            .to_string();
        assert_eq!(e, NEEDS_YES);
        // An agent's shell can have a terminal; nobody would answer it.
        fn gp_caller(v: &str) -> Option<std::ffi::OsString> {
            (v == "GP_CALLER").then(|| "1".into())
        }
        fn ai_agent(v: &str) -> Option<std::ffi::OsString> {
            (v == "AI_AGENT").then(|| "1".into())
        }
        fn claudecode(v: &str) -> Option<std::ffi::OsString> {
            (v == "CLAUDECODE").then(|| "1".into())
        }
        for (k, agent) in [
            (
                "GP_CALLER",
                gp_caller as fn(&str) -> Option<std::ffi::OsString>,
            ),
            ("AI_AGENT", ai_agent),
            ("CLAUDECODE", claudecode),
        ] {
            assert_eq!(agent_caller(&agent), Some(k));
            let e = spend_gate(false, person(true, agent))
                .err()
                .unwrap()
                .to_string();
            assert!(
                e.contains("--yes") && e.contains("the person paying must agree to the cost"),
                "{e}"
            );
            assert!(
                matches!(spend_gate(true, person(true, agent)).unwrap(), Spend::Given),
                "--yes still runs"
            );
        }
        let off = |v: &str| (v == "AI_AGENT").then(|| std::ffi::OsString::from("0"));
        assert_eq!(agent_caller(&off), None);
    }

    #[test]
    fn validation_refuses_before_paying() {
        let t = manifest_dir();
        let home = tempfile::tempdir().unwrap();
        let paths = Paths {
            home: home.path().to_owned(),
            store: home.path().join("store"),
            roms: home.path().join("roms"),
        };
        let m = Manifest::read(t.path(), "high").unwrap();
        assert!(validate(&m.calls, &paths, &[t.path()], false).is_empty());
        let mut bad = m.calls.clone();
        bad[0].ratio = "7:3".into();
        bad[1].prompt = "x".repeat(1001);
        bad[2]
            .refs
            .push(("no".into(), Source::Call("ref:none".into())));
        bad[2].refs.push((
            "turn_the_one_to_rescue".into(),
            Source::Call("ref:style-board".into()),
        ));
        let kits = home.path().join("work/theme-kits/game");
        fs::create_dir_all(&kits).unwrap();
        fs::write(kits.join("guide.png"), Rgba::new(8, 8).png()).unwrap();
        bad[3]
            .refs
            .push(("guide".into(), Source::File(kits.join("guide.png"))));
        let errs = validate(&bad, &paths, &[t.path(), kits.as_path()], false).join("\n");
        assert!(errs.contains("no ratio 7:3"), "{errs}");
        assert!(errs.contains("1001 characters"), "{errs}");
        assert!(errs.contains("tag `no`"), "{errs}");
        assert!(errs.contains("refers to ref:none"), "{errs}");
        assert!(errs.contains("tag `turn_the_one_to_rescue`"), "{errs}");
        assert!(errs.contains("a theme kit's local part"), "{errs}");
    }

    /// theme-generate-checks-the-deny-list: a prompt holding a word of the
    /// words file's deny list is refused before any paid call, in a dry
    /// run's problems and in a paid run's refusal, the retry cells' prompts
    /// too; with no words file the same sheets plan clean.
    #[test]
    fn a_prompt_with_a_denied_word_is_refused_before_any_paid_call() {
        let game = tempfile::tempdir().unwrap();
        fs::write(
            game.path().join("template.toml"),
            "[template]\nid = \"rooftop\"\n",
        )
        .unwrap();
        let sheets = tempfile::tempdir().unwrap();
        write_sheets(
            sheets.path(),
            "A Zorp turnaround in @style_board.",
            "A stage in @style_board on @guide.",
        );
        let f = sheets.path().join("sheets.json");
        let mut v: Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
        v["sheets"][0]["cells"][0]["pose"] = json!("two blorbs waving");
        fs::write(&f, v.to_string()).unwrap();
        let home = tempfile::tempdir().unwrap();
        let paths = Paths {
            home: home.path().to_owned(),
            store: home.path().join("store"),
            roms: home.path().join("roms"),
        };
        let run_dir = home.path().join("run");
        // Every option at its default (clap's), then this test's own.
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            a: GenerateArgs,
        }
        let mut a = <Cli as clap::Parser>::parse_from([
            "gp",
            game.path().to_str().unwrap(),
            "--style",
            "paper",
        ])
        .a;
        a.game = game.path().to_owned();
        a.style = "paper".into();
        a.only = Vec::new();
        a.budget = None;
        a.dry_run = true;
        a.yes = true;
        a.sheets = Some(sheets.path().to_owned());
        a.logo = None;
        a.run = Some(run_dir.clone());
        a.concurrency = 2;
        a.retries = 2;
        a.quality = "high".into();
        a.again = false;
        a.no_fit = false;
        a.rom = None;
        a.rom_guides = false;
        // Nothing listens here: a call made would fail, not pass.
        a.api = "http://127.0.0.1:9".into();
        a.poll_ms = 1;
        let o = run(&a, &paths).unwrap();
        assert_eq!(o.exit, 0, "no words file, nothing denied: {}", o.text);

        let kit = game.path().join("themes/kit");
        fs::create_dir_all(&kit).unwrap();
        fs::write(
            kit.join(crate::theme_words::WORDS_FILE),
            "format = \"0.1.0\"\ndeny = [\"zorp\", \"blorb\"]\n",
        )
        .unwrap();
        let o = run(&a, &paths).unwrap();
        assert_eq!(o.exit, 1, "{}", o.text);
        let problems = o.json["problems"].to_string();
        assert!(
            problems.contains("ref:turn-hero: its prompt holds zorp"),
            "{problems}"
        );
        assert!(
            problems.contains("cell:A01#r1: its prompt holds blorb"),
            "{problems}"
        );
        assert!(!problems.contains("sheet:sheet-01"), "{problems}");

        a.dry_run = false;
        let Err(e) = run(&a, &paths) else {
            panic!("a paid run with a denied word went on");
        };
        let e = format!("{e:#}");
        assert!(e.contains("nothing was sent") && e.contains("zorp"), "{e}");
        let ledger = fs::read_to_string(run_dir.join("ledger.jsonl")).unwrap_or_default();
        assert!(ledger.trim().is_empty(), "no call in the ledger: {ledger}");
    }

    /// theme-steps-in-order: a call that would draw a cell the sheets wrote
    /// with no pose words is refused, the sheet's and the cell's own alike:
    /// the dry run exits 1 naming the cell and the command that gives its
    /// words, a paid run sends nothing, and a call that draws no such cell
    /// (the style board) still plans clean.
    #[test]
    fn a_cell_without_words_is_refused() {
        let game = tempfile::tempdir().unwrap();
        fs::write(
            game.path().join("template.toml"),
            "[template]\nid = \"rooftop\"\n",
        )
        .unwrap();
        let sheets = tempfile::tempdir().unwrap();
        write_sheets(
            sheets.path(),
            "A hero turnaround in @style_board.",
            "A stage in @style_board on @guide.",
        );
        let home = tempfile::tempdir().unwrap();
        let paths = Paths {
            home: home.path().to_owned(),
            store: home.path().join("store"),
            roms: home.path().join("roms"),
        };
        let run_dir = home.path().join("run");
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            a: GenerateArgs,
        }
        let mut a = <Cli as clap::Parser>::parse_from([
            "gp",
            game.path().to_str().unwrap(),
            "--style",
            "paper",
        ])
        .a;
        a.dry_run = true;
        a.yes = true;
        a.sheets = Some(sheets.path().to_owned());
        a.run = Some(run_dir.clone());
        // Nothing listens here: a call made would fail, not pass.
        a.api = "http://127.0.0.1:9".into();
        a.poll_ms = 1;
        let o = run(&a, &paths).unwrap();
        assert_eq!(o.exit, 0, "every cell has its words: {}", o.text);

        // The sheets as `gp theme sheet` writes them for a frame the kit
        // has no words for.
        let f = sheets.path().join("sheets.json");
        let mut v: Value = serde_json::from_str(&fs::read_to_string(&f).unwrap()).unwrap();
        v["sheets"][0]["cells"][0]["pose"] = json!("frame base");
        v["sheets"][0]["cells"][0]["unworded"] = json!(true);
        fs::write(&f, v.to_string()).unwrap();
        let o = run(&a, &paths).unwrap();
        assert_eq!(o.exit, 1, "{}", o.text);
        let problems = o.json["problems"].to_string();
        assert!(
            problems.contains(
                "sheet:sheet-01: it would draw a cell with no pose words: A01 (frame base)"
            ),
            "{problems}"
        );
        assert!(
            problems.contains("gp theme sheet") && problems.contains("words.toml"),
            "the refusal names what makes the words and the sheets: {problems}"
        );
        assert!(!problems.contains("ref:"), "{problems}");
        assert!(o.text.contains("A01 (frame base)"), "{}", o.text);

        a.only = vec!["A01".into()];
        let o = run(&a, &paths).unwrap();
        assert_eq!(o.exit, 1, "{}", o.text);
        let problems = o.json["problems"].to_string();
        assert!(problems.contains("cell:A01: it would draw"), "{problems}");

        a.only = vec!["style-board".into()];
        let o = run(&a, &paths).unwrap();
        assert_eq!(o.exit, 0, "the style board draws no cell: {}", o.text);

        a.only = Vec::new();
        a.dry_run = false;
        let Err(e) = run(&a, &paths) else {
            panic!("a paid run with a cell without words went on");
        };
        let e = format!("{e:#}");
        assert!(
            e.contains("nothing was sent") && e.contains("A01 (frame base)"),
            "{e}"
        );
        let ledger = fs::read_to_string(run_dir.join("ledger.jsonl")).unwrap_or_default();
        assert!(ledger.trim().is_empty(), "no call in the ledger: {ledger}");
    }

    /// generate-free-picture: --picture makes one call of the theme's own,
    /// its words, size and model as given and only the references named,
    /// with no style board, sheet or sheets.json, so an effect bigger than
    /// the board's sprite can be made through gp.
    #[test]
    fn a_free_picture_is_one_call_with_its_refs_and_size() {
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            a: GenerateArgs,
        }
        let game = tempfile::tempdir().unwrap();
        fs::write(
            game.path().join("template.toml"),
            "[template]\nid = \"rooftop\"\n",
        )
        .unwrap();
        let mine = tempfile::tempdir().unwrap();
        let words = mine.path().join("splash.txt");
        fs::write(&words, "A splash of water in four frames, left to right.\n").unwrap();
        for f in ["can.png", "keeper.png"] {
            fs::write(mine.path().join(f), Rgba::new(64, 64).png()).unwrap();
        }
        let home = tempfile::tempdir().unwrap();
        let paths = Paths {
            home: home.path().to_owned(),
            store: home.path().join("store"),
            roms: home.path().join("roms"),
        };
        let run_dir = home.path().join("run");
        let arg = |p: &Path| p.to_str().unwrap().to_owned();
        let parse = |extra: &[String]| {
            let mut v: Vec<String> = [
                "gp",
                game.path().to_str().unwrap(),
                "--style",
                "paper",
                "--run",
                run_dir.to_str().unwrap(),
                "--dry-run",
                "--api",
                "http://127.0.0.1:9",
            ]
            .map(str::to_owned)
            .to_vec();
            v.extend(extra.iter().cloned());
            <Cli as clap::Parser>::try_parse_from(v).map(|c| c.a)
        };
        let a = parse(&[
            "--picture".into(),
            "splash".into(),
            "--prompt".into(),
            arg(&words),
            "--ratio".into(),
            "128:32".into(),
            "--ref".into(),
            format!("can={}", arg(&mine.path().join("can.png"))),
            "--character".into(),
            format!("keeper={}", arg(&mine.path().join("keeper.png"))),
        ])
        .unwrap();
        let o = run(&a, &paths).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        let calls = o.json["calls"].as_array().unwrap();
        assert_eq!(calls.len(), 1, "one call, no style board: {}", o.json);
        let c = &calls[0];
        assert_eq!(c["id"], "free:splash");
        assert_eq!(c["model"], "gen4_image");
        assert_eq!(c["ratio"], rw::nearest_ratio("gen4_image", 128, 32));
        let tags: Vec<&str> = c["references"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|r| r["tag"].as_str())
            .collect();
        assert_eq!(tags, ["can", "keeper"]);
        assert!(c["prompt_chars"].as_u64().unwrap() < 1000, "{c}");
        assert_eq!(
            c["out"].as_str().unwrap(),
            run_dir.join("free/splash.png").to_str().unwrap()
        );
        assert!(
            !run_dir.join("sheets").exists(),
            "no sheets written for a free picture"
        );

        // Another model, at one of its own ratios.
        let a = parse(&[
            "--picture".into(),
            "splash".into(),
            "--prompt".into(),
            arg(&words),
            "--ratio".into(),
            "1920:1088".into(),
            "--model".into(),
            "gpt_image_2".into(),
            "--quality".into(),
            "low".into(),
        ])
        .unwrap();
        let o = run(&a, &paths).unwrap();
        let c = &o.json["calls"][0];
        assert_eq!(
            (
                c["model"].as_str(),
                c["ratio"].as_str(),
                c["quality"].as_str()
            ),
            (Some("gpt_image_2"), Some("1920:1088"), Some("low"))
        );
        assert_eq!(c["references"], json!([]));

        // No card is sent, so none is asked for: with no --style and no
        // --run the picture goes under the game's `pictures` run folder.
        // Anything but a picture still needs its card.
        let bare = |extra: &[&str]| {
            let mut v = vec!["gp", game.path().to_str().unwrap(), "--dry-run"];
            v.extend(extra);
            <Cli as clap::Parser>::try_parse_from(v).map(|c| c.a)
        };
        let a = bare(&["--picture", "splash", "--prompt", words.to_str().unwrap()]).unwrap();
        assert_eq!(a.style, "");
        let o = run(&a, &paths).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(
            o.json["calls"][0]["out"].as_str().unwrap(),
            home.path()
                .join("work/theme-runs/rooftop/pictures/free/splash.png")
                .to_str()
                .unwrap()
        );
        let e = bare(&[]).unwrap_err().to_string();
        assert!(e.contains("--style"), "{e}");

        // A free picture needs its words, and isn't a kit's cell.
        assert!(parse(&["--picture".into(), "splash".into()]).is_err());
        assert!(
            parse(&[
                "--picture".into(),
                "splash".into(),
                "--prompt".into(),
                arg(&words),
                "--only".into(),
                "A01".into(),
            ])
            .is_err()
        );

        // A picture named with --only CELL goes with the cell's call alone,
        // not with the style board and turnaround it pulls in.
        let sheets = tempfile::tempdir().unwrap();
        write_sheets(
            sheets.path(),
            "A hero turnaround in @style_board.",
            "A stage in @style_board on @guide.",
        );
        let a = parse(&[
            "--sheets".into(),
            arg(sheets.path()),
            "--only".into(),
            "A01".into(),
            "--ref".into(),
            format!("can={}", arg(&mine.path().join("can.png"))),
        ])
        .unwrap();
        let o = run(&a, &paths).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        let by: Vec<(String, Vec<String>, u64)> = o.json["calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                (
                    c["id"].as_str().unwrap().to_owned(),
                    c["references"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter_map(|r| r["tag"].as_str().map(str::to_owned))
                        .collect(),
                    c["prompt_chars"].as_u64().unwrap(),
                )
            })
            .collect();
        let ids: Vec<&str> = by.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(ids, ["ref:style-board", "ref:turn-hero", "cell:A01"]);
        assert_eq!(
            by[0].2,
            "A style board of folded paper.".len() as u64,
            "the style board's prompt is as sheets.json gives it"
        );
        assert!(!by[0].1.contains(&"can".to_owned()), "{by:?}");
        assert!(!by[1].1.contains(&"can".to_owned()), "{by:?}");
        assert!(by[2].1.contains(&"can".to_owned()), "{by:?}");
    }

    #[test]
    fn a_call_cut_off_mid_task_is_picked_up_and_not_paid_again() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("ledger.jsonl");
        let out = t.path().join("out.png");
        let mut l = Ledger::open(&f).unwrap();
        let e = |event: &str, attempt: u32| Entry {
            event: event.into(),
            call: "enhance:P1".into(),
            key: "enhance:P1@k".into(),
            attempt,
            credits_est: 2,
            ..Default::default()
        };
        // Submitted with its task known, then nothing: the server that
        // made the call restarted under it.
        l.write(e("submitting", 0)).unwrap();
        l.write(Entry {
            task: Some("t0".into()),
            ..e("submitted", 0)
        })
        .unwrap();
        let l = Ledger::open(&f).unwrap();
        let (st, _) = state_of(&l, "enhance:P1@k", &out);
        assert_eq!(st, State::Live("t0".into(), 0));
        assert!(!made_again(true, &st), "--again picks its task up");
        assert_eq!(l.spent(), 2, "paid once");
        // A finished call is made again when asked, and a failed one.
        assert!(made_again(true, &State::Done));
        assert!(made_again(true, &State::Failed(1)));
        assert!(made_again(true, &State::New));
        assert!(!made_again(false, &State::Done));
    }

    /// GitHub issue 129: a run folder made from a theme's source has the
    /// ledger and no `sheets/cells/CELL.enhanced.png`. A call the ledger
    /// says was downloaded read there as a live task, so --again made no
    /// new call and picked the old task up. It is made again, as in a
    /// folder that has the file. A task cut off before its download is
    /// still picked up, and without --again nothing changes.
    #[test]
    fn again_makes_a_downloaded_call_again_when_its_file_is_gone() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("ledger.jsonl");
        let out = t.path().join("cells").join("P1.enhanced.png");
        let mut l = Ledger::open(&f).unwrap();
        let e = |event: &str, key: &str, attempt: u32| Entry {
            event: event.into(),
            call: "enhance:P1".into(),
            key: key.into(),
            attempt,
            credits_est: 2,
            ..Default::default()
        };
        for (key, downloaded) in [("enhance:P1@whole", true), ("enhance:P1@cut", false)] {
            l.write(e("submitting", key, 0)).unwrap();
            l.write(Entry {
                task: Some("t0".into()),
                ..e("submitted", key, 0)
            })
            .unwrap();
            l.write(Entry {
                task: Some("t0".into()),
                status: Some("SUCCEEDED".into()),
                credits: Some(2),
                ..e("ended", key, 0)
            })
            .unwrap();
            if downloaded {
                l.write(Entry {
                    result: Some(out.display().to_string()),
                    ..e("downloaded", key, 0)
                })
                .unwrap();
            }
        }
        let l = Ledger::open(&f).unwrap();
        // The file is gone: both read as a live task.
        let (whole, _) = state_of(&l, "enhance:P1@whole", &out);
        let (cut, _) = state_of(&l, "enhance:P1@cut", &out);
        assert_eq!(whole, State::Live("t0".into(), 0));
        assert_eq!(cut, State::Live("t0".into(), 0));
        assert!(fetched_before(&l, "enhance:P1@whole", &whole));
        assert!(!fetched_before(&l, "enhance:P1@cut", &cut));
        assert!(!made_again(true, &cut), "a cut-off task is picked up");
        // With the file there the call is done, and --again's as before.
        fs::create_dir_all(out.parent().unwrap()).unwrap();
        fs::write(&out, Rgba::new(8, 8).png()).unwrap();
        let (st, _) = state_of(&l, "enhance:P1@whole", &out);
        assert_eq!(st, State::Done);
        assert!(!fetched_before(&l, "enhance:P1@whole", &st));
        assert!(made_again(true, &st));
    }

    /// The sheets folder of a run folder made from a theme's source:
    /// sheets.json, and none of the prompt files, grids and guides `gp
    /// theme sheet` wrote beside it.
    fn sheets_of_a_source() -> tempfile::TempDir {
        let t = manifest_dir();
        for f in [
            "refs/style-board.gen4_image.txt",
            "refs/turn-hero.gen4_image.txt",
            "sheet-01.gpt_image_2.txt",
            "sheet-01.gen4_image.txt",
            "pictures/picture-stage.gen4_image.txt",
            "pictures/picture-stage.guide.png",
            "sheet-01.png",
        ] {
            fs::remove_file(t.path().join(f)).unwrap();
        }
        t
    }

    /// GitHub issue 129: sheets.json names the prompt file of every call of
    /// the sheet pipeline, and a run folder made from a theme's source has
    /// none of them. Reading it failed on the first, so an enhance call of
    /// one cell, which sends none of them, was never planned. The sheets
    /// read, a cell's call is what it is with every file there, and a run
    /// that would make a call of the sheets fails naming that call's file.
    #[test]
    fn sheets_without_their_prompt_files_read_and_refuse_only_their_own_calls() {
        let full = manifest_dir();
        let whole = Manifest::read(full.path(), "high").unwrap();
        assert!(whole.unread.is_empty());
        let t = sheets_of_a_source();
        let m = Manifest::read(t.path(), "high").unwrap();
        assert_eq!(
            m.unread.keys().map(String::as_str).collect::<Vec<_>>(),
            [
                "picture:picture-stage",
                "ref:style-board",
                "ref:turn-hero",
                "sheet:sheet-01"
            ]
        );
        // The cell's call, which an enhance call is built from: the same
        // but for the folder its files are in.
        let here = |c: &Call| {
            format!("{c:?}").replace(t.path().to_str().unwrap(), full.path().to_str().unwrap())
        };
        let (cell, was) = (
            m.cell_call("A01", 0).unwrap(),
            whole.cell_call("A01", 0).unwrap(),
        );
        assert_eq!(here(&cell), format!("{was:?}"));
        let mut enhance = cell.clone();
        enhance.id = "enhance:A01".into();
        m.need([&cell, &enhance]).unwrap();
        whole.need(&whole.calls).unwrap();
        // A call of the sheets, and a retry round's.
        let board = select(&m, &["style-board".into()]).unwrap();
        let e = format!("{:#}", m.need(&board).unwrap_err());
        let file = t.path().join("refs/style-board.gen4_image.txt");
        assert!(
            e.starts_with(&format!("ref:style-board: reading {}: ", file.display())),
            "{e}"
        );
        let mut again = m.calls[3].clone();
        again.id = "picture:picture-stage#r1".into();
        let e = format!("{:#}", m.need([&again]).unwrap_err());
        assert!(e.contains("picture-stage.gen4_image.txt"), "{e}");

        // The command: a dry run of the style board, of everything, and of
        // a cell's own call, which pulls the references in, all fail on
        // the style board's file. Nothing is planned or sent.
        let game = tempfile::tempdir().unwrap();
        fs::write(
            game.path().join("template.toml"),
            "[template]\nid = \"agame\"\n",
        )
        .unwrap();
        let home = tempfile::tempdir().unwrap();
        let paths = Paths {
            home: home.path().to_owned(),
            store: home.path().join("store"),
            roms: home.path().join("roms"),
        };
        let run_dir = home.path().join("work/theme-runs/agame/alook");
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            a: GenerateArgs,
        }
        let mut a = <Cli as clap::Parser>::parse_from([
            "gp",
            game.path().to_str().unwrap(),
            "--style",
            "alook",
            "--dry-run",
        ])
        .a;
        a.sheets = Some(t.path().to_owned());
        a.run = Some(run_dir.clone());
        // Nothing listens here: a call made would fail, not pass.
        a.api = "http://127.0.0.1:9".into();
        for only in [
            vec!["style-board".to_owned()],
            Vec::new(),
            vec!["A01".into()],
        ] {
            a.only = only;
            let Err(e) = run(&a, &paths) else {
                panic!("planned {:?} with no prompt file", a.only);
            };
            let e = format!("{e:#}");
            assert!(
                e.contains("ref:style-board") && e.contains(file.to_str().unwrap()),
                "{e}"
            );
            assert!(!run_dir.join("plan.json").exists());
        }
        // With the files there the same commands plan as ever.
        a.sheets = Some(full.path().to_owned());
        a.only = vec!["style-board".into()];
        let o = run(&a, &paths).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert_eq!(o.json["calls"][0]["id"], "ref:style-board");
    }

    /// GitHub issue 129: an enhance call's result is pasted into its cell
    /// of the run's filled sheet, which starts from the sheet's grid. A run
    /// folder made from a theme's source has neither, and the paste failed
    /// the call after it was paid: no candidate was kept. The call is done,
    /// its result is the pose's candidate, and the run says no sheet took
    /// it. With the grid there the paste is made as before. The service is
    /// a stand-in on this machine.
    #[test]
    fn an_enhance_call_with_no_sheet_to_paste_into_keeps_its_candidate() {
        for with_grid in [false, true] {
            let game = tempfile::tempdir().unwrap();
            let sheets = sheets_of_a_source();
            let grid = sheets.path().join("sheet-01.png");
            let filled = sheets.path().join("sheet-01.out.png");
            if with_grid {
                fs::write(&grid, Rgba::new(1024, 1024).png()).unwrap();
            }
            let home = tempfile::tempdir().unwrap();
            let run_dir = home.path().join("work/theme-runs/agame/alook");
            fs::create_dir_all(run_dir.join("pieces")).unwrap();
            let (api, said) = fake_runway_that(None);
            #[derive(clap::Parser)]
            struct Cli {
                #[command(flatten)]
                a: GenerateArgs,
            }
            let mut a = <Cli as clap::Parser>::parse_from([
                "gp",
                game.path().to_str().unwrap(),
                "--style",
                "alook",
                "--enhance",
                "--no-fit",
                "--yes",
            ])
            .a;
            a.api.clone_from(&api);
            a.poll_ms = 1;
            a.concurrency = 1;
            let mut piece = Rgba::new(32, 32);
            piece.pixels.fill([255, 0, 255, 255]);
            for y in 4..28 {
                for x in 4..28 {
                    piece.set(x, y, [90, 50, 30, 255]);
                }
            }
            let pf = run_dir.join("pieces").join("A01.png");
            fs::write(&pf, piece.png()).unwrap();
            let manifest = Manifest::read(sheets.path(), "high").unwrap();
            // The cell's call as enhance_calls leaves it: its own id,
            // model, words and piece, and the cell's paste.
            let mut call = manifest.cell_call("A01", 0).unwrap();
            call.id = "enhance:A01".into();
            call.model = "seedream5.5".into();
            call.ratio = "auto_1k".into();
            call.prompt = "Redraw @orig.".into();
            call.refs = vec![("orig".into(), Source::File(pf))];
            call.out = sheets.path().join("cells").join("A01.enhanced.png");
            let paste = call.paste.clone().unwrap();
            assert_eq!(paste.sheet, filled);
            assert_eq!(no_sheet(&paste), !with_grid);
            let key = rw::Key::new("test-key-12345", "the test").unwrap();
            let client = Client::new(&api, key);
            let ledger = Ledger::open(&run_dir.join("ledger.jsonl")).unwrap();
            let o = paid_run(
                &a,
                game.path(),
                &run_dir,
                sheets.path(),
                &manifest,
                vec![call],
                ledger,
                10,
                "",
                2,
                &BTreeSet::new(),
                &client,
            )
            .unwrap();
            assert_eq!(o.exit, 0, "{}", o.text);
            assert_eq!(said.try_iter().filter(|r| r.starts_with("POST")).count(), 1);
            assert_eq!(
                gp_mcp::pose::candidates(&run_dir, "A01").len(),
                1,
                "{}",
                o.text
            );
            let ledger = fs::read_to_string(run_dir.join("ledger.jsonl")).unwrap();
            assert!(ledger.contains("\"downloaded\""), "{ledger}");
            assert_eq!(filled.is_file(), with_grid, "{}", o.text);
            assert_eq!(
                o.text.contains("enhance:A01: pasted into no sheet"),
                !with_grid,
                "{}",
                o.text
            );
            if !with_grid {
                assert!(o.text.contains(grid.to_str().unwrap()), "{}", o.text);
            }
        }
    }

    /// A call of the sheet pipeline is no enhance call: its result has to
    /// go into its sheet, and a missing grid is still its error.
    #[test]
    fn a_cell_call_of_the_sheets_still_needs_its_grid() {
        let sheets = sheets_of_a_source();
        let m = Manifest::read(sheets.path(), "high").unwrap();
        let call = m.cell_call("A01", 0).unwrap();
        let p = call.paste.clone().unwrap();
        assert!(no_sheet(&p));
        assert!(unpasted(&call, &p).is_none());
        let f = sheets.path().join("got.png");
        fs::write(&f, Rgba::new(8, 8).png()).unwrap();
        let e = format!("{:#}", paste(&f, &p).unwrap_err());
        assert!(e.contains("sheet-01.png"), "{e}");
    }

    #[test]
    fn the_ledger_keeps_a_running_total_and_states() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("ledger.jsonl");
        let mut l = Ledger::open(&f).unwrap();
        let e = |event: &str, attempt: u32| Entry {
            event: event.into(),
            call: "c".into(),
            key: "c@1".into(),
            attempt,
            credits_est: 20,
            ..Default::default()
        };
        l.write(e("submitting", 0)).unwrap();
        assert_eq!(l.spent(), 20);
        l.write(Entry {
            task: Some("t0".into()),
            ..e("submitted", 0)
        })
        .unwrap();
        l.write(Entry {
            status: Some("FAILED".into()),
            credits: Some(0),
            failure_code: Some("INTERNAL".into()),
            ..e("ended", 0)
        })
        .unwrap();
        assert_eq!(l.spent(), 0, "a refund");
        l.write(e("submitting", 1)).unwrap();
        l.write(Entry {
            status: Some("HTTP 429".into()),
            ..e("rejected", 1)
        })
        .unwrap();
        assert_eq!(l.spent(), 0, "a refused request costs nothing");
        l.write(e("submitting", 2)).unwrap();
        l.write(Entry {
            task: Some("t2".into()),
            ..e("submitted", 2)
        })
        .unwrap();
        let l = Ledger::open(&f).unwrap();
        assert_eq!(l.spent(), 20);
        assert_eq!(
            state_of(&l, "c@1", &t.path().join("x.png")).0,
            State::Live("t2".into(), 2)
        );
        let last: Entry =
            serde_json::from_str(fs::read_to_string(&f).unwrap().lines().last().unwrap()).unwrap();
        assert_eq!(last.spent, 20);
    }

    /// GitHub issue 118: several runs append to one ledger at once, as
    /// several generates of one run folder do, and every line is whole.
    #[test]
    fn lines_appended_from_many_threads_at_once_are_each_whole() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("ledger.jsonl");
        let size = |w: usize, n: usize| 300 + (w * 211 + n * 17) % 1700;
        let go = std::sync::Barrier::new(8);
        std::thread::scope(|s| {
            for w in 0..8usize {
                let (f, go) = (&f, &go);
                s.spawn(move || {
                    let mut l = Ledger::open(f).unwrap();
                    go.wait();
                    for n in 0..200usize {
                        l.write(Entry {
                            event: "stopped".into(),
                            call: format!("w{w}"),
                            attempt: n as u32,
                            note: Some(format!("{w}").repeat(size(w, n))),
                            ..Default::default()
                        })
                        .unwrap();
                    }
                });
            }
        });
        let text = fs::read_to_string(&f).unwrap();
        let (good, bad, unfinished) = ledger_lines(&text);
        assert_eq!((bad, unfinished), (vec![], false));
        assert_eq!(text.lines().count(), 1600, "no line joined or split");
        let mut next = [0usize; 8];
        for e in &good {
            let w: usize = e.call[1..].parse().unwrap();
            // A writer's lines are in its order, each with all its bytes.
            assert_eq!(e.attempt as usize, next[w], "{}", e.call);
            assert_eq!(
                e.note.as_deref(),
                Some(format!("{w}").repeat(size(w, next[w])).as_str())
            );
            next[w] += 1;
        }
        assert_eq!(next, [200; 8]);
    }

    /// A ledger's file past the part size is turned out into a part of
    /// the month before the next run's first line, a second part of one
    /// month gets a letter, a file of an earlier month is turned out
    /// whatever its size, and the ledger reads the same attempts and the
    /// same credits over all its files.
    #[test]
    fn a_ledger_is_turned_out_into_parts_and_reads_the_same_over_them() {
        use gp_mcp::pose::ledger_parts;
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("ledger.jsonl");
        let line = |key: &str, est: u32| Entry {
            event: "submitting".into(),
            call: key.to_owned(),
            key: key.to_owned(),
            credits_est: est,
            note: Some("x".repeat(2000)),
            ..Default::default()
        };
        let names = || -> Vec<String> {
            ledger_parts(&f)
                .iter()
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        };
        let month = month_of(std::time::SystemTime::now());
        // One run writes past the size: the file is looked at only before
        // a run's first line, so it stays one file.
        let mut l = Ledger::open(&f).unwrap();
        for n in 0..300 {
            l.write(line(&format!("k{n}"), 2)).unwrap();
        }
        assert!(fs::metadata(&f).unwrap().len() > LEDGER_PART_BYTES);
        assert_eq!(names(), ["ledger.jsonl"]);
        assert_eq!(l.spent(), 600);
        // The next run reads it all, turns it out and starts the file again.
        let mut l = Ledger::open(&f).unwrap();
        assert_eq!((l.spent(), l.attempts.len()), (600, 300));
        l.write(line("after", 3)).unwrap();
        assert_eq!(
            names(),
            [format!("ledger-{month}.jsonl"), "ledger.jsonl".into()]
        );
        assert_eq!(fs::read_to_string(&f).unwrap().lines().count(), 1);
        let l = Ledger::open(&f).unwrap();
        assert_eq!((l.spent(), l.attempts.len()), (603, 301));
        // A second part of the month is after the first in reading order.
        let mut l = Ledger::open(&f).unwrap();
        for n in 0..300 {
            l.write(line(&format!("m{n}"), 1)).unwrap();
        }
        Ledger::open(&f).unwrap().write(line("last", 1)).unwrap();
        assert_eq!(
            names(),
            [
                format!("ledger-{month}.jsonl"),
                format!("ledger-{month}-b.jsonl"),
                "ledger.jsonl".into()
            ]
        );
        let text = gp_mcp::pose::ledger_text_of(&f);
        let (good, bad, unfinished) = ledger_lines(&text);
        assert_eq!((bad, unfinished), (vec![], false));
        let calls: Vec<&str> = good.iter().map(|e| e.call.as_str()).collect();
        assert_eq!(calls.len(), 602);
        assert_eq!(
            (calls[0], calls[300], calls[301], calls[601]),
            ("k0", "after", "m0", "last")
        );
        let l = Ledger::open(&f).unwrap();
        assert_eq!((l.spent(), l.attempts.len()), (904, 602));
        // A small file last written in an earlier month is turned out to
        // that month's next part.
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(40 * 86_400);
        l.turn(later).unwrap();
        assert_eq!(
            names(),
            [
                format!("ledger-{month}.jsonl"),
                format!("ledger-{month}-b.jsonl"),
                format!("ledger-{month}-c.jsonl")
            ]
        );
        assert_eq!(Ledger::open(&f).unwrap().spent(), 904);
        // A file whose last line is unfinished stays where it is.
        fs::write(&f, "{\"event\":\"stopped\"}\n{\"eve").unwrap();
        let l = Ledger::open(&f).unwrap();
        l.turn(later + std::time::Duration::from_secs(40 * 86_400))
            .unwrap();
        assert!(f.is_file());
    }

    /// GitHub issue 289 (#118's): the ledger appends through the shared
    /// append, so a line after a tail with no newline that another run
    /// left since the ledger was opened is a line of its own, not joined
    /// to the tail.
    #[test]
    fn a_ledger_line_after_an_unfinished_tail_is_a_line_of_its_own() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("ledger.jsonl");
        let whole = "{\"event\":\"submitting\",\"key\":\"c@1\",\"credits_est\":20}\n";
        fs::write(&f, whole).unwrap();
        let mut l = Ledger::open(&f).unwrap();
        // Another run, stopped halfway through its line.
        fs::write(&f, format!("{whole}{{\"event\":\"subm")).unwrap();
        l.write(Entry {
            event: "submitting".into(),
            key: "d@2".into(),
            credits_est: 5,
            ..Default::default()
        })
        .unwrap();
        let text = fs::read_to_string(&f).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert_eq!(lines[1], "{\"event\":\"subm", "{text}");
        let last: serde_json::Value = serde_json::from_str(lines[2]).unwrap();
        assert_eq!(last["key"], "d@2", "{text}");
        assert!(text.ends_with('\n'));
        let (good, bad, tail) = ledger_lines(&text);
        assert_eq!((good.len(), bad, tail), (2, vec![2], false), "{text}");
    }

    /// GitHub issue 118: a last line with no newline is an unfinished
    /// tail, left out and counted apart from the unreadable lines; a line
    /// before it that doesn't read is still named by its number.
    #[test]
    fn an_unfinished_tail_is_left_out_apart_and_a_bad_middle_line_is_named() {
        let line = |event: &str, est: u32| {
            format!("{{\"event\":\"{event}\",\"key\":\"c@1\",\"credits_est\":{est}}}\n")
        };
        let whole = line("submitting", 20);
        // No text, and a text of whole lines.
        assert!(matches!(ledger_lines(""), (g, b, false) if g.is_empty() && b.is_empty()));
        let (good, bad, tail) = ledger_lines(&whole);
        assert_eq!((good.len(), bad, tail), (1, vec![], false));
        // A tail cut short: left out, no unreadable line.
        let (good, bad, tail) = ledger_lines(&format!("{whole}{{\"event\":\"subm"));
        assert_eq!((good.len(), bad, tail), (1, vec![], true));
        // A tail that reads and has no newline is as unfinished.
        let (good, bad, tail) = ledger_lines(&format!("{whole}{}", whole.trim_end()));
        assert_eq!((good.len(), bad, tail), (1, vec![], true));
        // A bad line in the middle is named; so is a bad last line that
        // has its newline.
        let (good, bad, tail) = ledger_lines(&format!("{whole}{{\"event\":\"subm\n\n{whole}"));
        assert_eq!((good.len(), bad, tail), (2, vec![2], false));
        let (good, bad, tail) = ledger_lines(&format!("{whole}half\n{whole}cut"));
        assert_eq!((good.len(), bad, tail), (2, vec![2], true));
        let (good, bad, tail) = ledger_lines(&format!("{whole}half\n"));
        assert_eq!((good.len(), bad, tail), (1, vec![1 + 1], false));

        // On a file: the tail is not counted, and the next line appended
        // is not joined to it.
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("ledger.jsonl");
        fs::write(
            &f,
            format!("{whole}{{\"event\":\"submitted\",\"key\":\"c@1\",\"ta"),
        )
        .unwrap();
        let mut l = Ledger::open(&f).unwrap();
        assert_eq!(l.spent(), 20);
        let e = |event: &str| Entry {
            event: event.into(),
            key: "d@2".into(),
            credits_est: 5,
            ..Default::default()
        };
        l.write(e("submitting")).unwrap();
        l.write(e("submitted")).unwrap();
        let text = fs::read_to_string(&f).unwrap();
        let (good, bad, tail) = ledger_lines(&text);
        assert_eq!((good.len(), bad, tail), (3, vec![2], false), "{text}");
        assert_eq!(
            text.lines().count(),
            4,
            "one newline before the first line only"
        );
        assert_eq!(Ledger::open(&f).unwrap().spent(), 25);
    }

    /// A stand-in for Runway on this machine: every request made is said
    /// on the channel (method and path), each text_to_image a new task
    /// that has succeeded at once, its output a small PNG served here.
    fn fake_runway() -> (String, std::sync::mpsc::Receiver<String>) {
        fake_runway_that(None)
    }

    /// The same stand-in; with `reject` it answers every text_to_image
    /// with HTTP 400 and that body, and starts no task.
    fn fake_runway_that(
        reject: Option<&'static str>,
    ) -> (String, std::sync::mpsc::Receiver<String>) {
        use std::io::Read as _;
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        let png = Rgba::new(8, 8).png();
        let me = base.clone();
        std::thread::spawn(move || {
            let mut tasks = 0;
            for s in l.incoming() {
                let Ok(mut s) = s else { continue };
                let mut req = Vec::new();
                let mut buf = [0u8; 4096];
                // The head, then as much body as it says.
                let head_end = loop {
                    let n = s.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break None;
                    }
                    req.extend_from_slice(&buf[..n]);
                    if let Some(i) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                        break Some(i + 4);
                    }
                };
                let Some(head_end) = head_end else { continue };
                let head = String::from_utf8_lossy(&req[..head_end]).to_string();
                let len = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                    })
                    .unwrap_or(0);
                while req.len() < head_end + len {
                    let n = s.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                }
                let mut words = head.split_whitespace();
                let (method, path) = (
                    words.next().unwrap_or("").to_owned(),
                    words.next().unwrap_or("").to_owned(),
                );
                let _ = tx.send(format!("{method} {path}"));
                if let (Some(b), "POST") = (reject, method.as_str()) {
                    let _ = write!(
                        s,
                        "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}",
                        b.len()
                    );
                    continue;
                }
                let (kind, body): (&str, Vec<u8>) = if method == "POST" {
                    tasks += 1;
                    (
                        "application/json",
                        json!({"id": format!("t{tasks}")}).to_string().into(),
                    )
                } else if path == "/v1/organization" {
                    (
                        "application/json",
                        json!({"creditBalance": 100000}).to_string().into(),
                    )
                } else if let Some(t) = path.strip_prefix("/v1/tasks/") {
                    let out = format!("{me}/out/{t}.png");
                    let v = json!({"status": "SUCCEEDED", "output": [out]});
                    ("application/json", v.to_string().into())
                } else {
                    ("image/png", png.clone())
                };
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(&body);
            }
        });
        (base, rx)
    }

    /// ledger-skips-capped-calls: a run stopped by --budget leaves the calls
    /// it didn't make unrecorded, so the next run, the same command without
    /// --again, makes them, and pays for none of the ones the first run
    /// made. Both runs take --budget 28, their caps as run() sets them.
    #[test]
    fn a_run_stopped_by_its_budget_makes_the_rest_next_time() {
        let game = tempfile::tempdir().unwrap();
        let sheets = manifest_dir();
        let home = tempfile::tempdir().unwrap();
        let run_dir = home.path().join("run");
        fs::create_dir_all(&run_dir).unwrap();
        let (api, said) = fake_runway();
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            a: GenerateArgs,
        }
        let mut a = <Cli as clap::Parser>::parse_from([
            "gp",
            game.path().to_str().unwrap(),
            "--style",
            "paper",
            "--no-fit",
            "--yes",
        ])
        .a;
        a.api.clone_from(&api);
        a.poll_ms = 1;
        a.concurrency = 1;
        let key = rw::Key::new("test-key-12345", "the test").unwrap();
        let client = Client::new(&api, key);
        let manifest = Manifest::read(sheets.path(), "high").unwrap();
        let calls = manifest.calls.clone();
        let posts = || said.try_iter().filter(|r| r.starts_with("POST")).count();
        // The style board and the hero's turnaround (8 credits each) fit
        // a budget of 28; the sheet (20) would pass it.
        let budget = Some(28);
        let ledger = Ledger::open(&run_dir.join("ledger.jsonl")).unwrap();
        let none = BTreeSet::new();
        let cap = run_cap(ledger.spent(), 44, budget);
        assert_eq!(cap, 28);
        let o = paid_run(
            &a,
            game.path(),
            &run_dir,
            sheets.path(),
            &manifest,
            calls.clone(),
            ledger,
            cap,
            "",
            44,
            &none,
            &client,
        )
        .unwrap();
        assert_eq!(
            o.json["pass"]["done"],
            json!(["ref:style-board", "ref:turn-hero"]),
            "{}",
            o.text
        );
        assert!(o.text.contains("stopped: budget"), "{}", o.text);
        assert_eq!(posts(), 2);
        // The next run, with no --again and a cap the rest fits.
        let ledger = Ledger::open(&run_dir.join("ledger.jsonl")).unwrap();
        assert_eq!(ledger.spent(), 16);
        let mut keys = BTreeMap::new();
        let mut states = Vec::new();
        for c in &calls {
            let k = format!("{}@{}", c.id, c.hash(&keys));
            states.push((c.id.clone(), state_of(&ledger, &k, &c.out).0));
            keys.insert(c.id.clone(), k);
        }
        assert_eq!(
            states,
            [
                ("ref:style-board".to_owned(), State::Done),
                ("ref:turn-hero".to_owned(), State::Done),
                ("sheet:sheet-01".to_owned(), State::New),
                ("picture:picture-stage".to_owned(), State::New),
            ]
        );
        // The same --budget again: the 28 credits left to make fit it.
        let todo: u32 = calls
            .iter()
            .zip(&states)
            .filter(|(_, (_, s))| *s == State::New)
            .map(|(c, _)| c.credits)
            .sum();
        assert_eq!(todo, 28);
        let cap = run_cap(ledger.spent(), todo, budget);
        let o = paid_run(
            &a,
            game.path(),
            &run_dir,
            sheets.path(),
            &manifest,
            calls,
            ledger,
            cap,
            "",
            28,
            &none,
            &client,
        )
        .unwrap();
        assert_eq!(
            o.json["pass"]["done"],
            json!(["sheet:sheet-01", "picture:picture-stage"]),
            "{}",
            o.text
        );
        assert_eq!(posts(), 2, "the two it hadn't made, and no more");
        assert!(o.text.contains("2 done"), "{}", o.text);
    }

    /// GitHub issue 108: a call the service rejects ends in a failure that
    /// gives the service's reason. The pose's earlier candidate is still
    /// in the call's place, and its outline score is not said as if it
    /// were why this call failed.
    #[test]
    fn a_call_the_service_rejects_fails_with_the_services_reason_and_no_outline_line() {
        let game = tempfile::tempdir().unwrap();
        let sheets = manifest_dir();
        let home = tempfile::tempdir().unwrap();
        let run_dir = home.path().join("run");
        fs::create_dir_all(run_dir.join("pieces")).unwrap();
        const BODY: &str = r#"{"error":"Validation of body failed","issues":[{"code":"too_big","maximum":4000,"path":["promptText"],"message":"Too big: expected string to have <=4000 characters"}]}"#;
        let (api, said) = fake_runway_that(Some(BODY));
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            a: GenerateArgs,
        }
        let mut a = <Cli as clap::Parser>::parse_from([
            "gp",
            game.path().to_str().unwrap(),
            "--style",
            "paper",
            "--enhance",
            "--no-fit",
            "--yes",
        ])
        .a;
        a.api.clone_from(&api);
        a.poll_ms = 1;
        a.concurrency = 1;
        // The piece, and in the call's place an earlier candidate that
        // keeps little of its outline.
        let mut piece = Rgba::new(32, 32);
        piece.pixels.fill([255, 0, 255, 255]);
        let mut earlier = piece.clone();
        for y in 4..28 {
            for x in 4..28 {
                piece.set(x, y, [90, 50, 30, 255]);
            }
        }
        for y in 4..28 {
            for x in 4..14 {
                earlier.set(x, y, [20, 60, 200, 255]);
            }
        }
        let pf = run_dir.join("pieces").join("R01.png");
        let out = run_dir.join("R01.enhanced.png");
        fs::write(&pf, piece.png()).unwrap();
        fs::write(&out, earlier.png()).unwrap();
        assert_eq!(
            outline_match(&pf, &out, 0.85, None).map(|m| m.1),
            Some(false)
        );
        let call = Call {
            id: "enhance:R01".into(),
            kind: "cell".into(),
            model: "seedream5.5".into(),
            ratio: "auto_1k".into(),
            quality: None,
            background: None,
            prompt: "Redraw @orig. ".repeat(300),
            seed: None,
            refs: vec![("orig".into(), Source::File(pf))],
            out,
            paste: None,
            credits: 2,
            slots: Vec::new(),
            cells: vec!["R01".into()],
        };
        let key = rw::Key::new("test-key-12345", "the test").unwrap();
        let client = Client::new(&api, key);
        let manifest = Manifest::read(sheets.path(), "high").unwrap();
        let ledger = Ledger::open(&run_dir.join("ledger.jsonl")).unwrap();
        let o = paid_run(
            &a,
            game.path(),
            &run_dir,
            sheets.path(),
            &manifest,
            vec![call],
            ledger,
            10,
            "",
            2,
            &BTreeSet::new(),
            &client,
        )
        .unwrap();
        assert_eq!(o.exit, 1, "{}", o.text);
        assert_eq!(said.try_iter().filter(|r| r.starts_with("POST")).count(), 1);
        let reason = "HTTP 400: promptText: Too big: expected string to have <=4000 characters";
        assert_eq!(failure(&o), format!("enhance:R01: {reason}"));
        assert!(o.text.contains(reason), "{}", o.text);
        assert!(!o.text.contains("outline"), "{}", o.text);
        assert!(gp_mcp::pose::candidates(&run_dir, "R01").is_empty());
    }

    #[test]
    fn refused_slots_come_from_the_check() {
        let v = json!({"readability": {"verdict": "Warn"}, "originality": {"scores": [
            {"what": "entity.player", "value": 0.8, "judged": true, "refused": true},
            {"what": "entity.drum", "value": 0.2, "judged": true, "refused": false},
            {"what": "sound jump", "value": 0.9, "judged": true, "refused": true}
        ]}});
        assert_eq!(
            refused_slots(&v),
            (vec!["entity.player".to_owned()], "warn".to_owned())
        );
    }

    /// GitHub issue 288: a section or box of a frame (`CELL#...`) goes
    /// through the snap step when it comes down, before it is pasted or
    /// stitched: the model's own output is kept under its frame's raw
    /// folder and the file is the snapped picture. The service is a
    /// stand-in on this machine.
    /// GitHub issue 288: a run's sheet, game picture and free picture are
    /// snapped to the theme's palette, each raw output kept; a ref, which
    /// later calls are sent, is kept as the model made it.
    #[test]
    fn a_sheet_a_picture_and_a_free_call_are_snapped_and_a_ref_is_not() {
        let game = tempfile::tempdir().unwrap();
        let sheets = manifest_dir();
        let home = tempfile::tempdir().unwrap();
        let run_dir = home.path().join("run");
        fs::create_dir_all(&run_dir).unwrap();
        let src = home.path().join("src");
        fs::create_dir_all(src.join("run")).unwrap();
        fs::write(
            src.join("theme.toml"),
            "format = \"gp-theme 1\"\npalette = [\"ff0000\"]\n",
        )
        .unwrap();
        gp_mcp::pose::link_source(&run_dir, &src.join("run")).unwrap();
        let brown = [120, 70, 30, 255];
        let made = crate::theme_element_item::tests::result(16, 16, [4, 4, 8, 8], brown);
        let (client, _said, _) =
            crate::theme_element_item::tests::service_heard(vec![made.clone()]);
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            a: GenerateArgs,
        }
        let mut a = <Cli as clap::Parser>::parse_from([
            "gp",
            game.path().to_str().unwrap(),
            "--style",
            "paper",
            "--no-fit",
            "--yes",
        ])
        .a;
        a.api.clone_from(&client.api);
        a.poll_ms = 1;
        a.concurrency = 1;
        let call = |id: &str, kind: &str| Call {
            id: id.into(),
            kind: kind.into(),
            model: "gen4_image".into(),
            ratio: "1024:1024".into(),
            quality: None,
            background: None,
            prompt: format!("Draw {id}."),
            seed: Some(1),
            refs: Vec::new(),
            out: run_dir.join(format!("{}.png", safe(id))),
            paste: None,
            credits: 1,
            slots: Vec::new(),
            cells: Vec::new(),
        };
        let calls = vec![
            call("sheet:sheet-01", "sheet"),
            call("picture:stage", "picture"),
            call("free:splash", "free"),
            call("ref:style-board", "turnaround"),
        ];
        let manifest = Manifest::read(sheets.path(), "high").unwrap();
        let ledger = Ledger::open(&run_dir.join("ledger.jsonl")).unwrap();
        let o = paid_run(
            &a,
            game.path(),
            &run_dir,
            sheets.path(),
            &manifest,
            calls.clone(),
            ledger,
            10,
            "",
            4,
            &BTreeSet::new(),
            &client,
        )
        .unwrap();
        let raw = gp_theme::format::sha256_hex(&made);
        for c in &calls[..3] {
            let now = Rgba::load(&c.out).unwrap();
            assert_eq!(now.get(6, 6), [255, 0, 0, 255], "{}: {}", c.id, o.text);
            let kept = crate::theme_snap::call_raw_dir(&run_dir, &c.id).join(format!("{raw}.png"));
            assert_eq!(
                fs::read(&kept).unwrap(),
                made,
                "{}: the raw output is kept",
                c.id
            );
            assert!(o.text.contains(&format!("{}: snapped", c.id)), "{}", o.text);
        }
        let r = &calls[3];
        assert_eq!(
            Rgba::load(&r.out).unwrap().get(6, 6),
            brown,
            "a ref isn't snapped"
        );
        assert!(!crate::theme_snap::call_raw_dir(&run_dir, &r.id).exists());
    }

    #[test]
    fn a_sub_cells_result_is_snapped_and_its_raw_kept() {
        let game = tempfile::tempdir().unwrap();
        let sheets = manifest_dir();
        let home = tempfile::tempdir().unwrap();
        let run_dir = home.path().join("run");
        fs::create_dir_all(run_dir.join("pieces")).unwrap();
        // The theme's source sets a palette of one red.
        let src = home.path().join("src");
        fs::create_dir_all(src.join("run")).unwrap();
        fs::write(
            src.join("theme.toml"),
            "format = \"gp-theme 1\"\npalette = [\"ff0000\"]\n",
        )
        .unwrap();
        gp_mcp::pose::link_source(&run_dir, &src.join("run")).unwrap();
        let brown = [120, 70, 30, 255];
        let made = crate::theme_element_item::tests::result(16, 16, [4, 4, 8, 8], brown);
        let (client, said, _) = crate::theme_element_item::tests::service_heard(vec![made.clone()]);
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            a: GenerateArgs,
        }
        let mut a = <Cli as clap::Parser>::parse_from([
            "gp",
            game.path().to_str().unwrap(),
            "--style",
            "paper",
            "--enhance",
            "--no-fit",
            "--yes",
        ])
        .a;
        a.api.clone_from(&client.api);
        a.poll_ms = 1;
        a.concurrency = 1;
        let pf = run_dir.join("pieces").join("R01.b0.png");
        fs::write(&pf, Rgba::new(16, 16).png()).unwrap();
        let out = run_dir.join("R01.b0.png");
        let call = Call {
            id: "enhance:R01#b0".into(),
            kind: "cell".into(),
            model: "seedream5.5".into(),
            ratio: "auto_1k".into(),
            quality: None,
            background: None,
            prompt: "Redraw @orig.".into(),
            seed: None,
            refs: vec![("orig".into(), Source::File(pf))],
            out: out.clone(),
            paste: None,
            credits: 2,
            slots: Vec::new(),
            cells: vec!["R01".into()],
        };
        let manifest = Manifest::read(sheets.path(), "high").unwrap();
        let ledger = Ledger::open(&run_dir.join("ledger.jsonl")).unwrap();
        let o = paid_run(
            &a,
            game.path(),
            &run_dir,
            sheets.path(),
            &manifest,
            vec![call],
            ledger,
            10,
            "",
            2,
            &BTreeSet::new(),
            &client,
        )
        .unwrap();
        assert_eq!(said.try_iter().filter(|l| l.starts_with("POST")).count(), 1);
        assert!(
            o.text
                .contains("R01#b0: snapped (palette 1 colours (theme)"),
            "{}",
            o.text
        );
        let raw =
            crate::theme_snap::raw_path(&run_dir, "R01", &gp_theme::format::sha256_hex(&made));
        assert_eq!(fs::read(&raw).unwrap(), made, "the raw output is kept");
        let now = Rgba::load(&out).unwrap();
        assert_eq!(now.get(6, 6), [255, 0, 0, 255], "the art is the palette's");
        assert_eq!(now.get(0, 0), [255, 0, 255, 255], "the ground stays");
    }

    /// GitHub issue 287: a call the ledger holds as submitted is taken up,
    /// not sent again, and its candidate keeps the seed its submitted line
    /// says was sent; an older line that kept no seed gives the candidate
    /// none, never the seed this run picked and didn't send.
    #[test]
    fn a_call_taken_up_from_the_ledger_keeps_the_seed_it_was_sent_with() {
        fn resumed(kept: Option<u64>) -> (Option<String>, usize) {
            let game = tempfile::tempdir().unwrap();
            let sheets = manifest_dir();
            let home = tempfile::tempdir().unwrap();
            let run_dir = home.path().join("run");
            fs::create_dir_all(run_dir.join("pieces")).unwrap();
            let (api, said) = fake_runway();
            #[derive(clap::Parser)]
            struct Cli {
                #[command(flatten)]
                a: GenerateArgs,
            }
            let mut a = <Cli as clap::Parser>::parse_from([
                "gp",
                game.path().to_str().unwrap(),
                "--style",
                "paper",
                "--enhance",
                "--no-fit",
                "--yes",
            ])
            .a;
            a.api.clone_from(&api);
            a.poll_ms = 1;
            a.concurrency = 1;
            let pf = run_dir.join("pieces").join("R01.png");
            fs::write(&pf, Rgba::new(8, 8).png()).unwrap();
            let call = Call {
                id: "enhance:R01".into(),
                kind: "cell".into(),
                model: "gen4_image".into(),
                ratio: "1024:1024".into(),
                quality: None,
                background: None,
                prompt: "Redraw @orig.".into(),
                seed: None,
                refs: vec![("orig".into(), Source::File(pf.clone()))],
                out: run_dir.join("R01.enhanced.png"),
                paste: None,
                credits: 2,
                slots: Vec::new(),
                cells: vec!["R01".into()],
            };
            // The run before was cut off with the call submitted.
            let key = format!("{}@{}", call.id, call.hash(&BTreeMap::new()));
            let mut ledger = Ledger::open(&run_dir.join("ledger.jsonl")).unwrap();
            let line = |event: &str| Entry {
                event: event.into(),
                call: call.id.clone(),
                key: key.clone(),
                model: call.model.clone(),
                credits_est: 2,
                ..Default::default()
            };
            ledger.record(line("submitting")).unwrap();
            ledger
                .record(Entry {
                    task: Some("t9".into()),
                    seed: kept,
                    ..line("submitted")
                })
                .unwrap();
            let ledger = Ledger::open(&run_dir.join("ledger.jsonl")).unwrap();
            let client = Client::new(&api, rw::Key::new("test-key-12345", "the test").unwrap());
            let manifest = Manifest::read(sheets.path(), "high").unwrap();
            let o = paid_run(
                &a,
                game.path(),
                &run_dir,
                sheets.path(),
                &manifest,
                vec![call],
                ledger,
                10,
                "",
                2,
                &BTreeSet::new(),
                &client,
            )
            .unwrap();
            let made = gp_mcp::pose::candidates(&run_dir, "R01");
            assert_eq!(made.len(), 1, "{}", o.text);
            assert_eq!(made[0].task, "t9");
            let posts = said.try_iter().filter(|l| l.starts_with("POST")).count();
            (made[0].settings.get("seed").cloned(), posts)
        }
        assert_eq!(resumed(Some(4242)), (Some("4242".to_owned()), 0));
        assert_eq!(resumed(None), (None, 0));
    }

    /// GitHub issue 114: a pose's candidate made by a paid run keeps what
    /// the call sent besides its prompt: the model's settings with the
    /// result's size, each reference by its bytes' sha256 with what it was,
    /// the call's key in the ledger and the service's task, and gp's
    /// version. The service is a stand-in on this machine.
    #[test]
    fn a_candidate_made_by_a_run_keeps_what_its_call_sent() {
        let game = tempfile::tempdir().unwrap();
        let sheets = manifest_dir();
        let home = tempfile::tempdir().unwrap();
        let run_dir = home.path().join("run");
        fs::create_dir_all(run_dir.join("pieces")).unwrap();
        fs::create_dir_all(run_dir.join("refs")).unwrap();
        let (api, _said) = fake_runway_that(None);
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            a: GenerateArgs,
        }
        let mut a = <Cli as clap::Parser>::parse_from([
            "gp",
            game.path().to_str().unwrap(),
            "--style",
            "paper",
            "--enhance",
            "--no-fit",
            "--yes",
        ])
        .a;
        a.api.clone_from(&api);
        a.poll_ms = 1;
        a.concurrency = 1;
        let mut piece = Rgba::new(32, 32);
        piece.pixels.fill([255, 0, 255, 255]);
        for y in 4..28 {
            for x in 4..28 {
                piece.set(x, y, [90, 50, 30, 255]);
            }
        }
        let pf = run_dir.join("pieces").join("R01.png");
        let face = run_dir.join("refs").join("face.png");
        let out = run_dir.join("R01.enhanced.png");
        fs::write(&pf, piece.png()).unwrap();
        fs::write(&face, Rgba::new(4, 4).png()).unwrap();
        let sha = |f: &Path| {
            use sha2::Digest as _;
            hex::encode(sha2::Sha256::digest(fs::read(f).unwrap()))
        };
        let call = Call {
            id: "enhance:R01".into(),
            kind: "cell".into(),
            model: "seedream5.5".into(),
            ratio: "auto_1k".into(),
            quality: Some("high".into()),
            background: None,
            prompt: "Redraw @orig with the face in @face.".into(),
            seed: None,
            refs: vec![
                ("orig".into(), Source::File(pf.clone())),
                ("face".into(), Source::File(face.clone())),
            ],
            out,
            paste: None,
            credits: 2,
            slots: Vec::new(),
            cells: vec!["R01".into()],
        };
        let key = rw::Key::new("test-key-12345", "the test").unwrap();
        let client = Client::new(&api, key);
        let manifest = Manifest::read(sheets.path(), "high").unwrap();
        let ledger = Ledger::open(&run_dir.join("ledger.jsonl")).unwrap();
        let o = paid_run(
            &a,
            game.path(),
            &run_dir,
            sheets.path(),
            &manifest,
            vec![call],
            ledger,
            10,
            "",
            2,
            &BTreeSet::new(),
            &client,
        )
        .unwrap();
        let made = gp_mcp::pose::candidates(&run_dir, "R01");
        assert_eq!(made.len(), 1, "{}", o.text);
        let c = &made[0];
        assert_eq!(c.model, "seedream5.5");
        assert_eq!(c.settings["ratio"], "auto_1k");
        assert_eq!(c.settings["quality"], "high");
        assert_eq!(c.settings["size"], "8x8", "the stand-in's picture");
        assert!(!c.settings.contains_key("background"));
        // seedream takes no seed: none is picked or kept.
        assert!(!c.settings.contains_key("seed"));
        assert_eq!(c.gp, gp_mcp::pose::GP_VERSION);
        assert_eq!(c.task, "t1");
        assert!(c.call.starts_with("enhance:R01@"), "{}", c.call);
        // The key is the ledger's own for the call.
        let ledger = fs::read_to_string(run_dir.join("ledger.jsonl")).unwrap();
        assert!(ledger.contains(&format!("\"{}\"", c.call)), "{ledger}");
        let refs: Vec<(&str, &str, &str, &str)> = c
            .references
            .iter()
            .map(|r| {
                (
                    r.tag.as_str(),
                    r.from.as_str(),
                    r.file.as_str(),
                    r.sha256.as_str(),
                )
            })
            .collect();
        let (orig_sha, face_sha) = (sha(&pf), sha(&face));
        assert_eq!(
            refs,
            vec![
                ("orig", "orig", "", orig_sha.as_str()),
                ("face", "file", "refs/face.png", face_sha.as_str()),
            ]
        );
        // Approved, the record's recipe has them.
        let r = gp_mcp::pose::approve(&run_dir, "R01", None).unwrap();
        let recipe = r.approved_recipe.unwrap();
        assert_eq!(recipe.call, c.call);
        assert_eq!(recipe.references.get().unwrap().len(), 2);
        assert!(!recipe.unknown().contains(&"settings"));
    }

    /// The steps `gp theme generate --enhance` took on a piece before
    /// [`sent_pictures`] was cut out of it, copied from enhance_calls as
    /// it was (each step read the piece's file and wrote it again): the
    /// turn and the gray, the model's ratio, the padding to the output's
    /// shape, the outline, and both enlarged. The piece, the outline and
    /// the ratio. Kept here as the reference `sent_pictures` is held to.
    #[allow(clippy::too_many_arguments)]
    fn steps_before(
        dir: &Path,
        raw: &Rgba,
        piece_k: u32,
        figure_box: Option<[u32; 4]>,
        rotate: u32,
        gray: bool,
        model: &str,
        slices: u32,
    ) -> (Vec<u8>, Vec<u8>, String) {
        fn upscale_to(piece: &Path, outline: &Path, ratio: &str) -> Result<u32> {
            let img = Rgba::load(piece).map_err(|e| anyhow!("{}: {e}", piece.display()))?;
            let (w, h) = (img.width.max(1), img.height.max(1));
            let k = if let Some(side) = ratio.strip_prefix("auto_") {
                let side = match side {
                    "1.5k" => 1536.0,
                    "2k" => 2048.0,
                    _ => 1024.0,
                };
                ((side * side) / f64::from(w * h)).sqrt().floor() as u32
            } else {
                let (ow, oh) = ratio
                    .split_once(':')
                    .and_then(|(x, y)| Some((x.parse::<u32>().ok()?, y.parse::<u32>().ok()?)))
                    .unwrap_or((w, h));
                (ow / w).min(oh / h)
            }
            .max(1);
            if k == 1 {
                return Ok(1);
            }
            let big = |img: &Rgba| enlarge(img, k);
            fs::write(piece, big(&img).png())?;
            if let Ok(o) = Rgba::load(outline) {
                fs::write(outline, big(&o).png())?;
            }
            Ok(k)
        }
        let piece = dir.join("piece.png");
        let outline = dir.join("piece.outline.png");
        fs::write(&piece, raw.png()).unwrap();
        let mut fig: Option<[u32; 4]> = figure_box.map(|b| b.map(|v| v * piece_k / 4));
        if rotate != 0 || gray {
            let img = Rgba::load(&piece).unwrap();
            fig = fig.map(|b| turn_box(b, (img.width, img.height), rotate));
            let mut t = turn(&img, rotate);
            if gray {
                for p in &mut t.pixels {
                    *p = if p[..3] == [255, 0, 255] {
                        [255, 255, 255, 255]
                    } else {
                        let l =
                            ((u32::from(p[0]) * 30 + u32::from(p[1]) * 59 + u32::from(p[2]) * 11)
                                / 100) as u8;
                        [l, l, l, 255]
                    };
                }
            }
            fs::write(&piece, t.png()).unwrap();
        }
        let (w, h) = png_size(&piece).unwrap_or((1, 1));
        let want = f64::from(w) / f64::from(h.max(1));
        let auto = rw::ratios(model).contains(&"auto_1k");
        let ratio = if auto {
            "auto_1k"
        } else {
            rw::ratios(model)
                .iter()
                .min_by(|a, b| {
                    let r = |s: &str| {
                        let (x, y) = s.split_once(':').unwrap_or(("1", "1"));
                        x.parse::<f64>().unwrap_or(1.0) / y.parse::<f64>().unwrap_or(1.0)
                    };
                    (r(a) - want).abs().total_cmp(&(r(b) - want).abs())
                })
                .copied()
                .unwrap_or("1024:1024")
        };
        if !ratio.starts_with("auto")
            && let Ok(img) = Rgba::load(&piece)
        {
            let (rw_, rh_) = ratio
                .split_once(':')
                .and_then(|(x, y)| Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?)))
                .unwrap_or((1.0, 1.0));
            let a = rw_ / rh_.max(1.0);
            let (w0, h0) = (f64::from(img.width), f64::from(img.height));
            let (nw, nh) = if w0 / h0 < a {
                ((h0 * a).round() as u32, img.height)
            } else {
                (img.width, (w0 / a).round() as u32)
            };
            if (nw, nh) != (img.width, img.height) {
                let ground = if gray {
                    [255, 255, 255, 255]
                } else {
                    [255, 0, 255, 255]
                };
                let mut out = Rgba::new(nw, nh);
                out.pixels.fill(ground);
                let (ox, oy) = ((nw - img.width) / 2, (nh - img.height) / 2);
                for y in 0..img.height {
                    for x in 0..img.width {
                        out.set(ox + x, oy + y, img.get(x, y));
                    }
                }
                fig = fig.map(|[x, y, w, h]| [x + ox, y + oy, w, h]);
                fs::write(&piece, out.png()).unwrap();
            }
        }
        if let Ok(img) = Rgba::load(&piece) {
            fs::write(&outline, outline_in(&img, gray, fig).png()).unwrap();
        }
        if slices <= 1 {
            upscale_to(&piece, &outline, ratio).unwrap();
        }
        (
            fs::read(&piece).unwrap(),
            fs::read(&outline).unwrap(),
            ratio.to_owned(),
        )
    }

    /// A small hand-made piece on the magenta backdrop: a figure of four
    /// colours that is the same under no turn, `w` by `h`.
    fn hand_made(w: u32, h: u32) -> Rgba {
        let mut img = Rgba::new(w, h);
        img.pixels.fill([255, 0, 255, 255]);
        for y in 1..h - 1 {
            for x in 2..w - 1 {
                if (x + 2 * y) % 5 == 0 {
                    continue;
                }
                let c = match (x * 3 + y) % 4 {
                    0 => [200, 40, 30, 255],
                    1 => [20, 90, 210, 255],
                    2 => [250, 250, 250, 255],
                    _ => [10, 10, 10, 255],
                };
                img.set(x, y, c);
            }
        }
        img.set(2, 1, [0, 255, 0, 255]);
        img
    }

    /// GitHub issue 129: `sent_pictures` gives, byte for byte, the PNGs
    /// the steps inside enhance_calls wrote before it was cut out of them
    /// (`steps_before`, copied from that code): for a piece as it is,
    /// turned each way, in gray, padded to a shape that is not square,
    /// with a figure box, sliced so nothing is enlarged, and for these
    /// together, on a model that pads to its ratio and on one that takes
    /// the piece's own shape.
    #[test]
    fn sent_pictures_gives_the_bytes_the_steps_inside_enhance_calls_wrote() {
        let d = tempfile::tempdir().unwrap();
        let sizes = [(8, 16), (16, 8), (12, 12), (10, 23), (64, 20)];
        let mut n = 0;
        for model in ["gpt_image_2", "seedream5.5", "gen4_image"] {
            for (w, h) in sizes {
                let raw = hand_made(w, h);
                for rotate in [0, 90, 180, 270] {
                    for gray in [false, true] {
                        for figure_box in [None, Some([8, 4, 16, 24])] {
                            for slices in [1, 2] {
                                // Enlarged, a picture is a million
                                // pixels and slow to write: one size of
                                // the five is enlarged for each model,
                                // and every case is run sliced.
                                if slices == 1 && (w, h) != (10, 23) {
                                    continue;
                                }
                                let old = steps_before(
                                    d.path(),
                                    &raw,
                                    4,
                                    figure_box,
                                    rotate,
                                    gray,
                                    model,
                                    slices,
                                );
                                let new = sent_pictures(
                                    &raw,
                                    &Sending {
                                        piece_k: 4,
                                        figure_box,
                                        rotate,
                                        gray,
                                        model,
                                        ratio: None,
                                        enlarge: slices <= 1,
                                        lines: false,
                                        ground: None,
                                    },
                                );
                                let what = format!(
                                    "{model} {w}x{h} rotate {rotate} gray {gray} box {figure_box:?} slices {slices}"
                                );
                                assert_eq!(new.ratio, old.2, "{what}");
                                assert!(new.piece.png() == old.0, "the piece: {what}");
                                assert!(new.outline.png() == old.1, "the outline: {what}");
                                // A record's own ratio gives the same.
                                let again = sent_pictures(
                                    &raw,
                                    &Sending {
                                        piece_k: 4,
                                        figure_box,
                                        rotate,
                                        gray,
                                        model,
                                        ratio: Some(&old.2),
                                        enlarge: slices <= 1,
                                        lines: false,
                                        ground: None,
                                    },
                                );
                                assert!(again.piece.png() == old.0, "by its ratio: {what}");
                                n += 1;
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(n, 3 * (5 + 1) * 4 * 2 * 2);
    }

    /// GitHub issue 129: the pixels `sent_pictures` gives for one small
    /// hand-made piece, turned 90 degrees, in gray, padded to a ratio
    /// that is not its shape and with a figure box, by fixed sha256. The
    /// hash is of the pixels (width, height, then each pixel's four
    /// bytes), so a change of the PNG writer does not move it, and a
    /// change of any step does. The reference test above holds the steps
    /// to the old code; this one holds them when that copy is gone.
    #[test]
    fn sent_pictures_of_a_hand_made_piece_has_these_pixels() {
        let pixels = |img: &Rgba| {
            let mut b = Vec::new();
            b.extend(img.width.to_le_bytes());
            b.extend(img.height.to_le_bytes());
            for p in &img.pixels {
                b.extend(p);
            }
            gp_theme::format::sha256_hex(&b)
        };
        let raw = hand_made(8, 16);
        assert_eq!(
            pixels(&raw),
            "28e5f4425d4fee4ae1975c19b22e3235067485da2016d984f9c7cd9f349eec7d"
        );
        let sent = sent_pictures(
            &raw,
            &Sending {
                piece_k: 4,
                figure_box: Some([8, 4, 16, 24]),
                rotate: 90,
                gray: true,
                model: "gpt_image_2",
                ratio: Some("3:2"),
                enlarge: false,
                lines: false,
                ground: None,
            },
        );
        assert_eq!(sent.ratio, "3:2");
        assert_eq!((sent.piece.width, sent.piece.height), (16, 11));
        assert_eq!(
            pixels(&sent.piece),
            "f1eb6b31ea975623ff72e9084f3220c7119bc04b003b63189f3e666ac184280b"
        );
        assert_eq!(
            pixels(&sent.outline),
            "2dd0cfa1bfa799e4785330f19d3cf0ca02c7fab1c175c930b5f2337ed2793045"
        );
        // Enlarged to an output of 48 by 32: each pixel a block of 2.
        let big = sent_pictures(
            &raw,
            &Sending {
                piece_k: 4,
                figure_box: Some([8, 4, 16, 24]),
                rotate: 90,
                gray: true,
                model: "gpt_image_2",
                ratio: Some("48:32"),
                enlarge: true,
                lines: false,
                ground: None,
            },
        );
        assert_eq!((big.piece.width, big.piece.height), (32, 22));
        assert_eq!(
            pixels(&big.piece),
            "a505d11b354e38ba908a16901b4fa80721b8e44e60bcce693ae049104097c73c"
        );
        assert_eq!(
            pixels(&big.outline),
            "e61cd4670a6c35acef22a0e75a7f42cfb4c5c040ef69dea36171474d2e355c77"
        );
    }

    /// A theme source laid out in a temp folder (GAME/themes/THEME-src
    /// with its pose run, the game's folder and a home beside it), and
    /// enhance options naming them whole, as a run keeps them.
    fn source_args(d: &Path) -> (PathBuf, PathBuf, GenerateArgs) {
        #[derive(clap::Parser)]
        struct Cli {
            #[command(flatten)]
            a: GenerateArgs,
        }
        let d = fs::canonicalize(d).unwrap();
        let game = d.join("games/agame");
        let src = game.join("themes/alook-src");
        let run = src.join("pose-run");
        let home = d.join("home/work/theme-runs/agame/alook");
        for f in [
            run.join("poses"),
            game.join("themes/alook/theme"),
            home.join("sheets"),
        ] {
            fs::create_dir_all(f).unwrap();
        }
        fs::write(src.join("face.png"), b"face").unwrap();
        let mut a = <Cli as clap::Parser>::parse_from([
            "gp",
            game.to_str().unwrap(),
            "--style",
            "paper",
            "--enhance",
        ])
        .a;
        a.theme = Some(game.join("themes/alook"));
        a.face = vec![
            format!("face={}", src.join("face.png").display()),
            "orig=piece:hero".to_owned(),
        ];
        (run, home, a)
    }

    /// GitHub issue 276: the options a theme's source keeps
    /// (THEME-src/pose-run/poses/enhance.json) name a path in the home as
    /// `$GP_HOME/REST` and one in the games checkout from the source, with
    /// no machine's folders in them; a home's run keeps them whole.
    #[test]
    fn a_sources_enhance_options_are_written_from_the_source() {
        let d = tempfile::tempdir().unwrap();
        let (run, home, a) = source_args(d.path());
        let gp_home = fs::canonicalize(d.path()).unwrap().join("home");
        keep_enhance_args(&a, &a.game, &run, &home.join("sheets"), &gp_home).unwrap();
        let f = run.join("poses/enhance.json");
        let text = fs::read_to_string(&f).unwrap();
        let top = fs::canonicalize(d.path()).unwrap();
        assert!(!text.contains(&*top.to_string_lossy()), "{text}");
        assert!(!text.contains("../home"), "{text}");
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["game"], "../..");
        assert_eq!(v["theme"], "../alook");
        assert_eq!(v["run"], "./pose-run");
        assert_eq!(v["sheets"], "$GP_HOME/work/theme-runs/agame/alook/sheets");
        assert_eq!(v["face"], json!(["face=./face.png", "orig=piece:hero"]));
        // Read back whole, from where the source is and the home.
        let back = crate::theme_pose_editor::enhance_args_in(&run, Some(&gp_home)).unwrap();
        assert_eq!(back.game, a.game);
        assert_eq!(back.theme, a.theme);
        assert_eq!(back.run.as_deref(), Some(run.as_path()));
        assert_eq!(back.sheets, Some(home.join("sheets")));
        assert_eq!(back.face, a.face);
        // Another home reads its own.
        let other = Path::new("/elsewhere/gp");
        let back = crate::theme_pose_editor::enhance_args_in(&run, Some(other)).unwrap();
        assert_eq!(
            back.sheets,
            Some(other.join("work/theme-runs/agame/alook/sheets"))
        );

        // A run in the home keeps them whole, as before.
        keep_enhance_args(&a, &a.game, &home, &home.join("sheets"), &gp_home).unwrap();
        let v: Value =
            serde_json::from_str(&fs::read_to_string(home.join("poses/enhance.json")).unwrap())
                .unwrap();
        assert_eq!(v["game"], json!(a.game));
    }

    /// GitHub issue 276: the original of a cell is cut from the sheets a
    /// source's options name as `$GP_HOME/REST`, in the home: the path is
    /// made whole before the sheets are read.
    #[test]
    fn an_original_is_cut_through_a_sources_options_in_the_new_form() {
        let d = tempfile::tempdir().unwrap();
        let (run, home, a) = source_args(d.path());
        fs::write(a.game.join("template.toml"), "").unwrap();
        fs::write(a.game.join("roms.toml"), "").unwrap();
        let gp_home = fs::canonicalize(d.path()).unwrap().join("home");
        keep_enhance_args(&a, &a.game, &run, &home.join("sheets"), &gp_home).unwrap();
        let text = fs::read_to_string(run.join("poses/enhance.json")).unwrap();
        assert!(text.contains("$GP_HOME/"), "{text}");
        let Err(e) = original_setup_in(&run, "R01", Some(&gp_home)) else {
            panic!("no sheets to read");
        };
        // Past the game's folder, at the sheets, named whole in the home.
        let sheets = home.join("sheets");
        assert!(
            e.contains(&format!("The run's sheets ({})", sheets.display())),
            "{e}"
        );
        assert!(!e.contains("$GP_HOME"), "{e}");
    }

    /// GitHub issue 276: a source's options written with `../` chains into
    /// the home (as gp wrote them for a day) are read from the source.
    #[test]
    fn a_sources_enhance_options_with_parent_chains_are_read_from_the_source() {
        let d = tempfile::tempdir().unwrap();
        let (run, home, a) = source_args(d.path());
        let mut v = serde_json::to_value(&a).unwrap();
        v["game"] = json!("../..");
        v["theme"] = json!("../alook");
        v["run"] = json!("./pose-run");
        v["sheets"] = json!("../../../../home/work/theme-runs/agame/alook/sheets");
        v["face"] = json!(["face=./face.png", "orig=piece:hero"]);
        fs::write(run.join("poses/enhance.json"), v.to_string()).unwrap();
        let back = crate::theme_pose_editor::enhance_args_in(&run, Some(Path::new("/x"))).unwrap();
        assert_eq!(back.game, a.game);
        assert_eq!(back.theme, a.theme);
        assert_eq!(back.run.as_deref(), Some(run.as_path()));
        assert_eq!(back.sheets, Some(home.join("sheets")));
        assert_eq!(back.face, a.face);
    }

    /// GitHub issue 276: a source's options written before, with whole
    /// paths, are read as they are.
    #[test]
    fn a_sources_enhance_options_with_whole_paths_are_read_as_they_are() {
        let d = tempfile::tempdir().unwrap();
        let (run, home, mut a) = source_args(d.path());
        a.run = Some(home.clone());
        a.sheets = Some(home.join("sheets"));
        fs::write(
            run.join("poses/enhance.json"),
            serde_json::to_string_pretty(&a).unwrap(),
        )
        .unwrap();
        let back = crate::theme_pose_editor::enhance_args_in(&run, Some(Path::new("/x"))).unwrap();
        assert_eq!(back.game, a.game);
        assert_eq!(back.theme, a.theme);
        assert_eq!(back.run, Some(home.clone()));
        assert_eq!(back.sheets, Some(home.join("sheets")));
        assert_eq!(back.face, a.face);
    }
}
