//! `gp theme`: themes on a model (docs/formats/theme.md). Checking a stack
//! (each theme, the readability check, the Style checks), the formats'
//! schemas, painting placeholder restyled art from roles, and a themed
//! video of the interpreter.

use std::collections::BTreeMap;
use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::Subcommand;
use gp_evidence::Paths;
use gp_evidence::frame_hashes::{self, FrameHash};
use gp_evidence::hash::Hash;
use gp_look::present::{Art, art_themed};
use gp_model::Model;
use gp_model::path::Step;
use gp_theme::color::Rgb;
use gp_theme::compose::{Placed, Scene};
use gp_theme::format::{Restyle, StyleGuide, Theme, sha256_hex};
use gp_theme::paint::{Scheme, Shades};
use gp_theme::pix::Rgba;
use gp_theme::readability::{self, Report, Verdict};
use gp_theme::stack::{self, Places};
use gp_theme::style::{Deterministic, Reference, StyleMeasure};
use gp_theme::{Resolved, Scope, Stack};
use serde_json::json;

use crate::Outcome;
use gp_cli_kit::inputs::InputArgs;

/// game-printer's commands wrote a run record of their inputs and outputs
/// (`gp_metrics::RunRecorder`); gameprinter keeps none, so the theme
/// commands' calls to it do nothing.
pub struct RunRecorder;

impl RunRecorder {
    pub(crate) fn output(
        &mut self,
        _name: impl Into<String>,
        _hash: impl Into<String>,
        _bytes: Option<u64>,
    ) {
    }
}

/// Which themes to draw with. With none of these, nothing is themed.
#[derive(clap::Args, Debug, Default, Clone)]
pub struct ThemeArgs {
    /// A stack file (stack.toml, docs/formats/theme.md): baked layers from
    /// the template's themes/, personal ones from $GP_HOME/themes/.
    #[arg(long, value_name = "FILE")]
    pub stack: Option<PathBuf>,
    /// The model's own stack: the template's themes/stack.toml, then the
    /// player's $GP_HOME/themes/stacks/<model>.toml.
    #[arg(long)]
    pub themes: bool,
    /// A theme directory to draw on top, as a personal layer; repeat for
    /// more, bottom first.
    #[arg(long = "theme", value_name = "DIR")]
    pub theme_dirs: Vec<PathBuf>,
    /// Go on when the readability check refuses the stack.
    #[arg(long)]
    pub allow_unreadable: bool,
}

impl ThemeArgs {
    pub fn any(&self) -> bool {
        self.stack.is_some() || self.themes || !self.theme_dirs.is_empty()
    }
}

/// `gp theme pending`'s own commands.
#[derive(Subcommand)]
pub enum PendingCmd {
    /// Keep a verdict the owner gave in chat, as the pending page keeps a
    /// press: a line in RUN/verdicts.jsonl with `by: "chat"`, so chat and
    /// page are one record (docs/theme-kit.md, "Approvals given in
    /// words"). --approved CELL or CELL=SHAPREFIX names one candidate, as
    /// gp theme pose approve resolves it; the approval itself is still
    /// entered with gp theme pose approve. --sent-back CELL "WORDS" covers
    /// every round of the pose the pending list shows, with the owner's
    /// words; no call is made. --keep-approved ID is the owner's answer
    /// "keep what is approved" on a pose (CELL) or an element (ID) that is
    /// approved and has rounds made since nobody judged: it approves
    /// nothing and changes no picture, and writes a [[turned_down]] table
    /// naming those rounds by sha256 into the record (the home's pose
    /// record and the source's copy of it when that has the same approval;
    /// an element's record in the games checkout), so they no longer wait
    /// on any machine; a round made after it waits as usual. Every target
    /// is checked before anything is written.
    Say {
        /// The game, by its name in the games checkout.
        game: String,
        /// The theme, by its id.
        theme: String,
        /// A pose the owner approved: CELL (its newest candidate) or
        /// CELL=SHAPREFIX.
        #[arg(long, value_name = "CELL[=SHAPREFIX]")]
        approved: Vec<String>,
        /// A pose the owner sent back, and their words.
        #[arg(long, num_args = 2, value_names = ["CELL", "WORDS"])]
        sent_back: Vec<String>,
        /// A pose (CELL) or element (ID) approved with rounds made since
        /// that the owner turned down, keeping what is approved.
        #[arg(long, value_name = "ID")]
        keep_approved: Vec<String>,
        /// The agent's one-line note beside a picture, its own claim and
        /// not the owner's word: CELL, CELL=SHAPREFIX or ID=SHAPREFIX (an
        /// element), then the note; an empty note takes it off. The
        /// pending list prints it under the picture and the page shows it
        /// beside it. It goes in RUN/notes.jsonl, not among the verdicts.
        #[arg(long, num_args = 2, value_names = ["TARGET", "NOTE"])]
        note: Vec<String>,
        /// Put pictures of an approved pose fitted again with no paid call
        /// (a half cut again by the fit) on the pending list as a round,
        /// old beside new, in place of writing them into the theme: CELL,
        /// then FILE=PICTURE (FILE its path in the theme's art folder).
        /// Several for one CELL make one round. The owner approves it on
        /// the page, which writes them into the theme, or sends it back
        /// (--sent-back CELL covers it).
        #[arg(long, num_args = 2, value_names = ["CELL", "FILE=PICTURE"])]
        refit: Vec<String>,
        /// With --refit: why the pictures were fitted again, the agent's
        /// words.
        #[arg(long, value_name = "WORDS", requires = "refit")]
        refit_why: Option<String>,
        /// The owner's words for the approvals and keeps, as they gave
        /// them.
        #[arg(long, value_name = "WORDS")]
        words: Option<String>,
        /// The run folder (default: $GP_HOME/work/theme-runs/GAME/THEME).
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
        /// The theme's source folder, for its element records and its copy
        /// of the pose run (default: GAME/themes/THEME-src in the games
        /// checkout).
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
    },
}

