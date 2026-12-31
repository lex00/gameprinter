//! `gp theme look`: a large-art theme in a repo of its own (`package.toml`,
//! `theme/look.txt`, `theme/art.txt` and the pictures; a finished theme is the
//! pattern). `check` reads one the way the page does and reports what is
//! wrong, what is missing against the game's theme kit, how the pictures
//! sit on the game's boxes, names the kit denies, and the ROM-data check of
//! `gp template served`. `new` writes an empty one from the kit.
//!
//! The rules are read by gp-present's own reader (`gp_present::looks` and
//! `gp_present::art`), and the game's pictures are the ones the page builds
//! (`gp_look::present::art`, from the art lifted from the person's ROM), so
//! this check and the page can't disagree about what a rule names.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use clap::Subcommand;
use gp_evidence::Paths;
use gp_model::Model;
use gp_present::art::{ArtRules, Sized};
use gp_present::looks::Look;
use gp_theme::pix::Rgba;
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_kit::{ArtSlot, Kit};

// Ready to ship from the games repo (`check --ship`, gp registry publish).
pub mod ship;

mod cells;
mod fonts;
mod painters;
mod panels;
mod scene;
mod sound;
pub mod starts;
// The page's copy staged again after a theme landing.
pub mod restage;
pub mod stage;

#[derive(Subcommand)]
pub enum LookCmd {
    /// Where a clip of an arcade game drawn by its board's art draws its
    /// pictures: it plays the corpus clip (`gp picture --clip --sprites`)
    /// and gives each picture code's stretches of frames with its place on
    /// the first, the codes within --near pixels of one with their
    /// commonest offsets, every code on --frames A-B/STEP (--each), each
    /// code's count, sizes and rows (no codes named), the stretches the
    /// codes keep moving across (--moving), and how many of one code sit
    /// beside another frame by frame (--count). The sprite list is kept
    /// under $GP_HOME/work/theme-where for --sprites; nothing is written to
    /// a repo.
    ///
    /// Example: gp theme look where --game rooftop --clip rooftop.l1.001 4d
    /// --near 48
    Where(crate::theme_where::WhereArgs),
    /// Check a large-art theme folder against a game, the way the page reads
    /// it: package.toml, look.txt and art.txt, every picture a rule names, the
    /// game's kit (every slot and pose drawn, nothing named the game lacks),
    /// how each picture sits on its body's box and feet row, names the kit
    /// denies, and ROM data (`gp template served`, when your ROM is here).
    /// With --ship, also whether it is ready to publish from the games
    /// repo, as `gp registry publish` holds a theme there to. Exits 0 with
    /// no problems (warnings allowed), else 1.
    ///
    /// Example: gp theme look check rooftop/themes/neon --game rooftop
    /// --ship
    Check {
        /// The theme's folder (holding package.toml and theme/), or its
        /// theme/ folder.
        dir: PathBuf,
        /// The game: its folder, or its name in the games checkout.
        #[arg(long)]
        game: PathBuf,
        /// Your ROM of the game (default: one under $GP_ROM_DIR the game
        /// accepts).
        #[arg(long)]
        rom: Option<PathBuf>,
        /// Also check it is ready to ship: in GAME/themes/NAME of the games
        /// checkout, with a row in GAME/themes/README.md, each AI tool its
        /// made-from.txt names (`made-with TOOL...`, or `made-with none`)
        /// named in its README, and its pictures and sound in Git LFS.
        #[arg(long)]
        ship: bool,
    },
    /// The font files a theme writes the game's words in (`#+ font` in its
    /// art.txt): each with its file, its size, its licence line, what is
    /// written in it (`#+ type`) and the keyboard's letters it lacks. A
    /// font with no licence line, or a file that is no font, is a problem,
    /// and exits 1; `gp theme look check` holds a theme to the same, and to
    /// the game's own texts.
    ///
    /// Example: gp theme look fonts rooftop/themes/neon
    Fonts {
        /// The theme's folder (holding package.toml and theme/), or its
        /// theme/ folder.
        dir: PathBuf,
    },
    /// The two painters held to each other on a game's own theme: the page's,
    /// in a real browser, and the tools', which draws every picture gp makes
    /// with no page. It plays the game's baselines, paints frames of each
    /// with both, and measures how far apart they are. Each whole frame is
    /// held to the game's contract (`[painters]` in fidelity.toml: 16 of 255
    /// at most and 2 on average when it says nothing), and so is each
    /// picture of the theme's in it that is at its own size, scaled, turned
    /// or drawn by lines, painted alone. Says which frame or picture is
    /// apart, where and by how much, and exits 1 when one is. Writes
    /// nothing.
    ///
    /// Example: gp theme look painters my_game/themes/neon --game my_game
    Painters(painters::PaintersArgs),
    /// An arcade room's cells as its `#+ room` rules see them: a grid of the
    /// screen's 32 by 30 cells from your own romset, each with its tile code
    /// in hex and its colour bank, and the class its rules put it in (the
    /// class's first letter, `.` for none), with the classes' letters
    /// listed. After the grid, on asking: the tiles directly left or right
    /// of a class's cells (--beside), the tiles a box of the screen has and
    /// the rest lacks (--only-in), and the tiles none of some classes take
    /// (--not). For writing `#+ room_cells` tests; printed only, never
    /// written to a repo.
    Cells {
        /// The theme's folder (holding package.toml and theme/), or its
        /// theme/ folder.
        dir: PathBuf,
        /// The game: its folder, or its name in the games checkout.
        #[arg(long)]
        game: PathBuf,
        /// The screen, by its slot (`gp theme look sheet` lists them).
        #[arg(long)]
        screen: String,
        /// Your ROM of the game (default: one under $GP_ROM_DIR the game
        /// accepts).
        #[arg(long)]
        rom: Option<PathBuf>,
        /// A class of the screen's room rules, by name: list every tile
        /// directly left or right of its cells in the same row, with the
        /// side the class is on in the tile's own unmirrored picture.
        #[arg(long, value_name = "CLASS")]
        beside: Option<String>,
        /// A box of cells, C0,R0,C1,R1 (its top left cell's column and row,
        /// then its bottom right one's, as `#+ room_front` gives them): list
        /// the tiles that stand in it and nowhere else on the screen, so a
        /// class can take that part and not its likes.
        #[arg(long, value_name = "BOX")]
        only_in: Option<String>,
        /// Classes of the screen's room rules, by name: list the tiles of
        /// the cells none of them takes, how often and where.
        #[arg(long = "not", value_name = "CLASS", num_args = 1..)]
        not: Vec<String>,
    },
    /// What of an arcade game's board a large-art theme leaves to the board
    /// though it has a picture for it: it plays the game's corpus clips
    /// (every one, or each --clip) on your own romset, draws each frame as
    /// the page does, and lists each sprite the board still draws whose
    /// name the theme has a picture by (plain or NAME@BANK), and each
    /// sprite the board still draws of a body the theme draws only in part,
    /// and the same of the counters' digits and texts' letters, as
    /// stretches of frames (clip, frames, the sprite's body, entity, code
    /// and bank or the cell's place and counter or text, the name). Exits 1
    /// on any, else 0. With --look A-B it writes those frames of each clip
    /// as the board's own picture beside the theme's, its rooms painted from
    /// their pieces, outside any repo. With --shows PICTURE (a name as
    /// names.toml has it, repeatable) it lists instead only the frames that
    /// draw that picture, with the clip, frames and its place, --look writes
    /// only those, and --crop writes each one's surroundings, the board's
    /// beside the theme's, enlarged. With --rooms it plays no clip and
    /// writes each room the theme builds beside the board's own screen,
    /// from your lift's cells.
    ///
    /// Example: gp theme look coverage ~/my-theme --game rooftop --clip
    /// rooftop.l1.001 --look 120-180
    ///
    /// Example: gp theme look coverage ~/my-theme --game rooftop --shows
    /// sprite-guest-1e --crop
    Coverage(crate::theme_coverage::CoverageArgs),
    /// Paint the frames of a scene a large-art theme adds (a `#+ scene NAME
    /// FILE` line of its art.txt and the scene file it names) without the
    /// page, for looking at: every Nth frame and the last as NAME-FRAME.png
    /// in a folder, or one frame, each the scene's layers and its roll of
    /// text as the page draws them on that frame, the theme's pictures
    /// sampled to the nearest pixel. With --video, the same frames as one
    /// animated PNG too. It reads the theme's files and the game's model
    /// for the screen's size, and no ROM: a scene draws the theme's own
    /// pictures only.
    ///
    /// Example: gp theme look scene rooftop/themes/neon credits --game
    /// rooftop --every 60
    ///
    /// Example: gp theme look scene ~/my-theme credits --game rooftop
    /// --frame 240 --scale 2 -o /tmp/credits
    Scene(scene::SceneArgs),
    /// Whether each `#+ scene_when` rule of a theme's art.txt can start
    /// its scene: it plays the game's model as written (the profile every
    /// score runs) from power-on with no input through its attract
    /// (--frames, default 6000), and each corpus clip on the model from
    /// its start straight through as `gp clip score` plays it (the
    /// original from the clip's tape or your own ROM, on this machine),
    /// and tests every rule on every frame as the page does. Each rule is
    /// said to have fired (the run and the model's frame it first did), to
    /// have never fired (its `after` tests held and its `then` tests never
    /// followed: each `then` test is counted on the frames after), or to
    /// be not checked (its `after` tests never held on any frame played,
    /// so nothing is known of it). A rule on a counter the model hasn't
    /// got is a problem. Reads the theme and the game and writes nothing
    /// to either; each clip's counters are kept under
    /// $GP_HOME/work/theme-starts, so a run after the first plays no clip
    /// again until the model, its mapping or gp changes. Exits 1 on a
    /// problem or a rule that never fired, else 0.
    ///
    /// Example: gp theme look starts my-theme --game rooftop
    ///
    /// Example: gp theme look starts ~/my-theme --game rooftop --clip
    /// rooftop.bonus.004 --frames 0
    Starts(starts::StartsArgs),
    /// Start a large-art theme for a game in a new folder: package.toml,
    /// theme/look.txt, theme/art.txt with one line per picture the game's kit
    /// lists (still to draw), a README and a .gitattributes. Writes nothing
    /// from a ROM, and refuses a folder that already holds files.
    New {
        /// The folder to write (new or empty).
        dir: PathBuf,
        /// The game: its folder, or its name in the games checkout.
        #[arg(long)]
        game: PathBuf,
        /// The theme's package name, NAMESPACE/NAME (your GitHub name and
        /// the theme's).
        #[arg(long)]
        name: String,
        /// The theme's title, as players see it.
        #[arg(long)]
        title: String,
        /// The licence of your pictures and rules.
        #[arg(long, default_value = "CC-BY-4.0")]
        license: String,
    },
    /// Play a large-art theme folder in the game without publishing it. It
    /// runs the check first (problems stop it unless --anyway; warnings are
    /// printed), then serves the game on 127.0.0.1 with your theme chosen.
    /// A game played from a ROM gets the page that plays any game by name,
    /// from a registry made in a temp folder: the game (read from the real
    /// registry, or built here when it isn't there) and its published
    /// themes, and your folder as a theme only this page sees. You load your
    /// own ROM in the page. A game with pictures of its own (a template, or
    /// a copy of one) is built for the browser with your theme added and
    /// needs no ROM. An arcade game plays from your romset zip on that
    /// page, your theme drawn over its board's pictures. With --shots DIR
    /// it plays the game's route in headless Chrome instead, on each ROM of
    /// the game that is here, and saves the
    /// game at named moments (the game's theme-shots.toml, else the page
    /// check's route, else the title and the first stage); with --against
    /// it does the same for a second theme and writes the pairs side by
    /// side. Nothing is published.
    ///
    /// Example: gp theme look play ~/my-theme --game rooftop --open
    ///
    /// Example: gp theme look play ~/my-theme --game rooftop --shots
    /// ~/theme-shots --against friend/night@0.9.2
    ///
    /// Example: gp theme look play ~/my-theme --game rooftop --shots
    /// ~/theme-shots --frames 600-900/30 --strip ~/strip.png --box
    /// 0,96,256,160 --find hero
    Play(Box<crate::theme_play::PlayArgs>),
    /// Put a theme folder on gp serve's page for a game, so its theme menu
    /// offers it: a copy under $GP_HOME/work/themes/ID whose journey names
    /// the game, with the folder's own package name (NAMESPACE/NAME, ID
    /// its last part) or, with --as-shipped, the package name of the
    /// game's shipped theme of the same id, which it then stands in for.
    /// The copy is checked first (gp theme look check; problems stop it
    /// unless --anyway), a copy of yours at that id is set aside till
    /// --off, and the menu the page now shows is printed. --off takes the
    /// staged copy off and puts back what it set aside.
    ///
    /// Example: gp theme look stage ~/fitted/neon --game rooftop
    /// --as-shipped
    ///
    /// Example: gp theme look stage neon --game rooftop --off
    Stage(stage::StageArgs),
    /// For an arcade game drawn by its board's art: the names a theme may
    /// give the board's pictures that the game shows, and a contact sheet
    /// of each entity's sprite codes, from your own romset and the game's
    /// recorded plays (its inputs/). A theme names a screen by its slot
    /// (screen_saloon), a sprite by its entity and code (sprite-mug-4d), a
    /// counter's digits as counter-score-7. Written under
    /// $GP_HOME/work/theme-kits/MODEL/board, or a folder you name outside
    /// any repo: they are pictures of your ROM's game, never to commit.
    /// `gp theme look check` then warns of a sprite code the game wasn't
    /// seen to show.
    ///
    /// Example: gp theme look sheet --game rooftop
    Sheet {
        /// The game: its folder, or its name in the games checkout.
        #[arg(long)]
        game: PathBuf,
        /// Your romset of the game (default: one under $GP_ROM_DIR the game
        /// accepts).
        #[arg(long)]
        rom: Option<PathBuf>,
        /// The folder to write (default
        /// $GP_HOME/work/theme-kits/MODEL/board). Refused inside a repo.
        #[arg(long, short)]
        out: Option<PathBuf>,
    },
    /// For an arcade game drawn by its board's art: one item the theme
    /// draws (a mug, a lever) in every board sprite that holds it. The
    /// part the sprites named share (the same pen at the same place in
    /// each, each sprite at its own offset with NAME:DX,DY) is printed with
    /// each sprite's own pixels in its box. With --item ART (the theme's
    /// approved picture of the item) each sprite gets `#+ recolor` lines
    /// leaving the item's pens out there, its own pixels kept, and an
    /// `also` line drawing the item over it, with a hole where its own
    /// pixels stand in front (a hand on a handle), in theme/art.txt in
    /// place of those written before for ART. --dry-run writes nothing.
    ///
    /// Example: gp theme look item ~/my-theme --game rooftop --sprite
    /// sprite-guest-23 --sprite sprite-guest-41 --item art/obj/mug.png
    Item(crate::theme_look_item::ItemArgs),
    /// Bring named pictures from a theme folder (your copy, under
    /// $GP_HOME/work/themes) into a theme folder in a games checkout or a
    /// worktree of one (GAME/themes/NAME), for a change that lands them:
    /// each file under the paths named is written at the same place under
    /// the target's theme/ folder, put in the repo's Git LFS store when the
    /// repo keeps it in LFS, and marked to add, so `git diff` in the repo
    /// shows it as its LFS pointer. Nothing else in either folder changes.
    ///
    /// Example: gp theme look take ~/.gameprinter/work/themes/neon/repo
    /// --into ~/games/rooftop/themes/neon --only pieces/punk
    Take {
        /// The theme folder to take from (holding package.toml and theme/),
        /// or its theme/ folder.
        copy: PathBuf,
        /// The theme folder in a games checkout to write into
        /// (GAME/themes/NAME, or its theme/ folder).
        #[arg(long)]
        into: PathBuf,
        /// A file or folder under the copy's theme/ folder (pieces/punk);
        /// a folder brings every file under it. Repeatable.
        #[arg(long, required = true)]
        only: Vec<String>,
    },
    /// Cut one picture an image model returned out of its backdrop and
    /// shrink it to a picture's size, as `gp theme fit` does for a cell:
    /// the backdrop (alpha, magenta, a flood from the edge over its color,
    /// or every pixel near --key) and its soft rim cleared, the object
    /// cropped to its outline, optionally mirrored or leant, and shrunk by
    /// area averaging (a pixel is solid when half its area is the object,
    /// and takes the mean of the object's pixels only). With --each, each
    /// object of a sheet in turn. Adds `placed NAME` to the theme's
    /// theme/made-from.txt. With --piece it is a stage piece: its file and
    /// its `stage_piece` line in art.txt, sized by --size, by --class's
    /// group of cells, or by the line. In a theme built from its records
    /// (gp theme build) the fact or the line goes onto the records, a
    /// pose's picture marking its pose `placed`, and no made-from.txt is
    /// left. --dry-run writes nothing.
    ///
    /// Example: gp theme look cut returned.png
    /// ~/my-theme/theme/art/sprite-mug-4d.png --size 32x32
    ///
    /// Example: gp theme look cut returned.png --piece counter --theme
    /// ~/my-theme --class screen_bar:counter --game rooftop --dry-run
    Cut(crate::theme_look_cut::CutArgs),
    /// For an arcade game drawn by its board's art: one sprite, or a
    /// figure's parts at their places, from your own romset as a small
    /// picture on a flat magenta backdrop, in the colours the game showed
    /// it in, enlarged to at most 128 pixels a side. It is for `gp theme
    /// generate --shape`: an image model redraws the frame from it. A
    /// picture of your ROM's game, written outside any repo.
    ///
    /// Example: gp theme look piece --game rooftop sprite-walker-1f@0,0
    /// sprite-walker-24@32,0 -o ~/pieces/walker-step.png
    ///
    /// With --screen and --box, a box of one screen the sheet wrote (a
    /// stretch of a floor, a shelf) instead, for a theme's backgrounds and
    /// things: a small piece, written by default beside the sheet as
    /// piece-SCREEN-X-Y-WxH.png.
    ///
    /// Example: gp theme look piece --game rooftop --screen screen_0100
    /// --box 160,110,128x36 --clear-black
    Piece {
        /// The game: its folder, or its name in the games checkout.
        #[arg(long)]
        game: PathBuf,
        /// Each picture and its place in the piece, `PICTURE[@X,Y]`, or
        /// `PICTURE@X,Y,flipped` for a part the board draws flipped left
        /// to right.
        #[arg(required_unless_present = "screen", conflicts_with = "screen")]
        parts: Vec<String>,
        /// A screen `gp theme look sheet` wrote (its slot, the file's name
        /// without .png): cut --box out of it instead of drawing sprites.
        #[arg(long, requires = "box_")]
        screen: Option<String>,
        /// The box of the screen, `X,Y,WxH` in the board's picture's pixels.
        #[arg(long = "box", value_parser = parse_box, requires = "screen")]
        box_: Option<[u32; 4]>,
        /// Turn the screen's black (the void around a thing) into the
        /// backdrop's magenta.
        #[arg(long, requires = "screen")]
        clear_black: bool,
        /// Your romset of the game (default: one under $GP_ROM_DIR the game
        /// accepts).
        #[arg(long)]
        rom: Option<PathBuf>,
        /// Times the game's size (default: the most that fits 128 pixels).
        #[arg(long)]
        scale: Option<u32>,
        /// The folder `gp theme look sheet` wrote, for each picture's
        /// colours (default: $GP_HOME/work/theme-kits/MODEL/board).
        #[arg(long)]
        sheet: Option<PathBuf>,
        /// The least size, `WxH` in the game's pixels: a figure some of
        /// whose parts are left out keeps its whole size.
        #[arg(long, value_parser = parse_wxh)]
        least: Option<[u32; 2]>,
        /// A large-art theme folder: draw each picture as the theme draws
        /// it in play (its `pic` and `#+ recolor` lines, so what the theme
        /// cuts is cut), without the props its `also` lines lay over it.
        #[arg(long)]
        theme: Option<PathBuf>,
        /// The picture to write (with --screen, default: the sheet's
        /// folder, piece-SCREEN-X-Y-WxH.png).
        #[arg(long, short, required_unless_present = "screen")]
        out: Option<PathBuf>,
    },
}

/// `X,Y,WxH`, as 160,110,128x36.
fn parse_box(s: &str) -> std::result::Result<[u32; 4], String> {
    const SAY: &str = "X,Y,WxH, as 160,110,128x36";
    let mut it = s.splitn(3, ',');
    let (Some(x), Some(y), Some(wh)) = (it.next(), it.next(), it.next()) else {
        return Err(SAY.into());
    };
    let [w, h] = parse_wxh(wh).map_err(|_| SAY)?;
    Ok([
        x.trim().parse().map_err(|_| SAY)?,
        y.trim().parse().map_err(|_| SAY)?,
        w,
        h,
    ])
}

fn parse_wxh(s: &str) -> std::result::Result<[u32; 2], String> {
    let (w, h) = s.split_once('x').ok_or("WxH, as 64x32")?;
    Ok([
        w.trim().parse().map_err(|_| "WxH, as 64x32")?,
        h.trim().parse().map_err(|_| "WxH, as 64x32")?,
    ])
}

pub(crate) fn run(cmd: &LookCmd, paths: &Paths) -> Result<Outcome> {
    match cmd {
        LookCmd::Where(a) => crate::theme_where::run(a, paths),
        LookCmd::Check {
            dir,
            game,
            rom,
            ship,
        } => check_with(dir, game, rom.as_deref(), paths, *ship),
        LookCmd::Fonts { dir } => fonts::run(dir),
        LookCmd::Painters(a) => painters::run(a, paths),
        LookCmd::Coverage(a) => crate::theme_coverage::run(a, paths),
        LookCmd::Scene(a) => scene::run(a, paths),
        LookCmd::Starts(a) => starts::run(a, paths),
        LookCmd::Cells {
            dir,
            game,
            screen,
            rom,
            beside,
            only_in,
            not,
        } => cells(
            dir,
            game,
            screen,
            rom.as_deref(),
            &Asked {
                beside: beside.as_deref(),
                only_in: only_in.as_deref(),
                not,
            },
            paths,
        ),
        LookCmd::Item(a) => crate::theme_look_item::run(a, paths),
        LookCmd::New {
            dir,
            game,
            name,
            title,
            license,
        } => new(dir, game, name, title, license, &paths.home),
        LookCmd::Play(a) => crate::theme_play::run(a, paths),
        LookCmd::Stage(a) => stage::run(a, paths),
        LookCmd::Sheet { game, rom, out } => {
            crate::theme_board::sheet(game, rom.as_deref(), out.as_deref(), paths)
        }
        LookCmd::Take { copy, into, only } => crate::theme_take::take(copy, into, only),
        LookCmd::Cut(a) => crate::theme_look_cut::cut_cmd(a, paths),
        LookCmd::Piece {
            game,
            parts,
            screen,
            box_,
            clear_black,
            rom,
            scale,
            sheet,
            least,
            theme,
            out,
        } => match (screen, box_) {
            (Some(screen), Some(b)) => crate::theme_board::screen_piece(
                game,
                screen,
                *b,
                *clear_black,
                *scale,
                sheet.as_deref(),
                out.as_deref(),
                paths,
            ),
            _ => crate::theme_board::piece(
                game,
                rom.as_deref(),
                parts,
                *scale,
                sheet.as_deref(),
                *least,
                theme.as_deref(),
                out.as_deref()
                    .ok_or_else(|| anyhow::anyhow!("name the picture to write with -o"))?,
                paths,
            ),
        },
    }
}

// ---------------------------------------------------------------------
// Findings.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    Files,
    Offered,
    Kit,
    Sound,
    Fit,
    Words,
    Rom,
    Ship,
}

impl Group {
    fn title(self) -> &'static str {
        match self {
            Group::Files => "Files",
            Group::Offered => "On the page (Settings, Theme)",
            Group::Kit => "What the game needs drawn",
            Group::Sound => "Sound (each role's files, as the page plays them)",
            Group::Fit => "Fit (a first pass from the files alone: look at it in the game too)",
            Group::Words => "Names",
            Group::Rom => "ROM data",
            Group::Ship => "Ready to ship (GAME/themes/NAME in the games repo)",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Group::Files => "files",
            Group::Offered => "offered",
            Group::Kit => "kit",
            Group::Sound => "sound",
            Group::Fit => "fit",
            Group::Words => "names",
            Group::Rom => "rom_data",
            Group::Ship => "ship",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    Problem,
    Warning,
    Note,
    Ok,
}

impl Level {
    fn word(self) -> &'static str {
        match self {
            Level::Problem => "problem",
            Level::Warning => "warning",
            Level::Note => "note",
            Level::Ok => "ok",
        }
    }
}

#[derive(Debug, Clone)]
struct Finding {
    group: Group,
    level: Level,
    file: Option<String>,
    line: Option<usize>,
    text: String,
}

#[derive(Default)]
struct Report {
    found: Vec<Finding>,
}

impl Report {
    fn add(
        &mut self,
        group: Group,
        level: Level,
        file: Option<&str>,
        line: Option<usize>,
        text: impl Into<String>,
    ) {
        self.found.push(Finding {
            group,
            level,
            file: file.map(str::to_owned),
            line,
            text: text.into(),
        });
    }
    fn count(&self, l: Level) -> usize {
        self.found.iter().filter(|f| f.level == l).count()
    }
}

// `gp theme room draft`: a screen's first room rules from its cells.
pub(crate) mod room_draft;

// ---------------------------------------------------------------------
// The theme's folder.

const ART_FILE_DEFAULT: &str = "art.txt";
const PICTURE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif"];
/// A picture larger than this on a side some phones' browsers won't draw.
const MAX_SIDE: u32 = 4096;
/// Alpha at or above which a pixel counts as drawn.
const INK: u8 = 128;
/// How far a picture's shape may differ from its rule's box before it
/// reads as stretched: 15%.
const STRETCH: f64 = 0.15;

struct Folder {
    /// The repo: package.toml, README.
    root: PathBuf,
    /// Its theme/ folder: look.txt, art.txt, the pictures.
    theme: PathBuf,
}

impl Folder {
    fn of(dir: &Path) -> Folder {
        if dir.join(gp_present::looks::LOOK_FILE).is_file() && !dir.join("theme").is_dir() {
            Folder {
                root: dir.parent().map_or_else(|| dir.to_owned(), Path::to_owned),
                theme: dir.to_owned(),
            }
        } else {
            Folder {
                root: dir.to_owned(),
                theme: dir.join("theme"),
            }
        }
    }
    /// A path as the report names it: from the repo's folder.
    fn rel(&self, p: &Path) -> String {
        p.strip_prefix(&self.root)
            .unwrap_or(p)
            .to_string_lossy()
            .replace('\\', "/")
    }
    fn theme_rel(&self, file: &str) -> String {
        self.rel(&self.theme.join(file))
    }
}