#[derive(Subcommand)]
#[allow(clippy::large_enum_variant)]
pub enum ThemeCmd {
    /// Check a model's theme stack: each theme's file, its restyles' slot names
    /// against every model in its `for` list (read from the templates of the
    /// same game), then the readability check and the Style checks on the
    /// themed art. Exits 1 when a theme is invalid or a restyle names a slot or
    /// entry no model has. It also exits 1 when the readability check refuses
    /// or a Style check fails. Without theme options it checks the model's own
    /// stack (`--themes`).
    Check {
        /// A model directory (holding model.toml) or a model.toml file.
        model: PathBuf,
        #[command(flatten)]
        theme: ThemeArgs,
        /// The model's lifted or stub assets (default:
        /// $GP_HOME/work/assets/<model.source>).
        #[arg(long, value_name = "DIR")]
        assets: Option<PathBuf>,
        /// The originality check (docs/theme-kit.md): each themed art slot
        /// against the original's from the lift, each sound replacement's
        /// melody against the original cue, and every theme file for runs
        /// of the ROM's bytes. Refuses a theme too close to the original.
        #[arg(long)]
        original: bool,
        /// The ROM for the originality check's byte runs (default: the
        /// first file under $GP_ROM_DIR whose hash the template accepts).
        #[arg(long)]
        rom: Option<PathBuf>,
    },
    /// Paint a restyled-assets theme for a model from its roles: a sprite
    /// for each entity role and a cell for each tileset item role, in a
    /// paper-cutout style, as .pix files with a theme.toml naming them
    /// (CC0-1.0, origin generated). Writes OUT; refuses an OUT that exists
    /// unless `--force`.
    Paint {
        /// A model directory (holding model.toml) or a model.toml file.
        model: PathBuf,
        /// The theme directory to write.
        #[arg(short, long, value_name = "DIR")]
        out: PathBuf,
        /// The theme's id.
        #[arg(long, default_value = "paper")]
        id: String,
        /// The theme's title.
        #[arg(long, default_value = "Paper")]
        title: String,
        /// Picks the grain; the same seed paints the same pixels.
        #[arg(long, default_value_t = 1)]
        seed: u32,
        /// The game's title as the theme shows it on a title screen, in
        /// place of the original's (letters, digits and spaces).
        #[arg(long, default_value = "PAPER PLAY")]
        logo: String,
        /// A file whose first line is the logo, in place of --logo: the
        /// one place a game's name is kept (Rivet Rodeo's is
        /// scripts/rivet-rodeo/title.txt).
        #[arg(long, value_name = "FILE", conflicts_with = "logo")]
        logo_file: Option<PathBuf>,
        /// The theme's credit line, on a title screen in place of the
        /// original's own words (a maker's or a country's line).
        #[arg(long, default_value = "MADE WITH GAME PRINTER")]
        credit: String,
        /// Another model the theme is for, by `model.name`, listed in its
        /// `for` after the painted one (repeatable). Paint the model with
        /// the most slots, and name the others of the same game with
        /// `--for`: a model passes over the restyles of slots it lacks.
        #[arg(long = "for", value_name = "MODEL")]
        also_for: Vec<String>,
        #[arg(long)]
        force: bool,
    },
    /// Write a game's theme kit (docs/theme-kit.md) as kit.toml in the
    /// template's themes/kit/ (or OUT). For each art slot the kit gives its
    /// role and size. It also gives the slot's frames with their timing, and
    /// its colors and anchor. Its description of each slot names no character.
    /// For each sound role it gives the cue, length and loop. With --rom
    /// (checked against the template's accepted hashes) it also writes the
    /// local part, the tiles each frame is cut into and a reference sheet,
    /// under $GP_HOME/work/theme-kits/GAME/, never into the kit. For a game
    /// drawn by its board's art it refuses, and writes nothing, until `gp
    /// theme look sheet` has written names.toml.
    Kit {
        /// A template directory, or a template id under ./templates.
        game: PathBuf,
        /// Your ROM of the game, for the local part.
        #[arg(long)]
        rom: Option<PathBuf>,
        /// Where to write kit.toml (default: the template's themes/kit/).
        #[arg(short, long, value_name = "DIR")]
        out: Option<PathBuf>,
        /// The lifted assets (default: $GP_HOME/work/assets/<source>).
        #[arg(long, value_name = "DIR")]
        assets: Option<PathBuf>,
    },
    /// Make a theme again at another scale into another folder, from what
    /// its run keeps, with its approvals untouched (docs/theme-kit.md, "A
    /// theme at another scale"). The theme's folder is copied whole into
    /// FOLDER. Each approved pose's picked picture is then fitted there at
    /// --scale as its approval fitted it, under its own colour bank, so
    /// the file names and `pic` lines are the theme's. Each element record
    /// that is a prompt's kept result brought to a size by gp's own steps,
    /// and feeds a sprite's line, is built again at the scale when its
    /// kept result is large enough. Every other picture stays as copied.
    /// art.txt gets `scale N`; the rooms keep their own `stage` scale.
    /// FOLDER/refit.txt lists each picture as fitted, built or stayed and
    /// why, and `gp theme look check` is run on the theme as it was and on
    /// FOLDER, with what FOLDER's says that the theme's does not. The run
    /// folder, the theme's folder and its source folder are only read: no
    /// pose record changes, no call to a model is made and no script is
    /// run. Refused, with nothing written, when FOLDER is the folder
    /// approvals write to, is inside the run, the theme or its source
    /// folder (or holds one), or has files in it.
    Refit {
        /// The game, by its name in the games checkout.
        game: String,
        /// The theme, by its id.
        theme: String,
        /// Picture pixels to a game pixel, 1 to 16.
        #[arg(long)]
        scale: u32,
        /// The folder to write: empty, or not there yet.
        #[arg(short, long, value_name = "FOLDER")]
        out: PathBuf,
        /// The run folder (default: $GP_HOME/work/theme-runs/GAME/THEME).
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
        /// The theme's folder, the one holding theme/ (default: the copy
        /// approvals fit into, $GP_HOME/work/themes/THEME).
        #[arg(long, value_name = "DIR")]
        theme_dir: Option<PathBuf>,
        /// The theme's source folder, for its element records (default:
        /// GAME/themes/THEME-src in the games checkout).
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// Fit these approved poses alone, by cell (GD10,GD11); every
        /// other pose keeps the pictures the theme has. Without it, every
        /// approved pose. With the theme's own scale this is how poses
        /// approved before a change to the paste or the fit are brought
        /// through it again, with no approval entered.
        #[arg(long, value_name = "CELL", value_delimiter = ',')]
        only: Vec<String>,
        /// List what would be fitted and built, and write nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Fit art to a game's slots (docs/theme-kit.md, "Fitting"). Each sprite
    /// slot's frames come from `ART/<slot id>/<frame>.png` (any size, any
    /// colors) or from the filled grids of `gp theme sheet` (--sheets, read
    /// through sheets.json). Each frame has its background cleared (alpha, the
    /// key color or a flood from the edges) and is cropped to the figure. One
    /// scale serves the whole slot. The frame is placed by the anchor,
    /// downscaled by area averaging, and cut into the game's tiles by one
    /// lightness split for the slot. Each picture slot (`ART/<slot id>.png`, or
    /// the sheets' picture) is kept whole. Needs the kit's local part (`gp
    /// theme kit --rom`). Merges into OUT's theme.toml when it has one. With
    /// --large it fits the filled grids into a large-art theme folder
    /// instead (docs/theme-kit.md, "Fitting a large-art theme"): a picture
    /// and a `pic` line for each game picture a cell stands for, placed by
    /// the original's body in that frame, and theme/made-from.txt.
    Fit {
        /// A template directory, or a template id under ./templates.
        game: PathBuf,
        /// The folder of art, by slot id.
        #[arg(long, value_name = "DIR")]
        art: Option<PathBuf>,
        /// A folder `gp theme sheet` wrote, with the filled grids.
        #[arg(long, value_name = "DIR")]
        sheets: Option<PathBuf>,
        /// The theme directory to write.
        #[arg(short, long, value_name = "DIR")]
        out: PathBuf,
        /// Also write a contact sheet: each slot's fitted frames at 1x and
        /// 4x.
        #[arg(long, value_name = "FILE")]
        contact: Option<PathBuf>,
        /// Fit the filled grids (--sheets) into a large-art theme folder
        /// instead (the one `gp theme look new` writes): a picture for each
        /// game picture a cell stands for, at the theme's scale, placed by
        /// the original's body in that frame from the kit's local part; a
        /// `pic` line each in OUT/theme/art.txt; and OUT/theme/made-from.txt
        /// naming the cell each came from.
        #[arg(long, requires = "sheets", conflicts_with_all = ["art", "contact"])]
        large: bool,
        /// With --large: canvas pixels to a game pixel (default: art.txt's
        /// `scale`, else 2 for a board's 512 by 480 picture and 6 otherwise).
        #[arg(long, requires = "large")]
        scale: Option<u32>,
        /// With --large: your ROM of the game, to name the game's pictures a
        /// cell stands for when sheets.json doesn't (default: one under
        /// $GP_ROM_DIR the game accepts).
        #[arg(long, requires = "large")]
        rom: Option<PathBuf>,
        /// With --large: how each picture is fitted, written for each in
        /// theme/made-from.txt (`fit WAY NAME...`). model (the default):
        /// the figure as the image model drew it, its own edge and
        /// proportions, at one scale to the original's height, standing on
        /// its feet row; its match with the original's outline is measured
        /// only. outline: brought to the original's outline in its frame
        /// (from the kit's local part), moved and scaled to sit best on it,
        /// only its pixels inside kept, each inside pixel it left empty
        /// filled, its edge repainted and darkened.
        #[arg(long, value_enum, requires = "large", default_value_t = crate::theme_fit_large::FitWay::Model)]
        fit: crate::theme_fit_large::FitWay,
        /// With --large: the same as --fit outline.
        #[arg(long, requires = "large", conflicts_with = "fit")]
        conform: bool,
        /// With --large: the least share of the original's outline a
        /// fitted figure must match (its pixels shared with the outline
        /// over those in either), 0 to 1. A picture under it is listed to
        /// make again.
        #[arg(long, requires = "large", default_value_t = 0.8)]
        outline: f64,
        /// With --large: write every board sprite fitted now under its
        /// name in this colour bank, sprite-ENTITY-CODE@BANK (one character
        /// of several drawn with the same codes in other banks), leaving the
        /// plain name's picture and rules to the others. A part the theme
        /// draws partly (`#+ recolor` keeping some pens, a hand on its own
        /// mug) keeps its whole body inside the original's outline, under
        /// where the theme's prop goes, and gets the plain name's `also`
        /// lines.
        #[arg(long, requires = "large")]
        bank: Option<u8>,
        /// With --large: fit only these cells (`B01,R03`), leaving every
        /// other picture of the theme as it is (one character in a colour
        /// bank, another under plain names).
        #[arg(long, value_delimiter = ',', requires = "large")]
        only: Vec<String>,
        /// With --large: bring each fitted picture's colours to this
        /// picture's (a character's approved reference) at the same part of
        /// the figure, its legs to the reference's legs: each colour
        /// channel's mean and spread moved to the reference's, so frames
        /// made apart keep one set of colours with their own shading.
        #[arg(long, value_name = "FILE", requires = "large")]
        colors_from: Option<PathBuf>,
        /// With --large: fit only this character's cells (a `[[art.cast]]`
        /// name in the words file; a cell is its when its pose words start
        /// with the name), each sprite under its colour bank: the member's
        /// `bank`, else the bank its frames show in most (the local kit's
        /// `board_banks`); --bank overrides. Every other cell and picture
        /// is left as it was.
        #[arg(long, requires = "large", value_name = "NAME")]
        character: Option<String>,
        /// Write nothing: fit into a scratch copy of OUT and say what it
        /// would change there, the pictures added, replaced and no longer
        /// named by any rule, and each rule file's lines dropped and added.
        #[arg(long, conflicts_with = "contact")]
        dry_run: bool,
        /// With --large: how each letter's cell (the kit's letters, a
        /// counter's digits or tile) is finished: `holes`, the sheet's
        /// background cleared inside the letter too, so an O's hole shows
        /// what is behind it; `plate`, the whole cell one colour behind the
        /// letter (the letter's darkest, or `plate=RRGGBB`), so a line reads
        /// over any floor.
        #[arg(long, requires = "large", value_name = "holes|plate[=RRGGBB]")]
        letters: Option<String>,
    },
    /// Write starting grids and prompts for an image model from a game's kit
    /// and a style card (docs/theme-kit.md, "Sheets"). Each grid holds a
    /// subject or a group of small slots. Its cells are sized by slot, and each
    /// has a label, a box and a line, with a neutral pose figure. The command
    /// writes a prompt file per grid for gpt_image_2 and for gen4_image (1000
    /// characters at most); the style board and turnaround prompts to make
    /// first; a prompt per whole picture; and sheets.json, which `gp theme fit
    /// --sheets` reads back. OUT must be outside the repo. It refuses, and
    /// writes nothing, when the game has no kit.toml, when the kit's slot
    /// fingerprint isn't the model's now (make it again with `gp theme kit`),
    /// or, for a game drawn by its board's art, when the kit's local part
    /// (local.json) is missing.
    Sheet {
        /// A template directory, or a template id under ./templates.
        game: PathBuf,
        /// A style card by name (personal, then themes/styles/) or file.
        #[arg(long)]
        style: Option<String>,
        /// The folder to write.
        #[arg(short, long, value_name = "DIR")]
        out: PathBuf,
        /// The theme's own title, the only words a title screen gets.
        #[arg(long, default_value = "MY GAME")]
        logo: String,
        #[arg(long)]
        force: bool,
        /// Also write stage guides made from your ROM (the lifted level's
        /// platforms and ladders), marked rom_derived in sheets.json. Off by
        /// default: they are the original's layout, never to be sent to a
        /// service unless you choose to. An original template's guides are
        /// written without it.
        #[arg(long)]
        rom_guides: bool,
        /// Write retry prompts for these cells of OUT's filled grids
        /// (`A03,D07`) instead of new sheets: each asks the model to paint
        /// only those cells again on the filled grid.
        #[arg(long, value_delimiter = ',', value_name = "CELLS")]
        retry: Vec<String>,
    },
    /// Large-art themes, in a repo of their own (package.toml, theme/look.txt,
    /// theme/art.txt and the pictures; a finished theme is the pattern): check
    /// one against a game the way the page reads it, or start one from the
    /// game's kit.
    Look {
        #[command(subcommand)]
        cmd: crate::theme_look::LookCmd,
    },
    /// An arcade large-art theme's rooms (`#+ room`, docs/formats/theme.md,
    /// "Rooms"): draft one screen's rules from its cells on your romset.
    Room {
        #[command(subcommand)]
        cmd: crate::theme_look::room_draft::RoomCmd,
    },
    /// The picture record's commands: a picture with a record made again
    /// (regenerate, a paid call), and a candidate changed by hand with no
    /// call (nudge, upload, edit, edited, mark).
    Picture {
        #[command(subcommand)]
        cmd: crate::theme_picture::PictureCmd,
    },
    /// A change to how the person's copy sounds, proposed by the agent
    /// (sound_edit's ops) and accepted or rejected by the person on their
    /// page: propose one (checked first), list the proposals and the
    /// person's answers, and the person's accept, reject and undo.
    Sound {
        #[command(subcommand)]
        cmd: crate::theme_sound::SoundCmd,
    },
    /// Style cards (docs/theme-kit.md, "Style cards"): how a theme looks,
    /// apart from any game.
    Style {
        #[command(subcommand)]
        cmd: crate::theme_style::StyleCmd,
    },
    /// A game's prompt words (themes/kit/words.toml, docs/theme-kit.md,
    /// "Prompt words"): show or set one frame's.
    Words {
        #[command(subcommand)]
        cmd: crate::theme_frame_words::WordsCmd,
    },
    /// A theme's pose prompts in layers (docs/theme-kit.md, "Prompts in
    /// layers"): how its whole prompts lift into global, scene, character
    /// and reference words, the write of that plan, and the layers or one
    /// pose's composed prompt as kept.
    Prompts {
        #[command(subcommand)]
        cmd: crate::theme_prompts::PromptsCmd,
    },
    /// One row for every picture a theme's art.txt draws, joining what
    /// gp keeps about it (docs/theme-kit.md, "Catalogue"): the file, its
    /// size and sha256; its class (pose, item, building block, unknown:
    /// a pose's picture is a pose, an element whose source is a prompt an
    /// item, a drawn or derived one a building block, an adopted one or
    /// one with no record unknown, unless the element's record names its
    /// class); its owner (the pose's cell and character, or the element);
    /// its source (the model with the prompt kept, a script, steps only,
    /// adopted with why, none); its recipe state (complete: an approved
    /// pose whose recipe lacks nothing, or an element whose record, run
    /// again, gives the file; incomplete, with the unknown fields;
    /// recorded, not rebuilt; differs; adopted; kept as shipped, an
    /// adopted picture whose record keeps the decision that it stays as
    /// it ships, written by `gp theme element keep`; none); what changed since
    /// it was made (an input or script of an element since its build, and
    /// for an approved pose a shared prompt layer or its look whose
    /// version now is not the one its recipe names) and what could not be
    /// told; what it is made from, the art.txt lines it feeds and the
    /// elements and poses that take it; and whether and when it was
    /// approved. First the totals by class and by recipe state, how
    /// many pictures can be made again from what is kept, and how many
    /// are kept as shipped by decision. Elements are
    /// classed as `gp theme element check` classes them, each record's
    /// closed steps run again; no script is ever run. The poses are read
    /// from the pose run the theme's source folder keeps
    /// (GAME/themes/THEME-src/pose-run), the truth for approved poses and
    /// their decisions, as `gp theme pose recipe-check` reads them; for a
    /// theme with none there, from its run folder in the home, and the
    /// output says so. Writes nothing.
    Catalogue(crate::theme_catalogue::CatalogueArgs),
    /// Take a theme's record files to the format version this gp writes:
    /// give every record with no format line version 1's (`format = "KIND
    /// N"`, the first line of a TOML record, the first field of a JSON
    /// record or line), no other byte changed, and rewrite a pose's and an
    /// element's version 1 record as the one picture record (version 2),
    /// a pose's with its cell of the sheets as `[draws]`, a cell with no
    /// record as a picture of its draws alone, and the sheets' plan with
    /// only its sheets (GitHub issue 206). The record files are the poses'
    /// records and candidates, the elements' records and candidates and
    /// the ledgers in GAME/themes/THEME and GAME/themes/THEME-src. The
    /// source's kept enhance options (pose-run/poses/enhance.json) are
    /// written with a path in the home as $GP_HOME/REST and the rest from
    /// the source (GitHub issue 276). Without
    /// --write it lists what it would change and writes nothing. A file
    /// with a record of a kind or version this gp does not read is named
    /// with it and left as it is, and the exit is 1.
    Migrate(crate::theme_migrate::MigrateArgs),
    /// A theme's verdicts (GitHub issue 209): the one type every
    /// approval-like fact is, the person's or a check's, in
    /// THEME-src/verdicts.jsonl. Give one, or migrate the stores before
    /// it.
    Verdict {
        #[command(subcommand)]
        cmd: crate::theme_verdict::VerdictCmd,
    },
    /// The records of a theme's pictures that are not a pose's
    /// (docs/theme-kit.md, "Elements"): which pictures have one, one
    /// record, a record for a picture kept as it ships, and the decision
    /// that it stays so.
    Element {
        #[command(subcommand)]
        cmd: crate::theme_element::ElementCmd,
    },
    /// A theme's actors (GitHub issue 169): each a thing of its own the
    /// theme draws from sprites, with the board's sprites that are it,
    /// its pictures, its depth and its figures (art.txt's `#+ sprite`
    /// lines are made from them). Import them from a theme, check them,
    /// and recolour one that is like another.
    Actor {
        #[command(subcommand)]
        cmd: crate::theme_actor::ActorCmd,
    },
    /// A theme's built files made from its records (GitHub issues 208
    /// and 207): art.txt from the actors, the rooms and the theme's own
    /// lines, and look.txt from the package. Without a flag it says what
    /// would change; --write writes them. --check compares them with the
    /// theme's and exits 1 when one differs (the games repo's commit hook
    /// runs it). --take cuts the theme's art.txt, made-from.txt and
    /// frame-checks.txt onto its records, refused unless they make the
    /// same bytes again; with --write it writes the records and takes the
    /// side files away.
    Build(crate::theme_build::BuildArgs),
    /// A game's data layer from its model (GitHub issue 390; docs/formats/format-v1.md,
    /// "The data layer"): GAME/data/SET.toml with each pose named by its
    /// picture in the model (`of`), so gp finds the picture's number and a
    /// clip or state added to the model moves no pose. For a game with no
    /// layer it writes one, a body an entity and a pose a picture. For a
    /// game with one it turns each pose's numbers into the name of those
    /// pictures and leaves every other line. Without --write it says
    /// what it would do.
    Data(crate::theme_data::DataArgs),
    /// A theme's view that places what it draws (docs/formats/format-v1.md):
    /// check it on the game's recorded runs.
    View {
        #[command(subcommand)]
        cmd: crate::theme_view::ViewCmd,
    },
    /// The image models gp calls and what each takes (GitHub issue 265):
    /// whether it changes a region by a mask, how many results a call
    /// gives, how many references and how long a prompt it takes, its
    /// qualities, and what paid calls have shown of it. Reads nothing and
    /// makes no call.
    Models,
    /// A theme's poses, in its run (docs/theme-kit.md): make a character's
    /// poses and their sheet, edit a region of one, approve or keep one,
    /// show and check its recipe and references, set its banks and parts,
    /// prune old candidates, and move the run into the theme's source and
    /// count and fill its paid calls.
    Pose {
        #[command(subcommand)]
        cmd: crate::theme_pose::PoseCmd,
    },
    /// List everything of a theme that waits for the owner's verdict
    /// (docs/theme-kit.md, "What waits for the owner"): each candidate of a
    /// pose not approved, of a character's look pose kept and not
    /// approved, and of an approved pose made after its approval; and each
    /// candidate of an element whose record is a prompt's, with no
    /// approval or made after it. Each picture has its label, CELL Rn or
    /// ID Rn, its full sha256 and when it was made, and a pose its
    /// character and colour bank. They are grouped by character, the
    /// elements in a group of their own, the group with the newest picture
    /// first. The page screen.html?page=pending&look=THEME shows the same
    /// list, with APPROVE on each picture that can be approved and KEEP
    /// APPROVED on an approved pose or element with rounds made since; a
    /// send-back is given in chat or in the pose editor. An element's
    /// candidate its record's steps could not build says why, or, when the
    /// steps have changed since it was built, that the reason is the older
    /// record's and that `gp theme element candidates --rebuild --write`
    /// builds it again. The owner's verdicts (RUN/verdicts.jsonl, written
    /// by the page, by the pose editor's and the elements panel's APPROVE
    /// and by `gp theme pending say`) are read with it: a picture sent back stays with the
    /// owner's words until a newer round is made, and a pose approved by a
    /// verdict is listed as judged, with whether it is entered and landed
    /// in the games checkout. --verdicts lists only what the agent acts on:
    /// approvals not landed, approvals given in chat and not entered, and
    /// send-backs with no newer round. Reads the run folder and the
    /// theme's source folder; writes nothing.
    #[command(args_conflicts_with_subcommands = true, subcommand_negates_reqs = true)]
    Pending {
        #[command(subcommand)]
        cmd: Option<PendingCmd>,
        /// The game, by its name in the games checkout.
        #[arg(required = true)]
        game: Option<String>,
        /// The theme, by its id.
        #[arg(required = true)]
        theme: Option<String>,
        /// The run folder (default: $GP_HOME/work/theme-runs/GAME/THEME).
        #[arg(long, value_name = "DIR")]
        run: Option<PathBuf>,
        /// The theme's source folder, for its element records and its copy
        /// of the pose run (default: GAME/themes/THEME-src in the games
        /// checkout).
        #[arg(long, value_name = "DIR")]
        src: Option<PathBuf>,
        /// List only the verdicts the agent acts on.
        #[arg(long)]
        verdicts: bool,
        /// List each waiting pose's rounds, the newest first, with the
        /// model, the cost, the owner's send-back and the prompt each
        /// sent, its lines marked against the round before.
        #[arg(long, conflicts_with = "verdicts")]
        prompts: bool,
    },
    /// Make a theme's art with Runway's API (docs/theme-kit.md, "Generating
    /// with Runway"). It makes the style board and turnarounds on gen4_image
    /// first. Then it makes each sheet of `gp theme sheet` on gpt_image_2, and
    /// every picture on gen4_image with those as references. Then it runs `gp
    /// theme fit` and `gp theme check --original`, makes single-cell calls for
    /// refused slots, and draws a contact sheet. Every call is in the run
    /// folder's ledger, so running it again continues without paying twice.
    /// `--dry-run` prints the calls and their cost and makes none; a paid run
    /// asks on the terminal or needs `--yes`, and stops before passing
    /// `--budget`. The key comes from RUNWAY_API_KEY, the keychain (service
    /// game-printer-runway) or $GP_HOME/secrets/runway (mode 600). It makes
    /// no call that would draw a cell the sheets wrote with no pose words:
    /// the dry run exits 1 naming them, and a paid run sends nothing.
    Generate(crate::theme_generate::GenerateArgs),
    /// Check a theme a registry offers for a game on a ROM on this
    /// machine, and record the result in the game's by-game list
    /// (docs/theme-publishing.md, "Recheck"). The theme is read as the
    /// page's lift reads it over your ROM, and the date, pass or fail and
    /// why go into its line of the registry's by-game list (`recheck`),
    /// which the page shows when it failed. --dry-run writes nothing.
    ///
    /// Example: gp theme recheck acme/rooftop friend/night --registry
    /// git:$HOME/gp-registry --dry-run
    Recheck(crate::theme_recheck::RecheckArgs),
    /// Run a model on an input, through its game's module when it has hooks,
    /// and write its frames, drawn with a theme stack or in a large-art
    /// theme (--theme with a look.txt), as an animated PNG. An
    /// arcade model that names board art is drawn as the screen measure
    /// draws it, with its board's own pictures. Prints the digest of the
    /// per-frame state hashes, which is `gp interp run`'s for the same input
    /// with any theme: the presentation reads the world and never writes it.
    Video {
        /// A model directory (holding model.toml) or a model.toml file.
        model: PathBuf,
        #[command(flatten)]
        input: InputArgs,
        #[command(flatten)]
        theme: ThemeArgs,
        /// The model's lifted or stub assets.
        #[arg(long, value_name = "DIR")]
        assets: Option<PathBuf>,
        /// The game's built module, which runs the model's hooks (default:
        /// the game package's module, built from this gp's kit or reused,
        /// as gp game build makes it).
        #[arg(long, value_name = "FILE")]
        module: Option<PathBuf>,
        /// The video, outside any git work tree.
        #[arg(short, long, value_name = "FILE")]
        out: PathBuf,
        /// Each pixel repeated this many times both ways, 1 to 4.
        #[arg(long, default_value_t = 2, value_parser = clap::value_parser!(u8).range(1..=4))]
        scale: u8,
        /// Replace an existing file.
        #[arg(long)]
        force: bool,
        /// Also play the stack's sound per role on its cues, as the Bevy
        /// build and the web preview play it (gp_present::sound::RolePlayer),
        /// into this 16-bit WAV file at 44,100 Hz, and list each cue's frame.
        /// A large-art theme's own sound of a role (sound/roles/ROLE.wav)
        /// is played too, a role that follows its counter among them.
        #[arg(long, value_name = "FILE")]
        wav: Option<PathBuf>,
    },
}

/// A model's file, directory and parsed model.
pub fn read_model(arg: &Path) -> Result<(Model, PathBuf)> {
    let dir = if arg.is_dir() {
        arg.to_owned()
    } else {
        arg.parent().map(Path::to_owned).unwrap_or_default()
    };
    let m = gp_model::parts::read_at(arg).with_context(|| format!("{}", arg.display()))?;
    Ok((m, dir))
}

/// The theme stack the options name for a model, resolved. Empty without
/// options.
pub(crate) fn resolve(
    args: &ThemeArgs,
    model_dir: &Path,
    model: &str,
    paths: &Paths,
) -> Result<Resolved> {
    let places = Places::for_model(model_dir, Some(&paths.home));
    let mut stacked = Stack {
        format: gp_theme::FORMAT_VERSION.into(),
        model: None,
        layer: Vec::new(),
    };
    if args.themes {
        stacked.layer.extend(
            places
                .default_stack(model)
                .map_err(anyhow::Error::msg)?
                .layer,
        );
    }
    if let Some(f) = &args.stack {
        let text = fs::read_to_string(f).with_context(|| format!("reading {}", f.display()))?;
        let s = Stack::parse(&text).map_err(|e| anyhow::anyhow!("{}: {e}", f.display()))?;
        if let Some(m) = &s.model
            && m != model
        {
            bail!("{}: the stack is for `{m}`, not `{model}`", f.display());
        }
        stacked.layer.extend(s.layer);
    }
    let mut r = stack::resolve(&stacked, &places, model).map_err(anyhow::Error::msg)?;
    for d in &args.theme_dirs {
        let l = stack::load(d, Scope::Personal).map_err(anyhow::Error::msg)?;
        if r.layers.iter().any(|x| x.theme.id == l.theme.id) {
            bail!("theme `{}` is in the stack twice", l.theme.id);
        }
        if !l.theme.for_models.is_empty() && !l.theme.for_models.iter().any(|m| m == model) {
            bail!(
                "theme `{}` is for {}, not `{model}`",
                l.theme.id,
                l.theme.for_models.join(", ")
            );
        }
        r.layers.push(l);
    }
    Ok(r)
}

/// The readability check on themed art. With a stack on, a refusal stops
/// the command unless `allow`.
pub(crate) fn readable(art: &Art, theme: &Resolved, allow: bool) -> Result<Option<Report>> {
    if theme.is_empty() {
        return Ok(None);
    }
    let r = readability::check(&art.theme.samples, theme);
    if r.verdict == Verdict::Refuse && !allow {
        bail!(
            "{}the theme stack makes the game hard to read; change it, or pass --allow-unreadable",
            r.text()
        );
    }
    Ok(Some(r))
}

/// The assets directory: the given one, or the model source's lift.
fn assets_dir(m: &Model, assets: Option<&Path>, paths: &Paths) -> Result<PathBuf> {
    if let Some(a) = assets {
        return Ok(a.to_owned());
    }
    let Some(source) = &m.model.source else {
        bail!("the model names no source, so give its assets with --assets");
    };
    Ok(paths.home.join("work").join("assets").join(source))
}

pub fn run(cmd: &ThemeCmd, paths: &Paths, rec: &mut RunRecorder) -> Result<Outcome> {
    match cmd {
        ThemeCmd::Check {
            model,
            theme,
            assets,
            original,
            rom,
        } => {
            let mut out = check(model, theme, assets.as_deref(), paths, rec)?;
            if *original {
                originality(
                    model,
                    theme,
                    assets.as_deref(),
                    rom.as_deref(),
                    paths,
                    rec,
                    &mut out,
                )?;
            }
            Ok(out)
        }
        ThemeCmd::Paint {
            model,
            out,
            id,
            title,
            seed,
            logo,
            logo_file,
            credit,
            also_for,
            force,
        } => {
            let logo = match logo_file {
                Some(f) => fs::read_to_string(f)
                    .with_context(|| format!("reading {}", f.display()))?
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .trim()
                    .to_owned(),
                None => logo.clone(),
            };
            paint(
                model, out, id, title, *seed, &logo, credit, also_for, *force, paths, rec,
            )
        }
        ThemeCmd::Look { cmd } => crate::theme_look::run(cmd, paths),
        ThemeCmd::Room { cmd } => crate::theme_look::room_draft::run(cmd, paths),
        ThemeCmd::Picture { cmd } => crate::theme_picture::run(cmd, paths),
        ThemeCmd::Sound { cmd } => crate::theme_sound::run(cmd, paths),
        ThemeCmd::Kit {
            game,
            rom,
            out,
            assets,
        } => crate::theme_kit::kit(
            game,
            rom.as_deref(),
            out.as_deref(),
            assets.as_deref(),
            paths,
            rec,
        ),
        ThemeCmd::Refit {
            game,
            theme,
            scale,
            out,
            run,
            theme_dir,
            src,
            only,
            dry_run,
        } => crate::theme_refit::run(
            paths,
            &crate::theme_refit::Refit {
                game,
                theme,
                scale: *scale,
                out,
                run: run.as_deref(),
                theme_dir: theme_dir.as_deref(),
                src: src.as_deref(),
                only,
                dry_run: *dry_run,
            },
        ),
        ThemeCmd::Fit {
            game,
            art,
            sheets,
            out,
            contact,
            large,
            scale,
            rom,
            fit,
            conform,
            outline,
            bank,
            only,
            colors_from,
            character,
            dry_run,
            letters,
        } => {
            let letters = letters
                .as_deref()
                .map(crate::theme_fit_large::Letters::parse)
                .transpose()?;
            let run = |o: &Path| match (sheets, *large) {
                (Some(sheets), true) => crate::theme_fit_large::fit_large(
                    game,
                    sheets,
                    o,
                    *scale,
                    rom.as_deref(),
                    crate::theme_fit_large::FitBy {
                        way: if *conform {
                            crate::theme_fit_large::FitWay::Outline
                        } else {
                            *fit
                        },
                        least: *outline,
                    },
                    *bank,
                    only,
                    colors_from.as_deref(),
                    character.as_deref(),
                    letters,
                    paths,
                ),
                _ => crate::theme_fit::fit_cmd(
                    game,
                    art.as_deref(),
                    sheets.as_deref(),
                    o,
                    contact.as_deref(),
                    paths,
                ),
            };
            if *dry_run {
                crate::theme_fit_dry::dry_run(out, run)
            } else {
                run(out)
            }
        }
        ThemeCmd::Sheet {
            game,
            style,
            out,
            logo,
            force,
            rom_guides,
            retry,
        } => {
            if retry.is_empty() {
                crate::theme_sheet::sheet_cmd(
                    game,
                    style.as_deref(),
                    out,
                    logo,
                    *force,
                    *rom_guides,
                    paths,
                )
            } else {
                crate::theme_sheet::retry_cmd(out, retry)
            }
        }
        ThemeCmd::Style { cmd } => crate::theme_style::run(cmd, paths),
        ThemeCmd::Words { cmd } => crate::theme_frame_words::run(cmd, paths),
        ThemeCmd::Prompts { cmd } => crate::theme_prompts::run(cmd, paths),
        ThemeCmd::Catalogue(args) => crate::theme_catalogue::run(args, paths),
        ThemeCmd::Migrate(args) => crate::theme_migrate::migrate(args, paths),
        ThemeCmd::Verdict { cmd } => crate::theme_verdict::run(cmd, paths),
        ThemeCmd::Element { cmd } => crate::theme_element::run(cmd, paths),
        ThemeCmd::Actor { cmd } => crate::theme_actor::run(cmd, paths),
        ThemeCmd::Build(args) => crate::theme_build::run(args, paths),
        ThemeCmd::Data(args) => crate::theme_data::run(args),
        ThemeCmd::View { cmd } => crate::theme_view::run(cmd, paths),
        ThemeCmd::Models => Ok(crate::theme_models::run()),
        ThemeCmd::Pose { cmd } => crate::theme_pose::run(cmd, paths),
        ThemeCmd::Pending {
            cmd:
                Some(PendingCmd::Say {
                    game,
                    theme,
                    approved,
                    sent_back,
                    keep_approved,
                    note,
                    refit,
                    refit_why,
                    words,
                    run,
                    src,
                }),
            ..
        } => crate::theme_verdicts::say(
            paths,
            game,
            theme,
            run.as_ref(),
            src.as_ref(),
            approved,
            sent_back,
            keep_approved,
            note,
            (refit, refit_why.as_deref()),
            words.as_deref(),
        ),
        ThemeCmd::Pending {
            cmd: None,
            game,
            theme,
            run,
            src,
            verdicts,
            prompts,
        } => crate::theme_pending::run(
            paths,
            game.as_deref().unwrap_or_default(),
            theme.as_deref().unwrap_or_default(),
            run.as_ref(),
            src.as_ref(),
            *verdicts,
            *prompts,
        ),
        ThemeCmd::Generate(a) => crate::theme_generate::run(a, paths),
        ThemeCmd::Recheck(a) => crate::cli::cli().registry_recheck(a),
        ThemeCmd::Video {
            model,
            input,
            theme,
            assets,
            module,
            out,
            scale,
            force,
            wav,
        } => video(
            model,
            input,
            theme,
            assets.as_deref(),
            module.as_deref(),
            out,
            *scale,
            *force,
            wav.as_deref(),
            paths,
            rec,
        ),
    }
}

/// The themed art for a model: the stack, the compiled spec and pictures.
pub(crate) fn themed(
    model: &Path,
    args: &ThemeArgs,
    assets: Option<&Path>,
    paths: &Paths,
    _rec: &mut RunRecorder,
) -> Result<(Model, Resolved, Art, gp_interp::lifted::Bundle)> {
    let (m, dir) = read_model(model)?;
    let theme = resolve(args, &dir, &m.model.name, paths)?;
    let adir = assets_dir(&m, assets, paths)?;
    let bundle = crate::theme_run::load_bundle(model, &adir)?;
    let spec = gp_interp::compile::compile(&m, &bundle.assets).map_err(anyhow::Error::msg)?;
    let art = art_themed(&m, &spec, &adir, &theme).map_err(anyhow::Error::msg)?;
    Ok((m, theme, art, bundle))
}

pub(crate) fn check(
    model: &Path,
    args: &ThemeArgs,
    assets: Option<&Path>,
    paths: &Paths,
    rec: &mut RunRecorder,
) -> Result<Outcome> {
    let mut args = args.clone();
    if !args.any() {
        args.themes = true;
    }
    // Slot names first: a restyle no model has would be passed over with
    // no word, so a typo is refused before anything is drawn.
    let (m0, dir) = read_model(model)?;
    let stack = resolve(&args, &dir, &m0.model.name, paths)?;
    let layers: Vec<&Theme> = stack.layers.iter().map(|l| &l.theme).collect();
    let slots = crate::theme_slots::check(&dir, &m0, &layers);
    if slots.refused {
        return Ok(Outcome {
            json: json!({"model": m0.model.name, "slots": slots.json}),
            text: slots.text.trim_end().to_owned(),
            exit: 1,
        });
    }
    let (m, theme, art, bundle) = themed(model, &args, assets, paths, rec)?;
    let report = readability::check(&art.theme.samples, &theme);
    let geometry = geometry(&m, &dir, &theme, &bundle, assets, paths);
    let contract_file = dir.join(gp_contract::CONTRACT_FILE);
    let contract = fs::read_to_string(&contract_file)
        .ok()
        .and_then(|t| gp_contract::Contract::parse(&t).ok());
    // Style checks cover the sprites the contract holds to Style.
    let subjects: Vec<_> = art
        .theme
        .subjects
        .iter()
        .filter(|s| match &contract {
            Some(c) => {
                let steps: Vec<Step> = s.part.split('.').map(|k| Step::Key(k.into())).collect();
                c.bind(&m).resolve(&steps, None).level == gp_contract::Level::Style
            }
            None => true,
        })
        .cloned()
        .collect();
    let reference = Reference::of(&theme);
    let measures = reference
        .as_ref()
        .map(|r| Deterministic.measure(&subjects, r))
        .unwrap_or_default();
    let failed = measures.iter().filter(|x| !x.pass).count();
    let mut text = String::new();
    if theme.is_empty() {
        text.push_str("no themes in the stack: the model's own art\n");
    }
    for l in &theme.layers {
        text.push_str(&format!(
            "layer {} ({:?}): {}, {}\n",
            l.theme.id, l.scope, l.theme.title, l.theme.license
        ));
    }
    text.push_str(&slots.text);
    text.push_str(&report.text().to_lowercase());
    match &reference {
        None => text.push_str(
            "style: no layer has a style guide, so Style checks measure against the original art\n",
        ),
        Some(r) => {
            text.push_str(&format!(
                "style against `{}` ({}): {} measures, {failed} failed\n",
                r.theme,
                Deterministic.name(),
                measures.len()
            ));
            for x in measures.iter().filter(|x| !x.pass) {
                text.push_str(&format!(
                    "  {} {}: {:.3}, wants {}\n",
                    x.part, x.metric, x.value, x.bound
                ));
            }
        }
    }
    let (geo_json, geo_refused) = match &geometry {
        Ok((flags, checked)) => {
            let refuse = flags.iter().filter(|f| f.verdict == "refuse").count();
            text.push_str(&format!(
                "geometry: {checked} slots and stages checked, {} flags, {refuse} refused (tolerances {} px of place, {} of size, {} at the feet and the floor)\n",
                flags.len(),
                crate::theme_geometry::EDGE,
                crate::theme_geometry::SIZE,
                crate::theme_geometry::FEET
            ));
            // The same flag on several frames is one line.
            let mut lines: Vec<(String, String, Vec<String>)> = Vec::new();
            for f in flags {
                let what = format!(
                    "{}{}",
                    f.what,
                    if f.verdict == "refuse" {
                        " REFUSED"
                    } else {
                        ""
                    }
                );
                match lines.iter_mut().find(|l| l.0 == f.slot && l.1 == what) {
                    Some(l) => l.2.push(f.at.clone()),
                    None => lines.push((f.slot.clone(), what, vec![f.at.clone()])),
                }
            }
            for (slot, what, at) in lines {
                let at = if at.len() > 4 {
                    format!("{} frames ({}, ...)", at.len(), at[..3].join(", "))
                } else {
                    at.join(", ")
                };
                text.push_str(&format!("  {slot} {at}: {what}\n"));
            }
            (
                json!({"checked": checked, "flags": flags}),
                refuse > 0 && !args.allow_unreadable,
            )
        }
        Err(e) => {
            text.push_str(&format!("geometry: not checked ({e:#})\n"));
            (json!({"checked": 0, "why": format!("{e:#}")}), false)
        }
    };
    let refused = geo_refused || report.verdict == Verdict::Refuse && !args.allow_unreadable;
    Ok(Outcome {
        json: json!({
            "model": m.model.name,
            "layers": theme.describe(),
            "slots": slots.json,
            "readability": report,
            "geometry": geo_json,
            "style": {
                "reference": reference.as_ref().map(|r| r.theme.clone()),
                "measure": Deterministic.name(),
                "measures": measures,
                "failed": failed,
            },
        }),
        text: text.trim_end().to_owned(),
        exit: u8::from(refused || failed > 0),
    })
}

/// The geometry check (docs/theme-kit.md, "Gameplay geometry"), with the
/// lifted assets: the flags and the slots and stages checked.
fn geometry(
    m: &Model,
    dir: &Path,
    theme: &Resolved,
    bundle: &gp_interp::lifted::Bundle,
    assets: Option<&Path>,
    paths: &Paths,
) -> Result<(Vec<crate::theme_geometry::Flag>, usize)> {
    let adir = assets_dir(m, assets, paths)?;
    let (id, _, map_file) = crate::theme_kit::manifest(dir);
    let map_text = fs::read_to_string(map_file.unwrap_or_else(|| adir.join("assets.toml")))
        .context("no lifted assets; run gp template extract with your ROM")?;
    let map = gp_assets::AssetMap::parse(&map_text).map_err(anyhow::Error::msg)?;
    let (kit, _) = crate::theme_kit::kit_for(m, &id, dir)?;
    let local = crate::theme_kit::local_of(m, &kit, &adir, &map)?;
    let spec = gp_interp::compile::compile(m, &bundle.assets).map_err(anyhow::Error::msg)?;
    crate::theme_geometry::check(m, &kit, &local, theme, &adir, &map, &spec)
}

/// The originality check, added to a theme check's outcome.
pub(crate) fn originality(
    model: &Path,
    args: &ThemeArgs,
    assets: Option<&Path>,
    rom: Option<&Path>,
    paths: &Paths,
    rec: &mut RunRecorder,
    out: &mut Outcome,
) -> Result<()> {
    use crate::theme_original as o;
    let mut args = args.clone();
    if !args.any() {
        args.themes = true;
    }
    let (m, theme, _, bundle) = themed(model, &args, assets, paths, rec)?;
    let (_, dir) = read_model(model)?;
    let adir = assets_dir(&m, assets, paths)?;
    let (id, accepts, map_file) = crate::theme_kit::manifest(&dir);
    let map_text = fs::read_to_string(map_file.unwrap_or_else(|| adir.join("assets.toml")))?;
    let map = gp_assets::AssetMap::parse(&map_text).map_err(anyhow::Error::msg)?;
    let kit = crate::theme_kit::kit_of(&m, &id);
    let local = crate::theme_kit::local_of(&m, &kit, &adir, &map)?;
    let authored = fs::read_to_string(dir.join("template.toml"))
        .ok()
        .and_then(|t| t.parse::<toml::Table>().ok())
        .and_then(|t| {
            t.get("source")?
                .get("how")?
                .as_str()
                .map(|h| h == "authored")
        })
        .unwrap_or(false);
    let mut scores = o::art_scores(&m, &kit, &local, &theme, &adir, &map, authored)?;
    // Inputs that start the sound roles: the template's clips from power-on.
    let mut inputs = Vec::new();
    // gameprinter's games keep them in inputs/, game-printer's templates
    // in clips/.
    let mut files: Vec<PathBuf> = ["clips", "inputs"]
        .iter()
        .filter_map(|d| fs::read_dir(dir.join(d)).ok())
        .flat_map(|d| {
            d.filter_map(|e| e.ok().map(|e| e.path()))
                .collect::<Vec<_>>()
        })
        .collect();
    files.retain(|p| p.extension().is_some_and(|e| e == "presses"));
    files.sort();
    for f in files.iter().take(60) {
        if let Ok(text) = fs::read_to_string(f) {
            inputs.push(presses_frames(&text));
        }
    }
    let cues = o::original_cues(&bundle, &m, &inputs, (&dir, paths))?;
    scores.extend(o::sound_scores(&theme, &cues)?);
    // ROM bytes in the theme folders.
    let rom_bytes = match rom {
        Some(r) => Some(fs::read(r)?),
        None => std::env::var_os("GP_ROM_DIR").and_then(|d| {
            walk_files(Path::new(&d)).into_iter().find_map(|p| {
                let b = fs::read(&p).ok()?;
                (accepts.contains(&sha256_hex(&b))
                    || accepts.contains(&sha256_hex(b.get(16..).unwrap_or_default())))
                .then_some(b)
            })
        }),
    };
    let mut rom_hits = Vec::new();
    if let Some(r) = &rom_bytes {
        for l in &theme.layers {
            rom_hits.extend(o::rom_runs(&l.dir, r.get(16..).unwrap_or_default())?);
        }
    }
    let refused: Vec<&o::Score> = scores.iter().filter(|s| s.refused).collect();
    let judged = scores.iter().filter(|s| s.judged).count();
    let worst_art = scores
        .iter()
        .filter(|s| s.judged && s.shape.is_some())
        .map(|s| s.value)
        .fold(0.0, f64::max);
    let worst_shape = scores
        .iter()
        .filter(|s| s.judged)
        .filter_map(|s| s.shape)
        .fold(0.0, f64::max);
    let names_read = scores
        .iter()
        .filter(|s| s.what.ends_with(" text") && s.refused)
        .count();
    let worst_sound = scores
        .iter()
        .filter(|s| s.judged && s.what.starts_with("sound"))
        .map(|s| s.value)
        .fold(0.0, f64::max);
    out.text.push_str(&format!(
        "\noriginality: {} of {} measures judged, {} refused; art agreement at most {:.3} (refused at {}), shape at most {:.3} (refused at {}), both the best of shifts to {} px and the mirror; names read in titles and score displays: {}; melody at most {:.3} (refused at {}); ROM runs of {} bytes: {}",
        judged,
        scores.len(),
        refused.len(),
        worst_art,
        o::ART_REFUSE,
        worst_shape,
        o::SHAPE_REFUSE,
        o::SHIFT,
        names_read,
        worst_sound,
        o::MELODY_REFUSE,
        o::ROM_RUN,
        if rom_bytes.is_none() { "not checked (no ROM)".to_owned() } else { rom_hits.len().to_string() }
    ));
    for s in &scores {
        out.text.push_str(&format!(
            "\n  {} {:.3}{}{}{}",
            s.what,
            s.value,
            s.shape
                .map(|v| format!(" shape {v:.3}"))
                .unwrap_or_default(),
            if s.how.is_empty() {
                String::new()
            } else {
                format!(" ({})", s.how.chars().take(100).collect::<String>())
            },
            if s.refused {
                " REFUSED"
            } else if !s.judged {
                " (not judged)"
            } else {
                ""
            }
        ));
    }
    for h in &rom_hits {
        out.text.push_str(&format!("\n  ROM bytes in {h}"));
    }
    out.json["originality"] = json!({
        "art_refuse": o::ART_REFUSE,
        "shape_refuse": o::SHAPE_REFUSE,
        "shift": o::SHIFT,
        "art_min_pixels": o::ART_MIN_PIXELS,
        "melody_refuse": o::MELODY_REFUSE,
        "melody_min_steps": o::MELODY_MIN_STEPS,
        "rom_run": o::ROM_RUN,
        "scores": scores,
        "rom_files": rom_hits,
    });
    if !refused.is_empty() || !rom_hits.is_empty() {
        out.exit = 1;
    }
    Ok(())
}

fn walk_files(d: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = fs::read_dir(d) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk_files(&p));
            } else {
                out.push(p);
            }
        }
    }
    out
}

/// A `.presses` file's frames: spans of buttons held, from power-on.
pub(crate) fn presses_frames(text: &str) -> Vec<gp_runtime::InputFrame> {
    use gp_evidence::input_log::button as b;
    let mut frames = 0usize;
    let mut pads = Vec::new();
    let mut spans = Vec::new();
    for l in text.lines().skip(1) {
        let l = l.trim();
        if let Some(n) = l.strip_prefix("frames ") {
            frames = n.trim().parse().unwrap_or(0);
            continue;
        }
        let Some((btn, r)) = l.split_once('@') else {
            continue;
        };
        let Some((a, z)) = r.split_once('-') else {
            continue;
        };
        let mut bits = 0u8;
        for k in btn.split('+') {
            bits |= match k {
                "a" => b::A,
                "b" => b::B,
                "select" => b::SELECT,
                "start" => b::START,
                "up" => b::UP,
                "down" => b::DOWN,
                "left" => b::LEFT,
                "right" => b::RIGHT,
                _ => 0,
            };
        }
        spans.push((
            bits,
            a.parse::<usize>().unwrap_or(0),
            z.parse::<usize>().unwrap_or(0),
        ));
    }
    pads.resize(frames, 0u8);
    for (bits, a, z) in spans {
        for p in pads.iter_mut().take(z + 1).skip(a) {
            *p |= bits;
        }
    }
    gp_explore::presses::inputs_of(&pads)
}