/// Every file under `dir`, relative to it, without dot files and folders.
pub fn files_under(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(r) = p.strip_prefix(dir) {
                out.push(r.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

/// The files of a theme folder (the one with art.txt) the page draws: each
/// picture art.txt's rules name, and each scene file they name with the
/// pictures it names. An art.txt that is not there or can't be read draws
/// nothing; a scene file that can't be read is named and draws nothing.
pub(crate) fn drawn_files(theme: &Path) -> BTreeSet<String> {
    let text = fs::read_to_string(theme.join(ART_FILE_DEFAULT)).unwrap_or_default();
    let Ok(rules) = ArtRules::read(&text) else {
        return BTreeSet::new();
    };
    let mut used: BTreeSet<String> = rules.files().into_iter().collect();
    used.extend(rules.typeface.fonts.iter().map(|f| f.file.clone()));
    for s in &rules.scenes {
        used.insert(s.file.clone());
        if let Some(scene) = fs::read_to_string(theme.join(&s.file))
            .ok()
            .and_then(|t| gp_present::scene::Scene::read(&t).ok())
        {
            used.extend(scene.files().into_iter().map(|(f, _)| f.to_owned()));
        }
    }
    used
}

/// A file's size in words: bytes, KB or MB (of 1024).
fn size_words(bytes: u64) -> String {
    const K: f64 = 1024.0;
    let b = bytes as f64;
    if b >= K * K {
        format!("{:.1} MB", b / (K * K))
    } else if b >= K {
        format!("{:.0} KB", b / K)
    } else {
        format!("{bytes} bytes")
    }
}

pub fn is_picture(f: &str) -> bool {
    Path::new(f)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| PICTURE_EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

/// The art.txt line where a word first appears, by its number from 1.
fn line_of(text: &str, word: &str) -> Option<usize> {
    text.lines()
        .position(|l| {
            let l = l.trim();
            (!l.starts_with('#') || l.starts_with(gp_present::art::ADDED))
                && l.split_whitespace().any(|w| w == word)
        })
        .map(|i| i + 1)
}

/// The art.txt line of the `pic` rule drawing a game's picture, else the
/// first line naming it.
fn pic_line(text: &str, build: &str) -> Option<usize> {
    text.lines()
        .position(|l| {
            let mut w = l.split_whitespace();
            w.next() == Some("pic") && w.next() == Some(build)
        })
        .map(|i| i + 1)
        .or_else(|| line_of(text, build))
}

/// The drawn part of a picture: x0, y0, x1, y1 (the last two past it).
fn ink_box(img: &Rgba) -> Option<[u32; 4]> {
    let mut b: Option<[u32; 4]> = None;
    for y in 0..img.height {
        for x in 0..img.width {
            if img.get(x, y)[3] >= INK {
                b = Some(match b {
                    None => [x, y, x + 1, y + 1],
                    Some([x0, y0, x1, y1]) => [x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1)],
                });
            }
        }
    }
    b
}

// ---------------------------------------------------------------------
// The game: its folder, kit, words and the pictures the page builds.

pub struct Game {
    dir: PathBuf,
    title: String,
    kit: Option<Kit>,
    deny: Vec<String>,
    /// Whether the game plays only from the player's own ROM (it has a
    /// roms.toml): a theme of it can't be played or passed off without
    /// that ROM, so it needs no list of the original's names (the owner,
    /// 2026-11-28). Only an original game's theme is checked for one.
    needs_rom: bool,
    /// The regions of the stage the game's level kit names
    /// (`level-kit/kit.toml`'s `[[levels.regions]]`, docs/level-kit.md),
    /// which a `#+ in REGION` line may name; None for a game with no
    /// level kit.
    regions: Option<Vec<String>>,
}

pub fn game_of(arg: &Path) -> Result<Game> {
    let dir = crate::theme_kit::template_dir(arg)?;
    let dir = dir.canonicalize().unwrap_or(dir);
    let pkg: Option<toml::Table> = fs::read_to_string(dir.join("package.toml"))
        .ok()
        .and_then(|t| t.parse().ok());
    let field = |k: &str| {
        pkg.as_ref()
            .and_then(|p| p.get("package"))
            .and_then(|p| p.get(k))
            .and_then(|v| v.as_str())
            .map(str::to_owned)
    };
    let (id, _, _) = crate::theme_kit::manifest(&dir);
    let title = field("title").unwrap_or(id);
    let kit_file = dir
        .join("themes")
        .join("kit")
        .join(crate::theme_kit::KIT_FILE);
    let kit = match fs::read_to_string(&kit_file) {
        Ok(t) => Some(
            toml::from_str::<Kit>(&t).with_context(|| format!("reading {}", kit_file.display()))?,
        ),
        Err(_) => None,
    };
    let deny = crate::theme_words::load(&dir)?
        .map(|w| w.deny)
        .unwrap_or_default();
    let regions = if dir.join(gp_web_lift::LEVEL_KIT).is_file() {
        Some(
            gp_web_lift::regions(&dir)
                .map_err(|e| anyhow::anyhow!("{}: {e}", dir.display()))?
                .into_iter()
                .map(|r| r.name)
                .collect(),
        )
    } else {
        None
    };
    let needs_rom = dir.join("roms.toml").is_file();
    Ok(Game {
        dir,
        title,
        kit,
        deny,
        needs_rom,
        regions,
    })
}

/// The game's pictures as the page builds them from the art lifted from
/// the person's ROM: the same model, spec and presentation.
struct Built {
    model: Model,
    art: gp_look::present::Art,
    /// The spec's kind names, in the order the presentation keeps them.
    kinds: Vec<String>,
    /// Each kind's state a body starts in (its machine's initial state,
    /// 0 without one): the look a body is drawn with in play, by the
    /// presentation's per-state looks.
    initial: Vec<usize>,
    /// An arcade game drawn by its board's art: the names its rules give
    /// instead of the build's pictures (crate::theme_board).
    board: Option<crate::theme_board::BoardKit>,
    /// Its board's pictures, to measure a sprite's body in the original
    /// and to build a theme's rooms as the page does.
    board_art: Option<gp_look::board::BoardArt>,
    /// The model's counters by name, as the page tests a `#+ when` line's
    /// on them.
    counters: Vec<String>,
    /// The game's sound for a scene's `tune` line: its lifted `byte-rows`
    /// assets by name, each with how many numbers it holds (its rows times
    /// their width), and whether the page plays the game's sound on its
    /// arcade board, the only sound a `tune` line writes to.
    tune: SceneSound,
    _lifted: Option<tempfile::TempDir>,
}

/// What a scene's `tune` line can name of the game ([`Built::tune`]).
#[derive(Debug, Clone, Default)]
pub(crate) struct SceneSound {
    pub(crate) board: bool,
    pub(crate) rows: BTreeMap<String, usize>,
}

impl Built {
    /// How many levels the board's pictures may be drawn in.
    fn board_art_levels(&self) -> usize {
        self.model.levels.len().max(1)
    }
    /// The pictures a theme's rules name: the board's for a game its board
    /// draws, else the build's.
    fn present(&self) -> &gp_present::Present {
        self.board
            .as_ref()
            .map_or(&self.art.present, |b| &b.present)
    }
    fn names(&self) -> BTreeSet<&str> {
        self.present()
            .pictures
            .iter()
            .map(|p| p.file.as_str())
            .collect()
    }
    fn file(&self, pic: u32) -> &str {
        &self.art.present.pictures[pic as usize].file
    }
    fn blank(&self, pic: u32) -> bool {
        let p = &self.art.pictures[pic as usize];
        Rgba::from_png(&p.png)
            .ok()
            .is_some_and(|i| ink_box(&i).is_none())
    }
}

/// The page's build of the game, or why there is none.
fn build(game: &Game, rom: Option<&Path>, paths: &Paths) -> Result<Built, String> {
    let (model, _) = crate::theme::read_model(&game.dir).map_err(|e| format!("{e:#}"))?;
    let t = gp_cli_kit::templates::Template::load(&game.dir).map_err(|e| format!("{e:#}"))?;
    let lifted = crate::cli::cli()
        .lifted_dir(&t, rom, paths)
        .map_err(|e| format!("{e:#}"))?;
    let (dir, keep) = match lifted {
        Ok(tmp) => (tmp.path().to_owned(), Some(tmp)),
        Err(why) => {
            // The usual lifted folder, when the ROM was lifted before.
            let usual = model
                .model
                .source
                .as_ref()
                .map(|s| paths.home.join("work").join("assets").join(s));
            match usual {
                Some(u) if u.join("assets.toml").is_file() && rom.is_none() => (u, None),
                _ => return Err(why),
            }
        }
    };
    let bundle = gp_look::bundle(&model, &dir)?;
    let spec = gp_interp::compile::compile(&model, &bundle.assets)?;
    let art = gp_look::present::art(&model, &spec, &dir)?;
    let board = crate::theme_board::kit(&model, &spec, &dir, &paths.home)?;
    let board_art = if board.is_some() {
        gp_look::board::BoardArt::load(&model, &spec, &dir)?
    } else {
        None
    };
    let mut kinds = Vec::new();
    let mut initial = Vec::new();
    for k in &spec.kinds {
        kinds.push(k.name.clone());
        initial.push(k.machine.as_ref().map_or(0, |m| m.initial));
    }
    Ok(Built {
        model,
        art,
        kinds,
        initial,
        board,
        board_art,
        counters: spec.counters.names().map(str::to_owned).collect(),
        tune: SceneSound {
            board: bundle
                .assets
                .files
                .get(gp_interp::lifted::MAP_FILE)
                .is_some_and(|t| gp_assets::arcade::is_arcade(t)),
            rows: bundle
                .assets
                .map()
                .map(|m| {
                    m.assets
                        .iter()
                        .filter_map(|a| match a {
                            gp_assets::map::Asset::ByteRows(r) => {
                                Some((r.name.clone(), (r.count * r.width) as usize))
                            }
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default(),
        },
        _lifted: keep,
    })
}

/// Each frame of a kit slot and the game's pictures it is drawn as, in
/// every palette set: None when the check can't tell which they are.
fn slot_pictures(kit: &Kit, slot: &ArtSlot, b: &Built) -> Option<Vec<Vec<u32>>> {
    let p = &b.art.present;
    let pics_of = |frame: u32| -> Vec<u32> {
        let mut v: Vec<u32> = p.frames.get(frame as usize).cloned().unwrap_or_default();
        v.dedup();
        v
    };
    let m = &b.model;
    let mp = m.present.clone().unwrap_or_default();
    let names = &slot.frame_names;
    if let Some(rest) = slot.id.strip_prefix("entity.") {
        let ids = crate::theme_kit::names_of(m);
        let name = m.entities.iter().find_map(|(n, e)| {
            (crate::theme_kit::entity_id(n, &e.core.role, &ids) == slot.id).then_some(n.clone())
        });
        let name = name.or_else(|| m.entities.contains_key(rest).then(|| rest.to_owned()))?;
        let k = b.kinds.iter().position(|x| *x == name)?;
        let states = p.kinds.get(k)?;
        let looks: Vec<&gp_present::Look> = states.iter().flatten().collect();
        // A pose is the look of the state a body starts in, as play draws
        // it: the first state's look is another state's (Moss Hop's hero:
        // dying sorts before normal).
        let first = b
            .initial
            .get(k)
            .and_then(|&i| states.get(i))
            .and_then(Option::as_ref)
            .or_else(|| looks.first().copied())?;
        let mut out = Vec::new();
        for f in names {
            let id = if f == "base" {
                Some(first.base.id)
            } else if let Some((state, clip)) = crate::theme_kit::state_frame(f) {
                let machine = m.entities.get(&name)?.core.machine.as_ref()?;
                let i = machine.states.keys().position(|s| s == state)?;
                states.get(i).and_then(Option::as_ref).and_then(|l| {
                    Some(match clip {
                        Some((c, j)) => l.clips.get(c)?.frames.get(j)?.id,
                        None => l.base.id,
                    })
                })
            } else {
                let (c, j) = f.strip_prefix("clip")?.split_once('.')?;
                let (c, j): (usize, usize) = (c.parse().ok()?, j.parse().ok()?);
                looks.iter().find_map(|l| {
                    l.clips
                        .get(c)
                        .and_then(|cl| cl.frames.get(j))
                        .map(|fr| fr.id)
                })
            };
            out.push(id.map(pics_of).unwrap_or_default());
        }
        return Some(out);
    }
    if let Some(i) = slot.id.strip_prefix("effect.") {
        let fx = p.effects.get(i.parse::<usize>().ok()?)?;
        let all: Vec<u32> = fx
            .phases
            .iter()
            .flat_map(|ph| ph.frames.iter().map(|f| f.id))
            .collect();
        return Some(
            (0..names.len())
                .map(|n| all.get(n).map(|&id| pics_of(id)).unwrap_or_default())
                .collect(),
        );
    }
    if let Some(rest) = slot.id.strip_prefix("screen-sprite.") {
        let (i, k) = rest.split_once('.')?;
        if p.screens.len() != mp.screens.len() {
            return None;
        }
        let (i, k): (usize, usize) = (i.parse().ok()?, k.parse().ok()?);
        if let Some(s) = p.screens.get(i).and_then(|s| s.sprites.get(k)) {
            return Some(vec![vec![s.pic]]);
        }
        // A kit written before screens were added numbers them by the
        // screens then; its screen sprites keep their order.
        let nth = kit
            .art
            .iter()
            .filter(|s| s.id.starts_with("screen-sprite."))
            .position(|s| s.id == slot.id)?;
        let all: Vec<u32> = p
            .screens
            .iter()
            .flat_map(|s| s.sprites.iter().map(|x| x.pic))
            .collect();
        let kit_n = kit
            .art
            .iter()
            .filter(|s| s.id.starts_with("screen-sprite."))
            .count();
        return (all.len() == kit_n).then(|| vec![vec![all[nth]]]);
    }
    if slot.id == "font" {
        let hud = p.hud.as_ref()?;
        return Some(
            names
                .iter()
                .map(|d| {
                    let ch = d.chars().next();
                    let mut v: Vec<u32> = hud
                        .glyphs
                        .iter()
                        .filter(|g| Some(g.ch) == ch)
                        .map(|g| g.pic)
                        .collect();
                    v.sort_unstable();
                    v.dedup();
                    v
                })
                .collect(),
        );
    }
    if let Some(rest) = slot.id.strip_prefix("picture.") {
        let (s, e) = rest.split_once('.')?;
        let is = |r: &Option<gp_model::model::EntryRef>| {
            r.as_ref().is_some_and(|r| r.slot == s && r.entry == e)
        };
        let mut v = Vec::new();
        let by_name = |f: &str| {
            p.pictures
                .iter()
                .position(|x| x.file == f)
                .map(|i| i as u32)
        };
        for (name, l) in &m.levels {
            if is(&l.core.layout)
                && let Some(i) = by_name(&format!("level-{name}.png"))
            {
                v.push(i);
            }
        }
        if mp.hud.as_ref().is_some_and(|h| is(&h.layer)) {
            v.extend(p.levels.iter().filter_map(|l| l.hud_layer));
        }
        if p.screens.len() == mp.screens.len() {
            for (i, sc) in mp.screens.iter().enumerate() {
                if is(&sc.layout) {
                    v.push(p.screens[i].picture);
                }
            }
        }
        v.sort_unstable();
        v.dedup();
        if v.is_empty() {
            return None;
        }
        return Some(vec![v]);
    }
    None
}

/// Each kit slot's frames as the game's pictures they are drawn as, by
/// the names a large-art theme's rules give them, and each picture's size
/// in game pixels: for `gp theme sheet` and `gp theme fit --large`.
pub(crate) struct GamePictures {
    /// By slot id, per frame, the game's pictures (blank ones left out).
    pub frames: BTreeMap<String, Vec<Vec<String>>>,
}

/// [`GamePictures`] from the game's build with the person's lift, or why
/// there is none.
pub(crate) fn game_pictures(
    game_dir: &Path,
    kit: &Kit,
    rom: Option<&Path>,
    paths: &Paths,
) -> Result<GamePictures, String> {
    let game = game_of(game_dir).map_err(|e| format!("{e:#}"))?;
    let b = build(&game, rom, paths)?;
    let mut frames = BTreeMap::new();
    for slot in &kit.art {
        if crate::theme_board_kit::is_board(slot) {
            let v = slot
                .frame_names
                .iter()
                .map(|f| {
                    crate::theme_board_kit::picture(&b.model, slot, f)
                        .into_iter()
                        .collect()
                })
                .collect();
            frames.insert(slot.id.clone(), v);
            continue;
        }
        if let Some(fr) = slot_pictures(kit, slot, &b) {
            let v = fr
                .iter()
                .map(|pics| {
                    pics.iter()
                        .filter(|&&p| !b.blank(p))
                        .map(|&p| b.file(p).to_owned())
                        .collect()
                })
                .collect();
            frames.insert(slot.id.clone(), v);
        }
    }
    Ok(GamePictures { frames })
}

// ---------------------------------------------------------------------
// The check.

pub fn check(dir: &Path, game_arg: &Path, rom: Option<&Path>, paths: &Paths) -> Result<Outcome> {
    check_with(dir, game_arg, rom, paths, false)
}

/// [`check`], with the ship check (`--ship`, [`ship`]) when `ship`.
fn check_with(
    dir: &Path,
    game_arg: &Path,
    rom: Option<&Path>,
    paths: &Paths,
    ship: bool,
) -> Result<Outcome> {
    let game = game_of(game_arg)?;
    let built = build(&game, rom, paths);
    let out = report_with(dir, &game, built, Some((rom, paths)), ship)?;
    // A theme copy's journey keeps its last check (gp_cli_kit::journeys).
    gp_cli_kit::journeys::note_check(&paths.home, dir, &out.json);
    Ok(out)
}

/// [`check_with`] with nothing kept of it: the report alone, for a
/// command that only reads the theme (`gp theme refit` checks the theme it
/// reads and the folder it wrote).
pub(crate) fn check_quiet(dir: &Path, game_arg: &Path, paths: &Paths) -> Result<Outcome> {
    let game = game_of(game_arg)?;
    let built = build(&game, None, paths);
    report_with(dir, &game, built, Some((None, paths)), false)
}

/// What `gp theme look cells` was asked beside its grid.
struct Asked<'a> {
    beside: Option<&'a str>,
    only_in: Option<&'a str>,
    not: &'a [String],
}

/// An arcade screen's cells from the player's own lift of the game, and
/// the lift's romset (for a room's `sets=`).
pub(crate) fn screen_cells(
    game_arg: &Path,
    screen: &str,
    rom: Option<&Path>,
    paths: &Paths,
) -> Result<(gp_present::art::room::Cells, Option<String>)> {
    let game = game_of(game_arg)?;
    let built = build(&game, rom, paths).map_err(|e| anyhow!(e))?;
    let a = built.board_art.as_ref().ok_or_else(|| {
        anyhow!(
            "{} isn't drawn by an arcade board's art, so it has no rooms",
            game.title
        )
    })?;
    let cells = a
        .screen_cells(screen)
        .ok_or_else(|| anyhow!("{} shows no screen {screen}", game.title))?;
    Ok((cells, a.set().map(str::to_owned)))
}

/// The cells of each of `screens` the game shows, from one lift of the
/// player's own romset, and the lift's romset: [`screen_cells`] for
/// several screens. A screen no look of the game shows is left out.
pub(crate) fn screens_cells(
    game_arg: &Path,
    screens: &[String],
    rom: Option<&Path>,
    paths: &Paths,
) -> Result<(
    BTreeMap<String, gp_present::art::room::Cells>,
    Option<String>,
)> {
    let game = game_of(game_arg)?;
    let built = build(&game, rom, paths).map_err(|e| anyhow!(e))?;
    let a = built.board_art.as_ref().ok_or_else(|| {
        anyhow!(
            "{} isn't drawn by an arcade board's art, so it has no rooms",
            game.title
        )
    })?;
    let cells = screens
        .iter()
        .filter_map(|s| Some((s.clone(), a.screen_cells(s)?)))
        .collect();
    Ok((cells, a.set().map(str::to_owned)))
}

/// `gp theme look cells`: a screen's cells and the classes the theme's
/// room rules put them in.
fn cells(
    dir: &Path,
    game_arg: &Path,
    screen: &str,
    rom: Option<&Path>,
    asked: &Asked,
    paths: &Paths,
) -> Result<Outcome> {
    let (cells, set) = screen_cells(game_arg, screen, rom, paths)?;
    let folder = Folder::of(dir);
    let text = fs::read_to_string(folder.theme.join(ART_FILE_DEFAULT)).unwrap_or_default();
    let rules = ArtRules::read(&text).map_err(|e| anyhow!("{}: {e}", ART_FILE_DEFAULT))?;
    let room = rules
        .rooms
        .iter()
        .find(|r| r.holds_set(set.as_deref()) && r.screens.iter().any(|s| s == screen));
    let classes = room.map(|r| gp_present::art::room::classify(r, &cells));
    let mut text = format!(
        "{screen}: {} by {} cells of {} board pixels; each cell is TILE.BANK then its class{}\n",
        cells.cols,
        cells.rows,
        cells.size,
        if room.is_none() {
            " (no `#+ room` line names this screen for this lift's set, so none)"
        } else {
            ""
        }
    );
    let letter = |i: usize| -> char {
        match (room, &classes) {
            (Some(r), Some(c)) => c
                .iter()
                .position(|g| g[i])
                .and_then(|k| r.classes[k].name.chars().next())
                .unwrap_or('.'),
            _ => '.',
        }
    };
    for row in 0..cells.rows {
        let line: Vec<String> = (0..cells.cols)
            .map(|col| {
                let i = row * cells.cols + col;
                let c = &cells.cells[i];
                format!("{:03x}.{}{}", c.tile, c.bank, letter(i))
            })
            .collect();
        let _ = writeln!(text, "{row:2} {}", line.join(" "));
    }
    if let (Some(r), Some(c)) = (room, &classes) {
        for (k, cl) in r.classes.iter().enumerate() {
            let n = c[k].iter().filter(|b| **b).count();
            let _ = writeln!(
                text,
                "{}: {} ({n} cells)",
                cl.name.chars().next().unwrap_or('?'),
                cl.name
            );
        }
    }
    // A class by its name in the screen's room rules.
    let class_of = |name: &str, flag: &str| -> Result<&Vec<bool>> {
        let (Some(r), Some(c)) = (room, &classes) else {
            bail!(
                "{flag} {name}: no `#+ room` line of the theme names {screen}, so it has no classes"
            );
        };
        let k = r
            .classes
            .iter()
            .position(|cl| cl.name == name)
            .ok_or_else(|| {
                let names: Vec<&str> = r.classes.iter().map(|cl| cl.name.as_str()).collect();
                anyhow!(
                    "{flag} {name}: the room of {screen} has no class {name}; its classes are {}",
                    names.join(", ")
                )
            })?;
        Ok(&c[k])
    };
    let mut out = json!({ "screen": screen });
    if let Some(name) = asked.beside {
        let v = cells::beside(&cells, class_of(name, "--beside")?);
        text.push_str(&cells::beside_text(name, &v));
        out["beside"] = json!({"class": name, "tiles": cells::beside_json(&v)});
    }
    if let Some(s) = asked.only_in {
        let bx = cells::parse_box(s, &cells)?;
        let v = cells::only_in(&cells, bx);
        text.push_str(&cells::only_in_text(bx, &v));
        out["only_in"] = json!({"box": bx, "tiles": cells::only_in_json(&v)});
    }
    if !asked.not.is_empty() {
        let marks = asked
            .not
            .iter()
            .map(|n| class_of(n, "--not").map(Vec::as_slice))
            .collect::<Result<Vec<&[bool]>>>()?;
        let v = cells::untaken(&cells, &marks);
        text.push_str(&cells::untaken_text(asked.not, &v));
        out["not"] = json!({"classes": asked.not, "tiles": cells::untaken_json(&v)});
    }
    Ok(Outcome::ok(out, text))
}

/// The check on a theme folder with the game's build (or why there is
/// none); the ROM-data check runs with `rom_check`. The tests check
/// through it; once `check` takes the ship check's flag (row
/// theme-ship-check) it calls a wider entry and only the tests call this,
/// so it is allowed to go unused outside them (row ship-check-report-unused).
#[allow(dead_code)]
fn report(
    dir: &Path,
    game: &Game,
    built: Result<Built, String>,
    rom_check: Option<(Option<&Path>, &Paths)>,
) -> Result<Outcome> {
    report_with(dir, game, built, rom_check, false)
}

/// [`report`], with the ship check when `ship`.
fn report_with(
    dir: &Path,
    game: &Game,
    built: Result<Built, String>,
    rom_check: Option<(Option<&Path>, &Paths)>,
    ship: bool,
) -> Result<Outcome> {
    let dir = &dir.canonicalize().unwrap_or_else(|_| dir.to_owned());
    let folder = Folder::of(dir);
    if !folder.root.is_dir() {
        bail!("{} isn't a folder", dir.display());
    }
    let mut r = Report::default();

    // package.toml.
    let pkg = check_package(&folder, &mut r);

    // look.txt.
    let look_path = folder.theme.join(gp_present::looks::LOOK_FILE);
    let look_rel = folder.rel(&look_path);
    let look = match fs::read_to_string(&look_path) {
        Err(_) => {
            r.add(
                Group::Files,
                Level::Problem,
                Some(&look_rel),
                None,
                "there is no look.txt, so the page doesn't see a theme here. Make it with these lines: `gp-look 1`, `id NAME`, `title TITLE`, `art art.txt`",
            );
            None
        }
        Ok(t) => match Look::read(&t) {
            Err(e) => {
                let line = t
                    .lines()
                    .position(|l| e.contains(l.trim()) && !l.trim().is_empty())
                    .map(|i| i + 1);
                r.add(
                    Group::Files,
                    Level::Problem,
                    Some(&look_rel),
                    line,
                    format!("the page can't read it ({e}). It holds `gp-look 1`, then `id NAME` (lowercase letters, digits, - and _), `title TITLE` and `art art.txt`"),
                );
                None
            }
            Ok(l) => {
                if l.art.is_none() {
                    r.add(
                        Group::Files,
                        Level::Problem,
                        Some(&look_rel),
                        None,
                        "it names no rules file, so the page draws nothing of yours. Add the line `art art.txt`",
                    );
                }
                Some(l)
            }
        },
    };

    // art.txt, read by the page's own reader.
    let art_name = look
        .as_ref()
        .and_then(|l| l.art.clone())
        .unwrap_or_else(|| ART_FILE_DEFAULT.to_owned());
    let art_path = folder.theme.join(&art_name);
    let art_rel = folder.rel(&art_path);
    let art_text = fs::read_to_string(&art_path).ok();
    let rules = match &art_text {
        None => {
            r.add(
                Group::Files,
                Level::Problem,
                Some(&art_rel),
                None,
                format!("there is no {art_name}, the rules file look.txt names. Start one with the line `gp-art 1`"),
            );
            None
        }
        Some(t) => match ArtRules::read(t) {
            Ok(rules) => Some(rules),
            Err(e) => {
                let line = e
                    .strip_prefix("art rules line ")
                    .and_then(|s| s.split(':').next())
                    .and_then(|n| n.parse::<usize>().ok());
                let what = match line {
                    Some(_) => e.split_once(": ").map_or(e.as_str(), |x| x.1).to_owned(),
                    None => e.clone(),
                };
                r.add(
                    Group::Files,
                    Level::Problem,
                    Some(&art_rel),
                    line,
                    format!("the page can't read this line ({what}), and refuses the whole theme because of it. Fix the line (site docs, themes.md, lists each rule and its numbers) and check again"),
                );
                None
            }
        },
    };

    // The pictures: each a rule names exists and loads; unused ones.
    let on_disk = files_under(&folder.theme);
    let mut images: BTreeMap<String, Rgba> = BTreeMap::new();
    if let (Some(rules), Some(text)) = (&rules, &art_text) {
        for f in rules.files() {
            let p = folder.theme.join(&f);
            let line = line_of(text, &f);
            if !p.is_file() {
                r.add(
                    Group::Files,
                    Level::Problem,
                    Some(&art_rel),
                    line,
                    format!("names the picture {f}, which isn't in the theme folder, and the page refuses the theme when a picture is missing. Add {} or fix the name", folder.theme_rel(&f)),
                );
                continue;
            }
            if !is_picture(&f) {
                r.add(
                    Group::Files,
                    Level::Problem,
                    Some(&art_rel),
                    line,
                    format!("names {f}, which isn't a picture a browser loads. Save it as PNG"),
                );
                continue;
            }
            if !gp_theme::pix::names_picture(&f.to_ascii_lowercase()) {
                r.add(
                    Group::Files,
                    Level::Note,
                    Some(&folder.theme_rel(&f)),
                    None,
                    "not a PNG or a WebP: a browser loads it, but this check can't measure it. PNG is what the other themes use",
                );
                continue;
            }
            match Rgba::load(&p) {
                Err(e) => r.add(
                    Group::Files,
                    Level::Problem,
                    Some(&folder.theme_rel(&f)),
                    None,
                    format!(
                        "can't be read as a PNG ({}). Save it again as PNG",
                        e.rsplit(": ").next().unwrap_or(&e)
                    ),
                ),
                Ok(img) => {
                    if img.width > MAX_SIDE || img.height > MAX_SIDE {
                        r.add(
                            Group::Files,
                            Level::Warning,
                            Some(&folder.theme_rel(&f)),
                            None,
                            format!("is {} by {} pixels; some phones don't draw a picture over {MAX_SIDE} on a side. Make it smaller", img.width, img.height),
                        );
                    }
                    images.insert(f, img);
                }
            }
        }
        // The scenes the rules name: each one's file and its pictures.
        let built_ok = built.as_ref().ok();
        let scene_files = scene::checks(
            &folder,
            rules,
            &art_rel,
            built_ok.map(|b| b.counters.as_slice()),
            built_ok.map(|b| &b.tune),
            built_ok.filter(|b| b.board.is_some()).map(|_| {
                let [w, h] = gp_look::board::SCREEN_SIZE;
                [i64::from(w), i64::from(h)]
            }),
            &mut r,
        );
        let used: BTreeSet<String> = rules.files().into_iter().chain(scene_files).collect();
        let unused: Vec<&String> = on_disk
            .iter()
            .filter(|f| is_picture(f) && !used.contains(*f))
            .collect();
        if !unused.is_empty() {
            // Each with its size, the largest first: a package ships every
            // file of the folder, so a big one no rule uses is a big cost
            // (GitHub issue 241, 36 MB of element samples).
            let mut sized: Vec<(u64, String)> = unused
                .iter()
                .map(|f| {
                    let p = folder.theme.join(f);
                    let bytes = fs::metadata(&p).map_or(0, |m| m.len());
                    let wh = Rgba::size_of(&p)
                        .map(|(w, h)| format!("{w}x{h}, "))
                        .unwrap_or_default();
                    (
                        bytes,
                        format!("{} ({wh}{})", folder.theme_rel(f), size_words(bytes)),
                    )
                })
                .collect();
            sized.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            let total: u64 = sized.iter().map(|x| x.0).sum();
            const SHOWN: usize = 20;
            let shown: Vec<&str> = sized.iter().take(SHOWN).map(|x| x.1.as_str()).collect();
            r.add(
                Group::Files,
                Level::Note,
                None,
                None,
                format!(
                    "{} picture{} no line of art.txt or of a scene draws, {} together (the page never loads {}, and a package ships {}), the largest first: {}{}",
                    unused.len(),
                    if unused.len() == 1 { "" } else { "s" },
                    size_words(total),
                    if unused.len() == 1 { "it" } else { "them" },
                    if unused.len() == 1 { "it" } else { "them" },
                    shown.join(", "),
                    if unused.len() > shown.len() {
                        format!(", and {} more", unused.len() - shown.len())
                    } else {
                        String::new()
                    }
                ),
            );
        }
        // A stage only for an arcade game's rooms has no planks or rails.
        if let Some(st) = &rules.stage
            && (rules.rooms.is_empty() || !st.levels.is_empty())
        {
            stage_checks(st, text, &art_rel, &mut r);
        }
        twice(text, &art_rel, &mut r);
    }
    let files_ok = r
        .found
        .iter()
        .all(|f| f.group != Group::Files || f.level != Level::Problem);
    if files_ok {
        let n = rules.as_ref().map_or(0, |x| x.files().len());
        r.add(
            Group::Files,
            Level::Ok,
            None,
            None,
            format!("package.toml, look.txt and {art_name} read as the page reads them; {n} pictures named, all there"),
        );
    }

    // The game's pictures, as the page builds them.
    if let (Some(rules), Some(text), Ok(b)) = (&rules, &art_text, &built) {
        names_check(rules, text, &art_rel, b, &mut r);
        if let Some(k) = &b.board {
            board_drawn(rules, &art_rel, k, &mut r);
            painted_rooms(rules, text, &art_rel, k, &mut r);
        }
        copies(rules, text, &art_rel, &images, b, &mut r);
        let tol = game
            .kit
            .as_ref()
            .map(|k| k.tolerance.clone())
            .unwrap_or_default();
        // A body's poses: the pictures the kit's bodies are drawn as.
        let poses: Option<BTreeSet<String>> = game.kit.as_ref().map(|k| {
            k.art
                .iter()
                .filter(|a| a.kind == "sprite" && a.id.starts_with("entity."))
                .filter_map(|a| slot_pictures(k, a, b))
                .flatten()
                .flatten()
                .map(|p| b.file(p).to_owned())
                .collect()
        });
        body_check(
            &tol,
            rules,
            text,
            &art_rel,
            &images,
            b,
            poses.as_ref(),
            &mut r,
        );
    }

    // Where each `pic` line's picture came from.
    if let (Some(rules), Some(text)) = (&rules, &art_text) {
        made_from(
            &folder,
            rules,
            text,
            &art_rel,
            rom_check.map(|(_, p)| p.home.as_path()),
            &mut r,
        );
        frame_checks(&folder, rules, &art_rel, &mut r);
    }

    // The lines added since gp-art 1 began (`#+`).
    if let (Some(rules), Some(text)) = (&rules, &art_text) {
        added_checks(rules, text, &art_rel, game, built.as_ref().ok(), &mut r);
        // Its fonts, and the game's words written in them.
        let present = built.as_ref().ok().map(Built::present);
        let counters = built.as_ref().ok().map(|b| b.counters.as_slice());
        let fonts = fonts::found(&folder.theme, rules, present);
        for f in fonts
            .into_iter()
            .chain(panels::found(rules, &images, present, counters))
        {
            let level = if f.problem {
                Level::Problem
            } else {
                Level::Warning
            };
            let starts = |l: &str| {
                l.strip_prefix(gp_present::art::ADDED)
                    .is_some_and(|l| l.trim_start().starts_with(&f.word))
            };
            let line = if f.word.contains(' ') {
                text.lines().position(starts).map(|i| i + 1)
            } else {
                line_of(text, &f.word)
            };
            r.add(Group::Files, level, Some(&art_rel), line, f.text);
        }
    }

    // Whether the page would offer it, by the page's own rules.
    offered(&folder, pkg.as_ref(), game, built.as_ref().ok(), &mut r);

    // A figure whose two parts are one picture, neither flipped: its
    // original shows two left halves (row figure-part-drawn-mirrored).
    if let Ok((m, _)) = crate::theme::read_model(&game.dir) {
        for w in crate::theme_board_kit::twin_parts_unflipped(&m) {
            r.add(Group::Kit, Level::Warning, None, None, w);
        }
    }

    // Coverage against the kit, then the fit.
    let ruled = rules.as_ref().map(ruled_names).unwrap_or_default();
    match &game.kit {
        // An arcade game drawn by its board: the board's names are what a
        // theme draws, and its sheet what the game shows (above).
        None if built.as_ref().is_ok_and(|b| b.board.is_some()) => {}
        None => r.add(
            Group::Kit,
            Level::Note,
            None,
            None,
            format!(
                "{} has no theme kit yet (themes/kit/kit.toml in its folder), so this check can't say which pictures the game needs or measure how they fit. Make one with `gp theme kit {}`, and run this check again",
                game.title,
                game.dir.display()
            ),
        ),
        Some(kit) => {
            coverage(kit, rules.as_ref(), &ruled, built.as_ref().ok(), &built, &mut r);
            if let (Some(rules), Some(text), Ok(b)) = (&rules, &art_text, &built) {
                fit(kit, rules, text, &art_rel, &images, b, &mut r);
            }
        }
    }
    if let (Some(rules), Some(text)) = (&rules, &art_text) {
        stretch(rules, text, &art_rel, &images, &mut r);
    }

    // The sound: each role's files, as the page plays them.
    if let Some(l) = &look {
        sound::check(&folder, l, &on_disk, game, &mut r);
    }

    // Names the kit denies.
    words(
        &folder,
        pkg.as_ref(),
        look.as_ref(),
        &on_disk,
        art_text.as_deref(),
        game,
        &mut r,
    );

    // ROM data, as `gp template served` checks it.
    if let Some((rom, paths)) = rom_check {
        rom_data(&folder, game, rom, paths, &mut r);
    }

    // Ready to ship from the games repo.
    if ship {
        let name = pkg.as_ref().and_then(|p| p.name.as_deref());
        for f in ship::check(&folder.root, &folder.theme, &game.dir, name) {
            let level = if f.problem { Level::Problem } else { Level::Ok };
            r.add(Group::Ship, level, f.file.as_deref(), None, f.text);
        }
    }

    Ok(finish(&folder, game, pkg.as_ref(), r))
}

/// Whether the page would offer the theme in Settings, Theme, by the code
/// the page runs: its name by the theme list's rule
/// (`gp_web_registry::theme_id_problem`), and its folder as the lift reads
/// a finished look over the game's build (`gp_web_lift::ready_look_offer`).
/// What only the registry knows (that it is published for the game, its
/// namespace granted, no other theme of its name there) is
/// `gp registry check --for`'s.
fn offered(folder: &Folder, pkg: Option<&Pkg>, game: &Game, built: Option<&Built>, r: &mut Report) {
    let Some(name) = pkg.and_then(|p| p.name.as_deref()) else {
        r.add(
            Group::Offered,
            Level::Note,
            None,
            None,
            "package.toml has no name yet, so this check can't say whether the page would offer it: the page names a theme by its package name",
        );
        return;
    };
    let rel = folder.rel(&folder.root.join("package.toml"));
    let id = gp_web_registry::theme_id(name);
    if let Some((reason, detail)) = gp_web_registry::theme_id_problem(name) {
        r.add(
            Group::Offered,
            Level::Problem,
            Some(&rel),
            None,
            format!("the page would leave it out of Settings, Theme, because {reason}. {detail}"),
        );
        return;
    }
    // The game's own theme, checked where it lives, takes nobody's place
    // (GitHub issue 409).
    let shipped = game.dir.join("themes").join(id);
    let own = fs::canonicalize(&shipped)
        .ok()
        .is_some_and(|s| fs::canonicalize(&folder.root).is_ok_and(|f| f == s));
    if shipped.is_dir() && !own {
        r.add(
            Group::Offered,
            Level::Warning,
            Some(&rel),
            None,
            format!("{} ships a theme in themes/{id}, and on the page yours, named `{id}` by its package name, takes that theme's place. Give it a name of its own unless it is meant to replace it", game.title),
        );
    }
    let Some(b) = built else {
        r.add(
            Group::Offered,
            Level::Note,
            None,
            None,
            format!("without the game's build (your ROM) this check can't say whether the page draws it; its name, `{id}`, is one the page can list"),
        );
        return;
    };
    match gp_web_lift::ready_look_offer(
        id,
        &folder.theme,
        &b.art.present_text(),
        b.board.as_ref().map(|k| &k.present),
        true,
    ) {
        Err((reason, detail)) => r.add(
            Group::Offered,
            Level::Problem,
            None,
            None,
            format!("the page would leave it out of Settings, Theme for {}, because {reason} ({detail})", game.title),
        ),
        Ok(lines) if !lines.is_empty() => r.add(
            Group::Offered,
            Level::Warning,
            None,
            None,
            format!("the page would offer it as `{id}`, drawn in part: {}", lines.join("; ")),
        ),
        Ok(_) => r.add(
            Group::Offered,
            Level::Ok,
            None,
            None,
            format!("the page would offer it in Settings, Theme for {} as `{id}`, once it is published for the game; after publishing, `gp registry check REGISTRY --for GAME --theme {name}` asks the registry", game.title),
        ),
    }
}

/// The theme's package fields, when package.toml reads.
struct Pkg {
    name: Option<String>,
    title: Option<String>,
}

fn valid_package_name(n: &str) -> bool {
    let part = |p: &str| {
        p.chars()
            .next()
            .is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            && p.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    };
    n.split_once('/').is_some_and(|(a, b)| part(a) && part(b))
}

/// A name `gp theme look new` gives a theme: one a registry takes
/// (`gp_package::registry::name_ok`) whose last part is a look id
/// (`gp_package::theme_id_ok`) with no `_`, so the look id is that part.
/// A copy made before with an `_` still reads ([`valid_package_name`]).
pub(crate) fn new_theme_name_ok(n: &str) -> bool {
    gp_package::registry::name_ok(n)
        && n.split_once('/')
            .is_some_and(|(_, last)| gp_package::theme_id_ok(last) && !last.contains('_'))
}

/// The nearest name [`new_theme_name_ok`] takes: lowercase, every other
/// character a `-`, `local/` when there is no namespace, and a last part
/// starting with a letter.
pub(crate) fn fixed_theme_name(n: &str) -> String {
    let fix = |s: &str| -> String {
        let s: String = s
            .chars()
            .map(|c| match c.to_ascii_lowercase() {
                c @ ('a'..='z' | '0'..='9' | '-') => c,
                _ => '-',
            })
            .collect();
        s.trim_matches('-').to_owned()
    };
    let (ns, last) = n.split_once('/').unwrap_or(("local", n));
    let ns = match fix(ns) {
        s if s.is_empty() => "local".to_owned(),
        s => s,
    };
    let last = fix(&last.replace('/', "-"));
    let last = if last.starts_with(|c: char| c.is_ascii_lowercase()) {
        last
    } else {
        format!("t-{last}").trim_end_matches('-').to_owned()
    };
    format!("{ns}/{last}")
}

fn valid_version(v: &str) -> bool {
    let core = v.split(['-', '+']).next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

fn check_package(folder: &Folder, r: &mut Report) -> Option<Pkg> {
    let p = folder.root.join("package.toml");
    let rel = folder.rel(&p);
    let Ok(text) = fs::read_to_string(&p) else {
        r.add(
            Group::Files,
            Level::Problem,
            Some(&rel),
            None,
            "there is no package.toml beside theme/, so the theme can't be published. `gp theme look new` writes one; it holds [package] with name, version, kind = \"content\", title and license",
        );
        return None;
    };
    let t: toml::Table = match text.parse() {
        Ok(t) => t,
        Err(e) => {
            let line = e.span().map(|s| text[..s.start].lines().count().max(1));
            r.add(
                Group::Files,
                Level::Problem,
                Some(&rel),
                line,
                format!("isn't valid TOML ({}). Fix that line", e.message()),
            );
            return None;
        }
    };
    let line = |k: &str| {
        text.lines()
            .position(|l| {
                l.trim_start().starts_with(k)
                    && l[l.find(k).unwrap_or(0) + k.len()..]
                        .trim_start()
                        .starts_with('=')
            })
            .map(|i| i + 1)
    };
    let Some(pk) = t.get("package").and_then(|v| v.as_table()) else {
        r.add(
            Group::Files,
            Level::Problem,
            Some(&rel),
            None,
            "has no [package] table. Add one with name, version, kind = \"content\", title and license",
        );
        return None;
    };
    let get = |k: &str| pk.get(k).and_then(|v| v.as_str()).map(str::to_owned);
    let mut bad =
        |k: &str, what: String| r.add(Group::Files, Level::Problem, Some(&rel), line(k), what);
    let name = get("name");
    match &name {
        None => bad("name", "has no name. Add `name = \"NAMESPACE/NAME\"` (your GitHub name and the theme's, lowercase)".into()),
        Some(n) if !valid_package_name(n) => bad("name", format!("name `{n}` isn't NAMESPACE/NAME in lowercase letters, digits, - and _ (like you/dusk). Change it")),
        _ => {}
    }
    match get("version") {
        None => bad(
            "version",
            "has no version. Add `version = \"0.1.0\"`".into(),
        ),
        Some(v) if !valid_version(&v) => bad(
            "version",
            format!("version `{v}` isn't three numbers like 0.1.0. Change it"),
        ),
        _ => {}
    }
    match get("kind") {
        Some(k) if k == "content" => {}
        Some(k) => bad(
            "kind",
            format!("kind is `{k}`; a theme's is \"content\". Change it to `kind = \"content\"`"),
        ),
        None => bad("kind", "has no kind. Add `kind = \"content\"`".into()),
    }
    let title = get("title").filter(|t| !t.trim().is_empty());
    if title.is_none() {
        bad(
            "title",
            "has no title. Add `title = \"...\"`: the name players see".into(),
        );
    }
    if get("license")
        .or_else(|| get("licence"))
        .is_none_or(|l| l.trim().is_empty())
    {
        bad("license", "has no license. Add `license = \"CC-BY-4.0\"` (or the licence you choose for your pictures)".into());
    }
    Some(Pkg { name, title })
}

/// The stage rules: pieces the builder needs and `put`s of pieces that
/// aren't there.
fn stage_checks(
    st: &gp_present::art::stage::StageRules,
    text: &str,
    art_rel: &str,
    r: &mut Report,
) {
    let has = |n: &str| st.pieces.iter().any(|p| p.0 == n);
    for (piece, what) in [("plank", "platforms"), ("rail", "ladders")] {
        if !has(piece) {
            r.add(
                Group::Files,
                Level::Warning,
                Some(art_rel),
                line_of(text, "stage"),
                format!("the stages have no `stage_piece {piece}`, so their {what} aren't drawn. Add one"),
            );
        }
    }
    for l in &st.levels {
        if l.rope.is_some() && !has("rope") {
            r.add(Group::Files, Level::Warning, Some(art_rel), line_of(text, &l.level), format!("{} finds ropes, but there is no `stage_piece rope`, so they aren't drawn. Add one", l.level));
        }
        if !l.lumps.is_empty() && !has("lump") {
            r.add(Group::Files, Level::Warning, Some(art_rel), line_of(text, &l.level), format!("{} has `lump` lines, but there is no `stage_piece lump`, so they aren't drawn. Add one", l.level));
        }
        for (name, _) in &l.put {
            if !has(name) {
                r.add(Group::Files, Level::Problem, Some(art_rel), line_of(text, name), format!("`put {name}` names a piece no `stage_piece` line gives, and the page passes over it. Add `stage_piece {name} ART W H` or fix the name"));
            }
        }
    }
}

/// A game's picture two `pic` lines draw: the page keeps the last.
fn twice(text: &str, art_rel: &str, r: &mut Report) {
    let mut lines: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, l) in text.lines().enumerate() {
        let mut w = l.split_whitespace();
        if w.next() == Some("pic")
            && let Some(b) = w.next()
        {
            lines.entry(b).or_default().push(i + 1);
        }
    }
    let twice: Vec<(&str, Vec<usize>)> = lines.into_iter().filter(|(_, v)| v.len() > 1).collect();
    if twice.is_empty() {
        return;
    }
    let shown: Vec<String> = twice
        .iter()
        .take(5)
        .map(|(b, v)| {
            let v: Vec<String> = v.iter().map(usize::to_string).collect();
            format!("{b} (lines {})", v.join(", "))
        })
        .collect();
    r.add(
        Group::Files,
        Level::Warning,
        Some(art_rel),
        twice.first().and_then(|x| x.1.first().copied()),
        format!(
            "{} of the game's pictures have more than one `pic` line, and the page uses only the last of each: {}{}. Keep one line for each",
            twice.len(),
            shown.join("; "),
            if twice.len() > shown.len() { "; ..." } else { "" }
        ),
    );
}

/// The `#+` lines: one the page can't read (passed over, so the theme
/// draws without it), a region the game's level kit doesn't name, a
/// `hud_over` row with no HUD text in the background, and what a page
/// built before the lines does with them.
fn added_checks(
    rules: &ArtRules,
    text: &str,
    art_rel: &str,
    game: &Game,
    b: Option<&Built>,
    r: &mut Report,
) {
    for (line, said) in &rules.skipped {
        let word = said
            .strip_prefix(gp_present::art::ADDED)
            .and_then(|x| x.split_whitespace().next())
            .unwrap_or("");
        let why = match word {
            "draw_scale" => "`#+ draw_scale` takes one whole number from 1 to 16, no larger than the theme's `scale`: the scale the page draws the theme at when no scale is picked".to_owned(),
            "hud_over" => "`#+ hud_over` takes no row or rows of the HUD, each a number from 0 to 63 (8 pixels each from the screen's top)".to_owned(),
            "in" => "`#+ in` takes a region's name (lowercase letters, digits, - and _) and then a whole `pic` or `timed` line".to_owned(),
            "on" => "`#+ on` takes one or more of the game's screens and then a whole `pic`, `timed`, `also` or `under` line".to_owned(),
            "also" => "`#+ also` takes a whole `also` line: the game's picture, the art, its size W H and its offset DX DY, then any of from=A, to=B and every=N, each a whole number of frames".to_owned(),
            "under" => "`#+ under` comes after the `stage` line and takes an entity (the ENTITY of its bodies' pictures, sprite-ENTITY-CODE), its offset DX DY in screen pixels (from the middle of the body's box to the piece's middle, and from the box's bottom to the piece's top), then each piece of its cycle with the game frames it holds, PIECE:FRAMES (1 or more)".to_owned(),
            "room" => "`#+ room` takes one or more screens, after the `stage` line".to_owned(),
            "room_cells" => "`#+ room_cells` takes a new class's name (lowercase letters, digits, - and _) after a `#+ room` line, then its tests: tile=N or tile=LO-HI, bank=N, prio=N (0 to 3), share=P (1 to 100), !CLASS for a class given before, and colour tests such as r>g+40".to_owned(),
            "room_fill" | "room_box" => format!("`#+ {word}` takes a class its room gives and a piece"),
            "room_at" => "`#+ room_at` takes a class its room gives, a piece and its offset from each cell, DX DY in screen pixels".to_owned(),
            "room_run" => "`#+ room_run` takes a class its room gives and three pieces, left, middle and right, `-` for none".to_owned(),
            "room_react" => "`#+ room_react` takes a class its room gives, its offset DX DY in screen pixels, then each piece of its cycle with the game frames it holds, PIECE:FRAMES (1 or more), and no pick=".to_owned(),
            "room_react_when" => "`#+ room_react_when` comes after a `#+ room_react` and takes a piece and one or more tests, COUNTER CMP VALUE, CMP one of < <= == != >= >".to_owned(),
            "room_react_drift" => "`#+ room_react_drift` comes once after a `#+ room_react` and takes VX VY, the screen pixels it moves (whole numbers from -64 to 64, not both 0), and PER, the game frames each move takes (1 or more)".to_owned(),
            "room_react_stagger" => "`#+ room_react_stagger` comes once after a `#+ room_react` and takes N, the game frames (1 or more) each placement's cycle is further on than the one before it, then nothing or the word `rows`, for N frames further on for each row of cells down the screen instead".to_owned(),
            "scene" => "`#+ scene` takes a new scene's name (lowercase letters, digits, - and _), its file in the theme folder, and then nothing or the word `settings` and the title of its row on the settings screen".to_owned(),
            "scene_when" => "`#+ scene_when` comes after its scene's `#+ scene` line and takes the scene's name, then nothing or the word `once`, then one or more tests of the model's counters, COUNTER CMP VALUE, CMP one of < <= == != >= >, with nothing before them or `after` tests `then` before them".to_owned(),
            "when" => "`#+ when` takes one or more tests of the model's counters, COUNTER CMP VALUE, CMP one of < <= == != >= >, and then a whole `pic`, `timed` or `also` line".to_owned(),
            "room_place" => "`#+ room_place` takes a class its room gives, a lane and a distance (whole numbers), `over` or `under`, then nothing or the word `unplaced`".to_owned(),
            "room_scroll" => "`#+ room_scroll` takes one piece (no `a|b` list) after a `#+ room` line, the stage pixels it slides, DX (negative for left), and the game frames each slide takes, EVERY (1 or more), once for a piece in a room".to_owned(),
            "sprite" => "`#+ sprite` takes a new sprite's name (lowercase letters, digits, - and _), then nothing or `depth N`".to_owned(),
            "sprite_anchor" => "`#+ sprite_anchor` comes after its sprite's `#+ sprite` line and takes the sprite's name and one or more of the game's pictures".to_owned(),
            "sprite_input" => "`#+ sprite_input` comes after its sprite's `#+ sprite` line and takes the sprite's name, a new input's name (lowercase letters, digits, - and _, not a number) and one of `pose PICTURE...`, `claim PICTURE at DX Y0..Y1 [left DX]`, `count PICTURE at DX Y0..Y1 [left DX]` or `counter COUNTER`".to_owned(),
            "sprite_depth" => "`#+ sprite_depth` comes after its sprite's inputs and takes the sprite's name, a depth N, then `on` and its inputs (`drinking` or `a|b`)".to_owned(),
            "sprite_frame" => "`#+ sprite_frame` comes after its sprite's `#+ sprite` line and takes the sprite's name, a frame number from 1 not given before (with `left` after it, one not given a left picture before), the art, its size W H and its offset DX DY".to_owned(),
            "sprite_slot" => "`#+ sprite_slot` takes a sprite or a slot of one given before (`guest` or `guest/mug`), a new slot's name, a sprite given before, then any of `under`, `at DX DY`, `on INPUT|INPUT...` and `frame INPUT`, `frame K`, `frame board`, `frame every N` or `frame age [N]`, each once".to_owned(),
            "font" => "`#+ font` takes a new font's name (letters, digits, - and _) and its file in the theme folder".to_owned(),
            "font_licence" => "`#+ font_licence` comes after its font's `#+ font` line and takes the font's name and the licence in words (`gp theme look fonts THEME` lists each)".to_owned(),
            "type" => "`#+ type` comes after its font's `#+ font` line and takes what is written (`hud`, `hud:N`, `screen`, `text` or `text:NAME`), the font's name, its size in game pixels (to a sixteenth, up to 512), its color as RRGGBB, then nothing or one of `left`, `center`, `right`, then nothing or `own_size`, for words that are one size wherever a view puts them".to_owned(),
            "type_edge" => "`#+ type_edge` takes what is written (`hud`, `hud:N`, `screen`, `text` or `text:NAME`), the outline's color as RRGGBB and its width in game pixels (to a sixteenth, up to 4)".to_owned(),
            "type_pop" => "`#+ type_pop` takes what is written (`hud`, `hud:N`, `screen`, `text` or `text:NAME`) and a counter's name (letters, digits, - and _)".to_owned(),
            "far_layer" => "`#+ far_layer` takes the game's screen (`-` for every one), a name, the art, its size W H and its place X Y in game pixels, its rates ALONG ACROSS (0 to 4096, 1024 moves with the level), `none`, `along`, `across` or `both` (a side that repeats is 8 pixels or more), then `behind`, `over`, `front` or `lane LANE DISTANCE`, and nothing or `turn HEADING PITCH`, how it slides with a camera's view (0 to 4096, 1024 stays on the horizon)".to_owned(),
            "sky" => "`#+ sky` takes a level's picture (`-` for every one), then nothing or the box that is sky, X Y W H in game pixels from the level's top left".to_owned(),
            "ray" => "`#+ ray` comes after the `#+ view radial` line and takes a lane not given before and its angle, whole numbers".to_owned(),
            "turned" => "`#+ turned` takes one or more of the game's pictures".to_owned(),
            "piece_turned" => "`#+ piece_turned` comes after its piece's `#+ piece` line and takes the piece's screen and its name".to_owned(),
            "piece_base" => "`#+ piece_base` comes after its piece's `#+ piece` line and takes the piece's screen, its name, the line it stands on, X1 Y1 X2 Y2 in game pixels from its top left, and how tall it is (0 or more)".to_owned(),
            "faces" => "`#+ faces` takes the game's picture, which way its body faces (a number, `x`, `y`, `field:NAME` or `counter:NAME`) and how much of it is a whole turn".to_owned(),
            "angle" => "`#+ angle` takes the game's picture, how far round its body it is seen from (0 to 359 degrees, 90 its right side), the art, its size W H and its place DX DY from the body's top left, then nothing or `flip`".to_owned(),
            "panel" => "`#+ panel` takes a new panel's name (letters, digits, - and _), its picture, the whole picture's size W H in game pixels, how wide its edges are, LEFT RIGHT TOP BOTTOM, with a middle left between them, then nothing or one of `stretch` and `repeat` (a middle that repeats is 4 pixels at least each way)".to_owned(),
            "panel_on" => "`#+ panel_on` comes after its panel's `#+ panel` line and takes the words it is under (`hud`, `hud:N`, `screen`, `text` or `text:NAME`), the panel's name, then any of pad=LEFT,RIGHT,TOP,BOTTOM (-1024 to 1024) and least=W (1 to 1024), in game pixels".to_owned(),
            "panel_at" => "`#+ panel_at` comes after its panel's `#+ panel` line and takes the panel's name, its place X Y from the screen's corner (-1024 to 1024) and its size W H (to 1024, no smaller than its corners) in game pixels, then nothing or `when` and one or more tests of the model's counters, COUNTER CMP VALUE, CMP one of < <= == != >= >".to_owned(),
            "" => "it says nothing after `#+`".to_owned(),
            w => format!("no page knows `#+ {w}`; the lines are `#+ draw_scale`, `#+ hud_over`, `#+ in`, `#+ on`, `#+ with`, `#+ when`, `#+ scene`, `#+ scene_when`, `#+ under`, the sprite lines (`#+ sprite`, `sprite_depth`, `sprite_anchor`, `sprite_input`, `sprite_frame`, `sprite_slot`) and the room lines (`#+ room`, `room_cells`, `room_fill`, `room_run`, `room_box`, `room_at`, `room_react`, `room_react_when`, `room_react_drift`, `room_react_stagger`, `room_scroll`, `room_front`, `room_place`, `room_mask`), `#+ recolor`, `#+ far_layer`, `#+ sky`, a font's (`#+ font`, `font_licence`, `type`) and a panel's (`#+ panel`, `panel_on`, `panel_at`)"),
        };
        r.add(
            Group::Files,
            Level::Problem,
            Some(art_rel),
            Some(*line),
            format!("the page can't read this line ({why}), and passes over it, so the theme is drawn without it. Fix the line and check again"),
        );
    }
    // The sprites' lines that read but don't hold together: a frame a
    // slot shows and its sprite hasn't got, an input not there, a loop, a
    // part nothing holds (GitHub issue 169).
    for (line, said) in gp_present::art::sprite::problems(&rules.sprites) {
        r.add(
            Group::Files,
            Level::Problem,
            Some(art_rel),
            Some(line),
            format!("{said}. Fix the sprite's lines and check again"),
        );
    }
    // A draw scale over the theme's own: the page draws the theme at its
    // own scale, as if the line were not there.
    if let Some(d) = rules.draw_scale.filter(|d| *d > rules.scale) {
        r.add(
            Group::Files,
            Level::Problem,
            Some(art_rel),
            text.lines()
                .position(|l| l.trim_start().starts_with("#+ draw_scale"))
                .map(|i| i + 1),
            format!(
                "`#+ draw_scale {d}` is over the theme's `scale {}`: a theme can be drawn no larger than its pictures were made, so the page draws it at {} as if the line were not there. Say a scale from 1 to {}, or take the line out",
                rules.scale, rules.scale, rules.scale
            ),
        );
    }
    for region in rules.regions() {
        let line = line_of(text, region);
        match &game.regions {
            Some(named) if named.iter().any(|n| n == region) => {}
            Some(named) => r.add(
                Group::Kit,
                Level::Problem,
                Some(art_rel),
                line,
                format!(
                    "names the region `{region}`, which {}'s level kit doesn't name, so the page never draws these lines. The kit names {}",
                    game.title,
                    if named.is_empty() { "none".to_owned() } else { named.join(", ") }
                ),
            ),
            None => r.add(
                Group::Kit,
                Level::Problem,
                Some(art_rel),
                line,
                format!(
                    "names the region `{region}`, but {} has no level kit to name regions of its stage, so the page never draws these lines. Leave them out, or name the region in its level-kit/rules.toml and run gp level kit",
                    game.title
                ),
            ),
        }
    }
    if let (Some(over), Some(b)) = (&rules.hud_over, b) {
        let present = &b.art.present;
        let line = line_of(text, "hud_over");
        let layer = present.levels.iter().any(|l| l.hud_layer.is_some());
        let rows: BTreeSet<i64> = present
            .hud
            .iter()
            .flat_map(|h| h.fields.iter())
            .filter(|f| f.palette < 4)
            .map(|f| i64::from(f.at[1]))
            .collect();
        if !layer && rows.is_empty() {
            r.add(
                Group::Kit,
                Level::Warning,
                Some(art_rel),
                line,
                format!("{} has no HUD layer and no HUD text in the background (a HUD drawn as sprites is over the bodies already), so `#+ hud_over` changes nothing", game.title),
            );
        } else if !layer {
            let empty: Vec<String> = over
                .iter()
                .filter(|x| !rows.contains(x))
                .map(i64::to_string)
                .collect();
            if !empty.is_empty() {
                r.add(
                    Group::Kit,
                    Level::Warning,
                    Some(art_rel),
                    line,
                    format!(
                        "`#+ hud_over` names row {} where {} draws no HUD text in the background (its rows: {}), so it changes nothing there",
                        empty.join(", "),
                        game.title,
                        rows.iter().map(i64::to_string).collect::<Vec<_>>().join(", ")
                    ),
                );
            }
        }
    }
    // A `#+ when` line's counter the model hasn't got: its tests never
    // hold, so its picture is never drawn.
    if let Some(b) = b {
        for c in rules.when_names() {
            if b.counters.iter().any(|n| n == c) {
                continue;
            }
            let near = gp_theme::slots::nearest(c, b.counters.iter());
            r.add(
                Group::Kit,
                Level::Problem,
                Some(art_rel),
                when_line(text, c),
                format!(
                    "a `#+ when` line tests the counter `{c}`, which {}'s model hasn't got, so the test never holds and the page never draws the line's picture{}. The model's counters: {}",
                    game.title,
                    near.map_or_else(String::new, |n| format!(" (did you mean `{n}`?)")),
                    if b.counters.is_empty() { "none".to_owned() } else { b.counters.join(", ") }
                ),
            );
        }
    }
    let used = rules.hud_over.is_some()
        || !rules.when_counters.is_empty()
        || !rules.scenes.is_empty()
        || !rules.regions().is_empty()
        || !rules.rooms.is_empty()
        || !rules.on_screen.is_empty()
        || !rules.under.is_empty();
    if used {
        r.add(
            Group::Files,
            Level::Note,
            Some(art_rel),
            line_of(text, gp_present::art::ADDED),
            "uses `#+` lines, which a page built before them takes for notes: there the theme is still offered, with the HUD's text under the bodies and each body's full picture everywhere, and the board's own screens where it builds rooms",
        );
    }
}

/// The first `#+ when` line that tests counter `counter`, from 1.
fn when_line(text: &str, counter: &str) -> Option<usize> {
    text.lines()
        .position(|l| {
            let mut w = l.split_whitespace();
            w.next() == Some(gp_present::art::ADDED)
                && w.next() == Some("when")
                && w.step_by(3)
                    .take_while(|x| !matches!(*x, "pic" | "timed" | "also"))
                    .any(|x| x == counter)
        })
        .map(|i| i + 1)
}

/// The game's pictures a rule draws: `pic` and `timed` pictures.
fn ruled_names(rules: &ArtRules) -> BTreeSet<String> {
    let mut s: BTreeSet<String> = rules.pics.iter().map(|p| p.build.clone()).collect();
    s.extend(rules.timed.iter().map(|t| t.build.clone()));
    if let Some(st) = &rules.stage {
        s.extend(st.levels.iter().map(|l| l.level.clone()));
    }
    // A screen a `#+ room` builds from pieces is drawn, as a `pic` line's.
    s.extend(rules.rooms.iter().flat_map(|r| r.screens.iter().cloned()));
    // So is a screen a version 2 room's pieces draw in place of the
    // board's own (GitHub issue 305).
    s.extend(rules.depth.replaced().into_iter().map(str::to_owned));
    s
}

/// Every name of the game's pictures or levels the rules give, against
/// the game's build: one it hasn't got, the page passes over. And the
/// page's own resolution of the rules.
fn names_check(rules: &ArtRules, text: &str, art_rel: &str, b: &Built, r: &mut Report) {
    let have = b.names();
    // The page's own lookup: the names gp_present::art passes over.
    let pictures: Vec<&str> = have.iter().copied().collect();
    let mut unknown: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    for n in rules.passed_over(&pictures) {
        unknown
            .entry(line_of(text, n).unwrap_or(0))
            .or_default()
            .push(n);
    }
    // The pose sequences its `#+ play` lines name (GitHub issue 336).
    for n in rules.plays_passed_over(b.present()) {
        let line = text.lines().position(|l| {
            let w: Vec<&str> = l.split_whitespace().take(4).collect();
            w.join(" ") == format!("{} play {n}", gp_present::art::ADDED)
        });
        r.add(
            Group::Kit,
            Level::Problem,
            Some(art_rel),
            line.map(|i| i + 1),
            format!(
                "names a sequence this game doesn't have (`{n}`), and the page passes over it. Use an entity of model.toml and a name of its `plays`"
            ),
        );
    }
    // The bursts its `#+ emitter` lines name (GitHub issue 337).
    for n in rules.emitters_passed_over(b.present()) {
        let line = text.lines().position(|l| {
            let mut w = l.split_whitespace();
            [w.next(), w.next(), w.next()]
                == [Some(gp_present::art::ADDED), Some("emitter"), Some(n)]
        });
        r.add(
            Group::Kit,
            Level::Problem,
            Some(art_rel),
            line.map(|i| i + 1),
            format!(
                "is an emitter (`{n}`) no effect of this game starts, so nothing draws it. Use the `emitter` of one of model.toml's `present.effects`"
            ),
        );
    }
    // The level pictures a view that places what it draws leaves out
    // (GitHub issue 358).
    for name in unseen_levels(rules, b.present()) {
        r.add(
            Group::Kit,
            Level::Warning,
            Some(art_rel),
            line_of(text, name),
            format!(
                "gives `{name}` a picture, and the theme's view puts everything at a place, so the level's own picture is not drawn. Draw it behind every lane with a `#+ piece {name} NAME ART W H X Y - 0 under` line, or name the screen on a `#+ view_cuts` line to have it drawn with no view"
            ),
        );
    }
    // The far layers no level lets be seen (GitHub issue 338).
    if b.board.is_none() {
        let (levels, idle) = level_pictures(&b.art, rules);
        for name in idle {
            r.add(
                Group::Kit,
                Level::Warning,
                Some(art_rel),
                text.lines()
                    .position(|l| {
                        l.split_whitespace().take(3).collect::<Vec<_>>()
                            == [gp_present::art::ADDED, "sky", name.as_str()]
                    })
                    .map(|i| i + 1),
                format!(
                    "is a sky (`{name}`) with nothing to make clear: no level it names is drawn by the game's own picture with a pixel of the level's clear color in its boxes"
                ),
            );
        }
        for (name, screens) in far_covered(rules, &levels) {
            r.add(
                Group::Kit,
                Level::Problem,
                Some(art_rel),
                line_of(text, name),
                format!(
                    "is a far layer (`{name}`) behind the level, and nothing of it is seen: the picture of {} has no clear pixel. Say where the level is sky (`#+ sky {}`), give the level a picture of the theme's with a clear sky (a `pic` line), or stand the layer `over` it",
                    screens.join(", "),
                    screens[0]
                ),
            );
        }
    }
    let known: Vec<String> = have.iter().map(|s| (*s).to_owned()).collect();
    for (line, names) in &unknown {
        // Each name with the game's nearest, the likely typo's fix.
        let said: Vec<String> = names
            .iter()
            .map(|n| match gp_theme::slots::nearest(n, known.iter()) {
                Some(near) => format!("{n}, nearest {near}"),
                None => (*n).to_owned(),
            })
            .collect();
        let how = if b.board.is_some() {
            "Use the names of the pictures its board draws: a screen by its slot (as the game's model names it), a sprite as sprite-ENTITY-CODE with the picture code in hex, a counter's digits as counter-NAME-D and its repeated tile as counter-NAME (`gp theme look sheet` lists those the game shows)"
        } else {
            "Use the game's own picture names (frame-N-K.png, glyph-..., level-NAME.png, as the lines for the kit's slots give them)"
        };
        r.add(
            Group::Kit,
            Level::Problem,
            Some(art_rel),
            (*line > 0).then_some(*line),
            format!(
                "names {} this game doesn't have ({}), and the page passes over {}. {how}",
                if names.len() == 1 {
                    "a picture"
                } else {
                    "pictures"
                },
                said.join("; "),
                if names.len() == 1 { "it" } else { "them" },
            ),
        );
    }
    for (line, said) in under_problems(rules, &pictures) {
        r.add(Group::Kit, Level::Problem, Some(art_rel), Some(line), said);
    }
    if let Some(k) = &b.board {
        board_seen(rules, text, art_rel, k, r);
        if let Some(a) = &b.board_art {
            room_checks(rules, text, art_rel, a, k.seen.as_ref(), r);
        }
    }
    if let Err(e) = gp_present::art::Art::new(rules.clone(), b.present()) {
        r.add(Group::Kit, Level::Problem, Some(art_rel), None, format!("the page refuses these rules for this game: {e}. Check the picture names against the game's"));
    }
}

/// Each level's picture as the build has it, by name, and whether it has a
/// pixel that is not solid once the rules' skies are clear; and the names on
/// `#+ sky` lines that make nothing clear.
fn level_pictures<'a>(
    art: &'a gp_look::present::Art,
    rules: &ArtRules,
) -> (Vec<(&'a str, bool)>, Vec<String>) {
    let skies = gp_present::art::Art::new(rules.clone(), &art.present)
        .map_or_else(|_| Vec::new(), |a| a.skies(&art.present));
    let mut cleared = Vec::new();
    let levels = art
        .present
        .levels
        .iter()
        .filter_map(|l| {
            let n = l.picture?;
            let p = art.pictures.get(n as usize)?;
            let clear = Rgba::from_png(&p.png).is_ok_and(|mut i| {
                for s in skies.iter().filter(|s| s.pic == n) {
                    if s.clear(&mut i.pixels, i.width as usize) > 0 {
                        cleared.push(p.file.as_str());
                    }
                }
                i.pixels.iter().any(|c| c[3] < 255)
            });
            Some((p.file.as_str(), clear))
        })
        .collect();
    let mut idle: Vec<String> = Vec::new();
    for s in &rules.depth.skies {
        let holds = match &s.screen {
            Some(name) => cleared.contains(&name.as_str()),
            None => !cleared.is_empty(),
        };
        let name = s.screen.as_deref().unwrap_or("-");
        if !holds && !idle.iter().any(|n| n == name) {
            idle.push(name.to_owned());
        }
    }
    (levels, idle)
}

/// The level pictures the rules give a picture of the theme's that a view
/// that places never draws.
fn unseen_levels<'a>(rules: &'a ArtRules, p: &gp_present::Present) -> Vec<&'a str> {
    let depth = &rules.depth;
    if depth.placing.is_none() {
        return Vec::new();
    }
    let level = |n: &str| {
        p.levels
            .iter()
            .filter_map(|l| p.pictures.get(l.picture? as usize))
            .any(|x| x.file == n)
    };
    rules
        .pics
        .iter()
        .map(|r| r.build.as_str())
        .filter(|n| level(n) && !depth.cuts.iter().any(|c| c == n))
        .collect()
}

/// The far layers behind the level that every level they are on covers, each
/// with those levels: a stage has a backdrop, and a level the theme gives no
/// picture is drawn by the build's (`levels`: its name, and whether it has a
/// clear pixel).
fn far_covered<'a>(
    rules: &'a ArtRules,
    levels: &[(&'a str, bool)],
) -> Vec<(&'a str, Vec<&'a str>)> {
    let covers = |name: &str, clear: bool| {
        let staged = rules
            .stage
            .as_ref()
            .is_some_and(|s| s.levels.iter().any(|l| l.level == name));
        let own = !rules.pics.iter().any(|p| p.build == name)
            && !rules.depth.replaced().contains(&name)
            && rules.depth.placing.is_none();
        staged || (own && !clear)
    };
    rules
        .depth
        .far
        .iter()
        .filter(|f| f.stand == gp_present::art::far::Stand::Behind)
        .filter_map(|f| {
            let on: Vec<_> = levels
                .iter()
                .filter(|(n, _)| f.screen.as_deref().is_none_or(|s| s == *n))
                .collect();
            (!on.is_empty() && on.iter().all(|(n, clear)| covers(n, *clear)))
                .then(|| (f.name.as_str(), on.iter().map(|(n, _)| *n).collect()))
        })
        .collect()
}

/// An arcade game's rooms (`#+ room`), built as the page builds them from
/// the screens in the person's lift: a rule whose class found no cell on
/// a screen the game shows (every screen of its looks, or with a sheet
/// those it showed) draws nothing there, a screen's cells no class of its
/// room takes show the stage's flat backdrop (a warning a screen), and a
/// piece no `stage_piece` gives is passed over.
fn room_checks(
    rules: &ArtRules,
    text: &str,
    art_rel: &str,
    a: &gp_look::board::BoardArt,
    seen: Option<&BTreeMap<String, u64>>,
    r: &mut Report,
) {
    if rules.rooms.is_empty() {
        return;
    }
    let Ok(theme) = a.theme(text) else { return };
    let pieces: BTreeSet<&str> = rules
        .stage
        .iter()
        .flat_map(|st| st.pieces.iter().map(|p| p.0.as_str()))
        .collect();
    let shown = |screen: &str| seen.is_none_or(|s| s.contains_key(screen));
    for (line, class, screens) in theme.empty_rooms(&shown) {
        r.add(
            Group::Kit,
            Level::Problem,
            Some(art_rel),
            Some(line),
            format!(
                "its class `{class}` found no cell on {}, which the game shows, so it draws nothing there. Change the class's tests (its `#+ room_cells` line) to what that screen draws, by tile, bank or colour, or move the line to a room without that screen",
                screens.join(", ")
            ),
        );
    }
    // A cell no class of its room takes shows the stage's flat backdrop
    // (check-unruled-cells): one warning a screen the game shows.
    for built in theme.rooms.iter().filter(|b| shown(&b.screen)) {
        let (Some(room), Some(cells)) = (
            theme.art.rules.rooms.get(built.room),
            a.screen_cells(&built.screen),
        ) else {
            continue;
        };
        let classes = gp_present::art::room::classify(room, &cells);
        if let Some(said) = cells::unruled_text(&built.screen, &cells, &classes) {
            r.add(
                Group::Kit,
                Level::Warning,
                Some(art_rel),
                room_line(text, &built.screen),
                said,
            );
        }
    }
    for room in &rules.rooms {
        for place in &room.places {
            let missing: Vec<&str> = place
                .pieces()
                .into_iter()
                .filter(|p| !pieces.contains(p))
                .collect();
            if !missing.is_empty() {
                r.add(
                    Group::Kit,
                    Level::Problem,
                    Some(art_rel),
                    Some(place.line),
                    format!(
                        "names {} no `stage_piece` line gives, and the page passes over {}. Add `stage_piece NAME ART W H` or fix the name",
                        missing.join(", "),
                        if missing.len() == 1 { "it" } else { "them" }
                    ),
                );
            }
        }
    }
    for (line, said) in scroll_problems(rules) {
        r.add(Group::Kit, Level::Problem, Some(art_rel), Some(line), said);
    }
}

/// The art.txt line of the first `#+ room` naming `screen`.
fn room_line(text: &str, screen: &str) -> Option<usize> {
    text.lines()
        .position(|l| {
            let mut w = l.split_whitespace();
            w.next() == Some("#+") && w.next() == Some("room") && w.any(|x| x == screen)
        })
        .map(|i| i + 1)
}

/// What is wrong with the `#+ under` lines, each with its line: a piece no
/// `stage_piece` line gives draws nothing on its frames, and an entity
/// none of the game's pictures (`pictures`) is a body of draws nothing at
/// all.
fn under_problems(rules: &ArtRules, pictures: &[&str]) -> Vec<(usize, String)> {
    let pieces: BTreeSet<&str> = rules
        .stage
        .iter()
        .flat_map(|st| st.pieces.iter().map(|p| p.0.as_str()))
        .collect();
    // The entities the game's bodies are of: sprite-ENTITY-CODE.
    let entities: BTreeSet<&str> = pictures
        .iter()
        .filter_map(|n| n.strip_prefix("sprite-")?.rsplit_once('-'))
        .filter(|(e, _)| pictures.iter().any(|n| gp_present::art::of_entity(n, e)))
        .map(|(e, _)| e)
        .collect();
    let mut out = Vec::new();
    for u in &rules.under {
        let mut missing: Vec<&str> = Vec::new();
        for (p, _) in &u.cycle {
            if !pieces.contains(p.as_str()) && !missing.contains(&p.as_str()) {
                missing.push(p);
            }
        }
        if !missing.is_empty() {
            out.push((
                u.line,
                format!(
                    "names {} no `stage_piece` line gives, and the page draws nothing on {} frames. Add `stage_piece NAME ART W H` or fix the name",
                    missing.join(", "),
                    if missing.len() == 1 { "its" } else { "their" }
                ),
            ));
        }
        if !entities.contains(u.entity.as_str()) {
            let have: Vec<&str> = entities.iter().copied().collect();
            out.push((
                u.line,
                format!(
                    "names the entity `{}`, which this game draws no body of (no picture named sprite-{}-CODE), so the page draws nothing under it. {}",
                    u.entity,
                    u.entity,
                    if have.is_empty() {
                        "The game's bodies aren't drawn by a board, so `#+ under` has nothing to follow".to_owned()
                    } else {
                        format!("Its entities are {}", have.join(", "))
                    }
                ),
            ));
        }
    }
    out
}

/// What is wrong with the rooms' `#+ room_scroll` lines, each with its
/// line: a piece no `stage_piece` line gives, or one no line of its room
/// lays, slides nothing.
fn scroll_problems(rules: &ArtRules) -> Vec<(usize, String)> {
    let pieces: BTreeSet<&str> = rules
        .stage
        .iter()
        .flat_map(|st| st.pieces.iter().map(|p| p.0.as_str()))
        .collect();
    let mut out = Vec::new();
    for room in &rules.rooms {
        for sc in &room.scrolls {
            let name = sc.piece.as_str();
            if !pieces.contains(name) {
                out.push((
                    sc.line,
                    format!(
                        "names {name} no `stage_piece` line gives, and the page passes over it. Add `stage_piece NAME ART W H` or fix the name"
                    ),
                ));
            } else if !room.places.iter().any(|p| p.pieces().contains(&name)) {
                out.push((
                    sc.line,
                    format!(
                        "slides {name}, which no line of its room lays, so nothing moves. Lay it with `#+ room_fill`, `#+ room_mask` or `#+ room_at` in the same room, or fix the name"
                    ),
                ));
            }
        }
    }
    out
}

/// An arcade game's board names against what the person's sheet saw the
/// game show (`gp theme look sheet`): a sprite code it never showed is
/// drawn only if the game shows it, so a warning; without a sheet, a note
/// saying how to make one.
fn board_seen(
    rules: &ArtRules,
    text: &str,
    art_rel: &str,
    k: &crate::theme_board::BoardKit,
    r: &mut Report,
) {
    let Some(seen) = &k.seen else {
        r.add(
            Group::Kit,
            Level::Note,
            None,
            None,
            format!(
                "the game is drawn by its board, whose {} pictures a theme may name; `gp theme look sheet --game GAME` plays its recorded inputs on your own romset and lists the sprite codes each entity shows, with a contact sheet ({}), and this check then says which of yours it never showed",
                k.names.len(),
                k.sheet.display()
            ),
        );
        return;
    };
    let have: BTreeSet<&str> = k.names.iter().map(|(n, _)| n.as_str()).collect();
    let mut never: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    let ruled = ruled_names(rules);
    // A banked name (`NAME@BANK`) is the board's when its code's is.
    fn base(n: &str) -> &str {
        gp_look::board::split_banked(n).map_or(n, |(b, _)| b)
    }
    for n in &ruled {
        if n.starts_with("sprite-") && have.contains(base(n)) && !seen.contains_key(n) {
            never
                .entry(line_of(text, n).unwrap_or(0))
                .or_default()
                .push(n);
        }
    }
    let total = never.values().map(Vec::len).sum::<usize>();
    // Pictures by the code's name: a banked name (`NAME@BANK`) counts as
    // its code's.
    let ruled_plain: BTreeSet<&str> = ruled.iter().map(|n| base(n)).collect();
    let shown = seen
        .keys()
        .filter(|n| gp_look::board::split_banked(n).is_none());
    // A counter's cell its letter slot draws counts (kit-letter-slots).
    let drawn = shown
        .clone()
        .filter(|n| {
            ruled_plain.contains(n.as_str())
                || k.letters
                    .get(n.as_str())
                    .is_some_and(|l| ruled_plain.contains(l.as_str()))
        })
        .count();
    if total > 0 {
        let first: Vec<&str> = never.values().flatten().take(8).copied().collect();
        r.add(
            Group::Kit,
            Level::Warning,
            Some(art_rel),
            never.keys().next().copied().filter(|l| *l > 0),
            format!(
                "{total} sprite name{} the game wasn't seen to show in its recorded plays ({}{}): each is drawn only if the game shows that code. The sheet in {} lists the codes it showed",
                if total == 1 { "" } else { "s" },
                first.join(", "),
                if total > first.len() { ", ..." } else { "" },
                k.sheet.display()
            ),
        );
    }
    r.add(
        Group::Kit,
        Level::Ok,
        None,
        None,
        format!(
            "{drawn} of the {} board pictures the game showed in its recorded plays are drawn by the theme",
            shown.count()
        ),
    );
}

/// An arcade game's board pictures with nothing drawn for them: each
/// screen its levels' looks show, and each name the person's sheet saw the
/// game show (`gp theme look sheet`'s names.toml), with no `pic` line (or,
/// for a screen, no `#+ room` building it). The
/// board's own picture shows for each, so a theme that leaves them is not
/// a skin of the whole game.
fn board_drawn(rules: &ArtRules, art_rel: &str, k: &crate::theme_board::BoardKit, r: &mut Report) {
    let mut ruled = ruled_names(rules);
    // A picture a `#+ with` line draws beside another has a `pic` line, and
    // one whose every colour a `#+ recolor` line turns to nothing is drawn
    // as nothing on purpose: for neither does the board's own picture show.
    ruled.extend(rules.with_figure.iter().filter_map(|w| match &w.rule {
        gp_present::art::OnRule::Pic(p) => Some(p.build.clone()),
        _ => None,
    }));
    ruled.extend(
        rules
            .recolor
            .iter()
            .filter(|c| {
                c.area.is_none()
                    && c.colors.len() >= 15
                    && c.colors.iter().all(|(_, to)| to.is_none())
            })
            .map(|c| c.build.clone()),
    );
    let pics: BTreeSet<&str> = ruled.iter().map(String::as_str).collect();
    let all_screens = board_screens(k);
    let screen = |n: &str| all_screens.contains(n);
    let screens: Vec<&str> = k
        .names
        .iter()
        .map(|(n, _)| n.as_str())
        .filter(|n| screen(n) && !pics.contains(n))
        .filter(|n| k.seen.as_ref().is_none_or(|s| s.contains_key(*n)))
        .collect();
    if !screens.is_empty() {
        r.add(
            Group::Kit,
            Level::Problem,
            Some(art_rel),
            None,
            format!(
                "the game shows {} screen{} with nothing drawn for {}, so the board's own room shows behind your pictures: {}. Build each from your pieces on the screen's own cells (`#+ room SCREEN`, its `#+ room_cells` classes and the pieces they lay), never as one picture",
                screens.len(),
                if screens.len() == 1 { "" } else { "s" },
                if screens.len() == 1 { "it" } else { "them" },
                screens.join(", ")
            ),
        );
    }
    let Some(seen) = &k.seen else { return };
    // A counter's cell is drawn by its letter slot's picture where the
    // theme names none of its own (kit-letter-slots).
    let drawn =
        |n: &str| pics.contains(n) || k.letters.get(n).is_some_and(|l| pics.contains(l.as_str()));
    // A code's name in one colour bank (`NAME@BANK`) is counted with the
    // code's own: the code's picture draws it where no banked one does.
    // And a code the theme draws bank by bank is drawn: every bank the game
    // showed it in has a line of its own, so no plain line is missing.
    let every_bank_drawn = |n: &str| {
        let mut banks = seen
            .keys()
            .filter(|m| gp_look::board::split_banked(m).is_some_and(|(code, _)| code == n))
            .peekable();
        banks.peek().is_some() && banks.all(|m| drawn(m))
    };
    let left: Vec<&str> = seen
        .keys()
        .map(String::as_str)
        .filter(|n| gp_look::board::split_banked(n).is_none())
        .filter(|n| !screen(n) && !drawn(n) && !every_bank_drawn(n))
        .collect();
    if !left.is_empty() {
        let shown: Vec<&str> = left.iter().take(12).copied().collect();
        r.add(
            Group::Kit,
            Level::Problem,
            Some(art_rel),
            None,
            format!(
                "the game was seen to show {} picture{} in its recorded plays that no `pic` line draws, so the board's own picture shows for {}: {}{}. Each needs its own picture, from its cell of the sheets (`gp theme fit --large` writes the lines; {} lists what the game showed)",
                left.len(),
                if left.len() == 1 { "" } else { "s" },
                if left.len() == 1 { "it" } else { "them" },
                shown.join(", "),
                if left.len() > shown.len() { ", ..." } else { "" },
                k.sheet.join(crate::theme_board::SEEN_FILE).display()
            ),
        );
    }
}

/// A board's screens: its `board-screen` slots and stages, the names the
/// kit gives at a whole screen's size. A sprite, a counter's digit or tile
/// and a font's letter (`letter-A`, `letter-x03a`) are pictures a `pic`
/// line draws, never a screen (look-check-calls-letters-painted-screens).
fn board_screens(k: &crate::theme_board::BoardKit) -> BTreeSet<&str> {
    k.names
        .iter()
        .filter(|(_, size)| *size == gp_look::board::SCREEN_SIZE)
        .map(|(n, _)| n.as_str())
        .collect()
}

/// A board's screen a `pic` or `timed` line draws as one picture: a room is
/// built from the theme's pieces on the screen's own cells (`#+ room`), so
/// its layout comes from the player's romset and the theme holds none of
/// it; a painted screen is the original's layout drawn over
/// (theme-holds-no-rom-picture).
fn painted_rooms(
    rules: &ArtRules,
    text: &str,
    art_rel: &str,
    k: &crate::theme_board::BoardKit,
    r: &mut Report,
) {
    let screens = board_screens(k);
    let drawn = rules
        .pics
        .iter()
        .map(|p| (&p.build, &p.art.art))
        .chain(rules.timed.iter().map(|t| (&t.build, &t.art.art)));
    let mut seen = BTreeSet::new();
    for (build, art) in drawn {
        if !screens.contains(build.as_str()) || !seen.insert(build) {
            continue;
        }
        r.add(
            Group::Kit,
            Level::Problem,
            Some(art_rel),
            pic_line(text, build),
            format!(
                "draws the board's screen {build} as one picture ({art}). A room is built from your pieces on the screen's own cells, never painted whole, so the layout stays your romset's and the theme holds none of it: take this line out and give the screen a `#+ room {build}` with `#+ room_cells` classes and the pieces they lay (themes.md, Rooms)"
            ),
        );
    }
}

/// The share of the drawn pixels, the original's or the theme's, at or
/// above which a theme's picture is the game's own: both drawn there in
/// the same colour, within [`SAME_COLOUR`] a channel.
const COPY_SHARE: f64 = 0.95;
const SAME_COLOUR: i32 = 8;
/// An original with fewer drawn pixels than this (a dot, a dash) isn't
/// compared: a picture that small owns no shape.
const COPY_MIN: usize = 16;

/// The game's own pictures of a name a rule draws, from the person's
/// lift: a board's sprite as the board draws it unflipped, in each level's
/// colours, else the build's picture of that name.
fn originals(b: &Built, name: &str) -> Vec<Rgba> {
    if let Some(rest) = name.strip_prefix("sprite-") {
        let (Some(art), Some(code)) = (
            b.board_art.as_ref(),
            rest.rsplit_once('-')
                .and_then(|(_, c)| u16::from_str_radix(c, 16).ok()),
        ) else {
            return Vec::new();
        };
        return (0..b.board_art_levels())
            .filter_map(|l| art.sprite_rgba(l, code, 0))
            .map(|px| {
                let mut img = Rgba::new(32, 32);
                for (i, p) in px.iter().enumerate() {
                    img.set(i as u32 % 32, i as u32 / 32, *p);
                }
                img
            })
            .collect();
    }
    b.art
        .pictures
        .iter()
        .filter(|p| p.file == name)
        .filter_map(|p| Rgba::from_png(&p.png).ok())
        .collect()
}

/// How much of `own` the theme's picture `img`, drawn where `rule` puts
/// it, is: over the original's pixels drawn in either, the share drawn in
/// both in the same colour, the theme's pixel taken at the middle of each
/// game pixel. None for an original under [`COPY_MIN`] drawn pixels.
fn sameness(own: &Rgba, img: &Rgba, rule: &Sized) -> Option<f64> {
    if rule.size[0] <= 0 || rule.size[1] <= 0 || img.width == 0 || img.height == 0 {
        return None;
    }
    let sx = f64::from(img.width) / rule.size[0] as f64;
    let sy = f64::from(img.height) / rule.size[1] as f64;
    let (mut ink, mut either, mut same) = (0usize, 0usize, 0usize);
    for y in 0..own.height {
        for x in 0..own.width {
            let o = own.get(x, y);
            let ax = ((f64::from(x) + 0.5 - rule.offset[0] as f64) * sx).floor();
            let ay = ((f64::from(y) + 0.5 - rule.offset[1] as f64) * sy).floor();
            let inside =
                ax >= 0.0 && ay >= 0.0 && ax < f64::from(img.width) && ay < f64::from(img.height);
            let t = if inside {
                img.get(ax as u32, ay as u32)
            } else {
                [0; 4]
            };
            let (od, td) = (o[3] >= INK, t[3] >= INK);
            ink += usize::from(od);
            if !od && !td {
                continue;
            }
            either += 1;
            if od && td && (0..3).all(|c| (i32::from(o[c]) - i32::from(t[c])).abs() <= SAME_COLOUR)
            {
                same += 1;
            }
        }
    }
    (ink >= COPY_MIN).then(|| same as f64 / either as f64)
}

/// Each picture a `pic` or `timed` line draws against the game's own
/// picture it stands for, pixel by pixel where the rule puts it: one that
/// is the original (the lift's picture saved into the theme, or scaled
/// up) is refused, since a theme holds nothing from the ROM
/// (theme-holds-no-rom-picture). The ROM-data check finds the ROM's bytes;
/// this finds its pictures, whatever file holds them.
fn copies(
    rules: &ArtRules,
    text: &str,
    art_rel: &str,
    images: &BTreeMap<String, Rgba>,
    b: &Built,
    r: &mut Report,
) {
    let drawn = rules
        .pics
        .iter()
        .map(|p| (&p.build, &p.art))
        .chain(rules.timed.iter().map(|t| (&t.build, &t.art)));
    let mut seen = BTreeSet::new();
    let (mut compared, mut copied) = (0usize, 0usize);
    for (build, rule) in drawn {
        if !seen.insert((build, &rule.art)) {
            continue;
        }
        let Some(img) = images.get(&rule.art) else {
            continue;
        };
        let best = originals(b, build)
            .iter()
            .filter_map(|own| sameness(own, img, rule))
            .fold(None, |m: Option<f64>, s| Some(m.map_or(s, |m| m.max(s))));
        let Some(best) = best else { continue };
        compared += 1;
        if best >= COPY_SHARE {
            copied += 1;
            r.add(
                Group::Rom,
                Level::Problem,
                Some(art_rel),
                pic_line(text, build),
                format!(
                    "draws {build} with {}, which is the game's own picture: {:.0}% of the pixels drawn in either are the same colour where the line puts it. A theme may hold nothing from the ROM: draw your own picture for it",
                    rule.art,
                    best * 100.0
                ),
            );
        }
    }
    if compared > 0 && copied == 0 {
        r.add(
            Group::Rom,
            Level::Ok,
            None,
            None,
            format!("{compared} pictures compared pixel by pixel with the game's own they stand for: none is a copy"),
        );
    }
}

/// The original's visible body of a game picture a `pic` line names, in
/// game pixels: a sprite frame's own drawn part (an NES build's
/// `frame-N-K.png`, a board's `sprite-ENTITY-CODE` as the board draws it
/// unflipped). None for a stage, a screen, a glyph or a counter, and for an
/// NES picture that isn't one of `poses` (a body's frames, by the kit).
fn original_body(b: &Built, name: &str, poses: Option<&BTreeSet<String>>) -> Option<[f64; 4]> {
    // A code's picture in one colour bank (`NAME@BANK`) is drawn in its bank.
    let (name_of, flags) = match gp_look::board::split_banked(name) {
        Some((base, bank)) => (base, bank),
        None => (name, 0),
    };
    let ink = if let Some(rest) = name_of.strip_prefix("sprite-") {
        let art = b.board_art.as_ref()?;
        let code = u16::from_str_radix(rest.rsplit_once('-')?.1, 16).ok()?;
        let level = (0..b.board_art_levels()).find_map(|l| art.sprite_rgba(l, code, flags))?;
        let mut img = Rgba::new(32, 32);
        for (i, p) in level.iter().enumerate() {
            img.set(i as u32 % 32, i as u32 / 32, *p);
        }
        ink_box(&img)?
    } else if name.starts_with("frame-") && poses.is_none_or(|s| s.contains(name)) {
        let p = b.art.pictures.iter().find(|p| p.file == name)?;
        ink_box(&Rgba::from_png(&p.png).ok()?)?
    } else {
        return None;
    };
    Some(ink.map(f64::from))
}

/// Each sprite pose a `pic` line draws against the original's body in
/// that frame. Its bottom more than the kit's `feet` and `size` together
/// off is a problem, since the game stands the body on the original's
/// floor; more than `feet` alone, a warning. A picture wider or taller by
/// more than `size`, or its middle more than `edge` off, is a warning: large art draws its own figure, which needn't keep
/// the original's outline. A picture whose original is bigger than
/// [`BODY_MAX`] on a side is a scene, not a body, and isn't measured.
/// The largest original, in game pixels a side, the pose check takes for
/// a body.
const BODY_MAX: f64 = 64.0;

#[allow(clippy::too_many_arguments)]
fn body_check(
    tol: &crate::theme_geometry::Tolerance,
    rules: &ArtRules,
    text: &str,
    art_rel: &str,
    images: &BTreeMap<String, Rgba>,
    b: &Built,
    poses: Option<&BTreeSet<String>>,
    r: &mut Report,
) {
    let mut off: Vec<(f64, String)> = Vec::new();
    let mut shape: Vec<(f64, String)> = Vec::new();
    let mut measured = 0usize;
    for p in &rules.pics {
        let Some(own) = original_body(b, &p.build, poses) else {
            continue;
        };
        if own[2] - own[0] > BODY_MAX || own[3] - own[1] > BODY_MAX {
            continue;
        }
        let Some(img) = images.get(&p.art.art) else {
            continue;
        };
        let Some(ink) = ink_box(img) else { continue };
        let place = Place { img, rule: &p.art };
        let a = [
            place.to_game_x(ink[0]),
            place.to_game_y(ink[1]),
            place.to_game_x(ink[2]),
            place.to_game_y(ink[3]),
        ];
        measured += 1;
        let half = 0.5;
        let dw = (a[2] - a[0]) - (own[2] - own[0]);
        let dh = (a[3] - a[1]) - (own[3] - own[1]);
        let dx = (a[0] + a[2] - own[0] - own[2]) / 2.0;
        let dy = (a[1] + a[3] - own[1] - own[3]) / 2.0;
        // What stands on the floor is everything the theme draws for the
        // picture: a hand whose mug an `also` line draws (plain, or of a
        // `#+ with` line) stands on the mug's base. And a picture under two
        // game pixels wide or tall is no figure to stand anywhere.
        let alsos = rules
            .also
            .iter()
            .chain(rules.with_figure.iter().filter_map(|w| match &w.rule {
                gp_present::art::OnRule::Also(a) => Some(a),
                _ => None,
            }))
            .filter(|a| a.build == p.build);
        let bottom = alsos
            .filter_map(|a| {
                let img = images.get(&a.art.art)?;
                let ink = ink_box(img)?;
                Some(Place { img, rule: &a.art }.to_game_y(ink[3]))
            })
            .fold(a[3], f64::max);
        let sliver = a[2] - a[0] < 2.0 || a[3] - a[1] < 2.0;
        let df = if sliver { 0.0 } else { bottom - own[3] };
        let over = |v: f64, limit: i64, more: &str, less: &str, what: &str| {
            (v.abs() > limit as f64 + half).then(|| {
                (
                    v.abs() - limit as f64,
                    format!(
                        "{what} {:.1} px {}",
                        v.abs(),
                        if v > 0.0 { more } else { less }
                    )
                    .trim()
                    .to_owned(),
                )
            })
        };
        let line = pic_line(text, &p.build).unwrap_or(0);
        let said: Vec<(f64, String)> = [
            over(dw, tol.size, "wider", "narrower", ""),
            over(dh, tol.size, "taller", "shorter", ""),
            over(dx, tol.edge, "right", "left", "its middle"),
            over(dy, tol.edge, "low", "high", "its middle"),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !said.is_empty() {
            let worst = said.iter().map(|s| s.0).fold(0f64, f64::max);
            let words: Vec<&str> = said.iter().map(|s| s.1.as_str()).collect();
            shape.push((
                worst,
                format!("{} (line {line}): {}", p.build, words.join(", ")),
            ));
        }
        // Off the floor by more than the feet and size tolerances together
        // is a problem (a body visibly standing in the air or sunk in
        // the floor); by less, a warning with the shape.
        if let Some((worst, said)) = over(df, tol.feet + tol.size, "low", "high", "its bottom") {
            off.push((worst, format!("{} (line {line}): {said}", p.build)));
        } else if let Some((worst, said)) = over(df, tol.feet, "low", "high", "its bottom") {
            shape.push((worst, format!("{} (line {line}): {said}", p.build)));
        }
    }
    if !shape.is_empty() {
        shape.sort_by(|x, y| y.0.total_cmp(&x.0));
        let n = shape.len();
        let shown: Vec<String> = shape.into_iter().take(5).map(|x| x.1).collect();
        r.add(
            Group::Fit,
            Level::Warning,
            Some(art_rel),
            None,
            format!(
                "{n} of {measured} poses differ from the original's body by more than the kit's tolerance (size {} px, middle {} px, bottom {} px). Large art may draw its own figure; look that each still reads as the body the game moves and stands where it stands; {}: {}",
                tol.size,
                tol.edge,
                tol.feet,
                if n > shown.len() { "the most" } else if n == 1 { "it is" } else { "they are" },
                shown.join("; ")
            ),
        );
    }
    if off.is_empty() {
        if measured > 0 {
            r.add(Group::Fit, Level::Ok, None, None, format!("{measured} poses stand within the kit's tolerance of the original's bottom ({} game pixels)", tol.feet));
        }
        return;
    }
    off.sort_by(|x, y| y.0.total_cmp(&x.0));
    let n = off.len();
    let shown: Vec<String> = off.into_iter().take(5).map(|x| x.1).collect();
    r.add(
        Group::Fit,
        Level::Problem,
        Some(art_rel),
        None,
        format!(
            "{n} of {measured} poses stand with their bottom off the original's by more than {} px (the kit's feet and size tolerances together), so the body is drawn off the floor the game stands it on. Fit them with `gp theme fit --large`, which stands each on the original's body, or move them with the rule's DY; {}: {}",
            tol.feet + tol.size,
            if n > shown.len() { "the worst" } else if n == 1 { "it is" } else { "they are" },
            shown.join("; ")
        ),
    );
}

/// Where each `pic` line's picture came from: theme/made-from.txt
/// (`gp theme fit --large` writes it) names, for each game picture, the
/// cell of the sheets it was fitted from (`cell SHEET CELL NAME...`), a
/// whole picture (`picture ID NAME...`), or that it was made another way
/// for that game picture (`placed NAME...`, or `hand`). Its `sheets` line names the
/// sheets.json; where that file is on this machine, each cell is held to
/// the game pictures sheets.json says it stands for.
/// The frame checks `gp theme fit --large` ran on each picture it fitted
/// (crate::theme_frame_checks, its record in the theme folder): a picture
/// that failed one, while its file is the one checked, is a warning to
/// make it again; one changed since is a note that the checks don't hold
/// for it.
fn frame_checks(folder: &Folder, rules: &ArtRules, art_rel: &str, r: &mut Report) {
    use crate::theme_frame_checks::{CHECKS_FILE, hash, read_line};
    let path = folder.theme.join(CHECKS_FILE);
    let Ok(t) = crate::theme_build::side_text(&folder.theme, CHECKS_FILE) else {
        return;
    };
    let rel = folder.rel(&path);
    let record: BTreeMap<String, (String, String, Vec<String>)> = t
        .lines()
        .skip(1)
        .filter(|l| !l.starts_with('#'))
        .filter_map(read_line)
        .map(|(n, c, s, f)| (n, (c, s, f)))
        .collect();
    let (mut pass, mut fail, mut changed) = (0usize, Vec::new(), Vec::new());
    let mut cells: BTreeSet<&str> = BTreeSet::new();
    for p in &rules.pics {
        let Some((cell, sha, found)) = record.get(&p.build) else {
            continue;
        };
        let now = fs::read(folder.theme.join(&p.art.art))
            .map(|b| hash(&b))
            .unwrap_or_default();
        if &now != sha {
            changed.push(p.build.as_str());
        } else if found.is_empty() {
            pass += 1;
        } else {
            cells.insert(cell);
            fail.push(format!("{} (cell {cell}): {}", p.build, found.join("; ")));
        }
    }
    if !fail.is_empty() {
        let n = fail.len();
        r.add(
            Group::Fit,
            Level::Warning,
            Some(&rel),
            None,
            format!(
                "{n} of {} pictures fit checked fail a frame check (outline, key colour, light rim, colours against the character's reference, the original's pens); make them again (`gp theme generate ... --again --only {}`), then fit again: {}",
                n + pass,
                cells.into_iter().collect::<Vec<_>>().join(","),
                fail.join("; ")
            ),
        );
    } else if pass > 0 {
        r.add(
            Group::Fit,
            Level::Ok,
            Some(&rel),
            None,
            format!("{pass} pictures pass the frame checks fit ran on them (outline, key colour, light rim, colours against the character's reference, the original's pens)"),
        );
    }
    if !changed.is_empty() {
        r.add(
            Group::Fit,
            Level::Note,
            Some(art_rel),
            None,
            format!(
                "{} pictures changed since fit checked them, so its frame checks don't hold for them: fit again to check them: {}",
                changed.len(),
                changed.join(", ")
            ),
        );
    }
}

fn made_from(
    folder: &Folder,
    rules: &ArtRules,
    text: &str,
    art_rel: &str,
    home: Option<&Path>,
    r: &mut Report,
) {
    use crate::theme_fit_large::{MADE_FROM, MADE_FROM_FORMAT};
    let mut pics: Vec<&str> = rules.pics.iter().map(|p| p.build.as_str()).collect();
    pics.sort_unstable();
    pics.dedup();
    if pics.is_empty() {
        return;
    }
    let path = folder.theme.join(MADE_FROM);
    let rel = folder.rel(&path);
    let Ok(t) = crate::theme_build::side_text(&folder.theme, MADE_FROM) else {
        r.add(
            Group::Kit,
            Level::Problem,
            Some(&rel),
            None,
            format!(
                "{art_rel} has {} `pic` lines and nothing says where their pictures came from, so nothing ties each to the game's frame it stands for. `gp theme fit --large` fits the sheets' cells (sheets.json names the game's pictures each cell is) and writes {MADE_FROM}; for a picture made for a game picture some other way (generated and placed by your own script, edited in a paint program), add `placed NAME` to it (its first line `{MADE_FROM_FORMAT}`)",
                pics.len()
            ),
        );
        return;
    };
    #[derive(Clone)]
    enum From {
        Cell(String, String),
        Picture(String),
        Hand,
    }
    let mut from: BTreeMap<String, (usize, From)> = BTreeMap::new();
    let mut sheets_line: Option<String> = None;
    let mut lines = t.lines().enumerate();
    if lines.next().map(|(_, l)| l.trim()) != Some(MADE_FROM_FORMAT) {
        r.add(
            Group::Kit,
            Level::Problem,
            Some(&rel),
            Some(1),
            format!("its first line is `{MADE_FROM_FORMAT}`"),
        );
        return;
    }
    for (i, l) in lines {
        let w: Vec<&str> = l.split_whitespace().collect();
        let (names, src) = match w.as_slice() {
            [] => continue,
            [c, ..] if c.starts_with('#') => continue,
            ["sheets", p] => {
                sheets_line = Some((*p).to_owned());
                continue;
            }
            // How fit fitted the pictures, no source of its own.
            ["fit", "model" | "outline", ..] => continue,
            // A part another pose owns, which this pose's fit left
            // (`kept NAME (A01's; A02 shares it)`): its source is the
            // owner's `cell` line.
            ["kept", _, ..] => continue,
            // A copy of a part beside another figure's own picture of that
            // name, held by this figure's pictures (`placed NAME with
            // PICTURE...`), and a name a fit made no copy under (`not
            // placed NAME (...)`): the fit's notes, no source of their own
            // (the name's source is the cell that fits it).
            ["placed", _, "with", ..] | ["not", "placed", ..] => continue,
            // The tools that made it, for the ship check (ship::made_with).
            [w, ..] if *w == ship::MADE_WITH => continue,
            ["cell", sheet, cell, names @ ..] if !names.is_empty() => {
                (names, From::Cell((*sheet).to_owned(), (*cell).to_owned()))
            }
            ["picture", id, names @ ..] if !names.is_empty() => {
                (names, From::Picture((*id).to_owned()))
            }
            ["placed" | "hand", names @ ..] if !names.is_empty() => (names, From::Hand),
            _ => {
                r.add(Group::Kit, Level::Problem, Some(&rel), Some(i + 1), "a line it can't read: each is `sheets PATH`, `cell SHEET CELL NAME...`, `picture ID NAME...`, `placed NAME...`, `fit model|outline NAME...`, `kept NAME (...)`, `placed NAME with PICTURE...`, `not placed NAME (...)` or `made-with TOOL...`");
                continue;
            }
        };
        for n in names {
            if from.contains_key(*n) {
                r.add(
                    Group::Kit,
                    Level::Problem,
                    Some(&rel),
                    Some(i + 1),
                    format!("names {n} a second time: each game picture has one source"),
                );
                continue;
            }
            from.insert((*n).to_owned(), (i + 1, src.clone()));
        }
    }
    let unsourced: Vec<&str> = pics
        .iter()
        .copied()
        .filter(|n| !from.contains_key(*n))
        .collect();
    if !unsourced.is_empty() {
        let shown: Vec<&str> = unsourced.iter().take(8).copied().collect();
        r.add(
            Group::Kit,
            Level::Problem,
            Some(art_rel),
            pic_line(text, unsourced[0]),
            format!(
                "{} `pic` line{} whose picture {MADE_FROM} doesn't say came from a sheet's cell or was placed for that game picture: {}{}. Fit them with `gp theme fit --large`, or add `placed NAME` for one made for it another way",
                unsourced.len(),
                if unsourced.len() == 1 { "" } else { "s" },
                shown.join(", "),
                if unsourced.len() > shown.len() { ", ..." } else { "" }
            ),
        );
    }
    let cells = from
        .values()
        .filter(|(_, s)| !matches!(s, From::Hand))
        .count();
    let hand = from.len() - cells;
    if cells == 0 {
        return;
    }
    let Some(sl) = sheets_line else {
        r.add(
            Group::Kit,
            Level::Problem,
            Some(&rel),
            None,
            "it names cells but no `sheets PATH` line, the sheets.json the cells are in",
        );
        return;
    };
    let sheets_json = match home {
        Some(h) => crate::theme_fit_large::sheets_path(&sl, h),
        None => PathBuf::from(&sl),
    };
    let manifest = Some(sheets_json.clone())
        .filter(|p| p.is_file())
        .and_then(|p| crate::theme_sheet::Manifest::load(p.parent()?).ok());
    let Some(m) = manifest else {
        r.add(Group::Kit, Level::Note, Some(&rel), None, format!("{cells} pictures from the sheets' cells and {hand} placed by other means; the sheets.json it names ({sl}) isn't on this machine, so the check can't hold each cell to the game pictures it stands for there"));
        return;
    };
    let mut wrong: Vec<String> = Vec::new();
    for (name, (line, s)) in &from {
        let stands: Option<Vec<&String>> = match s {
            From::Cell(sheet, cell) => m
                .sheets
                .iter()
                .find(|x| x.id == *sheet)
                .and_then(|x| x.cells.iter().find(|c| c.cell == *cell))
                .map(|c| c.pictures.iter().flatten().collect()),
            From::Picture(id) => m
                .pictures
                .iter()
                .find(|p| p.id == *id)
                .map(|p| p.pictures.iter().collect()),
            From::Hand => continue,
        };
        match stands {
            None => wrong.push(format!("line {line}: {name}'s cell isn't in sheets.json")),
            // A cell the sheet couldn't name pictures for can't be held.
            Some(v) if v.is_empty() => {}
            // A sprite's picture in one colour bank (`NAME@BANK`) stands
            // where its cell stands for the plain name.
            Some(v)
                if !v.contains(&name)
                    && !name
                        .rsplit_once('@')
                        .is_some_and(|(plain, _)| v.iter().any(|x| x.as_str() == plain)) =>
            {
                wrong.push(format!(
                    "line {line}: {name}, but that cell stands for {}",
                    v.iter()
                        .take(4)
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            Some(_) => {}
        }
    }
    // An approved pose whose pictures no `cell` line names: its fit wrote
    // none of them, or what it wrote was put down by other means since
    // (GitHub issue 239: six poses' parts kept as placed by a recolour
    // script, never written by their approvals, and nothing said so).
    let fitted = |name: &str| {
        from.iter().any(|(n, (_, s))| {
            matches!(s, From::Cell(..))
                && (n == name || n.rsplit_once('@').is_some_and(|(plain, _)| plain == name))
        })
    };
    let run = sheets_json
        .parent()
        .filter(|d| d.file_name().is_some_and(|n| n == "sheets"))
        .and_then(Path::parent);
    if let Some(run) = run {
        let mut unfitted: Vec<String> = Vec::new();
        for c in m.sheets.iter().flat_map(|x| x.cells.iter()) {
            if !gp_mcp::pose::approved(run, &c.cell) {
                continue;
            }
            // A one-picture cell names its pictures; a figure of parts
            // names each part's (in its bank, `NAME@K`).
            let mut names: Vec<&String> = c
                .pictures
                .iter()
                .flatten()
                .chain(c.parts.iter().map(|p| &p.picture))
                .collect();
            names.sort_unstable();
            names.dedup();
            let missing: Vec<String> = names
                .into_iter()
                .filter(|n| !fitted(n))
                .map(|n| match from.get(n.as_str()) {
                    Some((_, From::Hand)) => format!("{n} (placed)"),
                    Some((_, From::Picture(id))) => format!("{n} (picture {id})"),
                    _ => format!("{n} (not in {MADE_FROM})"),
                })
                .collect();
            if !missing.is_empty() {
                unfitted.push(format!("{} {}", c.cell, missing.join(", ")));
            }
        }
        if !unfitted.is_empty() {
            let n = unfitted.len();
            let shown: Vec<String> = unfitted.into_iter().take(8).collect();
            r.add(
                Group::Kit,
                Level::Warning,
                Some(&rel),
                None,
                format!(
                    "{n} approved pose{} with pictures no `cell` line names, so the theme may not draw what was approved for {}: {}{}. `gp theme refit GAME THEME --only CELL` fits them from the approved pictures and says why one it leaves is left",
                    if n == 1 { "" } else { "s" },
                    if n == 1 { "it" } else { "them" },
                    shown.join("; "),
                    if n > shown.len() { "; ..." } else { "" }
                ),
            );
        }
    }
    if wrong.is_empty() {
        r.add(Group::Kit, Level::Ok, None, None, format!("{cells} pictures each fitted from the sheets' cell that stands for its game picture, and {hand} placed by other means"));
    } else {
        let n = wrong.len();
        let shown: Vec<String> = wrong.into_iter().take(6).collect();
        r.add(
            Group::Kit,
            Level::Problem,
            Some(&rel),
            None,
            format!("{n} game pictures given a cell of the sheets that doesn't stand for them (sheets.json ties each cell to the game's frames), so the picture shows another pose: {}. Fit again with `gp theme fit --large`", shown.join("; ")),
        );
    }
}

/// Every kit slot drawn: each pose of each body, the stages, the screens
/// and the digits.
fn coverage(
    kit: &Kit,
    rules: Option<&ArtRules>,
    ruled: &BTreeSet<String>,
    b: Option<&Built>,
    built: &Result<Built, String>,
    r: &mut Report,
) {
    let scale = rules.map_or(6, |x| x.scale.max(1));
    let empty_rules = ruled.is_empty();
    let mut drawn = 0usize;
    let mut unknown = Vec::new();
    for slot in &kit.art {
        let label = if slot.label.is_empty() {
            slot.id.clone()
        } else {
            slot.label.clone()
        };
        let pose = |i: usize| {
            slot.poses
                .get(i)
                .cloned()
                .unwrap_or_else(|| slot.frame_names.get(i).cloned().unwrap_or_default())
        };
        let level_slot = kit.surfaces.iter().any(|s| s.picture == slot.id);
        let how = |n: usize| -> String {
            if level_slot {
                "build it from pieces with a `stage` line, `stage_piece` lines and a `level` line for its level picture (a stage is never one picture)".into()
            } else {
                format!(
                    "{n} pose{}, {} by {} game pixels (draw at {} by {} for scale {scale})",
                    if n == 1 { "" } else { "s" },
                    slot.size[0],
                    slot.size[1],
                    slot.size[0] * scale,
                    slot.size[1] * scale
                )
            }
        };
        let frames = match b {
            Some(b) => slot_pictures(kit, slot, b),
            None => None,
        };
        let Some(frames) = frames else {
            if empty_rules {
                let poses: Vec<String> = (0..slot.frame_names.len()).map(pose).collect();
                r.add(
                    Group::Kit,
                    Level::Problem,
                    None,
                    None,
                    format!(
                        "still to draw: {label} ({}), {}: {}",
                        slot.id,
                        how(slot.frame_names.len()),
                        poses.join("; ")
                    ),
                );
            } else {
                unknown.push(format!("{label} ({})", slot.id));
            }
            continue;
        };
        let b = b.expect("frames come from a build");
        let mut missing = Vec::new();
        let mut partial = Vec::new();
        let mut needed = 0usize;
        for (i, pics) in frames.iter().enumerate() {
            let shown: Vec<u32> = pics.iter().copied().filter(|&p| !b.blank(p)).collect();
            if shown.is_empty() {
                continue;
            }
            needed += 1;
            let without: Vec<&str> = shown
                .iter()
                .map(|&p| b.file(p))
                .filter(|f| !ruled.contains(*f))
                .collect();
            if without.len() == shown.len() {
                if level_slot {
                    missing.push(format!("its level picture is {}", without[0]));
                } else {
                    missing.push(format!("{} ({})", pose(i), without[0]));
                }
            } else if !without.is_empty() {
                partial.push(format!("{} ({})", pose(i), without.join(", ")));
            }
        }
        if needed == 0 {
            continue;
        }
        if missing.len() == needed {
            r.add(
                Group::Kit,
                Level::Problem,
                None,
                None,
                format!(
                    "still to draw: {label} ({}), {}: {}",
                    slot.id,
                    how(needed),
                    missing.join("; ")
                ),
            );
        } else if !missing.is_empty() {
            r.add(
                Group::Kit,
                Level::Problem,
                None,
                None,
                format!("{label} ({}): {} of {needed} poses still to draw, so the game's own picture shows for them: {}", slot.id, missing.len(), missing.join("; ")),
            );
        }
        if !partial.is_empty() {
            r.add(
                Group::Kit,
                Level::Problem,
                None,
                None,
                format!("{label} ({}): drawn on some stages only. The game draws these poses in other colours on other stages, as the pictures named here, which have no rule yet, so the game's own picture shows there; add a rule for each: {}", slot.id, partial.join("; ")),
            );
        }
        if missing.is_empty() && partial.is_empty() {
            drawn += 1;
        }
    }
    if let Err(why) = built {
        r.add(
            Group::Kit,
            Level::Note,
            None,
            None,
            format!("without the game's pictures ({why}) the check can't tell which of them your rules name; put your ROM in $GP_ROM_DIR (or `gp roms add FILE`) or give it with --rom"),
        );
    }
    if !unknown.is_empty() {
        r.add(
            Group::Kit,
            Level::Note,
            None,
            None,
            format!("the check can't tell which of the game's pictures these are, so it can't say whether they're drawn; look at them in the game: {}", unknown.join(", ")),
        );
    }
    if drawn > 0 {
        r.add(
            Group::Kit,
            Level::Ok,
            None,
            None,
            format!(
                "{drawn} of the kit's {} art slots drawn in every pose",
                kit.art.len()
            ),
        );
    } // The pieces of version 2 rooms, each screen they draw in place of
    // the board's own (GitHub issue 305).
    if let Some(rules) = rules {
        let screens = rules.depth.replaced();
        if !screens.is_empty() {
            let n = rules
                .depth
                .pieces
                .iter()
                .filter(|p| p.screen.as_deref().is_some_and(|s| screens.contains(&s)))
                .count();
            r.add(
                Group::Kit,
                Level::Ok,
                None,
                None,
                format!(
                    "{n} piece{} drawn by place on {} screen{} in place of the board's own: {}",
                    if n == 1 { "" } else { "s" },
                    screens.len(),
                    if screens.len() == 1 { "" } else { "s" },
                    screens.join(", ")
                ),
            );
        }
    }
}

/// Where a rule draws a picture in the game's pixels: art pixel to game
/// pixel, and back.
struct Place<'a> {
    img: &'a Rgba,
    rule: &'a Sized,
}

impl Place<'_> {
    fn to_game_y(&self, ay: u32) -> f64 {
        self.rule.offset[1] as f64
            + f64::from(ay) * self.rule.size[1] as f64 / f64::from(self.img.height)
    }
    fn to_game_x(&self, ax: u32) -> f64 {
        self.rule.offset[0] as f64
            + f64::from(ax) * self.rule.size[0] as f64 / f64::from(self.img.width)
    }
    /// Whether any drawn pixel of the art falls in the game pixel (x, y).
    fn inked(&self, x: i64, y: i64) -> bool {
        let sx = f64::from(self.img.width) / self.rule.size[0] as f64;
        let sy = f64::from(self.img.height) / self.rule.size[1] as f64;
        let ax0 = ((x - self.rule.offset[0]) as f64 * sx).floor();
        let ay0 = ((y - self.rule.offset[1]) as f64 * sy).floor();
        let (ax1, ay1) = ((ax0 + sx).ceil(), (ay0 + sy).ceil());
        let clamp = |v: f64, max: u32| v.max(0.0).min(f64::from(max)) as u32;
        let (x0, x1) = (clamp(ax0, self.img.width), clamp(ax1, self.img.width));
        let (y0, y1) = (clamp(ay0, self.img.height), clamp(ay1, self.img.height));
        (y0..y1).any(|ay| (x0..x1).any(|ax| self.img.get(ax, ay)[3] >= INK))
    }
}

/// Each sprite pose's picture against its slot's boxes and feet row.
fn fit(
    kit: &Kit,
    rules: &ArtRules,
    text: &str,
    art_rel: &str,
    images: &BTreeMap<String, Rgba>,
    b: &Built,
    r: &mut Report,
) {
    let tol = &kit.tolerance;
    let rule_of = |build: &str| rules.pics.iter().find(|p| p.build == build).map(|p| &p.art);
    let mut checked = 0usize;
    for slot in &kit.art {
        let Some(geo) = &slot.geometry else { continue };
        let Some(frames) = slot_pictures(kit, slot, b) else {
            continue;
        };
        let label = if slot.label.is_empty() {
            slot.id.clone()
        } else {
            slot.label.clone()
        };
        let pose = |i: usize| {
            slot.poses
                .get(i)
                .cloned()
                .unwrap_or_else(|| slot.frame_names[i].clone())
        };
        let (mut feet, mut cover, mut small) = (Vec::new(), Vec::new(), Vec::new());
        let mut seen = BTreeSet::new();
        for (i, pics) in frames.iter().enumerate() {
            let Some(name) = slot.frame_names.get(i) else {
                continue;
            };
            let Some((pic, rule)) = pics
                .iter()
                .find_map(|&p| rule_of(b.file(p)).map(|r| (p, r)))
            else {
                continue;
            };
            // Two poses the game draws with one picture are measured once.
            if !seen.insert(pic) {
                continue;
            }
            let Some(img) = images.get(&rule.art) else {
                continue;
            };
            let Some(ink) = ink_box(img) else { continue };
            // The game's own picture, measured only: the theme is held to
            // what it does.
            let Some(own_img) = Rgba::from_png(&b.art.pictures[pic as usize].png).ok() else {
                continue;
            };
            let Some(own) = ink_box(&own_img) else {
                continue;
            };
            let place = Place { img, rule };
            let own_rule = Sized {
                art: String::new(),
                size: [i64::from(own_img.width), i64::from(own_img.height)],
                offset: [0, 0],
                transform: None,
            };
            let own_place = Place {
                img: &own_img,
                rule: &own_rule,
            };
            let build = b.file(pic).to_owned();
            let at = format!(
                "{} ({build}, line {})",
                pose(i),
                pic_line(text, &build).unwrap_or(0)
            );
            checked += 1;
            // Feet: where the game's own picture stands on the feet row,
            // the art's bottom should too.
            if let Some(row) = geo.feet
                && (i64::from(own[3]) - row).abs() <= 1
            {
                let off = place.to_game_y(ink[3]) - row as f64;
                if off.abs() > tol.feet as f64 + 0.5 {
                    feet.push((
                        off.abs(),
                        format!(
                            "{at}: {:.1} px {}",
                            off.abs(),
                            if off < 0.0 { "above it" } else { "below it" }
                        ),
                    ));
                }
            }
            // Touch boxes in the frames that harm, where the game's own
            // picture covers them.
            if geo.danger.iter().any(|d| d == name) {
                for bx in geo.boxes.iter().filter(|x| {
                    x.kind == "touch" && (x.frames.is_empty() || x.frames.contains(name))
                }) {
                    let [x, y, w, h] = bx.rect;
                    let total = (w.max(0) * h.max(0)) as f64;
                    if total == 0.0 {
                        continue;
                    }
                    let part = |pl: &Place| {
                        let mut n = 0i64;
                        for gy in y..y + h {
                            for gx in x..x + w {
                                n += i64::from(pl.inked(gx, gy));
                            }
                        }
                        n as f64 / total
                    };
                    let (ours, theirs) = (part(&place), part(&own_place));
                    if ours < tol.cover && theirs >= tol.cover {
                        cover.push((
                            1.0 - ours,
                            format!(
                                "{at}: covers {:.0}% of the box at {x},{y}, {w} by {h} ({})",
                                ours * 100.0,
                                bx.what
                            ),
                        ));
                    }
                }
            }
            // Size: smaller than the game needs, where the game's own
            // picture isn't.
            let [mw, mh] = geo.min_size;
            let (w, h) = (
                place.to_game_x(ink[2]) - place.to_game_x(ink[0]),
                place.to_game_y(ink[3]) - place.to_game_y(ink[1]),
            );
            let (ow, oh) = (i64::from(own[2] - own[0]), i64::from(own[3] - own[1]));
            let short_w = w + 0.5 < mw as f64 && ow >= mw;
            let short_h = h + 0.5 < mh as f64 && oh >= mh;
            if short_w || short_h {
                small.push((0.0, format!("{at}: {w:.0} by {h:.0}")));
            }
        }
        let mut say = |mut list: Vec<(f64, String)>, what: String| {
            if list.is_empty() {
                return;
            }
            list.sort_by(|a, b| b.0.total_cmp(&a.0));
            let n = list.len();
            let shown: Vec<String> = list.into_iter().take(3).map(|x| x.1).collect();
            r.add(
                Group::Fit,
                Level::Warning,
                Some(art_rel),
                None,
                format!(
                    "{label} ({}), {n} pose{}: {what}. {}: {}",
                    slot.id,
                    if n == 1 { "" } else { "s" },
                    if n > 3 {
                        "The worst"
                    } else if n == 1 {
                        "It is"
                    } else {
                        "They are"
                    },
                    shown.join("; ")
                ),
            );
        };
        if let Some(row) = geo.feet {
            say(
                feet,
                format!(
                    "the feet stand more than {} px off the row the game stands this body on (row {row} of its {} by {} picture); move the picture with its rule's DY, or redraw the feet",
                    tol.feet, slot.size[0], slot.size[1]
                ),
            );
        }
        say(
            cover,
            format!(
                "the drawing covers less than {:.0}% of the box the game tests touches with, where the game's own picture covers it, so a touch counts where nothing is drawn; draw that part over the box, or move the picture with DX, DY",
                tol.cover * 100.0
            ),
        );
        say(
            small,
            format!(
                "drawn smaller than the {} by {} game pixels the game needs for this body to read; draw it larger, or give its rule a larger W and H",
                geo.min_size[0], geo.min_size[1]
            ),
        );
    }
    if checked > 0 {
        r.add(Group::Fit, Level::Note, None, None, format!("{checked} poses measured against the kit's boxes and feet rows; this can't see how a picture reads at game size, how poses flow, or a stage's ladders and floors: play it and look at every stage"));
    }
}

/// Pictures drawn at a shape other than their own.
fn stretch(
    rules: &ArtRules,
    text: &str,
    art_rel: &str,
    images: &BTreeMap<String, Rgba>,
    r: &mut Report,
) {
    let mut out: Vec<(usize, String)> = Vec::new();
    let mut seen = BTreeSet::new();
    let mut look = |art: &str, w: i64, h: i64, key: &str| {
        let Some(img) = images.get(art) else { return };
        if w <= 0 || h <= 0 || !seen.insert((art.to_owned(), w, h)) {
            return;
        }
        let own = f64::from(img.width) / f64::from(img.height);
        let drawn = w as f64 / h as f64;
        if (own / drawn - 1.0).abs() > STRETCH {
            out.push((
                line_of(text, key).unwrap_or(0),
                format!(
                    "{art} is {} by {} but drawn {w} by {h}",
                    img.width, img.height
                ),
            ));
        }
    };
    for p in &rules.pics {
        look(&p.art.art, p.art.size[0], p.art.size[1], &p.art.art);
    }
    for t in &rules.timed {
        look(&t.art.art, t.art.size[0], t.art.size[1], &t.art.art);
    }
    // A `#+ when` line's picture is drawn at its rule's size as a plain
    // line's is.
    for o in &rules.when_counters {
        let a = match &o.rule {
            gp_present::art::OnRule::Pic(p) => &p.art,
            gp_present::art::OnRule::Timed(t) => &t.art,
            gp_present::art::OnRule::Also(a) => &a.art,
        };
        look(&a.art, a.size[0], a.size[1], &a.art);
    }
    if let Some(st) = &rules.stage {
        for (_, a, s) in &st.pieces {
            look(a, s[0], s[1], a);
        }
    }
    if out.is_empty() {
        return;
    }
    out.sort();
    let n = out.len();
    let shown: Vec<String> = out
        .iter()
        .take(5)
        .map(|(l, s)| {
            if *l > 0 {
                format!("line {l}: {s}")
            } else {
                s.clone()
            }
        })
        .collect();
    r.add(
        Group::Fit,
        Level::Warning,
        Some(art_rel),
        out.first().map(|x| x.0).filter(|l| *l > 0),
        format!("{n} picture{} drawn stretched (its shape differs from its rule's width and height by more than {:.0}%){}: {}. Give the rule the picture's own shape, or crop the picture", if n == 1 { "" } else { "s" }, STRETCH * 100.0, if n > 5 { ", the first" } else { "" }, shown.join("; ")),
    );
}

/// The theme's names against the kit's `deny` list.
fn words(
    folder: &Folder,
    pkg: Option<&Pkg>,
    look: Option<&Look>,
    files: &[String],
    art_text: Option<&str>,
    game: &Game,
    r: &mut Report,
) {
    if game.deny.is_empty() && game.needs_rom {
        return;
    }
    if game.deny.is_empty() {
        r.add(Group::Words, Level::Note, None, None, format!("{} has no list of names a theme may not use (themes/kit/words.toml), so names weren't checked", game.title));
        return;
    }
    let mut hits = 0;
    let mut say = |r: &mut Report, file: Option<&str>, what: &str, text: &str| {
        let d = crate::theme_words::denied(text, &game.deny);
        if !d.is_empty() {
            hits += 1;
            r.add(Group::Words, Level::Problem, file, None, format!("{what} `{text}` uses {}, from the kit's list of the original's names, and players see it. Choose words of your own", d.join(", ")));
        }
    };
    if let Some(p) = pkg {
        if let Some(n) = &p.name {
            say(r, Some("package.toml"), "the package name", n);
        }
        if let Some(t) = &p.title {
            say(r, Some("package.toml"), "the title", t);
        }
    }
    let look_rel = folder.rel(&folder.theme.join(gp_present::looks::LOOK_FILE));
    if let Some(l) = look {
        say(r, Some(&look_rel), "the theme id", &l.id);
        say(r, Some(&look_rel), "the theme title", &l.title);
    }
    // File names and art.txt's notes: plain words such as these are not
    // what a player sees, so a note once a word (the words file doesn't
    // tell the game's names from plain nouns).
    let mut by_word: BTreeMap<String, usize> = BTreeMap::new();
    for f in files {
        for d in crate::theme_words::denied(f, &game.deny) {
            *by_word.entry(d).or_default() += 1;
        }
    }
    for l in art_text
        .unwrap_or("")
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('#'))
    {
        for d in crate::theme_words::denied(l, &game.deny) {
            *by_word.entry(d).or_default() += 1;
        }
    }
    if !by_word.is_empty() {
        let list: Vec<String> = by_word
            .iter()
            .map(|(w, n)| format!("`{w}` {n} time{}", if *n == 1 { "" } else { "s" }))
            .collect();
        r.add(
            Group::Words,
            Level::Note,
            None,
            None,
            format!(
                "file names or notes in art.txt use words from the kit's list of the original's names ({}). Players don't see these, so they're allowed; words of your own read better",
                list.join(", ")
            ),
        );
    }
    if hits == 0 {
        r.add(Group::Words, Level::Ok, None, None, format!("no name from the kit's list of {} of the original's names in what players see: the package's name and title, the look's id and title", game.deny.len()));
    }
}

/// `gp template served GAME --folder THEME/theme`.
fn rom_data(folder: &Folder, game: &Game, rom: Option<&Path>, paths: &Paths, r: &mut Report) {
    if !folder.theme.is_dir() {
        return;
    }
    // A game played from no ROM has no ROM data a theme could hold, and
    // a copy of one has no package.toml for the check to read (GitHub
    // issue 409).
    if !game.needs_rom {
        r.add(
            Group::Rom,
            Level::Note,
            None,
            None,
            format!(
                "not checked: {} is played from no ROM (it has no roms.toml), so there is no ROM data a theme of it could hold",
                game.title
            ),
        );
        return;
    }
    let given: Vec<PathBuf> = rom.map(Path::to_owned).into_iter().collect();
    match crate::cli::cli().served(
        &game.dir,
        std::slice::from_ref(&folder.theme),
        &given,
        paths,
    ) {
        Err(e) => r.add(
            Group::Rom,
            Level::Note,
            None,
            None,
            format!("skipped: the ROM-data check couldn't run ({e:#})"),
        ),
        Ok(o) => {
            let problems = o.json["problems"].as_array().cloned().unwrap_or_default();
            for p in &problems {
                let file = p["file"].as_str().unwrap_or("");
                let file = file
                    .strip_prefix("theme/")
                    .map_or_else(|| file.to_owned(), |f| folder.theme_rel(f));
                r.add(
                    Group::Rom,
                    Level::Problem,
                    Some(&file),
                    None,
                    format!(
                        "{}. A theme may hold nothing from the ROM: replace it with your own work",
                        p["message"].as_str().unwrap_or("")
                    ),
                );
            }
            let missing: Vec<String> = o.json["not_compared"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            if !missing.is_empty() {
                r.add(
                    Group::Rom,
                    Level::Warning,
                    None,
                    None,
                    format!("skipped for {}: no ROM of it on this machine, so nothing here says your files are free of its data. Put your ROM in $GP_ROM_DIR (or `gp roms add FILE`) and check again", missing.join(", ")),
                );
            }
            if problems.is_empty() && missing.is_empty() {
                r.add(
                    Group::Rom,
                    Level::Ok,
                    None,
                    None,
                    format!(
                        "{} files compared with the ROM: none holds its data",
                        o.json["files"]
                    ),
                );
            }
        }
    }
}

/// The road to see a theme in the game, in commands.
fn play_road(folder: &Folder, game: &Game) -> Vec<String> {
    let g = game.dir.file_name().map_or_else(
        || game.dir.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    vec![
        format!(
            "gp theme look play {} --game {g} --open",
            folder.root.display()
        ),
        format!(
            "gp theme look play {} --game {g} --shots DIR   (pictures at the game's moments)",
            folder.root.display()
        ),
    ]
}

fn finish(folder: &Folder, game: &Game, pkg: Option<&Pkg>, r: Report) -> Outcome {
    let problems = r.count(Level::Problem);
    let warnings = r.count(Level::Warning);
    let name = pkg.and_then(|p| p.name.as_deref());
    let road = play_road(folder, game);
    let first = r.found.iter().find(|f| f.level == Level::Problem);
    let to_draw = r
        .found
        .iter()
        .filter(|f| {
            f.level == Level::Problem
                && f.group == Group::Kit
                && f.text.starts_with("still to draw")
        })
        .count();
    let next = match first {
        Some(f) if f.group == Group::Kit && to_draw > 0 && problems == to_draw => format!(
            "draw the {to_draw} slot{} still to draw, add a rule for each in art.txt, and check again",
            if to_draw == 1 { "" } else { "s" }
        ),
        Some(f) => format!(
            "fix the first problem{}, then check again",
            match (&f.file, f.line) {
                (Some(file), Some(l)) => format!(" ({file} line {l})"),
                (Some(file), None) => format!(" ({file})"),
                _ => format!(" ({})", f.group.title().split(' ').next().unwrap_or("")),
            }
        ),
        None => "play it in the game and look at every stage, every pose at game size, the deaths and the score display".into(),
    };
    let mut text = format!(
        "Checking {} against {} ({})\n",
        folder.root.display(),
        game.title,
        game.dir.display()
    );
    let mut groups: Vec<Group> = r.found.iter().map(|f| f.group).collect();
    groups.sort();
    groups.dedup();
    for g in &groups {
        let _ = writeln!(text, "\n{}", g.title());
        let mut fs: Vec<&Finding> = r.found.iter().filter(|f| f.group == *g).collect();
        fs.sort_by_key(|f| f.level);
        for f in fs {
            let at = match (&f.file, f.line) {
                (Some(file), Some(l)) => format!("{file} line {l}: "),
                (Some(file), None) => format!("{file}: "),
                _ => String::new(),
            };
            let _ = writeln!(text, "  {}: {at}{}", f.level.word(), f.text);
        }
    }
    let _ = writeln!(text, "\nTo see it in the game:");
    for l in &road {
        let _ = writeln!(text, "  {l}");
    }
    let _ = write!(
        text,
        "\n{problems} problem{}, {warnings} warning{}. Next: {next}.",
        if problems == 1 { "" } else { "s" },
        if warnings == 1 { "" } else { "s" },
    );
    let findings: Vec<Value> = r
        .found
        .iter()
        .map(|f| {
            json!({
                "group": f.group.key(),
                "level": f.level.word(),
                "file": f.file,
                "line": f.line,
                "message": f.text,
            })
        })
        .collect();
    Outcome {
        json: json!({
            "ok": problems == 0,
            "theme": folder.root.display().to_string(),
            "name": name,
            "game": game.dir.display().to_string(),
            "problems": problems,
            "warnings": warnings,
            "findings": findings,
            "next": next,
            "play": road,
        }),
        text,
        exit: u8::from(problems > 0),
    }
}

// ---------------------------------------------------------------------
// A new theme.

/// The rules a new theme's README gives, one line each (row
/// stale-theme-prose). An original game's theme, which plays with no ROM,
/// is drawn with nothing of the original, not even traced. A ported game's
/// (`needs_rom`) plays only from the player's own ROM, so its figures may
/// be redrawn from small pieces of the original's sprites, as `gp theme
/// generate --enhance` and `--shape` send them (the owner, 2026-11-28);
/// its files still hold nothing read from the ROM.
fn readme_rules(needs_rom: bool, deny: &str) -> String {
    let stage = "A stage is never a picture here; the rules build it from your pieces over the level picture the player's own ROM gives.";
    let ai = "If an AI tool made any of it, name the tool here, and make sure its terms let you share the result.";
    if needs_rom {
        format!(
            "- Your own pictures: no character's name or logo from the original. This theme plays only from the player's own ROM, so a figure may be redrawn from a small piece of the original's own sprites (one sprite or figure, never a whole screen or level: `gp theme generate --enhance` or `--shape`); what goes here is the new drawing.\n- Nothing from the ROM in these files: no picture, sound or data read from it. {stage}\n- Sound of your own: no original melody, even played on other instruments.{deny}\n- {ai}\n"
        )
    } else {
        format!(
            "- Your own art only: no character's likeness, name or logo from the original, and nothing traced. No picture of the original goes to an image model.\n- Nothing from the ROM: no picture, sound or data read from it. {stage}\n- No names from the original.{deny}\n- {ai}\n"
        )
    }
}

fn new(
    dir: &Path,
    game_arg: &Path,
    name: &str,
    title: &str,
    license: &str,
    home: &Path,
) -> Result<Outcome> {
    if dir.exists() {
        let busy = fs::read_dir(dir)
            .with_context(|| format!("reading {}", dir.display()))?
            .next()
            .is_some();
        if busy {
            bail!(
                "{} already holds files; give a new or empty folder, so nothing of yours is written over",
                dir.display()
            );
        }
    }
    if !new_theme_name_ok(name) {
        bail!(
            "`{name}` isn't a theme name a registry takes; use `{}`: NAMESPACE/NAME in lowercase letters, digits and -, the part after the slash starting with a letter (like you/dusk)",
            fixed_theme_name(name)
        );
    }
    let title = title.trim();
    if title.is_empty() || title.contains('\n') {
        bail!("give the theme a title on one line, with --title");
    }
    let game = game_of(game_arg)?;
    for (what, text) in [("name", name), ("title", title)] {
        let d = crate::theme_words::denied(text, &game.deny);
        if !d.is_empty() {
            bail!(
                "the {what} `{text}` uses {}, a name from the original game, which a theme may not use; choose another",
                d.join(", ")
            );
        }
    }
    // The look's id is the name's last part, as the page names a theme.
    let id = name.split_once('/').map_or(name, |x| x.1).to_owned();
    let folder = Folder {
        root: dir.to_owned(),
        theme: dir.join("theme"),
    };
    // An arcade game drawn by its board: the board's names, from its model
    // (and the codes the person's own sheet saw, when there is one). Its
    // picture is already 512 by 480, so the art is drawn at twice that.
    let board = crate::theme::read_model(&game.dir)
        .ok()
        .and_then(|(m, _)| Some((crate::theme_board::model_names(&m)?, m.model.name)));
    let scale = if board.is_some() { 2u32 } else { 6u32 };
    let mut art = format!(
        "gp-art 1\n# {title}: the rules for a large-art theme of {} (site docs, themes.md, lists every rule).\n# Each picture the game's theme kit lists is below, marked TO DRAW. Draw it into art/,\n# then write its `pic` lines (`gp theme look check` names the game's pictures for each pose).\nscale {scale}\nlimit off\n",
        game.title
    );
    let mut slots = 0;
    if let Some((names, model)) = &board {
        let seen = crate::theme_board::read_seen(&crate::theme_board::sheet_dir(home, model));
        let (lines, n) = crate::theme_board::new_lines(names, seen.as_ref(), &game.title);
        art.push_str(&lines);
        slots += n;
    }
    match &game.kit {
        None if board.is_some() => {}
        None => {
            let _ = writeln!(
                art,
                "# {} has no theme kit yet, so no list of what to draw; `gp theme kit` makes one.",
                game.title
            );
        }
        Some(kit) => {
            for s in &kit.art {
                slots += 1;
                let label = if s.label.is_empty() {
                    s.id.as_str()
                } else {
                    s.label.as_str()
                };
                let poses = if s.poses.is_empty() {
                    s.frame_names.join(", ")
                } else {
                    s.poses.join("; ")
                };
                let mut geo = String::new();
                if let Some(g) = &s.geometry {
                    for bx in &g.boxes {
                        let [x, y, w, h] = bx.rect;
                        let _ = write!(geo, "; {} box {x},{y} {w} by {h}", bx.kind);
                    }
                    if let Some(f) = g.feet {
                        let _ = write!(geo, "; feet on row {f}");
                    }
                }
                let _ = writeln!(
                    art,
                    "\n# TO DRAW {} ({}): {} by {} game pixels, draw at {} by {}{geo}. {} pose{}: {poses}",
                    label,
                    s.id,
                    s.size[0],
                    s.size[1],
                    s.size[0] * scale,
                    s.size[1] * scale,
                    s.frame_names.len(),
                    if s.frame_names.len() == 1 { "" } else { "s" },
                );
            }
        }
    }
    let package = format!(
        "# {name}: {title}, a large-art theme for {}.\n[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nkind = \"content\"\ntitle = \"{}\"\nlicense = \"{}\"\n",
        game.title,
        title.replace('\\', "\\\\").replace('"', "\\\""),
        license.replace('"', "")
    );
    let look = Look {
        id: id.clone(),
        title: title.to_owned(),
        art: Some(ART_FILE_DEFAULT.into()),
        ..Look::default()
    }
    .write();
    let deny = if game.deny.is_empty() {
        String::new()
    } else {
        format!(
            " The game's kit lists the names a theme may not use: {}.",
            game.deny.join(", ")
        )
    };
    let rules = readme_rules(game.needs_rom, &deny);
    let game_arg_s = game_arg.display();
    let road = play_road(&folder, &game);
    let readme = format!(
        "# {title}\n\nA theme for {} on Game Printer: new pictures, drawn by you, for every body, stage and screen. The game plays as it always does; every body keeps its place and its hit box, and only the pictures change. A player picks it under Settings, Theme.\n\n## What's here\n\n- `package.toml` names the package, `{name}`, and its licence ({license}).\n- `theme/look.txt` names the look and its rules file.\n- `theme/art.txt` holds the rules (`gp-art 1`): which of the game's pictures each of yours replaces, and at what size. Each line marked TO DRAW is a picture still to make.\n- `theme/art/` holds your pictures, as PNG, at {scale} times the game's pixel size.\n\n## The rules\n\n{rules}\n## Check it\n\n```sh\ngp theme look check . --game {game_arg_s}\n```\n\nIt reads the theme the way the page does and lists what is wrong and where, what is still to draw, how each picture sits on its body's box and feet row, names the theme may not use, and whether any file holds data from your ROM. Fix the problems first; warnings are worth a look.\n\n## See it in the game\n\n{}\n\nLook at every stage, every pose at game size, the deaths and the score display.\n\nKeep the pictures in Git LFS (`.gitattributes` does that once you run `git lfs install`).\n",
        game.title,
        road.iter()
            .map(|l| format!("    {l}"))
            .collect::<Vec<_>>()
            .join("\n"),
    );
    let write = |rel: &str, body: &str| -> Result<()> {
        let p = dir.join(rel);
        if let Some(d) = p.parent() {
            fs::create_dir_all(d).with_context(|| format!("creating {}", d.display()))?;
        }
        fs::write(&p, body).with_context(|| format!("writing {}", p.display()))
    };
    write("package.toml", &package)?;
    write("theme/look.txt", &look)?;
    write("theme/art.txt", &art)?;
    write("README.md", &readme)?;
    write(
        ".gitattributes",
        "*.png filter=lfs diff=lfs merge=lfs -text\n",
    )?;
    fs::create_dir_all(dir.join("theme").join("art"))
        .with_context(|| format!("creating {}", dir.display()))?;
    let text = format!(
        "Wrote {}: package.toml ({name}), theme/look.txt (id {id}), theme/art.txt ({slots} slots to draw), README.md and .gitattributes.\nNext: draw the pictures into theme/art/, add their rules, and check with `gp theme look check {} --game {game_arg_s}`.",
        dir.display(),
        dir.display()
    );
    Ok(Outcome::ok(
        json!({"dir": dir.display().to_string(), "name": name, "id": id, "slots": slots}),
        text,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GitHub issue 338: a far layer behind a level that covers it is named,
    /// and one that can be seen is not.
    #[test]
    fn a_far_layer_a_level_covers_is_named() {
        let far = "#+ far_layer - hills art/h.png 64 48 0 0 512 1024 along ";
        let covered = |text: &str, clear: bool| {
            let rules = ArtRules::read(&format!("gp-art 1\n{text}\n")).unwrap();
            assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
            !far_covered(&rules, &[("level-main.png", clear)]).is_empty()
        };
        assert!(covered(&format!("{far}behind"), false));
        assert!(!covered(&format!("{far}behind"), true));
        assert!(!covered(&format!("{far}over"), false));
        let own = "pic level-main.png art/level.png 512 240 0 0\n";
        assert!(!covered(&format!("{own}{far}behind"), false));
    }

    /// GitHub issue 358: a level's picture a view leaves out is named.
    #[test]
    fn a_level_picture_a_view_leaves_out_is_named() {
        let p = gp_present::Present {
            pictures: ["level-main.png", "frame-0-0.png"]
                .map(|f| gp_present::Picture {
                    file: f.into(),
                    size: [8, 8],
                })
                .into(),
            levels: vec![gp_present::LevelLook {
                picture: Some(0),
                ..Default::default()
            }],
            ..Default::default()
        };
        let named = |more: &str| {
            let rules = ArtRules::read(&format!(
                "gp-art 1\npic level-main.png art/l.png 8 8 0 0\npic frame-0-0.png art/f.png 8 8 0 0\n{more}\n"
            ))
            .unwrap();
            assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
            unseen_levels(&rules, &p).len()
        };
        let view = "#+ view perspective 128 80 100 60 0 less";
        assert_eq!(named(view), 1);
        assert_eq!(named(""), 0);
        assert_eq!(named("#+ view flat"), 0);
        assert_eq!(named(&format!("{view}\n#+ view_cuts level-main.png")), 0);
    }

    use crate::theme_geometry::{GeoBox, Geometry, Tolerance};

    /// A made-up picture: `w` by `h`, drawn (opaque) in the box x0, y0 to
    /// x1, y1 (past the last), clear elsewhere.
    pub(super) fn picture(w: u32, h: u32, ink: [u32; 4]) -> Rgba {
        let mut img = Rgba::new(w, h);
        for y in ink[1]..ink[3] {
            for x in ink[0]..ink[2] {
                img.set(x, y, [200, 80, 40, 255]);
            }
        }
        img
    }

    /// [`picture`] in the made-up game's own colour, the build's: a theme's
    /// picture of it is a copy.
    pub(super) fn original(w: u32, h: u32, ink: [u32; 4]) -> Rgba {
        let mut img = Rgba::new(w, h);
        for y in ink[1]..ink[3] {
            for x in ink[0]..ink[2] {
                img.set(x, y, [40, 120, 200, 255]);
            }
        }
        img
    }

    pub(super) fn put(dir: &Path, rel: &str, bytes: &[u8]) {
        let p = dir.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }

    const ENTITY: &str = "blob";

    /// A made-up game: a model with one body, a kit with its slot (two
    /// poses, a touch box, a feet row) and a words file denying `zorp`.
    fn game(dir: &Path) -> Game {
        game_kit(dir, Vec::new())
    }

    /// [`game`] with two sound roles in its kit: an effect `hop` and a
    /// looping tune `tune`.
    pub(super) fn game_with_sound(dir: &Path) -> Game {
        let role = |role: &str, kind: &str, loops: bool| crate::theme_kit::SoundSlot {
            role: role.into(),
            kind: kind.into(),
            cue: "made up".into(),
            frames: None,
            loops,
            description: "made up".into(),
        };
        game_kit(
            dir,
            vec![role("hop", "sfx", false), role("tune", "music", true)],
        )
    }

    fn game_kit(dir: &Path, sound: Vec<crate::theme_kit::SoundSlot>) -> Game {
        put(dir, "template.toml", b"[template]\nid = \"made-up\"\n");
        put(
            dir,
            "package.toml",
            b"[package]\nname = \"someone/made-up\"\ntitle = \"Made Up\"\n",
        );
        put(
            dir,
            "themes/kit/words.toml",
            b"format = \"0.1.0\"\ndeny = [\"zorp\"]\n",
        );
        let m = model();
        let id = crate::theme_kit::entity_id(ENTITY, "enemy", &crate::theme_kit::names_of(&m));
        let kit = Kit {
            format: "0.1.0".into(),
            game: "made-up".into(),
            model: "made_up".into(),
            screen: [256, 240],
            pixel_aspect: "1".into(),
            slots: String::new(),
            art: vec![ArtSlot {
                id,
                kind: "sprite".into(),
                role: "enemy".into(),
                size: [16, 16],
                frames: 2,
                frame_names: vec!["base".into(), "clip0.0".into()],
                timing: String::new(),
                colors: String::new(),
                anchor: String::new(),
                description: String::new(),
                label: "rolling thing".into(),
                poses: vec!["rolling".into(), "squashed".into()],
                geometry: Some(Geometry {
                    boxes: vec![GeoBox {
                        kind: "touch".into(),
                        what: "harms the hero where the hero's box meets it".into(),
                        rect: [4, 4, 8, 8],
                        frames: Vec::new(),
                    }],
                    danger: vec!["base".into(), "clip0.0".into()],
                    feet: Some(16),
                    min_size: [6, 6],
                    ..Geometry::default()
                }),
                cast: Vec::new(),
            }],
            sound,
            tolerance: Tolerance::default(),
            surfaces: Vec::new(),
        };
        put(
            dir,
            "themes/kit/kit.toml",
            toml::to_string(&kit).unwrap().as_bytes(),
        );
        game_of(dir).unwrap()
    }

    fn model() -> Model {
        Model::parse(&format!(
            "[model]\nschema = \"0.4\"\nname = \"made_up\"\ntitle = \"Made Up\"\nview = \"side\"\nframe_rate = \"60\"\nsystems = [\"rules\"]\n\n[entities.{ENTITY}]\nrole = \"enemy\"\nsize = [16, 16]\n\n[entities.{ENTITY}.hitbox]\nx = 0\ny = 0\nw = 16\nh = 16\n"
        ))
        .unwrap()
    }

    /// The game's build, made up: the body's two poses are pictures
    /// frame-0-0.png and frame-1-0.png, each filling its 16 by 16 picture
    /// down to the feet row.
    pub(super) fn built() -> Built {
        let mut art = gp_look::present::Art::default();
        for (i, f) in ["frame-0-0.png", "frame-1-0.png"].into_iter().enumerate() {
            let img = original(16, 16, [2, 2, 14, 16]);
            art.present.pictures.push(gp_present::Picture {
                file: f.into(),
                size: [16, 16],
            });
            art.pictures.push(gp_look::present::Picture {
                file: f.into(),
                width: 16,
                height: 16,
                png: img.png(),
            });
            art.present.frames.push(vec![i as u32]);
        }
        let look = gp_present::Look {
            base: gp_present::Frame {
                id: 0,
                ..Default::default()
            },
            clips: vec![gp_present::Clip {
                frames: vec![gp_present::Frame {
                    id: 1,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        art.present.kinds.push(vec![Some(look)]);
        Built {
            model: model(),
            art,
            kinds: vec![ENTITY.into()],
            initial: vec![0],
            board: None,
            board_art: None,
            counters: vec!["lives".into(), "bar".into()],
            tune: SceneSound::default(),
            _lifted: None,
        }
    }

    pub(super) fn theme(dir: &Path, package: &str, look: &str, art: &str) {
        put(dir, "package.toml", package.as_bytes());
        put(dir, "theme/look.txt", look.as_bytes());
        put(dir, "theme/art.txt", art.as_bytes());
        // Placed another way, each for its game picture.
        let names: Vec<&str> = art
            .lines()
            .filter_map(|l| l.trim().strip_prefix("pic "))
            .filter_map(|l| l.split_whitespace().next())
            .collect();
        let mut names = names;
        names.sort_unstable();
        names.dedup();
        put(
            dir,
            "theme/made-from.txt",
            format!("gp-made-from 1\nplaced {}\n", names.join(" ")).as_bytes(),
        );
    }

    pub(super) const GOOD_PACKAGE: &str = "[package]\nname = \"someone/bright\"\nversion = \"0.1.0\"\nkind = \"content\"\ntitle = \"Bright\"\nlicense = \"CC-BY-4.0\"\n";
    const GOOD_LOOK: &str = "gp-look 1\nid bright\ntitle Bright\nart art.txt\n";

    pub(super) fn levels(o: &Outcome, level: &str) -> Vec<String> {
        o.json["findings"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|f| f["level"] == level)
            .map(|f| {
                format!(
                    "{} {} {}",
                    f["file"].as_str().unwrap_or("-"),
                    f["line"],
                    f["message"].as_str().unwrap()
                )
            })
            .collect()
    }

    /// GitHub issue 373: a pose a machine's state sets is the picture that
    /// state is drawn as.
    #[test]
    fn a_state_s_pose_is_that_state_s_picture() {
        let g = tempfile::tempdir().unwrap();
        let mut kit = game(g.path()).kit.unwrap();
        kit.art[0].frame_names = ["base", "state.flat", "state.flat.clip0.0"]
            .map(str::to_owned)
            .to_vec();
        let mut b = built();
        let sprite = "slot = \"tiles\"\ntiles = [0]\nwidth = 1\npalette = 0\n";
        b.model = Model::parse(&format!(
            "{}\n[assets.tiles]\nkind = \"tiles\"\nrole = \"graphics\"\n\n\
             [entities.{ENTITY}.sprite]\n{sprite}\n\
             [entities.{ENTITY}.machine]\ninitial = \"rolling\"\n\n\
             [entities.{ENTITY}.machine.states.rolling]\n\n\
             [entities.{ENTITY}.machine.states.flat.set.sprite]\ntiles = [1]\n",
            toml::to_string(&model()).unwrap()
        ))
        .unwrap();
        // By the states' names in order, as a spec keeps them: flat, which
        // is drawn as picture 1, then rolling, picture 0.
        let look = |base, clip| gp_present::Look {
            base: gp_present::Frame {
                id: base,
                ..Default::default()
            },
            clips: vec![gp_present::Clip {
                frames: vec![gp_present::Frame {
                    id: clip,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        b.art.present.kinds = vec![vec![Some(look(1, 0)), Some(look(0, 1))]];
        b.initial = vec![1];
        assert_eq!(
            slot_pictures(&kit, &kit.art[0], &b),
            Some(vec![vec![0], vec![1], vec![0]])
        );
    }

    #[test]
    fn a_correct_theme_has_no_problems() {
        let g = tempfile::tempdir().unwrap();
        let game = game(g.path());
        let t = tempfile::tempdir().unwrap();
        theme(
            t.path(),
            GOOD_PACKAGE,
            GOOD_LOOK,
            "gp-art 1\nscale 4\npic frame-0-0.png art/roll.png 16 16 0 0\npic frame-1-0.png art/squash.png 16 16 0 0\n",
        );
        put(
            t.path(),
            "theme/art/roll.png",
            &picture(64, 64, [8, 8, 56, 64]).png(),
        );
        put(
            t.path(),
            "theme/art/squash.png",
            &picture(64, 64, [4, 16, 60, 64]).png(),
        );
        let o = report(t.path(), &game, Ok(built()), None).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(levels(&o, "problem").is_empty(), "{}", o.text);
        assert!(levels(&o, "warning").is_empty(), "{}", o.text);
        assert!(
            o.text
                .contains("1 of the kit's 1 art slots drawn in every pose"),
            "{}",
            o.text
        );
        assert!(o.text.ends_with("Next: play it in the game and look at every stage, every pose at game size, the deaths and the score display."), "{}", o.text);
    }

    /// The `#+` lines: read and drawn on the page, a page from before
    /// them offers the theme anyway, a line the page can't read is a
    /// problem (passed over), and a region must be one the game's level
    /// kit names (Moss Hop's names `start`).
    #[test]
    fn the_check_knows_the_added_lines_and_the_kits_regions() {
        let g = tempfile::tempdir().unwrap();
        let mut game = game(g.path());
        let t = tempfile::tempdir().unwrap();
        let art = "gp-art 1\nscale 4\npic frame-0-0.png art/roll.png 16 16 0 0\npic frame-1-0.png art/roll.png 16 16 0 0\n\
                   #+ hud_over\n#+ in top-ledge pic frame-0-0.png art/short.png 16 12 0 4\n";
        let check = |game: &Game, art: &str| {
            theme(t.path(), GOOD_PACKAGE, GOOD_LOOK, art);
            for f in ["roll", "short"] {
                put(
                    t.path(),
                    &format!("theme/art/{f}.png"),
                    &picture(64, 64, [8, 8, 56, 64]).png(),
                );
            }
            report(t.path(), game, Ok(built()), None).unwrap()
        };
        // No region in the kit: refused, by its line.
        let o = check(&game, art);
        let problems = levels(&o, "problem");
        assert_eq!(problems.len(), 1, "{}", o.text);
        assert!(
            problems[0].starts_with("theme/art.txt 6 names the region `top-ledge`, but Made Up has no level kit to name regions of its stage"),
            "{}",
            o.text
        );
        assert!(
            o.text
                .contains("uses `#+` lines, which a page built before them takes for notes"),
            "{}",
            o.text
        );
        // The game has no HUD to draw over the bodies: a warning.
        assert!(
            levels(&o, "warning")
                .iter()
                .any(|w| w.contains("so `#+ hud_over` changes nothing")),
            "{}",
            o.text
        );
        // A kit naming it: no problem. One naming others: refused, with
        // the names it has.
        game.regions = Some(vec!["top-ledge".into()]);
        let o = check(&game, art);
        assert!(levels(&o, "problem").is_empty(), "{}", o.text);
        game.regions = Some(vec!["bottom".into()]);
        let o = check(&game, art);
        assert!(
            levels(&o, "problem")[0].contains("which Made Up's level kit doesn't name, so the page never draws these lines. The kit names bottom"),
            "{}",
            o.text
        );
        // Moss Hop's kit, read as the check reads a game's: its region.
        let mosshop =
            game_of(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../templates/mosshop"))
                .unwrap();
        assert_eq!(mosshop.regions, Some(vec!["start".to_owned()]));
        // Lines the page can't read: each a problem, by line, and the rest
        // of the theme still read.
        game.regions = Some(vec!["top-ledge".into()]);
        let o = check(&game, &format!("{art}#+ hud_over x\n#+ sparkle 3\n"));
        let problems = levels(&o, "problem");
        assert_eq!(problems.len(), 2, "{}", o.text);
        assert!(
            problems[0].starts_with(
                "theme/art.txt 7 the page can't read this line (`#+ hud_over` takes no row"
            ),
            "{}",
            o.text
        );
        assert!(
            problems[1].starts_with(
                "theme/art.txt 8 the page can't read this line (no page knows `#+ sparkle`"
            ),
            "{}",
            o.text
        );
        // The scale the theme is drawn at when none is picked: no problem
        // up to the theme's own (4 here); over it, or no whole number, a
        // problem by its line.
        for ok in ["#+ draw_scale 2\n", "#+ draw_scale 4\n"] {
            let o = check(&game, &format!("{art}{ok}"));
            assert!(levels(&o, "problem").is_empty(), "{ok}: {}", o.text);
        }
        let over = check(&game, &format!("{art}#+ draw_scale 8\n"));
        let said = levels(&over, "problem");
        assert_eq!(said.len(), 1, "{}", over.text);
        assert!(
            said[0].starts_with("theme/art.txt 7 `#+ draw_scale 8` is over the theme's `scale 4`"),
            "{}",
            over.text
        );
        for bad in [
            "#+ draw_scale 2.5\n",
            "#+ draw_scale\n",
            "#+ draw_scale 0\n",
        ] {
            let o = check(&game, &format!("{art}{bad}"));
            let said = levels(&o, "problem");
            assert_eq!(said.len(), 1, "{bad}: {}", o.text);
            assert!(
                said[0].starts_with(
                    "theme/art.txt 7 the page can't read this line (`#+ draw_scale` takes one whole number from 1 to 16"
                ),
                "{bad}: {}",
                o.text
            );
        }
        // The page today reads every one of them (the old reader takes
        // them for notes, which the art module's own test shows).
        assert!(
            o.text
                .contains("read as the page reads them; 2 pictures named, all there"),
            "{}",
            o.text
        );
    }

    /// `#+ on SCREEN...`: a screen the game shows is read with no problem,
    /// one it hasn't got is refused by its line, and a line with no screen
    /// says what it takes.
    #[test]
    fn the_check_knows_an_on_screen_line_and_refuses_a_screen_the_game_hasnt_got() {
        let g = tempfile::tempdir().unwrap();
        let game = game(g.path());
        let t = tempfile::tempdir().unwrap();
        let art = "gp-art 1\nscale 4\npic frame-0-0.png art/roll.png 16 16 0 0\npic frame-1-0.png art/roll.png 16 16 0 0\n";
        let check = |art: &str| {
            theme(t.path(), GOOD_PACKAGE, GOOD_LOOK, art);
            for f in ["roll", "short"] {
                put(
                    t.path(),
                    &format!("theme/art/{f}.png"),
                    &picture(64, 64, [8, 8, 56, 64]).png(),
                );
            }
            report(t.path(), &game, Ok(built()), None).unwrap()
        };
        let o = check(&format!(
            "{art}#+ on frame-1-0.png pic frame-0-0.png art/short.png 16 12 0 4\n"
        ));
        assert!(levels(&o, "problem").is_empty(), "{}", o.text);
        assert!(
            o.text
                .contains("uses `#+` lines, which a page built before them takes for notes"),
            "{}",
            o.text
        );
        let o = check(&format!(
            "{art}#+ on screen_zz pic frame-0-0.png art/short.png 16 12 0 4\n"
        ));
        let problems = levels(&o, "problem");
        assert_eq!(problems.len(), 1, "{}", o.text);
        assert!(
            problems[0]
                .starts_with("theme/art.txt 5 names a picture this game doesn't have (screen_zz"),
            "{}",
            o.text
        );
        let o = check(&format!(
            "{art}#+ on pic frame-0-0.png art/short.png 16 12 0 4\n"
        ));
        let problems = levels(&o, "problem");
        assert_eq!(problems.len(), 1, "{}", o.text);
        assert!(
            problems[0].contains("(`#+ on` takes one or more of the game's screens"),
            "{}",
            o.text
        );
    }

    /// `#+ when COUNTER CMP VALUE... pic ...`: a line that tests a counter
    /// the model has is read with no problem and its picture counted; a
    /// counter the model hasn't got, a comparison that is not one, a
    /// picture that isn't in the folder and one drawn at another shape
    /// than its own are each said by the line.
    /// A theme with a scene: the rules' own two pictures, a scene line
    /// and the scene file, with the pictures the scene names.
    fn scene_theme(dir: &Path, lines: &str, scene: &str) {
        let art = format!(
            "gp-art 1\nscale 4\npic frame-0-0.png art/roll.png 16 16 0 0\npic frame-1-0.png art/roll.png 16 16 0 0\n{lines}"
        );
        theme(dir, GOOD_PACKAGE, GOOD_LOOK, &art);
        put(dir, "theme/scenes/end.txt", scene.as_bytes());
        for f in ["roll", "sky", "hills"] {
            put(
                dir,
                &format!("theme/art/{f}.png"),
                &picture(64, 64, [8, 8, 56, 64]).png(),
            );
        }
    }

    #[test]
    fn the_check_reads_a_scene_its_pictures_its_letters_and_what_starts_it() {
        let g = tempfile::tempdir().unwrap();
        let game = game(g.path());
        let t = tempfile::tempdir().unwrap();
        let check = |lines: &str, scene: &str| {
            scene_theme(t.path(), lines, scene);
            report(t.path(), &game, Ok(built()), None).unwrap()
        };
        let good = "gp-scene 1\nbefore 60\nstill 0 0 256 240 art/sky.png\nslide 0 200 256 40 -8 0 art/hills.png\nfigure 100 180 2 frame-0-0.png:8 frame-1-0.png:8\n";
        let o = check(
            "#+ scene end scenes/end.txt settings The end\n#+ scene_when end once after bar == 1 then bar == 0 lives > 0\n",
            good,
        );
        assert!(levels(&o, "problem").is_empty(), "{}", o.text);
        assert!(o.text.contains("1 scene read"), "{}", o.text);
        // Whether its start rule fires is the model's to say.
        assert!(
            o.text.contains("can't tell whether the `#+ scene_when` rule fires: `gp theme look starts THEME --game GAME`"),
            "{}",
            o.text
        );
        // The scene's pictures are used ones, and its own file is too.
        assert!(!o.text.contains("art/sky.png isn't named"), "{}", o.text);

        // A scene nothing starts, and one whose file is not there.
        let o = check(
            "#+ scene end scenes/end.txt\n#+ scene gone scenes/gone.txt settings Gone\n",
            good,
        );
        let problems = levels(&o, "problem");
        assert_eq!(problems.len(), 2, "{}", o.text);
        assert!(
            problems[0].starts_with("theme/art.txt 5 names the scene `end`, which nothing starts: no `#+ scene_when end ...` line and no row on the settings screen"),
            "{}",
            o.text
        );
        assert!(
            problems[1].starts_with("theme/art.txt 6 names the scene file scenes/gone.txt, which isn't in the theme folder"),
            "{}",
            o.text
        );

        // A scene file the page can't read, by its line.
        let o = check(
            "#+ scene end scenes/end.txt settings The end\n",
            "gp-scene 1\nbefore 60\nwobble 1 2\n",
        );
        let problems = levels(&o, "problem");
        assert_eq!(problems.len(), 1, "{}", o.text);
        assert!(
            problems[0].starts_with(
                "theme/scenes/end.txt 3 the page can't read this scene (scene line 3:"
            ),
            "{}",
            o.text
        );

        // A picture that isn't there, a figure with no `pic` line, a letter
        // the theme has no picture of, and a scene that is over at once.
        let o = check(
            "#+ scene end scenes/end.txt settings The end\n",
            "gp-scene 1\nstill 0 0 256 240 art/lost.png\nfigure 100 180 2 frame-9-0.png:8\n",
        );
        let problems = levels(&o, "problem");
        for want in [
            "theme/scenes/end.txt 2 names the picture art/lost.png, which isn't in the theme folder",
            "theme/scenes/end.txt 3 a figure names frame-9-0.png, which no plain `pic` line of theme/art.txt draws",
            "theme/scenes/end.txt null the scene has no `before` frames and no text in a roll",
        ] {
            assert!(
                problems.iter().any(|p| p.starts_with(want)),
                "{want}: {}",
                o.text
            );
        }
        let o = check(
            "#+ scene end scenes/end.txt settings The end\n",
            "gp-scene 1\nroll 0 256 8\ntext HI\ntext\ntext HI!\n",
        );
        let problems = levels(&o, "problem");
        assert_eq!(problems.len(), 2, "{}", o.text);
        assert!(
            problems[0].starts_with("theme/scenes/end.txt 3 the roll's text has letters the theme has no picture of: `H` (letter-H), `I` (letter-I)"),
            "{}",
            o.text
        );
        assert!(
            problems[1].starts_with("theme/scenes/end.txt 5 the roll's text has letters the theme has no picture of: `H` (letter-H), `I` (letter-I), `!` (letter-x021), so a gap is drawn in their place. The theme draws no letter: a roll's letters are the game's letter pictures the theme draws"),
            "{}",
            o.text
        );

        // A start rule on a counter the model hasn't got, and lines the
        // page can't read.
        let o = check(
            "#+ scene end scenes/end.txt\n#+ scene_when end after bars == 1 then bar == 0\n#+ scene_when other bar == 0\n#+ scene End scenes/end.txt\n",
            good,
        );
        let problems = levels(&o, "problem");
        assert_eq!(problems.len(), 3, "{}", o.text);
        assert!(
            problems.iter().any(|p| p.starts_with("theme/art.txt 6 a `#+ scene_when` line tests `bars`, which the game's model hasn't got, so the rule never fires and the scene `end` never starts by itself. The model's counters: lives, bar")),
            "{}",
            o.text
        );
        assert!(
            problems.iter().any(|p| p.starts_with("theme/art.txt 7 the page can't read this line (`#+ scene_when` comes after its scene's `#+ scene` line")),
            "{}",
            o.text
        );
        assert!(
            problems.iter().any(|p| p.starts_with(
                "theme/art.txt 8 the page can't read this line (`#+ scene` takes a new scene's name"
            )),
            "{}",
            o.text
        );
    }

    /// A scene's `tune` line: on an arcade game it reads numbers of the
    /// game's lifted `byte-rows` assets, and a number of one the game
    /// hasn't got or past its end is a problem by the line; on a game whose
    /// page plays no sound board the line is a problem too; a bad line is
    /// one the page can't read.
    #[test]
    fn a_scenes_tune_names_rows_the_game_has_on_a_board_that_sounds() {
        let g = tempfile::tempdir().unwrap();
        let game = game(g.path());
        let t = tempfile::tempdir().unwrap();
        let lines = "#+ scene end scenes/end.txt settings The end\n";
        let arcade = || {
            let mut b = built();
            b.tune = SceneSound {
                board: true,
                rows: [("music".to_owned(), 322), ("other".to_owned(), 4)].into(),
            };
            b
        };
        let check = |scene: &str, b: Built| {
            scene_theme(t.path(), lines, scene);
            let o = report(t.path(), &game, Ok(b), None).unwrap();
            levels(&o, "problem")
                .into_iter()
                .filter(|p| p.starts_with("theme/scenes/end.txt"))
                .collect::<Vec<String>>()
        };
        let good = "gp-scene 1\nbefore 60\ntune 1=music:0x11B 2=music:321 3=0 0=^0x80\n";
        assert!(check(good, arcade()).is_empty());
        let p = check(
            "gp-scene 1\nbefore 60\ntune 1=music:322 2=tunes:1 3=other:3\n",
            arcade(),
        );
        assert_eq!(p.len(), 2, "{p:?}");
        assert!(
            p[0].starts_with("theme/scenes/end.txt 3 the `tune` line reads number 322 of `music`, which holds 322 (0 to 321), so the scene `end` plays silent"),
            "{p:?}"
        );
        assert!(
            p[1].starts_with("theme/scenes/end.txt 3 the `tune` line reads `tunes`, a `byte-rows` asset the game hasn't got, so the scene `end` plays silent. The game's `byte-rows` assets, with how many numbers each holds: music (322), other (4)"),
            "{p:?}"
        );
        let p = check(good, built());
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(
            p[0].starts_with(
                "theme/scenes/end.txt 3 a `tune` line, and the game's page plays no sound board"
            ),
            "{p:?}"
        );
        let p = check("gp-scene 1\nbefore 60\ntune 5=1\n", arcade());
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(
            p[0].starts_with(
                "theme/scenes/end.txt 3 the page can't read this scene (scene line 3: `tune 5=1`)"
            ),
            "{p:?}"
        );
    }

    #[test]
    fn a_roll_line_wider_than_the_roll_is_a_problem_by_its_line() {
        let g = tempfile::tempdir().unwrap();
        let game = game(g.path());
        let t = tempfile::tempdir().unwrap();
        // The made-up game's two pictures stand for two letters here: the
        // check reads a letter by its name alone.
        let lines = "pic letter-A art/roll.png 16 16 0 0\npic letter-B art/roll.png 16 16 0 0\n#+ scene end scenes/end.txt settings The end\n";
        scene_theme(
            t.path(),
            lines,
            "gp-scene 1\nroll 64 192 8\ntext ABBA\ntext ABBA ABBA\ntext ABBAABBA\n",
        );
        let o = report(t.path(), &game, Ok(built()), None).unwrap();
        let wide: Vec<String> = levels(&o, "problem")
            .into_iter()
            .filter(|p| p.starts_with("theme/scenes/end.txt"))
            .collect();
        assert_eq!(wide.len(), 1, "{}", o.text);
        assert!(
            wide[0].starts_with("theme/scenes/end.txt 4 this line of the roll is 9 letters of 16 pixels, 144 wide, and the roll is 128 wide (from 64 to 192): at most 8 letters fit"),
            "{}",
            o.text
        );
        // A small line is measured at its own size; a step that shows
        // nothing names no picture; a box and a hold are read.
        scene_theme(
            t.path(),
            lines,
            "gp-scene 1\ncycle 0 0 8 8 art/sky.png:4 -:4\nfigure 8 8 1 -:2 frame-0-0.png:2\nroll 64 192 8 scale=2 small=1 back=0,0,0,128 pad=6 hold=60\ntext ABBA\ntext ABBAB\nsmall ABBAABBA\nsmall ABBAABBAA\n",
        );
        let o = report(t.path(), &game, Ok(built()), None).unwrap();
        let wide: Vec<String> = levels(&o, "problem")
            .into_iter()
            .filter(|p| p.starts_with("theme/scenes/end.txt"))
            .collect();
        assert_eq!(wide.len(), 2, "{}", o.text);
        assert!(
            wide[0].starts_with(
                "theme/scenes/end.txt 6 this line of the roll is 5 letters of 32 pixels, 160 wide"
            ),
            "{}",
            o.text
        );
        assert!(
            wide[1].starts_with(
                "theme/scenes/end.txt 8 this line of the roll is 9 letters of 16 pixels, 144 wide"
            ),
            "{}",
            o.text
        );
        // A small line with no smaller size is said.
        scene_theme(
            t.path(),
            lines,
            "gp-scene 1\nroll 64 192 8\ntext ABBA\nsmall AB\n",
        );
        let o = report(t.path(), &game, Ok(built()), None).unwrap();
        assert!(
            levels(&o, "warning").iter().any(|w| w.starts_with(
                "theme/scenes/end.txt 4 a `small` line, and the roll has no smaller size for it"
            )),
            "{}",
            o.text
        );
    }

    #[test]
    fn a_scenes_frames_are_painted_from_the_themes_pictures() {
        let t = tempfile::tempdir().unwrap();
        scene_theme(
            t.path(),
            "#+ scene end scenes/end.txt settings The end\n",
            "gp-scene 1\nclear 0 0 40\nbefore 90\nstill 0 0 32 32 art/sky.png\nfigure 16 16 1 frame-0-0.png:8\n",
        );
        let out = tempfile::tempdir().unwrap();
        let theme_dir = t.path().join("theme");
        let args = |name: &str, frame: Option<u64>, video: Option<PathBuf>| scene::SceneArgs {
            theme: theme_dir.clone(),
            name: name.to_owned(),
            game: PathBuf::from("made-up"),
            out: None,
            frame,
            every: None,
            size: None,
            scale: 2,
            video,
        };
        let video = out.path().join("end.png");
        let o = scene::render(
            &theme_dir,
            &args("end", None, Some(video.clone())),
            [64, 48],
            (60, 1),
            out.path(),
        )
        .unwrap();
        // Every 30th frame and the last of 90.
        let written: Vec<&str> = o.json["written"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(
            written,
            [
                "end-000000.png",
                "end-000030.png",
                "end-000060.png",
                "end-000089.png"
            ]
        );
        assert_eq!(o.json["frames"], 90);
        let img = Rgba::load(&out.path().join("end-000000.png")).unwrap();
        assert_eq!([img.width, img.height], [128, 96]);
        // The clear colour where no layer is, the still's ink where it is
        // (the picture's ink starts 8 of its 64 pixels in, drawn 32 wide at
        // 2 pixels a game pixel: from pixel 8).
        assert_eq!(img.get(120, 90), [0, 0, 40, 255]);
        assert_eq!(img.get(2, 2), [0, 0, 40, 255]);
        assert_eq!(img.get(30, 30), [200, 80, 40, 255]);
        assert!(video.is_file());
        // One frame, a frame past the end, and a scene the rules don't name.
        let o = scene::render(
            &theme_dir,
            &args("end", Some(12), None),
            [64, 48],
            (60, 1),
            out.path(),
        )
        .unwrap();
        assert_eq!(o.json["written"], json!(["end-000012.png"]));
        let e = scene::render(
            &theme_dir,
            &args("end", Some(90), None),
            [64, 48],
            (60, 1),
            out.path(),
        )
        .err()
        .unwrap()
        .to_string();
        assert!(
            e.contains("has 90 frames, 0 to 89; there is no frame 90"),
            "{e}"
        );
        let e = scene::render(
            &theme_dir,
            &args("fin", None, None),
            [64, 48],
            (60, 1),
            out.path(),
        )
        .err()
        .unwrap()
        .to_string();
        assert!(e.contains("names no scene `fin`; its scenes: end"), "{e}");
    }

    #[test]
    fn the_check_knows_a_when_line_its_counters_and_its_pictures() {
        let g = tempfile::tempdir().unwrap();
        let game = game(g.path());
        let t = tempfile::tempdir().unwrap();
        let art = "gp-art 1\nscale 4\npic frame-0-0.png art/roll.png 16 16 0 0\npic frame-1-0.png art/roll.png 16 16 0 0\n";
        let check = |art: &str| {
            theme(t.path(), GOOD_PACKAGE, GOOD_LOOK, art);
            for f in ["roll", "late"] {
                put(
                    t.path(),
                    &format!("theme/art/{f}.png"),
                    &picture(64, 64, [8, 8, 56, 64]).png(),
                );
            }
            report(t.path(), &game, Ok(built()), None).unwrap()
        };
        let o = check(&format!(
            "{art}#+ when bar == 2 lives > 0 pic frame-0-0.png art/late.png 16 16 0 0\n"
        ));
        assert!(levels(&o, "problem").is_empty(), "{}", o.text);
        assert!(
            o.text
                .contains("read as the page reads them; 2 pictures named, all there"),
            "{}",
            o.text
        );
        assert!(
            o.text
                .contains("uses `#+` lines, which a page built before them takes for notes"),
            "{}",
            o.text
        );
        // A counter the model hasn't got, with the nearest it has.
        let o = check(&format!(
            "{art}#+ when bar == 2 pic frame-0-0.png art/late.png 16 16 0 0\n#+ when bars == 2 pic frame-0-0.png art/late.png 16 16 0 0\n"
        ));
        let problems = levels(&o, "problem");
        assert_eq!(problems.len(), 1, "{}", o.text);
        assert!(
            problems[0].starts_with("theme/art.txt 6 a `#+ when` line tests the counter `bars`, which Made Up's model hasn't got, so the test never holds and the page never draws the line's picture (did you mean `bar`?). The model's counters: lives, bar"),
            "{}",
            o.text
        );
        // A comparison that is not one, and a line with no rule.
        let o = check(&format!(
            "{art}#+ when bar = 2 pic frame-0-0.png art/late.png 16 16 0 0\n#+ when bar == 2\n"
        ));
        let problems = levels(&o, "problem");
        assert_eq!(problems.len(), 2, "{}", o.text);
        for (p, line) in problems.iter().zip([5, 6]) {
            assert!(
                p.starts_with(&format!("theme/art.txt {line} the page can't read this line (`#+ when` takes one or more tests of the model's counters, COUNTER CMP VALUE")),
                "{}",
                o.text
            );
        }
        // A picture that isn't there.
        let o = check(&format!(
            "{art}#+ when bar == 2 pic frame-0-0.png art/gone.png 16 16 0 0\n"
        ));
        let problems = levels(&o, "problem");
        assert!(
            problems.iter().any(|p| p.starts_with(
                "theme/art.txt 5 names the picture art/gone.png, which isn't in the theme folder"
            )),
            "{}",
            o.text
        );
        // A picture drawn at a shape that isn't its own.
        let o = check(&format!(
            "{art}#+ when bar == 2 pic frame-0-0.png art/late.png 32 16 0 0\n"
        ));
        assert!(
            levels(&o, "warning")
                .iter()
                .any(|w| w.contains("art/late.png is 64 by 64 but drawn 32 by 16")),
            "{}",
            o.text
        );
        // A picture of the game's the theme hasn't got.
        let o = check(&format!(
            "{art}#+ when bar == 2 pic frame-9-0.png art/late.png 16 16 0 0\n"
        ));
        assert!(
            levels(&o, "problem")[0].starts_with(
                "theme/art.txt 5 names a picture this game doesn't have (frame-9-0.png"
            ),
            "{}",
            o.text
        );
    }

    /// The check says whether the page would offer the theme, by the code
    /// the page runs: offered as its package name's last part; left out
    /// with why for a name the page can't list and for rules the page
    /// can't draw (a picture the theme lacks); a name the game's own theme
    /// has is a warning, since on the page it takes that theme's place.
    #[test]
    fn the_check_says_whether_the_page_would_offer_it() {
        let g = tempfile::tempdir().unwrap();
        let game = game(g.path());
        put(g.path(), "themes/paper/theme.toml", b"id = \"paper\"\n");
        let art = "gp-art 1\nscale 4\npic frame-0-0.png art/roll.png 16 16 0 0\npic frame-1-0.png art/roll.png 16 16 0 0\n";
        let offered = |package_name: &str, art: &str, with_picture: bool| {
            let t = tempfile::tempdir().unwrap();
            theme(
                t.path(),
                &GOOD_PACKAGE.replace("someone/bright", package_name),
                GOOD_LOOK,
                art,
            );
            if with_picture {
                put(
                    t.path(),
                    "theme/art/roll.png",
                    &picture(64, 64, [8, 8, 56, 64]).png(),
                );
            }
            let o = report(t.path(), &game, Ok(built()), None).unwrap();
            let lines: Vec<(String, String)> = o.json["findings"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|f| f["group"] == "offered")
                .map(|f| {
                    (
                        f["level"].as_str().unwrap().to_owned(),
                        f["message"].as_str().unwrap().to_owned(),
                    )
                })
                .collect();
            (o, lines)
        };
        let (o, lines) = offered("someone/bright", art, true);
        assert_eq!(lines.len(), 1, "{}", o.text);
        assert_eq!(lines[0].0, "ok");
        assert!(
            lines[0]
                .1
                .starts_with("the page would offer it in Settings, Theme for Made Up as `bright`"),
            "{}",
            o.text
        );
        assert!(
            o.text.contains("On the page (Settings, Theme)"),
            "{}",
            o.text
        );

        let (o, lines) = offered("someone/8bit", art, true);
        assert_eq!(o.exit, 1, "{}", o.text);
        assert_eq!(lines[0].0, "problem");
        assert!(
            lines[0].1.starts_with("the page would leave it out of Settings, Theme, because its name isn't one this page can list."),
            "{}",
            o.text
        );

        let (o, lines) = offered("someone/bright", art, false);
        assert_eq!(o.exit, 1, "{}", o.text);
        let left = lines.iter().find(|l| l.0 == "problem").unwrap();
        assert!(
            left.1.contains("because its files have a mistake in them")
                && left.1.contains("art/roll.png"),
            "{}",
            o.text
        );

        let (o, lines) = offered("someone/paper", art, true);
        assert!(
            lines
                .iter()
                .any(|l| l.0 == "warning" && l.1.contains("ships a theme in themes/paper")),
            "{}",
            o.text
        );
        assert!(lines.iter().any(|l| l.0 == "ok"), "{}", o.text);

        // GitHub issue 409: the game's own theme, checked in the game's
        // folder, takes no theme's place; and a game played from no ROM
        // is told so, not that the ROM-data check couldn't run.
        let own = g.path().join("themes/paper");
        theme(
            &own,
            &GOOD_PACKAGE.replace("someone/bright", "someone/paper"),
            GOOD_LOOK,
            art,
        );
        put(
            &own,
            "theme/art/roll.png",
            &picture(64, 64, [8, 8, 56, 64]).png(),
        );
        let home = tempfile::tempdir().unwrap();
        let paths = Paths {
            home: home.path().to_owned(),
            store: home.path().join("store"),
            roms: home.path().join("roms"),
        };
        let o = report(&own, &game, Ok(built()), Some((None, &paths))).unwrap();
        assert!(
            !o.text.contains("ships a theme in themes/paper"),
            "{}",
            o.text
        );
        assert!(levels(&o, "warning").is_empty(), "{}", o.text);
        assert!(
            o.text
                .contains("not checked: Made Up is played from no ROM"),
            "{}",
            o.text
        );
        assert!(!o.text.contains("couldn't run"), "{}", o.text);
    }

    #[test]
    fn each_kind_of_mistake_is_found_with_its_file_and_line() {
        let g = tempfile::tempdir().unwrap();
        let game = game(g.path());
        let t = tempfile::tempdir().unwrap();
        theme(
            t.path(),
            // A bad name, a paper kind, no licence.
            "[package]\nname = \"Some One/x\"\nversion = \"1\"\nkind = \"game\"\ntitle = \"Zorp Land\"\n",
            "gp-look 1\nid bright\ntitle Bright\nart art.txt\n",
            concat!(
                "gp-art 1\n",
                "scale 4\n",
                // Line 3: drawn too high, feet far above the row; stretched.
                "pic frame-0-0.png art/roll.png 16 16 0 0\n",
                // Line 4: a picture the theme hasn't got.
                "pic frame-0-0.png art/gone.png 16 16 0 0\n",
                // Line 5: a picture the game hasn't got.
                "pic frame-7-0.png art/roll.png 16 16 0 0\n",
                "stage 4 0 0 0 9 9 9\n",
                "level frame-1-0.png\n",
                // Line 8: a piece no stage_piece gives.
                "put nope 1 1 1 1\n",
                "# a note about zorp\n",
            ),
        );
        // Drawn in the top half only: feet 8 px above the row, the touch
        // box half bare. Its shape is 64 by 32, drawn 16 by 16.
        put(
            t.path(),
            "theme/art/roll.png",
            &picture(64, 32, [0, 0, 64, 8]).png(),
        );
        put(
            t.path(),
            "theme/art/unused.png",
            &picture(8, 8, [0, 0, 8, 8]).png(),
        );
        let o = report(t.path(), &game, Ok(built()), None).unwrap();
        assert_eq!(o.exit, 1);
        let problems = levels(&o, "problem").join("\n");
        for want in [
            "package.toml 2 name `Some One/x` isn't NAMESPACE/NAME",
            "package.toml 3 version `1` isn't three numbers",
            "package.toml 4 kind is `game`",
            "package.toml null has no license",
            "theme/art.txt 4 names the picture art/gone.png, which isn't in the theme folder",
            "theme/art.txt 5 names a picture this game doesn't have (frame-7-0.png, nearest frame-0-0.png)",
            "theme/art.txt 8 `put nope` names a piece",
            "package.toml null the title `Zorp Land` uses zorp",
        ] {
            assert!(problems.contains(want), "no `{want}` in:\n{problems}");
        }
        let warnings = levels(&o, "warning").join("\n");
        for want in [
            "pictures have more than one `pic` line",
            "the feet stand more than 1 px off the row",
            "art/roll.png is 64 by 32 but drawn 16 by 16",
            "no `stage_piece plank`",
        ] {
            assert!(warnings.contains(want), "no `{want}` in:\n{warnings}");
        }
        let notes = levels(&o, "note").join("\n");
        // A picture no line draws is named with its size (GitHub issue 241).
        let bytes = fs::metadata(t.path().join("theme/art/unused.png"))
            .unwrap()
            .len();
        assert!(
            notes.contains(&format!(
                "1 picture no line of art.txt or of a scene draws, {bytes} bytes together (the page never loads it, and a package ships it), the largest first: theme/art/unused.png (8x8, {bytes} bytes)"
            )),
            "{notes}"
        );
        assert!(notes.contains("`zorp` 1 time"), "{notes}");
        // The page's reader refuses a line it can't read, by its number.
        let t2 = tempfile::tempdir().unwrap();
        theme(
            t2.path(),
            GOOD_PACKAGE,
            GOOD_LOOK,
            "gp-art 1\nscale 4\npic frame-0-0.png\n",
        );
        let o = report(t2.path(), &game, Ok(built()), None).unwrap();
        assert!(
            levels(&o, "problem")
                .iter()
                .any(|p| p.starts_with("theme/art.txt 3 the page can't read this line")),
            "{}",
            o.text
        );
    }

    /// A pose named by a picture the game hasn't got is said with the
    /// game's nearest name beside it, each on its own when one line names
    /// several (issue 23).
    #[test]
    fn an_unknown_pose_name_comes_with_the_nearest_the_game_has() {
        let g = tempfile::tempdir().unwrap();
        let game = game(g.path());
        let t = tempfile::tempdir().unwrap();
        theme(
            t.path(),
            GOOD_PACKAGE,
            GOOD_LOOK,
            concat!(
                "gp-art 1\n",
                "scale 4\n",
                "pic frame-0-0.png art/roll.png 16 16 0 0\n",
                // Line 4: a typo'd pose.
                "pic frame-1-O.png art/squash.png 16 16 0 0\n",
                // Line 5: two names on one line, one of them known.
                "held frame-0-0.png frame-00-0.png frame-1-0\n",
            ),
        );
        for f in ["theme/art/roll.png", "theme/art/squash.png"] {
            put(t.path(), f, &picture(64, 64, [8, 8, 56, 64]).png());
        }
        let o = report(t.path(), &game, Ok(built()), None).unwrap();
        let problems = levels(&o, "problem").join("\n");
        for want in [
            "theme/art.txt 4 names a picture this game doesn't have (frame-1-O.png, nearest frame-1-0.png)",
            "theme/art.txt 5 names pictures this game doesn't have (frame-00-0.png, nearest frame-0-0.png; frame-1-0, nearest frame-1-0.png)",
        ] {
            assert!(problems.contains(want), "no `{want}` in:\n{problems}");
        }
    }

    #[test]
    fn a_new_theme_checks_with_exactly_its_slots_still_to_draw() {
        let g = tempfile::tempdir().unwrap();
        let game = game(g.path());
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("bright");
        new(
            &dir,
            g.path(),
            "someone/bright",
            "Bright",
            "CC-BY-4.0",
            Path::new("/no-gp-home"),
        )
        .unwrap();
        for f in [
            "package.toml",
            "theme/look.txt",
            "theme/art.txt",
            "README.md",
            ".gitattributes",
        ] {
            assert!(dir.join(f).is_file(), "{f}");
        }
        let art = fs::read_to_string(dir.join("theme/art.txt")).unwrap();
        assert!(art.contains("# TO DRAW rolling thing"), "{art}");
        assert!(art.contains("feet on row 16"), "{art}");
        // A folder with files is refused, and a denied name.
        assert!(
            new(
                &dir,
                g.path(),
                "someone/other",
                "Other",
                "CC0-1.0",
                Path::new("/no-gp-home")
            )
            .is_err()
        );
        assert!(
            new(
                &t.path().join("z"),
                g.path(),
                "someone/zorp",
                "Z",
                "CC0-1.0",
                Path::new("/no-gp-home")
            )
            .is_err()
        );
        for b in [Ok(built()), Err("no ROM".to_owned())] {
            let o = report(&dir, &game, b, None).unwrap();
            let problems = levels(&o, "problem");
            assert_eq!(problems.len(), 1, "{}", o.text);
            assert!(
                problems[0].contains("still to draw: rolling thing"),
                "{}",
                o.text
            );
            assert!(
                problems[0].contains("rolling; squashed")
                    || problems[0].contains("rolling (frame-0-0.png); squashed (frame-1-0.png)"),
                "{}",
                o.text
            );
            assert!(
                o.text.contains("Next: draw the 1 slot still to draw"),
                "{}",
                o.text
            );
        }
    }

    /// Row stale-theme-prose: a new theme's README keeps an original
    /// game's theme from tracing the original or sending it to an image
    /// model, and tells a ported game's (a roms.toml) that its figures may
    /// be redrawn from small pieces of the original's sprites, never a whole
    /// screen, with nothing read from the ROM in its files.
    #[test]
    fn a_new_themes_readme_splits_its_rules_by_original_and_ported_game() {
        let readme = |ported: bool| {
            let g = tempfile::tempdir().unwrap();
            game(g.path());
            if ported {
                // A ported game's words file keeps no deny list: one is
                // refused (readme-test-against-ported-deny).
                put(g.path(), "themes/kit/words.toml", b"format = \"0.1.0\"\n");
                put(g.path(), "roms.toml", b"");
            }
            let t = tempfile::tempdir().unwrap();
            let dir = t.path().join("bright");
            new(
                &dir,
                g.path(),
                "someone/bright",
                "Bright",
                "CC0-1.0",
                Path::new("/no-gp-home"),
            )
            .unwrap();
            fs::read_to_string(dir.join("README.md")).unwrap()
        };
        let original = readme(false);
        assert!(original.contains("nothing traced"), "{original}");
        assert!(
            original.contains("No picture of the original goes to an image model"),
            "{original}"
        );
        assert!(
            original.contains("No names from the original."),
            "{original}"
        );
        let ported = readme(true);
        for gone in [
            "nothing traced",
            "likeness",
            "No picture of the original goes",
        ] {
            assert!(
                !ported.contains(gone),
                "a ported game's README says `{gone}`:\n{ported}"
            );
        }
        for want in [
            "plays only from the player's own ROM",
            "a small piece of the original's own sprites",
            "never a whole screen or level",
            "Nothing from the ROM in these files",
        ] {
            assert!(ported.contains(want), "no `{want}` in:\n{ported}");
        }
    }

    /// `look new` gives a theme a name a registry takes, its look id the
    /// name's last part; a name that breaks the rule is refused in one
    /// sentence offering the fixed name. A copy made before with an `_`
    /// still checks.
    #[test]
    fn a_new_theme_gets_a_name_a_registry_takes() {
        let g = tempfile::tempdir().unwrap();
        game(g.path());
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("night");
        new(
            &dir,
            g.path(),
            "local/moss-night",
            "Night",
            "CC0-1.0",
            Path::new("/no-gp-home"),
        )
        .unwrap();
        let look = fs::read_to_string(dir.join("theme/look.txt")).unwrap();
        assert!(look.contains("\nid moss-night\n"), "{look}");
        let pkg = fs::read_to_string(dir.join("package.toml")).unwrap();
        assert!(pkg.contains("name = \"local/moss-night\""), "{pkg}");
        for (bad, fixed) in [
            ("local/moss_night", "local/moss-night"),
            ("Me/My_Theme", "me/my-theme"),
            ("someone/9lives", "someone/t-9lives"),
            ("solo", "local/solo"),
            ("a.b/c.d", "a-b/c-d"),
        ] {
            let e = new(
                &t.path().join("x"),
                g.path(),
                bad,
                "X",
                "CC0-1.0",
                Path::new("/no-gp-home"),
            )
            .err()
            .unwrap()
            .to_string();
            assert!(e.contains(&format!("use `{fixed}`")), "{bad}: {e}");
            assert!(!e.contains('\n'), "{e}");
            assert_eq!(fixed_theme_name(bad), fixed);
            assert!(new_theme_name_ok(fixed), "{fixed}");
        }
        assert!(valid_package_name("local/moss_night"));
    }

    #[test]
    fn a_game_with_no_kit_is_said_so() {
        let g = tempfile::tempdir().unwrap();
        put(g.path(), "template.toml", b"[template]\nid = \"made-up\"\n");
        let game = game_of(g.path()).unwrap();
        let t = tempfile::tempdir().unwrap();
        theme(t.path(), GOOD_PACKAGE, GOOD_LOOK, "gp-art 1\n");
        let o = report(t.path(), &game, Err("no ROM".into()), None).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(o.text.contains("has no theme kit yet"), "{}", o.text);
        assert!(o.text.contains("gp theme kit"), "{}", o.text);
    }

    fn problems_of(r: &Report) -> Vec<String> {
        r.found
            .iter()
            .filter(|f| f.level == Level::Problem)
            .map(|f| f.text.clone())
            .collect()
    }

    /// The frame checks fit recorded: a failed one is a warning naming the
    /// cell to make again, a picture changed since a note, and all passing
    /// an ok.
    #[test]
    fn the_checks_fit_ran_on_each_frame_are_reported() {
        use crate::theme_frame_checks::{CHECKS_FILE, CHECKS_FORMAT, hash};
        let t = tempfile::tempdir().unwrap();
        let art = "gp-art 1\nscale 4\npic sprite-rooftop-01 art/a.png 32 32 0 0\npic sprite-rooftop-02 art/b.png 32 32 0 0\n";
        put(t.path(), "theme/art.txt", art.as_bytes());
        put(t.path(), "theme/art/a.png", b"a");
        put(t.path(), "theme/art/b.png", b"b");
        let rules = ArtRules::read(art).unwrap();
        let folder = Folder::of(t.path());
        let run = |record: String| {
            put(t.path(), &format!("theme/{CHECKS_FILE}"), record.as_bytes());
            let mut r = Report::default();
            frame_checks(&folder, &rules, "theme/art.txt", &mut r);
            r.found
                .iter()
                .map(|f| (f.level, f.text.clone()))
                .collect::<Vec<_>>()
        };
        let (a, b) = (hash(b"a"), hash(b"b"));
        let found = run(format!(
            "{CHECKS_FORMAT}\nsprite-rooftop-01 C {a} key: 20 key-colour pixels left | rim: a light rim\nsprite-rooftop-02 D {b} ok\n"
        ));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].0, Level::Warning, "{found:?}");
        assert!(
            found[0].1.contains("1 of 2 pictures")
                && found[0].1.contains("--only C")
                && found[0]
                    .1
                    .contains("key: 20 key-colour pixels left; rim: a light rim"),
            "{found:?}"
        );
        let found = run(format!(
            "{CHECKS_FORMAT}\nsprite-rooftop-01 C {b} key: 20\nsprite-rooftop-02 D {b} ok\n"
        ));
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].0, Level::Ok, "{found:?}");
        assert!(
            found[1].0 == Level::Note
                && found[1].1.contains("changed since fit checked them")
                && found[1].1.contains("sprite-rooftop-01"),
            "{found:?}"
        );
    }

    /// A theme whose `pic` lines don't say where their pictures came
    /// from is refused; `placed` lines (or `hand`) satisfy it; a cell is held to the
    /// game pictures sheets.json says it stands for.
    #[test]
    fn each_pic_line_says_which_cell_or_placing_it_came_from() {
        let t = tempfile::tempdir().unwrap();
        let art = "gp-art 1\nscale 4\npic frame-0-0.png art/a.png 16 16 0 0\npic frame-1-0.png art/b.png 16 16 0 0\n";
        put(t.path(), "theme/art.txt", art.as_bytes());
        let rules = ArtRules::read(art).unwrap();
        let folder = Folder::of(t.path());
        let check = |made: Option<&str>| {
            let f = t
                .path()
                .join("theme")
                .join(crate::theme_fit_large::MADE_FROM);
            match made {
                Some(m) => fs::write(&f, m).unwrap(),
                None => {
                    let _ = fs::remove_file(&f);
                }
            }
            let mut r = Report::default();
            made_from(&folder, &rules, art, "theme/art.txt", None, &mut r);
            r
        };
        let r = check(None);
        assert!(
            problems_of(&r)[0].contains("nothing says where their pictures came from"),
            "{:?}",
            problems_of(&r)
        );
        let r = check(Some("gp-made-from 1\nplaced frame-0-0.png frame-1-0.png\n"));
        assert!(problems_of(&r).is_empty(), "{:?}", problems_of(&r));
        let r = check(Some("gp-made-from 1\nhand frame-0-0.png\n"));
        assert!(
            problems_of(&r)[0].contains("frame-1-0.png"),
            "{:?}",
            problems_of(&r)
        );
        // Cells, held to sheets.json: B02 stands for frame-1-0.png only.
        let w = tempfile::tempdir().unwrap();
        let cell = |c: &str, pic: &str| {
            serde_json::json!({"cell": c, "slot": "entity.blob", "label": "blob", "frames": [0], "frame_names": ["base"],
                "rect": [0, 0, 10, 10], "body": [0, 0, 10, 10], "size": [16, 16], "anchor": "", "baseline": 10,
                "pose": "rolling", "pictures": [[pic]]})
        };
        let m = serde_json::json!({"format": crate::theme_sheet::SHEETS_FORMAT, "game": "made-up", "style": null, "key": "#FF00FF",
            "refs": [], "pictures": [], "code": [],
            "sheets": [{"id": "sheet-01", "image": "sheet-01.png", "size": [1024, 1024], "scale": 4, "model": "gpt_image_2",
                "prompts": {}, "out": "sheet-01.out.png", "refs": [], "cells": [cell("B01", "frame-0-0.png"), cell("B02", "frame-1-0.png")]}]});
        let sj = w.path().join(crate::theme_sheet::SHEETS_FILE);
        fs::write(&sj, m.to_string()).unwrap();
        let good = format!(
            "gp-made-from 1\nsheets {}\ncell sheet-01 B01 frame-0-0.png\ncell sheet-01 B02 frame-1-0.png\n",
            sj.display()
        );
        let r = check(Some(&good));
        assert!(problems_of(&r).is_empty(), "{:?}", problems_of(&r));
        // The fit's own notes are read: `kept` for a part another pose
        // owns, `placed NAME with ...` for a copy beside another figure's
        // picture, `not placed` for a name it made no copy under.
        let r = check(Some(&format!(
            "{good}kept frame-0-0.png (B01's; B02 shares it)\nplaced frame-1-0.png with frame-0-0.png\nnot placed frame-1-0.png (not frame-0-0.png's figure)\n"
        )));
        assert!(problems_of(&r).is_empty(), "{:?}", problems_of(&r));
        // Paired in another order: each picture shows another frame's pose.
        let swapped = format!(
            "gp-made-from 1\nsheets {}\ncell sheet-01 B02 frame-0-0.png\ncell sheet-01 B01 frame-1-0.png\n",
            sj.display()
        );
        let r = check(Some(&swapped));
        assert!(
            problems_of(&r)[0].contains("doesn't stand for them"),
            "{:?}",
            problems_of(&r)
        );
        // GitHub issue 239: an approved pose whose picture no `cell` line
        // names is warned of; one that has its line, and a pose not
        // approved, are not.
        // B03 is a figure of two parts in bank 1, named by its parts.
        let mut m = m;
        let mut fig = cell("B03", "frame-0-0.png");
        fig["pictures"] = serde_json::json!([]);
        fig["parts"] = serde_json::json!([{"at": [0, 0], "picture": "frame-0-0.png@1"}, {"at": [8, 0], "picture": "frame-1-0.png@1"}]);
        m["sheets"][0]["cells"].as_array_mut().unwrap().push(fig);
        let run = w.path().join("run");
        fs::create_dir_all(run.join("sheets")).unwrap();
        let sj = run.join("sheets").join(crate::theme_sheet::SHEETS_FILE);
        fs::write(&sj, m.to_string()).unwrap();
        for c in ["B01", "B02"] {
            crate::theme_pending::tests::record(&run, c, "blob", Some((&"a".repeat(64), 1)));
        }
        let warned = |made: &str| -> Vec<String> {
            check(Some(made))
                .found
                .iter()
                .filter(|f| f.level == Level::Warning)
                .map(|f| f.text.clone())
                .collect()
        };
        let both = format!(
            "gp-made-from 1\nsheets {}\ncell sheet-01 B01 frame-0-0.png\ncell sheet-01 B02 frame-1-0.png\n",
            sj.display()
        );
        assert!(warned(&both).is_empty(), "{:?}", warned(&both));
        let one = format!(
            "gp-made-from 1\nsheets {}\ncell sheet-01 B01 frame-0-0.png\nplaced frame-1-0.png\n",
            sj.display()
        );
        let w1 = warned(&one);
        assert_eq!(w1.len(), 1, "{w1:?}");
        assert!(
            w1[0].starts_with("1 approved pose with pictures no `cell` line names, so the theme may not draw what was approved for it: B02 frame-1-0.png (placed)."),
            "{w1:?}"
        );
        crate::theme_pending::tests::record(&run, "B02", "blob", None);
        assert!(warned(&one).is_empty(), "B02 is not approved");
        crate::theme_pending::tests::record(&run, "B03", "blob", Some((&"a".repeat(64), 1)));
        let parts = format!(
            "gp-made-from 1\nsheets {}\ncell sheet-01 B01 frame-0-0.png\ncell sheet-01 B03 frame-1-0.png@1\nplaced frame-0-0.png@1\n",
            sj.display()
        );
        let w3 = warned(&parts);
        assert!(
            w3.len() == 1 && w3[0].contains(": B03 frame-0-0.png@1 (placed)."),
            "{w3:?}"
        );

        // Sheets elsewhere: a note, not a pass or a problem.
        let r = check(Some(
            "gp-made-from 1\nsheets $GP_HOME/none/sheets.json\ncell sheet-01 B01 frame-0-0.png frame-1-0.png\n",
        ));
        assert!(problems_of(&r).is_empty());
        assert!(
            r.found
                .iter()
                .any(|f| f.level == Level::Note && f.text.contains("isn't on this machine"))
        );
    }

    /// A pose drawn off the original's body in its frame, beyond the
    /// kit's tolerance, is a problem.
    #[test]
    fn a_pose_off_the_originals_bottom_is_refused_and_its_shape_warned() {
        let t = tempfile::tempdir().unwrap();
        // The original's body in frame-0-0.png is 2..14 by 2..16; this one
        // is 0..16 by 0..10: its middle 4 px high, its bottom 6 px high.
        let art = "gp-art 1\nscale 4\npic frame-0-0.png art/a.png 16 16 0 0\npic frame-1-0.png art/b.png 16 16 0 0\n";
        let rules = ArtRules::read(art).unwrap();
        let images: BTreeMap<String, Rgba> = [
            ("art/a.png".to_owned(), picture(64, 64, [0, 0, 64, 40])),
            ("art/b.png".to_owned(), picture(64, 64, [8, 8, 56, 64])),
        ]
        .into();
        let mut r = Report::default();
        body_check(
            &Tolerance::default(),
            &rules,
            art,
            "theme/art.txt",
            &images,
            &built(),
            None,
            &mut r,
        );
        let p = problems_of(&r);
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(
            p[0].contains("1 of 2 poses") && p[0].contains("frame-0-0.png (line 3)"),
            "{p:?}"
        );
        assert!(p[0].contains("its bottom 6.0 px high"), "{p:?}");
        // Narrower and off its middle but standing on the original's
        // bottom: large art draws its own figure, so only a warning.
        let art2 = "gp-art 1\nscale 4\npic frame-0-0.png art/c.png 16 16 0 0\n";
        let rules2 = ArtRules::read(art2).unwrap();
        let images2: BTreeMap<String, Rgba> =
            [("art/c.png".to_owned(), picture(64, 64, [0, 16, 24, 64]))].into();
        let mut r2 = Report::default();
        body_check(
            &Tolerance::default(),
            &rules2,
            art2,
            "theme/art.txt",
            &images2,
            &built(),
            None,
            &mut r2,
        );
        assert!(problems_of(&r2).is_empty(), "{:?}", problems_of(&r2));
        assert!(
            r2.found
                .iter()
                .any(|f| f.level == Level::Warning && f.text.contains("1 of 1 poses differ")),
            "{:?}",
            r2.found
        );
        // The same high picture with an `also` line of its own that reaches
        // the original's bottom (a hand whose mug another line draws)
        // stands; and a picture under two game pixels wide stands nowhere.
        let floor = |art: &str, images: BTreeMap<String, Rgba>| {
            let rules = ArtRules::read(art).unwrap();
            let mut r = Report::default();
            body_check(
                &Tolerance::default(),
                &rules,
                art,
                "theme/art.txt",
                &images,
                &built(),
                None,
                &mut r,
            );
            problems_of(&r)
        };
        let p = floor(
            "gp-art 1\nscale 4\npic frame-0-0.png art/a.png 16 16 0 0\nalso frame-0-0.png art/m.png 16 16 0 0\n",
            [
                ("art/a.png".to_owned(), picture(64, 64, [0, 0, 64, 40])),
                ("art/m.png".to_owned(), picture(64, 64, [8, 40, 56, 64])),
            ]
            .into(),
        );
        assert!(p.is_empty(), "{p:?}");
        let p = floor(
            "gp-art 1\nscale 4\npic frame-0-0.png art/s.png 16 16 0 0\n",
            [("art/s.png".to_owned(), picture(64, 64, [0, 0, 4, 40]))].into(),
        );
        assert!(p.is_empty(), "{p:?}");
        let _ = t;
    }

    /// An arcade game's screens and the names its plays showed, with no
    /// `pic` line, are problems.
    #[test]
    fn a_board_picture_the_game_shows_with_nothing_drawn_is_refused() {
        let k = crate::theme_board::BoardKit {
            names: vec![
                ("stage".into(), [512, 480]),
                ("stage2".into(), [512, 480]),
                ("sprite-cab-4d".into(), [32, 32]),
                ("sprite-cab-4e".into(), [32, 32]),
            ],
            present: gp_present::Present::default(),
            seen: Some(
                [
                    ("stage".to_owned(), 9),
                    ("sprite-cab-4d".to_owned(), 3),
                    ("sprite-cab-4e".to_owned(), 1),
                ]
                .into(),
            ),
            sheet: PathBuf::from("/made/up/board"),
            letters: BTreeMap::new(),
        };
        let rules =
            ArtRules::read("gp-art 1\nscale 2\npic sprite-cab-4d art/a.png 32 32 0 0\n").unwrap();
        let mut r = Report::default();
        board_drawn(&rules, "theme/art.txt", &k, &mut r);
        let p = problems_of(&r);
        assert_eq!(p.len(), 2, "{p:?}");
        // The screen the plays showed; the one they didn't isn't asked for.
        assert!(
            p[0].contains("1 screen with nothing drawn for it") && p[0].contains("stage."),
            "{p:?}"
        );
        assert!(!p[0].contains("stage2"), "{p:?}");
        assert!(
            p[1].contains("sprite-cab-4e") && !p[1].contains("sprite-cab-4d"),
            "{p:?}"
        );
        // A screen a `#+ room` builds from pieces is drawn.
        let rules = ArtRules::read(
            "gp-art 1\nscale 2\npic sprite-cab-4d art/a.png 32 32 0 0\nstage 2 0 0 0 0 0 0\nstage_piece p art/p.png 16 16\n#+ room stage\n#+ room_cells all\n#+ room_fill all p\n",
        )
        .unwrap();
        assert_eq!(rules.rooms.len(), 1);
        let mut r = Report::default();
        board_drawn(&rules, "theme/art.txt", &k, &mut r);
        let p = problems_of(&r);
        assert!(
            p.iter().all(|t| !t.contains("screen with nothing drawn")),
            "{p:?}"
        );
    }

    /// A theme holds nothing from the ROM (theme-holds-no-rom-picture):
    /// a picture that is the game's own, scaled up or not, is refused by
    /// its line, and one of the theme's own passes; a board's screen drawn
    /// as one picture is refused, and the same screen built as a room isn't.
    #[test]
    fn a_copy_of_the_games_picture_and_a_room_painted_whole_are_refused() {
        let g = tempfile::tempdir().unwrap();
        let game = game(g.path());
        let t = tempfile::tempdir().unwrap();
        theme(
            t.path(),
            GOOD_PACKAGE,
            GOOD_LOOK,
            "gp-art 1\nscale 4\npic frame-0-0.png art/roll.png 16 16 0 0\npic frame-1-0.png art/squash.png 16 16 0 0\n",
        );
        let squash = picture(64, 64, [4, 16, 60, 64]).png();
        put(t.path(), "theme/art/squash.png", &squash);
        let rom_problems = |o: &Outcome| -> Vec<String> {
            o.json["findings"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|f| f["group"] == "rom_data" && f["level"] == "problem")
                .map(|f| format!("{} {}", f["line"], f["message"].as_str().unwrap()))
                .collect()
        };
        // The build's picture as it is, and four times as large.
        for copy in [
            original(16, 16, [2, 2, 14, 16]),
            original(64, 64, [8, 8, 56, 64]),
        ] {
            put(t.path(), "theme/art/roll.png", &copy.png());
            let o = report(t.path(), &game, Ok(built()), None).unwrap();
            assert_eq!(o.exit, 1, "{}", o.text);
            let p = rom_problems(&o);
            assert_eq!(p.len(), 1, "{p:?}");
            assert!(
                p[0].starts_with("3 ")
                    && p[0].contains(
                        "draws frame-0-0.png with art/roll.png, which is the game's own picture"
                    ),
                "{p:?}"
            );
        }
        // The same shape in the theme's own colour is its own.
        put(
            t.path(),
            "theme/art/roll.png",
            &picture(64, 64, [8, 8, 56, 64]).png(),
        );
        let o = report(t.path(), &game, Ok(built()), None).unwrap();
        assert!(rom_problems(&o).is_empty(), "{}", o.text);
        assert!(
            o.text
                .contains("2 pictures compared pixel by pixel with the game's own they stand for: none is a copy"),
            "{}",
            o.text
        );

        // A made-up board with one screen.
        let k = crate::theme_board::BoardKit {
            names: vec![
                ("rooftop".into(), [512, 480]),
                ("sprite-cab-4d".into(), [32, 32]),
            ],
            present: gp_present::Present::default(),
            seen: None,
            sheet: PathBuf::from("/made/up/board"),
            letters: BTreeMap::new(),
        };
        let text = "gp-art 1\nscale 2\npic sprite-cab-4d art/a.png 32 32 0 0\npic rooftop art/rooftop.png 512 480 0 0\n";
        let rules = ArtRules::read(text).unwrap();
        let mut r = Report::default();
        painted_rooms(&rules, text, "theme/art.txt", &k, &mut r);
        let p: Vec<&Finding> = r
            .found
            .iter()
            .filter(|f| f.level == Level::Problem)
            .collect();
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!(p[0].line, Some(4), "{p:?}");
        assert!(
            p[0].text
                .starts_with("draws the board's screen rooftop as one picture (art/rooftop.png)")
                && p[0].text.contains("`#+ room rooftop`"),
            "{p:?}"
        );
        let text = "gp-art 1\nscale 2\npic sprite-cab-4d art/a.png 32 32 0 0\nstage 2 0 0 0 0 0 0\nstage_piece p art/p.png 16 16\n#+ room rooftop\n#+ room_cells all\n#+ room_fill all p\n";
        let rules = ArtRules::read(text).unwrap();
        let mut r = Report::default();
        painted_rooms(&rules, text, "theme/art.txt", &k, &mut r);
        assert!(r.found.is_empty(), "{:?}", r.found);
    }

    /// A board's screens are its screen slots, the names of a screen's
    /// size, never its font's letters (look-check-calls-letters-painted-screens):
    /// a `pic letter-A` line is a letter drawn, not a screen painted whole,
    /// and a letter with nothing drawn is a picture left, not a screen.
    #[test]
    fn a_boards_letters_are_never_taken_for_painted_screens() {
        let k = crate::theme_board::BoardKit {
            names: vec![
                ("rooftop".into(), [512, 480]),
                ("sprite-cab-4d".into(), [32, 32]),
                ("counter-score-0".into(), [16, 16]),
                ("letter-A".into(), [16, 16]),
                ("letter-Z".into(), [16, 16]),
                ("letter-x03a".into(), [16, 16]),
            ],
            present: gp_present::Present::default(),
            seen: None,
            sheet: PathBuf::from("/made/up/board"),
            letters: BTreeMap::new(),
        };
        let problems = |r: &Report| -> Vec<String> {
            r.found
                .iter()
                .filter(|f| f.level == Level::Problem)
                .map(|f| f.text.clone())
                .collect()
        };
        let letters = "gp-art 1\nscale 2\npic letter-A art/a.png 16 16 0 0\npic letter-x03a art/colon.png 16 16 0 0\n";
        let rules = ArtRules::read(letters).unwrap();
        let mut r = Report::default();
        painted_rooms(&rules, letters, "theme/art.txt", &k, &mut r);
        assert!(problems(&r).is_empty(), "{:?}", problems(&r));
        // The screen painted whole is still one.
        let text = format!("{letters}pic rooftop art/rooftop.png 512 480 0 0\n");
        let rules = ArtRules::read(&text).unwrap();
        let mut r = Report::default();
        painted_rooms(&rules, &text, "theme/art.txt", &k, &mut r);
        let p = problems(&r);
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(
            p[0].starts_with("draws the board's screen rooftop as one picture"),
            "{p:?}"
        );
        // With nothing drawn for the screen, it alone is the screen left.
        let rules = ArtRules::read(letters).unwrap();
        let mut r = Report::default();
        board_drawn(&rules, "theme/art.txt", &k, &mut r);
        let p = problems(&r);
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(
            p[0].contains("1 screen with nothing drawn for it") && p[0].contains(": rooftop."),
            "{p:?}"
        );
        assert!(!p[0].contains("letter-"), "{p:?}");
    }

    /// kit-letter-slots: a counter's digits the game showed are drawn by
    /// the theme's letters where it names no counter picture, so the check
    /// reports none of them missing; a digit whose letter it hasn't got is.
    #[test]
    fn a_counter_drawn_by_the_themes_letters_is_not_missing() {
        let letters: BTreeMap<String, String> = (0..10)
            .map(|d| (format!("counter-score-{d}"), format!("letter-{d}")))
            .collect();
        let k = crate::theme_board::BoardKit {
            names: Vec::new(),
            present: gp_present::Present::default(),
            seen: Some(
                [
                    ("counter-score-0".to_owned(), 9),
                    ("counter-score-5".to_owned(), 2),
                ]
                .into(),
            ),
            sheet: PathBuf::from("/made/up/board"),
            letters,
        };
        let font: String = (0..10)
            .map(|d| format!("pic letter-{d} art/font/{d}.png 16 16 0 0\n"))
            .collect();
        let rules = ArtRules::read(&format!("gp-art 1\nscale 2\n{font}")).unwrap();
        let mut r = Report::default();
        board_drawn(&rules, "theme/art.txt", &k, &mut r);
        assert!(problems_of(&r).is_empty(), "{:?}", problems_of(&r));
        // Without its 5, the score's 5 is missing.
        let rules = ArtRules::read(&format!(
            "gp-art 1\nscale 2\n{}",
            font.replace("pic letter-5 art/font/5.png 16 16 0 0\n", "")
        ))
        .unwrap();
        let mut r = Report::default();
        board_drawn(&rules, "theme/art.txt", &k, &mut r);
        let p = problems_of(&r);
        assert!(
            p.len() == 1 && p[0].contains("counter-score-5") && !p[0].contains("counter-score-0"),
            "{p:?}"
        );
    }

    /// A picture the theme draws in every colour bank the game showed it in
    /// is drawn, with no plain line: it is missing only when a bank it was
    /// shown in has no line, or when it was shown in no named bank at all.
    #[test]
    fn a_picture_drawn_in_every_bank_it_was_shown_in_is_not_missing() {
        let k = crate::theme_board::BoardKit {
            names: Vec::new(),
            present: gp_present::Present::default(),
            seen: Some(
                [
                    ("sprite-cab-4d".to_owned(), 9),
                    ("sprite-cab-4d@0".to_owned(), 5),
                    ("sprite-cab-4d@3".to_owned(), 4),
                    ("sprite-cab-4e".to_owned(), 2),
                ]
                .into(),
            ),
            sheet: PathBuf::from("/made/up/board"),
            letters: BTreeMap::new(),
        };
        let both =
            "pic sprite-cab-4d@0 art/a.png 32 32 0 0\npic sprite-cab-4d@3 art/b.png 32 32 0 0\n";
        let check = |lines: &str| {
            let rules = ArtRules::read(&format!("gp-art 1\nscale 2\n{lines}")).unwrap();
            let mut r = Report::default();
            board_drawn(&rules, "theme/art.txt", &k, &mut r);
            problems_of(&r)
        };
        let p = check(&format!("{both}pic sprite-cab-4e art/c.png 32 32 0 0\n"));
        assert!(p.is_empty(), "{p:?}");
        // One bank it was shown in has no line: it is missing.
        let p = check(
            "pic sprite-cab-4d@0 art/a.png 32 32 0 0\npic sprite-cab-4e art/c.png 32 32 0 0\n",
        );
        assert!(p.len() == 1 && p[0].contains("sprite-cab-4d"), "{p:?}");
        // Shown in no named bank and with no line: missing as before.
        let p = check(both);
        assert!(
            p.len() == 1 && p[0].contains("sprite-cab-4e") && !p[0].contains("4d"),
            "{p:?}"
        );
    }

    /// A picture drawn only by a `#+ with` line, and one a `#+ recolor`
    /// line turns to nothing in every colour, are not pictures the board's
    /// own shows for; one with neither is.
    #[test]
    fn a_picture_a_with_line_draws_or_a_recolor_blanks_is_not_missing() {
        let k = crate::theme_board::BoardKit {
            names: Vec::new(),
            present: gp_present::Present::default(),
            seen: Some(
                [
                    ("sprite-cab-4d".to_owned(), 9),
                    ("sprite-cab-50".to_owned(), 3),
                    ("sprite-cab-51".to_owned(), 3),
                ]
                .into(),
            ),
            sheet: PathBuf::from("/made/up/board"),
            letters: BTreeMap::new(),
        };
        let blank = "1=- 2=- 3=- 4=- 5=- 6=- 7=- 8=- 9=- 10=- 11=- 12=- 13=- 14=- 15=-";
        let check = |lines: &str| {
            let rules = ArtRules::read(&format!(
                "gp-art 1\nscale 2\npic sprite-cab-4d art/a.png 32 32 0 0\n{lines}"
            ))
            .unwrap();
            let mut r = Report::default();
            board_drawn(&rules, "theme/art.txt", &k, &mut r);
            problems_of(&r)
        };
        let p = check(&format!(
            "#+ with sprite-cab-4d pic sprite-cab-50 art/b.png 32 32 0 0\n#+ recolor sprite-cab-51 {blank}\n"
        ));
        assert!(p.is_empty(), "{p:?}");
        // A recolour that keeps a colour leaves the board's picture showing.
        let p = check(
            "#+ with sprite-cab-4d pic sprite-cab-50 art/b.png 32 32 0 0\n#+ recolor sprite-cab-51 1=-\n",
        );
        assert!(
            p.len() == 1 && p[0].contains("sprite-cab-51") && !p[0].contains("-50"),
            "{p:?}"
        );
        let p = check("");
        assert!(
            p.len() == 1 && p[0].contains("sprite-cab-50") && p[0].contains("-51"),
            "{p:?}"
        );
    }

    /// The check reads a `#+ under` line and a `#+ room_react_stagger`
    /// line; it names an `under` piece no `stage_piece` line gives and an
    /// entity the game draws no body of; and of a line of either it can't
    /// read it says what the line takes.
    #[test]
    fn the_check_knows_the_under_and_stagger_lines_and_names_a_piece_the_look_hasnt_got() {
        let head = "gp-art 1\nscale 2\nstage 2 0 0 0 0 0 0\nstage_piece disc art/disc.png 48 16\nstage_piece lamp art/lamp.png 16 16\n#+ room rooftop\n#+ room_cells all\n#+ room_react all 0 0 lamp:4 disc:4\n";
        let read = |line: &str| ArtRules::read(&format!("{head}{line}\n")).unwrap();
        let have = [
            "rooftop",
            "sprite-cab-4d",
            "sprite-cab-4e",
            "sprite-tall-cab-1",
        ];
        let rules = read("#+ room_react_stagger 3\n#+ under cab 0 -2 disc:4 lamp:2");
        assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
        assert_eq!(rules.under.len(), 1);
        assert!(under_problems(&rules, &have).is_empty());
        let rules = read("#+ on rooftop under tall-cab 0 0 disc:1");
        assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
        assert!(under_problems(&rules, &have).is_empty());
        // A piece the look hasn't got, named once, by its line.
        let p = under_problems(&read("#+ under cab 0 0 disc:2 halo:2 halo:1"), &have);
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(
            p[0].0 == 9 && p[0].1.starts_with("names halo no `stage_piece` line gives"),
            "{p:?}"
        );
        // An entity the game draws no body of, with those it does.
        let p = under_problems(&read("#+ under van 0 0 disc:2"), &have);
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(
            p[0].0 == 9
                && p[0]
                    .1
                    .starts_with("names the entity `van`, which this game draws no body of")
                && p[0].1.ends_with("Its entities are cab, tall-cab"),
            "{p:?}"
        );
        // Lines the page can't read: the report says what each takes.
        let g = tempfile::tempdir().unwrap();
        let game = game(g.path());
        let t = tempfile::tempdir().unwrap();
        let art = "gp-art 1\nscale 4\npic frame-0-0.png art/roll.png 16 16 0 0\npic frame-1-0.png art/roll.png 16 16 0 0\n\
                   #+ under cab 0 0\n#+ room_react_stagger 0\n#+ room_react_stagger 2 cols\n";
        theme(t.path(), GOOD_PACKAGE, GOOD_LOOK, art);
        put(
            t.path(),
            "theme/art/roll.png",
            &picture(64, 64, [8, 8, 56, 64]).png(),
        );
        let o = report(t.path(), &game, Ok(built()), None).unwrap();
        let problems = levels(&o, "problem");
        assert_eq!(problems.len(), 3, "{}", o.text);
        assert!(
            problems[0].starts_with(
                "theme/art.txt 5 the page can't read this line (`#+ under` comes after the `stage` line and takes an entity"
            ),
            "{}",
            o.text
        );
        assert!(
            problems[1].starts_with(
                "theme/art.txt 6 the page can't read this line (`#+ room_react_stagger` comes once after a `#+ room_react` and takes N"
            ),
            "{}",
            o.text
        );
        assert!(
            problems[2].starts_with(
                "theme/art.txt 7 the page can't read this line (`#+ room_react_stagger`"
            ) && problems[2].contains("then nothing or the word `rows`"),
            "{}",
            o.text
        );
    }

    /// The check reads the sprite lines (issue 169) as the page does: a
    /// sprite, its anchor, a frame and two slots, one on the other, are
    /// no problem; a slot on a path no line gives is one the page can't
    /// read, and the report says what the line takes.
    #[test]
    fn the_check_reads_sprite_lines_and_names_one_the_page_cant_read() {
        let g = tempfile::tempdir().unwrap();
        let game = game(g.path());
        let t = tempfile::tempdir().unwrap();
        let art = "gp-art 1\nscale 4\npic frame-0-0.png art/roll.png 16 16 0 0\npic frame-1-0.png art/roll.png 16 16 0 0\n\
                   #+ sprite hat\n#+ sprite_frame hat 1 art/roll.png 16 4 0 -4\n\
                   #+ sprite plume\n#+ sprite_frame plume 1 art/roll.png 4 4 0 -4\n\
                   #+ sprite roller depth 1\n#+ sprite_anchor roller frame-0-0.png\n\
                   #+ sprite_input roller rolling pose frame-0-0.png\n\
                   #+ sprite_slot roller hat hat at 0 -2 on rolling\n#+ sprite_slot roller/hat top plume frame 1\n\
                   #+ sprite_slot roller/cap top hat\n";
        theme(t.path(), GOOD_PACKAGE, GOOD_LOOK, art);
        put(
            t.path(),
            "theme/art/roll.png",
            &picture(64, 64, [8, 8, 56, 64]).png(),
        );
        let o = report(t.path(), &game, Ok(built()), None).unwrap();
        let problems = levels(&o, "problem");
        assert_eq!(problems.len(), 1, "{}", o.text);
        assert!(
            problems[0].starts_with(
                "theme/art.txt 14 the page can't read this line (`#+ sprite_slot` takes a sprite or a slot of one given before"
            ),
            "{}",
            o.text
        );
    }

    /// The check reads a `#+ room_scroll` line, and says so of one whose
    /// piece the look hasn't got or its room never lays; a line it can't
    /// read is passed over as any `#+` line is.
    #[test]
    fn the_check_knows_a_scroll_line_and_names_a_piece_the_look_hasnt_got() {
        let head = "gp-art 1\nscale 2\nstage 2 0 0 0 0 0 0\nstage_piece clouds art/clouds.png 64 32\nstage_piece hilltop art/hilltop.png 16 16\n#+ room rooftop\n#+ room_cells all\n#+ room_fill all clouds\n";
        let read = |line: &str| ArtRules::read(&format!("{head}{line}\n")).unwrap();
        let rules = read("#+ room_scroll clouds 1 4");
        assert!(rules.skipped.is_empty(), "{:?}", rules.skipped);
        assert_eq!(rules.rooms[0].scrolls.len(), 1);
        assert!(scroll_problems(&rules).is_empty());
        let p = scroll_problems(&read("#+ room_scroll airship -1 2"));
        assert_eq!(p.len(), 1);
        assert!(
            p[0].0 == 9
                && p[0]
                    .1
                    .starts_with("names airship no `stage_piece` line gives"),
            "{p:?}"
        );
        let p = scroll_problems(&read("#+ room_scroll hilltop -1 2"));
        assert!(
            p.len() == 1
                && p[0]
                    .1
                    .starts_with("slides hilltop, which no line of its room lays"),
            "{p:?}"
        );
        // No frames to a slide: passed over, and nothing slides.
        let rules = read("#+ room_scroll clouds 1 0");
        assert_eq!(rules.skipped.len(), 1, "{:?}", rules.skipped);
        assert!(rules.rooms[0].scrolls.is_empty());
    }

    /// check-unruled-cells: a screen's cells its room's classes leave out
    /// are warned of on the `#+ room` line that names the screen.
    #[test]
    fn cells_no_class_takes_are_warned_on_the_rooms_line() {
        use gp_present::art::room::{Cell, Cells};
        let text = "gp-art 1\nscale 2\nstage 2 0 0 0 0 0 0\nstage_piece p art/p.png 16 16\n#+ room screen_hilltop\n#+ room_cells roof tile=0xf4\n#+ room_fill roof p\n#+ room screen_rooftop screen_ledge\n#+ room_cells all\n#+ room_fill all p\n";
        let rules = ArtRules::read(text).unwrap();
        let tile = |tile: u16| Cell {
            tile,
            ..Cell::default()
        };
        let cells = Cells {
            cols: 3,
            rows: 1,
            size: 16,
            cells: vec![tile(0xf4), tile(0xa0), tile(0xa0)],
        };
        let classes = gp_present::art::room::classify(&rules.rooms[0], &cells);
        let said = cells::unruled_text("screen_hilltop", &cells, &classes).unwrap();
        assert!(
            said.starts_with("2 cells of screen_hilltop are in no class")
                && said.contains("0a0.0 (2 cells) at r0c1 r0c2"),
            "{said}"
        );
        assert_eq!(room_line(text, "screen_hilltop"), Some(5));
        assert_eq!(room_line(text, "screen_ledge"), Some(8));
        assert_eq!(room_line(text, "screen_attic"), None);
        // A class with no tests takes every cell: nothing to warn of.
        let classes = gp_present::art::room::classify(&rules.rooms[1], &cells);
        assert_eq!(cells::unruled_text("screen_ledge", &cells, &classes), None);
    }
}