/// The paper scheme: colors by role.
fn paper() -> Scheme {
    let sh = |b: [u8; 3], l: [u8; 3], d: [u8; 3]| Shades {
        base: Rgb(b),
        light: Rgb(l),
        dark: Rgb(d),
    };
    let roles = [
        (
            "player",
            sh([0x5c, 0xa8, 0x4e], [0x9c, 0xd6, 0x7e], [0x2f, 0x5e, 0x2a]),
        ),
        (
            "enemy",
            sh([0xd0, 0x5a, 0x3c], [0xee, 0x9a, 0x76], [0x7a, 0x2e, 0x1e]),
        ),
        (
            "boss",
            sh([0x9a, 0x3c, 0x8a], [0xc8, 0x7c, 0xb8], [0x52, 0x1e, 0x4a]),
        ),
        (
            "hazard",
            sh([0xe8, 0xa0, 0x20], [0xf6, 0xd0, 0x6a], [0x8a, 0x5a, 0x0e]),
        ),
        (
            "projectile",
            sh([0xe8, 0xa0, 0x20], [0xf6, 0xd0, 0x6a], [0x8a, 0x5a, 0x0e]),
        ),
        (
            "collectible",
            sh([0xf2, 0xc8, 0x3a], [0xfa, 0xe8, 0x96], [0x9a, 0x76, 0x14]),
        ),
        (
            "power-up",
            sh([0xe2, 0x4e, 0x86], [0xf2, 0x98, 0xb8], [0x86, 0x22, 0x4c]),
        ),
        (
            "sky",
            sh([0xe9, 0xe2, 0xd0], [0xf6, 0xf1, 0xe4], [0xc9, 0xc0, 0xaa]),
        ),
        (
            "background",
            sh([0xd8, 0xd0, 0xbc], [0xea, 0xe4, 0xd4], [0xb4, 0xaa, 0x92]),
        ),
        (
            "terrain",
            sh([0x8e, 0x6c, 0x4a], [0xb8, 0x9a, 0x6e], [0x5a, 0x42, 0x2c]),
        ),
        (
            "platform",
            sh([0x8e, 0x6c, 0x4a], [0xb8, 0x9a, 0x6e], [0x5a, 0x42, 0x2c]),
        ),
        (
            "water",
            sh([0x6a, 0x9e, 0xc2], [0xa4, 0xc8, 0xe0], [0x3a, 0x62, 0x82]),
        ),
        (
            "goal",
            sh([0x4a, 0x6e, 0xb8], [0x8a, 0xa6, 0xdc], [0x26, 0x3c, 0x6e]),
        ),
    ];
    Scheme {
        roles: roles.iter().map(|(r, s)| ((*r).to_owned(), *s)).collect(),
        default: sh([0xb0, 0xa8, 0x98], [0xd4, 0xce, 0xc2], [0x6e, 0x66, 0x5a]),
        ink: Rgb([0x2a, 0x22, 0x1c]),
    }
}

/// The paper theme of a game drawn from tiles (theme_paper): the kit and
/// its local part from the lifted assets, the levels' boxes from the
/// compiled spec.
#[allow(clippy::too_many_arguments)]
fn paint_tiled(
    m: &Model,
    model: &Path,
    out: &Path,
    generator: &str,
    seed: u32,
    logo: &str,
    credit: &str,
    paths: &Paths,
    _rec: &mut RunRecorder,
) -> Result<crate::theme_paper::Out> {
    let (_, dir) = read_model(model)?;
    let source = m
        .model
        .source
        .clone()
        .context("the model names no source")?;
    let adir = paths.home.join("work").join("assets").join(&source);
    if !adir.join("assets.toml").is_file() {
        bail!("no lifted assets in {}", adir.display());
    }
    let bundle = crate::theme_run::load_bundle(model, &adir)?;
    let spec = gp_interp::compile::compile(m, &bundle.assets).map_err(anyhow::Error::msg)?;
    let (id, _, map_file) = crate::theme_kit::manifest(&dir);
    let map_text = fs::read_to_string(map_file.unwrap_or_else(|| adir.join("assets.toml")))
        .context("reading the asset map")?;
    let map = gp_assets::AssetMap::parse(&map_text).map_err(anyhow::Error::msg)?;
    let kit = crate::theme_kit::kit_of(m, &id);
    let local = crate::theme_kit::local_of(m, &kit, &adir, &map)?;
    crate::theme_paper::paint_tiles(m, &kit, &local, &spec, out, generator, seed, logo, credit)
}

#[allow(clippy::too_many_arguments)]
fn paint(
    model: &Path,
    out: &Path,
    id: &str,
    title: &str,
    seed: u32,
    logo: &str,
    credit: &str,
    also_for: &[String],
    force: bool,
    paths: &Paths,
    rec: &mut RunRecorder,
) -> Result<Outcome> {
    let (m, _) = read_model(model)?;
    if !gp_theme::format::is_name(id) {
        bail!("`{id}` isn't a theme id: lowercase letters, digits, - and _");
    }
    let mut for_models = vec![m.model.name.clone()];
    for n in also_for {
        if !gp_model::path::is_name(n) {
            bail!("--for `{n}` isn't a model name (a model's `model.name`)");
        }
        if !for_models.contains(n) {
            for_models.push(n.clone());
        }
    }
    if out.exists() && !force {
        bail!("{} exists; pass --force to write over it", out.display());
    }
    fs::create_dir_all(out).with_context(|| format!("creating {}", out.display()))?;
    let scheme = paper();
    let generator = format!("gp theme paint --id {id} --seed {seed}");
    let mut restyles = Vec::new();
    let write = |file: &str, img: &Rgba, what: &str| -> Result<String> {
        let text = gp_theme::pix::write(img, &format!("{what}, painted by {generator} (CC0-1.0)"))
            .map_err(anyhow::Error::msg)?;
        fs::write(out.join(file), &text).with_context(|| format!("writing {file}"))?;
        Ok(sha256_hex(text.as_bytes()))
    };
    // A game drawn from tiles gets its tiles, layouts and sounds painted
    // from its kit; one that isn't (or whose lift isn't here) a sprite per
    // entity role.
    let tiled = m
        .assets
        .values()
        .any(|s| s.kind == gp_model::model::AssetKind::Tiles);
    let mut notes = Vec::new();
    let tile_out = if tiled {
        match paint_tiled(&m, model, out, &generator, seed, logo, credit, paths, rec) {
            Ok(o) => Some(o),
            Err(e) => {
                notes.push(format!("painted sprites by role instead of tiles: {e:#}"));
                None
            }
        }
    } else {
        None
    };
    // A sprite per entity role, the size of the largest drawn sprite of the
    // role (or the entity's size, for a sprite drawn from rows).
    let mut sizes: BTreeMap<String, [u32; 2]> = BTreeMap::new();
    for e in m
        .entities
        .values()
        .filter(|_| tile_out.as_ref().is_none_or(|o| o.objects))
    {
        let Some(s) = &e.core.sprite else { continue };
        let size = if s.frame.is_some() || s.tiles.is_empty() {
            e.core.size.map(|v| (v.raw().max(0) >> 16) as u32)
        } else {
            let cols = s.width.max(1);
            [cols * 8, (s.tiles.len() as u32).div_ceil(cols) * 8]
        };
        let slot = sizes.entry(e.core.role.clone()).or_insert(size);
        *slot = [slot[0].max(size[0]), slot[1].max(size[1])];
    }
    for (role, [w, h]) in &sizes {
        let file = format!("{role}.pix");
        let img = gp_theme::paint::sprite(role, *w, *h, &scheme, seed);
        let sha256 = write(&file, &img, &format!("{role} sprite, {w} by {h}"))?;
        restyles.push(Restyle {
            target: Some(role.clone()),
            slot: None,
            entry: None,
            file,
            origin: "generated".into(),
            license: "CC0-1.0".into(),
            sha256,
            generator: Some(generator.clone()),
            author: None,
            note: None,
        });
    }
    // A cell per item role of each tileset.
    for (slot, s) in &m.assets {
        if s.kind != gp_model::model::AssetKind::Metatiles {
            continue;
        }
        let mut roles: Vec<&String> = s.item_roles.iter().collect();
        roles.sort();
        roles.dedup();
        for role in roles {
            let file = format!("{slot}-{role}.pix");
            let img = gp_theme::paint::cell(role, &scheme, seed);
            let sha256 = write(&file, &img, &format!("{role} cell of {slot}"))?;
            restyles.push(Restyle {
                target: Some(role.clone()),
                slot: Some(slot.clone()),
                entry: None,
                file,
                origin: "generated".into(),
                license: "CC0-1.0".into(),
                sha256,
                generator: Some(generator.clone()),
                author: None,
                note: None,
            });
        }
    }
    let (palette, sound, style_palette) = match tile_out {
        Some(o) => {
            restyles.extend(o.restyles);
            notes.extend(o.notes);
            (o.palette, o.sound, crate::theme_paper::paper_palette())
        }
        None => (
            Vec::new(),
            Vec::new(),
            scheme.colors().iter().map(Rgb::to_string).collect(),
        ),
    };
    let theme = Theme {
        format: gp_theme::FORMAT_VERSION.into(),
        id: id.into(),
        title: title.into(),
        description: Some(format!(
            "Paper cutouts in place of {}'s art, painted from its roles",
            m.model.title
        )),
        author: None,
        license: "CC0-1.0".into(),
        for_models: for_models.clone(),
        palette,
        effect: Vec::new(),
        restyle: restyles,
        audio: Vec::new(),
        sound,
        style: Some(StyleGuide {
            palette: style_palette,
            max_palette_distance: Some(4.0),
            edge_density: Some([0.1, 0.8]),
            size_tolerance: Some(0.35),
        }),
    };
    let also: String = for_models[1..]
        .iter()
        .map(|n| format!(" --for {n}"))
        .collect();
    let text = format!(
        "# Painted by {generator}{also} from {}'s roles (docs/formats/theme.md).\n{}",
        m.model.name,
        theme.to_text()
    );
    fs::write(out.join(gp_theme::format::THEME_FILE), &text).context("writing theme.toml")?;
    let problems = theme.check(out);
    if !problems.is_empty() {
        bail!("the painted theme doesn't check: {problems:?}");
    }
    Ok(Outcome::ok(
        json!({ "dir": out, "theme": id, "restyles": theme.restyle.len(), "sounds": theme.sound.len(), "notes": notes }),
        format!(
            "painted {} restyles and {} sounds for {} into {}{}",
            theme.restyle.len(),
            theme.sound.len(),
            for_models.join(" and "),
            out.display(),
            notes
                .iter()
                .map(|n| format!("\nnote: {n}"))
                .collect::<String>()
        ),
    ))
}

/// A sprite picture and whether it mirrors.
type Pic = Option<(Rgba, bool)>;

/// Draws an interpreter's world with themed art, on the CPU. It reads the
/// world and never writes it.
pub(crate) struct Renderer {
    levels: BTreeMap<String, (Rgba, [u8; 3])>,
    kinds: Vec<(Pic, Vec<Pic>)>,
    overlay: Option<Rgba>,
    /// The presentation the theme's particles are in.
    present: gp_present::Present,
    clear: [u8; 3],
    pub view: [u32; 2],
}

impl Renderer {
    pub(crate) fn new(m: &Model, art: &Art, spec: &gp_sim::Spec) -> Result<Self> {
        let decode =
            |p: &gp_look::present::Picture| Rgba::from_png(&p.png).map_err(anyhow::Error::msg);
        let mut levels = BTreeMap::new();
        for (n, (p, clear)) in &art.levels {
            levels.insert(n.clone(), (decode(p)?, *clear));
        }
        let pic = |p: &Option<gp_look::present::SpritePic>| -> Result<Pic> {
            p.as_ref().map(|(p, f)| Ok((decode(p)?, *f))).transpose()
        };
        let mut kinds = Vec::new();
        for k in &spec.kinds {
            let e = art.sprites.get(&k.name).cloned().unwrap_or_default();
            kinds.push((
                pic(&e.base)?,
                e.states.iter().map(&pic).collect::<Result<_>>()?,
            ));
        }
        Ok(Self {
            levels,
            kinds,
            overlay: art.theme.overlay.as_ref().map(decode).transpose()?,
            present: art.present.clone(),
            clear: art.clear,
            view: m
                .cameras
                .values()
                .next()
                .map(|c| c.size)
                .unwrap_or([256, 240]),
        })
    }

    /// The frame the world shows now.
    pub(crate) fn frame(&self, spec: &gp_sim::Spec, w: &gp_sim::World) -> Rgba {
        let px = |raw: i64| raw >> 16;
        let view = self.view;
        let level = &spec.levels[w.level].name;
        let (img, clear) = match self.levels.get(level) {
            Some((i, c)) => (Some(i), *c),
            None => (None, self.clear),
        };
        let [cx, cy] = w.cameras.first().copied().unwrap_or_default();
        let camera = [px(cx.raw()), px(cy.raw())];
        let mut sprites = Vec::new();
        for b in w.bodies.iter().filter(|b| b.active()) {
            let Some((base, states)) = self.kinds.get(b.kind) else {
                continue;
            };
            let Some((image, flip)) = states
                .get(b.state)
                .and_then(Option::as_ref)
                .or(base.as_ref())
            else {
                continue;
            };
            // Sprites stand on the body's bottom edge, as the generated
            // game draws them.
            let h = px(spec.kinds[b.kind].size[1].raw());
            sprites.push(Placed {
                image,
                x: px(b.x.raw()),
                y: px(b.y.raw()) + h - i64::from(image.height),
                flip: b.facing_left && *flip,
            });
        }
        let win = gp_present::view::Window {
            x: camera[0],
            y: camera[1],
            ..Default::default()
        };
        let dots = gp_present::particles::drawn(&self.present, spec, w, camera, &win);
        gp_theme::compose::frame(&Scene {
            view,
            clear,
            level: img,
            camera,
            sprites,
            dots,
            overlay: self.overlay.as_ref(),
        })
    }
}

/// The game as the generated game and the web preview draw it: the
/// presentation's animator and scene (gp_present) with the themed
/// pictures, so the title, the HUD, every clip and effect show, then the
/// theme's particles and overlay. It reads the world and never writes it.
pub(crate) struct Shown {
    present: gp_present::Present,
    pics: Vec<Option<gp_present::raster::Image>>,
    anim: gp_present::Animator,
}

impl Shown {
    pub(crate) fn new(art: &Art) -> Result<Self> {
        let by_file: BTreeMap<&str, &[u8]> = art
            .pictures
            .iter()
            .map(|p| (p.file.as_str(), p.png.as_slice()))
            .collect();
        let pics = art
            .present
            .pictures
            .iter()
            .map(|p| {
                by_file
                    .get(p.file.as_str())
                    .map(|b| {
                        Rgba::from_png(b).map(|i| gp_present::raster::Image {
                            w: i.width,
                            h: i.height,
                            px: i.pixels,
                        })
                    })
                    .transpose()
                    .map_err(anyhow::Error::msg)
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            present: art.present.clone(),
            pics,
            anim: gp_present::Animator::new(),
        })
    }

    /// The visible part's size.
    fn size(&self) -> [u32; 2] {
        let v = self.present.screen.visible();
        [v[2], v[3]]
    }

    pub(crate) fn step(&mut self, rt: &crate::theme_run::Run, events: &[gp_sim::Event]) {
        self.anim.step(&self.present, rt.spec(), rt.world());
        if !events.is_empty() {
            self.anim
                .fired(&self.present, rt.spec(), rt.world(), events);
        }
    }

    pub(crate) fn frame(&self, r: &Renderer, rt: &crate::theme_run::Run) -> Rgba {
        let (spec, w) = (rt.spec(), rt.world());
        let scene = self.anim.scene(&self.present, spec, w);
        let f = gp_present::raster::draw(&self.present, w, &self.pics, &scene, &[], &[]);
        let [vl, vt, vw, vh] = f.visible;
        let mut out = Rgba::new(vw, vh);
        for y in 0..vh {
            for x in 0..vw {
                let c = f.rgb[((y + vt) * f.w + x + vl) as usize];
                out.set(x, y, [c[0], c[1], c[2], 255]);
            }
        }
        // Particles and the overlay, as the theme draws them.
        if r.overlay.is_some() || !self.present.emitters.is_empty() {
            let win =
                gp_present::view::window(&self.present.screen, scene.camera, None, None, false);
            let dots = gp_present::particles::drawn(&self.present, spec, w, scene.camera, &win);
            gp_theme::compose::frame(&Scene {
                view: [vw, vh],
                clear: [0, 0, 0],
                level: Some(&out),
                camera: [0, 0],
                sprites: Vec::new(),
                dots,
                overlay: r.overlay.as_ref(),
            })
        } else {
            out
        }
    }
}

/// An arcade model's frames as the screen measure draws them
/// (gp_cli_kit::screen::model_frame): its levels' board art and the bodies that
/// are the board's sprites drawn by the board's own drawing, the rest by
/// their pictures, placed as the board places them.
struct BoardVideo {
    art: std::sync::Arc<gp_cli_kit::screen::Art>,
    anim: gp_present::Animator,
    /// The board's one-frame sprite lag over the frames drawn.
    lag: gp_look::board::SpriteLag,
}

impl BoardVideo {
    fn new(art: std::sync::Arc<gp_cli_kit::screen::Art>) -> Self {
        Self {
            art,
            anim: gp_present::Animator::new(),
            lag: gp_look::board::SpriteLag::default(),
        }
    }

    /// The size of its pictures: the first one's visible part.
    fn size(&self, rt: &crate::theme_run::Run) -> [u32; 2] {
        let f = gp_cli_kit::screen::model_frame(&self.art, &self.anim, rt.model());
        [f.visible[2], f.visible[3]]
    }

    fn step(&mut self, rt: &crate::theme_run::Run, events: &[gp_sim::Event]) {
        let present = &self.art.present;
        self.anim.step(present, rt.spec(), rt.world());
        if !events.is_empty() {
            self.anim.fired(present, rt.spec(), rt.world(), events);
        }
    }

    /// The model's picture now, its visible part cut or filled with black
    /// to `size`; its sprites a frame late, as the board's.
    fn frame(&mut self, rt: &crate::theme_run::Run, size: [u32; 2]) -> Rgba {
        let f = gp_cli_kit::screen::model_frame_lagged(
            &self.art,
            &self.anim,
            rt.model(),
            &mut self.lag,
        );
        frame_rgba(&f, size)
    }
}

/// A drawn frame's visible part as a `size` picture, cut or filled with
/// black where the two differ.
fn frame_rgba(f: &gp_present::raster::Frame, size: [u32; 2]) -> Rgba {
    let [vl, vt, vw, vh] = f.visible;
    let mut out = Rgba::new(size[0], size[1]);
    for y in 0..size[1] {
        for x in 0..size[0] {
            let c = if x < vw && y < vh {
                f.rgb[((y + vt) * f.w + x + vl) as usize]
            } else {
                [0; 3]
            };
            out.set(x, y, [c[0], c[1], c[2], 255]);
        }
    }
    out
}

/// A frame's pixels as RGB, each repeated `s` times both ways.
fn scaled_rgb(frame: &Rgba, s: usize, out: &mut Vec<u8>) {
    let (vw, vh) = (frame.width as usize, frame.height as usize);
    out.clear();
    for y in 0..vh {
        let start = out.len();
        for x in 0..vw {
            let p = frame.pixels[y * vw + x];
            for _ in 0..s {
                out.extend_from_slice(&p[..3]);
            }
        }
        let row = out[start..].to_vec();
        for _ in 1..s {
            out.extend_from_slice(&row);
        }
    }
}

/// A world's state hash as a frame hash, as `gp interp run` hashes it.
pub(crate) fn frame_hash(rt: &crate::theme_run::Run) -> FrameHash {
    rt.frame_hash()
}

/// The model's sound roles' cues and a player holding the stack's sound
/// for each (`gp_look::sound::role_files`, as the generator writes
/// them), keeping a log of each cue. A large-art look's own sound
/// (`look`, its folder) goes over the stack's, as the page hands it to
/// the module: `sound/roles/ROLE.wav`, and a role's further takes
/// `sound/takes/ROLE.N.wav`. A look that keeps the game's own sound
/// (`own_sound`) gives none.
fn role_player(
    m: &Model,
    spec: &gp_sim::Spec,
    theme: &Resolved,
    look: Option<&Path>,
) -> Result<(gp_present::sound::Cues, gp_present::sound::RolePlayer)> {
    let mut notes = Vec::new();
    let snd = m.present.as_ref().and_then(|p| p.sound.as_ref());
    let cues = gp_present::sound::Cues {
        roles: snd
            .map(|s| gp_look::sound::role_cues(s, spec, &mut notes))
            .unwrap_or_default(),
        silent: snd
            .map(|s| gp_look::sound::silent_cues(s, spec, &mut notes))
            .unwrap_or_default(),
        ..Default::default()
    };
    let mut player = gp_present::sound::RolePlayer::new(&cues);
    player.keep_log = true;
    for (role, wav) in gp_look::sound::role_files(&cues, theme, &mut notes) {
        let s = gp_present::sound::read_wav(&wav).map_err(anyhow::Error::msg)?;
        player.set(&cues, &role, s);
    }
    let own_sound = |d: &Path| {
        fs::read_to_string(d.join(gp_present::looks::LOOK_FILE))
            .ok()
            .and_then(|t| gp_present::looks::Look::read(&t).ok())
            .is_some_and(|l| l.own_sound)
    };
    if let Some(d) = look.filter(|d| !own_sound(d)) {
        let read = |f: &Path| -> Result<Vec<i16>> {
            let b = fs::read(f).with_context(|| format!("reading {}", f.display()))?;
            gp_present::sound::read_wav(&b).map_err(|e| anyhow::anyhow!("{}: {e}", f.display()))
        };
        for r in &cues.roles {
            let f = d.join(gp_look::sound::role_path(&r.name));
            if f.is_file() {
                player.set(&cues, &r.name, read(&f)?);
            }
        }
        for e in fs::read_dir(d.join("sound/takes"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = e.file_name().to_string_lossy().into_owned();
            let take = name.strip_suffix(".wav").and_then(|n| n.rsplit_once('.'));
            if let Some((role, k)) = take
                && let Some(k) = k.parse::<u32>().ok().filter(|k| *k >= 2)
                && cues.roles.iter().any(|r| r.name == role)
            {
                player.set_take(&cues, role, k, read(&e.path())?);
            }
        }
    }
    for n in notes {
        eprintln!("warning: sound: {n}");
    }
    Ok((cues, player))
}

#[allow(clippy::too_many_arguments)]
fn video(
    model: &Path,
    input: &InputArgs,
    args: &ThemeArgs,
    assets: Option<&Path>,
    module: Option<&Path>,
    out: &Path,
    scale: u8,
    force: bool,
    wav: Option<&Path>,
    paths: &Paths,
    rec: &mut RunRecorder,
) -> Result<Outcome> {
    let out = std::path::absolute(out).with_context(|| format!("resolving {}", out.display()))?;
    if let Some(repo) = gp_evidence::paths::enclosing_git_work_tree(&out) {
        bail!(
            "{} is inside the git work tree at {}; videos stay outside any repo",
            out.display(),
            repo.display()
        );
    }
    if out.exists() && !force {
        bail!(
            "{} already exists; pass --force to replace it",
            out.display()
        );
    }
    // A large-art theme (look.txt and art.txt) is drawn as the page draws
    // it, over the rest of the stack.
    let mut args = args.clone();
    let looks: Vec<PathBuf> = args
        .theme_dirs
        .iter()
        .filter_map(|d| gp_look::shown::look_dir(d))
        .collect();
    args.theme_dirs
        .retain(|d| gp_look::shown::look_dir(d).is_none());
    let args = &args;
    if looks.len() > 1 {
        bail!("a video is drawn in one large-art theme; give one --theme with a look.txt");
    }
    let (m, theme, art, mut bundle) = themed(model, args, assets, paths, rec)?;
    let report = readable(&art, &theme, args.allow_unreadable)?;
    let (log, level) = input.read_run(paths)?;
    if let Some(l) = &level {
        let at = gp_interp::baseline::at_level(&m, l).map_err(anyhow::Error::msg)?;
        bundle = gp_interp::Bundle::new(&at, bundle.assets);
    }
    let mut rt = crate::theme_run::Run::open_with(&bundle, &read_model(model)?.1, paths, module)?;
    // A video of a model without its hooks would show another game.
    if !rt.not_run.is_empty() {
        bail!(
            "{}'s hooks {} run only in its game's module, and none was found: name it with --module (gp game build makes it)",
            m.model.name,
            rt.not_run.join(", ")
        );
    }
    // An arcade model with board art is drawn as the screen measure draws
    // it: the board's own pictures, which a theme stack doesn't hold.
    let mut board = if gp_look::board::names_board(&m) {
        if !theme.layers.is_empty() || !looks.is_empty() {
            bail!(
                "{} is drawn with its arcade board's own art, and a theme over board art isn't drawn yet: leave out --theme, --stack and --themes",
                m.model.name
            );
        }
        let adir = assets_dir(&m, assets, paths)?;
        let units = gp_interp::mapping::board_units_in(&read_model(model)?.1)
            .map_err(anyhow::Error::msg)?;
        Some(BoardVideo::new(gp_cli_kit::screen::art(
            &m,
            rt.spec(),
            &adir,
            units,
        )?))
    } else {
        None
    };
    let renderer = Renderer::new(&m, &art, rt.spec())?;
    let mut shown = Shown::new(&art)?;
    let mut s = usize::from(scale);
    // A look has pixels of its own between the game's: it is painted at
    // the scale asked for, not painted small and repeated.
    let mut look = match looks.first() {
        Some(d) => {
            let regions =
                gp_web_lift::regions(&read_model(model)?.1).map_err(anyhow::Error::msg)?;
            let [w, h] = shown.size();
            let most = w.max(h) * u32::from(scale);
            let l = gp_look::shown::LookShown::open(d, &art, &regions, most)
                .map_err(anyhow::Error::msg)?;
            s = 1;
            Some(l)
        }
        None => None,
    };
    let [vw, vh] = match (&board, &look) {
        (Some(b), _) => b.size(&rt),
        (None, Some(l)) => l.size(),
        (None, None) => shown.size(),
    }
    .map(|v| v as usize);
    let frames = gp_cli_kit::frames::frames(&log);
    if let Some(d) = out.parent() {
        fs::create_dir_all(d).with_context(|| format!("creating {}", d.display()))?;
    }
    let file = fs::File::create(&out).with_context(|| format!("writing {}", out.display()))?;
    let fps = m.model.frame_rate.num as f64 / m.model.frame_rate.den.max(1) as f64;
    let mut apng = crate::theme_apng::Apng::new(
        BufWriter::new(file),
        vw * s,
        vh * s,
        u32::try_from(frames.len()).context("too many frames")?,
        (1000, (fps * 1000.0).round() as u16),
    )?;
    let mut hashes = vec![frame_hash(&rt)];
    let mut rgb = Vec::with_capacity(vw * vh * 3 * s * s);
    // The stack's sound per role, played on its cues as every runtime
    // plays it.
    let mut sound = match wav {
        Some(_) => Some(role_player(
            &m,
            rt.spec(),
            &theme,
            looks.first().map(PathBuf::as_path),
        )?),
        None => None,
    };
    let mut samples: Vec<i16> = Vec::new();
    shown.step(&rt, &[]);
    if let Some(b) = &mut board {
        b.step(&rt, &[]);
    }
    for f in &frames {
        let (events, _) = rt.advance(f).map_err(anyhow::Error::msg)?;
        hashes.push(frame_hash(&rt));
        if let Some((cues, player)) = &mut sound {
            samples.extend(player.frame(cues, rt.world(), gp_present::sound::ROLE_FRAME));
        }
        let frame = match (&mut board, &mut look) {
            (Some(b), _) => {
                b.step(&rt, &events);
                b.frame(&rt, [vw as u32, vh as u32])
            }
            (None, Some(l)) => {
                l.step(rt.spec(), rt.world(), &events);
                l.frame(rt.spec(), rt.world())
            }
            (None, None) => {
                shown.step(&rt, &events);
                shown.frame(&renderer, &rt)
            }
        };
        scaled_rgb(&frame, s, &mut rgb);
        apng.frame(&rgb)?;
    }
    apng.finish()?;
    let digest = Hash::of(&frame_hashes::encode(&hashes));
    let bytes = fs::metadata(&out)?.len();
    rec.output("video", out.display().to_string(), Some(bytes));
    let mut cue_lines = String::new();
    let mut cues_json = Vec::new();
    if let (Some(w), Some((_, player))) = (wav, &sound) {
        fs::write(
            w,
            gp_theme::tune::wav(&samples, gp_present::sound::ROLE_RATE),
        )
        .with_context(|| format!("writing {}", w.display()))?;
        rec.output("wav", w.display().to_string(), None);
        let held: Vec<&str> = sound.iter().flat_map(|(c, p)| p.roles(c)).collect();
        cue_lines = format!(
            "wrote {:.1} s of sound per role to {} ({}); cues by frame:\n",
            samples.len() as f64 / f64::from(gp_present::sound::ROLE_RATE),
            w.display(),
            match held.len() {
                0 => "no role has a sound, so it is silent".to_owned(),
                _ => format!("the sound of {}", held.join(", ")),
            }
        );
        for (frame, role, _) in &player.log {
            cue_lines.push_str(&format!("  {frame} {role}\n"));
            cues_json.push(json!([frame, role]));
        }
    }
    let mut text = format!(
        "wrote {} frames of {} to {} with {} theme layers\ndigest {digest}\n",
        frames.len(),
        m.model.name,
        out.display(),
        theme.layers.len()
    );
    text.push_str(&cue_lines);
    if let Some(r) = &report {
        text.push_str(&r.text());
    }
    Ok(Outcome::ok(
        json!({
            "model": m.model.name,
            "out": out,
            "frames": frames.len(),
            "bytes": bytes,
            "digest": digest,
            "cues": cues_json,
            "layers": theme.describe(),
            "readability": report,
        }),
        text.trim_end().to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The authored game in `dir` with its pictures lifted into `assets`,
    /// as `gp template build` writes them: no ROM.
    fn authored(dir: &Path, assets: &Path) {
        let built = gp_assets::authored::Authored::load(dir)
            .unwrap()
            .build()
            .unwrap();
        let map = gp_assets::AssetMap::parse(&built.map_text).unwrap();
        let (files, _) = gp_assets::lift(&built.image, &map, &built.map_text).unwrap();
        for f in &files {
            fs::write(assets.join(&f.name), &f.bytes).unwrap();
        }
    }

    /// `gp theme video --baseline` plays a game's own baseline, from the
    /// level it names (GitHub issue 387): its digest is the baseline's.
    #[test]
    fn a_video_plays_a_games_own_baseline() {
        let game = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/badge-in");
        let d = tempfile::tempdir().unwrap();
        let paths = crate::test_paths(&d.path().join("home"));
        let assets = d.path().join("assets");
        fs::create_dir_all(&assets).unwrap();
        authored(&game, &assets);
        let file = game.join("baselines/hot_desks.toml");
        let want = gp_interp::baseline::ModelBaseline::load(&file).unwrap();
        let input = InputArgs {
            input: None,
            baseline: Some(file),
            recording: None,
        };
        let out = d.path().join("run.png");
        let said = video(
            &game,
            &input,
            &ThemeArgs::default(),
            Some(&assets),
            None,
            &out,
            1,
            false,
            None,
            &paths,
            &mut RunRecorder,
        )
        .unwrap();
        assert_eq!(said.json["digest"], want.digest, "{}", said.json);
        assert!(out.is_file());
    }

    /// A large-art theme named with --theme is drawn, its view with a camera
    /// too, `--scale` pixels to a game pixel (GitHub issue 369).
    #[test]
    fn a_video_is_drawn_in_a_large_art_theme() {
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../gp-exts/scratch/glide");
        let d = tempfile::tempdir().unwrap();
        let paths = crate::test_paths(&d.path().join("home"));
        // The game with a song that follows a counter of its frames.
        let game = d.path().join("glide");
        fs::create_dir_all(&game).unwrap();
        for e in fs::read_dir(&from).unwrap().flatten() {
            if e.path().is_file() {
                fs::copy(e.path(), game.join(e.file_name())).unwrap();
            }
        }
        let model = fs::read_to_string(game.join("model.toml")).unwrap();
        fs::write(
            game.join("model.toml"),
            format!(
                "{model}\n[counters.song]\ndescription = \"The frames the game has played\"\n\n[counters.song.time_of]\nmachine = \"game\"\n\n[[present.sound.roles]]\nname = \"song\"\nkind = \"music\"\ncounter = \"song\"\nheld = true\nfollows = true\ndescription = \"A song that follows the counter\"\n"
            ),
        )
        .unwrap();
        let (assets, look) = (d.path().join("assets"), d.path().join("flight/theme"));
        fs::create_dir_all(&assets).unwrap();
        fs::create_dir_all(look.join("art")).unwrap();
        fs::create_dir_all(look.join("sound/roles")).unwrap();
        authored(&game, &assets);
        // The look's own sound of that role: a steady loud tone.
        let tone: Vec<i16> = (0..gp_present::sound::ROLE_RATE)
            .map(|k| if k % 40 < 20 { 12_000 } else { -12_000 })
            .collect();
        fs::write(
            look.join("sound/roles/song.wav"),
            gp_theme::tune::wav(&tone, gp_present::sound::ROLE_RATE),
        )
        .unwrap();
        fs::write(
            look.join("look.txt"),
            "gp-look 1\nid flight\ntitle Flight\nart art.txt\n",
        )
        .unwrap();
        fs::copy(game.join("flight.txt"), look.join("art.txt")).unwrap();
        const FIELD: [u8; 4] = [60, 150, 70, 255];
        let mut field = Rgba::new(16, 16);
        field.pixels.fill(FIELD);
        fs::write(look.join("art/field.png"), field.png()).unwrap();
        let log = d.path().join("run.input");
        let frames = gp_evidence::input_log::generate(5, &[]).unwrap();
        fs::write(&log, frames.to_text()).unwrap();
        let input = InputArgs {
            input: Some(log),
            baseline: None,
            recording: None,
        };
        let theme = ThemeArgs {
            theme_dirs: vec![d.path().join("flight")],
            ..ThemeArgs::default()
        };
        let (out, wav) = (d.path().join("run.png"), d.path().join("run.wav"));
        let said = video(
            &game,
            &input,
            &theme,
            Some(&assets),
            None,
            &out,
            2,
            false,
            Some(&wav),
            &paths,
            &mut RunRecorder,
        )
        .unwrap();
        let p = Rgba::from_png(&fs::read(&out).unwrap()).unwrap();
        assert_eq!((p.width, p.height), (512, 480));
        assert_eq!(p.get(4, 475), FIELD);
        // The wav is the look's sound of the role, following its counter
        // (GitHub issue 467).
        let heard = gp_present::sound::read_wav(&fs::read(&wav).unwrap()).unwrap();
        let loud = heard.iter().filter(|v| v.unsigned_abs() > 6_000).count();
        assert!(
            loud * 2 > heard.len(),
            "{loud} of {}: {}",
            heard.len(),
            said.text
        );
        assert!(said.text.contains("the sound of song"), "{}", said.text);
    }

    /// A made-up 4 by 3 frame whose visible part is its middle 2 by 2: cut
    /// to that part, and filled with black where the size asked is larger.
    #[test]
    fn a_board_frame_is_its_visible_part() {
        let rgb: Vec<[u8; 3]> = (0..12u8).map(|i| [i, i + 1, i + 2]).collect();
        let f = gp_present::raster::Frame {
            w: 4,
            h: 3,
            sprite: vec![false; rgb.len()],
            rgb,
            visible: [1, 1, 2, 2],
            things: Vec::new(),
        };
        let out = frame_rgba(&f, [3, 2]);
        assert_eq!((out.width, out.height), (3, 2));
        let px = |x: usize, y: usize| out.pixels[y * 3 + x];
        assert_eq!(px(0, 0), [5, 6, 7, 255]);
        assert_eq!(px(1, 1), [10, 11, 12, 255]);
        assert_eq!(px(2, 0), [0, 0, 0, 255]);
    }
}
